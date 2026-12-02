import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { backend } from '#lib/services/backend';
import type { BeforeNavigate } from '$app/navigation';
import { mockSnapshot } from '#lib/mock-data';
import { snapshot } from '#lib/stores/app';
import ResumePage from './+page.svelte';

const navigation = vi.hoisted(() => ({
  callback: null as ((navigation: BeforeNavigate) => void) | null,
  goto: vi.fn().mockResolvedValue(undefined)
}));
const desktop = vi.hoisted(() => ({
  close: null as ((event: { preventDefault: () => void }) => void) | null,
  unlisten: vi.fn()
}));
vi.mock('$app/navigation', () => ({
  beforeNavigate: (callback: (navigation: BeforeNavigate) => void) => {
    navigation.callback = callback;
  },
  goto: navigation.goto,
  replaceState: vi.fn()
}));
vi.mock('@tauri-apps/api/window', () => ({
  getCurrentWindow: () => ({
    onCloseRequested: async (handler: NonNullable<typeof desktop.close>) => {
      desktop.close = handler;
      return desktop.unlisten;
    }
  })
}));

afterEach(() => {
  cleanup();
  desktop.close = null;
  navigation.goto.mockClear();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

function navigateToReports() {
  const cancel = vi.fn();
  navigation.callback?.({
    from: null,
    to: {
      url: new URL('/reports', window.location.href),
      params: {},
      route: { id: '/reports' },
      scroll: null
    },
    type: 'goto',
    shallow: false,
    willUnload: false,
    complete: Promise.resolve(),
    cancel
  });
  return cancel;
}

describe('resume version synchronization', () => {
  it('adopts a newer version with the same resume id when the draft is clean', async () => {
    snapshot.set(structuredClone(mockSnapshot));
    render(ResumePage);

    snapshot.update((state) => ({
      ...state,
      resume: state.resume
        ? { ...state.resume, version: state.resume.version + 1, headline: '后台导入的新标题' }
        : null
    }));

    await waitFor(() => expect(screen.getByLabelText('职业标题')).toHaveValue('后台导入的新标题'));
    expect(screen.getByRole('button', { name: '已保存' })).toBeDisabled();
  });

  it('preserves local edits and blocks stale saves when a newer version arrives', async () => {
    snapshot.set(structuredClone(mockSnapshot));
    render(ResumePage);
    const headline = screen.getByLabelText('职业标题');
    await fireEvent.input(headline, { target: { value: '尚未保存的本地标题' } });

    snapshot.update((state) => ({
      ...state,
      resume: state.resume
        ? { ...state.resume, version: state.resume.version + 1, headline: '后台导入的新标题' }
        : null
    }));

    expect(headline).toHaveValue('尚未保存的本地标题');
    expect(await screen.findByRole('alert')).toHaveTextContent('检测到新的简历版本');
    expect(screen.getByRole('button', { name: '保存修改' })).toBeDisabled();

    await fireEvent.click(screen.getByRole('button', { name: '载入最新版本' }));
    await waitFor(() => expect(screen.getByLabelText('职业标题')).toHaveValue('后台导入的新标题'));
  });
  it('blocks dirty navigation, keeps edits on cancel, and replays an explicit discard', async () => {
    snapshot.set(structuredClone(mockSnapshot));
    render(ResumePage);
    const headline = screen.getByLabelText('职业标题');
    expect(navigateToReports()).not.toHaveBeenCalled();
    await fireEvent.input(headline, { target: { value: '待保存的标题' } });
    expect(navigateToReports()).toHaveBeenCalledOnce();
    expect(await screen.findByRole('alertdialog')).toBeInTheDocument();
    await fireEvent.click(screen.getByRole('button', { name: '继续编辑' }));
    expect(headline).toHaveValue('待保存的标题');
    expect(navigation.goto).not.toHaveBeenCalled();

    navigateToReports();
    await fireEvent.click(await screen.findByRole('button', { name: '放弃修改' }));
    expect(navigation.goto).toHaveBeenCalledOnce();
    expect(navigation.goto.mock.calls[0][0].pathname).toBe('/reports');
  });

  it('keeps the draft on save failure and leaves only after a successful save', async () => {
    snapshot.set(structuredClone(mockSnapshot));
    const save = vi
      .spyOn(backend, 'saveResume')
      .mockRejectedValueOnce(new Error('保存失败'))
      .mockImplementation(async (resume) => ({ ...resume, version: resume.version + 1 }));
    vi.spyOn(backend, 'bootstrap').mockResolvedValue(structuredClone(mockSnapshot));
    render(ResumePage);
    const headline = screen.getByLabelText('职业标题');
    await fireEvent.input(headline, { target: { value: '本地编辑' } });
    navigateToReports();
    await fireEvent.click(await screen.findByRole('button', { name: '保存并离开' }));
    expect(await screen.findByText('保存失败')).toBeInTheDocument();
    expect(headline).toHaveValue('本地编辑');
    expect(navigation.goto).not.toHaveBeenCalled();

    navigateToReports();
    await fireEvent.click(await screen.findByRole('button', { name: '保存并离开' }));
    await waitFor(() => expect(navigation.goto).toHaveBeenCalledOnce());
    expect(save).toHaveBeenCalledWith(expect.objectContaining({ headline: '本地编辑' }));
  });

  it('holds a desktop window close request while the user keeps editing', async () => {
    vi.stubGlobal('__TAURI_INTERNALS__', {});
    const exit = vi.spyOn(backend, 'exitApp').mockResolvedValue(undefined);
    snapshot.set(structuredClone(mockSnapshot));
    const view = render(ResumePage);
    const headline = screen.getByLabelText('职业标题');
    await fireEvent.input(headline, { target: { value: '关窗时未保存' } });

    const preventDefault = vi.fn();
    desktop.close?.({ preventDefault });
    expect(preventDefault).toHaveBeenCalledOnce();
    await fireEvent.click(await screen.findByRole('button', { name: '继续编辑' }));
    expect(headline).toHaveValue('关窗时未保存');
    expect(exit).not.toHaveBeenCalled();

    desktop.close?.({ preventDefault });
    await fireEvent.click(await screen.findByRole('button', { name: '放弃修改' }));
    expect(exit).toHaveBeenCalledOnce();
    view.unmount();
    expect(desktop.unlisten).toHaveBeenCalled();
  });
});
