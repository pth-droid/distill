//! Analysis contracts as Pydantic emitted them. The exact text sets model budgets.

use serde_json::Value;

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or(Value::Null)
}

pub fn extraction() -> Value {
    parse(include_str!("schemas/extraction.json"))
}

pub fn synthesis() -> Value {
    parse(include_str!("schemas/synthesis.json"))
}

pub fn grounding_review() -> Value {
    parse(include_str!("schemas/grounding_review.json"))
}

pub fn grounding_corrections() -> Value {
    parse(include_str!("schemas/grounding_corrections.json"))
}

pub fn presentation_plan() -> Value {
    parse(include_str!("schemas/presentation_plan.json"))
}

pub fn knowledge_model() -> Value {
    parse(include_str!("schemas/knowledge_model.json"))
}

pub fn lecture_parts() -> Value {
    parse(include_str!("schemas/lecture_parts.json"))
}

pub fn lecture_frame() -> Value {
    parse(include_str!("schemas/lecture_frame.json"))
}

pub fn figure_set() -> Value {
    let mut schema = parse(include_str!("schemas/figure_set.json"));
    schema["$defs"]["ChartSpec"]["properties"]["form"]["enum"] =
        serde_json::json!(crate::chart_map::forms().keys().collect::<Vec<_>>());
    schema
}
