use super::*;

#[tauri::command]
pub async fn analyze_job(
    state: State<'_, AppState>,
    job_id: String,
    force: Option<bool>,
) -> Result<FitAnalysisResult, String> {
    distribution::require_privacy(&state)?;
    analyze_job_internal(&state.db, &job_id, force.unwrap_or(false)).await
}

async fn analyze_job_internal(
    db: &Database,
    job_id: &str,
    force: bool,
) -> Result<FitAnalysisResult, String> {
    let job = db
        .get_job(job_id)?
        .ok_or_else(|| "岗位不存在。".to_string())?;
    let resume = db
        .active_resume()?
        .ok_or_else(|| "请先导入主简历。".to_string())?;
    let provider = db.default_provider()?;
    let input_hash = fit_input_hash(&job, &resume, provider.as_ref());
    let job_hash = fit_job_hash(&job);
    let context = fit_context_hash(&resume, provider.as_ref());
    if !force {
        if let Some(fit) = &job.fit {
            if fit.input_hash == input_hash && fit.cache_status == "fresh" {
                return Ok(FitAnalysisResult {
                    source: if fit.analysis_source == "llm" {
                        "llm"
                    } else {
                        "local"
                    }
                    .into(),
                    job,
                    cache_hit: true,
                    warning: None,
                });
            }
        }
    }

    let mut fallback = scoring::deterministic_fit(&job, &resume);
    fallback.input_hash = input_hash.clone();
    fallback.analysis_source = "local".into();
    fallback.cache_status = "fresh".into();
    fallback.fallback_reason = if provider.is_none() {
        Some("provider_missing".into())
    } else {
        None
    };
    let mut warning = None;
    let fit = if let Some(provider) = provider.as_ref() {
        let input = json!({
            "job": sanitized_job_for_ai(&job),
            "resume": sanitized_resume_for_fit(&resume),
            "weights": {"technical":30,"experience":25,"behavior":15,"career":30}
        });
        match llm::run_skill::<FitReport>(provider, skills::JOB_FIT, &input).await {
            Ok(mut report)
                if (0..=100).contains(&report.overall_score)
                    && fit_report_uses_chinese(&report) =>
            {
                report.input_hash = input_hash;
                report.analysis_source = "llm".into();
                report.fallback_reason = None;
                report.cache_status = "fresh".into();
                report.generated_at = time::shanghai_rfc3339();
                report.skill_version = FIT_SKILL_VERSION.into();
                report
            }
            Ok(_) => {
                fallback.fallback_reason = Some("invalid_output".into());
                warning = Some("模型结果不符合格式要求，已使用本地基础匹配。".into());
                fallback
            }
            Err(error) => {
                fallback.fallback_reason = Some("llm_failed".into());
                warning = Some(format!(
                    "模型暂不可用，已使用本地基础匹配：{}",
                    redact(&error)
                ));
                fallback
            }
        }
    } else {
        warning = Some("尚未配置模型，已使用本地基础匹配。".into());
        fallback
    };
    let source = if fit.analysis_source == "llm" {
        "llm"
    } else {
        "local"
    }
    .to_string();
    let job = db.save_job_fit(&job.id, fit, &job_hash, &context)?;
    Ok(FitAnalysisResult {
        job,
        cache_hit: false,
        source,
        warning,
    })
}

#[tauri::command]
pub async fn start_fit_batch_for_query(
    app: AppHandle,
    state: State<'_, AppState>,
    query: JobQuery,
) -> Result<String, String> {
    let ids = state.db.job_ids_for_query(&query)?;
    start_fit_batch(app, state, ids).await
}

#[tauri::command]
pub async fn start_fit_batch(
    app: AppHandle,
    state: State<'_, AppState>,
    job_ids: Vec<String>,
) -> Result<String, String> {
    distribution::require_privacy(&state)?;
    let mut seen = HashSet::new();
    let ids = job_ids
        .into_iter()
        .filter(|id| seen.insert(id.clone()))
        .collect::<Vec<_>>();
    if ids.is_empty() {
        return Err("当前筛选结果中没有可分析岗位。".into());
    }
    state
        .db
        .active_resume()?
        .ok_or_else(|| "请先导入主简历。".to_string())?;
    let task = new_task("fit", &format!("批量分析 {} 个岗位", ids.len()));
    if !state.db.reserve_task(&task)? {
        return Err("已有批量匹配任务正在排队或运行。".into());
    }
    emit_task(&app, &task);
    let task_id = task.id.clone();
    let db = state.db.clone();
    tauri::async_runtime::spawn(async move {
        let mut task = task;
        let total = ids.len();
        let mut outcome = FitBatchResult::default();
        for (index, id) in ids.iter().enumerate() {
            update_task(
                &app,
                &db,
                &mut task,
                "running",
                5 + ((index as i64) * 90 / total as i64),
                &format!("正在分析 {}/{}", index + 1, total),
                None,
            );
            match analyze_job_internal(&db, id, false).await {
                Ok(result) if result.cache_hit => outcome.cached += 1,
                Ok(result) if result.source == "llm" => outcome.ai += 1,
                Ok(_) => outcome.local += 1,
                Err(error) => outcome.failures.push(FitBatchFailure {
                    job_id: id.clone(),
                    reason: safe_fit_failure_reason(&error).into(),
                }),
            }
        }
        let failed = outcome.failures.len();
        let message = format!(
            "AI {} · 本地基础 {} · 缓存跳过 {} · 失败 {failed}",
            outcome.ai, outcome.local, outcome.cached
        );
        task.fit_batch_result = Some(outcome);
        update_task(
            &app,
            &db,
            &mut task,
            if failed == total {
                "failed"
            } else {
                "completed"
            },
            100,
            &message,
            if failed > 0 {
                Some(format!("{failed} 个岗位未能保存分析结果"))
            } else {
                None
            },
        );
    });
    Ok(task_id)
}

fn safe_fit_failure_reason(error: &str) -> &'static str {
    match error {
        "岗位不存在。" | "岗位不存在或已被删除。" => "岗位已删除或不存在。",
        "请先导入主简历。" => "主简历暂不可用。",
        "匹配条件已变更，请重新分析。" => "岗位、主简历或模型在分析期间发生变更。",
        _ => "读取数据或保存分析结果失败。",
    }
}

#[tauri::command]
pub async fn retry_fit_batch(
    app: AppHandle,
    state: State<'_, AppState>,
    task_id: String,
) -> Result<FitBatchRetryResult, String> {
    distribution::require_privacy(&state)?;
    let task = state
        .db
        .task_by_id(&task_id)?
        .filter(|task| task.kind == "fit" && matches!(task.state.as_str(), "completed" | "failed"))
        .ok_or_else(|| "找不到已结束的批量匹配任务。".to_string())?;
    let failures = task
        .fit_batch_result
        .map(|outcome| outcome.failures)
        .unwrap_or_default();
    if failures.is_empty() {
        return Err("该任务没有可重试的失败项。".into());
    }
    let mut skipped = 0;
    let mut ids = Vec::new();
    for failure in failures {
        if state.db.job_exists(&failure.job_id)? {
            ids.push(failure.job_id);
        } else {
            skipped += 1;
        }
    }
    let task_id = if ids.is_empty() {
        None
    } else {
        Some(start_fit_batch(app, state, ids).await?)
    };
    Ok(FitBatchRetryResult { task_id, skipped })
}
