//! The GPUI driver: runs the app's window on the headless test platform and
//! maps each script step to a platform event or a wait.
//!
//! A step acts on one probe. The probe must be on screen (some of it visible
//! after its parents' clips), a press or a type needs it enabled, and GPUI's
//! own hit test must say the click at the center of its visible part reaches
//! it, not an element that blocks the mouse in front of it. A step that
//! cannot meet this fails with the reason and sends nothing. A press proves
//! delivery to the probe, not an effect: a script waits for the result.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyWindowHandle, App, AssetSource, Bounds, Entity, HeadlessAppContext, Hitbox, InputEvent,
    KeyUpEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    OperatingSystem, Pixels, Point, Render, ScrollDelta, ScrollEvent, Size, Window, point, px,
};
use rust_gui_testing_core::tree::Node;
use rust_gui_testing_core::{Driver, Step, Tree, Viewport};

use crate::probe::{ProbeNode, begin_frame, end_frame};
use crate::select::resolve;

/// Clock step of `wait_for`, in milliseconds.
const TICK_MS: u64 = 16;

/// The OS a `secondary-` key resolves against: the host the driver runs on.
const fn host_os() -> OperatingSystem {
    if cfg!(target_os = "macos") {
        OperatingSystem::Mac
    } else if cfg!(target_os = "windows") {
        OperatingSystem::Windows
    } else {
        OperatingSystem::Linux
    }
}

/// A GPUI window running headless.
pub struct GpuiDriver {
    cx: HeadlessAppContext,
    window: AnyWindowHandle,
    nodes: Vec<ProbeNode>,
    viewport: Size<Pixels>,
}

/// What a step needs of the probe besides being on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Need {
    /// A press or a type: a disabled probe takes none.
    Enabled,
    /// A hover or a scroll.
    Any,
}

/// Where a step lands: the probe it named, the center of its visible part and
/// the hit area to ask GPUI about.
struct Aim {
    index: usize,
    at: Point<Pixels>,
    hit: Hitbox,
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
            viewport: Size::default(),
        };
        driver.frame()?;
        Ok(driver)
    }

    /// The window the driver steers.
    pub fn window(&self) -> AnyWindowHandle {
        self.window
    }

    /// The context, for fixtures and entity updates the steps do not cover.
    /// Call `frame` after an update; `tree`, `png` and `wait_for` do it themselves.
    pub fn cx(&mut self) -> &mut HeadlessAppContext {
        &mut self.cx
    }

    /// Redraws until two frames give the same probes, then keeps them. The
    /// recording ends even when a draw fails.
    pub fn frame(&mut self) -> Result<(), String> {
        let mut current: Vec<ProbeNode> = Vec::new();
        for _ in 0..3 {
            self.cx.run_until_parked();
            begin_frame();
            let drawn = self.cx.update_window(self.window, |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
                window.viewport_size()
            });
            let next = end_frame();
            self.viewport = drawn.map_err(|e| e.to_string())?;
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

    /// The probe `selector` names, on screen, with where to aim at it.
    fn aim(&self, selector: &str, need: Need) -> Result<Aim, String> {
        Self::aim_in(&self.nodes, selector, need)
    }

    /// `aim` over the probes of one frame: the same selection and the same
    /// checks for the frame before a step and the frame after the pointer moved.
    fn aim_in(nodes: &[ProbeNode], selector: &str, need: Need) -> Result<Aim, String> {
        let index = resolve(selector, nodes)?;
        let node = &nodes[index];
        if need == Need::Enabled && node.disabled {
            return Err(format!("`{selector}` is disabled"));
        }
        if node.hidden() {
            return Err(format!(
                "`{selector}` is hidden: its parents show nothing of it (scroll it into view)"
            ));
        }
        let hit = node
            .hit
            .as_ref()
            .map(|hit| hit.0.clone())
            .ok_or_else(|| format!("`{selector}` left no hit area in the last frame"))?;
        Ok(Aim {
            index,
            at: node.visible.center(),
            hit,
        })
    }

    /// Runs `act` in the window when a click at the aim reaches the probe.
    fn dispatch<R>(
        &mut self,
        aim: &Aim,
        selector: &str,
        act: impl FnOnce(&mut Window, &mut App) -> R,
    ) -> Result<R, String> {
        self.cx
            .update_window(self.window, |_, window, cx| {
                if aim.hit.is_hovered_at(aim.at, window) {
                    Ok(act(window, cx))
                } else {
                    Err(format!(
                        "`{selector}` is covered at {}, {} by an element in front of it",
                        f32::from(aim.at.x),
                        f32::from(aim.at.y)
                    ))
                }
            })
            .map_err(|e| e.to_string())?
    }

    /// Clicks at the aim. The pointer moves there first and the window is
    /// drawn again the way every step draws it (`frame`), as a real pointer
    /// does: a hover can change the layout. The step's own selector must name
    /// the same probe id again on the new frame, one that shows and is enabled,
    /// and GPUI's hit test of that frame must say a click at the aim reaches it;
    /// only then the press goes out. So a click never lands on an element that
    /// took its place, and a second probe that shares the id does not decide
    /// which one is pressed. The step proves delivery, not an effect: a script
    /// waits for the visible result with `wait_for`. An interactive element that appears in front of the
    /// target on hover goes unseen: GPUI has no topmost-hitbox query.
    fn click(&mut self, aim: &Aim, selector: &str) -> Result<(), String> {
        let at = aim.at;
        let id = self.nodes[aim.index].id.clone();
        let moved = |why: String| {
            format!(
                "`{selector}` no longer takes a click at {}, {} once the pointer is over it: {why}",
                f32::from(at.x),
                f32::from(at.y)
            )
        };
        self.dispatch(aim, selector, |window, cx| {
            let _ = window.dispatch_event(hover_event(at), cx);
        })?;
        // The hover may have changed the window even when the press does not go.
        self.frame()?;
        let now = Self::aim_in(&self.nodes, selector, Need::Enabled).map_err(moved)?;
        if self.nodes[now.index].id != id {
            return Err(moved(format!(
                "`{selector}` now names the probe `{}`",
                self.nodes[now.index].id
            )));
        }
        let aim = Aim { at, ..now };
        self.dispatch(&aim, selector, |window, cx| {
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
        .map_err(moved)?;
        self.frame()
    }

    fn hover(&mut self, selector: &str) -> Result<(), String> {
        let aim = self.aim(selector, Need::Any)?;
        let at = aim.at;
        self.dispatch(&aim, selector, |window, cx| {
            let _ = window.dispatch_event(hover_event(at), cx);
        })?;
        self.frame()
    }

    /// Presses a key and lets it go, as a keyboard does. The result is
    /// whether the key was handled (a listener stopped it, or the focused
    /// text input took the character).
    fn stroke(window: &mut Window, cx: &mut App, keystroke: &Keystroke) -> bool {
        let handled = window.dispatch_keystroke(keystroke.clone(), cx);
        let _ = window.dispatch_event(
            KeyUpEvent {
                keystroke: keystroke.clone(),
            }
            .to_platform_input(),
            cx,
        );
        handled
    }

    fn keys(&mut self, keystrokes: &[Keystroke]) -> Result<(), String> {
        self.cx
            .update_window(self.window, |_, window, cx| {
                for keystroke in keystrokes {
                    Self::stroke(window, cx, keystroke);
                }
            })
            .map_err(|e| e.to_string())?;
        self.frame()
    }

    /// Types into a textbox: clicks it, sends each character and fails unless
    /// every character was handled, the probe's value changed and no other
    /// textbox probe's value did (the click may have left the focus elsewhere).
    /// The values are compared from after the click, so a click that changes
    /// the target itself does not count as typing. Only probes with role
    /// `textbox` are fields: a derived value (a counter, a preview) may change
    /// with a correct write. A write to a field with no probe goes unseen.
    fn type_text(&mut self, selector: &str, text: &str) -> Result<(), String> {
        let aim = self.aim(selector, Need::Enabled)?;
        let node = &self.nodes[aim.index];
        if node.role.as_deref() != Some("textbox") {
            return Err(format!(
                "`{selector}` has role {:?}: `type` needs a probe with role \"textbox\"",
                node.role.as_deref().unwrap_or("none")
            ));
        }
        let id = node.id.clone();
        // A textbox that already has the focus may answer a click with nothing.
        self.click(&aim, selector)?;
        let before = self.values();
        let unhandled = self
            .cx
            .update_window(self.window, |_, window, cx| {
                text.chars()
                    .find(|c| !Self::stroke(window, cx, &char_keystroke(*c)))
            })
            .map_err(|e| e.to_string())?;
        self.frame()?;
        let after = self.values();
        let elsewhere: Vec<&str> = after
            .iter()
            .filter(|(other, value)| {
                *other != id && before.iter().any(|(was, old)| was == other && old != value)
            })
            .map(|(other, _)| other.as_str())
            .collect();
        if !elsewhere.is_empty() {
            return Err(format!(
                "typing into `{selector}` changed {} instead: the click left the focus elsewhere",
                elsewhere.join(", ")
            ));
        }
        if let Some(c) = unhandled {
            return Err(format!(
                "nothing handled the character {c:?} typed into `{selector}`"
            ));
        }
        let value_of = |values: &[(String, Option<String>)]| {
            values
                .iter()
                .find(|(other, _)| *other == id)
                .map(|(_, value)| value.clone())
        };
        let Some(now) = value_of(&after) else {
            return Err(format!("`{selector}` is gone after typing"));
        };
        if value_of(&before) == Some(now.clone()) {
            return Err(format!(
                "typing into `{selector}` left its value at {:?}",
                now.as_deref().unwrap_or("")
            ));
        }
        Ok(())
    }

    /// The id and value of every textbox probe that has a value.
    fn values(&self) -> Vec<(String, Option<String>)> {
        self.nodes
            .iter()
            .filter(|node| node.role.as_deref() == Some("textbox") && node.value.is_some())
            .map(|node| (node.id.clone(), node.value.clone()))
            .collect()
    }

    /// Scrolls the probe's content: `dy > 0` reveals what lies further down,
    /// `dx > 0` what lies further right. GPUI's wheel delta moves the content,
    /// so it carries the opposite sign. The probe must declare its axes
    /// (`scroll_x`, `scroll_y`): GPUI turns a wheel turn on the axis a
    /// container lacks into a turn on the axis it has, so only the probe
    /// knows what a step must refuse. A probe that reads its scroll offset
    /// (`scroll_offset`) is judged by that offset. Otherwise the step judges
    /// by the probes inside the target, so it needs one. Each axis asked for
    /// must have moved.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "scroll distances are points; f64 to f32 keeps any distance a window can hold"
    )]
    fn scroll(&mut self, selector: &str, dx: f64, dy: f64) -> Result<(), String> {
        if dx == 0.0 && dy == 0.0 {
            return Err("scroll needs a distance above zero in dx or dy".into());
        }
        let aim = self.aim(selector, Need::Any)?;
        let node = &self.nodes[aim.index];
        if !node.scroll_x && !node.scroll_y {
            return Err(format!(
                "`{selector}` is not marked scrollable: its probe needs scroll_x() or scroll_y()"
            ));
        }
        for (axis, asked, declared) in [("dx", dx, node.scroll_x), ("dy", dy, node.scroll_y)] {
            if asked != 0.0 && !declared {
                return Err(format!(
                    "`{selector}` cannot scroll for {axis}: its probe declares no such axis"
                ));
            }
        }
        let id = node.id.clone();
        let was = node.scroll_offset;
        let before = match was {
            Some(_) => Vec::new(),
            None => self.inside(aim.index),
        };
        if was.is_none() && before.is_empty() {
            return Err(format!(
                "`{selector}` has no probed child and reads no scroll offset, so a scroll could not be checked: its probe needs scroll_offset(..)"
            ));
        }
        let wheel = point(px(-dx as f32), px(-dy as f32));
        self.dispatch(&aim, selector, |window, cx| {
            let _ = window.dispatch_event(
                ScrollEvent {
                    position: aim.at,
                    delta: ScrollDelta::Pixels(wheel),
                    ..Default::default()
                }
                .to_platform_input(),
                cx,
            );
        })?;
        self.frame()?;
        let index = self
            .nodes
            .iter()
            .position(|n| n.id == id)
            .ok_or_else(|| format!("`{selector}` is gone after the scroll"))?;
        let moved = match was {
            Some(start) => {
                let now = self.nodes[index].scroll_offset.ok_or_else(|| {
                    format!("`{selector}` lost its scroll offset after the scroll")
                })?;
                Moved {
                    x: now.x != start.x,
                    y: now.y != start.y,
                }
            }
            None => moved(&before, &self.inside(index), (dx != 0.0, dy != 0.0)).ok_or_else(|| {
                format!(
                    "`{selector}` replaced all its probed children, so the step cannot tell which of dx and dy moved: scroll one axis per step, or read the offset with scroll_offset(..)"
                )
            })?,
        };
        for (axis, asked, did) in [("dx", dx, moved.x), ("dy", dy, moved.y)] {
            if asked != 0.0 && !did {
                return Err(format!(
                    "`{selector}` did not scroll for {axis} {asked}: it cannot scroll that way or is at its end"
                ));
            }
        }
        Ok(())
    }

    /// Id and origin of every probe inside the probe at `root`.
    fn inside(&self, root: usize) -> Vec<(String, Point<Pixels>)> {
        let within = |mut index: usize| {
            while let Some(parent) = self.nodes[index].parent {
                if parent == root {
                    return true;
                }
                index = parent;
            }
            false
        };
        self.nodes
            .iter()
            .enumerate()
            .filter(|(index, _)| within(*index))
            .map(|(_, node)| (node.id.clone(), node.bounds.origin))
            .collect()
    }

    /// Whether `selector` names one probe that shows now.
    fn shows(&self, selector: &str) -> Result<(), String> {
        let node = &self.nodes[resolve(selector, &self.nodes)?];
        if node.hidden() {
            return Err(format!(
                "`{selector}` is hidden: its parents show nothing of it"
            ));
        }
        Ok(())
    }

    /// Waits on the app's clock for `selector` to show. It looks at once, then
    /// after each clock step, the last one landing on the deadline: a result
    /// that arrives by the limit is seen. A limit of 0 looks once.
    fn wait_for(&mut self, selector: &str, timeout_ms: u64) -> Result<(), String> {
        let mut elapsed = 0;
        loop {
            self.frame()?;
            let Err(last) = self.shows(selector) else {
                return Ok(());
            };
            if elapsed >= timeout_ms {
                return Err(format!("timed out after {timeout_ms} ms: {last}"));
            }
            let step = TICK_MS.min(timeout_ms - elapsed);
            self.cx.advance_clock(Duration::from_millis(step));
            elapsed += step;
        }
    }
}

/// The axes on which a probe inside the target moved.
struct Moved {
    x: bool,
    y: bool,
}

/// Compares the probes inside a target before and after a scroll. When none
/// of them survived, the content was replaced: that is a move on the one axis
/// the step asked for, and unjudgeable when it asked for both (`None`).
fn moved(
    before: &[(String, Point<Pixels>)],
    after: &[(String, Point<Pixels>)],
    asked: (bool, bool),
) -> Option<Moved> {
    let mut moved = Moved { x: false, y: false };
    let mut kept = 0;
    for (id, was) in before {
        if let Some((_, now)) = after.iter().find(|(other, _)| other == id) {
            kept += 1;
            moved.x |= now.x != was.x;
            moved.y |= now.y != was.y;
        }
    }
    if kept == 0 {
        if asked.0 && asked.1 {
            return None;
        }
        moved = Moved {
            x: asked.0,
            y: asked.1,
        };
    }
    Some(moved)
}

fn hover_event(at: Point<Pixels>) -> gpui::PlatformInput {
    MouseMoveEvent {
        position: at,
        pressed_button: None,
        modifiers: Modifiers::default(),
    }
    .to_platform_input()
}

/// The key press that types `c`.
fn char_keystroke(c: char) -> Keystroke {
    let mut modifiers = Modifiers::default();
    let key = match c {
        ' ' => "space".to_owned(),
        '\n' => "enter".to_owned(),
        '\t' => "tab".to_owned(),
        upper if upper.is_uppercase() => {
            modifiers.shift = true;
            upper.to_lowercase().to_string()
        }
        other => other.to_string(),
    };
    Keystroke {
        modifiers,
        key,
        key_char: Some(c.to_string()),
    }
}

impl Driver for GpuiDriver {
    fn act(&mut self, step: &Step) -> Result<(), String> {
        match step {
            Step::Press(selector) => {
                let aim = self.aim(selector, Need::Enabled)?;
                self.click(&aim, selector)
            }
            Step::Hover(selector) => self.hover(selector),
            Step::Type { selector, text } => self.type_text(selector, text),
            Step::Key(keys) => {
                let keystroke =
                    Keystroke::parse_with_os(keys, host_os()).map_err(|e| e.to_string())?;
                self.keys(&[keystroke])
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
        self.frame()?;
        let viewport = Viewport {
            w: f64::from(f32::from(self.viewport.width)),
            h: f64::from(f32::from(self.viewport.height)),
        };
        Ok(Tree::new("gpui", name, viewport, nest(&self.nodes)))
    }

    fn png(&mut self) -> Result<Option<Vec<u8>>, String> {
        self.frame()?;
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
    let visible: &Bounds<Pixels> = &probe.visible;
    Node {
        id: probe.id.clone(),
        kind: "probe".into(),
        test_id: Some(probe.id.clone()),
        role: probe.role.clone(),
        label: probe.label.clone(),
        name: None,
        text: probe.text.clone(),
        value: probe.value.clone(),
        frame: Some([
            f64::from(f32::from(visible.origin.x)),
            f64::from(f32::from(visible.origin.y)),
            f64::from(f32::from(visible.size.width)),
            f64::from(f32::from(visible.size.height)),
        ]),
        hidden: probe.hidden(),
        disabled: probe.disabled,
        selected: false,
        deferred: false,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn at(id: &str, x: f32, y: f32) -> (String, Point<Pixels>) {
        (id.to_owned(), point(px(x), px(y)))
    }

    #[test]
    fn replaced_content_counts_for_the_one_axis_asked() {
        let before = [at("a", 0.0, 0.0)];
        let after = [at("b", 0.0, 0.0)];
        let y = moved(&before, &after, (false, true)).expect("one axis is judgeable");
        assert!(!y.x && y.y, "only dy was asked");
        let x = moved(&before, &after, (true, false)).expect("one axis is judgeable");
        assert!(x.x && !x.y, "only dx was asked");
    }

    #[test]
    fn replaced_content_cannot_say_which_of_two_axes_moved() {
        let before = [at("a", 0.0, 0.0)];
        let after = [at("b", 0.0, 0.0)];
        assert!(moved(&before, &after, (true, true)).is_none());
    }

    #[test]
    fn kept_probes_are_judged_by_axis() {
        let before = [at("a", 0.0, 0.0), at("b", 0.0, 20.0)];
        let after = [at("a", 0.0, -40.0), at("b", 0.0, -20.0)];
        let both = moved(&before, &after, (true, true)).expect("probes survived");
        assert!(!both.x && both.y, "only y moved");
    }
}
