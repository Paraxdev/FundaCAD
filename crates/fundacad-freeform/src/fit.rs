use crate::cage::{Cage, Problem};
use crate::surface::Smooth;
use crate::vec3::*;

const ROUNDS: usize = 300;
/// Every share a point has in its own place on the surface lies between a ninth and one, this pace suits them all.
const PACE: f64 = 1.5;

impl Cage {
    /// Moves the named points so the surface passes through the places given for them. The rest of the cage stays.
    pub fn pass_through(&mut self, wanted: &[(u32, P3)]) -> Result<(), Problem> {
        let smooth = Smooth::new(self, 0)?;
        let size = wanted.iter().flat_map(|(v, p)| [length(*p), length(self.points[*v as usize])]).fold(1e-6, f64::max);
        for _ in 0..ROUNDS {
            let spots = smooth.shape(&self.points).spots;
            let mut worst: f64 = 0.0;
            for &(v, place) in wanted {
                let gap = sub(place, spots[v as usize]);
                worst = worst.max(length(gap));
                let p = &mut self.points[v as usize];
                *p = add(*p, scale(gap, PACE));
            }
            if worst <= size * 1e-11 {
                break;
            }
        }
        Ok(())
    }

    /// Moves every point so the surface passes through where the points are now.
    pub(crate) fn settle(&mut self) {
        let wanted: Vec<(u32, P3)> = (0..).zip(self.points.iter().copied()).collect();
        let _ = self.pass_through(&wanted);
    }

    /// Stretches the cage along the three axes until the surface, not the cage, fills the box.
    pub(crate) fn fill(&mut self, low: P3, high: P3) -> Result<(), Problem> {
        let spots = Smooth::new(self, 3)?.shape(&self.points).spots;
        let mut bounds = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in spots {
            for i in 0..3 {
                bounds.0[i] = bounds.0[i].min(p[i]);
                bounds.1[i] = bounds.1[i].max(p[i]);
            }
        }
        self.map_points(|p| {
            std::array::from_fn(|i| {
                let span = bounds.1[i] - bounds.0[i];
                if span > 1e-12 {
                    low[i] + (p[i] - bounds.0[i]) * (high[i] - low[i]) / span
                } else {
                    p[i]
                }
            })
        });
        Ok(())
    }
}
