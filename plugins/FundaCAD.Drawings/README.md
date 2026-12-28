# Technical Drawings

Drawing sheets of the open document: views in first or third angle projection,
hidden lines and center lines, dimensions, a frame with zones and a title
block. Sheets are saved as PDF, SVG or DXF.

- The drawing is kept in the document, so undo and saving cover it.
- Views and dimensions follow the model. A dimension whose edges are gone is
  not drawn. The panel counts those and offers to remove them.
- Sheets are ISO (A4 to A0) or ANSI (A to E). The scale is the largest standard
  one that fits, unless you pick one.
- PDF text is real text in an embedded font. The DXF is R12 in millimeters of
  the page, also when the dimensions are in inches, with a layer for each kind
  of line.

Everything is drawn by `logic-rs`. The engine projects the bodies through the
host's `body.outline` call, see `docs/fc2/plugin-api.md`.
