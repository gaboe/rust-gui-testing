//! Command line: `--script <file> --out <dir> [--size WxH] [--tree-only]`.

use std::path::PathBuf;
use std::process::ExitCode;

use crate::run::{Driver, Pictures, complain, run};
use crate::script::Script;

/// Window size used when neither the CLI nor the script gives one.
pub const DEFAULT_SIZE: (u32, u32) = (800, 600);

const USAGE: &str = "usage: <app> --script <file.json> --out <dir> [--size WxH] [--tree-only]";

/// What the driver factory gets: the resolved window size and the run settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub size: (u32, u32),
    pub out: PathBuf,
    pub tree_only: bool,
}

impl Options {
    /// The picture mode of the run.
    pub fn pictures(&self) -> Pictures {
        if self.tree_only {
            Pictures::Skip
        } else {
            Pictures::Write
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Args {
    script: PathBuf,
    out: PathBuf,
    size: Option<(u32, u32)>,
    tree_only: bool,
}

/// Runs an app harness: parses the arguments and the script, builds the
/// driver with `make_driver`, then runs the steps.
///
/// `args` is the process argument list, program name first.
/// Exit codes: 0 all steps passed, 1 a step failed, 2 bad arguments, a bad
/// script, or a driver that cannot start.
pub fn main_with<F>(args: impl IntoIterator<Item = String>, make_driver: F) -> ExitCode
where
    F: FnOnce(&Options) -> Result<Box<dyn Driver>, String>,
{
    let args = match parse_args(args.into_iter().skip(1)) {
        Ok(args) => args,
        Err(message) => {
            complain(&format!("{message}\n{USAGE}"));
            return ExitCode::from(2);
        }
    };
    let text = match std::fs::read_to_string(&args.script) {
        Ok(text) => text,
        Err(error) => {
            complain(&format!("cannot read {}: {error}", args.script.display()));
            return ExitCode::from(2);
        }
    };
    let script = match Script::parse(&text) {
        Ok(script) => script,
        Err(error) => {
            complain(&format!("bad script {}: {error}", args.script.display()));
            return ExitCode::from(2);
        }
    };
    let options = Options {
        size: args.size.or(script.size).unwrap_or(DEFAULT_SIZE),
        out: args.out.clone(),
        tree_only: args.tree_only,
    };
    let mut driver = match make_driver(&options) {
        Ok(driver) => driver,
        Err(error) => {
            complain(&format!("cannot start the app: {error}"));
            return ExitCode::from(2);
        }
    };
    run(driver.as_mut(), &script, &options.out, options.pictures())
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut args = args.into_iter();
    let mut script = None;
    let mut out = None;
    let mut size = None;
    let mut tree_only = false;
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--script" => script = Some(PathBuf::from(value(&mut args, &flag)?)),
            "--out" => out = Some(PathBuf::from(value(&mut args, &flag)?)),
            "--size" => size = Some(parse_size(&value(&mut args, &flag)?)?),
            "--tree-only" => tree_only = true,
            other => return Err(format!("unknown argument `{other}`")),
        }
    }
    Ok(Args {
        script: script.ok_or("missing --script")?,
        out: out.ok_or("missing --out")?,
        size,
        tree_only,
    })
}

fn value(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    args.next().ok_or_else(|| format!("`{flag}` needs a value"))
}

fn parse_size(text: &str) -> Result<(u32, u32), String> {
    let (width, height) = text.split_once('x').ok_or("--size takes WxH")?;
    let width: u32 = width.parse().map_err(|_| "--size takes WxH")?;
    let height: u32 = height.parse().map_err(|_| "--size takes WxH")?;
    if width == 0 || height == 0 {
        return Err("--size needs sizes above zero".into());
    }
    Ok((width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(items: &[&str]) -> Vec<String> {
        std::iter::once("app")
            .chain(items.iter().copied())
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn parses_all_flags() {
        let args = parse_args(
            argv(&[
                "--script",
                "a.json",
                "--out",
                "o",
                "--size",
                "1480x960",
                "--tree-only",
            ])
            .into_iter()
            .skip(1),
        )
        .expect("valid");
        assert_eq!(args.size, Some((1480, 960)));
        assert!(args.tree_only);
    }

    #[test]
    fn rejects_missing_and_bad_values() {
        assert!(parse_args(argv(&["--out", "o"]).into_iter().skip(1)).is_err());
        assert!(
            parse_args(
                argv(&["--script", "a", "--out", "o", "--size", "12"])
                    .into_iter()
                    .skip(1)
            )
            .is_err()
        );
        assert!(
            parse_args(
                argv(&["--script", "a", "--out", "o", "--bogus"])
                    .into_iter()
                    .skip(1)
            )
            .is_err()
        );
    }

    #[test]
    fn a_duplicate_key_exits_two_before_the_driver_starts() {
        let dir = tempfile::tempdir().expect("tempdir");
        let script = dir.path().join("dup.json");
        std::fs::write(
            &script,
            r#"{"steps": [{"press": "id:missing", "press": "id:inc"}]}"#,
        )
        .expect("write");
        let code = main_with(
            argv(&[
                "--script",
                &script.display().to_string(),
                "--out",
                &dir.path().display().to_string(),
            ]),
            |_| Err("must not start".into()),
        );
        assert_eq!(code, ExitCode::from(2));
    }

    #[test]
    fn bad_script_exits_two_before_the_driver_starts() {
        let dir = tempfile::tempdir().expect("tempdir");
        let script = dir.path().join("bad.json");
        std::fs::write(&script, r#"{"steps": [{"fly": "x"}]}"#).expect("write");
        let code = main_with(
            argv(&[
                "--script",
                &script.display().to_string(),
                "--out",
                &dir.path().display().to_string(),
            ]),
            |_| Err("must not start".into()),
        );
        assert_eq!(code, ExitCode::from(2));
    }
}
