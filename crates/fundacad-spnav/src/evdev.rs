//! A 3D mouse through the kernel's input events, `/dev/input/event*`, given back as the HID reports the device sends, so
//! both ways share one decoder. The kernel keeps the axes of those reports, x right, y towards the user, z down.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// `struct input_event`: a time of two longs, then type, code and value.
pub const EVENT_BYTES: usize = 2 * size_of::<usize>() + 8;
/// How long an axis moves on without word of it. A turned puck reports about every 16 ms.
pub const REST: Duration = Duration::from_millis(60);
/// How often a puck held still is told again.
pub const AGAIN: Duration = Duration::from_millis(40);

const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const EV_REL: u16 = 2;
const EV_ABS: u16 = 3;
const SYN_REPORT: u16 = 0;
const SYN_DROPPED: u16 = 3;
/// X to RZ have these codes as relative and as absolute axes.
const AXES: usize = 6;
const KEYS: u16 = 0x100;
const JOYSTICK: u16 = 0x120;
const GAMEPAD_END: u16 = 0x140;

const CONNEXION: u16 = 0x256f;
const LOGITECH: u16 = 0x046d;

/// An input device with the six axes of a 3D mouse.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub path: PathBuf,
    pub name: String,
    pub id: (u16, u16),
    pub relative: bool,
}

/// Whether `bit` is set in a capability file, words of a long in hex with the highest first.
fn has(words: &str, bit: usize) -> bool {
    let long = usize::BITS as usize;
    let word = words.split_whitespace().rev().nth(bit / long).and_then(|w| u64::from_str_radix(w, 16).ok());
    word.is_some_and(|w| w >> (bit % long) & 1 == 1)
}

/// The 3D mice under `sys`, `/sys/class/input`, which is readable also where the device itself is not.
pub fn find(sys: &Path) -> Vec<Node> {
    let number = |name: &str| name.strip_prefix("event")?.parse::<u32>().ok();
    let mut events: Vec<(u32, PathBuf)> = std::fs::read_dir(sys)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((number(e.file_name().to_str()?)?, e.path().join("device"))))
        .collect();
    events.sort();
    events.iter().filter_map(|(n, dir)| node(*n, dir)).collect()
}

fn node(number: u32, dir: &Path) -> Option<Node> {
    let text = |file: &str| std::fs::read_to_string(dir.join(file)).unwrap_or_default();
    let hex = |file: &str| u16::from_str_radix(text(file).trim(), 16).ok();
    let id = (hex("id/vendor")?, hex("id/product")?);
    let six = |file: &str| {
        let bits = text(file);
        (0..AXES).all(|a| has(&bits, a))
    };
    let keys = text("capabilities/key");
    // Logitech's gamepads and sticks have six axes too.
    let pad = (JOYSTICK..GAMEPAD_END).any(|k| has(&keys, k as usize));
    if !(id.0 == CONNEXION || id.0 == LOGITECH && !pad) {
        return None;
    }
    let relative = six("capabilities/rel");
    if !relative && !six("capabilities/abs") {
        return None;
    }
    let name = text("name").trim().to_string();
    Some(Node { path: PathBuf::from(format!("/dev/input/event{number}")), name, id, relative })
}

/// The button mask the HID path reports, from the bits of the held keys.
pub fn held(keys: &[u8]) -> u32 {
    let down = |k: u16| keys.get(k as usize / 8).is_some_and(|b| b >> (k % 8) & 1 == 1);
    (KEYS..GAMEPAD_END).filter(|k| down(*k)).filter_map(button).fold(0, |mask, n| mask | 1 << n)
}

/// Buttons count up from BTN_0, or from BTN_JOYSTICK on a puck that says it is a stick.
fn button(code: u16) -> Option<u16> {
    match code {
        KEYS..JOYSTICK => Some(code - KEYS),
        JOYSTICK..GAMEPAD_END => Some(code - JOYSTICK),
        _ => None,
    }
}

/// What the events say so far. The kernel leaves out what it takes for no news: an absolute axis that kept its value,
/// and a relative one at zero, also when the puck is let go.
pub struct Puck {
    relative: bool,
    /// What an absolute axis reads at rest.
    centers: [i32; AXES],
    axes: [i32; AXES],
    mask: u32,
    /// When the pushes and the turns were last told of, which some devices send apart.
    told: [Option<Instant>; 2],
    /// The axes of the frame that is still coming in.
    frame: [bool; AXES],
    keyed: bool,
    /// Events were lost, so the rest of the frame is no use and the state has to be read anew.
    lost: bool,
    stale: bool,
    out: VecDeque<Vec<u8>>,
}

impl Puck {
    pub fn new(relative: bool, centers: [i32; AXES]) -> Self {
        Puck {
            relative,
            centers,
            axes: [0; AXES],
            mask: 0,
            told: [None; 2],
            frame: [false; AXES],
            keyed: false,
            lost: false,
            stale: false,
            out: VecDeque::new(),
        }
    }

    /// The state read from the device, on opening it and whenever `stale`.
    pub fn set(&mut self, raw: [i32; AXES], mask: u32) {
        // The discarded frame may already have changed the axes or keys without sending a report.
        let resync = std::mem::take(&mut self.stale);
        let axes = std::array::from_fn(|a| raw[a].saturating_sub(self.centers[a]));
        if resync || self.axes != axes {
            self.axes = axes;
            self.tell();
        }
        if resync || self.mask != mask {
            self.mask = mask;
            self.tell_buttons();
        }
    }

    pub fn stale(&self) -> bool {
        self.stale
    }

    /// Whether a push or turn goes on, so `quiet` has something to say soon.
    pub fn moving(&self) -> bool {
        self.axes != [0; AXES]
    }

    pub fn feed(&mut self, events: &[u8], now: Instant) {
        for e in events.as_chunks::<EVENT_BYTES>().0 {
            let [.., k0, k1, c0, c1, v0, v1, v2, v3] = *e;
            let (kind, code) = (u16::from_ne_bytes([k0, k1]), u16::from_ne_bytes([c0, c1]));
            let value = i32::from_ne_bytes([v0, v1, v2, v3]);
            match (kind, code) {
                (EV_SYN, SYN_DROPPED) => self.lost = true,
                (EV_SYN, SYN_REPORT) if self.lost => {
                    (self.lost, self.stale) = (false, true);
                    (self.frame, self.keyed) = ([false; AXES], false);
                    break;
                }
                (EV_SYN, SYN_REPORT) => self.end(now),
                _ if self.lost => {}
                (EV_REL | EV_ABS, axis) if (axis as usize) < AXES && (kind == EV_REL) == self.relative => {
                    self.axes[axis as usize] = value.saturating_sub(self.centers[axis as usize]);
                    self.frame[axis as usize] = true;
                }
                // 2 is the repeat of a held key.
                (EV_KEY, code) if value != 2 => {
                    if let Some(n) = button(code) {
                        self.mask = crate::apply_button(self.mask, n.into(), value != 0);
                        self.keyed = true;
                    }
                }
                _ => {}
            }
        }
    }

    fn end(&mut self, now: Instant) {
        let frame = std::mem::take(&mut self.frame);
        let mut moved = frame.contains(&true);
        if self.relative {
            for (half, told) in self.told.iter_mut().enumerate() {
                let of = half * 3..half * 3 + 3;
                if frame[of.clone()].contains(&true) {
                    *told = Some(now);
                    of.filter(|a| !frame[*a]).for_each(|a| self.axes[a] = 0);
                }
            }
            moved |= self.rest(now);
        }
        if moved {
            self.tell();
        }
        if std::mem::take(&mut self.keyed) {
            self.tell_buttons();
        }
    }

    fn rest(&mut self, now: Instant) -> bool {
        let was = self.axes;
        for (half, told) in self.told.iter().enumerate() {
            if told.is_none_or(|at| now.duration_since(at) >= REST) {
                self.axes[half * 3..half * 3 + 3].fill(0);
            }
        }
        was != self.axes
    }

    /// Nothing came for a moment: a relative puck may be at rest, an absolute one is held where it was.
    pub fn quiet(&mut self, now: Instant) {
        let tell = if self.relative { self.rest(now) } else { self.moving() };
        if tell {
            self.tell();
        }
    }

    fn tell(&mut self) {
        let mut report = vec![1];
        for a in self.axes {
            report.extend((a.clamp(-i32::from(i16::MAX), i16::MAX.into()) as i16).to_le_bytes());
        }
        self.out.push_back(report);
    }

    fn tell_buttons(&mut self) {
        let mut report = vec![3];
        report.extend(self.mask.to_le_bytes());
        self.out.push_back(report);
    }

    /// The next HID report: 1 with the six axes, or 3 with the buttons.
    pub fn report(&mut self) -> Option<Vec<u8>> {
        self.out.pop_front()
    }
}
