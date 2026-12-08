//! The GPUI driver: runs the app's window on the headless test platform and
//! maps each script step to a platform event or a wait.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyWindowHandle, App, AssetSource, Bounds, Entity, HeadlessAppContext, InputEvent, Keystroke,
    Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render,
    ScrollDelta, ScrollWheelEvent, Size, Window, point, px,
};
use rust_gui_testing_core::tree::Node;
use rust_gui_testing_core::{Driver, Step, Tree};

use crate::probe::{ProbeNode, begin_frame, end_frame};
use crate::select::resolve;

/// Clock step of `wait_for`, in milliseconds.
const TICK_MS: u64 = 16;

/// A GPUI window running headless.
pub struct GpuiDriver {
    cx: HeadlessAppContext,
    window: AnyWindowHandle,
    nodes: Vec<ProbeNode>,
}

impl GpuiDriver {
    /// Opens a window of `size`. `setup` runs first (fonts, theme, globals);
    /// `build_root` builds the window's root view.
    pub fn open<V: Render + 'static>(
        size: Size<Pixels>,
        assets: Arc<dyn AssetSource>,
        setup: impl FnOnce(&mut App),
        build_root: impl FnOnce(&mut Window, &mut App) -> Entity<V>,
    ) -> anyhow::Result<Self> {
        let mut cx = headless_context(assets)?;
        cx.update(setup);
        let window: AnyWindowHandle = cx.open_window(size, build_root)?.into();
        Self::from_context(cx, window).map_err(anyhow::Error::msg)
    }

    /// Wraps a context and a window the caller already opened, for apps that
    /// build their own window (fixtures, font registration).
    pub fn from_context(cx: HeadlessAppContext, window: AnyWindowHandle) -> Result<Self, String> {
        let mut driver = Self {
            cx,
            window,
            nodes: Vec::new(),
        };
        driver.frame()?;
        Ok(driver)
    }

    /// The context, for fixtures and entity updates the steps do not cover.
    pub fn cx(&mut self) -> &mut HeadlessAppContext {
        &mut self.cx
    }

    /// Redraws until two frames give the same probes, then keeps them.
    pub fn frame(&mut self) -> Result<(), String> {
        let mut current: Vec<ProbeNode> = Vec::new();
        for _ in 0..3 {
            self.cx.run_until_parked();
            begin_frame();
            self.cx
                .update_window(self.window, |_, window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
                })
                .map_err(|e| e.to_string())?;
            let next = end_frame();
            let stable = next == current;
            current = next;
            if stable {
                break;
            }
        }
        self.nodes = current;
        Ok(())
    }

    /// The probes of the last frame, in paint order.
    pub fn probes(&self) -> &[ProbeNode] {
        &self.nodes
    }

    fn center(&self, selector: &str) -> Result<Point<Pixels>, String> {
        Ok(resolve(selector, &self.nodes)?.bounds.center())
    }

    fn click(&mut self, at: Point<Pixels>) -> Result<(), String> {
        self.cx
            .update_window(self.window, |_, window, cx| {
                let _ = window.dispatch_event(hover_event(at), cx);
                let _ = window.dispatch_event(
                    MouseDownEvent {
                        position: at,
                        button: MouseButton::Left,
                        modifiers: Modifiers::default(),
                        click_count: 1,
                        first_mouse: false,
                    }
                    .to_platform_input(),
                    cx,
                );
                let _ = window.dispatch_event(
                    MouseUpEvent {
                        position: at,
                        button: MouseButton::Left,
                        modifiers: Modifiers::default(),
                        click_count: 1,
                    }
                    .to_platform_input(),
                    cx,
                );
            })
            .map_err(|e| e.to_string())?;
        self.frame()
    }

    fn keys(&mut self, keystrokes: Vec<Keystroke>) -> Result<(), String> {
        self.cx
            .update_window(self.window, |_, window, cx| {
                for keystroke in keystrokes {
                    let _ = window.dispatch_keystroke(keystroke, cx);
                }
            })
            .map_err(|e| e.to_string())?;
        self.frame()
    }

    #[allow(
        clippy::cast_possible_truncation,
        reason = "scroll distances are points; f64 to f32 keeps any distance a window can hold"
    )]
    fn scroll(&mut self, selector: &str, dx: f64, dy: f64) -> Result<(), String> {
        let at = self.center(selector)?;
        let delta = point(px(dx as f32), px(dy as f32));
        self.cx
            .update_window(self.window, |_, window, cx| {
                let _ = window.dispatch_event(
                    ScrollWheelEvent {
                        position: at,
                        delta: ScrollDelta::Pixels(delta),
                        ..Default::default()
                    }
                    .to_platform_input(),
                    cx,
                );
            })
            .map_err(|e| e.to_string())?;
        self.frame()
    }

    fn wait_for(&mut self, selector: &str, timeout_ms: u64) -> Result<(), String> {
        let ticks = timeout_ms / TICK_MS + 1;
        let mut last = String::new();
        for _ in 0..ticks {
            match resolve(selector, &self.nodes) {
                Ok(_) => return Ok(()),
                Err(error) => last = error,
            }
            self.cx.advance_clock(Duration::from_millis(TICK_MS));
            self.frame()?;
        }
        Err(format!("timed out after {timeout_ms} ms: {last}"))
    }
}

fn hover_event(at: Point<Pixels>) -> gpui::PlatformInput {
    MouseMoveEvent {
        position: at,
        pressed_button: None,
        modifiers: Modifiers::default(),
    }
    .to_platform_input()
}

impl Driver for GpuiDriver {
    fn act(&mut self, step: &Step) -> Result<(), String> {
        match step {
            Step::Press(selector) => {
                let at = self.center(selector)?;
                self.click(at)
            }
            Step::Hover(selector) => {
                let at = self.center(selector)?;
                self.cx
                    .update_window(self.window, |_, window, cx| {
                        let _ = window.dispatch_event(hover_event(at), cx);
                    })
                    .map_err(|e| e.to_string())?;
                self.frame()
            }
            Step::Type { selector, text } => {
                let at = self.center(selector)?;
                self.click(at)?;
                let keystrokes = text
                    .chars()
                    .map(|c| Keystroke::parse(&c.to_string()).map_err(|e| e.to_string()))
                    .collect::<Result<Vec<_>, _>>()?;
                self.keys(keystrokes)
            }
            Step::Key(keys) => {
                let keystroke = Keystroke::parse(keys).map_err(|e| e.to_string())?;
                self.keys(vec![keystroke])
            }
            Step::Scroll { selector, dx, dy } => self.scroll(selector, *dx, *dy),
            Step::WaitFor {
                selector,
                timeout_ms,
            } => self.wait_for(selector, *timeout_ms),
            Step::Tree(_) | Step::Png(_) => Err("tree and png steps belong to the run loop".into()),
        }
    }

    fn tree(&mut self, name: &str) -> Result<Tree, String> {
        Ok(Tree::new("gpui", name, nest(&self.nodes)))
    }

    fn png(&mut self) -> Result<Option<Vec<u8>>, String> {
        let image = self
            .cx
            .capture_screenshot(self.window)
            .map_err(|e| e.to_string())?;
        let mut cursor = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut cursor, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        Ok(Some(cursor.into_inner()))
    }
}

/// Nests the flat probe list by parent index, keeping paint order.
fn nest(nodes: &[ProbeNode]) -> Vec<Node> {
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    let mut roots = Vec::new();
    for (index, node) in nodes.iter().enumerate() {
        match node.parent {
            Some(parent) => children[parent].push(index),
            None => roots.push(index),
        }
    }
    roots
        .into_iter()
        .map(|index| build(index, nodes, &children))
        .collect()
}

fn build(index: usize, nodes: &[ProbeNode], children: &[Vec<usize>]) -> Node {
    let probe = &nodes[index];
    let bounds: &Bounds<Pixels> = &probe.bounds;
    Node {
        id: probe.id.clone(),
        kind: "probe".into(),
        test_id: Some(probe.id.clone()),
        role: probe.role.clone(),
        label: probe.label.clone(),
        name: None,
        text: probe.text.clone(),
        value: None,
        frame: Some([
            f64::from(f32::from(bounds.origin.x)),
            f64::from(f32::from(bounds.origin.y)),
            f64::from(f32::from(bounds.size.width)),
            f64::from(f32::from(bounds.size.height)),
        ]),
        hidden: false,
        disabled: probe.disabled,
        selected: false,
        deferred: probe.deferred,
        children: children[index]
            .iter()
            .map(|child| build(*child, nodes, children))
            .collect(),
    }
}

/// The headless context: GPUI's text shaping on macOS and the headless Metal renderer.
#[cfg(target_os = "macos")]
fn headless_context(assets: Arc<dyn AssetSource>) -> anyhow::Result<HeadlessAppContext> {
    Ok(HeadlessAppContext::with_platform(
        Arc::new(gpui_apple::AppleTextSystem::new()),
        assets,
        gpui_platform::current_headless_renderer,
    ))
}

#[cfg(not(target_os = "macos"))]
fn headless_context(_assets: Arc<dyn AssetSource>) -> anyhow::Result<HeadlessAppContext> {
    Err(anyhow::anyhow!("the GPUI driver runs on macOS only"))
}
