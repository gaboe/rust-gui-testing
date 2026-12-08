//! The probe: a tag an app puts on an element so an agent can find it.
//!
//! With the `driver` feature off (app builds) a probe is the element itself:
//! `Probe<E>` turns into `E::Element` and every setter does nothing, so a
//! shipped app pays nothing. With it on (tests, the headless driver) a probe
//! records its id, bounds, visible area and parent in each frame the driver
//! draws, and does nothing in any other frame.

use gpui::{IntoElement, SharedString};

/// A string a probe records: a literal, a string that exists already, or a
/// closure that builds it. A closure runs only while a frame records, so an
/// id such as `format!("row-{pid}")` costs nothing in any other frame.
pub trait Lazy {
    fn build(self) -> SharedString;
}

impl Lazy for &'static str {
    fn build(self) -> SharedString {
        SharedString::from(self)
    }
}

impl Lazy for String {
    fn build(self) -> SharedString {
        SharedString::from(self)
    }
}

impl Lazy for SharedString {
    fn build(self) -> SharedString {
        self
    }
}

impl<F: FnOnce() -> String> Lazy for F {
    fn build(self) -> SharedString {
        SharedString::from(self())
    }
}

/// Adds `.probe(id)` to every element.
pub trait ProbeExt: IntoElement + Sized {
    /// Tags the element with `id`. Ids are the app's own names, unique per window.
    fn probe(self, id: impl Lazy) -> Probe<Self> {
        Probe::new(self, id)
    }
}

impl<T: IntoElement> ProbeExt for T {}

#[cfg(not(feature = "driver"))]
pub use off::Probe;
#[cfg(feature = "driver")]
pub use on::{Probe, ProbeElement, ProbeNode};
#[cfg(feature = "driver")]
pub(crate) use on::{begin_frame, end_frame};

/// The probe of an app build: the element, unchanged.
#[cfg(not(feature = "driver"))]
mod off {
    use gpui::{IntoElement, Pixels, Point};

    use super::Lazy;

    /// An element with a probe tag. Build it with `ProbeExt::probe`.
    pub struct Probe<E>(E);

    impl<E: IntoElement> Probe<E> {
        pub(super) fn new(child: E, _id: impl Lazy) -> Self {
            Self(child)
        }

        /// The text the agent reads for this element.
        #[must_use]
        pub fn text(self, _text: impl Lazy) -> Self {
            self
        }

        #[must_use]
        pub fn label(self, _label: impl Lazy) -> Self {
            self
        }

        /// A role name such as `button` or `textbox`.
        #[must_use]
        pub fn role(self, _role: impl Lazy) -> Self {
            self
        }

        /// The value of a text field: what `type` changes.
        #[must_use]
        pub fn value(self, _value: impl Lazy) -> Self {
            self
        }

        /// Marks the element disabled: presses and typing fail on it.
        #[must_use]
        pub fn disabled(self) -> Self {
            self
        }

        /// Declares that the element scrolls horizontally: `scroll` steps may use `dx`.
        #[must_use]
        pub fn scroll_x(self) -> Self {
            self
        }

        /// Declares that the element scrolls vertically: `scroll` steps may use `dy`.
        #[must_use]
        pub fn scroll_y(self) -> Self {
            self
        }

        /// Reads the element's own scroll offset, so a `scroll` step can be
        /// judged by it: the closure returns the offset of the element's scroll handle.
        /// The closure is built by the caller in every build; prefer
        /// `scroll_offset_with`, which builds nothing here.
        #[must_use]
        pub fn scroll_offset(self, _offset: impl Fn() -> Point<Pixels> + 'static) -> Self {
            self
        }

        /// `scroll_offset`, with the reader built only when a frame records:
        /// `make` runs then and returns the closure that reads the offset, so
        /// the handle it clones (a `ScrollHandle`, a `ListState`) is cloned
        /// in no other frame. This build drops `make` unevaluated.
        #[must_use]
        pub fn scroll_offset_with<R>(self, _make: impl FnOnce() -> R) -> Self
        where
            R: Fn() -> Point<Pixels> + 'static,
        {
            self
        }
    }

    impl<E: IntoElement> IntoElement for Probe<E> {
        type Element = E::Element;

        fn into_element(self) -> E::Element {
            self.0.into_element()
        }
    }
}

#[cfg(feature = "driver")]
mod on {
    use std::cell::{Cell, RefCell};

    use gpui::{
        A11ySubtreeBuilder, App, Bounds, Element, ElementId, GlobalElementId, Hitbox,
        HitboxBehavior, InspectorElementId, IntoElement, LayoutId, Pixels, Point, SharedString,
        Window, accesskit,
    };

    use super::Lazy;

    /// The hit area a probe left in a frame. Two frames compare equal whatever
    /// the hitbox ids are: only geometry decides whether a frame is stable.
    #[derive(Debug, Clone)]
    pub(crate) struct Hit(pub(crate) Hitbox);

    impl PartialEq for Hit {
        fn eq(&self, _: &Self) -> bool {
            true
        }
    }

    /// One probe of the last frame. `parent` indexes the same list.
    #[derive(Debug, Clone, PartialEq)]
    pub struct ProbeNode {
        pub id: String,
        pub parent: Option<usize>,
        /// The element's whole box, even the part its parents clip away.
        pub bounds: Bounds<Pixels>,
        /// `bounds` cut to what the element's parents show (their content masks
        /// and the window). Empty when nothing of the element is on screen.
        pub visible: Bounds<Pixels>,
        pub text: Option<String>,
        pub label: Option<String>,
        pub role: Option<String>,
        pub value: Option<String>,
        pub disabled: bool,
        /// The probe declares that the element scrolls horizontally.
        pub scroll_x: bool,
        /// The probe declares that the element scrolls vertically.
        pub scroll_y: bool,
        /// The element's scroll offset, when the probe reads it with `scroll_offset`.
        pub scroll_offset: Option<Point<Pixels>>,
        /// A hit area over `bounds`, inserted after the children's: GPUI's own
        /// hit test says whether a click at a point reaches the probe or an
        /// element that blocks the mouse in front of it.
        pub(crate) hit: Option<Hit>,
    }

    impl ProbeNode {
        /// Nothing of the element is on screen.
        pub fn hidden(&self) -> bool {
            self.visible.is_empty()
        }
    }

    thread_local! {
        static RECORDING: Cell<bool> = const { Cell::new(false) };
        static FRAME: RefCell<Vec<ProbeNode>> = const { RefCell::new(Vec::new()) };
        static OPEN: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    }

    /// Starts recording the probes of the next paint. Only the driver calls it.
    pub(crate) fn begin_frame() {
        FRAME.with(|frame| frame.borrow_mut().clear());
        OPEN.with(|open| open.borrow_mut().clear());
        RECORDING.with(|recording| recording.set(true));
    }

    /// Stops recording and returns the probes of the paint.
    pub(crate) fn end_frame() -> Vec<ProbeNode> {
        RECORDING.with(|recording| recording.set(false));
        OPEN.with(|open| open.borrow_mut().clear());
        FRAME.with(|frame| std::mem::take(&mut *frame.borrow_mut()))
    }

    fn recording() -> bool {
        RECORDING.with(Cell::get)
    }

    /// What a probe records. It exists only for an element built in a frame
    /// that records.
    struct Tag {
        id: SharedString,
        text: Option<SharedString>,
        label: Option<SharedString>,
        role: Option<SharedString>,
        value: Option<SharedString>,
        disabled: bool,
        scroll_x: bool,
        scroll_y: bool,
        offset: Option<Box<dyn Fn() -> Point<Pixels>>>,
    }

    /// An element with a probe tag. Build it with `ProbeExt::probe`.
    pub struct Probe<E> {
        child: E,
        tag: Option<Tag>,
    }

    impl<E: IntoElement> Probe<E> {
        pub(super) fn new(child: E, id: impl Lazy) -> Self {
            let tag = recording().then(|| Tag {
                id: id.build(),
                text: None,
                label: None,
                role: None,
                value: None,
                disabled: false,
                scroll_x: false,
                scroll_y: false,
                offset: None,
            });
            Self { child, tag }
        }

        /// The text the agent reads for this element.
        #[must_use]
        pub fn text(mut self, text: impl Lazy) -> Self {
            if let Some(tag) = &mut self.tag {
                tag.text = Some(text.build());
            }
            self
        }

        #[must_use]
        pub fn label(mut self, label: impl Lazy) -> Self {
            if let Some(tag) = &mut self.tag {
                tag.label = Some(label.build());
            }
            self
        }

        /// A role name such as `button` or `textbox`.
        #[must_use]
        pub fn role(mut self, role: impl Lazy) -> Self {
            if let Some(tag) = &mut self.tag {
                tag.role = Some(role.build());
            }
            self
        }

        /// The value of a text field: what `type` changes.
        #[must_use]
        pub fn value(mut self, value: impl Lazy) -> Self {
            if let Some(tag) = &mut self.tag {
                tag.value = Some(value.build());
            }
            self
        }

        /// Marks the element disabled: presses and typing fail on it.
        #[must_use]
        pub fn disabled(mut self) -> Self {
            if let Some(tag) = &mut self.tag {
                tag.disabled = true;
            }
            self
        }

        /// Declares that the element scrolls horizontally: `scroll` steps may use `dx`.
        #[must_use]
        pub fn scroll_x(mut self) -> Self {
            if let Some(tag) = &mut self.tag {
                tag.scroll_x = true;
            }
            self
        }

        /// Declares that the element scrolls vertically: `scroll` steps may use `dy`.
        #[must_use]
        pub fn scroll_y(mut self) -> Self {
            if let Some(tag) = &mut self.tag {
                tag.scroll_y = true;
            }
            self
        }

        /// Reads the element's own scroll offset in each recorded frame, so a
        /// `scroll` step can be judged by it when no probe lies inside. The
        /// closure returns the offset of the element's scroll handle.
        /// The closure is built by the caller in every frame; prefer
        /// `scroll_offset_with`, which builds it in recording frames only.
        #[must_use]
        pub fn scroll_offset(mut self, offset: impl Fn() -> Point<Pixels> + 'static) -> Self {
            if let Some(tag) = &mut self.tag {
                tag.offset = Some(Box::new(offset));
            }
            self
        }

        /// `scroll_offset`, with the reader built only when this frame
        /// records: `make` runs then and returns the closure that reads the
        /// offset, so the handle it clones (a `ScrollHandle`, a `ListState`)
        /// is cloned in no other frame.
        #[must_use]
        pub fn scroll_offset_with<R>(mut self, make: impl FnOnce() -> R) -> Self
        where
            R: Fn() -> Point<Pixels> + 'static,
        {
            if let Some(tag) = &mut self.tag {
                tag.offset = Some(Box::new(make()));
            }
            self
        }

        /// Whether this probe records. Tests use it to check an idle probe.
        pub fn is_tagged(&self) -> bool {
            self.tag.is_some()
        }
    }

    impl<E: IntoElement> IntoElement for Probe<E> {
        type Element = ProbeElement<E::Element>;

        fn into_element(self) -> Self::Element {
            ProbeElement {
                child: self.child.into_element(),
                tag: self.tag,
            }
        }
    }

    /// The element of a `Probe`: it hands every phase to the child as it is
    /// and, with a tag, records the probe in prepaint.
    pub struct ProbeElement<El> {
        child: El,
        tag: Option<Tag>,
    }

    impl<El: Element> Element for ProbeElement<El> {
        type RequestLayoutState = El::RequestLayoutState;
        type PrepaintState = El::PrepaintState;

        fn id(&self) -> Option<ElementId> {
            self.child.id()
        }

        fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
            self.child.source_location()
        }

        fn request_layout(
            &mut self,
            id: Option<&GlobalElementId>,
            inspector_id: Option<&InspectorElementId>,
            window: &mut Window,
            cx: &mut App,
        ) -> (LayoutId, Self::RequestLayoutState) {
            self.child.request_layout(id, inspector_id, window, cx)
        }

        fn prepaint(
            &mut self,
            id: Option<&GlobalElementId>,
            inspector_id: Option<&InspectorElementId>,
            bounds: Bounds<Pixels>,
            request_layout: &mut Self::RequestLayoutState,
            window: &mut Window,
            cx: &mut App,
        ) -> Self::PrepaintState {
            let Some(tag) = self.tag.as_ref().filter(|_| recording()) else {
                return self
                    .child
                    .prepaint(id, inspector_id, bounds, request_layout, window, cx);
            };
            let visible = bounds.intersect(&window.content_mask().bounds);
            let parent = OPEN.with(|open| open.borrow().last().copied());
            let index = FRAME.with(|frame| {
                let mut frame = frame.borrow_mut();
                frame.push(ProbeNode {
                    id: tag.id.to_string(),
                    parent,
                    bounds,
                    visible,
                    text: tag.text.as_ref().map(ToString::to_string),
                    label: tag.label.as_ref().map(ToString::to_string),
                    role: tag.role.as_ref().map(ToString::to_string),
                    value: tag.value.as_ref().map(ToString::to_string),
                    disabled: tag.disabled,
                    scroll_x: tag.scroll_x,
                    scroll_y: tag.scroll_y,
                    scroll_offset: None,
                    hit: None,
                });
                frame.len() - 1
            });
            OPEN.with(|open| open.borrow_mut().push(index));
            let state = self
                .child
                .prepaint(id, inspector_id, bounds, request_layout, window, cx);
            OPEN.with(|open| {
                open.borrow_mut().pop();
            });
            // Inserted after the children's hit areas, so a child that blocks
            // the mouse does not hide the probe from its own click.
            let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
            // Read after the child painted its scroll position.
            let offset = tag.offset.as_ref().map(|read| read());
            FRAME.with(|frame| {
                if let Some(node) = frame.borrow_mut().get_mut(index) {
                    node.hit = Some(Hit(hitbox));
                    node.scroll_offset = offset;
                }
            });
            state
        }

        fn paint(
            &mut self,
            id: Option<&GlobalElementId>,
            inspector_id: Option<&InspectorElementId>,
            bounds: Bounds<Pixels>,
            request_layout: &mut Self::RequestLayoutState,
            prepaint: &mut Self::PrepaintState,
            window: &mut Window,
            cx: &mut App,
        ) {
            self.child.paint(
                id,
                inspector_id,
                bounds,
                request_layout,
                prepaint,
                window,
                cx,
            );
        }

        fn a11y_role(&self) -> Option<accesskit::Role> {
            self.child.a11y_role()
        }

        fn write_a11y_info(&self, node: &mut accesskit::Node) {
            self.child.write_a11y_info(node);
        }

        fn a11y_synthetic_children(
            &mut self,
            prepaint: &mut Self::PrepaintState,
            builder: &mut A11ySubtreeBuilder,
        ) {
            self.child.a11y_synthetic_children(prepaint, builder);
        }
    }
}

#[cfg(all(test, feature = "driver"))]
mod tests {
    use std::cell::Cell;

    use gpui::{Point, div};

    use super::*;

    #[test]
    fn an_idle_probe_builds_no_strings_and_keeps_no_tag() {
        let built = Cell::new(0_u32);
        let probe = div()
            .probe(|| {
                built.set(built.get() + 1);
                "row-1".to_owned()
            })
            .text(|| {
                built.set(built.get() + 1);
                "one".to_owned()
            })
            .role(|| {
                built.set(built.get() + 1);
                "button".to_owned()
            })
            .disabled();
        assert!(!probe.is_tagged(), "no frame records here");
        assert_eq!(built.get(), 0, "no closure ran");
    }

    #[test]
    fn an_idle_probe_does_not_build_its_scroll_offset_reader() {
        let built = Cell::new(0_u32);
        let probe = div().probe("list").scroll_offset_with(|| {
            built.set(built.get() + 1);
            || Point::default()
        });
        assert!(!probe.is_tagged(), "no frame records here");
        assert_eq!(built.get(), 0, "the reader was not built");
    }

    #[test]
    fn a_recording_probe_builds_its_scroll_offset_reader_once() {
        let built = Cell::new(0_u32);
        begin_frame();
        let probe = div().probe("list").scroll_offset_with(|| {
            built.set(built.get() + 1);
            || Point::default()
        });
        let tagged = probe.is_tagged();
        end_frame();
        assert!(tagged);
        assert_eq!(built.get(), 1, "the reader was built for the recording");
    }

    #[test]
    fn a_recording_probe_builds_its_strings_once() {
        let built = Cell::new(0_u32);
        begin_frame();
        let probe = div()
            .probe(|| {
                built.set(built.get() + 1);
                "row-1".to_owned()
            })
            .text("one");
        let tagged = probe.is_tagged();
        end_frame();
        assert!(tagged);
        assert_eq!(built.get(), 1);
    }
}

/// The app build: a probe is the element itself.
#[cfg(all(test, not(feature = "driver")))]
mod app_build_tests {
    use std::any::TypeId;

    use gpui::{Div, InteractiveElement, IntoElement, Stateful, div};

    use super::*;

    fn element_type<E: IntoElement>(_: &E) -> TypeId
    where
        E::Element: 'static,
    {
        TypeId::of::<E::Element>()
    }

    #[test]
    fn a_probe_turns_into_the_element_it_wraps() {
        let plain: Stateful<Div> = div().id("x");
        let probed = div().id("x").probe("x").text("t").role("button").disabled();
        assert_eq!(
            element_type(&plain),
            element_type(&probed),
            "same element type: no wrapper element in an app build"
        );
    }

    #[test]
    fn a_probe_runs_no_closure() {
        let probe = div().probe(unreachable_id).text(unreachable_id);
        let _ = probe.into_element();
    }

    fn unreachable_id() -> String {
        std::process::abort()
    }
}

#[cfg(all(test, not(feature = "driver")))]
mod off_tests {
    use std::cell::Cell;

    use gpui::{Point, div};

    use super::*;

    #[test]
    fn an_app_build_drops_the_scroll_offset_reader_unbuilt() {
        let built = Cell::new(0_u32);
        let _probe = div().probe("list").scroll_offset_with(|| {
            built.set(built.get() + 1);
            || Point::default()
        });
        assert_eq!(built.get(), 0, "the reader was not built");
    }
}
