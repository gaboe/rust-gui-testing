//! The tree after real steps on the fixture form.

use nsh_core::element::Root;
use nsh_core::{Points, Size};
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

fn start_in(width: f32, height: f32) -> Result<NshDriver, String> {
    let mut config = EngineConfig::new(Root::of::<Form>());
    config.viewport = Size {
        width: Points(width),
        height: Points(height),
    };
    NshDriver::start(config).map_err(|e| e.to_string())
}

fn frame_y(tree: &rust_gui_testing_core::Tree, test_id: &str) -> Option<f64> {
    let node = find(&tree.nodes, &|n| n.test_id.as_deref() == Some(test_id))?;
    node.frame.map(|frame| frame[1])
}

fn scroll(selector: &str, dx: f64, dy: f64) -> Step {
    Step::Scroll {
        selector: selector.into(),
        dx,
        dy,
    }
}

#[test]
fn tree_reports_the_viewport() {
    let mut driver = start_in(390.0, 600.0).expect("form starts");
    let tree = driver.tree("size").expect("tree");
    assert_eq!((tree.viewport.w, tree.viewport.h), (390.0, 600.0));
}

#[test]
fn tree_reports_the_viewport_after_a_resize_through_headless() {
    let mut driver = start_in(390.0, 600.0).expect("form starts");
    driver
        .headless()
        .set_viewport(Size {
            width: Points(200.0),
            height: Points(300.0),
        })
        .expect("resize");
    let tree = driver.tree("resized").expect("tree");
    assert_eq!((tree.viewport.w, tree.viewport.h), (200.0, 300.0));
}

#[test]
fn wait_for_with_several_matches_fails() {
    let mut driver = start().expect("form starts");
    let error = driver
        .act(&Step::WaitFor {
            selector: "text:/Add|Count:/".into(),
            timeout_ms: 0,
        })
        .expect_err("two texts match");
    assert!(error.contains("matches 2 views"), "{error}");
    driver
        .act(&Step::WaitFor {
            selector: "text:Count: 0".into(),
            timeout_ms: 0,
        })
        .expect("one match is fine");
}

#[test]
fn an_action_with_several_matches_fails_and_does_nothing() {
    let mut driver = start().expect("form starts");
    let error = driver
        .act(&Step::Press("text:/Add|Count:/".into()))
        .expect_err("two texts match");
    assert!(error.contains("matches 2 views"), "{error}");
    let error = driver
        .act(&Step::Hover("text:/Add|Count:/".into()))
        .expect_err("two texts match");
    assert!(error.contains("matches 2 views"), "{error}");
}

#[test]
fn scroll_down_with_a_positive_dy_reveals_later_rows() {
    let mut driver = start().expect("form starts");
    let before = frame_y(&driver.tree("a").expect("tree"), "row-0").expect("row-0");
    driver.act(&scroll("id:list", 0.0, 40.0)).expect("scroll");
    let after = frame_y(&driver.tree("b").expect("tree"), "row-0").expect("row-0");
    assert_eq!(after, before - 40.0, "the content moved up by 40");
    driver
        .act(&scroll("id:list", 0.0, -40.0))
        .expect("scroll back");
    let back = frame_y(&driver.tree("c").expect("tree"), "row-0").expect("row-0");
    assert_eq!(back, before);
}

#[test]
fn scroll_on_the_wrong_axis_or_with_no_distance_fails() {
    let mut driver = start().expect("form starts");
    let error = driver
        .act(&scroll("id:list", 40.0, 0.0))
        .expect_err("the list scrolls vertically");
    assert!(error.contains("vertically"), "{error}");
    let error = driver
        .act(&scroll("id:list", 40.0, 40.0))
        .expect_err("one axis only");
    assert!(error.contains("vertically"), "{error}");
    let error = driver
        .act(&scroll("id:list", 0.0, 0.0))
        .expect_err("a distance is needed");
    assert!(error.contains("above zero"), "{error}");
    let error = driver
        .act(&scroll("id:list", 0.0, -40.0))
        .expect_err("already at the top");
    assert!(error.contains("cannot scroll"), "{error}");
}

#[test]
fn press_on_a_disabled_view_fails_and_counts_nothing() {
    let mut driver = start().expect("form starts");
    driver
        .act(&Step::Press("id:locked".into()))
        .expect_err("disabled");
    driver
        .act(&Step::WaitFor {
            selector: "text:Count: 0".into(),
            timeout_ms: 0,
        })
        .expect("still zero");
}

#[test]
fn views_the_screen_does_not_show_are_hidden_and_steps_refuse_them() {
    let mut driver = start_in(390.0, 40.0).expect("form starts");
    let tree = driver.tree("cut").expect("tree");
    let list = find(&tree.nodes, &|n| n.test_id.as_deref() == Some("list")).expect("list node");
    assert!(list.hidden, "the list lies below a 40 point window");
    let row = find(&tree.nodes, &|n| n.test_id.as_deref() == Some("row-0")).expect("row-0 node");
    assert!(row.hidden);
    for selector in ["id:list", "id:row-0"] {
        let error = driver
            .act(&scroll(selector, 0.0, 10.0))
            .expect_err("not on screen");
        assert!(error.contains("matches no view"), "{error}");
    }
    let input = find(&tree.nodes, &|n| n.test_id.as_deref() == Some("name")).expect("input node");
    assert!(!input.hidden, "the input is in view");
}

#[test]
fn progress_value_shows_for_a_view_that_is_no_input() {
    let mut driver = start().expect("form starts");
    let tree = driver.tree("progress").expect("tree");
    let progress =
        find(&tree.nodes, &|n| n.test_id.as_deref() == Some("progress")).expect("progress node");
    assert_eq!(progress.value.as_deref(), Some("45 %"));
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
