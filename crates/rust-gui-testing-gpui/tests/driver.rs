//! The GPUI driver on the counter fixture: tree, steps, keys, scroll and PNG.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::*;
use gpui::{AppContext, Context, Entity, IntoElement, Render, ScrollHandle, Window, div, px, size};
use gpui_component::Sizable;
use gpui_component::input::{Input, InputState};
use rust_gui_testing_core::{Driver, Step};
use rust_gui_testing_gpui::fixture::Counter;
use rust_gui_testing_gpui::{GpuiDriver, ProbeExt};

fn start() -> Result<GpuiDriver, String> {
    GpuiDriver::open(
        size(px(300.), px(300.)),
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

fn probe_value(driver: &GpuiDriver, id: &str) -> Option<String> {
    driver
        .probes()
        .iter()
        .find(|p| p.id == id)
        .and_then(|p| p.value.clone())
}

fn row_y(driver: &GpuiDriver) -> Result<f32, String> {
    let row = driver
        .probes()
        .iter()
        .find(|p| p.id == "row-0")
        .ok_or("row-0 is not probed")?;
    Ok(f32::from(row.bounds.origin.y))
}

fn scroll(selector: &str, dx: f64, dy: f64) -> Step {
    Step::Scroll {
        selector: selector.into(),
        dx,
        dy,
    }
}

fn wait(selector: &str, timeout_ms: u64) -> Step {
    Step::WaitFor {
        selector: selector.into(),
        timeout_ms,
    }
}

#[test]
fn tree_nests_rows_under_their_list() {
    let mut driver = start().expect("the counter opens");
    let tree = driver.tree("start").expect("tree");
    assert_eq!(tree.backend, "gpui");
    assert_eq!((tree.viewport.w, tree.viewport.h), (300.0, 300.0));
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
fn siblings_are_not_deferred() {
    let mut driver = start().expect("the counter opens");
    let tree = driver.tree("start").expect("tree");
    assert!(
        tree.walk().iter().all(|n| !n.deferred),
        "plain top-level siblings are not painted outside their parent"
    );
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
fn key_lets_go_of_the_key_after_pressing_it() {
    let mut driver = start().expect("the counter opens");
    driver.act(&Step::Key("cmd-f".into())).expect("key");
    assert_eq!(probe_text(&driver, "ups").as_deref(), Some("Ups 1"));
}

#[test]
fn a_failed_draw_does_not_leave_the_recording_on() {
    let mut driver = start().expect("the counter opens");
    let window = driver.window();
    driver
        .cx()
        .update_window(window, |_, window, _| window.remove_window())
        .expect("the window closes");
    driver.frame().expect_err("the window is gone");
    assert!(
        !div().probe("after").is_tagged(),
        "no frame records any more"
    );
}

#[test]
fn clipped_rows_are_hidden_in_the_tree_and_the_frame_is_cut_to_the_list() {
    let mut driver = start().expect("the counter opens");
    let tree = driver.tree("start").expect("tree");
    let walk = tree.walk();
    let list = walk.iter().find(|n| n.id == "list").expect("list");
    let list_frame = list.frame.expect("list frame");
    let row0 = walk.iter().find(|n| n.id == "row-0").expect("row-0");
    let row19 = walk.iter().find(|n| n.id == "row-19").expect("row-19");
    assert!(!row0.hidden);
    assert!(row19.hidden, "row-19 lies below the list's 60 points");
    let bottom = list_frame[1] + list_frame[3];
    for row in walk
        .iter()
        .filter(|n| n.id.starts_with("row-") && !n.hidden)
    {
        let frame = row.frame.expect("row frame");
        assert!(
            frame[1] + frame[3] <= bottom + 0.01,
            "{} reaches below the list: {frame:?}",
            row.id
        );
    }
}

#[test]
fn press_on_a_clipped_row_fails_and_sends_nothing() {
    let mut driver = start().expect("the counter opens");
    let error = driver
        .act(&Step::Press("row-19".into()))
        .expect_err("the row is clipped");
    assert!(error.contains("hidden"), "{error}");
    let error = driver
        .act(&Step::Hover("id:row-19".into()))
        .expect_err("the row is clipped");
    assert!(error.contains("hidden"), "{error}");
}

#[test]
fn wait_for_does_not_accept_a_clipped_row() {
    let mut driver = start().expect("the counter opens");
    let error = driver
        .act(&wait("id:row-19", 0))
        .expect_err("the row is clipped");
    assert!(error.contains("hidden"), "{error}");
}

#[test]
fn a_partly_visible_row_is_pressed_on_its_visible_part() {
    let mut driver = start().expect("the counter opens");
    // 10 points down: row-0 is cut at the list's top edge to its lower half.
    driver.act(&scroll("list", 0.0, 10.0)).expect("scroll");
    let tree = driver.tree("cut").expect("tree");
    let walk = tree.walk();
    let cut = walk.iter().find(|n| n.id == "row-0").expect("row-0");
    let frame = cut.frame.expect("frame");
    assert!(!cut.hidden && frame[3] < 20.0, "row-0 is cut: {frame:?}");
    driver
        .act(&Step::Hover("row-0".into()))
        .expect("the visible part takes the pointer");
}

#[test]
fn press_on_a_disabled_probe_fails_and_clicks_nothing() {
    let mut driver = start().expect("the counter opens");
    let error = driver
        .act(&Step::Press("locked".into()))
        .expect_err("disabled");
    assert!(error.contains("disabled"), "{error}");
    assert_eq!(probe_text(&driver, "inc").as_deref(), Some("Clicks 0"));
    let error = driver
        .act(&Step::Type {
            selector: "locked".into(),
            text: "x".into(),
        })
        .expect_err("disabled");
    assert!(error.contains("disabled"), "{error}");
}

#[test]
fn a_probe_behind_a_cover_that_blocks_the_mouse_is_not_pressed() {
    let mut driver = start().expect("the counter opens");
    let error = driver
        .act(&Step::Press("covered".into()))
        .expect_err("covered");
    assert!(error.contains("covered"), "{error}");
}

#[test]
fn type_writes_into_the_textbox_and_the_value_shows_in_the_tree() {
    let mut driver = start().expect("the counter opens");
    driver
        .act(&Step::Type {
            selector: "name".into(),
            text: "Ada Lovelace-1".into(),
        })
        .expect("type");
    assert_eq!(
        probe_value(&driver, "name").as_deref(),
        Some("Ada Lovelace-1")
    );
    let tree = driver.tree("typed").expect("tree");
    let walk = tree.walk();
    let name = walk.iter().find(|n| n.id == "name").expect("name");
    assert_eq!(name.value.as_deref(), Some("Ada Lovelace-1"));
}

#[test]
fn type_into_a_probe_that_is_not_a_textbox_fails() {
    let mut driver = start().expect("the counter opens");
    let error = driver
        .act(&Step::Type {
            selector: "inc".into(),
            text: "abc".into(),
        })
        .expect_err("a button takes no text");
    assert!(error.contains("textbox"), "{error}");
    assert_eq!(
        probe_text(&driver, "inc").as_deref(),
        Some("Clicks 0"),
        "nothing was clicked either"
    );
}

#[test]
fn type_fails_when_the_value_does_not_change() {
    let mut driver = start().expect("the counter opens");
    let error = driver
        .act(&Step::Type {
            selector: "name".into(),
            text: String::new(),
        })
        .expect_err("no characters, no change");
    assert!(error.contains("value"), "{error}");
}

/// A real gpui-component text input, probed as the textbox `name`.
struct InputFixture {
    input: Entity<InputState>,
}

impl InputFixture {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        cx.observe(&input, |_, _, cx| cx.notify()).detach();
        Self { input }
    }
}

impl Render for InputFixture {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let value = self.input.read(cx).value().to_string();
        div().size_full().p(px(10.)).child(
            div()
                .w(px(200.))
                .h(px(32.))
                .child(Input::new(&self.input))
                .probe("name")
                .role("textbox")
                .value(value),
        )
    }
}

fn start_input() -> Result<GpuiDriver, String> {
    GpuiDriver::open(
        size(px(300.), px(300.)),
        Arc::new(()),
        gpui_component::init,
        |window, cx| cx.new(|cx| InputFixture::new(window, cx)),
    )
    .map_err(|e| e.to_string())
}

#[test]
fn type_writes_into_a_gpui_component_input() {
    let mut driver = start_input().expect("the input window opens");
    driver
        .act(&Step::Type {
            selector: "name".into(),
            text: "Ada".into(),
        })
        .expect("type");
    assert_eq!(probe_value(&driver, "name").as_deref(), Some("Ada"));
}

#[test]
fn scroll_down_with_a_positive_dy_reveals_later_rows() {
    let mut driver = start().expect("the counter opens");
    let before = row_y(&driver).expect("row-0");
    driver.act(&scroll("list", 0.0, 40.0)).expect("scroll");
    let after = row_y(&driver).expect("row-0");
    assert_eq!(after, before - 40.0, "the content moved up by 40");
    driver
        .act(&scroll("list", 0.0, -40.0))
        .expect("scroll back");
    assert_eq!(row_y(&driver).expect("row-0"), before);
}

#[test]
fn scroll_up_from_the_top_fails() {
    let mut driver = start().expect("the counter opens");
    let error = driver
        .act(&scroll("list", 0.0, -40.0))
        .expect_err("already at the top");
    assert!(error.contains("dy"), "{error}");
}

#[test]
fn scroll_on_an_axis_the_list_cannot_scroll_fails() {
    let mut driver = start().expect("the counter opens");
    let before = row_y(&driver).expect("row-0");
    let error = driver
        .act(&scroll("list", 40.0, 0.0))
        .expect_err("the list scrolls down only");
    assert!(error.contains("dx"), "{error}");
    assert_eq!(row_y(&driver).expect("row-0"), before);
}

#[test]
fn scroll_on_a_probe_that_declares_no_scrolling_fails() {
    let mut driver = start().expect("the counter opens");
    let error = driver
        .act(&scroll("keys", 0.0, 40.0))
        .expect_err("a label does not scroll");
    assert!(error.contains("not marked scrollable"), "{error}");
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
fn wait_for_sees_a_timer_result_that_lands_on_the_deadline() {
    let mut driver = start().expect("the counter opens");
    // The "late" probe shows 5 ms in. A limit of 0 looks once and does not
    // move the clock; 4 ms more is still early; 1 ms more lands on the 5 ms.
    driver.act(&wait("late", 0)).expect_err("0 ms: not yet");
    driver.act(&wait("late", 4)).expect_err("4 ms: not yet");
    driver
        .act(&wait("late", 1))
        .expect("5 ms in total: the check after the last step sees it");
}

#[test]
fn wait_for_with_a_limit_below_one_tick_still_looks_at_the_deadline() {
    let mut driver = start().expect("the counter opens");
    driver
        .act(&wait("late", 10))
        .expect("the timer fires inside the 10 ms limit");
}

#[test]
fn wait_for_times_out_after_checking_at_the_deadline() {
    let mut driver = start().expect("the counter opens");
    let error = driver
        .act(&wait("id:missing", 40))
        .expect_err("never shows");
    assert!(error.starts_with("timed out after 40 ms"), "{error}");
    let error = driver.act(&wait("id:missing", 0)).expect_err("never shows");
    assert!(error.starts_with("timed out after 0 ms"), "{error}");
}

#[test]
fn tree_draws_a_fresh_frame_after_a_change_through_cx() {
    let counter: Rc<RefCell<Option<Entity<Counter>>>> = Rc::default();
    let slot = Rc::clone(&counter);
    let mut driver = GpuiDriver::open(
        size(px(300.), px(300.)),
        Arc::new(()),
        |_| {},
        move |_, cx| {
            let entity = cx.new(Counter::new);
            *slot.borrow_mut() = Some(entity.clone());
            entity
        },
    )
    .expect("the counter opens");
    let entity = counter.borrow().clone().expect("the root was built");
    driver.cx().update(|cx| {
        entity.update(cx, |counter, cx| counter.click(cx));
    });
    let tree = driver.tree("fresh").expect("tree");
    let inc = tree
        .walk()
        .into_iter()
        .find(|n| n.id == "inc")
        .expect("inc");
    assert_eq!(inc.text.as_deref(), Some("Clicks 1"));
}

#[test]
fn png_is_the_window_at_scale_two() {
    let mut driver = start().expect("the counter opens");
    let bytes = driver
        .png()
        .expect("png call")
        .expect("the headless renderer is present");
    let image = image::load_from_memory(&bytes).expect("a PNG").to_rgba8();
    assert_eq!((image.width(), image.height()), (600, 600));
    let blue = image
        .pixels()
        .filter(|p| p.0[2] > 200 && p.0[0] < 80 && p.0[1] < 140)
        .count();
    assert!(blue > 1000, "the blue button is painted: {blue} pixels");
}

/// Whether a scroll view's probe reads its own offset.
#[derive(Clone, Copy)]
enum Offset {
    Read,
    Unread,
}

/// A scroll view that probes no child.
struct Scroller {
    scroll: ScrollHandle,
    offset: Offset,
}

impl Render for Scroller {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let view = div()
            .id("view")
            .h(px(60.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(div().h(px(400.)))
            .probe("box")
            .scroll_y();
        let scroll = self.scroll.clone();
        match self.offset {
            Offset::Read => view.scroll_offset(move || scroll.offset()),
            Offset::Unread => view,
        }
    }
}

fn start_scroller(offset: Offset) -> Result<(GpuiDriver, ScrollHandle), String> {
    let scroll = ScrollHandle::new();
    let handle = scroll.clone();
    let driver = GpuiDriver::open(
        size(px(300.), px(300.)),
        Arc::new(()),
        |_| {},
        move |_, cx| cx.new(move |_| Scroller { scroll, offset }),
    )
    .map_err(|e| e.to_string())?;
    Ok((driver, handle))
}

#[test]
fn a_scroll_view_with_no_probed_child_is_judged_by_its_own_offset() {
    let (mut driver, view) = start_scroller(Offset::Read).expect("the scroll view opens");
    driver
        .act(&scroll("box", 0.0, 40.0))
        .expect("the view scrolls down");
    assert_eq!(f32::from(view.offset().y), -40.0, "the view moved up by 40");
    driver
        .act(&scroll("box", 0.0, -40.0))
        .expect("scroll back to the top");
    assert_eq!(f32::from(view.offset().y), 0.0);
    let error = driver
        .act(&scroll("box", 0.0, -40.0))
        .expect_err("already at the top");
    assert!(error.contains("did not scroll"), "{error}");
}

#[test]
fn a_scroll_view_with_no_probed_child_and_no_offset_fails_with_the_reason() {
    let (mut driver, _) = start_scroller(Offset::Unread).expect("the scroll view opens");
    let error = driver
        .act(&scroll("box", 0.0, 40.0))
        .expect_err("nothing can show that the view moved");
    assert!(error.contains("scroll_offset"), "{error}");
}
