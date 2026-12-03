//! Python-compatible JSON text for prompts, budgets, and content hashes.
//!
//! Python's `json.dumps` uses ", " and ": " separators by default; serde uses
//! compact separators. Prompts and model budgets are compared with the Python
//! app, so the text must match.

use serde_json::{Map, Value};

fn write_value(value: &Value, sort: bool, compact: bool, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Number(number) => out.push_str(&number.to_string()),
        Value::String(_) => out.push_str(&serde_json::to_string(value).unwrap_or_default()),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                    if !compact {
                        out.push(' ');
                    }
                }
                write_value(item, sort, compact, out);
            }
            out.push(']');
        }
        Value::Object(object) => {
            out.push('{');
            let mut written = 0;
            if sort {
                let mut keys: Vec<&String> = object.keys().collect();
                keys.sort();
                for key in keys {
                    if written > 0 {
                        out.push(',');
                        if !compact {
                            out.push(' ');
                        }
                    }
                    out.push_str(&serde_json::to_string(key).unwrap_or_default());
                    out.push(':');
                    if !compact {
                        out.push(' ');
                    }
                    write_value(&object[key], sort, compact, out);
                    written += 1;
                }
            } else {
                for (key, item) in object {
                    if written > 0 {
                        out.push(',');
                        if !compact {
                            out.push(' ');
                        }
                    }
                    out.push_str(&serde_json::to_string(key).unwrap_or_default());
                    out.push(':');
                    if !compact {
                        out.push(' ');
                    }
                    write_value(item, sort, compact, out);
                    written += 1;
                }
            }
            out.push('}');
        }
    }
}

pub fn dumps(value: &Value) -> String {
    let mut out = String::new();
    write_value(value, false, false, &mut out);
    out
}

pub fn dumps_sorted(value: &Value) -> String {
    let mut out = String::new();
    write_value(value, true, false, &mut out);
    out
}

pub fn dumps_compact(value: &Value) -> String {
    let mut out = String::new();
    write_value(value, false, true, &mut out);
    out
}

/// Python's `json.dumps(value)` with its default ensure_ascii=True.
/// Schema budgets count these characters, so non-ASCII must be escaped.
pub fn dumps_ascii(value: &Value) -> String {
    write_ascii(value, false)
}

/// Python's `json.dumps(value, sort_keys=True)` with its default ensure_ascii=True.
/// Analysis fingerprints are hashed from this exact text, so non-ASCII must be escaped.
pub fn dumps_sorted_ascii(value: &Value) -> String {
    write_ascii(value, true)
}

fn write_ascii(value: &Value, sort: bool) -> String {
    fn write(value: &Value, sort: bool, out: &mut String) {
        match value {
            Value::Null => out.push_str("null"),
            Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
            Value::Number(number) => out.push_str(&number.to_string()),
            Value::String(text) => write_ascii_string(text, out),
            Value::Array(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push_str(", ");
                    }
                    write(item, sort, out);
                }
                out.push(']');
            }
            Value::Object(object) => {
                out.push('{');
                let mut keys: Vec<&String> = object.keys().collect();
                if sort {
                    keys.sort();
                }
                for (index, key) in keys.into_iter().enumerate() {
                    if index > 0 {
                        out.push_str(", ");
                    }
                    write_ascii_string(key, out);
                    out.push_str(": ");
                    write(&object[key], sort, out);
                }
                out.push('}');
            }
        }
    }
    let mut out = String::new();
    write(value, sort, &mut out);
    out
}

fn write_ascii_string(value: &str, out: &mut String) {
    out.push('"');
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            character if (character as u32) < 0x20 || (character as u32) > 0x7e => {
                let code = character as u32;
                if code > 0xFFFF {
                    let rest = code - 0x10000;
                    out.push_str(&format!("\\u{:04x}\\u{:04x}", 0xD800 + (rest >> 10), 0xDC00 + (rest & 0x3FF)));
                } else {
                    out.push_str(&format!("\\u{code:04x}"));
                }
            }
            character => out.push(character),
        }
    }
    out.push('"');
}

pub fn object(entries: Vec<(&str, Value)>) -> Value {
    let mut map = Map::new();
    for (key, value) in entries {
        map.insert(key.to_string(), value);
    }
    Value::Object(map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn matches_python_separators() {
        let value = json!({"a": 1, "b": [true, null, "x"]});
        assert_eq!(dumps(&value), r#"{"a": 1, "b": [true, null, "x"]}"#);
        assert_eq!(dumps_compact(&value), r#"{"a":1,"b":[true,null,"x"]}"#);
    }

    #[test]
    fn sorts_nested_keys() {
        let value = json!({"b": {"d": 1, "c": 2}, "a": 3});
        assert_eq!(dumps_sorted(&value), r#"{"a": 3, "b": {"c": 2, "d": 1}}"#);
    }

    #[test]
    fn escapes_non_ascii_for_hashes() {
        let value = json!({"t": "Tiếng Việt", "b": [2.0, null]});
        assert_eq!(
            dumps_sorted_ascii(&value),
            r#"{"b": [2.0, null], "t": "Ti\u1ebfng Vi\u1ec7t"}"#
        );
    }
}
