//! The probe: an element wrapper that records its id, bounds and parent in every frame.

use std::cell::{Cell, RefCell};

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, Pixels, SharedString, Window,
};

/// One probe of the last frame. `parent` indexes the same list.
#[derive(Debug, Clone, PartialEq)]
pub struct ProbeNode {
    pub id: String,
    pub parent: Option<usize>,
    pub bounds: Bounds<Pixels>,
    pub text: Option<String>,
    pub label: Option<String>,
    pub role: Option<String>,
    pub disabled: bool,
    /// Painted with no probe around it, after the first top-level probe.
    pub deferred: bool,
}

thread_local! {
    static RECORDING: Cell<bool> = const { Cell::new(false) };
    static FRAME: RefCell<Vec<ProbeNode>> = const { RefCell::new(Vec::new()) };
    static OPEN: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

/// Starts recording the probes of the next paint. Only the driver calls it.
#[cfg(feature = "driver")]
pub(crate) fn begin_frame() {
    FRAME.with(|frame| frame.borrow_mut().clear());
    OPEN.with(|open| open.borrow_mut().clear());
    RECORDING.with(|recording| recording.set(true));
}

/// Stops recording and returns the probes of the paint.
#[cfg(feature = "driver")]
pub(crate) fn end_frame() -> Vec<ProbeNode> {
    RECORDING.with(|recording| recording.set(false));
    OPEN.with(|open| open.borrow_mut().clear());
    FRAME.with(|frame| std::mem::take(&mut *frame.borrow_mut()))
}

fn recording() -> bool {
    RECORDING.with(Cell::get)
}

/// An element with a probe tag. Build it with `ProbeExt::probe`.
pub struct Probe {
    id: SharedString,
    text: Option<SharedString>,
    label: Option<SharedString>,
    role: Option<SharedString>,
    disabled: bool,
    child: AnyElement,
}

/// Adds `.probe(id)` to every element.
pub trait ProbeExt: IntoElement + Sized {
    /// Tags the element with `id`. Ids are the app's own names, unique per window.
    fn probe(self, id: impl Into<SharedString>) -> Probe {
        Probe {
            id: id.into(),
            text: None,
            label: None,
            role: None,
            disabled: false,
            child: self.into_any_element(),
        }
    }
}

impl<T: IntoElement> ProbeExt for T {}

impl Probe {
    /// The text the agent reads for this element.
    pub fn text(mut self, text: impl Into<SharedString>) -> Self {
        self.text = Some(text.into());
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// A role name such as `button`. It is recorded in the tree only.
    pub fn role(mut self, role: impl Into<SharedString>) -> Self {
        self.role = Some(role.into());
        self
    }

    /// Marks the element disabled: it takes no presses.
    pub fn disabled(mut self) -> Self {
        self.disabled = true;
        self
    }
}

impl IntoElement for Probe {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Probe {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if !recording() {
            self.child.prepaint(window, cx);
            return;
        }
        let parent = OPEN.with(|open| open.borrow().last().copied());
        let index = FRAME.with(|frame| {
            let mut frame = frame.borrow_mut();
            let deferred = parent.is_none() && !frame.is_empty();
            frame.push(ProbeNode {
                id: self.id.to_string(),
                parent,
                bounds,
                text: self.text.as_ref().map(ToString::to_string),
                label: self.label.as_ref().map(ToString::to_string),
                role: self.role.as_ref().map(ToString::to_string),
                disabled: self.disabled,
                deferred,
            });
            frame.len() - 1
        });
        OPEN.with(|open| open.borrow_mut().push(index));
        self.child.prepaint(window, cx);
        OPEN.with(|open| {
            open.borrow_mut().pop();
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}
