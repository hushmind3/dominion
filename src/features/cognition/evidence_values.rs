//! Pure evidence evaluation for memory applicability and Room knowledge.
//! No model calls, action scheduling, plan execution or tool dispatch.
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PredicateVerdict {
    True,
    False,
    Unknown,
}

impl PredicateVerdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::True => "true",
            Self::False => "false",
            Self::Unknown => "unknown",
        }
    }

    pub fn is_true(self) -> bool {
        matches!(self, Self::True)
    }
}

fn predicate_observation(predicate: &Value, resolved: &Value) -> Result<Option<Value>, String> {
    let source = predicate["from"]
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or("predicate.from is required")?;
    let Some(base) = resolved.get(source) else {
        return Ok(None);
    };
    if base.is_null() {
        return Ok(None);
    }
    match predicate["path"].as_str() {
        Some(path) => Ok(base.pointer(path).cloned()),
        None => Ok(Some(base.clone())),
    }
}

/// Three-valued predicate evaluation. Missing observation fields are Unknown,
/// not False, so they can never refute a hypothesis.
pub fn predicate_verdict(
    predicate: &Value,
    resolved: &Value,
) -> Result<PredicateVerdict, String> {
    match predicate["type"].as_str().unwrap_or("") {
        "exists" => {
            let source = predicate["from"].as_str().unwrap_or("");
            let Some(base) = resolved.get(source) else {
                // `exists` is a scope-complete check over the resolved map.
                return Ok(PredicateVerdict::False);
            };
            if base.is_null() {
                return Ok(PredicateVerdict::False);
            }
            match predicate["path"].as_str() {
                Some(path) => Ok(if base.pointer(path).is_some() {
                    PredicateVerdict::True
                } else {
                    PredicateVerdict::False
                }),
                None => Ok(PredicateVerdict::True),
            }
        }
        "equals" => {
            let Some(actual) = predicate_observation(predicate, resolved)? else {
                return Ok(PredicateVerdict::Unknown);
            };
            Ok(if actual == predicate["value"] {
                PredicateVerdict::True
            } else {
                PredicateVerdict::False
            })
        }
        "compare" => {
            let Some(actual) = predicate_observation(predicate, resolved)? else {
                return Ok(PredicateVerdict::Unknown);
            };
            let (Some(left), Some(right)) =
                (actual.as_f64(), predicate["value"].as_f64())
            else {
                return Ok(PredicateVerdict::Unknown);
            };
            let verdict = match predicate["op"].as_str().unwrap_or("") {
                "gt" => left > right,
                "gte" => left >= right,
                "lt" => left < right,
                "lte" => left <= right,
                other => return Err(format!("unsupported compare op: {other}")),
            };
            Ok(if verdict {
                PredicateVerdict::True
            } else {
                PredicateVerdict::False
            })
        }
        "not" => Ok(match predicate_verdict(&predicate["predicate"], resolved)? {
            PredicateVerdict::True => PredicateVerdict::False,
            PredicateVerdict::False => PredicateVerdict::True,
            PredicateVerdict::Unknown => PredicateVerdict::Unknown,
        }),
        "all" => {
            let mut unknown = false;
            for item in predicate["predicates"].as_array().into_iter().flatten() {
                match predicate_verdict(item, resolved)? {
                    PredicateVerdict::False => return Ok(PredicateVerdict::False),
                    PredicateVerdict::Unknown => unknown = true,
                    PredicateVerdict::True => {}
                }
            }
            Ok(if unknown {
                PredicateVerdict::Unknown
            } else {
                PredicateVerdict::True
            })
        }
        "any" => {
            let mut unknown = false;
            for item in predicate["predicates"].as_array().into_iter().flatten() {
                match predicate_verdict(item, resolved)? {
                    PredicateVerdict::True => return Ok(PredicateVerdict::True),
                    PredicateVerdict::Unknown => unknown = true,
                    PredicateVerdict::False => {}
                }
            }
            Ok(if unknown {
                PredicateVerdict::Unknown
            } else {
                PredicateVerdict::False
            })
        }
        other => Err(format!("unsupported predicate type: {other}")),
    }
}

/// Extracts the first brace-balanced JSON object from model prose.
pub fn parse_json_object(raw: &str) -> Option<Value> {
    let bytes = raw.as_bytes();
    for (start, _) in raw.match_indices('{') {
        let mut depth = 0i32;
        let mut in_string = false;
        let mut escape = false;
        for index in start..bytes.len() {
            let byte = bytes[index];
            if in_string {
                if escape {
                    escape = false;
                } else if byte == b'\\' {
                    escape = true;
                } else if byte == b'"' {
                    in_string = false;
                }
                continue;
            }
            match byte {
                b'"' => in_string = true,
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        if let Ok(value) = serde_json::from_str::<Value>(&raw[start..=index]) {
                            if value.is_object() {
                                return Some(value);
                            }
                        }
                        break;
                    }
                }
                _ => {}
            }
        }
    }
    None
}


#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn missing_observation_does_not_become_false(){
        assert_eq!(predicate_verdict(&json!({"type":"equals","from":"observation","path":"/missing","value":1}),&json!({"observation":{}})).unwrap(),PredicateVerdict::Unknown);
    }
    #[test]
    fn object_parser_handles_embedded_braces_and_unicode(){
        assert_eq!(parse_json_object(r#"result: {"text":"한글 }"}"#),Some(json!({"text":"한글 }"})));
    }
}
