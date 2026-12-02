<script lang="ts">
  import { onMount } from 'svelte';
  import {
    ArrowRight,
    BarChart3,
    Bot,
    BriefcaseBusiness,
    FileText,
    Search,
    ShieldCheck,
    Sparkles
  } from 'lucide-svelte';
  import { effectiveFitScore } from '#lib/fit';
  import FitScore from '#lib/components/FitScore.svelte';
  import JobSearchDialog from '#lib/components/JobSearchDialog.svelte';
  import MarkdownView from '#lib/components/MarkdownView.svelte';
  import { latestNonEmptyScrapeRun } from '#lib/scrape-history';
  import { createSearchSpec } from '#lib/search-spec';
  import { backend } from '#lib/services/backend';
  import { loading, snapshot, startScrape } from '#lib/stores/app';
  import type { JobPage, JobQuery, SearchSpec } from '#lib/types';

  let mounted = false;
  let loadedDashboardKey = '';
  let dashboardLoading = false;
  let dashboardError = '';
  let dashboardPage: JobPage | null = null;
  let newJobCount = 0;
  let dashboardRequestId = 0;
  let searchDialogOpen = false;
  let scraping = false;
  let searchSpec: SearchSpec = createSearchSpec();
  let toast = '';

  const emptyJobQuery = (onlyNew = false): JobQuery => ({
    query: '',
    minScore: 0,
    onlyNew,
    salary: '',
    companyScale: '',
    city: '',
    missingDescription: false,
    cursor: null
  });

  $: latestRun = latestNonEmptyScrapeRun($snapshot.scrapeRuns);
  $: topJobs = dashboardPage?.items.slice(0, 3) ?? [];
  $: scrapeTaskRunning =
    scraping ||
    $snapshot.tasks.some(
      (task) => task.kind === 'scrape' && (task.state === 'queued' || task.state === 'running')
    );
  $: dashboardKey = JSON.stringify({
    resume: [$snapshot.resume?.id, $snapshot.resume?.version, $snapshot.resume?.preferences],
    model: $snapshot.providers
      .filter((provider) => provider.isDefault && provider.verified)
      .map(({ id, baseUrl, model }) => [id, baseUrl, model]),
    tasks: $snapshot.tasks
      .filter(
        (task) =>
          ['scrape', 'job-detail-extraction', 'fit'].includes(task.kind) &&
          !['queued', 'running'].includes(task.state)
      )
      .map(({ id, updatedAt }) => [id, updatedAt])
  });
  $: if (mounted && !$loading && dashboardKey !== loadedDashboardKey) {
    loadedDashboardKey = dashboardKey;
    void loadDashboard();
  }

  onMount(() => {
    mounted = true;
    return () => {
      dashboardRequestId += 1;
    };
  });

  async function loadDashboard() {
    const requestId = ++dashboardRequestId;
    dashboardLoading = true;
    dashboardError = '';
    try {
      const [allJobs, newJobs] = await Promise.all([
        backend.listJobsPage(emptyJobQuery()),
        backend.listJobsPage(emptyJobQuery(true))
      ]);
      if (requestId !== dashboardRequestId) return;
      dashboardPage = allJobs;
      newJobCount = newJobs.total;
    } catch (error) {
      if (requestId === dashboardRequestId)
        dashboardError = error instanceof Error ? error.message : String(error);
    } finally {
      if (requestId === dashboardRequestId) dashboardLoading = false;
    }
  }

  function showToast(message: string) {
    toast = message;
    window.setTimeout(() => toast === message && (toast = ''), 2600);
  }

  function openSearchDialog() {
    searchSpec = createSearchSpec($snapshot.lastSearchSpec);
    searchDialogOpen = true;
  }

  async function runScrape() {
    if (scrapeTaskRunning) return;
    scraping = true;
    try {
      await startScrape(searchSpec);
      searchDialogOpen = false;
      showToast('抓取任务已启动，请勿关闭应用');
    } catch (error) {
      showToast(error instanceof Error ? error.message : String(error));
    } finally {
      scraping = false;
    }
  }
</script>

<div class="page-content max-w-[1240px]">
  {#if $loading}
    <div class="space-y-5">
      <div class="skeleton h-44 rounded-[24px]"></div>
      <div class="overview-grid grid grid-cols-3 gap-4">
        <div class="skeleton h-28 rounded-2xl"></div>
        <div class="skeleton h-28 rounded-2xl"></div>
        <div class="skeleton h-28 rounded-2xl"></div>
      </div>
      <div class="workspace-grid grid grid-cols-[minmax(0,1fr)_320px] gap-5">
        <div class="skeleton h-80 rounded-2xl"></div>
        <div class="skeleton h-80 rounded-2xl"></div>
      </div>
    </div>
  {:else}
    <section
      class="dashboard-hero relative overflow-hidden rounded-[24px] border px-7 py-7 shadow-panel"
      style="border-color: var(--line); background: linear-gradient(115deg, var(--panel) 0%, var(--brand-faint) 100%);"
    >
      <div class="dot-grid pointer-events-none absolute inset-y-0 right-0 w-[42%] opacity-40"></div>
      <div class="hero-content relative flex items-center justify-between gap-8">
        <div class="max-w-[720px]">
          <div
            class="mb-3 inline-flex items-center gap-2 rounded-full px-2.5 py-1 text-xs font-semibold"
            style="background: var(--brand-soft); color: var(--brand);"
          >
            <Sparkles size={13} />求职工作台
          </div>
          <h2 class="text-[29px] font-semibold tracking-[-0.04em]">
            {$snapshot.resume?.name ? `${$snapshot.resume.name}，欢迎回来` : '欢迎来到求职舱'}
          </h2>
          <p class="mt-2 text-sm leading-6 body-muted">
            {latestRun
              ? `最近完成“${latestRun.keyword} · ${latestRun.city}”岗位采集，优先核对下面的新机会。`
              : '从第一次岗位搜索开始，建立你的本地机会库并持续沉淀求职洞察。'}
          </p>
        </div>
        <button
          class="btn-primary shrink-0"
          disabled={scrapeTaskRunning}
          on:click={openSearchDialog}
          ><Search size={16} />{scrapeTaskRunning ? '岗位抓取中…' : '开始岗位搜索'}</button
        >
      </div>
    </section>

    <section class="overview-grid mt-5 grid grid-cols-3 gap-4" aria-label="求职进展概览">
      <article class="metric-card panel-flat p-5">
        <div class="flex items-center justify-between">
          <span class="grid h-10 w-10 place-items-center rounded-xl bg-brand-soft text-brand"
            ><BriefcaseBusiness size={19} /></span
          ><span class="chip">本地岗位库</span>
        </div>
        <p class="mt-5 text-3xl font-semibold">
          {dashboardLoading && !dashboardPage ? '—' : (dashboardPage?.total ?? 0)}
        </p>
        <p class="mt-1 text-xs body-muted">累计岗位</p>
      </article>
      <article class="metric-card panel-flat p-5">
        <div class="flex items-center justify-between">
          <span class="grid h-10 w-10 place-items-center rounded-xl bg-brand-soft text-brand"
            ><Sparkles size={19} /></span
          ><span class="chip-brand">待关注</span>
        </div>
        <p class="mt-5 text-3xl font-semibold">
          {dashboardLoading && !dashboardPage ? '—' : newJobCount}
        </p>
        <p class="mt-1 text-xs body-muted">新增岗位</p>
      </article>
      <article class="metric-card panel-flat p-5">
        <div class="flex items-center justify-between">
          <span class="grid h-10 w-10 place-items-center rounded-xl bg-brand-soft text-brand"
            ><BarChart3 size={19} /></span
          ><a href="/reports" class="text-xs font-semibold text-brand">打开报告</a>
        </div>
        <p class="mt-5 text-3xl font-semibold">{latestRun?.totalSeen ?? 0}</p>
        <p class="mt-1 truncate text-xs body-muted">
          {latestRun ? `最近抓取 · ${latestRun.keyword} · ${latestRun.city}` : '尚无成功抓取记录'}
        </p>
      </article>
    </section>

    {#if dashboardError}<div
        class="mt-5 flex items-center justify-between rounded-xl border px-4 py-3 text-xs text-danger"
        style="border-color: var(--danger); background: var(--danger-soft);"
      >
        <span>看板数据加载失败：{dashboardError}</span><button
          class="btn h-8"
          on:click={loadDashboard}>重试</button
        >
      </div>{/if}

    <section class="workspace-grid mt-5 grid grid-cols-[minmax(0,1fr)_320px] items-start gap-5">
      <article class="panel overflow-hidden">
        <div
          class="flex items-end justify-between gap-4 border-b px-5 py-4"
          style="border-color: var(--line);"
        >
          <div>
            <p class="eyebrow">优先处理</p>
            <h3 class="section-title mt-1">
              {$snapshot.resume && topJobs.some((job) => effectiveFitScore(job.fit) !== null)
                ? '与你最接近的机会'
                : '最近岗位'}
            </h3>
          </div>
          <a href="/jobs" class="flex items-center gap-1 text-xs font-semibold text-brand"
            >查看全部 <ArrowRight size={14} /></a
          >
        </div>
        {#if dashboardLoading && !dashboardPage}
          <div class="divide-y px-5" style="border-color: var(--line);">
            {#each [1, 2, 3] as _}<div class="flex items-center gap-4 py-5">
                <div class="skeleton h-12 w-12 rounded-xl"></div>
                <div class="min-w-0 flex-1 space-y-2">
                  <div class="skeleton h-4 w-1/2 rounded"></div>
                  <div class="skeleton h-3 w-2/3 rounded"></div>
                </div>
                <div class="skeleton h-5 w-20 rounded"></div>
              </div>{/each}
          </div>
        {:else if topJobs.length}
          <div class="divide-y" style="border-color: var(--line);">
            {#each topJobs as job}<a
                href={`/jobs?job=${job.id}`}
                class="opportunity-row group grid grid-cols-[auto_minmax(0,1fr)_auto] items-center gap-4 px-5 py-4 transition"
                >{#if $snapshot.resume || job.fit}<FitScore
                    score={$snapshot.resume ? effectiveFitScore(job.fit) : null}
                    needsUpdate={Boolean(job.fit)}
                    size="sm"
                  />{:else}<span
                    class="grid h-11 w-11 place-items-center rounded-xl bg-brand-soft text-brand"
                    ><BriefcaseBusiness size={18} /></span
                  >{/if}
                <div class="min-w-0">
                  <h4 class="truncate text-sm font-semibold group-hover:text-brand">{job.title}</h4>
                  <p class="mt-1 truncate text-xs body-muted">
                    {job.company} · {job.location.split('·')[0]} · {job.experience}
                  </p>
                </div>
                <div class="min-w-[112px] text-right">
                  <p class="truncate text-sm font-semibold text-brand">{job.salary}</p>
                  <p class="mt-1 text-[11px] body-muted">{job.degree}</p>
                </div></a
              >{/each}
          </div>
        {:else}
          <div class="p-10 text-center">
            <BriefcaseBusiness size={24} class="mx-auto text-brand" />
            <p class="mt-3 text-sm font-semibold">岗位库还是空的</p>
            <p class="mt-1 text-xs body-muted">开始第一次岗位搜索后，机会会显示在这里。</p>
          </div>
        {/if}
      </article>

      <aside class="panel overflow-hidden" aria-label="工作状态">
        <div class="border-b px-5 py-4" style="border-color: var(--line);">
          <p class="eyebrow">当前状态</p>
          <h3 class="section-title mt-1">简历与连接</h3>
        </div>
        <div class="p-5">
          <div class="rounded-xl p-4 surface-soft">
            <div class="flex items-start gap-3">
              <span class="grid h-9 w-9 shrink-0 place-items-center rounded-lg bg-panel text-brand"
                ><FileText size={17} /></span
              >
              <div class="min-w-0">
                <p class="text-sm font-semibold">
                  {$snapshot.resume?.name || '尚未建立主简历'}
                </p>
                <p class="mt-1 truncate text-[11px] body-muted">
                  {$snapshot.resume
                    ? `版本 ${$snapshot.resume.version} · ${$snapshot.resume.sourceFileName}`
                    : '创建后即可显示岗位匹配度'}
                </p>
              </div>
            </div>
            <a class="btn mt-3 h-9 w-full" href="/resume"
              >{$snapshot.resume ? '维护主简历' : '创建主简历'} <ArrowRight size={14} /></a
            >
          </div>

          <div class="my-5 divider"></div>
          <div class="space-y-3 text-xs">
            <div class="flex items-center justify-between gap-3">
              <span class="flex items-center gap-2 body-muted"
                ><ShieldCheck size={15} />BOSS 连接</span
              >
              {#if $snapshot.readiness.boss}
                <span class="font-semibold text-success">已就绪</span>
              {:else}
                <span>搜索时登录</span>
              {/if}
            </div>
            <div class="flex items-center justify-between gap-3">
              <span class="flex items-center gap-2 body-muted"><Bot size={15} />默认模型</span>
              {#if $snapshot.readiness.ai}
                <span class="font-semibold text-success">已验证</span>
              {:else}
                <span>未配置</span>
              {/if}
            </div>
          </div>

          <div class="my-5 divider"></div>
          <div>
            <p class="eyebrow">最近抓取</p>
            <p class="mt-2 truncate text-sm font-semibold">
              {latestRun ? `${latestRun.keyword} · ${latestRun.city}` : '暂无抓取记录'}
            </p>
            <p class="mt-1 text-[11px] body-muted">
              {latestRun ? `${latestRun.totalSeen} 个本地样本` : '完成搜索后将在这里显示进展'}
            </p>
          </div>
          <a class="btn mt-4 w-full" href="/settings#boss">管理连接 <ArrowRight size={14} /></a>
        </div>
      </aside>
    </section>

    {#if latestRun?.reportMarkdown}
      <section class="mt-6 panel p-6">
        <div class="mb-4 flex items-center justify-between">
          <div>
            <p class="eyebrow">最近一轮 · {latestRun.city}</p>
            <h3 class="section-title mt-1">本次岗位样本观察</h3>
          </div>
          <span class="chip"><BriefcaseBusiness size={13} />{latestRun.totalSeen} 个本地样本</span>
        </div>
        <MarkdownView source={latestRun.reportMarkdown} />
      </section>
    {/if}
  {/if}
</div>

<JobSearchDialog
  bind:open={searchDialogOpen}
  bind:searchSpec
  {scraping}
  {scrapeTaskRunning}
  bossReady={$snapshot.readiness.boss}
  onStart={runScrape}
/>
{#if toast}<div
    class="fixed bottom-6 left-1/2 z-[80] -translate-x-1/2 rounded-xl bg-[#1d2824] px-4 py-3 text-sm text-white shadow-xl"
  >
    {toast}
  </div>{/if}

<style>
  .metric-card {
    position: relative;
    overflow: hidden;
    transition:
      transform 160ms ease,
      border-color 160ms ease,
      box-shadow 160ms ease;
  }
  .metric-card::after {
    position: absolute;
    right: -24px;
    bottom: -36px;
    width: 96px;
    height: 96px;
    border-radius: 999px;
    background: var(--brand-faint);
    content: '';
  }
  .metric-card > * {
    position: relative;
    z-index: 1;
  }
  .metric-card:hover {
    transform: translateY(-2px);
    border-color: var(--brand);
    box-shadow: 0 12px 28px color-mix(in srgb, var(--brand) 10%, transparent);
  }
  .opportunity-row:hover {
    background: var(--brand-faint);
  }
  @media (max-width: 1120px) {
    .workspace-grid {
      grid-template-columns: minmax(0, 1fr) 300px;
    }
  }
  @media (max-width: 980px) {
    .hero-content {
      align-items: flex-start;
      flex-direction: column;
    }
    .workspace-grid {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  @media (max-width: 720px) {
    .overview-grid {
      grid-template-columns: minmax(0, 1fr);
    }
    .dashboard-hero {
      padding: 1.25rem;
    }
    .dashboard-hero .btn-primary {
      width: 100%;
    }
    .opportunity-row {
      grid-template-columns: auto minmax(0, 1fr);
    }
    .opportunity-row > :last-child {
      grid-column: 2;
      min-width: 0;
      text-align: left;
    }
  }
</style>
