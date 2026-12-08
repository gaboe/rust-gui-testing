//! Script, element tree and report format shared by the nsh and GPUI drivers.
//!
//! An app's harness builds a `Driver`, then calls `cli::main_with`. The
//! driver runs each step on its own engine. The core parses the script,
//! writes the tree and report files and maps every outcome to an exit code.

pub mod cli;
pub mod report;
pub mod run;
pub mod script;
pub mod tree;

pub use run::{Driver, run};
pub use script::{Script, Step};
pub use tree::{Node, Tree, Viewport};
