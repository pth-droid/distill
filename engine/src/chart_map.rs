//! The chart selection map is shared by the validator, schema and model input.

use std::sync::OnceLock;

use serde_json::{json, Value};

pub fn catalogue() -> &'static Value {
    static MAP: OnceLock<Value> = OnceLock::new();
    MAP.get_or_init(|| serde_json::from_str(include_str!("chart_map.json")).expect("valid chart map"))
}

pub fn forms() -> &'static serde_json::Map<String, Value> {
    catalogue()["forms"].as_object().expect("chart forms")
}

#[allow(dead_code)] // C4 sends this catalogue to the model.
pub fn model_selection_map() -> Value {
    json!({"forms": forms(), "share_limits": catalogue()["share_limits"]})
}

pub fn drawing_styles() -> Value {
    let looks = catalogue()["looks"].as_object().expect("chart looks");
    let styles: serde_json::Map<_, _> = looks.iter()
        .map(|(id, look)| (id.clone(), look["drawing"].clone()))
        .collect();
    json!({"neutral": catalogue()["neutral"], "looks": styles})
}

fn items<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value[key].as_array().map(Vec::as_slice).unwrap_or_default()
}

pub fn series_unit<'a>(chart: &'a Value, series: &'a Value) -> &'a str {
    series["unit"].as_str().or_else(|| chart["unit"].as_str()).unwrap_or_default()
}

fn outside_limit(form: &Value, field: &str, count: usize, name: &str) -> Option<String> {
    let [min, max] = [0, 1].map(|index| form[field][index].as_u64().expect("chart map limit") as usize);
    if count < min {
        Some(format!("{count} {name}, fewer than {min}"))
    } else if count > max {
        Some(format!("{count} {name}, more than {max}"))
    } else {
        None
    }
}

fn mark_values(series: &Value) -> impl Iterator<Item = f64> + '_ {
    items(series, "values").iter().filter_map(|mark| mark["value"].as_f64())
}

fn steps_balance(series: &Value) -> bool {
    let marks = items(series, "values");
    let Some((last, steps)) = marks.split_last() else { return false };
    let sum: f64 = steps.iter().filter_map(|mark| mark["value"].as_f64()).sum();
    let result = last["value"].as_f64().unwrap_or(0.0);
    let spelling = last["text"].as_str().map(str::to_owned).unwrap_or_else(|| result.to_string());
    let decimal_places = spelling
        .split_once(['.', ','])
        .map_or(0, |(_, tail)| tail.bytes().take_while(u8::is_ascii_digit).count());
    let tolerance = 0.5 * 10_f64.powi(-(decimal_places as i32));
    (sum - result).abs() <= tolerance + f64::EPSILON * result.abs().max(sum.abs()) * steps.len() as f64
}

fn rejection(id: &str, chart: &Value) -> Option<String> {
    let form = &forms()[id];
    let categories = items(chart, "categories");
    let series = items(chart, "series");
    let axis = chart["axis"].as_str().unwrap_or("names");
    if id != "scatter" && series.iter().any(|item| series_unit(chart, item) != series_unit(chart, &series[0])) {
        return Some("the measures use different units".into());
    }
    if let Some(reason) = outside_limit(form, "categories", categories.len(), form["category_name"].as_str().unwrap_or("categories"))
        .or_else(|| outside_limit(form, "series", series.len(), "series"))
    {
        return Some(reason);
    }
    if let Some(required) = form["axis"].as_str().filter(|required| *required != axis) {
        return Some(format!("the axis must describe {required}"));
    }
    let limits = &catalogue()["share_limits"];
    for rule in items(form, "avoid") {
        let reason = match rule.as_str().expect("chart rule") {
            "time_axis" if axis == "time" => "the categories are ordered in time",
            "negative" if series.iter().flat_map(mark_values).any(|value| value < 0.0) => "the values include a negative number",
            "empty_whole" if series.iter().any(|item| mark_values(item).sum::<f64>() <= 0.0) => "a whole has no positive total",
            "unbalanced_steps" if !steps_balance(&series[0]) => "the signed steps do not add to the result",
            "negative_size" if series.get(2).is_some_and(|item| mark_values(item).any(|value| value < 0.0)) => "a bubble size is negative",
            "bad_percent_total" if series_unit(chart, &series[0]) == "%" &&
                (mark_values(&series[0]).sum::<f64>() - 100.0).abs() > limits["percent_total_tolerance"].as_f64().unwrap() =>
                    "the percentage total differs from 100",
            "close_parts" if close_parts(&series[0], limits["minimum_lead_points"].as_f64().unwrap()) =>
                    "the two largest parts are too close in share",
            _ => continue,
        };
        return Some(reason.into());
    }
    None
}

fn close_parts(series: &Value, minimum_lead: f64) -> bool {
    let mut values: Vec<f64> = mark_values(series).collect();
    values.sort_by(|a, b| b.total_cmp(a));
    let total: f64 = values.iter().sum();
    total > 0.0 && (values[0] - values[1]) / total * 100.0 < minimum_lead
}

pub fn select(chart: &mut Value) -> Result<(), String> {
    let first = chart["first_form"].as_str().or_else(|| chart["form"].as_str())
        .ok_or("Chart form must be a string")?.to_owned();
    let mut current = first.as_str();
    let label = |id: &str| forms()[id]["label"].as_str().expect("chart form name");
    if !forms().contains_key(current) {
        return Err("Unknown chart form".into());
    }
    let mut visited = Vec::new();
    let mut first_reason = None;
    loop {
        let Some(reason) = rejection(current, chart) else {
            let reason = if let Some(reason) = first_reason {
                chart["first_form"] = json!(first);
                format!("{} -> {}: {reason}", label(&first), label(current))
            } else {
                let count = items(chart, "categories").len();
                let measures = items(chart, "series").len();
                let category = forms()[current]["category_name"].as_str()
                    .unwrap_or(if count == 1 { "category" } else { "categories" });
                let signals = if measures == 1 { "one measure".to_owned() } else { format!("{measures} series") };
                chart.as_object_mut().expect("chart object").shift_remove("first_form");
                format!("{}: {count} {category}, {signals}", label(current))
            };
            chart["form"] = json!(current);
            chart["form_reason"] = json!(reason);
            return Ok(());
        };
        visited.push(current);
        first_reason.get_or_insert(reason);
        if visited.len() > 3 {
            break;
        }
        let candidates = items(&forms()[current], "use_instead");
        let mut next = candidates.iter().filter_map(Value::as_str).filter(|id| !visited.contains(id));
        let Some(preferred) = next.next() else { break };
        current = if rejection(preferred, chart).is_none() {
            preferred
        } else {
            next.find(|id| rejection(id, chart).is_none()).unwrap_or(preferred)
        };
    }
    Err(format!("No chart form fits: {}", first_reason.unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chart_map_covers_the_drawable_forms_and_looks() {
        let expected = ["ranked_bar", "grouped_column", "stacked_column", "line", "area",
            "before_and_after", "waterfall", "pie", "donut", "share_bar", "scatter"];
        assert_eq!(forms().len(), expected.len());
        for id in expected {
            let item = &forms()[id];
            assert!(item["question"].is_string() && item["signals"].is_string());
            assert!(items(item, "use_instead").iter().all(|target| forms().contains_key(target.as_str().unwrap())));
        }
        let details: Value = serde_json::from_str(include_str!("look_details.json")).unwrap();
        let looks = catalogue()["looks"].as_object().unwrap();
        assert_eq!(looks.len(), items(&details, "looks").len());
        for look in items(&details, "looks") {
            let entry = &looks[look["id"].as_str().unwrap()];
            assert!(entry["style"].is_string());
            assert!(entry["drawing"].as_object().is_some_and(|drawing| !drawing.is_empty()));
            assert!(!items(entry, "tie_break").is_empty());
            assert!(items(entry, "tie_break").iter().all(|target| forms().contains_key(target.as_str().unwrap())));
        }
    }

    #[test]
    fn chart_drawing_defaults_and_look_overrides_ship_without_selection_rules() {
        let styles = drawing_styles();
        assert_eq!(styles["neutral"], catalogue()["neutral"]);
        assert_eq!(styles["looks"]["contrast"], catalogue()["looks"]["contrast"]["drawing"]);
        assert!(styles["looks"]["editorial"]["legend"] == false);
        assert!(styles.get("forms").is_none());
        assert!(model_selection_map().get("looks").is_none());
    }

    #[test]
    fn chart_model_map_and_schema_come_from_the_catalogue() {
        let schema = crate::schemas::figure_set();
        assert_eq!(model_selection_map()["forms"], catalogue()["forms"]);
        assert_eq!(schema["$defs"]["ChartSpec"]["properties"]["form"]["enum"],
            json!(forms().keys().collect::<Vec<_>>()));
        assert!(schema["$defs"]["ChartSpec"]["properties"].get("form_reason").is_none());
        assert!(schema["$defs"]["ChartSpec"]["properties"].get("first_form").is_none());
    }
}
