//! The models that the two subscription tools offer, by class, for the badges of Settings > AI providers.
//!
//! Codex lists its models itself (`codex debug models`, read by `providers::codex_model_catalog`). Its slugs look like
//! `gpt-6.3-astra`: a version and a class (Astra, Sol, Terra, Luna). Only the newest listed version of each class is offered.
//! Claude Code has no list that costs nothing, but its aliases (`sonnet`, `opus`, `fable`, `haiku`) always run the newest
//! model of the class, so the classes are fixed here and the saved choice is the alias.

use serde_json::{json, Value};

/// A class of Claude models: the alias the tool takes, and the name shown.
const CLAUDE_CLASSES: [(&str, &str); 4] = [("sonnet", "Sonnet"), ("opus", "Opus"), ("fable", "Fable"), ("haiku", "Haiku")];

pub(crate) fn claude_options() -> Vec<Value> {
    CLAUDE_CLASSES
        .iter()
        .map(|(id, name)| json!({"id": id, "name": name, "class": name}))
        .collect()
}

/// The version of a slug like `gpt-6.3-astra`, and its class (`astra`). Other slugs (`gpt-reserve`, `codex-auto-review`)
/// have no version and are not offered.
fn split_slug(slug: &str) -> Option<(Vec<u32>, String)> {
    let rest = slug.strip_prefix("gpt-")?;
    let (version, class) = rest.rsplit_once('-')?;
    if class.is_empty() || !class.chars().all(|letter| letter.is_ascii_alphabetic()) {
        return None;
    }
    let numbers: Option<Vec<u32>> = version.split('.').map(|part| part.parse().ok()).collect();
    let numbers = numbers?;
    if numbers.is_empty() {
        return None;
    }
    Some((numbers, class.to_ascii_lowercase()))
}

fn class_name(class: &str) -> String {
    let mut letters = class.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().collect::<String>() + letters.as_str(),
        None => String::new(),
    }
}

/// The newest listed model of each class, in the order the tool ranks them. An unreadable catalog gives an empty list.
pub(crate) fn codex_options(catalog: &str) -> Vec<Value> {
    let Ok(document) = serde_json::from_str::<Value>(catalog) else {
        return Vec::new();
    };
    let Some(models) = document.get("models").and_then(Value::as_array) else {
        return Vec::new();
    };
    // (class, version, slug, best priority of the class)
    let mut best: Vec<(String, Vec<u32>, String, i64)> = Vec::new();
    for model in models {
        if model.get("visibility").and_then(Value::as_str) != Some("list") {
            continue;
        }
        let Some(slug) = model.get("slug").and_then(Value::as_str) else {
            continue;
        };
        let Some((version, class)) = split_slug(slug) else {
            continue;
        };
        let priority = model.get("priority").and_then(Value::as_i64).unwrap_or(i64::MAX);
        match best.iter_mut().find(|entry| entry.0 == class) {
            Some(entry) => {
                entry.3 = entry.3.min(priority);
                if version > entry.1 {
                    entry.1 = version;
                    entry.2 = slug.to_string();
                }
            }
            None => best.push((class, version, slug.to_string(), priority)),
        }
    }
    best.sort_by_key(|entry| entry.3);
    best.into_iter()
        .map(|(class, version, slug, _)| {
            let number = version.iter().map(u32::to_string).collect::<Vec<_>>().join(".");
            let name = class_name(&class);
            json!({"id": slug, "name": format!("GPT-{number} {name}"), "class": name})
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_listed_model_of_each_class_is_offered_in_the_tool_order() {
        let catalog = json!({"models": [
            {"slug": "gpt-6.2-astra", "visibility": "list", "priority": 3},
            {"slug": "gpt-6.3-astra", "visibility": "list", "priority": 1},
            {"slug": "gpt-6.2-sol", "visibility": "list", "priority": 2},
            {"slug": "gpt-6.1-terra", "visibility": "list", "priority": 4},
            {"slug": "gpt-6-sol", "visibility": "list", "priority": 8},
            {"slug": "gpt-6.10-sol", "visibility": "list", "priority": 9},
            {"slug": "gpt-5.6-terra", "visibility": "hide", "priority": 11},
            {"slug": "gpt-reserve", "visibility": "list", "priority": 5},
            {"slug": "codex-auto-review", "visibility": "hide", "priority": 13}
        ]})
        .to_string();
        let options = codex_options(&catalog);
        let ids: Vec<&str> = options.iter().map(|option| option["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["gpt-6.3-astra", "gpt-6.10-sol", "gpt-6.1-terra"]);
        assert_eq!(options[0]["name"], "GPT-6.3 Astra");
        assert_eq!(options[1]["name"], "GPT-6.10 Sol");
        assert_eq!(options[2]["class"], "Terra");
    }

    #[test]
    fn an_unreadable_catalog_offers_nothing() {
        assert!(codex_options("not json").is_empty());
        assert!(codex_options("{}").is_empty());
    }

    #[test]
    fn claude_offers_four_classes_by_alias() {
        let ids: Vec<String> = claude_options().iter().map(|option| option["id"].as_str().unwrap().to_string()).collect();
        assert_eq!(ids, ["sonnet", "opus", "fable", "haiku"]);
    }
}
