# Overhang

Overhang paints the faces that lean out too far to print without support. Check it while turning the part is still easy.

![A T shaped part seen from below, red where it needs support, beside the Overhang card](../img/overhang-from-below.png)

1. Under Inspect, open Analyze and pick Overhang.
2. Red faces need support. Blue faces are walls or steep undersides that print as they are, and green faces point up.
3. Pick Overhang again to switch it off.

For a count of the overhangs with the area of each, its face and its height above the bed, run [Printability](printability.md).

The Overhang analysis panel has two settings.

| Setting | What it does | Starts at |
| --- | --- | --- |
| Build direction | The direction your printer stacks its layers | +Z |
| Threshold | Downward faces flatter than this angle need support | 45° |
