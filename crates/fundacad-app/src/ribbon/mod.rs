//! The model tools by group, which the rail's category tiles open as one column. A gap splits a group into cards, a
//! family nests its variants in a second column.

#[cfg(test)]
#[path = "groups_tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToolItem {
    pub action: &'static str,
    /// A catalog key, the tool table's own where the tool has one.
    pub label: &'static str,
    pub glyph: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    Tool(ToolItem),
    /// Splits the flyout into its next card.
    Gap,
    /// One row in the flyout that opens its children as a second column.
    Family {
        id: &'static str,
        label: &'static str,
        glyph: &'static str,
        children: &'static [ToolItem],
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Group {
    /// The rail family's id, `heading` the catalog key it shows.
    pub label: &'static str,
    pub heading: &'static str,
    /// The category tile's icon.
    pub glyph: &'static str,
    pub items: &'static [Item],
}

const fn tool(action: &'static str, label: &'static str, glyph: &'static str) -> ToolItem {
    ToolItem { action, label, glyph }
}

const fn one(action: &'static str, label: &'static str, glyph: &'static str) -> Item {
    Item::Tool(tool(action, label, glyph))
}

/// Sketch stands alone on the rail, ahead of the categories.
pub const SKETCH: ToolItem = tool("sketch", "tool.sketch", "sketch");

pub const MODEL: &[Group] = &[
    Group {
        label: "Create",
        heading: "tool.group.create",
        glyph: "extrude",
        items: &[
            one("extrude", "tool.extrude", "extrude"),
            one("revolve", "tool.revolve", "revolve"),
            Item::Family {
                id: "sweep-pipe",
                label: "tool.family.sweepPipe",
                glyph: "sweep",
                children: &[tool("sweep", "tool.sweep", "sweep"), tool("pipe", "tool.pipe", "pipe")],
            },
            one("loft", "tool.loft", "loft"),
            Item::Family {
                id: "rib-web",
                label: "tool.family.ribWeb",
                glyph: "rib",
                children: &[tool("rib", "tool.rib", "rib"), tool("web", "tool.web", "web")],
            },
            Item::Gap,
            Item::Family {
                id: "primitive",
                label: "tool.primitive",
                glyph: "primitive",
                children: &[
                    tool("primitive-box", "feature.box", "box"),
                    tool("primitive-cylinder", "feature.cylinder", "cylinder"),
                    tool("primitive-sphere", "feature.sphere", "sphere"),
                    tool("primitive-cone", "feature.cone", "cone"),
                    tool("primitive-torus", "feature.torus", "torus"),
                ],
            },
            one("node-body", "organic.tool.nodeBody", "organic/nodeBody"),
            one("freeform", "tool.freeform", "freeform"),
            Item::Gap,
            Item::Family {
                id: "plane",
                label: "tool.family.plane",
                glyph: "datumPlane",
                children: &[
                    tool("offset-plane", "tool.offsetPlane", "offsetPlane"),
                    tool("datum-plane", "tool.datumPlane", "datumPlane"),
                    tool("midplane", "tool.midplane", "midplane"),
                    tool("plane-points", "tool.planePoints", "planePoints"),
                    tool("plane-normal-edge", "tool.normalToEdge", "datumPlane"),
                    tool("plane-two-edges", "tool.planeTwoEdges", "datumPlane"),
                    tool("plane-angle", "tool.planeAtAngle", "datumPlane"),
                ],
            },
            Item::Family {
                id: "axis",
                label: "tool.family.axis",
                glyph: "datumAxis",
                children: &[
                    tool("datum-axis", "tool.datumAxis", "datumAxis"),
                    tool("datum-axis-edge", "tool.axisOnEdge", "datumAxis"),
                    tool("axis-cylinder", "tool.axisOfCylinder", "datumAxis"),
                    tool("axis-planes", "tool.axisTwoPlanes", "datumAxis"),
                ],
            },
            Item::Family {
                id: "point-curve",
                label: "tool.family.pointCurve",
                glyph: "curve",
                children: &[
                    tool("datum-point", "tool.datumPoint", "datumPoint"),
                    tool("curve", "tool.curve", "curve"),
                    tool("curve-cross", "tool.curveCross", "curveCross"),
                    tool("curve-bridge", "tool.curveBridge", "curveBridge"),
                ],
            },
        ],
    },
    Group {
        label: "Modify",
        heading: "tool.group.modify",
        glyph: "presspull",
        items: &[
            one("presspull", "tool.pressPull", "presspull"),
            one("fillet", "tool.fillet", "fillet"),
            one("chamfer", "tool.chamfer", "chamfer"),
            Item::Gap,
            one("shell", "tool.shell", "shell"),
            one("draft", "tool.draft", "draft"),
            Item::Family {
                id: "surfaces",
                label: "tool.family.surfaces",
                glyph: "fillSurface",
                children: &[
                    tool("offset-face", "tool.offsetFace", "offsetFace"),
                    tool("fill-surface", "tool.fillSurface", "fillSurface"),
                    tool("thicken", "tool.thicken", "thicken"),
                ],
            },
            Item::Gap,
            one("hole", "tool.hole", "hole"),
            one("thread", "tool.thread", "thread"),
            one("text-on-face", "tool.textOnFace", "text"),
            one("emboss", "tool.emboss", "emboss"),
            one("texture", "texture.tool.texture", "texture/texture"),
        ],
    },
    Group {
        label: "Combine",
        heading: "tool.group.combine",
        glyph: "booleanUnion",
        items: &[
            one("boolean-union", "tool.union", "booleanUnion"),
            one("boolean-subtract", "tool.subtract", "booleanSubtract"),
            one("boolean-intersect", "tool.intersect", "booleanIntersect"),
            Item::Gap,
            one("split", "tool.splitBody", "split"),
            one("separate", "tool.separate", "split"),
        ],
    },
    Group {
        label: "Transform",
        heading: "tool.group.transform",
        glyph: "move",
        items: &[
            one("move", "tool.move", "move"),
            one("scale", "tool.scale", "scale"),
            one("mirror", "tool.mirror", "mirror"),
            Item::Gap,
            Item::Family {
                id: "pattern",
                label: "tool.family.pattern",
                glyph: "patternLinear",
                children: &[
                    tool("pattern-linear", "tool.linearPattern", "patternLinear"),
                    tool("pattern-circular", "tool.circularPattern", "patternCircular"),
                    tool("pattern-path", "tool.pathPattern", "patternPath"),
                    tool("pattern-rect", "tool.rectPattern", "patternRect"),
                ],
            },
        ],
    },
    Group {
        label: "Assemble",
        heading: "tool.group.assemble",
        glyph: "assembly",
        items: &[
            one("joint", "tool.joint", "assembly"),
            one("mechanism", "tool.mechanism", "mechanism"),
            Item::Gap,
            one("parameters", "tool.parameters", "parameters"),
        ],
    },
    Group {
        label: "Inspect",
        heading: "tool.group.inspect",
        glyph: "measure",
        items: &[
            one("measure", "tool.measure", "measure"),
            one("section", "tool.section", "section"),
            one("explode", "tool.explode", "explode"),
            one("properties", "tool.properties", "properties"),
            one("interference", "tool.interference", "interference"),
            Item::Gap,
            Item::Family {
                id: "analyze",
                label: "tool.family.analyze",
                glyph: "stress",
                children: &[
                    tool("stress", "tool.stress", "stress"),
                    tool("draft-analysis", "tool.overhang", "draftAnalysis"),
                    tool("draft-check", "tool.draftCheck", "draft"),
                    tool("printability", "inspect.printability", "check"),
                    tool("bed-fit", "inspect.bedFit", "printing/print"),
                ],
            },
            one("zebra", "tool.zebra", "zebra"),
            one("curvature", "tool.curvature", "curvature"),
            one("component-colors", "tool.bodyColors", "componentColors"),
            Item::Gap,
            one("materials", "tool.materials", "material"),
            one("drawing", "drawings.tool.drawing", "drawings/drawing"),
        ],
    },
    Group {
        label: "Insert",
        heading: "tool.group.insert",
        glyph: "import",
        items: &[
            one("import", "tool.importMesh", "import"),
            one("insert-document", "tool.insertDocument", "insertDocument"),
            one("insert-reference-image", "tool.insertReferenceImage", "refImage"),
            one("fasteners", "screws.tool.fasteners", "screws/fasteners"),
            one("standard-thread", "screws.tool.standardThread", "thread"),
            Item::Family {
                id: "gears",
                label: "tool.family.gears",
                glyph: "gears/gear",
                children: &[
                    tool("gear", "gears.tool.gear", "gears/gear"),
                    tool("belt-pulley", "gears.tool.pulley", "gears/pulley"),
                    tool("printed-bearing", "gears.tool.bearing", "gears/bearing"),
                ],
            },
            Item::Gap,
            Item::Family {
                id: "light",
                label: "tool.family.light",
                glyph: "lightPoint",
                children: &[
                    tool("insert-light-point", "light.point", "lightPoint"),
                    tool("insert-light-spot", "light.spot", "lightSpot"),
                    tool("insert-light-area", "light.area", "lightArea"),
                    tool("insert-light-sun", "light.sun", "lightSun"),
                ],
            },
            Item::Family {
                id: "prop",
                label: "tool.family.prop",
                glyph: "propShelf",
                children: &[
                    tool("insert-prop-shelf", "prop.shelf", "propShelf"),
                    tool("insert-prop-backdrop", "prop.backdrop", "propBackdrop"),
                    tool("insert-prop-box", "prop.box", "box"),
                    tool("insert-prop-cylinder", "prop.cylinder", "cylinder"),
                    tool("insert-prop-sphere", "prop.sphere", "sphere"),
                ],
            },
            Item::Gap,
            one("simplify-mesh", "tool.simplifyMesh", "simplifyMesh"),
            one("clean-up", "tool.cleanUp", "cleanUp"),
            one("compute-all", "tool.computeAll", "computeAll"),
        ],
    },
];

/// FundaCAD.PrintToolbox's tools, FC1's PRINT group, on the rail's Print tile ahead of FundaCAD.Printing's commands.
pub const PRINT: &[ToolItem] = &[
    tool("print-teardrop", "toolbox.tool.teardrop", "toolbox/teardrop"),
    tool("print-roof-bridge", "toolbox.tool.roofBridge", "toolbox/roofBridge"),
    tool("print-counterbore-bridge", "toolbox.tool.counterboreBridge", "toolbox/counterboreBridge"),
    tool("print-sacrificial-layer", "toolbox.tool.sacrificialLayer", "toolbox/sacrificialLayer"),
    tool("print-thread-ribs", "toolbox.tool.threadRibs", "toolbox/threadRibs"),
    tool("print-zip-tie-channel", "toolbox.tool.zipTieChannel", "toolbox/zipTieChannel"),
    tool("print-elephant-foot-chamfer", "toolbox.tool.elephantFootChamfer", "toolbox/elephantFootChamfer"),
    tool("print-vertical-fillet", "toolbox.tool.verticalFillet", "toolbox/verticalFillet"),
    tool("print-lip-groove", "toolbox.tool.lipGroove", "toolbox/lipGroove"),
    tool("print-screw-boss", "toolbox.tool.screwBoss", "toolbox/screwBoss"),
    tool("print-snap-hook", "toolbox.tool.snapHook", "toolbox/snapHook"),
];

#[cfg(test)]
pub fn group(label: &str) -> Option<&'static Group> {
    MODEL.iter().find(|g| g.label == label)
}

/// Every tool of a group, families flattened.
pub fn leaves(g: &Group) -> Vec<ToolItem> {
    g.items
        .iter()
        .flat_map(|i| match i {
            Item::Tool(t) => vec![*t],
            Item::Gap => Vec::new(),
            Item::Family { children, .. } => children.to_vec(),
        })
        .collect()
}
