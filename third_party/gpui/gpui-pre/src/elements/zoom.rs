// Modified by FundaCAD: added, draws one part of the UI larger or smaller than the rest.
use crate::{
    AnyElement, App, Bounds, Element, GlobalElementId, InspectorElementId, IntoElement, LayoutId,
    Pixels, Window,
};

/// Draws `child` at `factor` times its size, as if it stood alone in a window with that much more display scale: it
/// lays out, measures and gets its input in its own pixels. At 1 it changes nothing.
pub fn zoomed(factor: f32, child: impl IntoElement) -> Zoomed {
    let factor = if factor.is_finite() && factor > 0. { factor } else { 1. };
    Zoomed { factor, child: child.into_any_element() }
}

/// See [`zoomed`].
pub struct Zoomed {
    factor: f32,
    child: AnyElement,
}

impl Element for Zoomed {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<crate::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (window.with_area_zoom(self.factor, |window| self.child.request_layout(window, cx)), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_area_zoom(self.factor, |window| self.child.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_area_zoom(self.factor, |window| self.child.paint(window, cx));
    }
}
