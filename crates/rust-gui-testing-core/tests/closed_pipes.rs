//! A reader that closed stdout and stderr must not turn the exit code into a panic (101).

use std::io::Write;
use std::process::{Command, Stdio};

/// Runs the harness on `script` with both of its output pipes closed before
/// it starts. Returns its exit code and the number of lines in its `report.jsonl`.
fn run_with_closed_pipes(script: &str) -> Result<(Option<i32>, usize), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let script_path = dir.path().join("script.json");
    std::fs::write(&script_path, script).map_err(|e| e.to_string())?;
    let out = dir.path().join("out");
    let mut child = Command::new(env!("CARGO_BIN_EXE_closed-pipe-probe"))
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

#[test]
fn a_run_with_both_pipes_closed_exits_one_and_keeps_the_report() {
    let (code, lines) =
        run_with_closed_pipes(r#"{"steps": [{"press": "id:a"}, {"press": "id:b"}]}"#)
            .expect("the probe runs");
    assert_eq!(code, Some(1));
    assert_eq!(lines, 1, "the finished step is in the file");
}

#[test]
fn a_bad_script_with_both_pipes_closed_exits_two() {
    let (code, _) = run_with_closed_pipes(r#"{"steps": [{"fly": "x"}]}"#).expect("the probe runs");
    assert_eq!(code, Some(2));
}
