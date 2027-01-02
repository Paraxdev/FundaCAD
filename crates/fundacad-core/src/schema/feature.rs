//! The timeline's features: `CoreFeature` and `PluginFeature` in `src/types.ts`,
//! as the handlers of the Python engine's `builder.py` read them.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::selector::{Axis3, Selector};
use super::sketch::{plain_struct, SketchConstraint, SketchEntity, SketchPattern, TextAlign, TextStyle};
use super::value::{nullable, open_enum, tagged_enum, Extra, Num, OneOrMany, Real, Vec3};
use super::FaceColorRuns;

open_enum! {
    pub enum Plane3 { XY = "XY", XZ = "XZ", YZ = "YZ" }
}

plain_struct!(
    /// An arbitrary plane in world mm; the in-plane Y axis is `normal x xdir`.
    PlaneDef { origin: Vec3, normal: Vec3, xdir: Vec3 }
);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PlaneSpec {
    Named(Plane3),
    Def(PlaneDef),
}

plain_struct!(AxisLine { origin: Vec3, dir: Vec3 });

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum AxisSpec {
    Named(Axis3),
    Line(AxisLine),
}

plain_struct!(DatumAxisRef { datum: String });

/// A circular pattern's `axis`. Every form but X, Y and Z is an object, which a
/// build from before them refuses; a bare datum id it would turn about world Z.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PatternAxis {
    Named(Axis3),
    Line(AxisLine),
    Datum(DatumAxisRef),
}

open_enum! {
    /// `new | join | cut | intersect`, the extrude family's boolean.
    pub enum Operation { New = "new", Join = "join", Cut = "cut", Intersect = "intersect" }
}
open_enum! {
    pub enum BooleanOp { Union = "union", Subtract = "subtract", Intersect = "intersect" }
}
open_enum! {
    pub enum PressPullMode { Auto = "auto", Join = "join", Cut = "cut", New = "new", Intersect = "intersect" }
}
open_enum! {
    /// `axis` moves the face along the axis its walls run along, so a hole deepens.
    pub enum PressPullDirection { Normal = "normal", Axis = "axis" }
}
open_enum! {
    pub enum JointMode { Rigid = "rigid", Revolute = "revolute", Slider = "slider" }
}
open_enum! {
    pub enum HoleType { Simple = "simple", Counterbore = "counterbore", Countersink = "countersink", Insert = "insert" }
}
open_enum! {
    pub enum HoleStandard { Clearance = "clearance", Tap = "tap", Custom = "custom" }
}
open_enum! {
    pub enum HoleFit { Close = "close", Normal = "normal", Loose = "loose" }
}
open_enum! {
    pub enum HoleExtent { Blind = "blind", Through = "through" }
}
open_enum! {
    pub enum ImportFormat { Stl = "stl", ThreeMf = "3mf", Step = "step", Obj = "obj", Brep = "brep", Glb = "glb", Iges = "iges", Fcstd = "fcstd", Ply = "ply", Off = "off", Amf = "amf", Gltf = "gltf", Vrml = "vrml", X3d = "x3d", Xbf = "xbf", Rhino = "3dm", Ifc = "ifc", Dxf = "dxf", Fbx = "fbx", ThreeDs = "3ds", Svg = "svg", Blend = "blend" }
}
open_enum! {
    /// Which areas of a sketch's closed outlines are filled: absent fills every
    /// outline, `evenodd` the areas inside an odd number of them.
    pub enum FillRule { EvenOdd = "evenodd" }
}
open_enum! {
    /// A path pattern's copies over the whole length, or `spacing` apart. Absent means `distance` once `spacing` is set.
    pub enum PathSpread { Even = "even", Distance = "distance" }
}
open_enum! {
    /// Whether each copy of a path pattern turns with the path.
    pub enum PathOrientation { Follow = "follow", Keep = "keep" }
}
open_enum! {
    /// How a loft leaves a profile at its end: `straight` out of the profile, `tangent` to the face it lies on.
    pub enum LoftEnd { Free = "free", Straight = "straight", Tangent = "tangent" }
}
open_enum! {
    /// How a bridge meets a curve: at its end, running on along it, or bending on like it.
    pub enum BridgeEnd { Touch = "touch", Tangent = "tangent", Curvature = "curvature" }
}
open_enum! {
    pub enum SplitKeep { Top = "top", Bottom = "bottom", Both = "both" }
}

/// Every feature's `id`, its type's own fields, the `activeWhen` any feature may
/// carry (the Python engine's `builder.py` `_is_inactive`), and the keys this build does not know.
macro_rules! feature_struct {
    ($(#[$meta:meta])* $name:ident { $($(#[$fmeta:meta])* $field:ident : $ty:ty),* $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct $name {
            pub id: String,
            $($(#[$fmeta])* pub $field: $ty,)*
            /// Built only while this resolves to non-zero.
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub active_when: Option<Num>,
            #[serde(flatten)]
            pub extra: Extra,
        }
    };
}

feature_struct!(
    /// `planeId` (a datum) or `face` make the sketch follow; `plane` is the resolved cache.
    SketchFeature {
        plane: PlaneSpec,
        #[serde(default, skip_serializing_if = "Option::is_none")] plane_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] face: Option<Selector>,
        #[serde(default, skip_serializing_if = "Option::is_none")] at: Option<Vec3>,
        entities: Vec<SketchEntity>,
        #[serde(default, skip_serializing_if = "Option::is_none")] constraints: Option<Vec<SketchConstraint>>,
        #[serde(default, skip_serializing_if = "Option::is_none")] patterns: Option<Vec<SketchPattern>>,
        #[serde(default, skip_serializing_if = "Option::is_none")] name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] fill_rule: Option<FillRule>,
    }
);

feature_struct!(Extrude {
    sketch: String,
    distance: Num,
    operation: Operation,
    /// Interior points of the chosen profile areas.
    #[serde(default, skip_serializing_if = "Option::is_none")] regions: Option<Vec<Vec3>>,
    /// The legacy single-area form of `regions`.
    #[serde(default, skip_serializing_if = "Option::is_none")] region: Option<Vec3>,
    #[serde(default, skip_serializing_if = "Option::is_none")] hidden_bodies: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")] targets: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")] symmetric: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")] taper: Option<Num>,
    /// Absent means `sketch`; `offset`, `face`, `plane` or `point` move the start.
    #[serde(default, skip_serializing_if = "Option::is_none")] start_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] start_offset: Option<Num>,
    #[serde(default, skip_serializing_if = "Option::is_none")] start_face: Option<Selector>,
    #[serde(default, skip_serializing_if = "Option::is_none")] start_plane: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] start_point: Option<PointRef>,
    /// Absent means `distance`; else `upToFace`, `upToPlane`, `upToPoint` or `throughAll`.
    #[serde(default, skip_serializing_if = "Option::is_none")] end_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] up_to_face: Option<Selector>,
    #[serde(default, skip_serializing_if = "Option::is_none")] up_to_plane: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] up_to_point: Option<PointRef>,
    /// Along the travel past an up to target, negative stops short of it.
    #[serde(default, skip_serializing_if = "Option::is_none")] end_offset: Option<Num>,
    /// A second side opposite the first, with its own end and taper.
    #[serde(default, skip_serializing_if = "Option::is_none")] two_sided: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")] distance2: Option<Num>,
    #[serde(default, skip_serializing_if = "Option::is_none")] taper2: Option<Num>,
    #[serde(default, skip_serializing_if = "Option::is_none")] end_type2: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] up_to_face2: Option<Selector>,
    #[serde(default, skip_serializing_if = "Option::is_none")] up_to_plane2: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] up_to_point2: Option<PointRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")] end_offset2: Option<Num>,
    /// A wall `thickness` thick along `curves` (every curve when absent) instead of the closed areas.
    #[serde(default, skip_serializing_if = "Option::is_none")] thin: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")] curves: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")] thickness: Option<Num>,
    /// `center` (absent), `inside`, `outside` or `twoSides`, the last `thickness2` outside.
    #[serde(default, skip_serializing_if = "Option::is_none")] side: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] thickness2: Option<Num>,
});

/// A datum point's id, or a model vertex: the vertex of `body` nearest `point`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PointRef {
    Datum(String),
    Vertex {
        point: Vec3,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        body: Option<String>,
    },
}

feature_struct!(
    /// A surface over one closed loop on a single body, a separate one unless it joins.
    FillSurface {
        edges: OneOrMany<Selector>,
        /// How the edges meet the face beside them: `touch` (absent), `tangent` or `curvature`.
        #[serde(default, skip_serializing_if = "Option::is_none")] continuity: Option<String>,
        /// The edges of the loop that touch whatever `continuity` says, and those that do one of the others.
        #[serde(default, skip_serializing_if = "Option::is_none")] touch: Option<OneOrMany<Selector>>,
        #[serde(default, skip_serializing_if = "Option::is_none")] tangent: Option<OneOrMany<Selector>>,
        #[serde(default, skip_serializing_if = "Option::is_none")] curvature: Option<OneOrMany<Selector>>,
        /// Sews the patch into the open surface its edges are on.
        #[serde(default, skip_serializing_if = "Option::is_none")] join: Option<bool>,
    }
);

feature_struct!(
    /// The smooth surface a cage of points and faces settles on.
    Freeform {
        /// What `points` are measured from. The planes of `symmetry` run through it.
        #[serde(default, skip_serializing_if = "Option::is_none")] origin: Option<Vec3>,
        points: Vec<Vec3>,
        /// Point numbers, counterclockwise seen from outside.
        faces: Vec<Vec<u32>>,
        /// Edges that stay sharp, as pairs of point numbers.
        #[serde(default, skip_serializing_if = "Option::is_none")] creases: Option<Vec<[u32; 2]>>,
        /// `x`, `y`, `z`: the directions the editor mirrors. The cage itself is always whole.
        #[serde(default, skip_serializing_if = "Option::is_none")] symmetry: Option<Vec<String>>,
        /// Absent makes a solid of a closed cage, `surface` leaves it a skin.
        #[serde(default, skip_serializing_if = "Option::is_none")] result: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] operation: Option<Operation>,
        #[serde(default, skip_serializing_if = "Option::is_none")] targets: Option<Vec<String>>,
    }
);

feature_struct!(
    /// `profile`: -1 chamfer, 0 circular, +1 sharp corner.
    Fillet {
        edges: OneOrMany<Selector>,
        radius: Num,
        #[serde(default, skip_serializing_if = "Option::is_none")] profile: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] size_type: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] continuity: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] tangent_edges: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")] draft: Option<bool>,
    }
);

feature_struct!(Chamfer {
    edges: OneOrMany<Selector>,
    distance: Num,
    #[serde(default, skip_serializing_if = "Option::is_none")] chamfer_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] distance2: Option<Num>,
    #[serde(default, skip_serializing_if = "Option::is_none")] tangent_edges: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")] draft: Option<bool>,
});

feature_struct!(PressPull {
    face: OneOrMany<Selector>,
    distance: Num,
    /// Absent when `mode` decides.
    #[serde(default, skip_serializing_if = "Option::is_none")] operation: Option<Operation>,
    #[serde(default, skip_serializing_if = "Option::is_none")] body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] up_to: Option<Selector>,
    /// A datum plane id or XY, XZ, YZ, an `upTo` alternative.
    #[serde(default, skip_serializing_if = "Option::is_none")] up_to_plane: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] up_to_point: Option<PointRef>,
    /// Along the push past the up to target, negative stops short of it.
    #[serde(default, skip_serializing_if = "Option::is_none")] up_to_offset: Option<Num>,
    #[serde(default, skip_serializing_if = "Option::is_none")] taper: Option<Num>,
    #[serde(default, skip_serializing_if = "Option::is_none")] mode: Option<PressPullMode>,
    /// Absent means `normal`.
    #[serde(default, skip_serializing_if = "Option::is_none")] direction: Option<PressPullDirection>,
    /// The bodies a non-auto `mode` combines its prism with.
    #[serde(default, skip_serializing_if = "Option::is_none")] targets: Option<Vec<String>>,
    /// Absent means true.
    #[serde(default, skip_serializing_if = "Option::is_none")] follow_tangent: Option<bool>,
    /// A flat face's fillets and chamfers come off and go back on at their size. Absent means false, the face
    /// rises or sinks inside them.
    #[serde(default, skip_serializing_if = "Option::is_none")] keep_blends: Option<bool>,
    /// With `keep_blends`, blends that do not come off move with the end of the body they are on. Absent means false,
    /// as such a face was pushed before.
    #[serde(default, skip_serializing_if = "Option::is_none")] lift_blends: Option<bool>,
    /// With `keep_blends`, fillets on a body from a file are known by their shape. Absent means false, as such a face
    /// was pushed before.
    #[serde(default, skip_serializing_if = "Option::is_none")] read_blends: Option<bool>,
    /// Sweep a small facet on an imported solid instead of extending its neighbors.
    #[serde(default, skip_serializing_if = "Option::is_none")] allow_facets: Option<bool>,
});

feature_struct!(DeleteFace {
    face: OneOrMany<Selector>,
    #[serde(default, skip_serializing_if = "Option::is_none")] body: Option<String>,
});

plain_struct!(PlaneName { name: Plane3 });

/// A mirror's `plane`, a world or datum plane by name. A mirror naming `bodies` writes `{name}`, which older builds
/// refuse, rather than a bare name they would read as a mirror of the active body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MirrorPlane {
    Named(Plane3),
    Ref(PlaneName),
}

impl MirrorPlane {
    pub fn name(&self) -> &str {
        match self {
            MirrorPlane::Named(n) => n.as_str(),
            MirrorPlane::Ref(r) => r.name.as_str(),
        }
    }
}

feature_struct!(Mirror {
    plane: MirrorPlane,
    #[serde(default, skip_serializing_if = "Option::is_none")] bodies: Option<Vec<String>>,
});

feature_struct!(
    /// `axisEdge` makes the axis follow a model edge, with `axis` as the cache.
    Revolve {
        sketch: String,
        axis: AxisSpec,
        #[serde(default, skip_serializing_if = "Option::is_none")] axis_edge: Option<Selector>,
        angle: Num,
        #[serde(default, skip_serializing_if = "Option::is_none")] pitch: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] operation: Option<Operation>,
        #[serde(default, skip_serializing_if = "Option::is_none")] targets: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")] regions: Option<Vec<Vec3>>,
    }
);

open_enum! {
    pub enum RibKind { Rib = "rib", Web = "web" }
}

feature_struct!(
    /// A wall `thickness` thick from open sketch `curves` (every open one when absent) to the part. A `rib` fills
    /// within the sketch plane, a `web` runs along its normal.
    Rib {
        sketch: String,
        #[serde(default, skip_serializing_if = "Option::is_none")] curves: Option<Vec<String>>,
        kind: RibKind,
        thickness: Num,
        /// `center` (absent), `inside` or `outside`.
        #[serde(default, skip_serializing_if = "Option::is_none")] side: Option<String>,
        /// Away from the side the wall fills on its own.
        #[serde(default, skip_serializing_if = "Option::is_none")] flip: Option<bool>,
        /// Absent means up to the part.
        #[serde(default, skip_serializing_if = "Option::is_none")] depth: Option<Num>,
        /// Absent means the shown body the line reaches.
        #[serde(default, skip_serializing_if = "Option::is_none")] body: Option<String>,
    }
);

plain_struct!(LoftProfile { sketch: String, region: Vec3 });

feature_struct!(Loft {
    #[serde(default, skip_serializing_if = "Option::is_none")] profiles: Option<Vec<LoftProfile>>,
    /// The legacy whole-sketch form of `profiles`.
    #[serde(default, skip_serializing_if = "Option::is_none")] sketches: Option<Vec<String>>,
    /// At the first profile, absent means free.
    #[serde(default, skip_serializing_if = "Option::is_none")] start: Option<LoftEnd>,
    /// How far `start` reaches as a share of the way to the next profile. Absent means 1.
    #[serde(default, skip_serializing_if = "Option::is_none")] start_strength: Option<Num>,
    /// At the last profile, absent means free.
    #[serde(default, skip_serializing_if = "Option::is_none")] end: Option<LoftEnd>,
    #[serde(default, skip_serializing_if = "Option::is_none")] end_strength: Option<Num>,
    #[serde(default, skip_serializing_if = "Option::is_none")] operation: Option<Operation>,
    #[serde(default, skip_serializing_if = "Option::is_none")] targets: Option<Vec<String>>,
});

feature_struct!(Sweep {
    profile: String,
    /// World point inside the chosen area. Without it, sweep the whole sketch.
    #[serde(default, skip_serializing_if = "Option::is_none")] region: Option<Vec3>,
    path: String,
    /// Degrees the profile turns about the path up to its end, right handed about the way it runs. Absent means 0.
    #[serde(default, skip_serializing_if = "Option::is_none")] twist: Option<Num>,
    /// The profile's size at the end of the path, as a factor. Absent means 1.
    #[serde(default, skip_serializing_if = "Option::is_none")] end_scale: Option<Num>,
    operation: Operation,
    #[serde(default, skip_serializing_if = "Option::is_none")] targets: Option<Vec<String>>,
});

feature_struct!(
    /// A round tube along a sketch's curves (`path`) or a chain of model edges (`edges`), `diameter` across its outside.
    Pipe {
        #[serde(default, skip_serializing_if = "Option::is_none")] path: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] edges: Option<OneOrMany<Selector>>,
        diameter: Num,
        /// The wall. Absent means solid.
        #[serde(default, skip_serializing_if = "Option::is_none")] thickness: Option<Num>,
        /// Of the pipe's middle line at a sharp corner. Absent or 0 leaves the corner mitered.
        #[serde(default, skip_serializing_if = "Option::is_none")] bend_radius: Option<Num>,
        operation: Operation,
        #[serde(default, skip_serializing_if = "Option::is_none")] targets: Option<Vec<String>>,
    }
);

feature_struct!(
    /// The reference (`planeId`, else `face`, else `plane`) shifted by `shiftX`, `shiftY` and `offset` along its own
    /// axes, then turned there: `tiltX` about its x, `tiltY` about the new y, `spin` about the new normal, in degrees.
    DatumPlane {
        plane: PlaneSpec,
        #[serde(default, skip_serializing_if = "Option::is_none")] offset: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] face: Option<Selector>,
        #[serde(default, skip_serializing_if = "Option::is_none")] at: Option<Vec3>,
        /// The plane touches `face`, of any shape, at the spot nearest `at`.
        #[serde(default, skip_serializing_if = "Option::is_none")] tangent: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")] plane_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] tilt_x: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] tilt_y: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] spin: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] shift_x: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] shift_y: Option<Num>,
        /// Model references the base plane is rebuilt from, ahead of `planeId`
        /// and `face`, with `plane` as the cache when one stops resolving.
        #[serde(default, skip_serializing_if = "Option::is_none")] through: Option<PlaneThrough>,
        /// Fraction 0..1 along the edge of a `normalToEdge` plane.
        #[serde(default, skip_serializing_if = "Option::is_none")] t: Option<Num>,
        /// Degrees about the edge of an `angle` plane.
        #[serde(default, skip_serializing_if = "Option::is_none")] angle: Option<Num>,
    }
);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PlaneThrough {
    /// Halfway between two planes, their bisector when they cross.
    Mid {
        a: PlaneOf,
        b: PlaneOf,
    },
    Points {
        points: Vec<PointAt>,
    },
    /// Normal to `edge` at the datum's `t`, or at `vertex` when given.
    #[serde(rename_all = "camelCase")]
    NormalToEdge {
        edge: Selector,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        vertex: Option<PointAt>,
    },
    /// Through two parallel or crossing coplanar edges.
    TwoEdges {
        a: Selector,
        b: Selector,
    },
    /// Through `edge`, turned the datum's `angle` from the plane `from`.
    Angle {
        edge: Selector,
        from: PlaneOf,
    },
}

/// A plane a datum is built from: a flat face, or XY, XZ, YZ or a datum plane id.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PlaneOf {
    Face { face: Selector },
    Named { plane: String },
}

/// A point a datum or a curve is built from. On an edge, `end` (start, end or mid) or else the fraction `t`, with
/// `point` telling which end was meant when an edit reverses the edge. On a face, its centre. In a sketch, point `p` of
/// an entity, counted as the sketch's constraints count it. On a curve, `end` (start or end) of its longest line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PointAt {
    Edge {
        edge: Selector,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        end: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        t: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        point: Option<Vec3>,
    },
    Face {
        face: Selector,
    },
    Datum {
        datum: String,
    },
    Sketch {
        sketch: String,
        entity: String,
        #[serde(default)]
        p: i64,
    },
    Curve {
        curve: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        end: Option<String>,
    },
}

feature_struct!(DatumPoint {
    point: Vec3,
    #[serde(default, skip_serializing_if = "Option::is_none")] name: Option<String>,
    /// The model point it follows, `point` being the cache.
    #[serde(default, skip_serializing_if = "Option::is_none")] at: Option<PointAt>,
});

plain_struct!(
    /// A point a curve runs through, typed or the last place of the model point `on` it follows. A parameter drives a
    /// typed one by its `id`.
    CurvePoint {
        #[serde(default, skip_serializing_if = "Option::is_none")] id: Option<String>,
        x: Num,
        y: Num,
        z: Num,
        #[serde(default, skip_serializing_if = "Option::is_none")] on: Option<PointAt>,
    }
);

feature_struct!(
    /// A line in space other features follow as their path. It is no body.
    Curve {
        #[serde(default, skip_serializing_if = "Option::is_none")] name: Option<String>,
        /// What draws it: `points` (absent as well), `cross` or `bridge`.
        #[serde(default, skip_serializing_if = "Option::is_none")] kind: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] points: Vec<CurvePoint>,
        #[serde(default, skip_serializing_if = "Option::is_none")] smooth: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")] closed: Option<bool>,
        /// A `cross` runs where these two meet: a body, a face or a plane, no sketch.
        #[serde(default, skip_serializing_if = "Option::is_none")] first: Option<SplitCutter>,
        #[serde(default, skip_serializing_if = "Option::is_none")] second: Option<SplitCutter>,
        /// A `bridge` joins these two ends of edges, sketch curves or curves.
        #[serde(default, skip_serializing_if = "Option::is_none")] from: Option<PointAt>,
        #[serde(default, skip_serializing_if = "Option::is_none")] to: Option<PointAt>,
        /// How it leaves `from`, absent means tangent.
        #[serde(default, skip_serializing_if = "Option::is_none")] start: Option<BridgeEnd>,
        /// How far `start` reaches as a share of the way across. Absent means 1.
        #[serde(default, skip_serializing_if = "Option::is_none")] start_strength: Option<Num>,
        /// How it arrives at `to`, absent means tangent.
        #[serde(default, skip_serializing_if = "Option::is_none")] end: Option<BridgeEnd>,
        #[serde(default, skip_serializing_if = "Option::is_none")] end_strength: Option<Num>,
    }
);

feature_struct!(DatumAxis {
    origin: Vec3,
    dir: Vec3,
    #[serde(default, skip_serializing_if = "Option::is_none")] name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] axis_edge: Option<Selector>,
    #[serde(default, skip_serializing_if = "Option::is_none")] through: Option<AxisThrough>,
});

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum AxisThrough {
    Points {
        a: PointAt,
        b: PointAt,
    },
    /// The axis of a cylindrical face.
    Cylinder {
        face: Selector,
    },
    /// Where two planes meet.
    Planes {
        a: PlaneOf,
        b: PlaneOf,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImportNode {
    pub name: String,
    #[serde(default, with = "nullable", skip_serializing_if = "Option::is_none")]
    #[allow(clippy::option_option)]
    pub parent: Option<Option<Real>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

plain_struct!(ImportPart {
    node: Real,
    faces: Real,
    #[serde(default, skip_serializing_if = "Option::is_none")] face_colors: Option<FaceColorRuns>,
    #[serde(default, skip_serializing_if = "Option::is_none")] color: Option<String>,
});
plain_struct!(ImportLink { path: String, stamp: String });
plain_struct!(GeneratedBy { plugin: String, spec: Extra });

feature_struct!(
    /// An imported body, embedded so the file rebuilds without the original.
    Import {
        /// Not read by a rebuild, which loads the stored BREP whatever it came from.
        #[serde(default, skip_serializing_if = "Option::is_none")] format: Option<ImportFormat>,
        name: String,
        /// Content hash in the container's blob store.
        #[serde(default, skip_serializing_if = "Option::is_none")] geom: Option<String>,
        /// The pre-v5 inline base64 BREP, still read, never written.
        #[serde(default, skip_serializing_if = "Option::is_none")] brep: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] source: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] solid: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")] color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] explode: Option<bool>,
        #[serde(default, with = "nullable", skip_serializing_if = "Option::is_none")] nodes: Option<Option<Vec<ImportNode>>>,
        #[serde(default, with = "nullable", skip_serializing_if = "Option::is_none")] parts: Option<Option<Vec<ImportPart>>>,
        /// What the import had to say about the file, repeated by every build.
        #[serde(default, skip_serializing_if = "Option::is_none")] notes: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")] link: Option<ImportLink>,
        #[serde(default, skip_serializing_if = "Option::is_none")] generated_by: Option<GeneratedBy>,
        /// The unit a glTF, VRML or X3D file was read in, for the record, the geometry is already stored in mm.
        #[serde(default, skip_serializing_if = "Option::is_none")] unit: Option<String>,
        /// A dense mesh kept as a read-only reference scan, never sewn into a solid.
        #[serde(default, skip_serializing_if = "Option::is_none")] scan: Option<bool>,
    }
);

/// One more thing a split cuts with, or a curve crosses. Read by its key, a face by its selector.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SplitCutter {
    /// XY, XZ, YZ or a datum plane's id.
    Plane { plane: String },
    /// Every curve of the sketch, run along its normal.
    Sketch { sketch: String },
    /// The skin of a body, which stays.
    Body { body: String },
    /// The whole surface the face lies on.
    Face { face: Selector },
}

feature_struct!(Split {
    #[serde(default, skip_serializing_if = "Option::is_none")] plane: Option<PlaneSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")] plane_id: Option<String>,
    /// Moves the plane along its normal, absent is 0.
    #[serde(default, skip_serializing_if = "Option::is_none")] offset: Option<Num>,
    /// These cut together with the plane, which may then be absent.
    #[serde(default, skip_serializing_if = "Option::is_none")] cutters: Option<Vec<SplitCutter>>,
    keep: SplitKeep,
    #[serde(default, skip_serializing_if = "Option::is_none")] body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] bodies: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")] group_sides: Option<bool>,
});

feature_struct!(
    /// Each disjoint solid of a body becomes a body of its own, the largest keeps the id.
    Separate {
        #[serde(default, skip_serializing_if = "Option::is_none")] body: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] bodies: Option<Vec<String>>,
    }
);

feature_struct!(Imprint {
    sketch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] body: Option<String>,
});

feature_struct!(
    /// The target keeps its id; tools are consumed unless `keepOriginals`.
    BooleanFeature {
        operation: BooleanOp,
        #[serde(default, skip_serializing_if = "Option::is_none")] target: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] tools: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")] keep_originals: Option<bool>,
    }
);

feature_struct!(BoxFeature {
    length: Num, width: Num, height: Num,
    #[serde(default, skip_serializing_if = "Option::is_none")] operation: Option<Operation>,
    #[serde(default, skip_serializing_if = "Option::is_none")] targets: Option<Vec<String>>,
});
feature_struct!(Cylinder {
    radius: Num, height: Num,
    #[serde(default, skip_serializing_if = "Option::is_none")] operation: Option<Operation>,
    #[serde(default, skip_serializing_if = "Option::is_none")] targets: Option<Vec<String>>,
});
feature_struct!(Cone {
    bottom_radius: Num, top_radius: Num, height: Num,
    #[serde(default, skip_serializing_if = "Option::is_none")] operation: Option<Operation>,
    #[serde(default, skip_serializing_if = "Option::is_none")] targets: Option<Vec<String>>,
});
feature_struct!(Sphere {
    radius: Num,
    #[serde(default, skip_serializing_if = "Option::is_none")] operation: Option<Operation>,
    #[serde(default, skip_serializing_if = "Option::is_none")] targets: Option<Vec<String>>,
});
feature_struct!(Torus {
    major_radius: Num, minor_radius: Num,
    #[serde(default, skip_serializing_if = "Option::is_none")] operation: Option<Operation>,
    #[serde(default, skip_serializing_if = "Option::is_none")] targets: Option<Vec<String>>,
});

feature_struct!(Shell {
    thickness: Num,
    #[serde(default, skip_serializing_if = "Option::is_none")] faces: Option<OneOrMany<Selector>>,
});
feature_struct!(OffsetFace {
    faces: OneOrMany<Selector>,
    distance: Num,
    #[serde(default, skip_serializing_if = "Option::is_none")] body: Option<String>,
    /// Absent means true.
    #[serde(default, skip_serializing_if = "Option::is_none")] follow_tangent: Option<bool>,
});
feature_struct!(Thicken {
    #[serde(default, skip_serializing_if = "Option::is_none")] faces: Option<OneOrMany<Selector>>,
    thickness: Num,
    #[serde(default, skip_serializing_if = "Option::is_none")] symmetric: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")] operation: Option<Operation>,
    #[serde(default, skip_serializing_if = "Option::is_none")] targets: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")] body: Option<String>,
});
feature_struct!(Draft { faces: OneOrMany<Selector>, angle: Num, axis: Axis3 });

open_enum! {
    pub enum Hand { Right = "right", Left = "left" }
}

feature_struct!(
    /// A helical groove (`cut`, the default) or ridge (`join`) on a round face found again at every build. Each
    /// `profile` point is `[into, along]` in mm from the face and the profile's centre line; `pitch` is the axial
    /// spacing, the lead `pitch * starts`. `axis` only orients the face, `offset` and `length` run from its first end,
    /// `clearance` sinks the whole thread, and `spec` belongs to the tool that wrote it.
    Thread {
        face: Selector,
        profile: Vec<[Real; 2]>,
        pitch: Num,
        #[serde(default, skip_serializing_if = "Option::is_none")] starts: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] hand: Option<Hand>,
        #[serde(default, skip_serializing_if = "Option::is_none")] axis: Option<Vec3>,
        #[serde(default, skip_serializing_if = "Option::is_none")] offset: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] length: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] clearance: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] operation: Option<Operation>,
        #[serde(default, skip_serializing_if = "Option::is_none")] body: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] spec: Option<Value>,
    }
);

feature_struct!(
    /// A dimension left out comes from `size` (features/holeStandards.ts).
    Hole {
        #[serde(default, skip_serializing_if = "Option::is_none")] face: Option<Selector>,
        #[serde(default, skip_serializing_if = "Option::is_none")] points: Option<Vec<Vec3>>,
        #[serde(default, skip_serializing_if = "Option::is_none")] sketch: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] body: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] hole_type: Option<HoleType>,
        #[serde(default, skip_serializing_if = "Option::is_none")] standard: Option<HoleStandard>,
        #[serde(default, skip_serializing_if = "Option::is_none")] size: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] fit: Option<HoleFit>,
        #[serde(default, skip_serializing_if = "Option::is_none")] diameter: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] extent: Option<HoleExtent>,
        #[serde(default, skip_serializing_if = "Option::is_none")] depth: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] cb_diameter: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] cb_depth: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] cs_diameter: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] cs_angle: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] lead_in: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] drill_point: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")] flip: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")] tapped: Option<bool>,
    }
);

feature_struct!(
    /// Closed sketch areas centered at the face anchor. Flip mirrors the sketch horizontally before rotation.
    Emboss {
        sketch: String,
        face: Selector,
        depth: Num,
        #[serde(default, skip_serializing_if = "Option::is_none")] region: Option<Vec3>,
        #[serde(default, skip_serializing_if = "Option::is_none")] regions: Option<Vec<Vec3>>,
        #[serde(default, skip_serializing_if = "Option::is_none")] operation: Option<Operation>,
        #[serde(default, skip_serializing_if = "Option::is_none")] body: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] point: Option<Vec3>,
        #[serde(default, skip_serializing_if = "Option::is_none")] at: Option<[Num; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")] angle: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] scale: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] flip: Option<bool>,
    }
);

feature_struct!(
    /// Text laid on a face, wrapped around a round one so the letters keep their size. `at`, in fractions of the face's
    /// (u, v) range, wins over `point`; join embosses, cut engraves.
    TextOnFace {
        face: Selector,
        text: String,
        height: Num,
        depth: Num,
        #[serde(default, skip_serializing_if = "Option::is_none")] operation: Option<Operation>,
        #[serde(default, skip_serializing_if = "Option::is_none")] body: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] font: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] style: Option<TextStyle>,
        #[serde(default, skip_serializing_if = "Option::is_none")] align: Option<TextAlign>,
        #[serde(default, skip_serializing_if = "Option::is_none")] angle: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] point: Option<Vec3>,
        #[serde(default, skip_serializing_if = "Option::is_none")] at: Option<[Num; 2]>,
    }
);

feature_struct!(
    /// `features` repeats those features' cuts and joins instead of a body.
    PatternRect {
        count_x: Num,
        count_y: Num,
        spacing_x: Num,
        spacing_y: Num,
        #[serde(default, skip_serializing_if = "Option::is_none")] bodies: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")] features: Option<Vec<String>>,
    }
);
feature_struct!(PatternLinear {
    count: Num, spacing: Num, axis: Axis3,
    #[serde(default, skip_serializing_if = "Option::is_none")] bodies: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")] features: Option<Vec<String>>,
});
feature_struct!(
    /// `axis` is X, Y, Z, a line, or `{datum}` naming a datum axis above the pattern; `axisRef` makes it follow an edge
    /// or face, with the line in `axis` as the cache.
    PatternCircular {
        count: Num, angle: Num, axis: PatternAxis,
        #[serde(default, skip_serializing_if = "Option::is_none")] axis_ref: Option<Selector>,
        #[serde(default, skip_serializing_if = "Option::is_none")] bodies: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")] features: Option<Vec<String>>,
    }
);
feature_struct!(
    /// Along a sketch's curves (`path`) or a chain of model edges (`edges`). The source is copy one and stays, `spread`
    /// picks between the whole length and `spacing` apart.
    PatternPath {
        count: Num,
        #[serde(default, skip_serializing_if = "Option::is_none")] path: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] edges: Option<OneOrMany<Selector>>,
        #[serde(default, skip_serializing_if = "Option::is_none")] spread: Option<PathSpread>,
        #[serde(default, skip_serializing_if = "Option::is_none")] spacing: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] start_offset: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] end_offset: Option<Num>,
        /// Absent means `follow`.
        #[serde(default, skip_serializing_if = "Option::is_none")] orientation: Option<PathOrientation>,
        /// Runs from the path's other end, or round a closed path the other way.
        #[serde(default, skip_serializing_if = "Option::is_none")] reverse: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")] bodies: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")] features: Option<Vec<String>>,
    }
);
feature_struct!(SimplifyMesh { tolerance: Num });
feature_struct!(
    /// `sx`/`sy`/`sz` override `factor` per axis; `about` is held still.
    Scale {
        factor: Num,
        #[serde(default, skip_serializing_if = "Option::is_none")] sx: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] sy: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] sz: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] about: Option<Vec3>,
        #[serde(default, skip_serializing_if = "Option::is_none")] bodies: Option<Vec<String>>,
    }
);
feature_struct!(
    /// Translate in mm, then rotate in degrees about the origin; an absent component is 0.
    Move {
        #[serde(default, skip_serializing_if = "Option::is_none")] dx: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] dy: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] dz: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] rx: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] ry: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] rz: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] bodies: Option<Vec<String>>,
    }
);

plain_struct!(
    /// One side of a joint: a frame on body geometry, on a datum, or given outright.
    MateConnector {
        #[serde(default, skip_serializing_if = "Option::is_none")] body: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] face: Option<Selector>,
        #[serde(default, skip_serializing_if = "Option::is_none")] edge: Option<Selector>,
        #[serde(default, skip_serializing_if = "Option::is_none")] datum: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] origin: Option<Vec3>,
        #[serde(default, skip_serializing_if = "Option::is_none")] zdir: Option<Vec3>,
        #[serde(default, skip_serializing_if = "Option::is_none")] xdir: Option<Vec3>,
        /// A face or edge whose line is the frame: a round face's axis, a flat
        /// face's normal, a circle's centre line or a straight edge.
        #[serde(default, skip_serializing_if = "Option::is_none")] axis: Option<Selector>,
    }
);

feature_struct!(Joint {
    moving: String,
    mate: MateConnector,
    to: MateConnector,
    #[serde(default, skip_serializing_if = "Option::is_none")] mode: Option<JointMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")] flush: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")] offset: Option<Num>,
    #[serde(default, skip_serializing_if = "Option::is_none")] angle: Option<Num>,
    #[serde(default, skip_serializing_if = "Option::is_none")] name: Option<String>,
});
plain_struct!(
    /// One joint of a mechanism. Every field is optional so a nested miss
    /// reaches the handler, which names the joint and the field.
    MechanismJoint {
        #[serde(default, skip_serializing_if = "Option::is_none")] id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] mode: Option<JointMode>,
        #[serde(default, skip_serializing_if = "Option::is_none")] a: Option<MateConnector>,
        #[serde(default, skip_serializing_if = "Option::is_none")] b: Option<MateConnector>,
    }
);

feature_struct!(
    /// Bodies joined into a closed linkage, posed together: `ground` stays put,
    /// `drive` names the joint `offset` (a slider) or `angle` (a revolute) moves,
    /// never below `min` or above `max`.
    Mechanism {
        #[serde(default, skip_serializing_if = "Option::is_none")] ground: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] joints: Option<Vec<MechanismJoint>>,
        #[serde(default, skip_serializing_if = "Option::is_none")] drive: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] offset: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] angle: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] min: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] max: Option<Num>,
        #[serde(default, skip_serializing_if = "Option::is_none")] name: Option<String>,
    }
);
feature_struct!(CleanUp {
    #[serde(default, skip_serializing_if = "Option::is_none")] body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] tolerance: Option<Num>,
});
feature_struct!(RemoveBody { bodies: Vec<String> });

tagged_enum! {
    /// A timeline entry. `Unknown` is a plugin's feature (or one from a newer
    /// build), carried and saved losslessly and never built by the core.
    pub enum Feature, tag = "type", first = ["id"] {
        Sketch(SketchFeature) = "sketch",
        Extrude(Extrude) = "extrude",
        FillSurface(FillSurface) = "fillSurface",
        Freeform(Freeform) = "freeform",
        Fillet(Fillet) = "fillet",
        Chamfer(Chamfer) = "chamfer",
        PressPull(PressPull) = "press-pull",
        DeleteFace(DeleteFace) = "deleteFace",
        Mirror(Mirror) = "mirror",
        Revolve(Revolve) = "revolve",
        Loft(Loft) = "loft",
        Rib(Rib) = "rib",
        Sweep(Sweep) = "sweep",
        Pipe(Pipe) = "pipe",
        DatumPlane(DatumPlane) = "datumPlane",
        DatumPoint(DatumPoint) = "datumPoint",
        DatumAxis(DatumAxis) = "datumAxis",
        Curve(Curve) = "curve",
        Import(Import) = "import",
        Split(Split) = "split",
        Separate(Separate) = "separate",
        Imprint(Imprint) = "imprint",
        Boolean(BooleanFeature) = "boolean",
        Box(BoxFeature) = "box",
        Cylinder(Cylinder) = "cylinder",
        Cone(Cone) = "cone",
        Sphere(Sphere) = "sphere",
        Torus(Torus) = "torus",
        Shell(Shell) = "shell",
        OffsetFace(OffsetFace) = "offsetFace",
        Thicken(Thicken) = "thicken",
        Draft(Draft) = "draft",
        Hole(Hole) = "hole",
        Thread(Thread) = "thread",
        TextOnFace(TextOnFace) = "textOnFace",
        Emboss(Emboss) = "emboss",
        PatternRect(PatternRect) = "patternRect",
        PatternLinear(PatternLinear) = "patternLinear",
        PatternCircular(PatternCircular) = "patternCircular",
        PatternPath(PatternPath) = "patternPath",
        SimplifyMesh(SimplifyMesh) = "simplifyMesh",
        Scale(Scale) = "scale",
        Move(Move) = "move",
        Duplicate(Move) = "duplicate",
        Joint(Joint) = "joint",
        Mechanism(Mechanism) = "mechanism",
        CleanUp(CleanUp) = "cleanUp",
        RemoveBody(RemoveBody) = "removeBody",
    }
}

macro_rules! each_known {
    ($self:ident, $f:ident => $e:expr, $unknown:ident => $u:expr) => {
        match $self {
            Feature::Sketch($f) => $e,
            Feature::Extrude($f) => $e,
            Feature::FillSurface($f) => $e,
            Feature::Freeform($f) => $e,
            Feature::Fillet($f) => $e,
            Feature::Chamfer($f) => $e,
            Feature::PressPull($f) => $e,
            Feature::DeleteFace($f) => $e,
            Feature::Mirror($f) => $e,
            Feature::Revolve($f) => $e,
            Feature::Loft($f) => $e,
            Feature::Rib($f) => $e,
            Feature::Sweep($f) => $e,
            Feature::Pipe($f) => $e,
            Feature::DatumPlane($f) => $e,
            Feature::DatumPoint($f) => $e,
            Feature::DatumAxis($f) => $e,
            Feature::Curve($f) => $e,
            Feature::Import($f) => $e,
            Feature::Split($f) => $e,
            Feature::Separate($f) => $e,
            Feature::Imprint($f) => $e,
            Feature::Boolean($f) => $e,
            Feature::Box($f) => $e,
            Feature::Cylinder($f) => $e,
            Feature::Cone($f) => $e,
            Feature::Sphere($f) => $e,
            Feature::Torus($f) => $e,
            Feature::Shell($f) => $e,
            Feature::OffsetFace($f) => $e,
            Feature::Thicken($f) => $e,
            Feature::Draft($f) => $e,
            Feature::Hole($f) => $e,
            Feature::Thread($f) => $e,
            Feature::TextOnFace($f) => $e,
            Feature::Emboss($f) => $e,
            Feature::PatternRect($f) => $e,
            Feature::PatternLinear($f) => $e,
            Feature::PatternCircular($f) => $e,
            Feature::PatternPath($f) => $e,
            Feature::SimplifyMesh($f) => $e,
            Feature::Scale($f) => $e,
            Feature::Move($f) => $e,
            Feature::Duplicate($f) => $e,
            Feature::Joint($f) => $e,
            Feature::Mechanism($f) => $e,
            Feature::CleanUp($f) => $e,
            Feature::RemoveBody($f) => $e,
            Feature::Unknown($unknown) | Feature::Invalid(super::value::Invalid { raw: $unknown, .. }) => $u,
        }
    };
}

impl Feature {
    /// Empty only for a malformed unknown feature with no string `id`.
    pub fn id(&self) -> &str {
        each_known!(self, f => &f.id, v => v.get("id").and_then(Value::as_str).unwrap_or(""))
    }

    /// `activeWhen`, on a known feature or a plugin's.
    pub fn active_when(&self) -> Option<Num> {
        each_known!(self, f => f.active_when.clone(), v => v.get("activeWhen").and_then(|a| serde_json::from_value(a.clone()).ok()))
    }

    /// The keys a known feature carries without reading them.
    pub fn extra(&self) -> Option<&Extra> {
        each_known!(self, f => Some(&f.extra), _v => None)
    }

    /// The keys a known feature carries and a build ignores. `name` is the
    /// label any feature may carry.
    pub fn unread_fields(&self) -> Vec<&str> {
        self.extra().map(|e| e.keys().map(String::as_str).filter(|k| *k != "name").collect()).unwrap_or_default()
    }

    /// The options set to a value this build does not know and builds without an error, as field, value and what the
    /// build takes instead. Every other option fails its feature on an unknown value.
    pub fn unread_options(&self) -> Vec<(&'static str, &str, &'static str)> {
        fn text<'a>(v: &'a Option<String>, known: &[&str]) -> Option<&'a str> {
            v.as_deref().filter(|v| !v.is_empty() && !known.contains(v))
        }
        fn font<'a>(style: &'a Option<TextStyle>, align: &'a Option<TextAlign>) -> [Found<'a>; 2] {
            [
                ("style", style.as_ref().and_then(TextStyle::unlisted), "regular"),
                ("align", align.as_ref().and_then(TextAlign::unlisted), "left"),
            ]
        }
        type Found<'a> = (&'static str, Option<&'a str>, &'static str);
        let found: Vec<Found> = match self {
            Feature::Fillet(f) => vec![
                ("sizeType", text(&f.size_type, &["radius", "chord"]), "radius"),
                ("continuity", text(&f.continuity, &["G1", "G2", "G3"]), "G1"),
            ],
            Feature::Chamfer(f) => vec![("chamferType", text(&f.chamfer_type, &["equal", "twoDistance"]), "equal")],
            Feature::Freeform(f) => vec![("result", text(&f.result, &["solid", "surface"]), "solid")],
            Feature::PressPull(f) => {
                vec![("direction", f.direction.as_ref().and_then(PressPullDirection::unlisted), "normal")]
            }
            Feature::Hole(f) => vec![
                ("standard", f.standard.as_ref().and_then(HoleStandard::unlisted), "custom"),
                ("fit", f.fit.as_ref().and_then(HoleFit::unlisted), "normal"),
                ("extent", f.extent.as_ref().and_then(HoleExtent::unlisted), "blind"),
            ],
            Feature::Thread(f) => vec![("hand", f.hand.as_ref().and_then(Hand::unlisted), "right")],
            Feature::TextOnFace(f) => font(&f.style, &f.align).to_vec(),
            Feature::Sketch(f) => {
                let texts = f.entities.iter().filter_map(|e| match e {
                    SketchEntity::Text(t) => Some(font(&t.style, &t.align)),
                    _ => None,
                });
                std::iter::once(("fillRule", f.fill_rule.as_ref().and_then(FillRule::unlisted), "every outline filled"))
                    .chain(texts.flatten())
                    .collect()
            }
            _ => return Vec::new(),
        };
        let mut out = Vec::new();
        for (field, value, instead) in found {
            if let Some(value) = value.filter(|v| !out.contains(&(field, *v, instead))) {
                out.push((field, value, instead));
            }
        }
        out
    }

    pub fn is_core_type(type_name: &str) -> bool {
        Self::KNOWN.contains(&type_name)
    }
}
