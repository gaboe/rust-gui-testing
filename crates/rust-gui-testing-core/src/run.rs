//! The run loop: each step goes to the driver, then its outcome is reported.

use std::path::Path;
use std::process::ExitCode;

use crate::report::StepReport;
use crate::script::{Script, Step};
use crate::tree::Tree;

/// Whether `png` steps write their picture. `Skip` is the `--tree-only` mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pictures {
    Write,
    Skip,
}

/// What a backend implements. The loop owns the files; the driver owns the app.
pub trait Driver {
    /// Runs an action step: press, type, key, scroll, hover or wait_for.
    fn act(&mut self, step: &Step) -> Result<(), String>;
    /// Dumps the element tree as it is now.
    fn tree(&mut self, name: &str) -> Result<Tree, String>;
    /// The screen as PNG bytes, or `None` when the backend has no renderer.
    fn png(&mut self) -> Result<Option<Vec<u8>>, String>;
}

/// Runs every step in order, stopping at the first failure.
///
/// Exit codes: 0 when every step passed, 1 when a step failed, 2 when the
/// output directory cannot be written.
pub fn run(driver: &mut dyn Driver, script: &Script, out: &Path, pictures: Pictures) -> ExitCode {
    if let Err(error) = std::fs::create_dir_all(out) {
        eprintln!("cannot create {}: {error}", out.display());
        return ExitCode::from(2);
    }
    let mut code = ExitCode::SUCCESS;
    let mut journal = String::new();
    for (index, step) in script.steps.iter().enumerate() {
        let report = run_step(driver, step, index + 1, out, pictures);
        let line = report.to_line();
        println!("{line}");
        journal.push_str(&line);
        journal.push('\n');
        if !report.ok {
            code = ExitCode::from(1);
            break;
        }
    }
    let report_path = out.join("report.jsonl");
    if let Err(error) = std::fs::write(&report_path, journal) {
        eprintln!("cannot write {}: {error}", report_path.display());
        return ExitCode::from(2);
    }
    code
}

fn run_step(
    driver: &mut dyn Driver,
    step: &Step,
    number: usize,
    out: &Path,
    pictures: Pictures,
) -> StepReport {
    let mut report = StepReport {
        step: number,
        op: step.op(),
        ok: true,
        tree: None,
        png: None,
        error: None,
    };
    let outcome = match step {
        Step::Tree(name) => tree_step(driver, name, out).map(|path| report.tree = Some(path)),
        Step::Png(name) => png_step(driver, name, out, pictures).map(|path| report.png = path),
        action => driver.act(action),
    };
    if let Err(error) = outcome {
        report.ok = false;
        report.error = Some(error);
    }
    report
}

fn tree_step(driver: &mut dyn Driver, name: &str, out: &Path) -> Result<String, String> {
    let tree = driver.tree(name)?;
    let path = out.join(format!("tree-{}.json", file_stem(name)));
    let text = serde_json::to_string_pretty(&tree).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(path.display().to_string())
}

fn png_step(
    driver: &mut dyn Driver,
    name: &str,
    out: &Path,
    pictures: Pictures,
) -> Result<Option<String>, String> {
    if pictures == Pictures::Skip {
        return Ok(None);
    }
    let Some(bytes) = driver.png()? else {
        return Ok(None);
    };
    let path = out.join(format!("{}.png", file_stem(name)));
    std::fs::write(&path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(Some(path.display().to_string()))
}

/// A step name as a file name: letters, digits, `-` and `_` stay, the rest become `_`.
pub fn file_stem(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::Node;

    struct Fake {
        fail_on: Option<&'static str>,
        acted: Vec<String>,
    }

    impl Driver for Fake {
        fn act(&mut self, step: &Step) -> Result<(), String> {
            self.acted.push(step.op().to_owned());
            if Some(step.op()) == self.fail_on {
                return Err("no node matches".into());
            }
            Ok(())
        }
        fn tree(&mut self, name: &str) -> Result<Tree, String> {
            Ok(Tree::new(
                "fake",
                name,
                vec![Node {
                    id: "1".into(),
                    kind: "View".into(),
                    ..Node::default()
                }],
            ))
        }
        fn png(&mut self) -> Result<Option<Vec<u8>>, String> {
            Ok(Some(vec![0x89, b'P', b'N', b'G']))
        }
    }

    fn script(text: &str) -> Script {
        Script::parse(text).expect("valid script")
    }

    #[test]
    fn writes_tree_png_and_one_report_line_per_step() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut driver = Fake {
            fail_on: None,
            acted: Vec::new(),
        };
        let s = script(
            r#"{"steps": [{"press": "id:inc"}, {"tree": "after add"}, {"png": "after-add"}]}"#,
        );
        let code = run(&mut driver, &s, dir.path(), Pictures::Write);
        assert_eq!(code, ExitCode::SUCCESS);
        assert_eq!(driver.acted, ["press"]);
        assert!(dir.path().join("tree-after_add.json").exists());
        assert!(dir.path().join("after-add.png").exists());
        let journal = std::fs::read_to_string(dir.path().join("report.jsonl")).expect("report");
        assert_eq!(journal.lines().count(), 3);
    }

    #[test]
    fn tree_only_skips_png_and_failure_stops_the_run() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut driver = Fake {
            fail_on: Some("press"),
            acted: Vec::new(),
        };
        let s = script(r#"{"steps": [{"press": "id:missing"}, {"png": "late"}]}"#);
        let code = run(&mut driver, &s, dir.path(), Pictures::Skip);
        assert_eq!(code, ExitCode::from(1));
        assert!(!dir.path().join("late.png").exists());
        let journal = std::fs::read_to_string(dir.path().join("report.jsonl")).expect("report");
        assert_eq!(journal.lines().count(), 1);
        assert!(journal.contains("no node matches"));
    }

    #[test]
    fn file_stem_keeps_safe_characters_only() {
        assert_eq!(file_stem("after add/1"), "after_add_1");
        assert_eq!(file_stem("a-b_c"), "a-b_c");
    }
}
