//! Headless driver for nsh apps. It runs an app on the nsh engine with no
//! window. The element tree comes from the screen nsh keeps, so the tree
//! and the steps see the same state. nsh has no renderer headless, so this
//! driver writes no PNG.

pub mod fixture;

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use nsh_core::{NodeId, Points, ViewKind};
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, LayoutNode, Screen};
use rust_gui_testing_core::tree::Node;
use rust_gui_testing_core::{Driver, Step, Tree};

/// An nsh app running headless.
pub struct NshDriver {
    app: Headless,
}

impl NshDriver {
    /// Starts the app and waits for its first render.
    pub fn start(config: EngineConfig) -> std::io::Result<Self> {
        let mut app = Headless::start(config)?;
        app.first_render().map_err(std::io::Error::other)?;
        Ok(Self { app })
    }

    /// Wraps a headless app the caller already set up: stubs, clock, dialogs.
    pub fn from_headless(app: Headless) -> Self {
        Self { app }
    }

    /// The underlying app, for steps this driver does not offer.
    pub fn headless(&mut self) -> &mut Headless {
        &mut self.app
    }
}

impl Driver for NshDriver {
    fn act(&mut self, step: &Step) -> Result<(), String> {
        match step {
            Step::Press(selector) => self.app.press(selector),
            Step::Type { selector, text } => self.app.type_text(selector, text),
            Step::Key(keys) => self.app.press_key(keys),
            Step::Scroll { selector, dx, dy } => {
                self.app.scroll(selector, scroll_distance(*dx, *dy)?)
            }
            Step::Hover(selector) => self.app.hover(selector),
            Step::WaitFor {
                selector,
                timeout_ms,
            } => self
                .app
                .wait_for_within(selector, Duration::from_millis(*timeout_ms)),
            Step::Tree(_) | Step::Png(_) => Err("tree and png steps belong to the run loop".into()),
        }
    }

    fn tree(&mut self, name: &str) -> Result<Tree, String> {
        self.app.catch_up();
        let nodes = build_nodes(self.app.screen())?;
        Ok(Tree::new("nsh", name, nodes))
    }

    fn png(&mut self) -> Result<Option<Vec<u8>>, String> {
        Ok(None)
    }
}

/// nsh scrolls along one axis. A horizontal view takes `dx`, a vertical one `dy`.
#[allow(
    clippy::cast_possible_truncation,
    reason = "scroll distances are points; f64 to f32 keeps any distance a screen can hold"
)]
fn scroll_distance(dx: f64, dy: f64) -> Result<Points, String> {
    match (dx != 0.0, dy != 0.0) {
        (true, true) => Err("nsh scrolls one axis per step: give dx or dy, not both".into()),
        (true, false) => Ok(Points(dx as f32)),
        _ => Ok(Points(dy as f32)),
    }
}

/// Nests the laid-out views by their parent. A view whose parent is not
/// laid out (the root, which is its own parent) starts a top-level node.
fn build_nodes(screen: &Screen) -> Result<Vec<Node>, String> {
    let layout = screen.layout_nodes();
    let known: HashSet<NodeId> = layout.iter().map(|n| n.id).collect();
    let mut by_parent: HashMap<NodeId, Vec<&LayoutNode>> = HashMap::new();
    let mut roots = Vec::new();
    for node in &layout {
        if node.parent == node.id || !known.contains(&node.parent) {
            roots.push(node);
        } else {
            by_parent.entry(node.parent).or_default().push(node);
        }
    }
    roots
        .into_iter()
        .map(|root| nest(root, screen, &by_parent))
        .collect()
}

fn nest(
    layout: &LayoutNode,
    screen: &Screen,
    by_parent: &HashMap<NodeId, Vec<&LayoutNode>>,
) -> Result<Node, String> {
    let mut node = node_fields(layout, screen)?;
    if let Some(children) = by_parent.get(&layout.id) {
        node.children = children
            .iter()
            .map(|child| nest(child, screen, by_parent))
            .collect::<Result<_, _>>()?;
    }
    Ok(node)
}

fn node_fields(layout: &LayoutNode, screen: &Screen) -> Result<Node, String> {
    let selector = format!("view:{}", layout.id);
    let access = screen.accessibility(Some(&selector))?;
    let value = if matches!(layout.kind, ViewKind::Input) {
        screen.input_text(&selector)?.map(str::to_owned)
    } else {
        None
    };
    let bounds = layout.bounds;
    Ok(Node {
        id: layout.id.to_string(),
        kind: format!("{:?}", layout.kind),
        test_id: layout.test_id.as_deref().map(str::to_owned),
        role: access.as_ref().and_then(|a| {
            a.role
                .as_ref()
                .map(|role| format!("{role:?}").to_lowercase())
        }),
        label: access.as_ref().and_then(|a| a.label.clone()),
        name: access
            .as_ref()
            .map(|a| a.name.clone())
            .filter(|name| !name.is_empty()),
        text: layout.text.as_ref().map(|t| t.text.text.to_string()),
        value,
        frame: Some([
            f64::from(bounds.origin.x.0),
            f64::from(bounds.origin.y.0),
            f64::from(bounds.size.width.0),
            f64::from(bounds.size.height.0),
        ]),
        hidden: layout.hidden,
        disabled: access.as_ref().is_some_and(|a| a.disabled),
        selected: access.as_ref().is_some_and(|a| a.selected),
        deferred: false,
        children: Vec::new(),
    })
}
