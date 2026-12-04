//! A small JSON Schema checker for the tool arguments.
//!
//! Tool arguments come from a model: streamed JSON can be truncated, a field can have the wrong
//! type, a name can be misspelt. [`validate`] checks a value against the subset of JSON Schema
//! the tool schemas use and says what is wrong in a sentence the model can act on. Handled:
//! `type` (one name or a list), `enum`, `properties`, `required`, `additionalProperties: false`,
//! `items`, `minItems`, `maxItems`, `minimum`, `maximum`, `minLength`, `maxLength`. Other
//! keywords (`description`, `default`, `pattern`) are hints for the model, not checked here:
//! the handlers check what they use.

use serde_json::Value;

fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(n) if n.is_i64() || n.is_u64() => "integer",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn type_matches(want: &str, v: &Value) -> bool {
    match want {
        "number" => v.is_number(),
        "integer" => v.is_i64() || v.is_u64(),
        other => type_name(v) == other,
    }
}

/// Checks `value` against `schema`; `at` names where `value` sits (`items[1].ops`) for the
/// message.
///
/// # Errors
/// What is wrong first, as a sentence.
pub fn validate(schema: &Value, value: &Value, at: &str) -> Result<(), String> {
    let place = if at.is_empty() { "arguments" } else { at };
    if let Some(t) = schema.get("type") {
        let names: Vec<&str> = match t {
            Value::String(s) => vec![s.as_str()],
            Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        if !names.is_empty() && !names.iter().any(|n| type_matches(n, value)) {
            return Err(format!(
                "{place}: expected {}, got {}",
                names.join(" or "),
                type_name(value)
            ));
        }
    }
    if let Some(options) = schema.get("enum").and_then(Value::as_array)
        && !options.contains(value)
    {
        let list: Vec<String> = options
            .iter()
            .map(|o| o.as_str().map_or_else(|| o.to_string(), str::to_owned))
            .collect();
        return Err(format!("{place}: must be one of {}", list.join(", ")));
    }
    match value {
        Value::Object(map) => {
            let props = schema.get("properties").and_then(Value::as_object);
            if let Some(req) = schema.get("required").and_then(Value::as_array) {
                for r in req.iter().filter_map(Value::as_str) {
                    if !map.contains_key(r) {
                        return Err(format!("{place}: `{r}` is required"));
                    }
                }
            }
            for (k, v) in map {
                match props.and_then(|p| p.get(k)) {
                    Some(sub) => {
                        let child = if at.is_empty() {
                            k.clone()
                        } else {
                            format!("{at}.{k}")
                        };
                        validate(sub, v, &child)?;
                    }
                    None if schema.get("additionalProperties") == Some(&Value::Bool(false)) => {
                        let known: Vec<&str> = props
                            .map(|p| p.keys().map(String::as_str).collect())
                            .unwrap_or_default();
                        return Err(format!(
                            "{place}: `{k}` is not an argument (the arguments are: {})",
                            if known.is_empty() {
                                "none".to_owned()
                            } else {
                                known.join(", ")
                            }
                        ));
                    }
                    None => {}
                }
            }
        }
        Value::Array(items) => {
            if let Some(min) = schema.get("minItems").and_then(Value::as_u64)
                && (items.len() as u64) < min
            {
                return Err(format!("{place}: needs at least {min} item(s)"));
            }
            if let Some(max) = schema.get("maxItems").and_then(Value::as_u64)
                && (items.len() as u64) > max
            {
                return Err(format!(
                    "{place}: at most {max} items (got {})",
                    items.len()
                ));
            }
            if let Some(sub) = schema.get("items") {
                for (i, v) in items.iter().enumerate() {
                    validate(sub, v, &format!("{place}[{}]", i + 1))?;
                }
            }
        }
        Value::String(s) => {
            let n = s.chars().count() as u64;
            if let Some(min) = schema.get("minLength").and_then(Value::as_u64)
                && n < min
            {
                return Err(format!("{place}: at least {min} character(s)"));
            }
            if let Some(max) = schema.get("maxLength").and_then(Value::as_u64)
                && n > max
            {
                return Err(format!("{place}: at most {max} characters (got {n})"));
            }
        }
        Value::Number(n) => {
            let x = n.as_f64().unwrap_or(f64::NAN);
            if let Some(min) = schema.get("minimum").and_then(Value::as_f64)
                && x < min
            {
                return Err(format!("{place}: at least {min}"));
            }
            if let Some(max) = schema.get("maximum").and_then(Value::as_f64)
                && x > max
            {
                return Err(format!("{place}: at most {max}"));
            }
        }
        _ => {}
    }
    Ok(())
}

/// Every string anywhere in `value`.
pub fn strings(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(s) => out.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|v| strings(v, out)),
        Value::Object(m) => m.values().for_each(|v| strings(v, out)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn schema() -> Value {
        json!({
            "type": "object",
            "properties": {
                "clip": {"type": "string", "maxLength": 8},
                "from_bar": {"type": "integer", "minimum": 1},
                "mode": {"type": "string", "enum": ["a", "b"]},
                "list": {"type": "array", "items": {"type": "string"}, "maxItems": 2}
            },
            "required": ["clip"],
            "additionalProperties": false
        })
    }

    #[test]
    fn a_valid_value_passes() {
        assert!(
            validate(
                &schema(),
                &json!({"clip": "c1", "from_bar": 3, "mode": "a"}),
                ""
            )
            .is_ok()
        );
    }

    #[test]
    fn each_kind_of_mistake_has_a_sentence() {
        let s = schema();
        let err = |v: Value| validate(&s, &v, "").unwrap_err();
        assert!(err(json!({})).contains("`clip` is required"));
        assert!(err(json!({"clip": 3})).contains("expected string, got integer"));
        assert!(err(json!({"clip": "c1", "from_bar": 0})).contains("at least 1"));
        assert!(err(json!({"clip": "c1", "from_bar": 1.5})).contains("expected integer"));
        assert!(err(json!({"clip": "c1", "mode": "z"})).contains("must be one of a, b"));
        assert!(err(json!({"clip": "c1", "path": "x"})).contains("`path` is not an argument"));
        assert!(err(json!({"clip": "c1", "list": ["a", "b", "c"]})).contains("at most 2"));
        assert!(err(json!({"clip": "c1", "list": [1]})).contains("list[1]: expected string"));
        assert!(err(json!({"clip": "123456789"})).contains("at most 8 characters"));
        assert!(err(json!([1])).contains("expected object"));
    }
}
