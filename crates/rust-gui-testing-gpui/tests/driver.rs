//! The GPUI driver on the counter fixture: tree, steps, keys, scroll and PNG.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::*;
use gpui::{
    AnyView, AppContext, Context, Entity, IntoElement, Render, ScrollHandle, StyleRefinement,
    Window, div, px, size,
};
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
    ReadLazily,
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
        match self.offset {
            Offset::Read => {
                let scroll = self.scroll.clone();
                view.scroll_offset(move || scroll.offset())
            }
            Offset::ReadLazily => view.scroll_offset_with(|| {
                let scroll = self.scroll.clone();
                move || scroll.offset()
            }),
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
fn a_scroll_view_with_a_lazy_offset_reader_is_judged_by_its_offset() {
    let (mut driver, view) = start_scroller(Offset::ReadLazily).expect("the scroll view opens");
    driver
        .act(&scroll("box", 0.0, 40.0))
        .expect("the view scrolls down");
    assert_eq!(f32::from(view.offset().y), -40.0, "the view moved up by 40");
    driver
        .act(&scroll("box", 0.0, -40.0))
        .expect("scroll back to the top");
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

/// Where a click on field `a` sends the focus, and what typing does.
#[derive(Clone, Copy)]
enum Wiring {
    /// The click sets `a` to "clicked" and focuses `b`.
    ClickFocusesTheOther,
    /// The click focuses `a`; each character typed into `a` also lands in `b`.
    TypingFillsBoth,
}

/// Two text fields whose wiring is wrong on purpose.
struct TwoFields {
    a: String,
    b: String,
    a_focus: gpui::FocusHandle,
    b_focus: gpui::FocusHandle,
    wiring: Wiring,
}

impl TwoFields {
    fn new(wiring: Wiring, cx: &mut Context<Self>) -> Self {
        Self {
            a: String::new(),
            b: String::new(),
            a_focus: cx.focus_handle(),
            b_focus: cx.focus_handle(),
            wiring,
        }
    }
}

impl Render for TwoFields {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (a, b) = (self.a.clone(), self.b.clone());
        div()
            .size_full()
            .child(
                div()
                    .id("a")
                    .h(px(24.))
                    .child(a.clone())
                    .track_focus(&self.a_focus)
                    .on_click(cx.listener(|this, _, window, cx| match this.wiring {
                        Wiring::ClickFocusesTheOther => {
                            this.a = "clicked".into();
                            this.b_focus.focus(window, cx);
                            cx.notify();
                        }
                        Wiring::TypingFillsBoth => this.a_focus.focus(window, cx),
                    }))
                    .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                        if let Some(typed) = &event.keystroke.key_char {
                            this.a.push_str(typed);
                            if matches!(this.wiring, Wiring::TypingFillsBoth) {
                                this.b.push_str(typed);
                            }
                            cx.notify();
                            cx.stop_propagation();
                        }
                    }))
                    .probe("a")
                    .role("textbox")
                    .value(a),
            )
            .child(
                div()
                    .id("b")
                    .h(px(24.))
                    .child(b.clone())
                    .track_focus(&self.b_focus)
                    .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                        if let Some(typed) = &event.keystroke.key_char {
                            this.b.push_str(typed);
                            cx.notify();
                            cx.stop_propagation();
                        }
                    }))
                    .probe("b")
                    .role("textbox")
                    .value(b),
            )
    }
}

fn start_two_fields(wiring: Wiring) -> Result<GpuiDriver, String> {
    GpuiDriver::open(
        size(px(300.), px(300.)),
        Arc::new(()),
        |_| {},
        move |_, cx| cx.new(|cx| TwoFields::new(wiring, cx)),
    )
    .map_err(|e| e.to_string())
}

fn type_into(selector: &str, text: &str) -> Step {
    Step::Type {
        selector: selector.into(),
        text: text.into(),
    }
}

#[test]
fn type_fails_when_the_click_moved_the_focus_to_another_field() {
    let mut driver = start_two_fields(Wiring::ClickFocusesTheOther).expect("opens");
    // The click itself changes `a`, so a value compared from before the click
    // would pass although every character went to `b`.
    let error = driver
        .act(&type_into("a", "xy"))
        .expect_err("the characters went to b");
    assert!(error.contains("changed b instead"), "{error}");
}

#[test]
fn type_fails_when_the_characters_also_change_another_field() {
    let mut driver = start_two_fields(Wiring::TypingFillsBoth).expect("opens");
    let error = driver.act(&type_into("a", "x")).expect_err("b changed too");
    assert!(error.contains("changed b instead"), "{error}");
}

/// A hidden clickable element, a clickable one and a plain label.
struct Ghost {
    clicks: u32,
}

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let clicks = format!("Clicks {}", self.clicks);
        div()
            .size_full()
            .child(
                div()
                    .id("ghost")
                    .h(px(30.))
                    .invisible()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.clicks += 1;
                        cx.notify();
                    }))
                    .child("Ghost")
                    .probe("ghost")
                    .role("button"),
            )
            .child(
                div()
                    .id("solid")
                    .h(px(30.))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.clicks += 1;
                        cx.notify();
                    }))
                    .child("Solid")
                    .probe("solid")
                    .role("button"),
            )
            .child(div().h(px(30.)).child("Label").probe("label"))
            .child(div().child(clicks.clone()).probe("clicks").text(clicks))
    }
}

fn start_ghost() -> Result<GpuiDriver, String> {
    GpuiDriver::open(
        size(px(300.), px(300.)),
        Arc::new(()),
        |_| {},
        |_, cx| cx.new(|_| Ghost { clicks: 0 }),
    )
    .map_err(|e| e.to_string())
}

/// The press proves delivery to the probe. An element with `visibility: hidden`
/// still leaves the probe's hit area, so the step cannot refuse it: this is a
/// known gap, documented in the README. The test pins what the hit test gives.
#[test]
fn press_on_an_element_with_visibility_hidden_is_a_known_gap() {
    let mut driver = start_ghost().expect("opens");
    let outcome = driver.act(&Step::Press("ghost".into()));
    // GPUI paints no listeners for the hidden element, so nothing is clicked.
    assert_eq!(probe_text(&driver, "clicks").as_deref(), Some("Clicks 0"));
    assert!(outcome.is_ok(), "{outcome:?}");
}

#[test]
fn press_on_a_visible_clickable_element_still_works() {
    let mut driver = start_ghost().expect("opens");
    driver.act(&Step::Press("solid".into())).expect("press");
    assert_eq!(probe_text(&driver, "clicks").as_deref(), Some("Clicks 1"));
}

#[test]
fn press_on_a_label_is_delivered_and_changes_nothing() {
    let mut driver = start_ghost().expect("opens");
    driver
        .act(&Step::Press("label".into()))
        .expect("a press proves delivery, not an effect");
    assert_eq!(probe_text(&driver, "clicks").as_deref(), Some("Clicks 0"));
}

/// A press that changes no state and so asks for no redraw.
struct Quiet {
    presses: Rc<RefCell<u32>>,
}

impl Render for Quiet {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let presses = Rc::clone(&self.presses);
        div().size_full().child(
            div()
                .id("quiet")
                .h(px(30.))
                .on_mouse_down(gpui::MouseButton::Left, move |_, _, _| {
                    *presses.borrow_mut() += 1;
                })
                .child("Quiet")
                .probe("quiet")
                .role("button"),
        )
    }
}

#[test]
fn press_succeeds_when_the_handler_asks_for_no_redraw() {
    let presses = Rc::new(RefCell::new(0));
    let shared = Rc::clone(&presses);
    let mut driver = GpuiDriver::open(
        size(px(300.), px(300.)),
        Arc::new(()),
        |_| {},
        move |_, cx| cx.new(|_| Quiet { presses: shared }),
    )
    .expect("opens");
    driver.act(&Step::Press("quiet".into())).expect("press");
    assert_eq!(*presses.borrow(), 1);
}

/// Moving the pointer over the area swaps the target for another button.
struct Swap {
    swapped: bool,
    target_clicks: u32,
    replacement_clicks: u32,
}

impl Render for Swap {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let counts = format!(
            "target {} replacement {}",
            self.target_clicks, self.replacement_clicks
        );
        let button = if self.swapped {
            div()
                .id("replacement")
                .h(px(30.))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.replacement_clicks += 1;
                    cx.notify();
                }))
                .child("Replacement")
                .probe("replacement")
                .role("button")
        } else {
            div()
                .id("target")
                .h(px(30.))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.target_clicks += 1;
                    cx.notify();
                }))
                .child("Target")
                .probe("target")
                .role("button")
        };
        div()
            .size_full()
            .on_mouse_move(cx.listener(|this, _, _, cx| {
                if !this.swapped {
                    this.swapped = true;
                    cx.notify();
                }
            }))
            .child(button)
            .child(div().child(counts.clone()).probe("counts").text(counts))
    }
}

#[test]
fn press_fails_when_the_pointer_move_replaces_the_target() {
    let mut driver = GpuiDriver::open(
        size(px(300.), px(300.)),
        Arc::new(()),
        |_| {},
        |_, cx| {
            cx.new(|_| Swap {
                swapped: false,
                target_clicks: 0,
                replacement_clicks: 0,
            })
        },
    )
    .expect("opens");
    let error = driver
        .act(&Step::Press("target".into()))
        .expect_err("the click would land on the replacement");
    assert!(error.contains("no longer takes a click"), "{error}");
    assert_eq!(
        probe_text(&driver, "counts").as_deref(),
        Some("target 0 replacement 0"),
        "nothing was pressed"
    );
}

/// A textbox and a derived indicator of its length.
struct Counted {
    text: String,
    focus: gpui::FocusHandle,
}

impl Render for Counted {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text.clone();
        let length = text.chars().count().to_string();
        div()
            .size_full()
            .child(
                div()
                    .id("field")
                    .h(px(24.))
                    .child(text.clone())
                    .track_focus(&self.focus)
                    .on_click(cx.listener(|this, _, window, cx| this.focus.focus(window, cx)))
                    .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                        if let Some(typed) = &event.keystroke.key_char {
                            this.text.push_str(typed);
                            cx.notify();
                            cx.stop_propagation();
                        }
                    }))
                    .probe("field")
                    .role("textbox")
                    .value(text),
            )
            .child(div().child(length.clone()).probe("length").value(length))
    }
}

#[test]
fn type_ignores_a_derived_value_that_changes_with_a_correct_write() {
    let mut driver = GpuiDriver::open(
        size(px(300.), px(300.)),
        Arc::new(()),
        |_| {},
        |_, cx| {
            cx.new(|cx| Counted {
                text: String::new(),
                focus: cx.focus_handle(),
            })
        },
    )
    .expect("opens");
    driver
        .act(&type_into("field", "fresh"))
        .expect("the length probe is not a field");
    assert_eq!(probe_value(&driver, "field").as_deref(), Some("fresh"));
    assert_eq!(probe_value(&driver, "length").as_deref(), Some("5"));
}

/// The pressed table lives in a cached view, as gtop's process table does.
struct Table {
    clicks: u32,
}

impl Render for Table {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let clicks = format!("Row clicks {}", self.clicks);
        div()
            .size_full()
            .child(
                div()
                    .id("row-1")
                    .h(px(30.))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.clicks += 1;
                        cx.notify();
                    }))
                    .child("Row")
                    .probe("row-1")
                    .role("button"),
            )
            .child(div().child(clicks.clone()).probe("row-clicks").text(clicks))
    }
}

/// A parent that redraws on every pointer move around a cached child view.
struct CachedParent {
    table: Entity<Table>,
    moves: u32,
}

impl Render for CachedParent {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .on_mouse_move(cx.listener(|this, _, _, cx| {
                this.moves += 1;
                cx.notify();
            }))
            .child(AnyView::from(self.table.clone()).cached(StyleRefinement::default().size_full()))
    }
}

#[test]
fn press_reaches_a_probe_inside_a_cached_view_after_the_pointer_moves() {
    let mut driver = GpuiDriver::open(
        size(px(300.), px(300.)),
        Arc::new(()),
        |_| {},
        |_, cx| {
            let table = cx.new(|_| Table { clicks: 0 });
            cx.new(|_| CachedParent { table, moves: 0 })
        },
    )
    .expect("opens");
    driver
        .act(&Step::Press("id:row-1".into()))
        .expect("the cached view's probe is recorded again after the move");
    assert_eq!(
        probe_text(&driver, "row-clicks").as_deref(),
        Some("Row clicks 1")
    );
}

/// A parent that changes its children when the pointer moves over it.
#[derive(Clone, Copy, PartialEq)]
enum Hover {
    /// A clipped probe with the target's id comes first; the target is below it.
    ClippedTwin,
    /// The target gets the disabled flag but keeps its click handler.
    Disable,
    /// A button with its own click handler appears over the target.
    Overlay,
}

struct OnHover {
    mode: Hover,
    hovered: bool,
    target: u32,
    other: u32,
}

impl Render for OnHover {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let counts = format!("target {} other {}", self.target, self.other);
        let target = div()
            .id("real")
            .h(px(30.))
            .on_click(cx.listener(|this, _, _, cx| {
                this.target += 1;
                cx.notify();
            }))
            .child("Target")
            .probe("target")
            .role("button");
        let target = if self.mode == Hover::Disable && self.hovered {
            target.disabled()
        } else {
            target
        };
        let twin = div().h(px(0.)).overflow_hidden().child(
            div()
                .id("twin")
                .h(px(30.))
                .child("Twin")
                .probe("target")
                .role("button"),
        );
        let overlay = div()
            .id("overlay")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.other += 1;
                    cx.notify();
                    cx.stop_propagation();
                }),
            );
        div()
            .size_full()
            .on_mouse_move(cx.listener(|this, _, _, cx| {
                if !this.hovered {
                    this.hovered = true;
                    cx.notify();
                }
            }))
            .when(self.mode == Hover::ClippedTwin, |parent| parent.child(twin))
            .child(target)
            .when(self.mode == Hover::Overlay && self.hovered, |parent| {
                parent.child(overlay)
            })
            .child(div().child(counts.clone()).probe("counts").text(counts))
    }
}

fn start_on_hover(mode: Hover) -> Result<GpuiDriver, String> {
    GpuiDriver::open(
        size(px(300.), px(300.)),
        Arc::new(()),
        |_| {},
        move |_, cx| {
            cx.new(|_| OnHover {
                mode,
                hovered: false,
                target: 0,
                other: 0,
            })
        },
    )
    .map_err(|e| e.to_string())
}

#[test]
fn press_picks_the_visible_probe_when_a_clipped_one_has_the_same_id() {
    let mut driver = start_on_hover(Hover::ClippedTwin).expect("opens");
    driver
        .act(&Step::Press("id:target".into()))
        .expect("the clipped twin does not count after the move either");
    assert_eq!(
        probe_text(&driver, "counts").as_deref(),
        Some("target 1 other 0")
    );
}

#[test]
fn press_fails_when_the_target_is_disabled_once_the_pointer_is_over_it() {
    let mut driver = start_on_hover(Hover::Disable).expect("opens");
    let error = driver
        .act(&Step::Press("target".into()))
        .expect_err("the probe is disabled in the hover frame");
    assert!(error.contains("disabled"), "{error}");
    assert_eq!(
        probe_text(&driver, "counts").as_deref(),
        Some("target 0 other 0"),
        "nothing was pressed"
    );
}

/// Known gap, documented in the README: GPUI gives no topmost hitbox at a
/// point, and every probe has a hit area, so the driver cannot tell an
/// interactive overlay that appears on hover from a passive one. The test pins
/// what happens: the click goes to the overlay.
#[test]
fn press_on_a_target_an_overlay_covers_on_hover_is_a_known_gap() {
    let mut driver = start_on_hover(Hover::Overlay).expect("opens");
    let outcome = driver.act(&Step::Press("target".into()));
    assert_eq!(
        probe_text(&driver, "counts").as_deref(),
        Some("target 0 other 1"),
        "the overlay took the click: {outcome:?}"
    );
}

/// What hovering does to the target's window.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    /// A second probe with the target's id appears below the target.
    Twin,
    /// The target's probe is renamed to `Replacement`, keeping its id and place.
    Rename,
}

struct Moves {
    change: Change,
    hovered: bool,
    clicks: u32,
}

impl Render for Moves {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let clicks = format!("Clicks {}", self.clicks);
        let label = if self.hovered && self.change == Change::Rename {
            "Replacement"
        } else {
            "Original"
        };
        let twin = (self.hovered && self.change == Change::Twin)
            .then(|| div().h(px(20.)).child("Twin").probe("dup").label("Twin"));
        div()
            .size_full()
            .flex()
            .flex_col()
            // Below the mouse's start at (0, 0): a target under it would count as hovered.
            .pt(px(100.))
            .child(
                div()
                    .id("target")
                    .h(px(40.))
                    .w(px(100.))
                    .child(clicks.clone())
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        this.hovered = *hovered;
                        cx.notify();
                    }))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.clicks += 1;
                        cx.notify();
                    }))
                    .probe("dup")
                    .label(label)
                    .text(clicks),
            )
            .children(twin)
    }
}

fn moves(change: Change) -> Result<GpuiDriver, String> {
    GpuiDriver::open(
        size(px(300.), px(300.)),
        Arc::new(()),
        |_| {},
        move |_, cx| {
            cx.new(move |_| Moves {
                change,
                hovered: false,
                clicks: 0,
            })
        },
    )
    .map_err(|e| e.to_string())
}

fn probe_text_by_label(driver: &GpuiDriver, label: &str) -> Option<String> {
    driver
        .probes()
        .iter()
        .find(|p| p.label.as_deref() == Some(label))
        .and_then(|p| p.text.clone())
}

#[test]
fn press_by_label_reaches_the_target_when_a_hover_adds_a_probe_with_its_id() {
    let mut driver = moves(Change::Twin).expect("the window opens");
    driver
        .act(&Step::Press("label:Original".into()))
        .expect("the target keeps its label, so the press reaches it");
    assert_eq!(
        probe_text_by_label(&driver, "Original").as_deref(),
        Some("Clicks 1")
    );
}

#[test]
fn press_refuses_a_probe_that_takes_the_target_id_after_a_hover_with_another_label() {
    let mut driver = moves(Change::Rename).expect("the window opens");
    let error = driver
        .act(&Step::Press("label:Original".into()))
        .expect_err("the hover renames the probe, so the press has no target");
    assert!(error.contains("no longer takes a click"), "{error}");
    assert_eq!(
        probe_text_by_label(&driver, "Replacement").as_deref(),
        Some("Clicks 0"),
        "nothing was clicked"
    );
}
