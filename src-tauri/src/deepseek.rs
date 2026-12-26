use crate::models::AiProviderConfig;

pub const ID: &str = "provider-deepseek";
pub const BASE_URL: &str = "https://api.deepseek.com";
pub const FLASH: &str = "deepseek-flash";
pub const PRO: &str = "deepseek-v4-pro";
pub const MAX_TOKENS_DEFAULT: u32 = 8192;

pub fn preset() -> AiProviderConfig {
    AiProviderConfig {
        id: ID.into(),
        kind: "deepseek".into(),
        name: "DeepSeek 官方 API".into(),
        base_url: BASE_URL.into(),
        model: FLASH.into(),
        allow_insecure_http: false,
        api_key: None,
        api_key_ref: None,
        is_default: false,
        verified: false,
        vision_verified: false,
        last_tested_at: None,
        last_test_error: None,
        reasoning_effort: None,
        temperature: None,
        max_tokens: None,
    }
}

// Bind the keyring entry to the official endpoint even for restored data or direct IPC.
pub fn validate(provider: &AiProviderConfig) -> Result<(), String> {
    if provider.kind != "deepseek" && provider.id != ID {
        return Ok(());
    }
    if provider.id != ID
        || provider.kind != "deepseek"
        || provider.base_url != BASE_URL
        || provider.allow_insecure_http
    {
        return Err("DeepSeek 官方预设只允许使用固定的官方 HTTPS 地址和独立密钥。".into());
    }
    if !matches!(provider.model.as_str(), FLASH | PRO) {
        return Err("请选择 DeepSeek Flash 或 V4 Pro。".into());
    }
    if !matches!(
        provider.reasoning_effort.as_deref(),
        None | Some("low" | "high" | "max")
    ) {
        return Err("DeepSeek 思考模式仅支持关闭、low、high 或 max。".into());
    }
    Ok(())
}

pub fn http_error(status: u16) -> String {
    let reason = match status {
        401 => "认证失败，请检查 DeepSeek 开放平台的 API Key。",
        402 => "账户余额不足，请检查 DeepSeek 开放平台余额。",
        400 | 422 => "请求格式或参数无效，请检查模型和输出上限。",
        408 | 504 => "请求超时，请稍后重试或降低思考强度。",
        429 => "请求过于频繁，请稍后再试。",
        500..=599 => "服务暂时不可用，请稍后重试。",
        _ => "请求失败，请检查账户权限和网络连接。",
    };
    format!("DeepSeek（HTTP {status}）：{reason}")
}
