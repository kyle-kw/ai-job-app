use crate::models::{AiProviderConfig, ProviderTestResult};
use crate::{deepseek, secrets};
use keyring::Entry;
use reqwest::{redirect::Policy, Client, Url};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;
use std::time::Instant;

const KEYRING_SERVICE: &str = "io.github.aijobapp";
const LEGACY_KEYRING_SERVICES: [&str; 2] = ["io.github.kylekw.aijobapp", "com.localfirst.aijobapp"];

#[derive(Debug, Deserialize)]
struct ChatResponse {
    choices: Vec<ChatChoice>,
}

#[derive(Debug, Deserialize)]
struct ChatChoice {
    message: ChatMessage,
    finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ChatMessage {
    content: Value,
}

pub fn store_secret(provider_id: &str, api_key: &str) -> Result<String, String> {
    let entry = Entry::new(KEYRING_SERVICE, provider_id).map_err(|error| error.to_string())?;
    entry
        .set_password(api_key)
        .map_err(|error| error.to_string())?;
    Ok(format!("keychain://{provider_id}"))
}

pub fn load_secret(provider: &AiProviderConfig) -> Result<String, String> {
    if let Some(key) = provider
        .api_key
        .as_ref()
        .filter(|key| !key.trim().is_empty())
    {
        return Ok(key.clone());
    }
    let entry = Entry::new(KEYRING_SERVICE, &provider.id).map_err(|error| error.to_string())?;
    entry
        .get_password()
        .map_err(|_| "未找到 API Key，请在设置中重新填写。".to_string())
}

pub fn secret_available(provider: &AiProviderConfig) -> bool {
    load_secret(provider).is_ok()
}

pub fn delete_secret(provider_id: &str) -> Result<(), String> {
    let entry = Entry::new(KEYRING_SERVICE, provider_id).map_err(|error| error.to_string())?;
    match entry.delete_credential() {
        Ok(()) => Ok(()),
        Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

pub fn migrate_legacy_secret(provider_id: &str) -> Result<bool, String> {
    let current = Entry::new(KEYRING_SERVICE, provider_id).map_err(|error| error.to_string())?;
    match current.get_password() {
        Ok(_) => return Ok(false),
        Err(keyring::Error::NoEntry) => {}
        Err(error) => return Err(error.to_string()),
    }
    for service in LEGACY_KEYRING_SERVICES {
        let legacy = Entry::new(service, provider_id).map_err(|error| error.to_string())?;
        let password = match legacy.get_password() {
            Ok(password) => password,
            Err(keyring::Error::NoEntry) => continue,
            Err(error) => return Err(error.to_string()),
        };
        current
            .set_password(&password)
            .map_err(|error| error.to_string())?;
        return Ok(true);
    }
    Ok(false)
}

pub fn delete_legacy_secret(provider_id: &str) -> Result<(), String> {
    for service in LEGACY_KEYRING_SERVICES {
        let entry = Entry::new(service, provider_id).map_err(|error| error.to_string())?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    Ok(())
}

pub async fn test(provider: &AiProviderConfig) -> Result<ProviderTestResult, String> {
    if provider.base_url.trim().is_empty() || provider.model.trim().is_empty() {
        return Err("请填写 Base URL 和模型名。".into());
    }
    validate_base_url(provider)?;
    let key = load_secret(provider)?;
    let started = Instant::now();
    // Connection verification only requires structured JSON output.
    // Image/vision capability is optional and never required to pass the test.
    let value: Value = chat_json(
        provider,
        &key,
        "You are a connectivity tester. Return JSON only.",
        r#"Return exactly this JSON object: {"ok":true,"message":"connected"}"#,
    )
    .await?;
    let structured = value.get("ok").and_then(Value::as_bool) == Some(true);
    let (vision_supported, vision_message) =
        if structured && provider.kind == "deepseek" && provider.model == deepseek::PRO {
            (false, "V4 Pro 仅支持文本，扫描件请选择 Flash".into())
        } else if structured {
            match test_vision(provider, &key).await {
                Ok(true) => (true, "支持扫描件识别".to_string()),
                Ok(false) => (false, "未通过图片探测（可选，不影响连接验证）".to_string()),
                Err(error) => (false, format!("未检测图片能力（可选）：{}", redact(&error))),
            }
        } else {
            (false, "未检测图片能力（连接验证不要求）".to_string())
        };
    Ok(ProviderTestResult {
        ok: structured,
        message: if structured {
            "连接成功，结构化输出正常".into()
        } else {
            "模型已响应，但结构化输出未通过".into()
        },
        latency_ms: started.elapsed().as_millis() as i64,
        structured_output: structured,
        vision_supported,
        vision_message,
    })
}

const VISION_PROBE_PNG_BASE64: &str = "iVBORw0KGgoAAAANSUhEUgAAANwAAABQCAYAAAByKBsiAAAAAXNSR0IArs4c6QAAAARnQU1BAACxjwv8YQUAAAAJcEhZcwAADsMAAA7DAcdvqGQAAAVOSURBVHhe7ZntdSoxDAVTHgVRDr2klXTCW5LwwqJr+8q7KJwwc45+gb9kjW2StzMAlIFwAIUgHEAhCAdQCMIBFIJwAIUgHEAhCAdQCMIBFIJwAIUgHEAhCAdQCMIBFIJwAIUgHEAhCAdQCMIBFIJwAIUgHEAhCAdQCMIBFIJwAIUgHEAhCAdQCMIBFIJwAIUgHEAhE8J9nE+Ht/Pb220czqeP74+H9NqLz47vn626vB/Xbe5i3MXkuN98nA7rtqvI5OaylNjHzPwPmUHvUHNwozvXj9P5INpsmWvoM7Fvv8HUDacKzE6aSvrhtJTM54epwu8Xeoz2HOeEyxamkyPZ5//8tHh24UR+Q+QOpithrn9RuL40fZQkPznyCz8r2zV0IWaFez8fb7+biUGeWsXeF+i5hfP7S0qnXjZ/UjhVoFayVLvjUr5XzMIfPCH7oeaZEW6DbNfoSNcuzl5+n0Q4ta7sXpkHd7PfvyncssUzz0p1M64S5BW+LAiZaCW4+q4rXKO/S8hC6cgp+x8Ue6ONmtcW4SzCXt4enD/E9QwOWOPgnsvRczAtnJRncDr1n5MXnMKPRZx9bsV5OuMuyFPVuNkT7Ua3i66nauHieHpeca/C90Qd6b4WnNuy2fg5mBduIRZH7tkTT0Wn8LPCOTjjqvl3iuMO+ZtTNB4Jpw+1OLdHChfW0kvCSihxC5rC2b/Z3Q35JTYJp06c5kaLxMbvzha+cct0McaduNHXqOdlLMChcEs4eXuYcCEP+ilpE2pI96dfR069PBfbhFNF1CjCmDAliZfAXlHO5dsYN3O4NHBeBOE7h0MUPbSrE+5+fpvGSeR0VT//a+zlhPOKSCbGfBrJBKrbRoWd/PG4+oT9/tDE6SMKt+RJ/XZZNSwSbqfbTeXhEr05f7YJNfOCwlmnlPWcvJBIoCrCTvQLcDyud7AMMHIlhVPzW+JnijXC7XW77ZLLT15ROONZGU+0VoKTCXRvupvQ3T27cAtqrf/zXCDcTrebzPVN5Hx5SeFGxSiSEp4GVyYTmBQvFuN43F8XbkE9xb7ax/nvLVwYe6fCVmvyu35R4bqFJGRo52SHBFpPzXtZxuNuK4wvnD56wi2fir90XtZiCGfkpb2eOG527T1CXpoH8j2vKlznWRmLrPcU2TmBnZtvXZDGuMbtNMK5JfvCLShxjqfHChfabvxXwD1hn9zXw8sK1yqmbEIelUBxIKz6NcZV8ton8QV1O8XCHQq3EHMdY0/hwni77MkNqVfQLS8snNrQw/GYTOQogfMJ7heN06/4zhLuLaeek2rujnC9m/sa+wkX1+2u2VrLBYSbQZ3g9zF6iowTOPdbaocb7kKjaEfjS9ka7dwibfV5DVeKIdPPPTVH3TasmSelx/YiMBLYOt1bibYkcTdOfO8aUozOIdSYr30rDA643YQL+Uv8fpN7tZZJ1kxzzfe8uHBNGT7DObW8BMYTMRlhQzMb59zko2gXrS/cQueZuJdwQQhbhi9m9sp35tWFUwm4hrVRbgI74wxDiZ/duA3SDfKQEm6hVdB7CZedTySXq9y8X164JQWNZ6WXyFwC86dn62aZ27js+E4O0gXeeFU8TLipgvaky88Z4RoF8NgfwaPfjuM+Nm5c9y+A7tq/mLlR1Pr3EW7ngs7+/h6CcADQAeEACkE4gEIQDqAQhAMoBOEACkE4gEIQDqAQhAMoBOEACkE4gEIQDqAQhAMoBOEACkE4gEIQDqAQhAMoBOEACkE4gEIQDqAQhAMoBOEACkE4gEIQDqAQhAMoBOEACkE4gEIQDqAQhAMoBOEAyjif/wEVqgfKZ+5UfAAAAABJRU5ErkJggg==";

async fn test_vision(provider: &AiProviderConfig, api_key: &str) -> Result<bool, String> {
    let content = json!([
        {"type":"text","text":"Read the exact code in this image. Return JSON only: {\"vision\":\"the code\"}."},
        {"type":"image_url","image_url":{"url":format!("data:image/png;base64,{VISION_PROBE_PNG_BASE64}")}}
    ]);
    let value = chat_json_with_content(
        provider,
        api_key,
        "You test image-reading capability and return JSON only.",
        content,
    )
    .await?;
    Ok(value
        .get("vision")
        .and_then(Value::as_str)
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("VISION-731")))
}

pub async fn transcribe_resume_page(
    provider: &AiProviderConfig,
    image_data_url: &str,
    page_number: usize,
) -> Result<String, String> {
    let key = load_secret(provider)?;
    let content = json!([
        {"type":"text","text":format!("Transcribe resume page {page_number} exactly in reading order. Preserve names, dates, numbers, links, headings, bullets, and table cell text. Do not summarize or infer. Return JSON only as {{\"text\":\"...\"}}.")},
        {"type":"image_url","image_url":{"url":image_data_url}}
    ]);
    let value = chat_json_with_content(
        provider,
        &key,
        "You are a precise resume OCR transcriber. Never add text not visible in the image.",
        content,
    )
    .await?;
    value
        .get("text")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| "视觉模型未返回页面文字。".to_string())
}

pub async fn run_skill<T: DeserializeOwned>(
    provider: &AiProviderConfig,
    system_prompt: &str,
    input: &Value,
) -> Result<T, String> {
    let key = load_secret(provider)?;
    let user = format!(
        "Use the following input. Return only one JSON object matching the output contract in the skill.\n\n{}",
        serde_json::to_string_pretty(input).map_err(|error| error.to_string())?
    );
    let value = chat_json(provider, &key, system_prompt, &user).await?;
    serde_json::from_value(value).map_err(|error| format!("模型输出不符合 Skill 合约：{error}"))
}

async fn chat_json(
    provider: &AiProviderConfig,
    api_key: &str,
    system: &str,
    user: &str,
) -> Result<Value, String> {
    chat_json_with_content(provider, api_key, system, Value::String(user.to_string())).await
}

const DEFAULT_TEMPERATURE: f64 = 0.2;
const DEFAULT_MAX_TOKENS: u32 = 3000;
const MAX_TEMPERATURE: f64 = 1.0;
const MIN_MAX_TOKENS: u32 = 1000;
const MAX_MAX_TOKENS: u32 = 64_000;

/// Resolve temperature to (0, 1]. Unset → 0.2.
fn resolve_temperature(provider: &AiProviderConfig) -> f64 {
    let value = provider.temperature.unwrap_or(DEFAULT_TEMPERATURE);
    if !value.is_finite() || value <= 0.0 {
        return DEFAULT_TEMPERATURE;
    }
    value.min(MAX_TEMPERATURE)
}

/// Apply the application token range to the provider-specific default.
fn resolve_max_tokens(provider: &AiProviderConfig) -> u32 {
    let default = if provider.kind == "deepseek" {
        deepseek::MAX_TOKENS_DEFAULT
    } else {
        DEFAULT_MAX_TOKENS
    };
    provider
        .max_tokens
        .unwrap_or(default)
        .clamp(MIN_MAX_TOKENS, MAX_MAX_TOKENS)
}

/// Build the Chat Completions JSON body.
///
/// When `reasoning_effort` is set (non-empty after trim), the field is sent and
/// `temperature` is omitted (many reasoning models reject temperature).
/// When unset, `temperature` is sent using the configured or default value.
fn build_chat_body(provider: &AiProviderConfig, system: &str, user_content: Value) -> Value {
    let mut body = json!({
        "model": provider.model,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": user_content}
        ],
        "response_format": {"type": "json_object"}
    });
    let effort = provider
        .reasoning_effort
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let Some(map) = body.as_object_mut() {
        if provider.kind == "deepseek" {
            map.insert("max_tokens".into(), json!(resolve_max_tokens(provider)));
            map.insert(
                "thinking".into(),
                json!({"type": if effort.is_some() { "enabled" } else { "disabled" }}),
            );
        } else {
            map.insert(
                "max_completion_tokens".into(),
                json!(resolve_max_tokens(provider)),
            );
        }
        if let Some(effort) = effort {
            map.insert("reasoning_effort".into(), Value::String(effort.to_string()));
        } else {
            map.insert("temperature".into(), json!(resolve_temperature(provider)));
        }
    }
    body
}

async fn chat_json_with_content(
    provider: &AiProviderConfig,
    api_key: &str,
    system: &str,
    user_content: Value,
) -> Result<Value, String> {
    let response = chat_request(provider, api_key, system, user_content)?
        .send()
        .await
        .map_err(|error| {
            if provider.kind == "deepseek" && error.is_timeout() {
                "DeepSeek 请求超时，请稍后重试或降低思考强度。".to_string()
            } else {
                format!("无法连接模型服务：{error}")
            }
        })?;
    let status = response.status();
    if !status.is_success() && provider.kind == "deepseek" {
        // Never surface raw error bodies which may echo a credential or resume.
        return Err(deepseek::http_error(status.as_u16()));
    }
    let text = response.text().await.map_err(|error| error.to_string())?;
    if !status.is_success() {
        return Err(format!("模型服务返回 {status}：{}", redact(&text)));
    }
    parse_chat_response(&text)
}

fn chat_request(
    provider: &AiProviderConfig,
    api_key: &str,
    system: &str,
    user_content: Value,
) -> Result<reqwest::RequestBuilder, String> {
    let base_url = validate_base_url(provider)?;
    if provider.kind == "deepseek" && provider.model == deepseek::PRO && user_content.is_array() {
        return Err("V4 Pro 不支持图片，请使用 DeepSeek Flash。".into());
    }
    let endpoint = Url::parse(&format!(
        "{}/chat/completions",
        base_url.as_str().trim_end_matches('/')
    ))
    .map_err(|_| "Invalid Base URL endpoint".to_string())?;
    let body = build_chat_body(provider, system, user_content);
    let timeout = if provider.kind == "deepseek" { 180 } else { 60 };
    Ok(Client::builder()
        .timeout(Duration::from_secs(timeout))
        .redirect(Policy::none())
        .build()
        .map_err(|error| format!("无法创建模型客户端：{error}"))?
        .post(endpoint)
        .bearer_auth(api_key)
        .header("Content-Type", "application/json")
        .json(&body))
}

fn parse_chat_response(text: &str) -> Result<Value, String> {
    let parsed: ChatResponse =
        serde_json::from_str(text).map_err(|error| format!("无法解析模型响应：{error}"))?;
    let choice = parsed
        .choices
        .into_iter()
        .next()
        .ok_or_else(|| "模型没有返回内容。".to_string())?;
    match choice.finish_reason.as_deref() {
        Some("length") => return Err("模型输出被截断，请提高 Max tokens 或降低思考强度。".into()),
        Some("content_filter") => return Err("模型服务未能返回此内容，请检查输入。".into()),
        _ => {}
    }
    match choice.message.content {
        Value::Null => Err("模型返回空内容，请稍后重试。".into()),
        Value::String(text) if text.trim().is_empty() => Err("模型返回空内容，请稍后重试。".into()),
        Value::String(text) => parse_json_content(&text),
        value if value.is_object() => Ok(value),
        _ => Err("模型返回了不支持的内容格式。".into()),
    }
}

fn parse_json_content(content: &str) -> Result<Value, String> {
    let trimmed = content
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    if let Ok(value) = serde_json::from_str(trimmed) {
        return Ok(value);
    }
    let start = trimmed
        .find('{')
        .ok_or_else(|| "模型输出中没有 JSON 对象。".to_string())?;
    let end = trimmed
        .rfind('}')
        .ok_or_else(|| "模型输出中的 JSON 不完整。".to_string())?;
    serde_json::from_str(&trimmed[start..=end]).map_err(|error| format!("模型 JSON 无效：{error}"))
}

pub(crate) fn redact(value: &str) -> String {
    secrets::redact(value)
}

pub(crate) fn validate_base_url(provider: &AiProviderConfig) -> Result<Url, String> {
    deepseek::validate(provider)?;
    let url = Url::parse(provider.base_url.trim())
        .map_err(|_| "Base URL must be a complete HTTP or HTTPS URL.".to_string())?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err("Base URL only supports HTTP or HTTPS.".into());
    }
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("Base URL cannot contain credentials, query parameters, or fragments.".into());
    }
    if url.scheme() == "http" && !provider.allow_insecure_http {
        return Err(
            "HTTP sends the API Key in plaintext. Explicitly allow insecure HTTP first.".into(),
        );
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deepseek_request_uses_official_endpoint_auth_and_json_mode() {
        let provider = deepseek::preset();
        let request = chat_request(&provider, "test-key", "Return JSON only.", json!("ping"))
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(
            request.url().as_str(),
            "https://api.deepseek.com/chat/completions"
        );
        assert_eq!(request.method(), reqwest::Method::POST);
        assert_eq!(request.headers()["authorization"], "Bearer test-key");
        let body: Value =
            serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
        assert_eq!(body["model"], "deepseek-flash");
        assert_eq!(body["response_format"]["type"], "json_object");
        assert_eq!(body["thinking"]["type"], "disabled");
        assert_eq!(body["max_tokens"], 8192);
        assert_eq!(body["temperature"], 0.2);
        assert!(body.get("max_completion_tokens").is_none());
        assert!(body.get("reasoning_effort").is_none());
        assert!(!body.to_string().contains("test-key"));
    }

    #[test]
    fn deepseek_thinking_omits_sampling_and_pro_rejects_images() {
        let mut provider = deepseek::preset();
        let image = json!([{"type":"image_url","image_url":{"url":"data:image/png;base64,AA=="}}]);
        assert!(chat_request(&provider, "test-key", "sys", image.clone()).is_ok());
        provider.model = deepseek::PRO.into();
        assert!(chat_request(&provider, "test-key", "sys", image).is_err());
        provider.max_tokens = Some(16000);
        for effort in ["low", "high", "max"] {
            provider.reasoning_effort = Some(effort.into());
            let body = build_chat_body(&provider, "sys", json!("user"));
            assert_eq!(body["thinking"]["type"], "enabled");
            assert_eq!(body["reasoning_effort"], effort);
            assert_eq!(body["max_tokens"], 16000);
            assert!(body.get("temperature").is_none());
            assert!(validate_base_url(&provider).is_ok());
        }
    }

    #[test]
    fn deepseek_response_uses_final_output_and_handles_empty_or_truncated_json() {
        let response = |reason: &str, text: &str| {
            json!({"choices":[{
                "message":{"content":text, "reasoning_content":"ignore"},
                "finish_reason":reason
            }]})
            .to_string()
        };
        assert_eq!(
            parse_chat_response(&response("stop", r#"{"ok":true}"#)).unwrap(),
            json!({"ok":true})
        );
        assert!(parse_chat_response(&response("stop", "  "))
            .unwrap_err()
            .contains("空内容"));
        assert!(parse_chat_response(&response("length", "{}"))
            .unwrap_err()
            .contains("截断"));
        assert!(parse_chat_response(&response("content_filter", "{}")).is_err());
        assert!(parse_chat_response("not json").is_err());
        assert!(parse_chat_response(r#"{"choices":[]}"#).is_err());
    }

    #[test]
    fn deepseek_reports_actionable_failures_without_echoing_server_data() {
        for (code, hint) in [
            (401, "认证失败"),
            (402, "余额不足"),
            (422, "请求格式"),
            (429, "频繁"),
            (503, "暂时不可用"),
        ] {
            let error = deepseek::http_error(code);
            assert!(error.contains(hint));
            assert!(error.contains(&code.to_string()));
        }
    }

    #[test]
    fn extracts_json_from_fenced_content() {
        let value = parse_json_content("```json\n{\"ok\":true}\n```").unwrap();
        assert_eq!(value["ok"], true);
    }

    #[test]
    fn redacts_common_key_prefixes() {
        assert!(!redact("failure sk-secret-value").contains("secret"));
    }

    fn sample_provider() -> AiProviderConfig {
        AiProviderConfig {
            id: "test".into(),
            kind: "custom".into(),
            name: "Test".into(),
            base_url: "https://example.com/v1".into(),
            model: "model".into(),
            allow_insecure_http: false,
            api_key: None,
            api_key_ref: None,
            is_default: true,
            verified: false,
            vision_verified: false,
            last_tested_at: None,
            last_test_error: None,
            reasoning_effort: None,
            temperature: None,
            max_tokens: None,
        }
    }

    #[test]
    fn validates_provider_url_security_policy() {
        let mut provider = sample_provider();
        assert!(validate_base_url(&provider).is_ok());
        provider.base_url = "http://192.168.1.20:11434/v1".into();
        assert!(validate_base_url(&provider).is_err());
        provider.allow_insecure_http = true;
        assert!(validate_base_url(&provider).is_ok());
        provider.base_url = "file:///tmp/key".into();
        assert!(validate_base_url(&provider).is_err());
        provider.base_url = "https://user:pass@example.com/v1?x=1".into();
        assert!(validate_base_url(&provider).is_err());
    }

    #[test]
    fn chat_body_without_reasoning_effort_keeps_temperature() {
        let provider = sample_provider();
        let body = build_chat_body(&provider, "sys", Value::String("user".into()));
        assert_eq!(body["temperature"], 0.2);
        assert!(body.get("reasoning_effort").is_none());
        assert_eq!(body["model"], "model");
        assert_eq!(body["max_completion_tokens"], 3000);
    }

    #[test]
    fn chat_body_with_reasoning_effort_omits_temperature() {
        let mut provider = sample_provider();
        provider.reasoning_effort = Some("high".into());
        let body = build_chat_body(&provider, "sys", Value::String("user".into()));
        assert_eq!(body["reasoning_effort"], "high");
        assert!(body.get("temperature").is_none());
    }

    #[test]
    fn chat_body_treats_blank_reasoning_effort_as_unset() {
        let mut provider = sample_provider();
        provider.reasoning_effort = Some("   ".into());
        let body = build_chat_body(&provider, "sys", Value::String("user".into()));
        assert_eq!(body["temperature"], 0.2);
        assert!(body.get("reasoning_effort").is_none());
    }

    #[test]
    fn chat_body_uses_configured_temperature_and_max_tokens() {
        let mut provider = sample_provider();
        provider.temperature = Some(0.7);
        provider.max_tokens = Some(8000);
        let body = build_chat_body(&provider, "sys", Value::String("user".into()));
        assert_eq!(body["temperature"], 0.7);
        assert_eq!(body["max_completion_tokens"], 8000);
    }

    #[test]
    fn chat_body_clamps_temperature_and_max_tokens_to_allowed_range() {
        let mut provider = sample_provider();
        provider.temperature = Some(2.5);
        provider.max_tokens = Some(50);
        let body = build_chat_body(&provider, "sys", Value::String("user".into()));
        assert_eq!(body["temperature"], 1.0);
        assert_eq!(body["max_completion_tokens"], 1000);

        provider.temperature = Some(0.0);
        provider.max_tokens = Some(100_000);
        let body = build_chat_body(&provider, "sys", Value::String("user".into()));
        assert_eq!(body["temperature"], 0.2);
        assert_eq!(body["max_completion_tokens"], 64_000);
    }
}
