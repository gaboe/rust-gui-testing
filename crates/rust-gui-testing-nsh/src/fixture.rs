//! A small nsh component for the tests and the example: a name input, a
//! press counter, two texts that show what the input and the counter hold, a
//! locked button, a progress value and a scrolling list of rows.

use nsh_core::element::input;
use nsh_core::prelude::*;
use nsh_core::{AccessibilityRole, AccessibilityValue};

#[component]
pub fn Form() -> impl IntoElement {
    let name = signal(String::new());
    let count = signal(0_u32);
    view()
        .child(
            input()
                .test_id("name")
                .placeholder("Your name")
                .value(move || name.get())
                .on_change(move |text: &str| name.set(text.to_owned())),
        )
        .child(text(move || format!("Hello, {}", name.get())))
        .child(
            view()
                .test_id("inc")
                .on_press(move || count.update(|c| *c += 1))
                .child(text("Add")),
        )
        .child(text(move || format!("Count: {}", count.get())))
        .child(
            view()
                .test_id("locked")
                .disabled(true)
                .on_press(move || count.update(|c| *c += 100))
                .child(text("Locked")),
        )
        .child(
            view()
                .test_id("progress")
                .role(AccessibilityRole::Progressbar)
                .accessibility_value(Some(AccessibilityValue {
                    text: Some("45 %".into()),
                    ..AccessibilityValue::default()
                }))
                .child(text("Progress")),
        )
        .child(
            scroll()
                .test_id("list")
                .h(px(60.0))
                .children((0..20).map(|i| {
                    view()
                        .test_id(&format!("row-{i}"))
                        .h(px(20.0))
                        .child(text(format!("row {i}")))
                })),
        )
}
