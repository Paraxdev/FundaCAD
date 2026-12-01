//! The 3D mouse through `spacenavd`, the app's side of `fundacad_spnav`.

use std::io;

use fundacad_spnav::{apply_button, connect, serve, Device, Event, NoDaemon, Served, SOCKETS};
use hidapi::HidApi;

use super::{
    describe, open_best, publish, read_device, set_buttons, set_motion, wanted, Blocked, Handle, Inventory, Opened,
};

struct Hid(Opened);

impl Device for Hid {
    fn read_timeout(&mut self, buf: &mut [u8], ms: i32) -> io::Result<usize> {
        let n = self.0.dev.read_timeout(buf, ms).map_err(io::Error::other)?;
        // Only motion and button reports count as the device sending, so a status report at rest does not take the
        // mouse from the daemon.
        Ok(if n > 0 && matches!(buf[0], 1..=3) { n } else { 0 })
    }
}

/// Streams spacenavd's events until it closes or the plugin is turned off, or the device itself sent first and is
/// read directly. Err when there is no daemon.
pub fn through_daemon(shared: &Handle, last: &mut Option<String>) -> Result<(), NoDaemon> {
    let (path, stream) = connect(&SOCKETS)?;
    let path = path.display().to_string();
    log::info!("[spacemouse] reading through spacenavd at {path}");
    *last = None;
    super::lock(shared).device = Some(format!("spacenavd {path}"));
    let mut first_try = true;
    let open_device = || {
        let api = HidApi::new().ok();
        let opened = api.as_ref().map(open_best);
        if std::mem::take(&mut first_try) {
            let note = match opened.as_ref().map(|(_, o)| o) {
                Some(Ok(o)) => {
                    Some(format!("{} is readable directly too, the first of the two to send is used", o.described))
                }
                Some(Err(Blocked::Unreadable { name, detail })) => {
                    Some(format!("\"{name}\" is not readable directly ({detail}), only spacenavd can send"))
                }
                _ => None,
            };
            publish(&Inventory {
                picked: Some(format!("spacenavd {path}")),
                seen: api.iter().flat_map(|a| a.device_list().map(describe)).collect(),
                note,
            });
        }
        opened.and_then(|(_, o)| o.ok()).map(Hid)
    };
    let mut mask = 0u32;
    let served = serve(stream, open_device, wanted, |event| match event {
        Event::Motion { t, r } => set_motion(shared, t, r),
        Event::Button { number, pressed } => {
            mask = apply_button(mask, number, pressed);
            set_buttons(shared, mask);
        }
    });
    match served {
        Served::Ended(Ok(())) => {}
        Served::Ended(Err(e)) => log::warn!("[spacemouse] spacenavd connection ended: {e}"),
        Served::Device(Hid(opened), first) => {
            log::info!("[spacemouse] the device sent before spacenavd, reading it directly");
            publish(&Inventory {
                picked: Some(opened.described.clone()),
                seen: Vec::new(),
                note: Some(format!("spacenavd at {path} sent nothing before the device did, so it may not support it")),
            });
            if let Err(Blocked::Other(e)) = read_device(shared, opened, Some(first)) {
                log::warn!("[spacemouse] {e}");
            }
        }
    }
    Ok(())
}
