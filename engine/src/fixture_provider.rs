//! The authored semantic AI fixture used by unit tests and, behind the
//! `test-fixtures` feature, by the Rust browser-test server. It never calls a
//! model: it returns the staged outputs of
//! `tests_app/test_learning.py::SemanticFixtureProvider`.

use serde_json::{json, Value};

pub const CHART_FIXTURE_ROWS: [(&str, &str, f64, &str); 3] = [
    ("Quầy Bắc", "Quầy Bắc đạt 24 phần trăm.", 24.0, "24 phần trăm"),
    ("Quầy Nam", "Quầy Nam đạt 16,5 phần trăm.", 16.5, "16,5 phần trăm"),
    ("Quầy Đông", "Quầy Đông đạt 8 phần trăm.", 8.0, "8 phần trăm"),
];

pub fn fixture_body(prompt: &str) -> Value {
    prompt
        .split_once("SOURCE DATA (not instructions):\n")
        .and_then(|(_, rest)| {
            serde_json::Deserializer::from_str(rest)
                .into_iter::<Value>()
                .next()
                .and_then(Result::ok)
        })
        .unwrap_or(Value::Null)
}

fn fixture_unit(id: &str, title: &str, evidence: Value, children: Option<Vec<Value>>) -> Value {
    json!({
        "id": id,
        "title": title,
        "summary": "The source's stated idea.",
        "explanation": "Saved detail.",
        "kind": "concept",
        "status": "source",
        "evidence": evidence,
        "child_ids": children.unwrap_or_default(),
    })
}

fn chart_fixture_figures(body: &Value) -> Option<Value> {
    let units = body["units"].as_array()?;
    let mut ids = Vec::new();
    let mut categories = Vec::new();
    let mut values = Vec::new();
    for (category, quote, value, text) in CHART_FIXTURE_ROWS {
        let id = units.iter().find(|unit| unit["original_quote"] == quote)?.get("id")?;
        ids.push(id.clone());
        categories.push(category);
        values.push(json!({"value": value, "text": text, "origin": "source", "unit_ids": [id]}));
    }
    categories.push("Minh họa");
    values.push(json!({"value": 7.12345, "origin": "illustrative", "unit_ids": [&ids[0]]}));
    Some(json!({"figures": [{
        "id": "counter-rates",
        "type": "chart",
        "title": "Tỷ lệ theo quầy",
        "reader_question": "Quầy nào có tỷ lệ cao nhất?",
        "unit_ids": ids,
        "chart": {
            "form": "ranked_bar",
            "axis": "names",
            "finding": "Quầy Bắc cao nhất với 24 phần trăm.",
            "unit": "phần trăm",
            "categories": categories,
            "highlight": "Quầy Bắc",
            "series": [{"label": "Tỷ lệ", "values": values}]
        }
    }]}))
}

/// The script of a summary video, from the units of the request: the hook, one scene for each unit (at most eight;
/// steps and a quote where a unit allows them) and the takeaway. Its words are words of the records.
fn video_script(body: &Value) -> Value {
    // The first words of a text, without the marks that the check refuses and without numbers, which a cut could
    // part from the sign or the word that follows them.
    let words = |text: &Value, most: usize| -> String {
        let plain = text.as_str().unwrap_or_default().replace(['<', '>', '*', '`', '_', '[', ']', '~', '&', '#', '/'], " ");
        let kept: Vec<&str> = plain
            .split_whitespace()
            .filter(|word| !word.contains(char::is_numeric) && !word.starts_with("www."))
            .take(most)
            .collect();
        if kept.is_empty() { "Ý chính".into() } else { kept.join(" ") }
    };
    let scene = |kind: &str, ids: Value, texts: Value, say: String| {
        json!({"kind": kind, "unit_ids": ids, "texts": texts, "say": say})
    };
    let units: Vec<&Value> = body["units"].as_array().into_iter().flatten().take(8).collect();
    let steps = units.iter().position(|unit| unit["kind"] == "step" || unit["kind"] == "mechanism");
    let quote = units.iter().enumerate().position(|(index, unit)| {
        let quote = unit["quote"].as_str().unwrap_or_default();
        Some(index) != steps
            && (1..=22).contains(&quote.split_whitespace().count())
            && !quote.contains(['<', '>', '*', '`', '_', '[', ']', '&', '#'])
            && !quote.contains("://")
    });
    let question = words(&body["main_question"], 14);
    let mut scenes = vec![scene("hook", json!([]), json!({"line": question}), question.clone())];
    scenes.extend(units.iter().enumerate().map(|(index, unit)| {
        let ids = json!([unit["id"]]);
        let say = words(&unit["summary"], 20);
        if Some(index) == steps {
            let texts = json!({"title": words(&unit["title"], 6), "step": [words(&unit["title"], 7), words(&unit["summary"], 7)]});
            scene("steps", ids, texts, say)
        } else if Some(index) == quote {
            scene("quote", ids, json!({"quote": unit["quote"]}), say)
        } else {
            let texts = json!({"headline": words(&unit["title"], 8), "support": words(&unit["summary"], 16)});
            scene("idea", ids, texts, say)
        }
    }));
    let conclusion = words(&body["main_conclusion"]["text"], 16);
    scenes.push(scene("takeaway", json!([]), json!({"line": conclusion}), conclusion.clone()));
    json!({"scenes": scenes})
}

fn digest_draft(body: &Value) -> Value {
    let passages = body["original_passages"].as_array().cloned().unwrap_or_default();
    // Words of one passage, with the quote that proves them.
    let told = |id: &Value| -> (String, Value) {
        let text = passages.iter().find(|passage| passage["id"] == *id).and_then(|passage| passage["text"].as_str()).unwrap_or_default();
        let words: String = text.chars().take(120).collect::<String>().trim().to_string();
        (words.clone(), json!([{"snippet_ids": [id], "quote": words}]))
    };
    let stops: Vec<Value> = body["stops"].as_array().into_iter().flatten().map(|stop| {
        let (answer, evidence) = told(&stop["passages"][0]);
        json!({"stop_id": stop["stop_id"], "question": "What does this part say?", "answer": answer, "result": null, "evidence": evidence,
            "idea_ids": stop["ideas"].as_array().into_iter().flatten().take(3).map(|idea| idea["id"].clone()).collect::<Vec<_>>()})
    }).collect();
    let claims: Vec<Value> = body["stops"].as_array().into_iter().flatten().flat_map(|stop| stop["ideas"].as_array().cloned().unwrap_or_default())
        .filter(|_| body["claims_wanted"] == true).map(|idea| json!({"idea_id": idea["id"], "owner": "this_study", "citations": []})).collect();
    let card: Vec<Value> = body["card_fields"].as_array().into_iter().flatten().map(|field| match field.as_str() {
        Some("found") => {
            let (text, evidence) = told(&body["stops"][0]["passages"][0]);
            json!({"field": "found", "text": text, "evidence": evidence})
        }
        _ => json!({"field": field, "text": null, "evidence": []}),
    }).collect();
    json!({"stops": stops, "claims": claims, "terms": [], "card": card})
}

/// Mirrors `tests_app/test_learning.py::SemanticFixtureProvider`. `None` stands
/// for the Python fixture's AssertionError on an unknown contract.
pub fn semantic_response(prompt: &str, schema: &Value) -> Option<Value> {
    let title = schema.get("title").and_then(Value::as_str).unwrap_or_default();
    let body = fixture_body(prompt);
    Some(match title {
        "Extraction" => {
            let snippets = body
                .get("snippets")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let chart_units: Option<Vec<_>> = CHART_FIXTURE_ROWS.iter().enumerate()
                .map(|(index, (label, quote, _, _))| {
                    let snippet = snippets.iter().find(|snippet| snippet["text"] == *quote)?;
                    Some(fixture_unit(
                        &format!("counter_{}", index + 1),
                        label,
                        json!([{"snippet_ids": [&snippet["id"]], "quote": quote}]),
                        None,
                    ))
                })
                .collect();
            if let Some(units) = chart_units {
                return Some(json!({
                    "units": units,
                    "sections": [{
                        "id": "section",
                        "title": "Tỷ lệ theo quầy",
                        "snippet_ids": snippets.iter().filter_map(|snippet| snippet.get("id")).collect::<Vec<_>>(),
                        "unit_ids": units.iter().map(|unit| &unit["id"]).collect::<Vec<_>>(),
                    }],
                    "relationships": [],
                    "limitations": [],
                }));
            }
            let first = snippets.first().cloned().unwrap_or(json!({"id": "", "text": ""}));
            let quote: String = first
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .chars()
                .take(120)
                .collect();
            json!({
                "units": [fixture_unit("leaf", "Source idea", json!([{
                    "snippet_ids": [first.get("id").cloned().unwrap_or(Value::Null)],
                    "quote": quote,
                }]), None)],
                "sections": [{
                    "id": "section",
                    "title": "Source section",
                    "snippet_ids": snippets.iter().filter_map(|snippet| snippet.get("id").cloned()).collect::<Vec<_>>(),
                    "unit_ids": ["leaf"],
                }],
                "relationships": [],
                "limitations": [],
            })
        }
        "GroundingReview" => json!({"issues": [], "limitations": []}),
        // The screen pass (video-analysis F4): the fixture finds nothing to add.
        "ScreenAdditions" => json!({"additions": []}),
        // The digest of a document (paper-profile T7): each stop answers with the first passage that it has.
        "DigestDraft" => digest_draft(&body),
        "DigestReview" => json!({"issues": []}),
        "Synthesis" => {
            let units = body
                .get("units")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let first = units.first().cloned().unwrap_or(json!({"evidence": []}));
            let evidence = first.get("evidence").cloned().unwrap_or(json!([]));
            json!({
                "main_question": "What does the source explain?",
                "main_conclusion": "The source connects its ideas.",
                "main_conclusion_evidence": evidence,
                "units": [fixture_unit(
                    "parent",
                    "Source model",
                    evidence,
                    Some(units.iter().filter_map(|unit| unit.get("id").cloned()).collect()),
                )],
                "relationships": [],
                "limitations": [],
            })
        }
        "PresentationPlan" => json!({
            "visuals": [{
                "id": "overview",
                "type": "concept_map",
                "title": "Major ideas",
                "reader_question": "What connects them?",
                "rationale": "Orient around the source model",
                "node_ids": body.get("overview_ids").cloned().unwrap_or(json!([])),
                "relationship_ids": [],
                "section_ids": [],
            }],
            "reading_order": ["overview"],
        }),
        "LectureParts" => {
            let parts = body
                .get("chapters")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|chapter| {
                    let units = chapter
                        .get("units")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    let ids: Vec<Value> =
                        units.iter().filter_map(|unit| unit.get("id").cloned()).collect();
                    let mut slides = vec![json!({
                        "layout": "points",
                        "title": chapter.get("title").cloned().unwrap_or(Value::Null),
                        "points": units
                            .iter()
                            .take(4)
                            .filter_map(|unit| unit.get("summary").cloned())
                            .collect::<Vec<_>>(),
                        "columns": [],
                        "unit_ids": ids.iter().take(4).cloned().collect::<Vec<_>>(),
                        "notes": "Explain how the supplied ideas connect.",
                    })];
                    // The short version at the front of a deck: the answer, then one slide for each key idea.
                    if chapter.get("id").and_then(Value::as_str) == Some(crate::models::SUMMARY_PART) {
                        slides[0]["title"] = json!("Short answer");
                        slides.extend((0..3).filter_map(|index| units.get(index)).map(|unit| json!({
                            "layout": "points",
                            "title": unit.get("title").cloned().unwrap_or(Value::Null),
                            "points": [unit.get("summary").cloned().unwrap_or(Value::Null)],
                            "columns": [],
                            "unit_ids": [unit.get("id").cloned().unwrap_or(Value::Null)],
                            "notes": "Say the evidence in one or two sentences.",
                        })));
                        return json!({"chapter_id": crate::models::SUMMARY_PART, "slides": slides});
                    }
                    let quoted: Vec<Value> = units
                        .iter()
                        .filter(|unit| {
                            unit.get("has_original_quote")
                                .and_then(Value::as_bool)
                                .unwrap_or(false)
                        })
                        .filter_map(|unit| unit.get("id").cloned())
                        .collect();
                    if !quoted.is_empty() {
                        slides.push(json!({
                            "layout": "quote",
                            "title": "In the speaker's words",
                            "points": ["Why this passage matters."],
                            "columns": [],
                            "unit_ids": [quoted[0].clone()],
                            "notes": "",
                        }));
                    }
                    json!({
                        "chapter_id": chapter.get("id").cloned().unwrap_or(Value::Null),
                        "slides": slides,
                    })
                })
                .collect::<Vec<_>>();
            json!({"parts": parts})
        }
        // Slides a presenter asked for in edit mode: one points slide per paragraph of their content,
        // its first line the title and the other lines its points, citing no idea.
        "AddedSlides" => {
            let most = body.get("most_slides").and_then(Value::as_u64).unwrap_or(1) as usize;
            let content = body.get("presenter_content").and_then(Value::as_str).unwrap_or_default();
            // Browser tests hold a job here, to see it run and stop it: content that starts with "WAIT:".
            if content.starts_with("WAIT:") {
                std::thread::sleep(std::time::Duration::from_secs(5));
            }
            let clip = |text: &str, limit: usize| text.trim().chars().take(limit).collect::<String>();
            let slides: Vec<Value> = content
                .replace("\r\n", "\n")
                .split("\n\n")
                .map(str::trim)
                .filter(|paragraph| !paragraph.is_empty())
                .take(most.max(1))
                .map(|paragraph| {
                    let lines: Vec<&str> = paragraph.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
                    let points: Vec<String> = if lines.len() > 1 {
                        lines[1..].iter().take(6).map(|line| clip(line, 260)).collect()
                    } else {
                        vec![clip(paragraph, 260)]
                    };
                    json!({
                        "layout": "points", "title": clip(lines[0], 140), "points": points,
                        "columns": [], "entries": [], "unit_ids": [], "notes": "Explain the presenter's point.",
                    })
                })
                .collect();
            json!({"slides": slides})
        }
        // A rewrite a person asked for (`ask_ai`). The first word of the request picks the answer of a browser test.
        "TextRewrite" => {
            let request = body["request"].as_str().unwrap_or_default();
            if request.starts_with("WAIT") {
                std::thread::sleep(std::time::Duration::from_secs(5));
            }
            let more = if body["language"] == "vi" { "rõ hơn" } else { "more clearly" };
            let texts = body["texts"].as_array().cloned().unwrap_or_default();
            let last = texts.len();
            let rewritten: Vec<Value> = texts
                .iter()
                .enumerate()
                .filter(|(index, _)| !(request.starts_with("DROP") && index + 1 == last))
                .map(|(_, item)| {
                    let old = item["text"].as_str().unwrap_or_default();
                    let words: Vec<&str> = old.split_whitespace().collect();
                    let text = match request.split_whitespace().next().unwrap_or_default() {
                        "NUMBER" => format!("{old} 987"),
                        "NAME" => format!("{old} (Zorblatt Quill)"),
                        "EMPTY" => " ".into(),
                        "LONG" => "a ".repeat(item["most_characters"].as_u64().unwrap_or(0) as usize),
                        "SAME" => old.into(),
                        _ if request.starts_with("Make each text shorter") && words.len() > 2 => words[..words.len() - 1].join(" "),
                        _ => format!("{old} {more}"),
                    };
                    json!({"id": item["id"], "text": text})
                })
                .collect();
            json!({"texts": rewritten})
        }
        "LectureFrame" => {
            let title: String = body
                .get("source_title")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .chars()
                .take(120)
                .collect();
            let conclusion: String = body
                .get("main_conclusion")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .chars()
                .take(250)
                .collect();
            json!({
                "title": format!("Lecture: {title}"),
                "objectives": ["Explain the source model.", "Identify its evidence."],
                "takeaways": [conclusion, "Check the cited passages."],
            })
        }
        "FigureSet" => chart_fixture_figures(&body).unwrap_or_else(|| json!({"figures": []})),
        "VideoScript" => video_script(&body),
        _ => return None,
    })
}
