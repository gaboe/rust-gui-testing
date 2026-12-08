//! Runs the fixture form from a script:
//! `cargo run -p rust-gui-testing-nsh --example form -- --script crates/rust-gui-testing-nsh/examples/form.json --out <dir>`

use std::process::ExitCode;

use nsh_core::element::Root;
use nsh_core::{Points, Size};
use nsh_engine::EngineConfig;
use rust_gui_testing_core::Driver;
use rust_gui_testing_core::cli::main_with;
use rust_gui_testing_nsh::NshDriver;
use rust_gui_testing_nsh::fixture::Form;

fn main() -> ExitCode {
    main_with(std::env::args(), |options| {
        let mut config = EngineConfig::new(Root::of::<Form>());
        config.viewport = Size {
            width: Points(options.size.0 as f32),
            height: Points(options.size.1 as f32),
        };
        let driver: Box<dyn Driver> =
            Box::new(NshDriver::start(config).map_err(|e| e.to_string())?);
        Ok(driver)
    })
}
