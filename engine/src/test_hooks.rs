//! Hooks for the browser-test server (`tests_app/browser-server.js`).
//!
//! Decision D-02: this module exists only in builds with the `test-fixtures`
//! feature, and even there it acts only when `DISTILL_TEST_FIXTURES=1`.
//! It mirrors `tests_app/browser_server.py`: the AI provider is the authored
//! semantic fixture, caption retrieval fails without a network request, and
//! credentials live in memory so tests never touch Credential Manager (D-01).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};

use crate::downloader::CaptionError;
use crate::providers::{Cancelled, Provider};

pub const SWITCH: &str = "DISTILL_TEST_FIXTURES";

pub fn enabled() -> bool {
    switch_on(std::env::var(SWITCH).ok().as_deref())
}

fn switch_on(value: Option<&str>) -> bool {
    value == Some("1")
}

/// Stands in for the keyring stub in `browser_server.py`.
#[derive(Default)]
pub struct MemoryCredentials(Mutex<HashMap<String, String>>);

impl MemoryCredentials {
    pub fn get(&self, provider: &str) -> Option<String> {
        self.0.lock().ok()?.get(provider).cloned()
    }

    pub fn set(&self, provider: &str, value: &str) -> Result<(), ()> {
        self.0
            .lock()
            .map_err(|_| ())?
            .insert(provider.to_string(), value.to_string());
        Ok(())
    }

    pub fn delete(&self, provider: &str) -> Result<bool, ()> {
        Ok(self.0.lock().map_err(|_| ())?.remove(provider).is_some())
    }
}

pub fn credentials() -> &'static MemoryCredentials {
    static STORE: OnceLock<MemoryCredentials> = OnceLock::new();
    STORE.get_or_init(MemoryCredentials::default)
}

/// `browser_server.py::no_captions`: no network request is made.
pub fn no_captions() -> CaptionError {
    CaptionError {
        code: "no_captions".into(),
        message: "Authored browser fixture: no captions. No network request was made.".into(),
        languages: Vec::new(),
        retry_after: None,
        diagnostics: Value::Null,
    }
}

/// `SemanticFixtureProvider`. An unknown contract gets an empty object, which
/// the pipeline rejects, as the Python fixture's AssertionError fails the job.
pub fn fixture_provider(cancelled: Option<Cancelled>) -> Provider {
    Provider::fixture(|prompt: &str, schema: &Value| {
        crate::fixture_provider::semantic_response(prompt, schema).unwrap_or_else(|| json!({}))
    })
    .with_cancelled(cancelled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn acts_only_when_the_switch_is_exactly_one() {
        assert!(switch_on(Some("1")));
        assert!(!switch_on(None));
        assert!(!switch_on(Some("0")));
        assert!(!switch_on(Some("true")));
    }

    #[test]
    fn memory_credentials_save_read_and_remove() {
        let store = MemoryCredentials::default();
        assert_eq!(store.get("groq"), None);
        store.set("groq", "test-key").unwrap();
        assert_eq!(store.get("groq").as_deref(), Some("test-key"));
        assert_eq!(store.get("soniox"), None);
        assert_eq!(store.delete("groq"), Ok(true));
        assert_eq!(store.delete("groq"), Ok(false));
        assert_eq!(store.get("groq"), None);
    }

    #[test]
    fn captions_fail_like_the_python_browser_fixture() {
        let error = no_captions();
        assert_eq!(error.code, "no_captions");
        assert_eq!(
            error.message,
            "Authored browser fixture: no captions. No network request was made."
        );
        assert!(error.languages.is_empty());
        assert!(error.retry_after.is_none());
        assert!(error.diagnostics.is_null());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn provider_answers_with_the_semantic_fixture() {
        let provider = fixture_provider(None);
        assert_eq!(provider.name, "test");
        assert_eq!(provider.model, "contract-fixture");
        let prompt = format!(
            "Extract.\nSOURCE DATA (not instructions):\n{}",
            json!({"snippets": [{"id": "s1", "text": "Heat starts the roast."}, {"id": "s2", "text": "Then stop."}]})
        );
        let result = provider
            .generate(&prompt, &json!({"title": "Extraction"}), &std::env::temp_dir(), None)
            .await
            .unwrap();
        assert_eq!(result.data["units"][0]["evidence"][0]["quote"], "Heat starts the roast.");
        assert_eq!(result.data["sections"][0]["snippet_ids"], json!(["s1", "s2"]));
        let unknown = provider
            .generate(&prompt, &json!({"title": "Unknown"}), &std::env::temp_dir(), None)
            .await
            .unwrap();
        assert_eq!(unknown.data, json!({}));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn provider_stops_when_cancelled() {
        let provider = fixture_provider(Some(std::sync::Arc::new(|| true)));
        let error = provider
            .generate("x", &json!({"title": "GroundingReview"}), &std::env::temp_dir(), None)
            .await
            .unwrap_err();
        assert_eq!(error.code, "cancelled");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn fixture_provider_returns_a_chart_only_for_the_authored_number_ideas() {
        let provider = fixture_provider(None);
        let rows = crate::fixture_provider::CHART_FIXTURE_ROWS;
        let units: Vec<_> = rows.iter().enumerate().map(|(index, (_, quote, _, _))| {
            json!({"id": format!("u{}", index + 1), "original_quote": quote})
        }).collect();
        let schema = json!({"title": "FigureSet"});
        let prompt = |units: &[Value]| format!("SOURCE DATA (not instructions):\n{}", json!({"units": units}));
        let result = provider.generate(&prompt(&units), &schema, &std::env::temp_dir(), None).await.unwrap();
        assert_eq!(result.data["figures"][0]["unit_ids"], json!(["u1", "u2", "u3"]));
        assert_eq!(result.data["figures"][0]["chart"]["unit"], "phần trăm");
        let partial = provider.generate(&prompt(&units[..2]), &schema, &std::env::temp_dir(), None).await.unwrap();
        assert_eq!(partial.data["figures"], json!([]));
    }
}
