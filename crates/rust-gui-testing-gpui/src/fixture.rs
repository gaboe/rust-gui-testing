//! A small GPUI window for the tests and the example: a counter button with
//! probes, a focused key counter and a scrolling list of rows.

use gpui::prelude::*;
use gpui::{Context, FocusHandle, KeyDownEvent, Window, div, px, rgb};

use crate::ProbeExt;

pub struct Counter {
    clicks: u32,
    keys: u32,
    focus: FocusHandle,
    focused: bool,
}

impl Counter {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            clicks: 0,
            keys: 0,
            focus: cx.focus_handle(),
            focused: false,
        }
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
        let rows = (0..20).map(|i| {
            let name = format!("row {i}");
            div()
                .h(px(20.))
                .child(name.clone())
                .probe(format!("row-{i}"))
                .text(name)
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
            .child(
                div()
                    .id("inc")
                    .w(px(100.))
                    .h(px(40.))
                    .bg(rgb(0x3366ff))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.clicks += 1;
                        cx.notify();
                    }))
                    .child(clicks.clone())
                    .probe("inc")
                    .text(clicks),
            )
            .child(div().child(keys.clone()).probe("keys").text(keys))
            .child(
                div()
                    .id("list")
                    .h(px(60.))
                    .overflow_y_scroll()
                    .children(rows)
                    .probe("list"),
            )
    }
}
