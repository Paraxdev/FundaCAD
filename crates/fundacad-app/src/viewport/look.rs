//! How the bodies draw for a frame, read off the Display settings: FundaCAD 1's Matcap view mode, its x-ray and its
//! wireframe (bodyFinish.ts), packed for the shader. Path traced is not built yet and draws as Realtime.

#[cfg(test)]
#[path = "look_tests.rs"]
mod tests;

use super::display::{Display, Matcap, Stripes, ViewMode};

/// bodyFinish.ts XRAY_OPACITY.
pub const XRAY_OPACITY: f32 = 0.35;

/// viewport.ts EDGE_WIRE, the wire colour as sRGB: dark idle edges would vanish with no faces behind them.
pub const EDGE_WIRE: u32 = 0xc4ced9;

/// edgeLines.ts EDGE_IDLE_COLOR, the outline every model edge draws in.
pub const EDGE_IDLE: u32 = 0x1b1f24;

/// viewport.ts EDGE_PICKABLE, every edge while a tool asks for edges.
pub const EDGE_PICKABLE: u32 = 0xd98a4a;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Shading {
    #[default]
    Lit,
    Matcap {
        style: Matcap,
        tint: bool,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Faces {
    #[default]
    Solid,
    /// Blended at this opacity, writing no depth.
    SeeThrough(f32),
    /// Drawn as nothing but the hover and selection on them, so only the edges show, hidden ones included.
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub shading: Shading,
    pub faces: Faces,
    /// renderPrefs.ts brightness, what the shading is scaled by.
    pub brightness: f32,
    /// overlays.ts makeZebraMaterial in place of the shading.
    pub zebra: Option<Stripes>,
    /// viewport.ts applyAnalysis "component": each body in its own hue.
    pub body_colors: bool,
    /// The room light, materials, cast shadows and floor, on solid lit bodies only.
    pub studio: Option<super::studio_look::StudioLook>,
    /// The Printed look's layer height in millimetres on solid lit bodies, 0 while it is off.
    pub printed: f32,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            shading: Shading::default(),
            faces: Faces::default(),
            brightness: 1.0,
            zebra: None,
            body_colors: false,
            studio: None,
            printed: 0.0,
        }
    }
}

impl Look {
    pub fn of(d: &Display) -> Self {
        let shading = match d.view_mode {
            ViewMode::Matcap => Shading::Matcap { style: d.matcap, tint: d.matcap_tint },
            ViewMode::Realtime | ViewMode::Pathtraced => Shading::Lit,
        };
        // Wireframe turns colour writes off over whatever opacity x-ray left, so it wins.
        let faces = if d.wireframe {
            Faces::Hidden
        } else if d.xray {
            Faces::SeeThrough(XRAY_OPACITY)
        } else {
            Faces::Solid
        };
        let rich = d.workspace == super::studio::Workspace::Render;
        let studio =
            (shading == Shading::Lit && faces == Faces::Solid && !d.zebra).then(|| super::studio_look::StudioLook {
                room: d.trace.room,
                pano: d.trace.pano,
                turn: d.trace.turn,
                behind: d.trace.behind,
                key: d.studio.key(),
                shadows: d.studio.shadows,
                floor: rich && d.studio.ground == super::studio::Ground::Shadow,
                placed: d.studio.placed,
                bloom: d.trace.bloom,
                refraction: super::refract::Refraction::Full,
                rich,
            });
        let printed = if d.studio.printed && shading == Shading::Lit && faces == Faces::Solid && !d.zebra {
            d.studio.layer_height
        } else {
            0.0
        };
        Self {
            shading,
            faces,
            brightness: d.studio.brightness,
            zebra: d.zebra.then_some(d.stripes),
            body_colors: d.body_colors,
            studio,
            printed,
        }
    }

    /// Whether bodies draw with all the Render workspace adds.
    pub fn rich(self) -> bool {
        self.studio.is_some_and(|s| s.rich)
    }

    /// Whether the faces blend over what is behind them instead of hiding it.
    pub fn blended(self) -> bool {
        self.faces != Faces::Solid
    }

    /// Whether the body edges draw as wire lines.
    pub fn wire(self) -> bool {
        self.faces == Faces::Hidden
    }

    /// The shader's `look`: x 1 for matcap, y the matcap style, z 1 to tint it with the body colour, w the face opacity.
    pub fn uniform(self) -> [f32; 4] {
        let alpha = match self.faces {
            Faces::Solid => 1.0,
            Faces::SeeThrough(a) => a,
            Faces::Hidden => 0.0,
        };
        match self.shading {
            Shading::Lit => [0.0, 0.0, 0.0, alpha],
            Shading::Matcap { style, tint } => {
                let at = Matcap::ALL.iter().position(|m| *m == style).unwrap_or(0);
                [1.0, at as f32, f32::from(u8::from(tint)), alpha]
            }
        }
    }

    /// The shader's `light`: x the gain on the shading, lit or matcap, as matcap.ts scales its tint by brightness too,
    /// y `Stripes::uniform` for zebra stripes, z 1 to colour each body.
    pub fn light(self) -> [f32; 4] {
        [self.gain(), self.zebra.map_or(0.0, Stripes::uniform), f32::from(u8::from(self.body_colors)), 0.0]
    }

    /// The brightness everything is lit at. Outside the Render workspace's look it stops at a floor, as a black
    /// modelling view would read as a fault: MODEL_FLOOR, or for a panorama, which can be a night sky, what brings
    /// its mean light to PANO_FLOOR.
    pub fn gain(self) -> f32 {
        if self.rich() {
            return self.brightness;
        }
        let pano = self.studio.and_then(|s| s.pano).and_then(super::panorama::mean_light);
        self.brightness.max(pano.map_or(MODEL_FLOOR, |mean| PANO_FLOOR / mean.max(1e-4)))
    }
}

/// FundaCAD 1's lowest brightness, the least the Model workspace shading is lit at.
pub const MODEL_FLOOR: f32 = 0.4;

/// The least mean light of a panorama in the Model workspace.
pub const PANO_FLOOR: f32 = 0.2;

/// The width of one extruded line, which the top infill and bridged strands are drawn at.
pub const PRINT_LINE_WIDTH: f32 = 0.42;

impl Look {
    /// The shader's `print`: x the layer height, 0 while the Printed look is off, y the height of the build plate
    /// under the bodies, z the width of an extruded line.
    pub fn print(self, plate: f32) -> [f32; 4] {
        [self.printed, plate, PRINT_LINE_WIDTH, 0.0]
    }
}

/// A linear colour as sRGB.
pub fn srgb(c: [f32; 3]) -> u32 {
    let byte = |c: f32| {
        let c = c.clamp(0.0, 1.0);
        let c = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
        (c * 255.0).round() as u32
    };
    byte(c[0]) << 16 | byte(c[1]) << 8 | byte(c[2])
}

/// An sRGB colour as linear RGBA.
pub fn linear(rgb: u32, alpha: f32) -> [f32; 4] {
    let c = |shift: u32| {
        let v = ((rgb >> shift) & 0xff) as f32 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    [c(16), c(8), c(0), alpha]
}

/// FundaCAD 1's renderPrefs tangentEdges, how the edges where two faces meet smoothly draw.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tangent {
    Show,
    #[default]
    Faint,
    Hide,
}

static TANGENT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(1);

impl Tangent {
    pub const ALL: [Tangent; 3] = [Tangent::Show, Tangent::Faint, Tangent::Hide];

    pub fn now() -> Tangent {
        Self::ALL.get(usize::from(TANGENT.load(std::sync::atomic::Ordering::Relaxed))).copied().unwrap_or_default()
    }

    pub fn set(self) {
        TANGENT.store(self as u8, std::sync::atomic::Ordering::Relaxed);
    }

    /// The colour a tangent edge draws in, beside the line list's own `rgb`.
    pub fn colour(self, rgb: u32) -> [f32; 4] {
        match self {
            Tangent::Show => linear(rgb, 1.0),
            Tangent::Faint => faint(rgb),
            Tangent::Hide => [0.0; 4],
        }
    }
}

/// edgeLines.ts faded: a tangent edge's colour, its own this far toward a mid grey, mixed in linear light as
/// THREE.Color.lerp does.
pub fn faint(rgb: u32) -> [f32; 4] {
    const TOWARD: u32 = 0x76808a;
    const MIX: f32 = 0.6;
    let (a, b) = (linear(rgb, 1.0), linear(TOWARD, 1.0));
    [0, 1, 2, 3].map(|i| a[i] + (b[i] - a[i]) * MIX)
}
