//! Test helper for `tests/closed_pipes.rs`: the core harness over a driver
//! that does nothing. It waits for one line on stdin before it starts, so the
//! test can close the child's stdout and stderr first.

use std::io::BufRead;
use std::process::ExitCode;

use rust_gui_testing_core::cli::main_with;
use rust_gui_testing_core::{Driver, Step, Tree, Viewport};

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

fn main() -> ExitCode {
    let mut line = String::new();
    let _ = std::io::stdin().lock().read_line(&mut line);
    main_with(std::env::args(), |_| Ok(Box::new(Idle)))
}
