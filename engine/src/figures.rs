//! Process figures: escaped server HTML, plus a JSON spec that figures.js draws at
//! the real width.
//!
//! Server HTML carries everything a reader needs without script: state cards,
//! numbered parts, effect lists and data tables. Script adds the charts, the time
//! scrubber, layers and levers.

use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};

use crate::apparatus;
use crate::chapters::py_round;
use crate::models::{figure_unit_ids, validate_figures};
use crate::pyjson;
use crate::renderer::escape as e;

const BEAN_COLOURS: [&str; 5] = ["#8fa66a", "#cdb46a", "#a8743f", "#6e4427", "#3b2417"];

const FLOW_NAMES: [(&str, &str, &str); 8] = [
    ("conduction", "Conduction", "Dẫn nhiệt"),
    ("convection", "Convection", "Đối lưu"),
    ("radiation", "Radiation", "Bức xạ"),
    ("air", "Air", "Không khí"),
    ("water", "Water", "Nước"),
    ("gas", "Steam / gas", "Hơi / khí"),
    ("pressure", "Pressure", "Áp suất"),
    ("material", "Material", "Vật chất"),
];

fn html_json(data: &Value) -> String {
    pyjson::dumps(data)
        .replace('<', "\\u003c")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

/// Python `_number`: whole numbers and values of 100 or more show no decimals.
fn number(value: f64, vi: bool) -> String {
    let mut text = if value.abs() >= 100.0 || value == value.trunc() {
        format!("{value:.0}")
    } else {
        let fixed = format!("{value:.2}");
        fixed
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    };
    if vi {
        text = text.replace('.', ",");
    }
    text
}

/// Python `str(float)` for the scrubber bounds.
fn float_repr(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 1e16 {
        format!("{value:.1}")
    } else {
        // Shortcut: Python writes very large or tiny floats in exponent form; the
        // figure contract only carries ordinary source values, so Rust's plain
        // shortest form stays readable here.
        format!("{value}")
    }
}

fn array(value: &Value, key: &str) -> Vec<Value> {
    value
        .get(key)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn f64_of(value: &Value, key: &str) -> f64 {
    value.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

fn non_null<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.get(key).filter(|item| !item.is_null())
}

/// The figure's own ideas first, then every other idea its elements cite.
pub fn figure_ideas(figure: &Value) -> Vec<String> {
    let mut ideas: Vec<String> = array(figure, "unit_ids")
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect();
    let own: HashSet<String> = ideas.iter().cloned().collect();
    let mut rest: Vec<String> = figure_unit_ids(figure)
        .into_iter()
        .filter(|id| !own.contains(id))
        .collect();
    rest.sort();
    ideas.extend(rest);
    ideas
}

struct FigureContext<'a> {
    vi: bool,
    mode: &'a str,
    units: HashMap<String, Value>,
    relationships: HashMap<String, Value>,
}

impl<'a> FigureContext<'a> {
    fn new(knowledge: &Value, mode: &'a str) -> Self {
        let units = array(knowledge, "units")
            .into_iter()
            .filter_map(|unit| {
                let id = unit.get("id").and_then(Value::as_str)?.to_string();
                Some((id, unit))
            })
            .collect();
        let relationships = array(knowledge, "relationships")
            .into_iter()
            .filter_map(|relationship| {
                let id = relationship.get("id").and_then(Value::as_str)?.to_string();
                Some((id, relationship))
            })
            .collect();
        Self {
            vi: knowledge.get("language").and_then(Value::as_str) == Some("vi"),
            mode,
            units,
            relationships,
        }
    }

    fn t(&self, en: &str, vn: &str) -> String {
        if self.vi {
            vn.to_string()
        } else {
            en.to_string()
        }
    }

    fn clock(&self, seconds: f64) -> String {
        let seconds = py_round(seconds);
        let sign = if seconds < 0 { "-" } else { "" };
        let seconds = seconds.abs();
        format!("{sign}{}:{:02}", seconds / 60, seconds % 60)
    }

    fn at(&self, spec: &Value, value: f64) -> String {
        if spec.get("axis").and_then(Value::as_str) == Some("time") {
            return self.clock(value);
        }
        format!("{} {}", number(value, self.vi), e(text_from(spec, "axis_unit")))
            .trim()
            .to_string()
    }

    fn chips(&self, ids: &[String]) -> String {
        if self.mode != "page" || ids.is_empty() {
            return String::new();
        }
        let mut seen = HashSet::new();
        let buttons = ids
            .iter()
            .filter(|id| seen.insert((*id).clone()))
            .filter_map(|id| {
                self.units.get(id).map(|unit| {
                    format!(
                        r#"<button type="button" class="fig-unit" data-select-unit="{}">{}</button>"#,
                        e(id),
                        e(&text(unit, "title"))
                    )
                })
            })
            .collect::<String>();
        format!(
            r#"<p class="fig-sources"><span>{}</span> {buttons}</p>"#,
            self.t("Based on", "Dựa trên")
        )
    }

    fn badges(&self, figure: &Value) -> String {
        let mut statuses = HashSet::new();
        for id in figure_unit_ids(figure) {
            if let Some(status) = self
                .units
                .get(&id)
                .and_then(|unit| unit.get("status"))
                .and_then(Value::as_str)
            {
                statuses.insert(status.to_string());
            }
        }
        let labels = [
            (
                "inference",
                self.t("Includes inference", "Có suy luận"),
            ),
            (
                "uncertain",
                self.t("Includes uncertain points", "Có điểm chưa chắc chắn"),
            ),
            (
                "background",
                self.t("Includes added background", "Có kiến thức bổ sung"),
            ),
        ];
        let mut provenance = HashSet::new();
        if let Some(process) = non_null(figure, "process") {
            for series in array(process, "series") {
                if let Some(value) = series.get("provenance").and_then(Value::as_str) {
                    provenance.insert(value.to_string());
                }
            }
        } else if let Some(region_map) = non_null(figure, "region_map") {
            if let Some(value) = region_map.get("provenance").and_then(Value::as_str) {
                provenance.insert(value.to_string());
            }
        }
        let values = [
            (
                "source",
                self.t("Values stated in the source", "Số liệu theo nguồn"),
            ),
            (
                "background",
                self.t(
                    "Reference values, not from the source",
                    "Số liệu tham khảo, không có trong nguồn",
                ),
            ),
            (
                "illustrative",
                self.t(
                    "Illustrative shape: no real values",
                    "Hình dáng minh họa: không phải số liệu thật",
                ),
            ),
        ];
        let mut marks = String::new();
        for (name, label) in labels {
            if statuses.contains(name) {
                marks.push_str(&format!(
                    r#"<span class="status-badge fig-badge {name}">{label}</span>"#
                ));
            }
        }
        for (name, label) in values {
            if provenance.contains(name) {
                marks.push_str(&format!(
                    r#"<span class="fig-badge provenance-{name}">{label}</span>"#
                ));
            }
        }
        if non_null(figure, "what_if").is_some() {
            marks.push_str(&format!(
                r#"<span class="fig-badge provenance-illustrative">{}</span>"#,
                self.t("Direction only, not size", "Chỉ chiều tăng giảm, không phải mức độ")
            ));
        }
        if marks.is_empty() {
            String::new()
        } else {
            format!(r#"<div class="fig-badges">{marks}</div>"#)
        }
    }
}

/// Python `text(spec, key)` without borrowing rules inside format strings.
fn text_from(value: &Value, key: &str) -> String {
    text(value, key)
}

fn meter(level: i64, label: &str) -> String {
    let pips = (0..4)
        .map(|index| {
            format!(
                r#"<i class="{}"></i>"#,
                if index < level { "on" } else { "" }
            )
        })
        .collect::<String>();
    format!(
        r#"<span class="fig-meter" role="img" aria-label="{}: {level}/4">{pips}</span>"#,
        e(label)
    )
}

/// A small schematic of the subject in one state; known property keys change the drawing.
fn glyph(subject: &str, properties: &[Value]) -> String {
    let mut level: HashMap<String, i64> = HashMap::new();
    for property in properties {
        if let Some(key) = property.get("key").and_then(Value::as_str) {
            level.insert(
                key.to_string(),
                property.get("level").and_then(Value::as_i64).unwrap_or(0),
            );
        }
    }
    let level_of = |key: &str, fallback: i64| *level.get(key).unwrap_or(&fallback);
    let mut parts = String::new();
    match subject {
        "bean" => {
            let scale = 0.82 + 0.06 * level_of("volume", 1) as f64;
            let colour = BEAN_COLOURS[level_of("color", 1).clamp(0, 4) as usize];
            for index in 0..level_of("moisture", 0) {
                let x = 20 + index * 9;
                let y = 22 + (index % 2) * 8;
                parts.push_str(&format!(
                    r#"<path class="glyph-water" d="M {x} {} C {} {y}, {} {}, {x} {} C {} {}, {} {y}, {x} {} Z"/>"#,
                    y - 7,
                    x - 5,
                    x - 4,
                    y + 4,
                    y + 4,
                    x + 4,
                    y + 4,
                    x + 5,
                    y - 7
                ));
            }
            let mut bean = format!(
                r#"<g transform="translate(64 64) rotate(-20) scale({scale:.2})"><ellipse class="glyph-bean" style="fill:{colour}" rx="32" ry="42"/><path class="glyph-crease" d="M 0 -36 C -12 -18, 12 -6, 0 8 S -10 28, 0 36"/>"#
            );
            for index in 0..level_of("cracks", 0) {
                let y = -24 + index * 15;
                bean.push_str(&format!(
                    r#"<path class="glyph-crack" d="M 30 {y} l -9 3 l 4 4 l -8 3"/>"#
                ));
            }
            for index in 0..level_of("oil", 0) {
                bean.push_str(&format!(
                    r#"<ellipse class="glyph-oil" cx="{}" cy="{}" rx="4" ry="2.2"/>"#,
                    -14 + index * 6,
                    -20 + index * 12
                ));
            }
            for index in 0..level_of("porosity", 0) * 3 {
                bean.push_str(&format!(
                    r#"<circle class="glyph-pore" cx="{}" cy="{}" r="1.8"/>"#,
                    -18 + (index * 13) % 34,
                    -26 + (index * 17) % 54
                ));
            }
            if level_of("pressure", 0) > 0 {
                bean.push_str(r#"<ellipse class="glyph-pressure" rx="20" ry="27"/>"#);
                for index in 0..level_of("pressure", 0) {
                    let angle = index * 90 + 45;
                    bean.push_str(&format!(
                        r#"<path class="glyph-push" d="M 0 0 L 0 -20" transform="rotate({angle}) translate(0 -8)"/>"#
                    ));
                }
            }
            parts.push_str(&bean);
            parts.push_str("</g>");
        }
        "particle" => {
            let dissolved = level_of("dissolved", 0);
            if level_of("moisture", 0) > 0 {
                parts.push_str(&format!(
                    r#"<circle class="glyph-halo" cx="64" cy="64" r="54" style="opacity:{:.2}"/>"#,
                    0.15 + 0.12 * level_of("moisture", 0) as f64
                ));
            }
            let shape = "M 64 22 L 94 34 L 104 66 L 88 98 L 54 104 L 28 84 L 24 50 Z";
            parts.push_str(&format!(r#"<path class="glyph-grounds" d="{shape}"/>"#));
            let core = 1.0 - dissolved as f64 * 0.2;
            parts.push_str(&format!(
                r#"<path class="glyph-solubles" d="{shape}" transform="translate(64 64) scale({core:.2}) translate(-64 -64)"/>"#
            ));
            for index in 0..dissolved * 2 {
                let x = 14 + (index * 29) % 100;
                let y = 14 + (index * 47) % 100;
                parts.push_str(&format!(
                    r#"<circle class="glyph-solute" cx="{x}" cy="{y}" r="3"/>"#
                ));
            }
        }
        _ => {
            let first = properties
                .first()
                .and_then(|property| property.get("level"))
                .and_then(Value::as_i64)
                .unwrap_or(0);
            parts.push_str(&format!(
                r#"<rect class="glyph-generic" x="24" y="24" width="80" height="80" rx="18" style="opacity:{:.2}"/>"#,
                0.3 + 0.17 * first as f64
            ));
        }
    }
    format!(r#"<svg class="fig-glyph" viewBox="0 0 128 128" aria-hidden="true">{parts}</svg>"#)
}

fn table(head: &[String], rows: &[Vec<String>], caption: &str) -> String {
    let head = head
        .iter()
        .map(|cell| format!(r#"<th scope="col">{}</th>"#, e(cell)))
        .collect::<String>();
    let body = rows
        .iter()
        .map(|row| {
            format!(
                "<tr>{}</tr>",
                row.iter()
                    .map(|cell| format!("<td>{}</td>", e(cell)))
                    .collect::<String>()
            )
        })
        .collect::<String>();
    format!(
        r#"<div class="fig-table-scroll"><table class="fig-data"><caption>{}</caption><thead><tr>{head}</tr></thead><tbody>{body}</tbody></table></div>"#,
        e(caption)
    )
}

fn process(figure: &Value, ctx: &FigureContext, index: usize) -> Value {
    let spec = non_null(figure, "process").cloned().unwrap_or(Value::Null);
    let t = |en: &str, vn: &str| ctx.t(en, vn);
    let chips = array(&spec, "phases")
        .iter()
        .map(|phase| {
            format!(
                r#"<button type="button" data-phase="{}" aria-pressed="false">{}</button>"#,
                e(&text(phase, "id")),
                e(&text(phase, "label"))
            )
        })
        .collect::<String>();
    let mut glyph_states: HashMap<String, Value> = HashMap::new();
    for state in array(&spec, "states") {
        glyph_states.insert(text(&state, "phase_id"), state);
    }
    let ordinal = spec.get("axis").and_then(Value::as_str) != Some("time")
        && text(&spec, "axis_unit").is_empty();
    let span = |phase: &Value| {
        if ordinal {
            String::new()
        } else {
            format!(
                " · {}–{}",
                ctx.at(&spec, f64_of(phase, "start")),
                ctx.at(&spec, f64_of(phase, "end"))
            )
        }
    };
    let mut cards = String::new();
    for (index, phase) in array(&spec, "phases").iter().enumerate() {
        let Some(state) = glyph_states.get(&text(phase, "id")) else {
            continue;
        };
        let rows = array(state, "properties")
            .iter()
            .map(|property| {
                format!(
                    r#"<li><span class="fig-prop-label">{}</span>{}<span class="fig-prop-text">{}</span></li>"#,
                    e(&text(property, "label")),
                    meter(
                        property.get("level").and_then(Value::as_i64).unwrap_or(0),
                        &text(property, "label")
                    ),
                    e(&text(property, "text"))
                )
            })
            .collect::<String>();
        cards.push_str(&format!(
            r#"<article role="listitem" class="fig-state" data-phase="{}">{glyph}<div><p class="fig-state-time">{:02}{}</p><h3>{}</h3><p>{}</p><ul class="fig-props">{rows}</ul></div></article>"#,
            e(&text(phase, "id")),
            index + 1,
            span(phase),
            e(&text(phase, "label")),
            e(&text(state, "caption")),
            glyph = glyph(
                spec.get("subject").and_then(Value::as_str).unwrap_or("generic"),
                &array(state, "properties")
            ),
        ));
    }
    let states = if cards.is_empty() {
        String::new()
    } else {
        format!(
            r#"<div class="fig-states" role="list" aria-label="{}">{cards}</div>"#,
            e(&text(&spec, "subject_label"))
        )
    };
    let unit = |series: &Value| {
        if text(series, "unit").is_empty() {
            String::new()
        } else {
            format!(" ({})", text(series, "unit"))
        }
    };
    let mut tables = if ordinal {
        vec![table(
            &[t("Phase", "Giai đoạn"), t("What happens", "Diễn biến")],
            &array(&spec, "phases")
                .iter()
                .map(|phase| vec![text(phase, "label"), text(phase, "note")])
                .collect::<Vec<_>>(),
            &t("Phases", "Các giai đoạn"),
        )]
    } else {
        vec![table(
            &[
                t("Phase", "Giai đoạn"),
                t("From", "Từ"),
                t("To", "Đến"),
                t("What happens", "Diễn biến"),
            ],
            &array(&spec, "phases")
                .iter()
                .map(|phase| {
                    vec![
                        text(phase, "label"),
                        ctx.at(&spec, f64_of(phase, "start")),
                        ctx.at(&spec, f64_of(phase, "end")),
                        text(phase, "note"),
                    ]
                })
                .collect::<Vec<_>>(),
            &t("Phases", "Các giai đoạn"),
        )]
    };
    if !array(&spec, "events").is_empty() && !ordinal {
        tables.push(table(
            &[t("Event", "Mốc"), t("At", "Tại")],
            &array(&spec, "events")
                .iter()
                .map(|event| vec![text(event, "label"), ctx.at(&spec, f64_of(event, "at"))])
                .collect::<Vec<_>>(),
            &t("Events", "Các mốc"),
        ));
    }
    for series in array(&spec, "series") {
        if series.get("provenance").and_then(Value::as_str) == Some("illustrative") {
            continue;
        }
        let caption = format!(
            "{}{}",
            text(&series, "label"),
            if series.get("provenance").and_then(Value::as_str) == Some("source") {
                t(" · stated in the source", " · theo nguồn")
            } else {
                t(" · reference values", " · số liệu tham khảo")
            }
        );
        tables.push(table(
            &[
                text(&spec, "axis_label"),
                format!("{}{}", text(&series, "label"), unit(&series)),
            ],
            &array(&series, "points")
                .iter()
                .map(|point| vec![ctx.at(&spec, f64_of(point, "x")), number(f64_of(point, "y"), ctx.vi)])
                .collect::<Vec<_>>(),
            &caption,
        ));
    }
    let mut grid = String::new();
    if !array(&spec, "compounds").is_empty() {
        let head = array(&spec, "phases")
            .iter()
            .map(|phase| {
                format!(
                    r#"<th scope="col" data-phase="{}">{}</th>"#,
                    e(&text(phase, "id")),
                    e(&text(phase, "label"))
                )
            })
            .collect::<String>();
        let rows = array(&spec, "compounds")
            .iter()
            .map(|lane| {
                let cells = array(&spec, "phases")
                    .iter()
                    .zip(array(lane, "levels"))
                    .map(|(phase, level)| {
                        format!(
                            r#"<td data-phase="{}">{}</td>"#,
                            e(&text(phase, "id")),
                            meter(level.as_i64().unwrap_or(0), &text(lane, "name"))
                        )
                    })
                    .collect::<String>();
                format!(r#"<tr><th scope="row">{}</th>{cells}</tr>"#, e(&text(lane, "name")))
            })
            .collect::<String>();
        grid = format!(
            r#"<div class="fig-table-scroll"><table class="fig-compounds"><caption>{}</caption><thead><tr><td></td>{head}</tr></thead><tbody>{rows}</tbody></table></div>"#,
            t("Relative amounts in each phase", "Lượng tương đối ở mỗi giai đoạn")
        );
        let mut head = vec![t("Compound", "Hợp chất")];
        head.extend(
            array(&spec, "phases")
                .iter()
                .map(|phase| text(phase, "label")),
        );
        let rows = array(&spec, "compounds")
            .iter()
            .map(|lane| {
                let mut row = vec![text(lane, "name")];
                row.extend(
                    array(lane, "levels")
                        .iter()
                        .map(|level| format!("{}/4", level.as_i64().unwrap_or(0))),
                );
                row
            })
            .collect::<Vec<_>>();
        tables.push(table(
            &head,
            &rows,
            &t(
                "Relative amount in each phase (0 none – 4 very high)",
                "Lượng tương đối ở mỗi giai đoạn (0 không có – 4 rất nhiều)",
            ),
        ));
    }
    let data = json!({
        "axis": spec.get("axis").cloned().unwrap_or(Value::Null),
        "axis_label": spec.get("axis_label").cloned().unwrap_or(Value::Null),
        "axis_unit": spec.get("axis_unit").cloned().unwrap_or(Value::Null),
        "phases": array(&spec, "phases").iter().map(|phase| json!({
            "id": phase.get("id").cloned().unwrap_or(Value::Null),
            "label": phase.get("label").cloned().unwrap_or(Value::Null),
            "start": phase.get("start").cloned().unwrap_or(Value::Null),
            "end": phase.get("end").cloned().unwrap_or(Value::Null),
            "note": phase.get("note").cloned().unwrap_or(Value::Null),
        })).collect::<Vec<_>>(),
        "events": array(&spec, "events").iter().map(|event| json!({
            "at": event.get("at").cloned().unwrap_or(Value::Null),
            "label": event.get("label").cloned().unwrap_or(Value::Null),
        })).collect::<Vec<_>>(),
        "series": array(&spec, "series").iter().map(|series| json!({
            "id": series.get("id").cloned().unwrap_or(Value::Null),
            "label": series.get("label").cloned().unwrap_or(Value::Null),
            "unit": series.get("unit").cloned().unwrap_or(Value::Null),
            "provenance": series.get("provenance").cloned().unwrap_or(Value::Null),
            "points": series.get("points").cloned().unwrap_or(Value::Null),
        })).collect::<Vec<_>>(),
        "compounds": array(&spec, "compounds").iter().map(|lane| json!({
            "name": lane.get("name").cloned().unwrap_or(Value::Null),
            "levels": lane.get("levels").cloned().unwrap_or(Value::Null),
            "note": lane.get("note").cloned().unwrap_or(Value::Null),
        })).collect::<Vec<_>>(),
    });
    let phases = array(&spec, "phases");
    let low = phases.first().map(|phase| f64_of(phase, "start")).unwrap_or(0.0);
    let high = phases.last().map(|phase| f64_of(phase, "end")).unwrap_or(0.0);
    let log_name = match spec.get("subject").and_then(Value::as_str) {
        Some("bean") => t("Compare a roast log", "So với log rang của bạn"),
        Some("particle") => t("Compare a shot log", "So với log chiết của bạn"),
        _ => t("Compare a data log", "So với dữ liệu của bạn"),
    };
    let log = if spec.get("axis").and_then(Value::as_str) == Some("time") && ctx.mode == "page" {
        format!(
            r#"<button type="button" class="fig-log" data-label="{0}">{0}</button><input type="file" class="fig-log-file" accept=".alog,.csv,.txt,.tsv" hidden><span class="fig-log-status" aria-live="polite"></span>"#,
            e(&log_name)
        )
    } else {
        String::new()
    };
    // Without curves (and, on a slide, without lanes) the chart is only the phase band.
    let compact = array(&spec, "series").is_empty()
        && (ctx.mode == "slide" || array(&spec, "compounds").is_empty());
    let controls = format!(
        r#"<div class="fig-phases" role="group" aria-label="{}">{chips}</div><div class="fig-chart{}" aria-hidden="true"></div><div class="fig-controls"><label class="fig-scrub-label" for="scrub-{index}">{}</label><input id="scrub-{index}" class="fig-scrubber" type="range" min="{}" max="{}" step="{}" value="{}"><button type="button" class="fig-play" aria-pressed="false">{}</button>{log}</div><p class="fig-readout"></p><p class="fig-announce sr-only" role="status" aria-live="polite"></p>"#,
        t("Phases", "Các giai đoạn"),
        if compact { " compact" } else { "" },
        e(&text(&spec, "axis_label")),
        float_repr(low),
        float_repr(high),
        format!("{:.4}", (high - low) / 400.0),
        float_repr(low),
        t("Play", "Chạy")
    );
    let details = format!(
        r#"<details class="fig-table"><summary>{}</summary>{}</details>"#,
        t("Figure data", "Dữ liệu của hình"),
        tables.concat()
    );
    let script = format!(
        r#"<script type="application/json" class="figure-data">{}</script>"#,
        html_json(&data)
    );
    if ctx.mode == "slide" {
        let mut slide_data = data.clone();
        slide_data["compounds"] = json!([]);
        let slide_script = format!(
            r#"<script type="application/json" class="figure-data">{}</script>"#,
            html_json(&slide_data)
        );
        if compact {
            return json!({"slides": [{"title": text(figure, "title"), "content": format!(
                r#"<div class="figure fig-slide" data-figure="process" data-key="fig{index}">{}{controls}{states}{grid}{slide_script}</div>"#,
                ctx.badges(figure)
            )}]});
        }
        let mut slides = vec![json!({"title": text(figure, "title"), "content": format!(
            r#"<div class="figure fig-slide" data-figure="process" data-key="fig{index}">{}{controls}{slide_script}</div>"#,
            ctx.badges(figure)
        )})];
        if !states.is_empty() || !grid.is_empty() {
            let title = if states.is_empty() {
                t("Compounds through the phases", "Các hợp chất qua từng giai đoạn")
            } else if ctx.vi {
                format!("{} thay đổi thế nào", text(&spec, "subject_label"))
            } else {
                format!(
                    "How the {} changes",
                    text(&spec, "subject_label").to_lowercase()
                )
            };
            slides.push(json!({"title": title, "content": format!(
                r#"<div class="figure fig-slide fig-slide-states" data-figure="process-states" data-key="fig{index}">{states}{grid}</div>"#
            )}));
        }
        return json!({"slides": slides});
    }
    let body = format!(
        "{}{}{}{}{}{}",
        ctx.badges(figure),
        controls,
        states,
        details,
        ctx.chips(&figure_ideas(figure)),
        script
    );
    json!({"body": format!(r#"<div class="figure" data-figure="process" data-key="fig{index}">{body}</div>"#)})
}

fn flow_name(kind: &str) -> (&'static str, &'static str) {
    FLOW_NAMES
        .iter()
        .find(|(name, _, _)| *name == kind)
        .map(|(_, en, vn)| (*en, *vn))
        .unwrap_or(("Flow", "Dòng"))
}

fn apparatus(figure: &Value, ctx: &FigureContext, number: usize) -> Value {
    let spec = non_null(figure, "apparatus").cloned().unwrap_or(Value::Null);
    let template_id = text(&spec, "template");
    let template = apparatus::template(&template_id);
    let t = |en: &str, vn: &str| ctx.t(en, vn);
    let prefix = format!("fig{number}");
    let mut kinds: Vec<String> = Vec::new();
    for flow in array(&spec, "flows") {
        let kind = text(&flow, "kind");
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    let markers = kinds
        .iter()
        .map(|kind| {
            format!(
                r#"<marker id="{prefix}-arrow-{kind}" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="5" markerHeight="5" orient="auto-start-reverse"><path class="marker-{kind}" d="M 0 0 L 10 5 L 0 10 z"/></marker>"#
            )
        })
        .collect::<String>();
    let mut flows = String::new();
    for flow in array(&spec, "flows") {
        let kind = text(&flow, "kind");
        let path_id = text(&flow, "path");
        let paths = template
            .map(|template| template.path_data(&path_id))
            .unwrap_or_default()
            .iter()
            .map(|d| {
                format!(
                    r#"<path class="flow-line" d="{d}" marker-end="url(#{prefix}-arrow-{kind})"/>"#
                )
            })
            .collect::<String>();
        flows.push_str(&format!(
            r#"<g class="flow flow-{kind}" data-kind="{kind}" data-path="{}"><title>{}</title>{paths}</g>"#,
            e(&path_id),
            e(&text(&flow, "label"))
        ));
    }
    let mut callouts = String::new();
    for (index, part) in array(&spec, "parts").iter().enumerate() {
        let slot_id = text(part, "slot");
        let slot = template.and_then(|template| template.slot(&slot_id));
        let (x, y) = slot.map(|slot| slot.at).unwrap_or((0, 0));
        let leader = slot
            .and_then(|slot| slot.to)
            .map(|(to_x, to_y)| {
                format!(
                    r#"<line class="ap-leader" x1="{x}" y1="{y}" x2="{to_x}" y2="{to_y}"/>"#
                )
            })
            .unwrap_or_default();
        callouts.push_str(&format!(
            r#"<g class="ap-callout" data-slot="{}">{leader}<circle cx="{x}" cy="{y}" r="15"/><text x="{x}" y="{y}" dy=".35em">{}</text></g>"#,
            e(&slot_id),
            index + 1
        ));
    }
    let title_id = format!("{prefix}-title");
    let desc_id = format!("{prefix}-desc");
    let description = array(&spec, "parts")
        .iter()
        .enumerate()
        .map(|(index, part)| format!("{}. {}", index + 1, text(part, "label")))
        .collect::<Vec<_>>()
        .join("; ");
    let drawing = if let Some(template) = template {
        format!(
            r#"<svg class="ap-svg" viewBox="0 0 800 500" role="img" aria-labelledby="{title_id} {desc_id}"><title id="{title_id}">{}</title><desc id="{desc_id}">{}</desc><defs>{markers}</defs><g class="ap-drawing">{}</g><g class="ap-flows">{flows}</g><g class="ap-callouts">{callouts}</g></svg>"#,
            e(&text(figure, "title")),
            e(&description),
            template.drawing()
        )
    } else {
        String::new()
    };
    let layers = kinds
        .iter()
        .map(|kind| {
            let (en, vn) = flow_name(kind);
            format!(
                r#"<button type="button" class="fig-layer" data-kind="{kind}" aria-pressed="true"><span class="fig-key key-{kind}" aria-hidden="true"></span>{}</button>"#,
                t(en, vn)
            )
        })
        .collect::<String>();
    let motion = if kinds.is_empty() {
        String::new()
    } else {
        format!(
            r#"<button type="button" class="fig-motion" aria-pressed="false">{}</button>"#,
            t("Pause motion", "Dừng chuyển động")
        )
    };
    let toolbar = if kinds.is_empty() {
        String::new()
    } else {
        format!(
            r#"<div class="fig-layers" role="group" aria-label="{}">{layers}{motion}</div>"#,
            t("Show flows", "Hiện dòng chảy")
        )
    };
    let full = ctx.mode == "page";
    let parts = array(&spec, "parts")
        .iter()
        .map(|part| {
            let note = text(part, "note");
            format!(
                r#"<li data-slot="{}"><button type="button" class="fig-part">{}</button>{}</li>"#,
                e(&text(part, "slot")),
                e(&text(part, "label")),
                if full && !note.is_empty() {
                    format!("<p>{}</p>", e(&note))
                } else {
                    String::new()
                }
            )
        })
        .collect::<String>();
    let flow_list = array(&spec, "flows")
        .iter()
        .map(|flow| {
            let kind = text(flow, "kind");
            let (en, vn) = flow_name(&kind);
            format!(
                r#"<li><span class="fig-key key-{kind}" aria-hidden="true"></span><span><b>{}</b> · {}</span></li>"#,
                e(&text(flow, "label")),
                t(en, vn)
            )
        })
        .collect::<String>();
    let legend = format!(
        r#"<div class="fig-legend"><ol class="fig-parts">{parts}</ol>{}</div>"#,
        if !flow_list.is_empty() && full {
            format!(r#"<ul class="fig-flows">{flow_list}</ul>"#)
        } else {
            String::new()
        }
    );
    let body = format!(
        r#"{}{}<div class="fig-apparatus"><div class="fig-drawing">{drawing}</div>{legend}</div>"#,
        ctx.badges(figure),
        toolbar
    );
    if ctx.mode == "slide" {
        return json!({"slides": [{"title": text(figure, "title"), "content": format!(
            r#"<div class="figure fig-slide" data-figure="apparatus">{body}</div>"#
        )}]});
    }
    json!({"body": format!(
        r#"<div class="figure" data-figure="apparatus">{body}{}</div>"#,
        ctx.chips(&figure_ideas(figure))
    )})
}

fn region_map(figure: &Value, ctx: &FigureContext, _number: usize) -> Value {
    let spec = non_null(figure, "region_map").cloned().unwrap_or(Value::Null);
    let t = |en: &str, vn: &str| ctx.t(en, vn);
    let unit = |value: f64, name: &str| {
        format!("{} {name}", number(value, ctx.vi))
            .trim()
            .to_string()
    };
    let mut regions_html = String::new();
    for (index, region) in array(&spec, "regions").iter().enumerate() {
        let note = text(region, "note");
        regions_html.push_str(&format!(
            r#"<li data-region="{}" class="{}"><button type="button" class="fig-region-button"><b>{}</b> {}</button>{}</li>"#,
            index + 1,
            if region.get("emphasis").and_then(Value::as_bool) == Some(true) {
                "emphasis"
            } else {
                ""
            },
            index + 1,
            e(&text(region, "label")),
            if !note.is_empty() && ctx.mode == "page" {
                format!("<p>{}</p>", e(&note))
            } else {
                String::new()
            }
        ));
    }
    let mut rows: Vec<Vec<String>> = array(&spec, "regions")
        .iter()
        .map(|region| {
            vec![
                text(region, "label"),
                format!(
                    "{} – {}",
                    unit(f64_of(region, "x_min"), &text(&spec, "x_unit")),
                    unit(f64_of(region, "x_max"), &text(&spec, "x_unit"))
                ),
                format!(
                    "{} – {}",
                    unit(f64_of(region, "y_min"), &text(&spec, "y_unit")),
                    unit(f64_of(region, "y_max"), &text(&spec, "y_unit"))
                ),
            ]
        })
        .collect();
    for point in array(&spec, "points") {
        rows.push(vec![
            text(&point, "label"),
            unit(f64_of(&point, "x"), &text(&spec, "x_unit")),
            unit(f64_of(&point, "y"), &text(&spec, "y_unit")),
        ]);
    }
    let table = if spec.get("provenance").and_then(Value::as_str) != Some("illustrative") {
        format!(
            r#"<details class="fig-table"><summary>{}</summary>{}</details>"#,
            t("Figure data", "Dữ liệu của hình"),
            table(
                &[
                    t("Region or point", "Vùng hoặc điểm"),
                    text(&spec, "x_label"),
                    text(&spec, "y_label"),
                ],
                &rows,
                &text(figure, "title")
            )
        )
    } else {
        String::new()
    };
    let data = json!({
        "x_label": spec.get("x_label").cloned().unwrap_or(Value::Null),
        "x_unit": spec.get("x_unit").cloned().unwrap_or(Value::Null),
        "y_label": spec.get("y_label").cloned().unwrap_or(Value::Null),
        "y_unit": spec.get("y_unit").cloned().unwrap_or(Value::Null),
        "x_min": spec.get("x_min").cloned().unwrap_or(Value::Null),
        "x_max": spec.get("x_max").cloned().unwrap_or(Value::Null),
        "y_min": spec.get("y_min").cloned().unwrap_or(Value::Null),
        "y_max": spec.get("y_max").cloned().unwrap_or(Value::Null),
        "provenance": spec.get("provenance").cloned().unwrap_or(Value::Null),
        "regions": array(&spec, "regions").iter().map(|region| json!({
            "label": region.get("label").cloned().unwrap_or(Value::Null),
            "x_min": region.get("x_min").cloned().unwrap_or(Value::Null),
            "x_max": region.get("x_max").cloned().unwrap_or(Value::Null),
            "y_min": region.get("y_min").cloned().unwrap_or(Value::Null),
            "y_max": region.get("y_max").cloned().unwrap_or(Value::Null),
            "emphasis": region.get("emphasis").cloned().unwrap_or(Value::Null),
        })).collect::<Vec<_>>(),
        "points": array(&spec, "points").iter().map(|point| json!({
            "label": point.get("label").cloned().unwrap_or(Value::Null),
            "x": point.get("x").cloned().unwrap_or(Value::Null),
            "y": point.get("y").cloned().unwrap_or(Value::Null),
        })).collect::<Vec<_>>(),
    });
    let body = format!(
        r#"{}<div class="fig-map"><div class="fig-chart" aria-hidden="true"></div><ol class="fig-regions">{regions_html}</ol></div>{}<script type="application/json" class="figure-data">{}</script>"#,
        ctx.badges(figure),
        if ctx.mode == "page" { table } else { String::new() },
        html_json(&data)
    );
    if ctx.mode == "slide" {
        return json!({"slides": [{"title": text(figure, "title"), "content": format!(
            r#"<div class="figure fig-slide" data-figure="region_map">{body}</div>"#
        )}]});
    }
    json!({"body": format!(
        r#"<div class="figure" data-figure="region_map">{body}{}</div>"#,
        ctx.chips(&figure_ideas(figure))
    )})
}

fn what_if(figure: &Value, ctx: &FigureContext, _number: usize) -> Value {
    let spec = non_null(figure, "what_if").cloned().unwrap_or(Value::Null);
    let t = |en: &str, vn: &str| ctx.t(en, vn);
    let effects: Vec<(Value, String)> = array(&spec, "effects")
        .iter()
        .map(|effect| {
            let relationship_id = text(effect, "relationship_id");
            (
                ctx.relationships
                    .get(&relationship_id)
                    .cloned()
                    .unwrap_or(Value::Null),
                text(effect, "direction"),
            )
        })
        .collect();
    // Columns by the longest chain from a lever, at most four, so each idea sits
    // after its causes. The cap ends the relaxation when the effects form a loop.
    let levers = array(&spec, "levers");
    let lever_ids: Vec<String> = levers.iter().map(|lever| text(lever, "unit_id")).collect();
    let mut depth: HashMap<String, i64> = lever_ids.iter().map(|id| (id.clone(), 0)).collect();
    let mut order: Vec<String> = lever_ids.clone();
    for _ in 0..=effects.len() {
        let mut changed = false;
        for (relationship, _) in &effects {
            let source = text(relationship, "source");
            let target = text(relationship, "target");
            if depth.contains_key(&source) && !lever_ids.contains(&target) {
                let proposed = (depth[&source] + 1).min(3);
                if proposed > *depth.get(&target).unwrap_or(&-1) {
                    depth.insert(target.clone(), proposed);
                    order.push(target);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    for (relationship, _) in &effects {
        let source = text(relationship, "source");
        let target = text(relationship, "target");
        if !depth.contains_key(&source) {
            depth.insert(source.clone(), 0);
            order.push(source.clone());
        }
        let proposed = (depth[&source] + 1).min(3);
        if !depth.contains_key(&target) {
            depth.insert(target.clone(), proposed);
            order.push(target);
        }
    }
    let highest = depth.values().copied().max().unwrap_or(0);
    let columns: Vec<Vec<String>> = (0..=highest)
        .map(|level| {
            order
                .iter()
                .filter(|id| depth.get(*id) == Some(&level))
                .cloned()
                .collect()
        })
        .collect();
    let lever_names: HashMap<String, String> = levers
        .iter()
        .map(|lever| (text(lever, "unit_id"), text(lever, "label")))
        .collect();
    let levers_html = levers
        .iter()
        .map(|lever| {
            format!(
                r#"<div class="fig-lever" data-lever="{}"><span>{}</span><button type="button" data-sign="1" aria-pressed="false">↑ {}</button><button type="button" data-sign="-1" aria-pressed="false">↓ {}</button></div>"#,
                e(&text(lever, "unit_id")),
                e(&text(lever, "label")),
                t("Raise", "Tăng"),
                t("Lower", "Giảm")
            )
        })
        .collect::<String>();
    let node = |uid: &str| {
        let label = lever_names.get(uid).cloned().unwrap_or_else(|| {
            ctx.units
                .get(uid)
                .map(|unit| text(unit, "title"))
                .unwrap_or_default()
        });
        let select = if ctx.mode == "page" {
            format!(r#" data-select-unit="{}""#, e(uid))
        } else {
            String::new()
        };
        let (tag, close) = if ctx.mode == "page" {
            (r#"button type="button""#, "button")
        } else {
            ("div", "div")
        };
        format!(
            r#"<{tag} class="fig-node{}" data-node="{}" data-column="{}"{select}><strong>{}</strong><span class="fig-node-state"></span></{close}>"#,
            if lever_names.contains_key(uid) {
                " is-lever"
            } else {
                ""
            },
            e(uid),
            depth[uid],
            e(&label)
        )
    };
    let grid = columns
        .iter()
        .filter(|column| !column.is_empty())
        .map(|column| {
            format!(
                r#"<div class="fig-column">{}</div>"#,
                column.iter().map(|uid| node(uid)).collect::<String>()
            )
        })
        .collect::<String>();
    let arrow = |direction: &str| if direction == "increases" { "↑" } else { "↓" };
    let status_names = [
        ("inference", t("Inference", "Suy luận")),
        ("uncertain", t("Uncertain", "Chưa chắc chắn")),
        ("background", t("Added background", "Kiến thức bổ sung")),
    ];
    let listing = effects
        .iter()
        .map(|(relationship, direction)| {
            let status = relationship
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let badge = status_names
                .iter()
                .find(|(name, _)| *name == status)
                .map(|(_, label)| {
                    format!(r#" <span class="status-badge {status}">{label}</span>"#)
                })
                .unwrap_or_default();
            let source = text(relationship, "source");
            let target = text(relationship, "target");
            let source_label = lever_names.get(&source).cloned().unwrap_or_else(|| {
                ctx.units
                    .get(&source)
                    .map(|unit| text(unit, "title"))
                    .unwrap_or_default()
            });
            let target_label = ctx
                .units
                .get(&target)
                .map(|unit| text(unit, "title"))
                .unwrap_or_default();
            format!(
                r#"<li><b>{}</b> ↑ → <b>{}</b> {}<span class="muted"> · {}</span>{badge}</li>"#,
                e(&source_label),
                e(&target_label),
                arrow(direction),
                e(&text(relationship, "label"))
            )
        })
        .collect::<String>();
    let effects_data = json!({
        "effects": effects.iter().map(|(relationship, direction)| json!({
            "source": relationship.get("source").cloned().unwrap_or(Value::Null),
            "target": relationship.get("target").cloned().unwrap_or(Value::Null),
            "sign": if direction == "increases" { 1 } else { -1 },
        })).collect::<Vec<_>>(),
    });
    let body = format!(
        r#"{}<div class="fig-levers" role="group" aria-label="{}">{levers_html}<button type="button" class="fig-reset">{}</button></div><div class="fig-effects" style="--columns:{}"><svg class="fig-links" aria-hidden="true"></svg>{grid}</div><p class="fig-announce" role="status" aria-live="polite"></p><details class="fig-table"{}><summary>{}</summary><ul class="fig-effect-list">{listing}</ul></details><script type="application/json" class="figure-data">{}</script>"#,
        ctx.badges(figure),
        t("Settings", "Thông số"),
        t("Reset", "Đặt lại"),
        columns.iter().filter(|column| !column.is_empty()).count(),
        if ctx.mode == "slide" { " open" } else { "" },
        t("Effects stated in the source", "Các tác động theo nguồn"),
        html_json(&effects_data)
    );
    if ctx.mode == "slide" {
        return json!({"slides": [{"title": text(figure, "title"), "content": format!(
            r#"<div class="figure fig-slide" data-figure="what_if">{body}</div>"#
        )}]});
    }
    json!({"body": format!(
        r#"<div class="figure" data-figure="what_if">{body}{}</div>"#,
        ctx.chips(&figure_ideas(figure))
    )})
}

fn scale_ladder(figure: &Value, ctx: &FigureContext, _number: usize) -> Value {
    let spec = non_null(figure, "scale_ladder").cloned().unwrap_or(Value::Null);
    let levels = array(&spec, "levels");
    let items = levels
        .iter()
        .enumerate()
        .map(|(index, level)| {
            format!(
                r#"<li class="fig-level" style="--level:{index}"><span class="fig-lens-box" aria-hidden="true"><span class="fig-lens"></span></span><p class="fig-scale">{}</p><h3>{}</h3><p>{}</p></li>"#,
                e(&text(level, "scale")),
                e(&text(level, "title")),
                e(&text(level, "summary"))
            )
        })
        .collect::<String>();
    let body = format!(
        r#"{}<ol class="fig-ladder" style="--levels:{}">{items}</ol>"#,
        ctx.badges(figure),
        levels.len()
    );
    if ctx.mode == "slide" {
        return json!({"slides": [{"title": text(figure, "title"), "content": format!(
            r#"<div class="figure fig-slide" data-figure="scale_ladder">{body}</div>"#
        )}]});
    }
    json!({"body": format!(
        r#"<div class="figure" data-figure="scale_ladder">{body}{}</div>"#,
        ctx.chips(&figure_ideas(figure))
    )})
}

/// A plain number text ("1250000.5") written the Vietnamese way
/// ("1.250.000,5"): "." groups thousands and "," marks decimals (C5f).
fn vietnamese_number(plain: &str) -> String {
    let (sign, rest) = plain.strip_prefix('-').map_or(("", plain), |rest| ("-", rest));
    let (whole, fraction) = rest.split_once('.').unwrap_or((rest, ""));
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(digit);
    }
    if fraction.is_empty() { format!("{sign}{grouped}") } else { format!("{sign}{grouped},{fraction}") }
}

fn chart_parts(chart: &Value, ctx: &FigureContext) -> (Value, String) {
    let categories = array(chart, "categories");
    let mut head = vec![ctx.t("Category", "Danh mục")];
    let mut rows: Vec<Vec<String>> = categories.iter()
        .map(|category| vec![category.as_str().unwrap_or_default().to_string()])
        .collect();
    let mut drawn_series = Vec::new();
    for item in array(chart, "series") {
        let unit = crate::chart_map::series_unit(chart, &item);
        let label = text(&item, "label");
        head.push(label.clone());
        let mut drawn_values = Vec::new();
        for (row, value) in rows.iter_mut().zip(array(&item, "values")) {
            let illustrative = value["origin"] == "illustrative";
            let display = if illustrative {
                ctx.t("Illustrative", "Minh họa")
            } else {
                let mut display = text(&value, "text");
                if display.is_empty() {
                    display = f64_of(&value, "value").to_string();
                    if ctx.vi {
                        display = vietnamese_number(&display);
                    }
                }
                if !unit.is_empty() && !display.ends_with(unit) && !display.starts_with(unit) {
                    if unit != "%" {
                        display.push(' ');
                    }
                    display.push_str(unit);
                }
                display
            };
            row.push(display.clone());
            drawn_values.push(json!({
                "value": value["value"], "display": display, "illustrative": illustrative,
            }));
        }
        drawn_series.push(json!({"label": label, "unit": unit, "values": drawn_values}));
    }
    let data = json!({
        "form": chart["form"], "categories": categories,
        "series": drawn_series, "highlight": chart["highlight"],
    });
    let numbers = table(&head, &rows, &ctx.t("Chart values", "Số liệu biểu đồ"));
    (data, numbers)
}

fn chart(figure: &Value, ctx: &FigureContext) -> Value {
    let chart = &figure["chart"];
    let (data, numbers) = chart_parts(chart, ctx);
    let note = text(chart, "note");
    let plot = format!(
        r#"<div class="figure data-chart" data-chart-mode="{}"><div class="chart-panels"></div><script type="application/json" class="chart-data">{}</script></div>"#,
        ctx.mode,
        html_json(&data),
    );
    if ctx.mode == "slide" {
        return json!({"slides": [{
            "title": text(chart, "finding"),
            "content": plot,
            "notes_table": format!(r#"<div class="chart-numbers">{numbers}</div>"#),
            "note": note,
        }]});
    }
    let note = if note.is_empty() {
        String::new()
    } else {
        format!(r#"<p class="fig-caption">{}</p>"#, e(&note))
    };
    let body = format!(
        r#"<p class="chart-finding">{}</p>{plot}{note}<details class="fig-table chart-numbers" open><summary>{}</summary>{numbers}</details>"#,
        e(&text(chart, "finding")),
        ctx.t("Show the numbers", "Xem số liệu"),
    );
    json!({"body": body})
}

fn build(figure: &Value, ctx: &FigureContext, number: usize) -> Value {
    match figure.get("type").and_then(Value::as_str).unwrap_or_default() {
        "process" => process(figure, ctx, number),
        "apparatus" => apparatus(figure, ctx, number),
        "region_map" => region_map(figure, ctx, number),
        "what_if" => what_if(figure, ctx, number),
        "chart" => chart(figure, ctx),
        _ => scale_ladder(figure, ctx, number),
    }
}

/// Page sections; reader.js moves them after the learning views and links them in the view menu.
pub fn figure_sections(knowledge: &Value, plan: Option<&Value>) -> String {
    let figures = plan.map(|plan| array(plan, "figures")).unwrap_or_default();
    if figures.is_empty() {
        return String::new();
    }
    let ctx = FigureContext::new(knowledge, "page");
    let mut sections = String::new();
    for (number, figure) in figures.iter().enumerate() {
        let number = number + 1;
        let built = build(figure, &ctx, number);
        let caption = if text(figure, "caption").is_empty() {
            String::new()
        } else {
            format!(r#"<p class="fig-caption">{}</p>"#, e(&text(figure, "caption")))
        };
        sections.push_str(&format!(
            r#"<section class="visual-section figure-section" id="figure-{number}" data-figure-type="{}" data-title="{}"><div class="section-heading"><p class="eyebrow">{} {number:02} / {}</p><h2>{}</h2><p>{}</p></div>{caption}{}</section>"#,
            e(&text(figure, "type")),
            e(&text(figure, "title")),
            ctx.t("FIGURE", "HÌNH"),
            ctx.t("EXPLORE", "KHÁM PHÁ"),
            e(&text(figure, "title")),
            e(&text(figure, "reader_question")),
            built.get("body").and_then(Value::as_str).unwrap_or_default()
        ));
    }
    format!(r#"<div id="process-figures">{sections}</div>"#)
}

pub fn figure_slides(knowledge: &Value, figure: &Value, number: usize) -> Vec<Value> {
    let ctx = FigureContext::new(knowledge, "slide");
    build(figure, &ctx, number)
        .get("slides")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// The page renderer validates the plan before it draws anything.
pub fn check_page_figures(knowledge: &Value, source: &Value, plan: Option<&Value>) -> Result<(), String> {
    if let Some(plan) = plan {
        validate_figures(knowledge, plan, None, None, Some(source))?;
    }
    Ok(())
}

/// Use the original plan for legacy pieces and omit invalid charts before
/// rendering. A chart value may be proved by the source passages its ideas
/// cite (D11). The plan's `dropped` record is not read here.
pub fn figure_plan_for_render<'a>(
    knowledge: &Value, source: &Value, plan: Option<&'a Value>,
) -> Result<Option<std::borrow::Cow<'a, Value>>, String> {
    let Some(plan) = plan else { return Ok(None) };
    let plan = if plan["figures"].as_array().is_some_and(|figures| {
        figures.iter().any(|figure| figure["type"] == "chart")
    }) {
        let mut checked = plan.clone();
        crate::models::discard_invalid_charts(knowledge, &mut checked, None, Some(source));
        std::borrow::Cow::Owned(checked)
    } else {
        std::borrow::Cow::Borrowed(plan)
    };
    check_page_figures(knowledge, source, Some(&plan))?;
    Ok(Some(plan))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_numbers_like_python() {
        assert_eq!(number(100.0, false), "100");
        assert_eq!(number(0.5, false), "0.5");
        assert_eq!(number(12.25, false), "12.25");
        assert_eq!(number(12.5, true), "12,5");
        assert_eq!(float_repr(0.0), "0.0");
        assert_eq!(float_repr(60.0), "60.0");
        assert_eq!(float_repr(60.25), "60.25");
    }

    #[test]
    fn a_chart_value_without_text_follows_the_piece_language() {
        let chart = json!({"form": "ranked_bar", "unit": "đồng", "categories": ["A", "B", "C", "D"],
            "series": [{"label": "Giá trị", "values": [
                {"value": 41200.0, "origin": "source"}, {"value": 1250000.5, "origin": "source"},
                {"value": -3.5, "origin": "source"}, {"value": 999.0, "text": "999", "origin": "source"},
            ]}]});
        let shown = |vi: bool| {
            let ctx = FigureContext { vi, mode: "page", units: HashMap::new(), relationships: HashMap::new() };
            let (data, _) = chart_parts(&chart, &ctx);
            data["series"][0]["values"].as_array().unwrap().iter()
                .map(|value| value["display"].as_str().unwrap().to_string()).collect::<Vec<_>>()
        };
        assert_eq!(shown(true), ["41.200 đồng", "1.250.000,5 đồng", "-3,5 đồng", "999 đồng"]);
        // English and unknown languages keep today's text.
        assert_eq!(shown(false), ["41200 đồng", "1250000.5 đồng", "-3.5 đồng", "999 đồng"]);
    }

    #[test]
    fn formats_clocks_and_units() {
        let ctx = FigureContext {
            vi: false,
            mode: "page",
            units: HashMap::new(),
            relationships: HashMap::new(),
        };
        assert_eq!(ctx.at(&json!({"axis": "time"}), 60.0), "1:00");
        assert_eq!(
            ctx.at(&json!({"axis": "position", "axis_unit": "cm"}), 2.0),
            "2 cm"
        );
    }

    #[test]
    fn draws_bean_water_path_like_python() {
        let glyph = glyph(
            "bean",
            &[json!({"key": "moisture", "level": 1})],
        );
        assert!(glyph.contains(
            r#"d="M 20 15 C 15 22, 16 26, 20 26 C 24 26, 25 22, 20 15 Z""#
        ));
    }
}
