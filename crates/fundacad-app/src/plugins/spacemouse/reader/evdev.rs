//! Opens and polls the event node of a 3D mouse, `fundacad_spnav::evdev` reads what it says.

use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::Instant;

use fundacad_spnav::evdev::{find, held, Node, Puck, AGAIN, EVENT_BYTES};

use super::{Blocked, Opened, Source};

const EVIOCGID: u32 = 0x02;
const EVIOCGKEY: u32 = 0x18;
const EVIOCGABS: u32 = 0x40;

pub struct Events {
    file: File,
    relative: bool,
    puck: Puck,
}

/// None when no 3D mouse has an event node. Of several, the first that opens.
pub fn open() -> Option<Result<Opened, Blocked>> {
    let mut blocked = None;
    for node in find(Path::new("/sys/class/input")) {
        let (path, (vendor, product)) = (node.path.display(), node.id);
        match Events::open(&node) {
            Ok(events) => {
                let described = format!("{vendor:04x}:{product:04x} {path} {:?}", node.name);
                return Some(Ok(Opened { dev: Source::Events(events), name: node.name, described }));
            }
            Err(e) => {
                blocked.get_or_insert(Blocked::Unreadable { name: node.name.clone(), detail: format!("{path}: {e}") });
            }
        }
    }
    blocked.map(Err)
}

impl Events {
    fn open(node: &Node) -> io::Result<Self> {
        let file = OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(&node.path)?;
        let mut e = Events { file, relative: node.relative, puck: Puck::new(node.relative, [0; 6]) };
        // An unplug between discovery and open can give the same event number to another device.
        let mut id = [0u16; 4];
        e.ask(EVIOCGID, &mut id)?;
        if (id[1], id[2]) != node.id {
            return Err(io::ErrorKind::NotFound.into());
        }
        if !e.relative {
            let mut centers = [0; 6];
            for (axis, center) in centers.iter_mut().enumerate() {
                let [_, min, max, ..] = e.absolute(axis)?;
                *center = ((i64::from(min) + i64::from(max)) / 2) as i32;
            }
            e.puck = Puck::new(false, centers);
        }
        e.read_state()?;
        Ok(e)
    }

    fn ask<T>(&self, number: u32, answer: &mut T) -> io::Result<()> {
        let request = 2 << 30 | (size_of::<T>() as u32) << 16 | u32::from(b'E') << 8 | number;
        // SAFETY: the kernel writes at most the size the request names, which is that of `answer`, plain integers.
        match unsafe { libc::ioctl(self.file.as_raw_fd(), request as _, answer as *mut T) } {
            -1 => Err(io::Error::last_os_error()),
            _ => Ok(()),
        }
    }

    /// Value, lowest, highest, fuzz, flat and resolution.
    fn absolute(&self, axis: usize) -> io::Result<[i32; 6]> {
        let mut info = [0i32; 6];
        self.ask(EVIOCGABS + axis as u32, &mut info)?;
        Ok(info)
    }

    fn read_state(&mut self) -> io::Result<()> {
        let mut axes = [0; 6];
        if !self.relative {
            for (axis, value) in axes.iter_mut().enumerate() {
                *value = self.absolute(axis)?[0];
            }
        }
        let mut keys = [0u8; 96];
        self.ask(EVIOCGKEY, &mut keys)?;
        self.puck.set(axes, held(&keys));
        Ok(())
    }

    /// As `HidDevice::read_timeout`, one HID report or 0.
    pub fn read_timeout(&mut self, buf: &mut [u8], ms: i32) -> io::Result<usize> {
        if let Some(n) = self.next(buf) {
            return Ok(n);
        }
        let wait = if self.puck.moving() { ms.min(AGAIN.as_millis() as i32) } else { ms };
        let mut ready = libc::pollfd { fd: self.file.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: one pollfd that lives through the call.
        match unsafe { libc::poll(&mut ready, 1, wait) } {
            -1 => match io::Error::last_os_error() {
                e if e.kind() == io::ErrorKind::Interrupted => return Ok(0),
                e => return Err(e),
            },
            0 => self.puck.quiet(Instant::now()),
            _ => {
                let mut events = [0u8; EVENT_BYTES * 32];
                match self.file.read(&mut events) {
                    Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                    Ok(n) => self.puck.feed(&events[..n], Instant::now()),
                    Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) => {}
                    Err(e) => return Err(e),
                }
                if self.puck.stale() {
                    self.read_state()?;
                }
            }
        }
        Ok(self.next(buf).unwrap_or(0))
    }

    fn next(&mut self, buf: &mut [u8]) -> Option<usize> {
        let report = self.puck.report()?;
        let n = report.len().min(buf.len());
        buf[..n].copy_from_slice(&report[..n]);
        Some(n)
    }
}
