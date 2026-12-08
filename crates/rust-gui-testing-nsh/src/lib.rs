//! Headless driver for nsh apps. It runs an app on the nsh engine with no
//! window. The element tree comes from the screen nsh keeps, so the tree
//! and the steps see the same state. nsh has no renderer headless, so this
//! driver writes no PNG.
//!
//! Every step that acts on a view needs exactly one match among the views on
//! screen. The tree lists the views layout placed; those the screen model
//! does not show (clipped away, `visibility: hidden`) carry `hidden: true`,
//! and their selector properties (role, name, value) are not available.

pub mod fixture;

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::ops::{Deref, DerefMut};
use std::time::Duration;

use nsh_core::{NodeId, Points, Size, ViewKind};
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, LayoutNode, Screen};
use rust_gui_testing_core::tree::Node;
use rust_gui_testing_core::{Driver, Step, Tree, Viewport};

/// The app the driver steers, lent for steps the driver does not offer. It
/// derefs to the [`Headless`]; only `set_viewport` is its own, so the driver
/// keeps the window size its tree reports in step with the app's.
pub struct HeadlessMut<'a> {
    app: &'a mut Headless,
    viewport: &'a mut Viewport,
}

impl HeadlessMut<'_> {
    /// [`Headless::set_viewport`], and the tree reports `size` from now on.
    pub fn set_viewport(&mut self, size: Size<Points>) -> Result<(), String> {
        self.app.set_viewport(size)?;
        *self.viewport = viewport_of(size);
        Ok(())
    }
}

impl Deref for HeadlessMut<'_> {
    type Target = Headless;

    fn deref(&self) -> &Headless {
        self.app
    }
}

impl DerefMut for HeadlessMut<'_> {
    fn deref_mut(&mut self) -> &mut Headless {
        self.app
    }
}

fn viewport_of(size: Size<Points>) -> Viewport {
    Viewport {
        w: f64::from(size.width.0),
        h: f64::from(size.height.0),
    }
}

/// An nsh app running headless.
pub struct NshDriver {
    app: Headless,
    viewport: Viewport,
}

impl NshDriver {
    /// Starts the app and waits for its first render.
    pub fn start(config: EngineConfig) -> std::io::Result<Self> {
        let viewport = config.viewport;
        let mut app = Headless::start(config)?;
        app.first_render().map_err(std::io::Error::other)?;
        Ok(Self::from_headless(app, viewport))
    }

    /// Wraps a headless app the caller already set up: stubs, clock, dialogs.
    /// `viewport` is the size the app was started with; the tree reports it.
    pub fn from_headless(app: Headless, viewport: Size<Points>) -> Self {
        Self {
            app,
            viewport: viewport_of(viewport),
        }
    }

    /// The underlying app, for steps this driver does not offer. A
    /// `set_viewport` through it also moves the size the tree reports. The
    /// result is a [`HeadlessMut`], so bind it with `let mut app`, and pass
    /// `&mut *app` where a `&mut Headless` is wanted. Known gap: a resize the
    /// app makes itself (`sizeToContent`), or a `set_viewport` that failed
    /// after it stored the size, leaves the tree's size stale.
    pub fn headless(&mut self) -> HeadlessMut<'_> {
        HeadlessMut {
            app: &mut self.app,
            viewport: &mut self.viewport,
        }
    }

    /// Fails unless exactly one view on screen matches `selector`.
    fn one(&mut self, selector: &str) -> Result<(), String> {
        self.app.catch_up();
        match self.app.screen().count(selector)? {
            1 => Ok(()),
            0 => Err(format!("`{selector}` matches no view on screen")),
            many => Err(format!("`{selector}` matches {many} views: say which")),
        }
    }

    /// Waits for exactly one view on screen to match `selector`.
    fn wait_for(&mut self, selector: &str, timeout: Duration) -> Result<(), String> {
        // A selector that does not parse fails now, not after the timeout.
        self.app.catch_up();
        self.app.screen().count(selector)?;
        let matches = Cell::new(0);
        self.app
            .wait_until(&format!("`{selector}` showing once"), timeout, |screen| {
                matches.set(screen.count(selector).unwrap_or(0));
                matches.get() == 1
            })
            .map_err(|error| match matches.get() {
                0 | 1 => error,
                many => format!("`{selector}` matches {many} views: say which; {error}"),
            })
    }

    /// The distance for nsh's scroll: nsh scrolls along one axis, the view's
    /// own. A distance on the other axis, or none, is an error. Positive
    /// reveals what lies further down or right, as the script says.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "scroll distances are points; f64 to f32 keeps any distance a screen can hold"
    )]
    fn scroll_distance(&self, selector: &str, dx: f64, dy: f64) -> Result<Points, String> {
        let horizontal = self.scroll_axis(selector)?;
        match (horizontal, dx != 0.0, dy != 0.0) {
            (_, false, false) => Err("scroll needs a distance above zero in dx or dy".into()),
            (true, true, false) => Ok(Points(dx as f32)),
            (false, false, true) => Ok(Points(dy as f32)),
            (true, _, true) => Err(format!(
                "`{selector}` scrolls horizontally: give dx, not dy"
            )),
            (false, true, _) => Err(format!("`{selector}` scrolls vertically: give dy, not dx")),
        }
    }

    /// Whether the scroll view `selector` leads to scrolls horizontally. The
    /// view is the one named, else the nearest around it, else the first
    /// inside it, as nsh picks it.
    fn scroll_axis(&self, selector: &str) -> Result<bool, String> {
        let screen = self.app.screen();
        let id = screen.id(selector)?;
        let layout = screen.layout_nodes();
        let by_id: HashMap<NodeId, &LayoutNode> = layout.iter().map(|n| (n.id, n)).collect();
        let parent = |node: &LayoutNode| {
            by_id
                .get(&node.parent)
                .filter(|parent| parent.id != node.id)
                .copied()
        };
        let named = by_id
            .get(&id)
            .copied()
            .ok_or_else(|| format!("`{selector}` has no place in the layout"))?;
        let mut at = Some(named);
        while let Some(node) = at {
            if let Some(scroll) = &node.scroll {
                return Ok(scroll.horizontal);
            }
            at = parent(node);
        }
        let inside = |node: &LayoutNode| {
            let mut up = parent(node);
            while let Some(above) = up {
                if above.id == id {
                    return true;
                }
                up = parent(above);
            }
            false
        };
        layout
            .iter()
            .filter(|node| inside(node))
            .find_map(|node| node.scroll.as_ref().map(|scroll| scroll.horizontal))
            .ok_or_else(|| {
                format!("`{selector}` is no scroll view and has none around or inside it")
            })
    }
}

impl Driver for NshDriver {
    fn act(&mut self, step: &Step) -> Result<(), String> {
        match step {
            Step::Press(selector) => {
                self.one(selector)?;
                self.app.press(selector)
            }
            Step::Type { selector, text } => {
                self.one(selector)?;
                self.app.type_text(selector, text)
            }
            Step::Key(keys) => self.app.press_key(keys),
            Step::Scroll { selector, dx, dy } => {
                self.one(selector)?;
                let distance = self.scroll_distance(selector, *dx, *dy)?;
                self.app.scroll(selector, distance)
            }
            Step::Hover(selector) => {
                self.one(selector)?;
                self.app.hover(selector)
            }
            Step::WaitFor {
                selector,
                timeout_ms,
            } => self.wait_for(selector, Duration::from_millis(*timeout_ms)),
            Step::Tree(_) | Step::Png(_) => Err("tree and png steps belong to the run loop".into()),
        }
    }

    fn tree(&mut self, name: &str) -> Result<Tree, String> {
        // Apply what the app sent, then take its errors: a tree after a failure is no result.
        self.app.catch_up();
        self.app.wait(Duration::ZERO)?;
        let nodes = build_nodes(self.app.screen())?;
        Ok(Tree::new("nsh", name, self.viewport, nodes))
    }

    fn png(&mut self) -> Result<Option<Vec<u8>>, String> {
        Ok(None)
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
    // The selectors (and so the steps) see the views the screen shows. A view
    // layout placed but the screen does not show is clipped away or invisible.
    let shown = screen.count(&selector)? == 1;
    let access = if shown {
        screen.accessibility(Some(&selector))?
    } else {
        None
    };
    let input = if shown && matches!(layout.kind, ViewKind::Input) {
        screen.input_text(&selector)?.map(str::to_owned)
    } else {
        None
    };
    let value = input.or_else(|| access.as_ref().and_then(|a| a.value.clone()));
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
        hidden: layout.hidden || !shown,
        disabled: access.as_ref().is_some_and(|a| a.disabled),
        selected: access.as_ref().is_some_and(|a| a.selected),
        deferred: false,
        children: Vec::new(),
    })
}
