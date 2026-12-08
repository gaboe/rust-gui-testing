//! The GPUI driver on the counter fixture: tree, steps, keys, scroll and PNG.

use std::sync::Arc;

use gpui::{AppContext, px, size};
use rust_gui_testing_core::{Driver, Step};
use rust_gui_testing_gpui::GpuiDriver;
use rust_gui_testing_gpui::fixture::Counter;

fn start() -> Result<GpuiDriver, String> {
    GpuiDriver::open(
        size(px(300.), px(200.)),
        Arc::new(()),
        |_| {},
        |_, cx| cx.new(Counter::new),
    )
    .map_err(|e| e.to_string())
}

fn probe_text(driver: &GpuiDriver, id: &str) -> Option<String> {
    driver
        .probes()
        .iter()
        .find(|p| p.id == id)
        .and_then(|p| p.text.clone())
}

fn row_y(driver: &GpuiDriver) -> Result<f32, String> {
    let row = driver
        .probes()
        .iter()
        .find(|p| p.id == "row-0")
        .ok_or("row-0 is not probed")?;
    Ok(f32::from(row.bounds.origin.y))
}

#[test]
fn tree_nests_rows_under_their_list() {
    let mut driver = start().expect("the counter opens");
    let tree = driver.tree("start").expect("tree");
    assert_eq!(tree.backend, "gpui");
    let walk = tree.walk();
    let list = walk.iter().find(|n| n.id == "list").expect("list node");
    assert_eq!(list.kind, "probe");
    assert!(
        list.children.iter().any(|n| n.id == "row-0"),
        "rows sit inside the list"
    );
    assert!(list.frame.is_some());
}

#[test]
fn press_runs_the_click_listener() {
    let mut driver = start().expect("the counter opens");
    driver.act(&Step::Press("inc".into())).expect("press");
    assert_eq!(probe_text(&driver, "inc").as_deref(), Some("Clicks 1"));
}

#[test]
fn key_reaches_the_focused_listener() {
    let mut driver = start().expect("the counter opens");
    driver.act(&Step::Key("cmd-f".into())).expect("key");
    assert_eq!(probe_text(&driver, "keys").as_deref(), Some("Keys 1"));
}

#[test]
fn scroll_moves_the_rows() {
    let mut driver = start().expect("the counter opens");
    let before = row_y(&driver).expect("row-0");
    driver
        .act(&Step::Scroll {
            selector: "list".into(),
            dx: 0.0,
            dy: -40.0,
        })
        .expect("scroll");
    assert_ne!(row_y(&driver).expect("row-0"), before);
}

#[test]
fn unknown_selector_is_an_error() {
    let mut driver = start().expect("the counter opens");
    let error = driver
        .act(&Step::Press("missing".into()))
        .expect_err("no probe");
    assert_eq!(error, "`missing` matches no probe");
}

#[test]
fn png_is_the_window_at_scale_two() {
    let mut driver = start().expect("the counter opens");
    let bytes = driver
        .png()
        .expect("png call")
        .expect("the headless renderer is present");
    let image = image::load_from_memory(&bytes).expect("a PNG").to_rgba8();
    assert_eq!((image.width(), image.height()), (600, 400));
    let blue = image
        .pixels()
        .filter(|p| p.0[2] > 200 && p.0[0] < 80 && p.0[1] < 140)
        .count();
    assert!(blue > 1000, "the blue button is painted: {blue} pixels");
}
