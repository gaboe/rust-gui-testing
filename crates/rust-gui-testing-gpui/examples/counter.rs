//! Runs the counter fixture from a script:
//! `cargo run -p rust-gui-testing-gpui --example counter -- --script crates/rust-gui-testing-gpui/examples/counter.json --out <dir>`

use std::process::ExitCode;
use std::sync::Arc;

use gpui::{AppContext, Pixels, Size, px, size};
use rust_gui_testing_core::Driver;
use rust_gui_testing_core::cli::main_with;
use rust_gui_testing_gpui::GpuiDriver;
use rust_gui_testing_gpui::fixture::Counter;

fn main() -> ExitCode {
    main_with(std::env::args(), |options| {
        let (width, height) = options.size;
        let window_size: Size<Pixels> = size(px(width as f32), px(height as f32));
        let driver = GpuiDriver::open(
            window_size,
            Arc::new(()),
            |_| {},
            |_, cx| cx.new(Counter::new),
        )
        .map_err(|e| e.to_string())?;
        let boxed: Box<dyn Driver> = Box::new(driver);
        Ok(boxed)
    })
}
