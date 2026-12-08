//! A small GPUI window for the tests and the example: a counter button, a
//! locked button, a focused key counter, a name textbox, an element under a
//! cover that blocks the mouse, a scrolling list of rows and a "late" probe
//! that a timer shows 5 ms after the window opens.

use std::time::Duration;

use gpui::prelude::*;
use gpui::{Context, FocusHandle, KeyDownEvent, KeyUpEvent, Window, div, px, rgb};

use crate::ProbeExt;

pub struct Counter {
    clicks: u32,
    keys: u32,
    ups: u32,
    name: String,
    focus: FocusHandle,
    name_focus: FocusHandle,
    focused: bool,
    late: bool,
}

impl Counter {
    pub fn new(cx: &mut Context<Self>) -> Self {
        // A timer result: the "late" probe shows 5 ms after the window opens.
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(5))
                .await;
            this.update(cx, |this, cx| {
                this.late = true;
                cx.notify();
            })
            .ok();
        })
        .detach();
        Self {
            clicks: 0,
            keys: 0,
            ups: 0,
            name: String::new(),
            focus: cx.focus_handle(),
            name_focus: cx.focus_handle(),
            focused: false,
            late: false,
        }
    }

    /// Counts one click, as the button does.
    pub fn click(&mut self, cx: &mut Context<Self>) {
        self.clicks += 1;
        cx.notify();
    }
}

impl Render for Counter {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.focused {
            self.focused = true;
            self.focus.focus(window, cx);
        }
        let clicks = format!("Clicks {}", self.clicks);
        let keys = format!("Keys {}", self.keys);
        let ups = format!("Ups {}", self.ups);
        let name = self.name.clone();
        let rows = (0..20).map(|i| {
            div()
                .h(px(20.))
                .child(format!("row {i}"))
                .probe(move || format!("row-{i}"))
                .text(move || format!("row {i}"))
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .p(px(10.))
            .bg(rgb(0xffffff))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "f" && event.keystroke.modifiers.platform {
                    this.keys += 1;
                    cx.notify();
                }
            }))
            .on_key_up(cx.listener(|this, event: &KeyUpEvent, _, cx| {
                if event.keystroke.key == "f" && event.keystroke.modifiers.platform {
                    this.ups += 1;
                    cx.notify();
                }
            }))
            .child(
                div()
                    .id("inc")
                    .w(px(100.))
                    .h(px(40.))
                    .bg(rgb(0x3366ff))
                    .on_click(cx.listener(|this, _, _, cx| this.click(cx)))
                    .child(clicks.clone())
                    .probe("inc")
                    .text(clicks),
            )
            .child(
                div()
                    .id("locked")
                    .h(px(20.))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.clicks += 100;
                        cx.notify();
                    }))
                    .child("Locked")
                    .probe("locked")
                    .role("button")
                    .disabled(),
            )
            .child(div().child(keys.clone()).probe("keys").text(keys))
            .child(div().child(ups.clone()).probe("ups").text(ups))
            .child(
                div()
                    .id("name")
                    .h(px(24.))
                    .child(name.clone())
                    .track_focus(&self.name_focus)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.name_focus.focus(window, cx);
                    }))
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                        if let Some(typed) = &event.keystroke.key_char {
                            this.name.push_str(typed);
                            cx.notify();
                            cx.stop_propagation();
                        }
                    }))
                    .probe("name")
                    .role("textbox")
                    .value(name),
            )
            .child(
                div()
                    .relative()
                    .h(px(20.))
                    .child(div().h(px(20.)).child("Covered").probe("covered"))
                    .child(div().absolute().top_0().left_0().size_full().occlude()),
            )
            .child(
                div()
                    .id("list")
                    .h(px(60.))
                    .overflow_y_scroll()
                    .children(rows)
                    .probe("list")
                    .scroll_y(),
            )
            .children(
                self.late
                    .then(|| div().child("Late").probe("late").text("Late")),
            )
    }
}
