//! FundaCAD 1's src-tauri/src/spacemouse.rs: a thread reads the 3D mouse over HID and leaves the latest motion and
//! buttons in `Shared` for the UI's frame loop. Linux asks spacenavd first (`spnav`), then the input events (`evdev`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use hidapi::{DeviceInfo, HidApi};

use super::config::Motion;

#[cfg(target_os = "linux")]
mod evdev;
#[cfg(target_os = "linux")]
mod spnav;

/// 0x256f is 3Dconnexion, 0x046d the older Logitech branded ones.
const VENDORS: [u16; 2] = [0x256f, 0x046d];
const USAGE_PAGE_GENERIC_DESKTOP: u16 = 0x01;
const USAGE_MULTI_AXIS: u16 = 0x08;
const USAGE_MOUSE: u16 = 0x02;
const USAGE_KEYBOARD: u16 = 0x06;
/// Scores at or below this matched on the vendor id alone and must prove from the report descriptor that they are 6DOF.
pub const UNPROVEN: i32 = 1;

/// Higher is better, None never opens it. 0x046d is shared with Logitech's mice, so a vendor match whose usage says
/// mouse or keyboard is refused, and one without usage info is only UNPROVEN. Ranking rather than an id list keeps
/// unlisted models working.
pub fn rank(vendor_id: u16, usage_page: u16, usage: u16) -> Option<i32> {
    let multi_axis = usage_page == USAGE_PAGE_GENERIC_DESKTOP && usage == USAGE_MULTI_AXIS;
    let vendor = VENDORS.contains(&vendor_id);
    if usage_page == USAGE_PAGE_GENERIC_DESKTOP && matches!(usage, USAGE_MOUSE | USAGE_KEYBOARD) {
        return None;
    }
    let usage_known = usage_page != 0;
    match (multi_axis, vendor, usage_known) {
        (true, true, _) => Some(3),
        (true, false, _) => Some(2),
        (false, true, false) => Some(UNPROVEN),
        _ => None,
    }
}

/// Walks the HID short items of a report descriptor for a Generic Desktop, Multi-axis Controller usage.
pub fn declares_multi_axis(desc: &[u8]) -> bool {
    const ITEM_USAGE_PAGE: u8 = 0x04;
    const ITEM_USAGE: u8 = 0x08;
    const LONG_ITEM: u8 = 0xfe;
    let mut page: u16 = 0;
    let mut i = 0usize;
    while i < desc.len() {
        let prefix = desc[i];
        if prefix == LONG_ITEM {
            let Some(&n) = desc.get(i + 1) else { return false };
            i += 3 + n as usize;
            continue;
        }
        // A size field of 3 means four bytes.
        let size = match prefix & 0x03 {
            3 => 4,
            n => n as usize,
        };
        if i + 1 + size > desc.len() {
            return false;
        }
        let mut value: u32 = 0;
        for (k, &b) in desc[i + 1..i + 1 + size].iter().enumerate() {
            value |= (b as u32) << (8 * k);
        }
        match prefix & 0xfc {
            ITEM_USAGE_PAGE => page = value as u16,
            ITEM_USAGE => {
                // A four byte usage carries its own page in the high half.
                let (p, u) = if size == 4 { ((value >> 16) as u16, value as u16) } else { (page, value as u16) };
                if p == USAGE_PAGE_GENERIC_DESKTOP && u == USAGE_MULTI_AXIS {
                    return true;
                }
            }
            _ => {}
        }
        i += 1 + size;
    }
    false
}

fn describe(d: &DeviceInfo) -> String {
    format!(
        "{:04x}:{:04x} usage {}/{} {:?}",
        d.vendor_id(),
        d.product_id(),
        d.usage_page(),
        d.usage(),
        d.product_string().unwrap_or("?")
    )
}

/// What the person can do about a device that is there but cannot be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code, reason = "spacenavd and udev give these, on Linux only"))]
pub enum Hint {
    /// No spacenavd runs.
    Absent,
    /// spacenavd does not answer.
    Refused,
    /// The Flatpak shares no hidraw node, so once the event node cannot be read either, only spacenavd or a device
    /// override helps.
    Flatpak,
}

pub fn blocked_hint(flatpak: bool, daemon: Option<Hint>) -> Option<Hint> {
    if flatpak {
        Some(Hint::Flatpak)
    } else {
        daemon
    }
}

pub fn in_flatpak() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("FLATPAK_ID").is_some()
}

#[derive(Clone, Debug, PartialEq)]
pub struct DeviceBlocked {
    pub name: String,
    pub detail: String,
    pub hint: Option<Hint>,
}

/// What the reader left for the UI.
#[derive(Default)]
pub struct Shared {
    pub motion: Motion,
    pub at: Option<Instant>,
    pub mask: u32,
    /// Buttons that went down since the UI last took them, so a tap between two of its frames still counts.
    pub pressed: u32,
    /// Wakes the UI's frame loop when input comes.
    pub wake: Option<super::super::device_tick::Wake>,
    /// The device that is streaming.
    pub device: Option<String>,
    /// Taken by the UI, which says it once.
    pub blocked: Option<DeviceBlocked>,
}

pub type Handle = Arc<Mutex<Shared>>;

pub fn lock(h: &Handle) -> MutexGuard<'_, Shared> {
    h.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the reader should run, read by the thread between reports.
static WANTED: AtomicBool = AtomicBool::new(false);
/// Apart from WANTED, as a thread takes a moment to notice a stop, and two readers on one device must never run.
static ALIVE: Mutex<bool> = Mutex::new(false);

fn alive() -> MutexGuard<'static, bool> {
    ALIVE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Only while the plugin is on: a reader holding the device can lock other programs out of it.
pub fn start(shared: Handle) {
    WANTED.store(true, Ordering::SeqCst);
    let mut is_alive = alive();
    if *is_alive {
        return;
    }
    *is_alive = true;
    drop(is_alive);
    spawn(shared);
}

/// Felt within about a second, the read times out each second and looks at the flag.
pub fn stop() {
    WANTED.store(false, Ordering::SeqCst);
}

fn wanted() -> bool {
    WANTED.load(Ordering::SeqCst)
}

fn spawn(shared: Handle) {
    let spawned = thread::Builder::new().name("spacemouse".into()).spawn(move || {
        let mut warned = false;
        let mut last_inventory: Option<String> = None;
        let flatpak = in_flatpak();
        while wanted() {
            match through_daemon(&shared, &mut last_inventory) {
                Ok(()) => warned = false,
                Err(hint) => match stream(&shared, &mut last_inventory) {
                    Ok(()) => warned = false,
                    Err(Blocked::NoDevice) => {}
                    Err(Blocked::Unreadable { name, detail }) => {
                        log::warn!("[spacemouse] found \"{name}\" but could not open it: {detail}");
                        if !warned {
                            warned = true;
                            let hint = blocked_hint(flatpak, hint);
                            lock(&shared).blocked = Some(DeviceBlocked { name, detail, hint });
                        }
                    }
                    Err(Blocked::Other(e)) => log::warn!("[spacemouse] {e}"),
                },
            }
            {
                let mut s = lock(&shared);
                s.device = None;
                s.at = None;
                s.mask = 0;
            }
            for _ in 0..30 {
                if !wanted() {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
        }
        // Checked again under the lock, or a start arriving while this thread winds down would leave nothing reading.
        let mut is_alive = alive();
        if wanted() {
            drop(is_alive);
            spawn(shared);
            return;
        }
        *is_alive = false;
        log::info!("[spacemouse] reader stopped");
    });
    if let Err(e) = spawned {
        log::warn!("[spacemouse] the reader thread did not start: {e}");
        *alive() = false;
    }
}

#[cfg(target_os = "linux")]
fn through_daemon(shared: &Handle, last: &mut Option<String>) -> Result<(), Option<Hint>> {
    spnav::through_daemon(shared, last).map_err(|no| {
        Some(match no {
            fundacad_spnav::NoDaemon::Absent => Hint::Absent,
            fundacad_spnav::NoDaemon::Refused => Hint::Refused,
        })
    })
}

#[cfg(not(target_os = "linux"))]
fn through_daemon(_shared: &Handle, _last: &mut Option<String>) -> Result<(), Option<Hint>> {
    Err(None)
}

enum Blocked {
    NoDevice,
    Unreadable { name: String, detail: String },
    Other(String),
}

/// Every HID interface seen and the one chosen, logged for a bug report, as `NoDevice` is quiet.
struct Inventory {
    picked: Option<String>,
    seen: Vec<String>,
    note: Option<String>,
}

fn publish(inv: &Inventory) {
    log::info!(
        "[spacemouse] picked {}, of {} HID interfaces",
        inv.picked.as_deref().unwrap_or("nothing"),
        inv.seen.len()
    );
    if let Some(n) = &inv.note {
        log::info!("[spacemouse] {n}");
    }
    for chunk in inv.seen.chunks(3).take(8) {
        log::info!("[spacemouse]   {}", chunk.join(" | "));
    }
}

/// Published on change: a device plugged in later is news, the retry every 3 s with nothing there is not.
fn publish_on_change(last: &mut Option<String>, inv: Inventory) {
    let fingerprint = format!("{:?}|{:?}|{}", inv.picked, inv.note, inv.seen.len());
    if last.as_deref() != Some(fingerprint.as_str()) {
        *last = Some(fingerprint);
        publish(&inv);
    }
}

enum Proof {
    Yes,
    No,
    Unavailable(String),
}

fn proves_multi_axis(dev: &hidapi::HidDevice) -> Proof {
    let mut buf = [0u8; 4096];
    match dev.get_report_descriptor(&mut buf) {
        Ok(n) if declares_multi_axis(&buf[..n]) => Proof::Yes,
        Ok(_) => Proof::No,
        Err(e) => Proof::Unavailable(e.to_string()),
    }
}

enum Source {
    Hid(hidapi::HidDevice),
    #[cfg(target_os = "linux")]
    Events(evdev::Events),
}

impl Source {
    fn read_timeout(&mut self, buf: &mut [u8], ms: i32) -> Result<usize, String> {
        match self {
            Source::Hid(dev) => dev.read_timeout(buf, ms).map_err(|e| e.to_string()),
            #[cfg(target_os = "linux")]
            Source::Events(dev) => dev.read_timeout(buf, ms).map_err(|e| e.to_string()),
        }
    }
}

struct Opened {
    dev: Source,
    name: String,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    described: String,
}

fn stream(shared: &Handle, last: &mut Option<String>) -> Result<(), Blocked> {
    let (inventory, opened) = open_any();
    publish_on_change(last, inventory);
    read_device(shared, opened?, None)
}

#[cfg(target_os = "linux")]
fn open_any() -> (Inventory, Result<Opened, Blocked>) {
    match evdev::open() {
        Some(Ok(o)) => (Inventory { picked: Some(o.described.clone()), seen: Vec::new(), note: None }, Ok(o)),
        // What keeps the event node shut says more than that no hidraw node is there.
        Some(Err(blocked)) => match open_hid() {
            (inventory, Err(_)) => (inventory, Err(blocked)),
            opened => opened,
        },
        None => open_hid(),
    }
}

#[cfg(not(target_os = "linux"))]
fn open_any() -> (Inventory, Result<Opened, Blocked>) {
    open_hid()
}

fn open_hid() -> (Inventory, Result<Opened, Blocked>) {
    match HidApi::new() {
        Ok(api) => open_best(&api),
        Err(e) => (Inventory { picked: None, seen: Vec::new(), note: None }, Err(Blocked::Other(e.to_string()))),
    }
}

/// Only the best is tried, never a lower one after it fails: on Linux a failed open means a missing udev rule, and
/// opening another Logitech device instead is the bug this avoids.
fn open_best(api: &HidApi) -> (Inventory, Result<Opened, Blocked>) {
    let mut ranked: Vec<(i32, &DeviceInfo)> =
        api.device_list().filter_map(|d| rank(d.vendor_id(), d.usage_page(), d.usage()).map(|s| (s, d))).collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0));
    let mut note = None;
    let mut chosen: Option<(&DeviceInfo, hidapi::HidDevice)> = None;
    let mut blocked = None;
    if let Some(&(score, info)) = ranked.first() {
        let name = info.product_string().unwrap_or("SpaceMouse").to_string();
        match api.open_path(info.path()) {
            Err(e) => blocked = Some(Blocked::Unreadable { name, detail: e.to_string() }),
            Ok(dev) if score > UNPROVEN => chosen = Some((info, dev)),
            Ok(dev) => match proves_multi_axis(&dev) {
                Proof::Yes => chosen = Some((info, dev)),
                Proof::No => {
                    note = Some(format!(
                        "ignoring {}, matched only on vendor id, and its report descriptor declares no multi-axis \
                         usage",
                        describe(info)
                    ))
                }
                Proof::Unavailable(why) => {
                    note = Some(format!(
                        "streaming {} on its vendor id alone, the report descriptor was unavailable ({why})",
                        describe(info)
                    ));
                    chosen = Some((info, dev));
                }
            },
        }
    }
    let inventory = Inventory {
        picked: chosen.as_ref().map(|(i, _)| describe(i)),
        seen: api.device_list().map(describe).collect(),
        note,
    };
    let opened = match (blocked, chosen) {
        (Some(b), _) => Err(b),
        (None, None) => Err(Blocked::NoDevice),
        (None, Some((info, dev))) => Ok(Opened {
            dev: Source::Hid(dev),
            name: info.product_string().unwrap_or("SpaceMouse").to_string(),
            described: describe(info),
        }),
    };
    (inventory, opened)
}

/// The motion from one report, `t` and `r` the latest of each, as older devices split them across report ids 1 and 2.
pub fn decode(report: &[u8], t: &mut [f32; 3], r: &mut [f32; 3]) -> Option<Result<(), u32>> {
    let n = report.len();
    let axis = |i: usize| if i + 1 < n { i16::from_le_bytes([report[i], report[i + 1]]) as f32 } else { 0.0 };
    match report.first()? {
        1 => {
            *t = [axis(1), axis(3), axis(5)];
            if n >= 13 {
                *r = [axis(7), axis(9), axis(11)];
            }
            Some(Ok(()))
        }
        2 => {
            *r = [axis(1), axis(3), axis(5)];
            Some(Ok(()))
        }
        3 => {
            let mut mask = 0u32;
            for (k, b) in report.iter().enumerate().take(n.min(5)).skip(1) {
                mask |= (*b as u32) << (8 * (k - 1));
            }
            Some(Err(mask))
        }
        _ => None,
    }
}

fn set_motion(shared: &Handle, t: [f32; 3], r: [f32; 3]) {
    let mut s = lock(shared);
    s.motion = Motion { tx: t[0], ty: t[1], tz: t[2], rx: r[0], ry: r[1], rz: r[2] };
    s.at = Some(Instant::now());
    s.wake.as_ref().map(super::super::device_tick::wake);
}

pub(super) fn set_buttons(shared: &Handle, mask: u32) {
    let mut s = lock(shared);
    s.pressed |= mask & !s.mask;
    s.mask = mask;
    s.wake.as_ref().map(super::super::device_tick::wake);
}

fn read_device(shared: &Handle, opened: Opened, first: Option<Vec<u8>>) -> Result<(), Blocked> {
    let debug = std::env::var_os("FUNDACAD_SPACEMOUSE_DEBUG").is_some();
    let Opened { mut dev, name, .. } = opened;
    log::info!("[spacemouse] connected \"{name}\"");
    lock(shared).device = Some(name);
    let (mut t, mut r) = ([0f32; 3], [0f32; 3]);
    let mut buf = [0u8; 64];
    let mut first = first;
    loop {
        if !wanted() {
            return Ok(());
        }
        let n = match first.take() {
            Some(report) => {
                let n = report.len().min(buf.len());
                buf[..n].copy_from_slice(&report[..n]);
                n
            }
            // A read failure after a good open is an unplug, not a permissions problem, so it reconnects quietly.
            None => dev.read_timeout(&mut buf, 1000).map_err(Blocked::Other)?,
        };
        if n == 0 {
            continue;
        }
        if debug {
            log::info!("[spacemouse] report {:?}", &buf[..n]);
        }
        match decode(&buf[..n], &mut t, &mut r) {
            Some(Ok(())) => set_motion(shared, t, r),
            Some(Err(mask)) => set_buttons(shared, mask),
            None => {}
        }
    }
}
