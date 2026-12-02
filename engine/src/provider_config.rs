//! Non-secret settings for API connections.

use serde_json::Value;

pub const API_PROVIDERS: [&str; 6] = [
    "openai_compatible",
    "claude",
    "grok",
    "muse",
    "glm",
    "selfhost",
];
pub const SUBSCRIPTION_PROVIDERS: [&str; 2] = ["codex", "claude_code"];

pub fn valid_provider_id(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.is_empty() || bytes.len() > 64 {
        return false;
    }
    if !bytes[0].is_ascii_lowercase() {
        return false;
    }
    bytes[1..]
        .iter()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'_' || *byte == b'-')
}

pub fn is_api_provider(settings: &Value, provider: &str) -> bool {
    settings
        .get("api_connections")
        .and_then(Value::as_object)
        .map(|connections| connections.contains_key(provider))
        .unwrap_or(false)
        || API_PROVIDERS.contains(&provider)
}

pub fn provider_label(settings: &Value, provider: &str) -> String {
    if let Some(name) = settings
        .get("api_connections")
        .and_then(Value::as_object)
        .and_then(|connections| connections.get(provider))
        .and_then(|connection| connection.get("name"))
        .and_then(Value::as_str)
    {
        if !name.is_empty() {
            return name.to_string();
        }
    }
    match provider {
        "codex" => "Codex".into(),
        "claude_code" => "Claude".into(),
        "deepseek" => "DeepSeek".into(),
        _ => provider.replace('_', " "),
    }
}

pub fn validate_endpoint(value: &str) -> Result<String, String> {
    let value = value.trim().trim_end_matches('/').to_string();
    if value.is_empty() {
        return Ok(value);
    }
    let parsed = reqwest::Url::parse(&value).map_err(|_| "Enter a valid API URL.".to_string())?;
    let scheme = parsed.scheme();
    let host = parsed.host_str().unwrap_or_default();
    if !matches!(scheme, "https" | "http")
        || host.is_empty()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err("Use an HTTP or HTTPS API URL with no password, query, or fragment.".into());
    }
    if scheme == "http" && !matches!(host, "localhost" | "127.0.0.1" | "::1" | "[::1]") {
        return Err("Use HTTPS for a remote API, or HTTP for a local endpoint.".into());
    }
    Ok(value)
}

pub fn selected_model(settings: &Value, provider: &str) -> String {
    if is_api_provider(settings, provider) {
        return settings
            .get("api_connections")
            .and_then(Value::as_object)
            .and_then(|connections| connections.get(provider))
            .and_then(|connection| connection.get("model"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
    }
    settings
        .get(format!("{provider}_model"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn checks_provider_ids() {
        assert!(valid_provider_id("my-api_2"));
        assert!(!valid_provider_id("2api"));
        assert!(!valid_provider_id("API"));
        assert!(!valid_provider_id(""));
    }

    #[test]
    fn validates_endpoints_like_python() {
        assert_eq!(validate_endpoint("https://api.example.com/v1/").unwrap(), "https://api.example.com/v1");
        assert_eq!(validate_endpoint("http://localhost:8080").unwrap(), "http://localhost:8080");
        assert!(validate_endpoint("http://api.example.com").is_err());
        assert!(validate_endpoint("https://user:pass@api.example.com").is_err());
        assert!(validate_endpoint("ftp://api.example.com").is_err());
    }

    #[test]
    fn resolves_labels_and_models() {
        let settings = json!({
            "api_connections": {"grok": {"name": "My Grok", "model": "grok-4"}},
            "codex_model": "gpt-5"
        });
        assert_eq!(provider_label(&settings, "grok"), "My Grok");
        assert_eq!(provider_label(&settings, "codex"), "Codex");
        assert!(is_api_provider(&settings, "grok"));
        assert_eq!(selected_model(&settings, "grok"), "grok-4");
        assert_eq!(selected_model(&settings, "codex"), "gpt-5");
    }
}
