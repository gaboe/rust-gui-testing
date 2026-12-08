//! The tree after real steps on the fixture form.

use nsh_core::element::Root;
use nsh_engine::EngineConfig;
use rust_gui_testing_core::tree::Node;
use rust_gui_testing_core::{Driver, Step};
use rust_gui_testing_nsh::NshDriver;
use rust_gui_testing_nsh::fixture::Form;

fn start() -> Result<NshDriver, String> {
    NshDriver::start(EngineConfig::new(Root::of::<Form>())).map_err(|e| e.to_string())
}

fn find<'a>(nodes: &'a [Node], predicate: &dyn Fn(&Node) -> bool) -> Option<&'a Node> {
    nodes.iter().find_map(|node| {
        if predicate(node) {
            Some(node)
        } else {
            find(&node.children, predicate)
        }
    })
}

#[test]
fn tree_shows_typed_value_and_counter_after_steps() {
    let mut driver = start().expect("form starts");
    driver.act(&Step::Press("id:inc".into())).expect("press");
    driver
        .act(&Step::WaitFor {
            selector: "text:Count: 1".into(),
            timeout_ms: 5000,
        })
        .expect("counter");
    driver
        .act(&Step::Type {
            selector: "id:name".into(),
            text: "Ada".into(),
        })
        .expect("type");
    driver
        .act(&Step::WaitFor {
            selector: "text:Hello, Ada".into(),
            timeout_ms: 5000,
        })
        .expect("greeting");

    let tree = driver.tree("after-add").expect("tree");
    assert_eq!(tree.schema, rust_gui_testing_core::tree::SCHEMA);
    assert_eq!(tree.backend, "nsh");

    let input = find(&tree.nodes, &|n| n.test_id.as_deref() == Some("name")).expect("input node");
    assert_eq!(input.kind, "Input");
    assert_eq!(input.value.as_deref(), Some("Ada"));

    assert!(find(&tree.nodes, &|n| n.text.as_deref() == Some("Count: 1")).is_some());
    assert!(find(&tree.nodes, &|n| n.text.as_deref() == Some("Hello, Ada")).is_some());

    let button = find(&tree.nodes, &|n| n.test_id.as_deref() == Some("inc")).expect("inc node");
    assert!(button.frame.is_some());
    let label = button
        .children
        .iter()
        .find(|n| n.text.as_deref() == Some("Add"));
    assert!(label.is_some(), "the Add text sits inside the inc view");
}

#[test]
fn missing_selector_is_an_error_with_nsh_text() {
    let mut driver = start().expect("form starts");
    let error = driver
        .act(&Step::Press("id:missing".into()))
        .expect_err("no match");
    assert!(error.contains("missing"), "{error}");
}

#[test]
fn png_has_no_renderer_headless() {
    let mut driver = start().expect("form starts");
    assert_eq!(driver.png().expect("png call"), None);
}
