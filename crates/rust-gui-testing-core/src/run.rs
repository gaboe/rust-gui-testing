//! The run loop: each step goes to the driver, then its outcome is reported.

use std::fs::File;
use std::io::Write;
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
    /// Dumps the element tree as it is now: the driver draws a fresh frame first.
    fn tree(&mut self, name: &str) -> Result<Tree, String>;
    /// The screen as it is now (a fresh frame) as PNG bytes, or `None` when
    /// the backend has no renderer.
    fn png(&mut self) -> Result<Option<Vec<u8>>, String>;
}

/// Runs every step in order, stopping at the first failure. Each step's report
/// line goes to `<out>/report.jsonl` as the step ends, then to stdout. Stdout
/// is locked for one line at a time, never across a step.
///
/// Exit codes: 0 when every step passed, 1 when a step failed or stdout
/// closed, 2 when the output directory or `report.jsonl` cannot be written.
pub fn run(driver: &mut dyn Driver, script: &Script, out: &Path, pictures: Pictures) -> ExitCode {
    // The handle, not its lock: each line locks stdout for itself, so an app
    // handler that prints while a step runs is not held up until the script ends.
    run_to(driver, script, out, pictures, &mut std::io::stdout())
}

/// Tells the user something on stderr. A reader that closed the pipe is no
/// reason to panic, as `eprintln!` would: the exit code carries the news.
pub(crate) fn complain(message: &str) {
    let _ = writeln!(std::io::stderr(), "{message}");
}

/// [`run`] with the report lines going to `stdout`.
///
/// The report file opens before the first step, so an unwritable `out` ends
/// the run before the app has done anything. A write error on `stdout` (a
/// reader that closed the pipe) ends the run with code 1; every step that ran
/// is in `report.jsonl` by then.
pub fn run_to(
    driver: &mut dyn Driver,
    script: &Script,
    out: &Path,
    pictures: Pictures,
    stdout: &mut dyn Write,
) -> ExitCode {
    if let Err(error) = std::fs::create_dir_all(out) {
        complain(&format!("cannot create {}: {error}", out.display()));
        return ExitCode::from(2);
    }
    let report_path = out.join("report.jsonl");
    let mut journal = match File::create(&report_path) {
        Ok(file) => file,
        Err(error) => {
            complain(&format!("cannot write {}: {error}", report_path.display()));
            return ExitCode::from(2);
        }
    };
    for (index, step) in script.steps.iter().enumerate() {
        let report = run_step(driver, step, index + 1, out, pictures);
        let line = report.to_line();
        if let Err(error) = writeln!(journal, "{line}").and_then(|()| journal.flush()) {
            complain(&format!("cannot write {}: {error}", report_path.display()));
            return ExitCode::from(2);
        }
        if let Err(error) = writeln!(stdout, "{line}").and_then(|()| stdout.flush()) {
            complain(&format!("cannot write the report to stdout: {error}"));
            return ExitCode::from(1);
        }
        if !report.ok {
            return ExitCode::from(1);
        }
    }
    ExitCode::SUCCESS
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
        Step::Tree(name) => {
            tree_step(driver, name, number, out).map(|path| report.tree = Some(path))
        }
        Step::Png(name) => {
            png_step(driver, name, number, out, pictures).map(|path| report.png = path)
        }
        action => driver.act(action),
    };
    if let Err(error) = outcome {
        report.ok = false;
        report.error = Some(error);
    }
    report
}

fn tree_step(
    driver: &mut dyn Driver,
    name: &str,
    number: usize,
    out: &Path,
) -> Result<String, String> {
    let tree = driver.tree(name)?;
    let path = out.join(format!("{number:03}-tree-{}.json", file_stem(name)));
    let text = serde_json::to_string_pretty(&tree).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(path.display().to_string())
}

fn png_step(
    driver: &mut dyn Driver,
    name: &str,
    number: usize,
    out: &Path,
    pictures: Pictures,
) -> Result<Option<String>, String> {
    if pictures == Pictures::Skip {
        return Ok(None);
    }
    let Some(bytes) = driver.png()? else {
        return Ok(None);
    };
    let path = out.join(format!("{number:03}-{}.png", file_stem(name)));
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
    use crate::tree::{Node, Viewport};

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
                Viewport { w: 10.0, h: 10.0 },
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
        assert!(dir.path().join("002-tree-after_add.json").exists());
        assert!(dir.path().join("003-after-add.png").exists());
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
        assert!(!dir.path().join("002-late.png").exists());
        let journal = std::fs::read_to_string(dir.path().join("report.jsonl")).expect("report");
        assert_eq!(journal.lines().count(), 1);
        assert!(journal.contains("no node matches"));
    }

    #[test]
    fn two_steps_with_one_name_write_two_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut driver = Fake {
            fail_on: None,
            acted: Vec::new(),
        };
        let s = script(
            r#"{"steps": [{"tree": "after add"}, {"press": "id:inc"}, {"tree": "after_add"}, {"png": "x"}, {"png": "x"}]}"#,
        );
        let code = run(&mut driver, &s, dir.path(), Pictures::Write);
        assert_eq!(code, ExitCode::SUCCESS);
        let mut names: Vec<String> = std::fs::read_dir(dir.path())
            .expect("dir")
            .map(|entry| {
                entry
                    .expect("entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "001-tree-after_add.json",
                "003-tree-after_add.json",
                "004-x.png",
                "005-x.png",
                "report.jsonl"
            ]
        );
    }

    /// Every step asks a second thread to touch stdout and waits for it: the
    /// way an app handler that prints, on its own thread, behaves while a step runs.
    struct Printing;

    impl Driver for Printing {
        fn act(&mut self, _: &Step) -> Result<(), String> {
            let (done, wait) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = std::io::stdout().write_all(b"");
                let _ = done.send(());
            });
            wait.recv_timeout(std::time::Duration::from_secs(5))
                .map_err(|_| "stdout stayed locked while the step ran".to_owned())
        }
        fn tree(&mut self, _: &str) -> Result<Tree, String> {
            Err("no tree".into())
        }
        fn png(&mut self) -> Result<Option<Vec<u8>>, String> {
            Ok(None)
        }
    }

    #[test]
    fn stdout_is_free_for_the_app_while_a_step_runs() {
        let dir = tempfile::tempdir().expect("tempdir");
        let s = script(r#"{"steps": [{"press": "id:a"}, {"press": "id:b"}]}"#);
        let code = run(&mut Printing, &s, dir.path(), Pictures::Skip);
        assert_eq!(code, ExitCode::SUCCESS);
    }

    /// A stdout whose reader went away.
    struct Closed;

    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_closed_stdout_ends_the_run_with_one_and_keeps_the_report() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut driver = Fake {
            fail_on: None,
            acted: Vec::new(),
        };
        let s = script(r#"{"steps": [{"press": "id:a"}, {"press": "id:b"}]}"#);
        let code = run_to(&mut driver, &s, dir.path(), Pictures::Write, &mut Closed);
        assert_eq!(code, ExitCode::from(1));
        assert_eq!(
            driver.acted,
            ["press"],
            "the run stops at the first lost line"
        );
        let journal = std::fs::read_to_string(dir.path().join("report.jsonl")).expect("report");
        assert_eq!(
            journal.lines().count(),
            1,
            "the finished step is in the file"
        );
    }

    #[test]
    fn the_report_file_grows_with_each_step() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut driver = Fake {
            fail_on: Some("hover"),
            acted: Vec::new(),
        };
        let s = script(r#"{"steps": [{"press": "id:a"}, {"hover": "id:b"}, {"press": "id:c"}]}"#);
        let code = run_to(
            &mut driver,
            &s,
            dir.path(),
            Pictures::Write,
            &mut Vec::new(),
        );
        assert_eq!(code, ExitCode::from(1));
        let journal = std::fs::read_to_string(dir.path().join("report.jsonl")).expect("report");
        assert_eq!(
            journal.lines().count(),
            2,
            "the failing step is reported too"
        );
    }

    #[test]
    fn an_unwritable_report_path_fails_before_any_step() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir(dir.path().join("report.jsonl")).expect("a directory in the way");
        let mut driver = Fake {
            fail_on: None,
            acted: Vec::new(),
        };
        let s = script(r#"{"steps": [{"press": "id:a"}]}"#);
        let code = run_to(
            &mut driver,
            &s,
            dir.path(),
            Pictures::Write,
            &mut Vec::new(),
        );
        assert_eq!(code, ExitCode::from(2));
        assert!(driver.acted.is_empty(), "no step ran");
    }

    #[test]
    fn file_stem_keeps_safe_characters_only() {
        assert_eq!(file_stem("after add/1"), "after_add_1");
        assert_eq!(file_stem("a-b_c"), "a-b_c");
    }
}
