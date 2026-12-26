import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { backend } from '#lib/services/backend';
import { mockSnapshot } from '#lib/mock-data';
import { snapshot } from '#lib/stores/app';
import SettingsPage from './+page.svelte';

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  document.documentElement.dataset.theme = 'forest';
});

function readySnapshot() {
  const value = structuredClone(mockSnapshot);
  value.providers[0].apiKeyRef = 'keychain://provider-xiaomi';
  return value;
}

describe('settings page', () => {
  it('connects to DeepSeek with a fixed URL, model-specific controls and isolated key', async () => {
    snapshot.set(readySnapshot());
    const keys = vi.spyOn(backend, 'openDeepSeekKeys').mockResolvedValue();
    const testProvider = vi.spyOn(backend, 'testProvider').mockResolvedValue({
      ok: true,
      message: '连接成功',
      latencyMs: 10,
      structuredOutput: true,
      visionSupported: false,
      visionMessage: '仅文本'
    });
    render(SettingsPage);
    await fireEvent.click(screen.getByRole('button', { name: /DeepSeek 官方 API/ }));
    expect(screen.getByText(/浏览器仅模拟连接/)).toBeInTheDocument();
    await fireEvent.click(screen.getByRole('button', { name: '获取 API Key' }));
    expect(keys).toHaveBeenCalledTimes(1);
    expect(screen.getByDisplayValue('https://api.deepseek.com')).toHaveAttribute('readonly');
    const testButton = screen.getByRole('button', { name: '测试连接' });
    expect(testButton).toBeDisabled();
    const input = screen.getByPlaceholderText('粘贴你的 API Key');
    await fireEvent.input(input, { target: { value: '  dummy-key  ' } });
    await fireEvent.change(screen.getByRole('combobox', { name: '模型' }), {
      target: { value: 'deepseek-v4-pro' }
    });
    const thinking = screen.getByRole('combobox', { name: '思考模式' });
    await fireEvent.change(thinking, { target: { value: 'high' } });
    expect(screen.getByRole('spinbutton', { name: 'Temperature' })).toBeDisabled();
    expect(screen.getByText(/V4 Pro 不会发送图片/)).toBeInTheDocument();
    await fireEvent.click(testButton);
    expect(testProvider).toHaveBeenCalledWith(
      expect.objectContaining({
        id: 'provider-deepseek',
        kind: 'deepseek',
        model: 'deepseek-v4-pro',
        baseUrl: 'https://api.deepseek.com',
        apiKey: 'dummy-key',
        isDefault: true,
        reasoningEffort: 'high'
      })
    );
    expect(await screen.findByText('连接成功')).toBeInTheDocument();
    await fireEvent.change(thinking, { target: { value: '' } });
    expect(screen.queryByText('连接成功')).not.toBeInTheDocument();
    expect(screen.getByRole('spinbutton', { name: 'Temperature' })).toBeEnabled();
    await fireEvent.click(screen.getByRole('button', { name: /自定义模型/ }));
    expect(screen.getByPlaceholderText('粘贴你的 API Key')).toHaveValue('');
    expect(screen.getByPlaceholderText('模型名称')).toBeInTheDocument();
  });

  it('keeps an existing verified default and reports a failed DeepSeek save', async () => {
    const ready = readySnapshot();
    ready.readiness.ai = true;
    ready.providers[0].verified = true;
    snapshot.set(ready);
    const save = vi
      .spyOn(backend, 'saveProvider')
      .mockRejectedValue('DeepSeek（HTTP 401）：认证失败');
    render(SettingsPage);
    await fireEvent.click(screen.getByRole('button', { name: /DeepSeek 官方 API/ }));
    expect(screen.getByText(/保存后仍使用原默认服务/)).toBeInTheDocument();
    await fireEvent.input(screen.getByPlaceholderText('粘贴你的 API Key'), {
      target: { value: 'invalid' }
    });
    await fireEvent.click(screen.getByRole('button', { name: '验证并保存' }));
    expect(await screen.findByText(/HTTP 401/)).toBeInTheDocument();
    expect(save).toHaveBeenCalledWith(
      expect.objectContaining({ isDefault: false, model: 'deepseek-flash' })
    );
    expect(ready.providers[0].isDefault).toBe(true);
  });

  it('opens GitHub Issues from the support action', async () => {
    snapshot.set(readySnapshot());
    const openGitHubIssues = vi.spyOn(backend, 'openGitHubIssues').mockResolvedValue();
    render(SettingsPage);

    await fireEvent.click(screen.getByRole('button', { name: 'GitHub Issues 支持' }));

    expect(openGitHubIssues).toHaveBeenCalledTimes(1);
  });

  it('does not start BOSS Chrome when the page opens', async () => {
    snapshot.set(readySnapshot());
    const setupBoss = vi.spyOn(backend, 'setupBoss');
    const getAppInfo = vi.spyOn(backend, 'getAppInfo');
    render(SettingsPage);

    await waitFor(() => expect(getAppInfo).toHaveBeenCalledTimes(1));
    expect(setupBoss).not.toHaveBeenCalled();
  });

  it('shows test-only guidance after testing and saved guidance after saving', async () => {
    snapshot.set(readySnapshot());
    vi.spyOn(backend, 'bootstrap').mockResolvedValue(readySnapshot());
    vi.spyOn(backend, 'testProvider').mockResolvedValue({
      ok: true,
      message: '连接成功，结构化输出正常',
      latencyMs: 120,
      structuredOutput: true,
      visionSupported: true,
      visionMessage: '图片识别能力正常'
    });
    vi.spyOn(backend, 'saveProvider').mockResolvedValue({
      providers: readySnapshot().providers,
      testResult: {
        ok: true,
        message: '连接成功，结构化输出正常',
        latencyMs: 120,
        structuredOutput: true,
        visionSupported: true,
        visionMessage: '图片识别能力正常'
      }
    });
    render(SettingsPage);

    await fireEvent.click(screen.getByRole('button', { name: '测试连接' }));
    expect(
      await screen.findByText('本次仅测试连接；点击“验证并保存”后配置才会生效。')
    ).toBeInTheDocument();

    await fireEvent.click(screen.getByRole('button', { name: '验证并保存' }));
    expect(await screen.findByText('配置已保存并生效。')).toBeInTheDocument();
    expect(
      screen.queryByText('本次仅测试连接；点击“验证并保存”后配置才会生效。')
    ).not.toBeInTheDocument();
  });

  it('persists disabling automatic update checks while keeping manual checks available', async () => {
    snapshot.set(readySnapshot());
    const saveSettings = vi
      .spyOn(backend, 'saveSettings')
      .mockImplementation(async (settings) => structuredClone(settings));
    render(SettingsPage);

    const automaticChecks = screen.getByRole('checkbox', { name: '自动检查更新' });
    expect(automaticChecks).toBeChecked();
    await fireEvent.click(automaticChecks);
    expect(
      screen.getByText('自动检查已关闭。你仍可在“关于与诊断”中手动检查更新。')
    ).toBeInTheDocument();
    expect(screen.getByRole('button', { name: '检查更新' })).toBeEnabled();
    await waitFor(() =>
      expect(saveSettings).toHaveBeenCalledWith(
        expect.objectContaining({ automaticUpdateChecks: false })
      )
    );
    expect(screen.queryByRole('button', { name: '保存设置' })).not.toBeInTheDocument();
  });

  it('previews and automatically saves a fixed light theme', async () => {
    snapshot.set(readySnapshot());
    const saveSettings = vi
      .spyOn(backend, 'saveSettings')
      .mockImplementation(async (settings) => structuredClone(settings));
    render(SettingsPage);

    const apricot = screen.getByRole('radio', { name: /暖杏/ });
    await fireEvent.click(apricot);

    expect(document.documentElement.dataset.theme).toBe('apricot');
    await waitFor(() => expect(apricot).toBeChecked());
    await waitFor(() =>
      expect(saveSettings).toHaveBeenCalledWith(expect.objectContaining({ theme: 'apricot' }))
    );
    expect(await screen.findByText('主题已自动保存')).toBeInTheDocument();
  });

  it('rolls the theme preview back when automatic saving fails', async () => {
    snapshot.set(readySnapshot());
    document.documentElement.dataset.theme = 'forest';
    vi.spyOn(backend, 'saveSettings').mockRejectedValue(new Error('写入失败'));
    render(SettingsPage);

    await fireEvent.click(screen.getByRole('radio', { name: /雾蓝/ }));

    await waitFor(() => expect(screen.getByRole('radio', { name: /跟随系统/ })).toBeChecked());
    expect(document.documentElement.dataset.theme).toBe('forest');
    expect(await screen.findByText('自动保存失败：写入失败')).toBeInTheDocument();
  });

  it('automatically saves advanced mode and rolls the switch back when saving fails', async () => {
    const ready = readySnapshot();
    ready.settings.advancedMode = false;
    snapshot.set(ready);
    const saveSettings = vi
      .spyOn(backend, 'saveSettings')
      .mockRejectedValueOnce(new Error('写入失败'))
      .mockImplementation(async (settings) => structuredClone(settings));
    render(SettingsPage);

    const advancedMode = screen.getByRole('checkbox', { name: '高级模式' });
    expect(advancedMode).not.toBeChecked();
    await fireEvent.click(advancedMode);

    await waitFor(() =>
      expect(saveSettings).toHaveBeenCalledWith(expect.objectContaining({ advancedMode: true }))
    );
    await waitFor(() => expect(advancedMode).not.toBeChecked());
    expect(await screen.findByText('自动保存失败：写入失败')).toBeInTheDocument();

    await fireEvent.click(advancedMode);
    await waitFor(() => expect(advancedMode).toBeChecked());
    await waitFor(() =>
      expect(saveSettings).toHaveBeenLastCalledWith(expect.objectContaining({ advancedMode: true }))
    );
  });

  it('uses in-app confirmation dialogs for all four data clearing actions', async () => {
    const ready = readySnapshot();
    snapshot.set(ready);
    vi.spyOn(backend, 'bootstrap').mockResolvedValue(ready);
    vi.spyOn(backend, 'getAppInfo').mockResolvedValue({
      version: '0.2.0',
      identifier: 'io.github.aijobapp',
      os: 'windows',
      arch: 'x86_64',
      webview: 'test',
      schemaVersion: 5,
      sidecarProtocol: '2',
      chrome: { installed: true, version: 'test', executablePath: 'chrome.exe' },
      dataDir: 'test-data',
      legacyDataDetected: true,
      lastUpdateCheckAt: new Date(2026, 6, 15, 11, 26, 46).toISOString()
    });
    vi.spyOn(backend, 'listAutomaticBackups').mockResolvedValue([]);
    const clearData = vi.spyOn(backend, 'clearData').mockImplementation(async (scope) => ({
      complete: true,
      items: [{ item: scope, ok: true, message: '已清除' }],
      restartRequired: scope === 'all'
    }));
    render(SettingsPage);
    await waitFor(() => expect(screen.getByRole('button', { name: '删除旧版遗留' })).toBeEnabled());
    expect(screen.getByText('2026-07-15 11:26:46')).toBeInTheDocument();
    expect(screen.queryByText('数据库 schema')).not.toBeInTheDocument();
    expect(screen.queryByText('旧版遗留数据')).not.toBeInTheDocument();

    const actions = [
      {
        button: '清除模型密钥',
        title: '确认清除模型密钥',
        confirm: '确认清除',
        scope: 'modelKeys'
      },
      {
        button: '清除 BOSS 数据',
        title: '确认清除 BOSS 登录数据',
        confirm: '确认清除',
        scope: 'bossProfile'
      },
      {
        button: '删除旧版遗留',
        title: '确认删除旧版遗留数据',
        confirm: '确认删除',
        scope: 'legacyData'
      },
      {
        button: '清除全部数据',
        title: '确认清除全部应用数据',
        confirm: '确认全部清除',
        scope: 'all'
      }
    ] as const;

    for (const [index, action] of actions.entries()) {
      const trigger = screen.getByRole('button', { name: action.button });
      await waitFor(() => expect(trigger).toBeEnabled());
      await fireEvent.click(trigger);
      let dialog = screen.getByRole('dialog', { name: action.title });
      expect(clearData).toHaveBeenCalledTimes(index);
      await fireEvent.click(within(dialog).getByRole('button', { name: '取消' }));
      expect(screen.queryByRole('dialog', { name: action.title })).not.toBeInTheDocument();

      await fireEvent.click(screen.getByRole('button', { name: action.button }));
      dialog = screen.getByRole('dialog', { name: action.title });
      await fireEvent.click(within(dialog).getByRole('button', { name: action.confirm }));
      await waitFor(() => expect(clearData).toHaveBeenNthCalledWith(index + 1, action.scope));
      await waitFor(() =>
        expect(screen.queryByRole('dialog', { name: action.title })).not.toBeInTheDocument()
      );
      await waitFor(() => expect(trigger).toBeEnabled());
    }
  });

  it('refreshes the successful local update-check time after a manual check', async () => {
    snapshot.set(readySnapshot());
    const checkedAt = new Date(2026, 6, 15, 11, 26, 46).toISOString();
    const baseInfo = {
      version: '0.2.0',
      identifier: 'io.github.aijobapp',
      os: 'windows',
      arch: 'x86_64',
      webview: 'test',
      schemaVersion: 5,
      sidecarProtocol: '2',
      chrome: { installed: true, version: 'test', executablePath: 'chrome.exe' },
      dataDir: 'test-data',
      legacyDataDetected: false
    };
    const getAppInfo = vi
      .spyOn(backend, 'getAppInfo')
      .mockResolvedValueOnce({ ...baseInfo, lastUpdateCheckAt: null })
      .mockResolvedValue({ ...baseInfo, lastUpdateCheckAt: checkedAt });
    vi.spyOn(backend, 'listAutomaticBackups').mockResolvedValue([]);
    vi.spyOn(backend, 'checkForUpdate').mockResolvedValue(null);
    render(SettingsPage);
    await waitFor(() => expect(getAppInfo).toHaveBeenCalledTimes(1));
    expect(await screen.findByText('尚未检查')).toBeInTheDocument();

    await fireEvent.click(screen.getByRole('button', { name: '检查更新' }));

    await waitFor(() => expect(getAppInfo).toHaveBeenCalledTimes(2));
    expect(await screen.findByText('2026-07-15 11:26:46')).toBeInTheDocument();
  });
});
