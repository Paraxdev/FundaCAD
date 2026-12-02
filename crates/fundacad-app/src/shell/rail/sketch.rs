//! The rail while sketching, FundaCAD 1's ui/railDefs.ts sketchRail: the drawing tools in rail order under small
//! section headers, each family behind one button whose face is the variant last used.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tool {
    pub action: &'static str,
    pub label: &'static str,
    pub glyph: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub enum Slot {
    /// A small header over the slots after it, its label a catalog key.
    Section(&'static str),
    Tool(Tool),
    /// `rows` is the flyout's column height, 0 for one column.
    Family {
        id: &'static str,
        label: &'static str,
        rows: usize,
        items: &'static [Tool],
    },
}

const fn t(action: &'static str, label: &'static str, glyph: &'static str) -> Tool {
    Tool { action, label, glyph }
}

const fn one(action: &'static str, label: &'static str, glyph: &'static str) -> Slot {
    Slot::Tool(t(action, label, glyph))
}

/// Draw, Modify and Constrain, the drawing tools folded into Curve and Shape so the rail stays about a dozen rows.
pub const SLOTS: &[Slot] = &[
    Slot::Section("rail.sketch.draw"),
    Slot::Family {
        id: "curve",
        label: "tool.curve",
        rows: 0,
        items: &[
            t("line", "tool.line", "line"),
            t("arc", "tool.arc", "arc"),
            t("spline", "tool.spline", "spline"),
            t("bspline", "tool.bspline", "bspline"),
        ],
    },
    // A column per kind: rectangles, circles, then the rest.
    Slot::Family {
        id: "shape",
        label: "tool.shape",
        rows: 3,
        items: &[
            t("rectangle", "tool.rectangle", "rectangle"),
            t("centerRectangle", "tool.centerRectangle", "centerRectangle"),
            t("rectangle3", "tool.rectangle3", "rectangle3"),
            t("circle", "tool.circle", "circle"),
            t("circle2", "tool.circle2", "circle2"),
            t("circle3", "tool.circle3", "circle3"),
            t("polygon", "tool.polygon", "polygon"),
            t("slot", "tool.slot", "slot"),
            t("point", "tool.point", "point"),
        ],
    },
    one("text", "tool.text", "text"),
    one("project", "tool.project", "project"),
    Slot::Section("rail.sketch.modify"),
    one("trim", "tool.trim", "trim"),
    Slot::Family {
        id: "offset",
        label: "tool.offset",
        rows: 0,
        items: &[
            t("offset", "tool.offset", "offset"),
            t("extend", "tool.extend", "extend"),
            t("break", "tool.break", "break"),
        ],
    },
    Slot::Family {
        id: "corner",
        label: "tool.fillet",
        rows: 0,
        items: &[t("fillet-sketch", "tool.fillet", "fillet"), t("chamfer-sketch", "tool.chamfer", "chamfer")],
    },
    one("move-sketch", "tool.moveRotate", "move"),
    one("mirror-sketch", "tool.mirror", "mirror"),
    Slot::Family {
        id: "pattern",
        label: "tool.pattern",
        rows: 0,
        items: &[
            t("patternRect", "tool.rectPattern", "patternRect"),
            t("patternCircular", "tool.circularPat", "patternCircular"),
            t("boltCircle", "tool.boltCircle", "boltCircle"),
            t("hexHoles", "tool.hexHoles", "hexHoles"),
            t("honeycomb", "tool.honeycomb", "honeycomb"),
            t("gridHoles", "tool.gridHoles", "gridHoles"),
        ],
    },
    Slot::Section("rail.sketch.constrain"),
    one("dimension", "tool.dimension", "dimension"),
    Slot::Family {
        id: "constrain",
        label: "tool.constrain",
        rows: 0,
        items: &[
            t("horizontal", "tool.horizontal", "horizontal"),
            t("vertical", "tool.vertical", "vertical"),
            t("parallel", "tool.parallel", "parallel"),
            t("perpendicular", "tool.perpendicular", "perpendicular"),
            t("equal", "tool.equal", "equal"),
            t("tangent", "tool.tangent", "tangent"),
            t("coincident", "tool.coincident", "coincident"),
            t("concentric", "tool.concentric", "concentric"),
            t("midpoint", "tool.midpoint", "midpoint"),
            t("collinear", "tool.collinear", "collinear"),
            t("symmetric", "tool.symmetric", "symmetric"),
            t("fix", "tool.fix", "fix"),
        ],
    },
    one("tie-loose-ends", "tool.tieLooseEnds", "coincident"),
];

#[cfg(test)]
pub fn tools() -> impl Iterator<Item = Tool> {
    SLOTS
        .iter()
        .flat_map(|s| match s {
            Slot::Section(_) => &[],
            Slot::Tool(t) => std::slice::from_ref(t),
            Slot::Family { items, .. } => items,
        })
        .copied()
}
