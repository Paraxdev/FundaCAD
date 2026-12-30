//! The rail while sketching: one flat column of drawing tools, small gaps between the kinds, and each family behind
//! one button whose face is the variant last used.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tool {
    pub action: &'static str,
    pub label: &'static str,
    pub glyph: &'static str,
    /// The short name a family's flyout and hover subtitle show, a catalog key, the label when None.
    pub variant: Option<&'static str>,
}

#[derive(Clone, Copy, Debug)]
pub enum Slot {
    /// A small gap before the slots after it.
    Gap,
    Tool(Tool),
    Family {
        id: &'static str,
        label: &'static str,
        items: &'static [Tool],
    },
}

const fn t(action: &'static str, label: &'static str, glyph: &'static str) -> Tool {
    Tool { action, label, glyph, variant: None }
}

const fn v(action: &'static str, label: &'static str, glyph: &'static str, variant: &'static str) -> Tool {
    Tool { action, label, glyph, variant: Some(variant) }
}

const fn one(action: &'static str, label: &'static str, glyph: &'static str) -> Slot {
    Slot::Tool(t(action, label, glyph))
}

pub const SLOTS: &[Slot] = &[
    Slot::Family {
        id: "line",
        label: "tool.line",
        items: &[t("line", "tool.line", "line"), t("point", "tool.point", "point")],
    },
    one("arc", "tool.arc", "arc"),
    Slot::Family {
        id: "spline",
        label: "tool.spline",
        items: &[t("spline", "tool.spline", "spline"), t("bspline", "tool.bspline", "bspline")],
    },
    Slot::Family {
        id: "rectangle",
        label: "tool.rectangle",
        items: &[
            v("rectangle", "tool.rectangle", "rectangle", "rail.variant.corner"),
            v("centerRectangle", "tool.centerRectangle", "centerRectangle", "rail.variant.center"),
            v("rectangle3", "tool.rectangle3", "rectangle3", "rail.variant.threePoint"),
        ],
    },
    Slot::Family {
        id: "circle",
        label: "tool.circle",
        items: &[
            v("circle", "tool.circle", "circle", "rail.variant.center"),
            v("circle2", "tool.circle2", "circle2", "rail.variant.twoPoint"),
            v("circle3", "tool.circle3", "circle3", "rail.variant.threePoint"),
            t("ellipse", "tool.ellipse", "ellipse"),
        ],
    },
    one("polygon", "tool.polygon", "polygon"),
    one("slot", "tool.slot", "slot"),
    one("text", "tool.text", "text"),
    one("project", "tool.project", "project"),
    Slot::Gap,
    Slot::Family {
        id: "offset",
        label: "tool.offset",
        items: &[
            t("offset", "tool.offset", "offset"),
            t("extend", "tool.extend", "extend"),
            t("break", "tool.break", "break"),
        ],
    },
    one("trim", "tool.trim", "trim"),
    Slot::Family {
        id: "corner",
        label: "tool.fillet",
        items: &[t("fillet-sketch", "tool.fillet", "fillet"), t("chamfer-sketch", "tool.chamfer", "chamfer")],
    },
    Slot::Gap,
    one("move-sketch", "tool.moveRotate", "move"),
    one("mirror-sketch", "tool.mirror", "mirror"),
    Slot::Family {
        id: "pattern",
        label: "tool.pattern",
        items: &[
            t("patternRect", "tool.rectPattern", "patternRect"),
            t("patternCircular", "tool.circularPat", "patternCircular"),
            t("boltCircle", "tool.boltCircle", "boltCircle"),
            t("hexHoles", "tool.hexHoles", "hexHoles"),
            t("honeycomb", "tool.honeycomb", "honeycomb"),
            t("gridHoles", "tool.gridHoles", "gridHoles"),
        ],
    },
    Slot::Gap,
    one("dimension", "tool.dimension", "dimension"),
    Slot::Family {
        id: "constrain",
        label: "tool.constrain",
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
            t("tie-loose-ends", "tool.tieLooseEnds", "coincident"),
        ],
    },
];

#[cfg(test)]
pub fn tools() -> impl Iterator<Item = Tool> {
    SLOTS
        .iter()
        .flat_map(|s| match s {
            Slot::Gap => &[],
            Slot::Tool(t) => std::slice::from_ref(t),
            Slot::Family { items, .. } => items,
        })
        .copied()
}
