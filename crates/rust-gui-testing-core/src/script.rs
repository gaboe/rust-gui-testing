//! The JSON script: an optional window size and an ordered list of steps.

use std::fmt;

use serde_json::Value;

/// Wait limit of `wait_for` when the step gives no `timeout_ms`.
pub const DEFAULT_WAIT_MS: u64 = 5000;

/// One step of a script.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// `{"press": "<selector>"}`
    Press(String),
    /// `{"type": ["<selector>", "<text>"]}`
    Type { selector: String, text: String },
    /// `{"key": "<keystroke>"}`, for example `cmd-f`.
    Key(String),
    /// `{"scroll": ["<selector>", dx, dy]}`, distances in points.
    Scroll { selector: String, dx: f64, dy: f64 },
    /// `{"hover": "<selector>"}`
    Hover(String),
    /// `{"wait_for": "<selector>", "timeout_ms": 5000}`
    WaitFor { selector: String, timeout_ms: u64 },
    /// `{"tree": "<name>"}`: write the element tree as `tree-<name>.json`.
    Tree(String),
    /// `{"png": "<name>"}`: write the screen as `<name>.png` where the backend renders.
    Png(String),
}

impl Step {
    /// The op name the report prints.
    pub fn op(&self) -> &'static str {
        match self {
            Step::Press(_) => "press",
            Step::Type { .. } => "type",
            Step::Key(_) => "key",
            Step::Scroll { .. } => "scroll",
            Step::Hover(_) => "hover",
            Step::WaitFor { .. } => "wait_for",
            Step::Tree(_) => "tree",
            Step::Png(_) => "png",
        }
    }
}

/// A parsed script.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Script {
    /// Window size in points, `[width, height]`.
    pub size: Option<(u32, u32)>,
    pub steps: Vec<Step>,
}

/// A script that does not parse. The CLI exits with code 2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptError(pub String);

impl fmt::Display for ScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ScriptError {}

fn err(message: impl Into<String>) -> ScriptError {
    ScriptError(message.into())
}

impl Script {
    /// Parses the script text. Unknown ops, a wrong number of values and a
    /// wrong type are errors: nothing is guessed.
    pub fn parse(text: &str) -> Result<Self, ScriptError> {
        let root: Value = serde_json::from_str(text).map_err(|e| err(format!("not JSON: {e}")))?;
        let object = root
            .as_object()
            .ok_or_else(|| err("the script must be a JSON object"))?;
        for key in object.keys() {
            if key != "size" && key != "steps" {
                return Err(err(format!("unknown top-level key `{key}`")));
            }
        }
        let size = object.get("size").map(parse_size).transpose()?;
        let steps = object
            .get("steps")
            .ok_or_else(|| err("missing `steps`"))?
            .as_array()
            .ok_or_else(|| err("`steps` must be an array"))?;
        let steps = steps
            .iter()
            .enumerate()
            .map(|(index, value)| {
                parse_step(value).map_err(|e| err(format!("step {}: {e}", index + 1)))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Script { size, steps })
    }
}

fn parse_size(value: &Value) -> Result<(u32, u32), ScriptError> {
    let [width, height] = values::<2>(value, "size")?;
    Ok((dimension(width, "size")?, dimension(height, "size")?))
}

fn dimension(value: &Value, op: &str) -> Result<u32, ScriptError> {
    value
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n > 0)
        .ok_or_else(|| err(format!("`{op}` needs whole numbers above zero")))
}

/// The array of `value` with exactly `N` entries.
fn values<'a, const N: usize>(value: &'a Value, op: &str) -> Result<[&'a Value; N], ScriptError> {
    let array = value
        .as_array()
        .ok_or_else(|| err(format!("`{op}` takes an array of {N} values")))?;
    let refs: Vec<&Value> = array.iter().collect();
    <[&Value; N]>::try_from(refs.as_slice())
        .map_err(|_| err(format!("`{op}` takes {N} values, got {}", array.len())))
}

fn text(value: &Value, op: &str) -> Result<String, ScriptError> {
    value
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| err(format!("`{op}` needs a string")))
}

fn number(value: &Value, op: &str) -> Result<f64, ScriptError> {
    value
        .as_f64()
        .ok_or_else(|| err(format!("`{op}` needs a number")))
}

fn name(value: &Value, op: &str) -> Result<String, ScriptError> {
    let name = text(value, op)?;
    if name.is_empty() {
        return Err(err(format!("`{op}` needs a non-empty name")));
    }
    Ok(name)
}

fn parse_step(value: &Value) -> Result<Step, ScriptError> {
    let object = value
        .as_object()
        .ok_or_else(|| err("a step must be a JSON object"))?;
    let mut ops = object
        .iter()
        .filter(|(key, _)| key.as_str() != "timeout_ms");
    let (op, arg) = ops.next().ok_or_else(|| err("a step has no op"))?;
    if ops.next().is_some() {
        return Err(err("a step has more than one op"));
    }
    if object.contains_key("timeout_ms") && op != "wait_for" {
        return Err(err("`timeout_ms` only applies to `wait_for`"));
    }
    match op.as_str() {
        "press" => Ok(Step::Press(text(arg, "press")?)),
        "hover" => Ok(Step::Hover(text(arg, "hover")?)),
        "key" => Ok(Step::Key(text(arg, "key")?)),
        "tree" => Ok(Step::Tree(name(arg, "tree")?)),
        "png" => Ok(Step::Png(name(arg, "png")?)),
        "type" => {
            let [selector, typed] = values::<2>(arg, "type")?;
            Ok(Step::Type {
                selector: text(selector, "type")?,
                text: text(typed, "type")?,
            })
        }
        "scroll" => {
            let [selector, dx, dy] = values::<3>(arg, "scroll")?;
            Ok(Step::Scroll {
                selector: text(selector, "scroll")?,
                dx: number(dx, "scroll")?,
                dy: number(dy, "scroll")?,
            })
        }
        "wait_for" => {
            let timeout_ms = match object.get("timeout_ms") {
                None => DEFAULT_WAIT_MS,
                Some(v) => v
                    .as_u64()
                    .ok_or_else(|| err("`timeout_ms` needs a whole number of milliseconds"))?,
            };
            Ok(Step::WaitFor {
                selector: text(arg, "wait_for")?,
                timeout_ms,
            })
        }
        other => Err(err(format!("unknown op `{other}`"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_op() {
        let script = Script::parse(
            r#"{ "size": [1480, 960], "steps": [
                {"press": "id:inc"}, {"type": ["id:name", "Ada"]}, {"key": "cmd-f"},
                {"scroll": ["id:list", 0, -240]}, {"hover": "id:row-3"},
                {"wait_for": "text:Count: 1", "timeout_ms": 900}, {"wait_for": "text:x"},
                {"tree": "after-add"}, {"png": "after-add"}
            ] }"#,
        )
        .expect("valid script");
        assert_eq!(script.size, Some((1480, 960)));
        assert_eq!(script.steps.len(), 9);
        assert_eq!(
            script.steps[3],
            Step::Scroll {
                selector: "id:list".into(),
                dx: 0.0,
                dy: -240.0
            }
        );
        assert_eq!(
            script.steps[5],
            Step::WaitFor {
                selector: "text:Count: 1".into(),
                timeout_ms: 900
            }
        );
        assert_eq!(
            script.steps[6],
            Step::WaitFor {
                selector: "text:x".into(),
                timeout_ms: DEFAULT_WAIT_MS
            }
        );
    }

    #[test]
    fn rejects_unknown_op() {
        let error = Script::parse(r#"{"steps": [{"fly": "id:x"}]}"#).expect_err("unknown op");
        assert_eq!(error.0, "step 1: unknown op `fly`");
    }

    #[test]
    fn rejects_wrong_arity() {
        let error = Script::parse(r#"{"steps": [{"type": ["id:name"]}]}"#).expect_err("arity");
        assert_eq!(error.0, "step 1: `type` takes 2 values, got 1");
    }

    #[test]
    fn rejects_timeout_on_other_ops_and_empty_names() {
        assert!(Script::parse(r#"{"steps": [{"press": "id:x", "timeout_ms": 5}]}"#).is_err());
        assert!(Script::parse(r#"{"steps": [{"tree": ""}]}"#).is_err());
        assert!(Script::parse(r#"{"steps": [{"press": "id:x", "hover": "id:y"}]}"#).is_err());
        assert!(Script::parse(r#"{"steps": [], "extra": 1}"#).is_err());
        assert!(Script::parse("not json").is_err());
    }
}
