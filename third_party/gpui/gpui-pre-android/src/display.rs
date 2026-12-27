// Modified by FundaCAD: adapted from pgpui-platform-android 0.3.0-pled.2 to NativeActivity and gpui-pre.
//! The device's own display.

use std::{fmt, time::Duration};

use android_activity::AndroidApp;
use anyhow::Result;
use gpui::{Bounds, DisplayId, Pixels, PlatformDisplay, px, size};
use uuid::Uuid;

/// Android's baseline density: one dp is one pixel at 160 dpi.
const BASELINE_DPI: f32 = 160.0;

/// Physical pixels per logical pixel, for a surface of this size and the system's font size setting.
pub(crate) fn scale_factor(app: &AndroidApp, font: f32, width: i32, height: i32) -> f32 {
    let density = app.config().density().map_or(1.0, |dpi| dpi as f32 / BASELINE_DPI);
    crate::scale::fitted(density, font, width, height)
}

pub(crate) struct AndroidDisplay {
    app: AndroidApp,
}

impl AndroidDisplay {
    pub(crate) fn new(app: AndroidApp) -> Self {
        Self { app }
    }
}

impl fmt::Debug for AndroidDisplay {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("AndroidDisplay").finish_non_exhaustive()
    }
}

impl PlatformDisplay for AndroidDisplay {
    fn id(&self) -> DisplayId {
        DisplayId::new(0)
    }

    fn uuid(&self) -> Result<Uuid> {
        // One built-in panel; nothing here identifies it across restarts better than this.
        Ok(Uuid::from_u128(0x6770_7569_5f61_6e64_726f_6964_0000_0001))
    }

    /// The screen in dp, which is what the configuration reports and follows rotation.
    fn bounds(&self) -> Bounds<Pixels> {
        let config = self.app.config();
        let width = config.screen_width_dp().unwrap_or(360) as f32;
        let height = config.screen_height_dp().unwrap_or(640) as f32;
        Bounds { origin: Default::default(), size: size(px(width), px(height)) }
    }

    // Reading the rate needs `Display.getRefreshRate` over JNI.
    fn refresh_interval(&self) -> Option<Duration> {
        None
    }
}
