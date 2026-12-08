//! The report: one JSON line per step, on stdout and in `report.jsonl`.

use serde::Serialize;

/// The outcome of one step.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StepReport {
    /// 1-based step number.
    pub step: usize,
    pub op: &'static str,
    pub ok: bool,
    /// Path of the tree file a `tree` step wrote.
    pub tree: Option<String>,
    /// Path of the PNG a `png` step wrote; `None` where the backend has no renderer.
    pub png: Option<String>,
    pub error: Option<String>,
}

impl StepReport {
    /// The report line, without a newline.
    pub fn to_line(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_has_every_field() {
        let report = StepReport {
            step: 2,
            op: "press",
            ok: false,
            tree: None,
            png: None,
            error: Some("no match".into()),
        };
        let value: serde_json::Value = serde_json::from_str(&report.to_line()).expect("json line");
        assert_eq!(value["step"], 2);
        assert_eq!(value["op"], "press");
        assert_eq!(value["ok"], false);
        assert_eq!(value["png"], serde_json::Value::Null);
        assert_eq!(value["error"], "no match");
    }
}
