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

/// Slides written from a presenter's content (AC-S6). The slide contract of lecture_parts, except
/// that a slide may cite no idea. The edit-only marks (added, placeholders) are in no schema.
pub fn added_slides() -> Value {
    parse(include_str!("schemas/added_slides.json"))
}

/// The texts of a selection, written again as a person asked (change `editor-finishing`, M3).
pub fn text_rewrite() -> Value {
    parse(include_str!("schemas/text_rewrite.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_only_marks_stay_out_of_what_the_ai_writes() {
        for schema in [lecture_parts(), lecture_frame(), added_slides(), text_rewrite()] {
            assert!(!schema.is_null());
            let text = schema.to_string();
            assert!(!text.contains("\"added\"") && !text.contains("placeholders") && !text.contains("offsets") && !text.contains("ai_texts"), "{text}");
        }
        assert_eq!(added_slides()["title"], "AddedSlides");
        assert_eq!(added_slides()["properties"]["slides"]["maxItems"], 6);
        assert!(lecture_parts().to_string().contains("\"minItems\":1"));
    }

    /// Change `editor-finishing`, M2: what a person sets on a page is in no schema, and the contract of the AI's
    /// presentation refuses it; only the saved presentation may hold it.
    #[test]
    fn the_settings_of_a_page_stay_out_of_what_the_ai_writes() {
        for schema in [extraction(), synthesis(), grounding_review(), grounding_corrections(), presentation_plan(), knowledge_model(), figure_set()] {
            assert!(!schema.is_null());
            let text = schema.to_string();
            assert!(!text.contains(crate::page_edits::EDITS) && !text.contains("\"hidden\""), "{text}");
        }
        let plan = serde_json::json!({"visuals": [{"id": "v", "type": "concept_map", "title": "t", "reader_question": "q", "rationale": "r", "node_ids": ["u"]}],
            "page_edits": {"title": "Mine"}});
        assert!(crate::models::normalize_presentation(&mut plan.clone()).is_err());
        let mut saved = plan.clone();
        crate::page_edits::normalize_saved_presentation(&mut saved).unwrap();
        assert_eq!(saved["page_edits"], plan["page_edits"]);
        let mut wrong = plan;
        wrong["page_edits"]["colour"] = serde_json::json!("red");
        assert!(crate::page_edits::normalize_saved_presentation(&mut wrong).is_err());
    }
}
