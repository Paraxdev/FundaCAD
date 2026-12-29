//! What the card's buttons do to the picked parts.

use fundacad_core::freeform::{within_limit, MAX_FACES};
use fundacad_freeform::{vec3, Cage, Refusal};

use super::{edge, Part, Sculpt};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Loop,
    Points,
    Join,
    Extrude,
    Inset,
    Crease,
    Weld,
    Unweld,
    Bridge,
    Fill,
    Thicken,
    Refine,
    Delete,
}

impl Command {
    pub const ALL: [Command; 13] = [
        Command::Loop,
        Command::Points,
        Command::Join,
        Command::Extrude,
        Command::Inset,
        Command::Crease,
        Command::Weld,
        Command::Unweld,
        Command::Bridge,
        Command::Fill,
        Command::Thicken,
        Command::Refine,
        Command::Delete,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Command::Loop => "loop",
            Command::Points => "points",
            Command::Join => "join",
            Command::Extrude => "extrude",
            Command::Inset => "inset",
            Command::Crease => "crease",
            Command::Weld => "weld",
            Command::Unweld => "unweld",
            Command::Bridge => "bridge",
            Command::Fill => "fill",
            Command::Thicken => "thicken",
            Command::Refine => "refine",
            Command::Delete => "delete",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Command::Loop => "freeform.cmd.loop",
            Command::Points => "freeform.cmd.points",
            Command::Join => "freeform.cmd.join",
            Command::Extrude => "freeform.cmd.extrude",
            Command::Inset => "freeform.cmd.inset",
            Command::Crease => "freeform.cmd.crease",
            Command::Weld => "freeform.cmd.weld",
            Command::Unweld => "freeform.cmd.unweld",
            Command::Bridge => "freeform.cmd.bridge",
            Command::Fill => "freeform.cmd.fill",
            Command::Thicken => "freeform.cmd.thicken",
            Command::Refine => "freeform.cmd.refine",
            Command::Delete => "freeform.cmd.delete",
        }
    }

    /// Whether the distance on the card goes into it.
    pub fn by_distance(self) -> bool {
        matches!(self, Command::Extrude | Command::Thicken)
    }
}

const INSET: f64 = 0.3;

fn faces(of: Vec<usize>) -> Vec<Part> {
    of.into_iter().map(|f| Part::Face(f as u32)).collect()
}

fn edges(of: Vec<[u32; 2]>) -> Vec<Part> {
    of.into_iter().map(|[a, b]| Part::Edge(edge(a, b))).collect()
}

impl Sculpt {
    /// Whether every picked edge is sharp already, then the button makes them smooth.
    pub fn creased(&self) -> bool {
        let picked = self.picked_edges();
        !picked.is_empty() && picked.iter().all(|&[a, b]| self.cage.is_crease(a, b))
    }

    /// Whether the picks are what the command works on.
    pub fn ready(&self, c: Command) -> bool {
        let (p, e, f) = (self.picked_points(), self.picked_edges(), self.picked_faces());
        let room = |more: usize| self.cage.faces.len() + more <= MAX_FACES;
        match c {
            Command::Loop => e.len() == 1 && room(1),
            Command::Points => p.is_empty() && !(e.is_empty() && f.is_empty()) && room(1),
            Command::Join => p.len() == 2 && e.is_empty() && f.is_empty(),
            Command::Extrude | Command::Inset => !f.is_empty() && p.is_empty() && e.is_empty() && room(4),
            Command::Crease | Command::Unweld => !e.is_empty() && p.is_empty() && f.is_empty(),
            Command::Weld => (p.len() >= 2 && e.is_empty() || e.len() == 2 && p.is_empty()) && f.is_empty(),
            Command::Bridge => f.len() == 2 && p.is_empty() && e.is_empty(),
            Command::Fill => e.len() == 1 && self.is_open(e[0]),
            Command::Thicken => !self.cage.is_closed() && room(self.cage.faces.len()),
            Command::Refine => room(3 * self.cage.faces.len()),
            Command::Delete => !self.picks.is_empty(),
        }
    }

    fn is_open(&self, e: [u32; 2]) -> bool {
        self.cage.open_edges().iter().any(|&[a, b]| edge(a, b) == e)
    }

    /// A distance that suits the picked faces, or the whole cage.
    pub fn usual_distance(&self) -> f64 {
        let of = self.picked_faces();
        let of = if of.is_empty() { (0..self.cage.faces.len()).collect() } else { of };
        let (mut sum, mut n) = (0.0, 0);
        for f in of {
            let f = &self.cage.faces[f];
            for i in 0..f.len() {
                let at = |k: usize| self.cage.points[f[k % f.len()] as usize];
                sum += vec3::distance(at(i), at(i + 1));
                n += 1;
            }
        }
        sum / f64::from(n.max(1)) / 2.0
    }

    /// The cage after the command and what is picked then.
    pub fn run(&self, c: Command, distance: f64) -> Result<(Cage, Vec<Part>), Refusal> {
        let mut cage = self.cage.clone();
        let (p, e, f) = (self.picked_points(), self.picked_edges(), self.picked_faces());
        let mirror = &self.mirror;
        let picks = match c {
            Command::Loop => edges(cage.insert_loop(*e.first().ok_or(Refusal::Unfit)?, 0.5, mirror)?),
            Command::Points => cage.insert_points(&e, &f, mirror)?.into_iter().map(Part::Point).collect(),
            Command::Join => match p[..] {
                [a, b] => edges(cage.join_points(a, b, mirror)?),
                _ => return Err(Refusal::Unfit),
            },
            Command::Extrude => faces(cage.extrude(&f, distance, mirror)?),
            Command::Inset => faces(cage.inset(&f, INSET, mirror)?),
            Command::Crease => {
                cage.set_creases(&e, !self.creased(), mirror)?;
                self.picks.clone()
            }
            Command::Weld => {
                match e[..] {
                    [a, b] => cage.weld_edges(a, b, mirror)?,
                    _ => cage.weld(&p, mirror)?,
                }
                Vec::new()
            }
            Command::Unweld => {
                cage.unweld(&e, mirror)?;
                Vec::new()
            }
            Command::Bridge => {
                match f[..] {
                    [a, b] => cage.bridge(a, b, mirror)?,
                    _ => return Err(Refusal::Unfit),
                }
                Vec::new()
            }
            Command::Fill => faces(cage.fill_hole(*e.first().ok_or(Refusal::Unfit)?, mirror)?),
            Command::Thicken => {
                cage.thicken(distance)?;
                Vec::new()
            }
            Command::Refine => {
                cage.refine()?;
                Vec::new()
            }
            Command::Delete => {
                cage.delete(&p, &e, &f, mirror)?;
                Vec::new()
            }
        };
        if !within_limit(&cage.faces) {
            return Err(Refusal::Unfit);
        }
        Ok((cage, picks))
    }
}
