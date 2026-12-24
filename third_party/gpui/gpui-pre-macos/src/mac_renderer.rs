// Added by FundaCAD: macOS windows draw through gpui_wgpu on its Metal backend, so the app shares GPUI's device as on
// the other systems. FUNDA_GPUI_RENDERER=metal keeps the stock Metal renderer.

use std::{cell::RefCell, rc::Rc, sync::Arc};

use anyhow::Result;
use gpui::{DevicePixels, GpuSpecs, PlatformAtlas, Scene, Size, size};
use gpui_wgpu::{GpuContext, WgpuRenderer, WgpuSurfaceConfig};
use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_core_graphics::{CGColorSpace, kCGColorSpaceDisplayP3};
use objc2_quartz_core::{CAAutoresizingMask, CAMetalDrawable, CAMetalLayer};

use crate::renderer::{self, MetalRenderer};

thread_local! {
    static GPU_CONTEXT: GpuContext = Rc::new(RefCell::new(None));
}

pub fn wgpu_selected() -> bool {
    !matches!(std::env::var("FUNDA_GPUI_RENDERER").as_deref(), Ok("metal"))
}

/// What the next frame must do because the last one did not reach the screen.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct MissedFrame {
    pub(crate) present: bool,
    /// The scene names atlas tiles that are gone.
    pub(crate) render: bool,
}

impl MissedFrame {
    /// The state after a further draw: only a new scene makes up for lost tiles.
    pub(crate) fn after(self, draw: Self) -> Self {
        Self {
            present: draw.present,
            render: self.render || draw.render,
        }
    }
}

pub(crate) enum MacRenderer {
    Metal(Box<MetalRenderer>),
    Wgpu(Box<LayerRenderer>),
}

pub(crate) struct LayerRenderer {
    // Before the layer, so its surface goes first.
    renderer: WgpuRenderer,
    layer: Retained<CAMetalLayer>,
    use_display_p3: bool,
}

impl MacRenderer {
    pub(crate) fn new(context: renderer::Context, use_display_p3: bool) -> Result<Self> {
        if wgpu_selected() {
            match LayerRenderer::new(use_display_p3) {
                Ok(renderer) => return Ok(Self::Wgpu(Box::new(renderer))),
                Err(error) => log::error!("no wgpu renderer, using GPUI's Metal one: {error:#}"),
            }
        }
        let renderer = renderer::new_renderer(context, false, use_display_p3)?;
        Ok(Self::Metal(Box::new(renderer)))
    }

    pub(crate) fn is_wgpu(&self) -> bool {
        matches!(self, Self::Wgpu(_))
    }

    pub(crate) fn layer(&self) -> Option<&CAMetalLayer> {
        match self {
            Self::Metal(r) => r.layer(),
            Self::Wgpu(r) => Some(&r.layer),
        }
    }

    pub(crate) fn layer_ptr(&self) -> *mut CAMetalLayer {
        match self {
            Self::Metal(r) => r.layer_ptr(),
            Self::Wgpu(r) => Retained::as_ptr(&r.layer).cast_mut(),
        }
    }

    pub(crate) fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        match self {
            Self::Metal(r) => r.sprite_atlas().clone(),
            Self::Wgpu(r) => r.renderer.sprite_atlas().clone(),
        }
    }

    pub(crate) fn set_frame_drawable(
        &mut self,
        drawable: Option<Retained<ProtocolObject<dyn CAMetalDrawable>>>,
    ) -> Option<Retained<ProtocolObject<dyn CAMetalDrawable>>> {
        match self {
            Self::Metal(r) => r.set_frame_drawable(drawable),
            Self::Wgpu(_) => None,
        }
    }

    pub(crate) fn set_display_link_attached(&mut self, attached: bool) {
        if let Self::Metal(r) = self {
            r.set_display_link_attached(attached);
        }
    }

    pub(crate) fn is_display_link_attached(&self) -> bool {
        match self {
            Self::Metal(r) => r.is_display_link_attached(),
            Self::Wgpu(_) => false,
        }
    }

    pub(crate) fn presents_with_transaction(&self) -> bool {
        match self {
            Self::Metal(r) => r.presents_with_transaction(),
            Self::Wgpu(r) => r.layer.presentsWithTransaction(),
        }
    }

    pub(crate) fn set_presents_with_transaction(&mut self, presents_with_transaction: bool) {
        match self {
            Self::Metal(r) => r.set_presents_with_transaction(presents_with_transaction),
            // wgpu reads it back from the layer for each frame.
            Self::Wgpu(r) => r.layer.setPresentsWithTransaction(presents_with_transaction),
        }
    }

    pub(crate) fn update_drawable_size(&mut self, size: Size<DevicePixels>) {
        match self {
            Self::Metal(r) => r.update_drawable_size(size),
            Self::Wgpu(r) => {
                r.renderer.update_drawable_size(size);
                r.apply_color_space();
            }
        }
    }

    pub(crate) fn update_transparency(&mut self, transparent: bool) {
        match self {
            Self::Metal(r) => r.update_transparency(transparent),
            Self::Wgpu(r) => {
                r.renderer.update_transparency(transparent);
                r.apply_color_space();
            }
        }
    }

    pub(crate) fn destroy(&mut self) {
        match self {
            Self::Metal(r) => r.destroy(),
            Self::Wgpu(r) => r.renderer.destroy(),
        }
    }

    pub(crate) fn draw(&mut self, scene: &Scene) -> MissedFrame {
        match self {
            Self::Metal(r) => {
                r.draw(scene);
                MissedFrame::default()
            }
            Self::Wgpu(r) => r.draw(scene),
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub(crate) fn render_to_image(&mut self, scene: &Scene) -> Result<image::RgbaImage> {
        match self {
            Self::Metal(r) => r.render_to_image(scene),
            Self::Wgpu(r) => r.renderer.render_to_image(scene),
        }
    }

    pub(crate) fn gpu_specs(&self) -> Option<GpuSpecs> {
        match self {
            Self::Metal(_) => None,
            Self::Wgpu(r) => r.renderer.gpu_specs(),
        }
    }
}

impl LayerRenderer {
    fn new(use_display_p3: bool) -> Result<Self> {
        let layer = CAMetalLayer::new();
        layer.setNeedsDisplayOnBoundsChange(true);
        layer.setAutoresizingMask(
            CAAutoresizingMask::LayerWidthSizable | CAAutoresizingMask::LayerHeightSizable,
        );
        // The view sets the real size once it is in its window.
        let config = WgpuSurfaceConfig {
            size: size(DevicePixels(1), DevicePixels(1)),
            transparent: false,
            preferred_present_mode: None,
        };
        // SAFETY: the layer is alive and is stored beside the renderer, which is dropped first.
        let renderer = unsafe {
            WgpuRenderer::new_on_layer(
                GPU_CONTEXT.with(Rc::clone),
                Retained::as_ptr(&layer).cast_mut().cast(),
                config,
            )?
        };
        let this = Self {
            renderer,
            layer,
            use_display_p3,
        };
        this.apply_color_space();
        Ok(this)
    }

    /// wgpu tags the layer as sRGB each time it configures the surface.
    fn apply_color_space(&self) {
        if !self.use_display_p3 {
            return;
        }
        // SAFETY: The constant is extern, from Core Graphics
        let name = unsafe { kCGColorSpaceDisplayP3 };
        if let Some(color_space) = CGColorSpace::with_name(Some(name)) {
            self.layer.setColorspace(Some(&color_space));
        }
    }

    fn draw(&mut self, scene: &Scene) -> MissedFrame {
        if self.renderer.device_lost() {
            let layer = Retained::as_ptr(&self.layer).cast_mut().cast();
            // SAFETY: the renderer's own layer is alive.
            if let Err(error) = unsafe { self.renderer.recover_on_layer(layer) } {
                log::error!("the GPU device did not come back, trying again: {error:#}");
            }
            self.apply_color_space();
            // The new atlas is empty, so this scene's tiles are gone.
            return MissedFrame {
                present: true,
                render: true,
            };
        }
        let presented = self.renderer.draw(scene);
        MissedFrame {
            present: !presented,
            render: self.renderer.needs_redraw(),
        }
    }
}

#[cfg(test)]
#[path = "mac_renderer_tests.rs"]
mod tests;
