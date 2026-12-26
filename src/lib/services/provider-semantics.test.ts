import { describe, expect, it } from 'vitest';
import { backend } from './backend';

describe('provider test and save semantics', () => {
  it('simulates DeepSeek save without retaining a key and reuses its reference', async () => {
    const original = (await backend.bootstrap()).providers.find(
      (item) => item.kind === 'deepseek'
    )!;
    const saved = await backend.saveProvider({ ...original, isDefault: true, apiKey: 'demo-only' });
    const provider = saved.providers.find((item) => item.id === original.id)!;
    expect(provider.apiKey).toBeUndefined();
    expect(provider.apiKeyRef).toBe('keychain://provider-deepseek');
    expect(saved.testResult.visionSupported).toBe(true);
    const pro = await backend.saveProvider({ ...provider, model: 'deepseek-v4-pro' });
    expect(pro.testResult.visionSupported).toBe(false);
    expect(pro.testResult.message).toContain('未连接 DeepSeek');
    expect(pro.providers.filter((item) => item.isDefault)).toHaveLength(1);
  });

  it('keeps a connection test read-only even when it fails', async () => {
    const before = await backend.bootstrap();
    const provider = structuredClone(before.providers[0]);
    const result = await backend.testProvider({
      ...provider,
      apiKey: undefined,
      apiKeyRef: undefined
    });
    const after = await backend.bootstrap();

    expect(result.ok).toBe(false);
    expect(after.providers).toEqual(before.providers);
    expect(after.readiness.ai).toBe(before.readiness.ai);
  });

  it('does not replace the saved provider when validation before save fails', async () => {
    const before = await backend.bootstrap();
    const provider = structuredClone(before.providers[0]);
    await expect(
      backend.saveProvider({ ...provider, baseUrl: '', apiKey: undefined, apiKeyRef: undefined })
    ).rejects.toThrow();
    const after = await backend.bootstrap();
    expect(after.providers).toEqual(before.providers);
  });
});
