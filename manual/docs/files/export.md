# Export

Press Ctrl+E, or choose File > Export…, to send a part to a slicer or another program.

![The Export window with its formats and STL at Medium quality](../img/export-window.png)

## Pick a format

| Format | Use it for |
| --- | --- |
| STL | Any slicer |
| 3MF | A slicer, with the unit in the file |
| 3MF project | Slicers based on Orca, with one object per body in its name and color |
| STEP | Another CAD program, it keeps the exact surfaces |
| GLB | A viewer, with body names and colors |
| DXF, SVG | A laser cutter, it draws one sketch or one flat face |

The line under the buttons says what the format keeps.

## Settings

1. **Bodies** shows when there are several: All, or only the selected ones. Files then picks One file or One file per body.
2. **Quality** sets how closely the triangles follow a curve. Medium suits most prints, High suits large smooth curves, Low suits a quick test. The line below says how far off it may be.
3. **More options** has the Unit, binary or ASCII for STL, and the triangle sizes by hand. Leave the unit on Millimeter, since a slicer reads the numbers as they are.

Press the button at the bottom, such as Export STL, and pick where the file goes. If a step failed, a warning names it, because its shape is missing from the file.

## A sketch or a flat face as DXF or SVG

Both draw at true size, in millimeters.

1. Right-click a sketch in the Items card and choose Export as DXF… or Export as SVG….
   For a face, right-click it in the view and choose Export face as DXF… or Export face as SVG….
2. Set Tolerance, then export.

A face keeps its holes. Lines, arcs and circles stay exact, other curves become short straight lines within Tolerance.
