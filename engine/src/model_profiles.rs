//! Model task sizing policy, independent of connector implementations.
//!
//! Character budgets are conservative planning estimates, not token capacities.
//! Unknown models never inherit the capacity of another model from its provider.

use std::path::Path;

use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct ModelProfile {
    pub input_characters: usize,
    pub extraction_characters: usize,
    pub output_tokens: usize,
    pub maximum_units: usize,
    pub minimum_split_characters: usize,
    pub maximum_split_depth: usize,
    pub adaptive: bool,
}

impl Default for ModelProfile {
    fn default() -> Self {
        Self {
            input_characters: 60000,
            extraction_characters: 12000,
            output_tokens: 8192,
            maximum_units: 20,
            minimum_split_characters: 2500,
            maximum_split_depth: 4,
            adaptive: true,
        }
    }
}

impl ModelProfile {
    fn validate(&self) -> Result<(), String> {
        let bounds = [
            ("input_characters", self.input_characters, 12000, 2000000),
            ("extraction_characters", self.extraction_characters, 2500, 1000000),
            ("output_tokens", self.output_tokens, 2048, 200000),
            ("maximum_units", self.maximum_units, 8, 80),
            ("minimum_split_characters", self.minimum_split_characters, 500, 12000),
            ("maximum_split_depth", self.maximum_split_depth, 0, 6),
        ];
        for (name, value, low, high) in bounds {
            if value < low || value > high {
                return Err(format!(
                    "Model profile {name} must be between {low} and {high}."
                ));
            }
        }
        if self.extraction_characters > self.input_characters {
            return Err("Extraction budget cannot exceed the input budget.".into());
        }
        Ok(())
    }

    pub fn as_value(&self) -> Value {
        json!({
            "input_characters": self.input_characters,
            "extraction_characters": self.extraction_characters,
            "output_tokens": self.output_tokens,
            "maximum_units": self.maximum_units,
            "minimum_split_characters": self.minimum_split_characters,
            "maximum_split_depth": self.maximum_split_depth,
            "adaptive": self.adaptive,
        })
    }

    pub fn with_override(&self, overrides: &Value) -> Result<Self, String> {
        let mut profile = self.clone();
        let map = overrides
            .as_object()
            .ok_or_else(|| "Each model profile must be an object.".to_string())?;
        for (key, value) in map {
            let number = |value: &Value| -> Result<usize, String> {
                value
                    .as_u64()
                    .map(|value| value as usize)
                    .ok_or_else(|| format!("Model profile {key} must be a whole number."))
            };
            match key.as_str() {
                "input_characters" => profile.input_characters = number(value)?,
                "extraction_characters" => profile.extraction_characters = number(value)?,
                "output_tokens" => profile.output_tokens = number(value)?,
                "maximum_units" => profile.maximum_units = number(value)?,
                "minimum_split_characters" => profile.minimum_split_characters = number(value)?,
                "maximum_split_depth" => profile.maximum_split_depth = number(value)?,
                "adaptive" => {
                    profile.adaptive = value
                        .as_bool()
                        .ok_or_else(|| "Model profile adaptive must be true or false.".to_string())?
                }
                _ => return Err(format!("Unknown model profile field: {key}")),
            }
        }
        profile.validate()?;
        Ok(profile)
    }
}

// Explicit connector defaults. These are app policies, not advertised capacities.
fn built_in(name: &str, model: &str) -> Option<ModelProfile> {
    let mut profile = ModelProfile::default();
    match (name, model) {
        ("codex", "CLI default") | ("claude_code", "CLI default") => {
            profile.extraction_characters = 40000;
            profile.output_tokens = 16384;
            profile.maximum_units = 40;
        }
        ("deepseek", "deepseek-flash") => profile.output_tokens = 32768,
        _ => return None,
    }
    Some(profile)
}

pub fn resolve_profile(
    name: &str,
    model: &str,
    max_input_chars: usize,
    path: Option<&Path>,
) -> Result<ModelProfile, String> {
    let profile = built_in(name, model).unwrap_or_else(|| {
        let mut profile = ModelProfile::default();
        profile.input_characters = max_input_chars.max(12000);
        profile
    });
    let Some(path) = path else {
        return Ok(profile);
    };
    if !path.is_file() {
        return Ok(profile);
    }
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let records: Value =
        serde_json::from_str(&text).map_err(|_| "Model profiles must be valid JSON.".to_string())?;
    if !records.is_object() {
        return Err("Model profiles must be an object keyed by provider:model.".into());
    }
    let key = format!("{name}:{model}");
    match records.get(&key) {
        None => Ok(profile),
        Some(Value::Null) => Ok(profile),
        Some(overrides) => profile.with_override(overrides),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_connector_defaults() {
        let codex = resolve_profile("codex", "CLI default", 60000, None).unwrap();
        assert_eq!(codex.extraction_characters, 40000);
        assert_eq!(codex.maximum_units, 40);
        assert_eq!(codex.output_tokens, 16384);
        let unknown = resolve_profile("muse", "anything", 8000, None).unwrap();
        assert_eq!(unknown.input_characters, 12000);
        assert_eq!(unknown.extraction_characters, 12000);
    }

    #[test]
    fn rejects_inconsistent_overrides() {
        let profile = ModelProfile::default();
        assert!(profile
            .with_override(&json!({"extraction_characters": 1000000}))
            .is_err());
        assert!(profile.with_override(&json!({"adaptive": 1})).is_err());
        assert!(profile.with_override(&json!({"unknown": 1})).is_err());
    }

    #[test]
    fn serializes_fields_in_dataclass_order() {
        let text = crate::pyjson::dumps(&ModelProfile::default().as_value());
        assert!(text.starts_with(
            r#"{"input_characters": 60000, "extraction_characters": 12000, "output_tokens": 8192"#
        ));
    }
}
