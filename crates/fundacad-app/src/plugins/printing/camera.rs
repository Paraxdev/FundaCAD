//! The camera panel's poller, printerCameraStart and CameraPanel.vue in FundaCAD 1: a snapshot a second fetched and
//! decoded off the UI thread, and three failures in a row end the run with the last real reason.

use std::io::Cursor;
use std::sync::Arc;
use std::time::Duration;

use gpui::RenderImage;
use image::{Frame, ImageReader, Limits};

use super::client::{self, PrinterConfig};
use super::net::Link;

#[cfg(test)]
#[path = "camera_tests.rs"]
mod tests;

pub const EVERY: Duration = Duration::from_secs(1);
pub const MAX_FAILS: u32 = 3;
/// A 4K camera fits, a frame is a texture each second, so nothing much larger is decoded.
pub const MAX_SIDE: u32 = 4096;
const MAX_BYTES: u64 = 96 << 20;

/// Which run is live. Every start and stop moves `run` on, so a loop holding an older number ends at its next step.
#[derive(Default)]
pub struct Poller {
    run: u64,
    printer: Option<String>,
    fails: u32,
    reached: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// The run was stopped or replaced, its result is dropped.
    Stale,
    Frame,
    Wait,
    /// The run ended, with the last failure's reason.
    Offline(String),
}

impl Poller {
    pub fn start(&mut self, printer: &str) -> u64 {
        self.run += 1;
        self.printer = Some(printer.to_owned());
        self.fails = 0;
        self.reached = false;
        self.run
    }

    pub fn stop(&mut self) {
        self.run += 1;
        self.printer = None;
    }

    #[cfg(test)]
    pub fn printer(&self) -> Option<&str> {
        self.printer.as_deref()
    }

    pub fn live(&self, run: u64) -> bool {
        self.run == run && self.printer.is_some()
    }

    /// Whether the next snapshot probes first: reachability is unknown on a new run and after a failure.
    pub fn probe(&self) -> bool {
        !self.reached
    }

    pub fn record(&mut self, run: u64, got: Result<(), &str>) -> Step {
        if !self.live(run) {
            return Step::Stale;
        }
        self.reached = got.is_ok();
        match got {
            Ok(()) => {
                self.fails = 0;
                Step::Frame
            }
            Err(why) => {
                self.fails += 1;
                if self.fails < MAX_FAILS {
                    return Step::Wait;
                }
                self.run += 1;
                Step::Offline(why.to_owned())
            }
        }
    }
}

pub fn url(cfg: &PrinterConfig) -> String {
    client::snapshot(cfg).url()
}

/// One snapshot, ready to draw, or why there is none.
pub fn grab(link: Link, cfg: &PrinterConfig, probe: bool) -> Result<Arc<RenderImage>, String> {
    let r = link.send_probed(&client::snapshot(cfg), probe).map_err(|e| e.message)?;
    let bytes = client::image_of(&r)?;
    decode(bytes).map(|f| Arc::new(RenderImage::new(vec![f])))
}

pub fn decode(bytes: &[u8]) -> Result<Frame, String> {
    std::panic::catch_unwind(|| decode_unguarded(bytes))
        .unwrap_or_else(|_| Err("image could not be decoded: the decoder failed".into()))
}

fn decode_unguarded(bytes: &[u8]) -> Result<Frame, String> {
    let undecodable = |e: image::ImageError| format!("image could not be decoded: {e}");
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|e| e.to_string())?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_BYTES);
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    reader.limits(limits);
    let mut rgba = reader.decode().map_err(undecodable)?.into_rgba8();
    // GPUI draws BGRA.
    for px in rgba.pixels_mut() {
        px.0.swap(0, 2);
    }
    Ok(Frame::new(rgba))
}
