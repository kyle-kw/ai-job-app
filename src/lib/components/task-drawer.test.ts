import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { backend } from '#lib/services/backend';
import { mockSnapshot } from '#lib/mock-data';
import { snapshot } from '#lib/stores/app';
import TaskDrawer from './TaskDrawer.svelte';

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe('TaskDrawer accessibility', () => {
  it('exposes modal semantics and closes with Escape', async () => {
    snapshot.set(structuredClone(mockSnapshot));
    render(TaskDrawer, { open: true });
    expect(screen.getByRole('dialog', { name: '任务中心' })).toHaveAttribute('aria-modal', 'true');
    await fireEvent.keyDown(document, { key: 'Escape' });
    await waitFor(() =>
      expect(screen.queryByRole('dialog', { name: '任务中心' })).not.toBeInTheDocument()
    );
  });
  it('shows partial completion and retries through the original task identifier', async () => {
    const state = structuredClone(mockSnapshot);
    state.tasks = [
      {
        id: 'fit-with-failure',
        kind: 'fit',
        title: '批量分析 3 个岗位',
        state: 'completed',
        progress: 100,
        message: '本地基础 2 · 失败 1',
        logs: [],
        createdAt: '2026-12-02T00:00:00Z',
        updatedAt: '2026-12-02T00:01:00Z',
        fitBatchResult: {
          ai: 0,
          local: 2,
          cached: 0,
          failures: [{ jobId: 'job-1', reason: '保存失败。' }]
        }
      }
    ];
    snapshot.set(state);
    const retry = vi
      .spyOn(backend, 'retryFitBatch')
      .mockResolvedValue({ taskId: null, skipped: 1 });
    render(TaskDrawer, { open: true });
    expect(screen.getByText('部分完成')).toBeInTheDocument();
    await fireEvent.click(screen.getByRole('button', { name: /批量分析 3 个岗位/ }));
    expect(screen.getByRole('link', { name: '岗位 1' })).toHaveAttribute('href', '/jobs?job=job-1');
    await fireEvent.click(screen.getByRole('button', { name: '仅重试失败项' }));
    expect(retry).toHaveBeenCalledWith('fit-with-failure');
    expect(await screen.findByRole('status')).toHaveTextContent('已跳过 1 个已删除岗位');
  });
});
