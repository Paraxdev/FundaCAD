# Overhang

Overhang paints the faces that lean out too far to print without support. Check it while turning the part is still easy.

![A T shaped part seen from below, red where it needs support, beside the Overhang card](../img/overhang-from-below.png)

1. Under Inspect, open Analyze and pick Overhang.
2. Look for red. The card on the side says what each color means.
3. Turn the part, or change its shape, until the red is gone or small enough to live with.
4. Press Esc to switch it off.

| Color | Meaning |
| --- | --- |
| Red | Needs support |
| Blue | A wall or a steep underside, prints as is |
| Green | Faces up |

| Setting | What it does | Starts at |
| --- | --- | --- |
| Build direction | The direction your printer stacks its layers | +Z |
| Threshold | Downward faces flatter than this angle need support | 45° |

For a list of the overhangs with the area of each and its height above the bed, run [Printability](printability.md).
