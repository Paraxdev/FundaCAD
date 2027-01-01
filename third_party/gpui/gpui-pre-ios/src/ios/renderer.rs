// Added by FundaCAD: windows draw through gpui_wgpu on its Metal backend, as on macOS, so the app shares GPUI's device.

use std::{cell::RefCell, rc::Rc, sync::Arc};

use anyhow::Result;
use gpui::{DevicePixels, GpuSpecs, PlatformAtlas, Scene, Size};
use gpui_wgpu::{GpuContext, WgpuRenderer, WgpuSurfaceConfig};
use objc2::rc::Retained;
use objc2_quartz_core::CAMetalLayer;

thread_local! {
    static GPU_CONTEXT: GpuContext = Rc::new(RefCell::new(None));
}

pub(crate) struct LayerRenderer {
    // Before the layer, so its surface goes first.
    renderer: WgpuRenderer,
    layer: Retained<CAMetalLayer>,
}

impl LayerRenderer {
    pub(crate) fn new(layer: Retained<CAMetalLayer>, size: Size<DevicePixels>) -> Result<Self> {
        let config = WgpuSurfaceConfig { size, transparent: false, preferred_present_mode: None };
        // SAFETY: the layer is alive and is stored beside the renderer, which is dropped first.
        let renderer = unsafe {
            WgpuRenderer::new_on_layer(
                GPU_CONTEXT.with(Rc::clone),
                Retained::as_ptr(&layer).cast_mut().cast(),
                config,
            )?
        };
        Ok(Self { renderer, layer })
    }

    pub(crate) fn update_drawable_size(&mut self, size: Size<DevicePixels>) {
        self.renderer.update_drawable_size(size);
    }

    pub(crate) fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        self.renderer.sprite_atlas().clone()
    }

    pub(crate) fn gpu_specs(&self) -> Option<GpuSpecs> {
        self.renderer.gpu_specs()
    }

    /// Whether the scene reached the screen. If not, the next frame must render anew.
    pub(crate) fn draw(&mut self, scene: &Scene) -> bool {
        if self.renderer.device_lost() {
            let layer = Retained::as_ptr(&self.layer).cast_mut().cast();
            // SAFETY: the renderer's own layer is alive.
            if let Err(error) = unsafe { self.renderer.recover_on_layer(layer) } {
                log::error!("the GPU device did not come back, trying again: {error:#}");
            }
            // The new atlas is empty, so this scene's tiles are gone.
            return false;
        }
        self.renderer.draw(scene) && !self.renderer.needs_redraw()
    }
}
