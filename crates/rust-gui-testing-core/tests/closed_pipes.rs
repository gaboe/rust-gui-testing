//! A reader that closed stdout and stderr must not turn the exit code into a panic (101).
//!
//! This test has no libtest harness: it is its own child. With
//! `CLOSED_PIPE_PROBE` set, it runs the core harness over a driver that does
//! nothing, after it waits for one line on stdin so that the parent can close
//! the child's stdout and stderr first. A normal build makes no helper binary.

use std::io::{BufRead, Write};
use std::process::{Command, ExitCode, Stdio};

use rust_gui_testing_core::cli::main_with;
use rust_gui_testing_core::{Driver, Step, Tree, Viewport};

/// A driver that does nothing.
struct Idle;

impl Driver for Idle {
    fn act(&mut self, _: &Step) -> Result<(), String> {
        Ok(())
    }

    fn tree(&mut self, name: &str) -> Result<Tree, String> {
        Ok(Tree::new(
            "idle",
            name,
            Viewport { w: 1.0, h: 1.0 },
            Vec::new(),
        ))
    }

    fn png(&mut self) -> Result<Option<Vec<u8>>, String> {
        Ok(None)
    }
}

/// The child: waits for the go line, then runs the harness.
fn probe() -> ExitCode {
    let mut line = String::new();
    let _ = std::io::stdin().lock().read_line(&mut line);
    main_with(std::env::args(), |_| Ok(Box::new(Idle)))
}

/// Runs the harness on `script` with both of its output pipes closed before
/// it starts. Returns its exit code and the number of lines in its `report.jsonl`.
fn run_with_closed_pipes(script: &str) -> Result<(Option<i32>, usize), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let script_path = dir.path().join("script.json");
    std::fs::write(&script_path, script).map_err(|e| e.to_string())?;
    let out = dir.path().join("out");
    let mut child = Command::new(std::env::current_exe().map_err(|e| e.to_string())?)
        .env("CLOSED_PIPE_PROBE", "1")
        .arg("--script")
        .arg(&script_path)
        .arg("--out")
        .arg(&out)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    drop(child.stdout.take());
    drop(child.stderr.take());
    let mut stdin = child.stdin.take().ok_or("the probe has no stdin")?;
    stdin.write_all(b"go\n").map_err(|e| e.to_string())?;
    drop(stdin);
    let status = child.wait().map_err(|e| e.to_string())?;
    let lines =
        std::fs::read_to_string(out.join("report.jsonl")).map_or(0, |text| text.lines().count());
    Ok((status.code(), lines))
}

fn a_run_with_both_pipes_closed_exits_one_and_keeps_the_report() -> Result<(), String> {
    let (code, lines) =
        run_with_closed_pipes(r#"{"steps": [{"press": "id:a"}, {"press": "id:b"}]}"#)?;
    if code != Some(1) {
        return Err(format!("a valid script exited with {code:?}, not 1"));
    }
    if lines != 1 {
        return Err(format!(
            "the report has {lines} lines, not the 1 finished step"
        ));
    }
    Ok(())
}

fn a_bad_script_with_both_pipes_closed_exits_two() -> Result<(), String> {
    let (code, _) = run_with_closed_pipes(r#"{"steps": [{"fly": "x"}]}"#)?;
    if code != Some(2) {
        return Err(format!("a bad script exited with {code:?}, not 2"));
    }
    Ok(())
}

fn main() -> ExitCode {
    if std::env::var_os("CLOSED_PIPE_PROBE").is_some() {
        return probe();
    }
    let checks = [
        (
            "a_run_with_both_pipes_closed_exits_one_and_keeps_the_report",
            a_run_with_both_pipes_closed_exits_one_and_keeps_the_report(),
        ),
        (
            "a_bad_script_with_both_pipes_closed_exits_two",
            a_bad_script_with_both_pipes_closed_exits_two(),
        ),
    ];
    let mut failed = false;
    for (name, result) in checks {
        match result {
            Ok(()) => println!("test {name} ... ok"),
            Err(error) => {
                println!("test {name} ... FAILED: {error}");
                failed = true;
            }
        }
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
