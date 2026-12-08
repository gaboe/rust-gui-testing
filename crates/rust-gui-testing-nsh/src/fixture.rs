//! A small nsh component for the tests and the example: a name input, a
//! press counter and two texts that show what the input and the counter hold.

use nsh_core::element::input;
use nsh_core::prelude::*;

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
}
