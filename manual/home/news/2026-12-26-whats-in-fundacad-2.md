---
title: What's in FundaCAD 2
date: 2026-12-26
summary: a house at dusk, a glowing snail and some honest numbers :D
---
v2 can draw this now

![A house with a stone chimney, a slanted cedar roof and lit rooms behind glass at dusk, mirrored in a dark pool](../img/fc2-house.jpg){ .fc-wide width="1920" height="1200" }

it's a normal FundaCAD file, and nothing was painted over afterwards. the building is sketches and extrudes, the trees and chairs are imported meshes, and the photo textures are from [Poly Haven](https://polyhaven.com).

## lights

v1 had one studio setup. v2 has lamps you drag around in the view. drag the handle to compare

<figure class="fc-compare fc-wide" data-fc-at="50">
<div class="fc-compare-side"><p class="fc-compare-label">FundaCAD 1</p><img src="../img/fc2-night-before.jpg" width="1600" height="1000" alt="The snail lighthouse in FundaCAD 1, evenly lit on a plain background"></div>
<div class="fc-compare-side"><p class="fc-compare-label">FundaCAD 2</p><img src="../img/fc2-night-after.jpg" width="1600" height="1000" alt="The same file in FundaCAD 2, a night scene with a warm lamp, colored light on the shell and soft shadows"></div>
<figcaption>The same file in Realtime, the view you work in.</figcaption>
</figure>

## materials

there are 230 to pick from

![Rows of balls, each in another material: metals, plastics, wood, glass, stone, wax and paint](../img/fc2-materials.jpg){ .fc-wide width="1600" height="611" }

or you build your own from nodes

![The node editor with a mushroom cap material, small pictures in the nodes and the result on a ball](../img/fc2-node-editor.jpg){ .fc-wide width="1280" height="900" }

## path tracing

this follows the light through the glass and off the water, for the finished picture

<figure class="fc-compare fc-wide" data-fc-at="50">
<div class="fc-compare-side"><p class="fc-compare-label">FundaCAD 1</p><img src="../img/fc2-house-before.jpg" width="1920" height="1200" alt="The house in FundaCAD 1, with milky white windows, pale stone and a flat, almost white pool"></div>
<div class="fc-compare-side"><p class="fc-compare-label">FundaCAD 2</p><img src="../img/fc2-house-after.jpg" width="1920" height="1200" alt="The same house in FundaCAD 2, with clear windows, a lit living room, rough stone and a dark pool with small waves"></div>
<figcaption>The same file, Path traced. FundaCAD 1 leaves out the lamps, the clear windows and the waves.</figcaption>
</figure>

## speed

in seconds, lower is better

| | FundaCAD 1 | FundaCAD 2 |
|---|--:|--:|
| Build a plate with 400 holes | 3.1 | **1.2** |
| Build a capsule holder | 8.3 | **5.4** |
| Build the snail | **2.5** | 3.6 |
| Open a 78 MB STEP file | 11.6 | **9.6** |
| Path trace the snail | 1.4 | **1.0** |
| Path trace the house | **14.8** | 17.8 |

the snail builds slower because v2 gives it a finer mesh, and v1 is done with the house first because it draws less of it.

<small>Ryzen 9 9950X3D, RTX 4060 Ti, middle of seven runs, three for path tracing at 256 samples. FundaCAD 1 was path traced in a browser test setup, with its triangle limit raised for the house.</small>

## also new

- **Freeform** bodies you shape by pulling on them
- **Rib**, **Web** and **Path Pattern**
- technical **Drawings** as a plugin
- an **Android** app
- new icons, and more room for the part

<figure class="fc-compare fc-wide">
<div class="fc-compare-side"><p class="fc-compare-label">FundaCAD 1</p><img src="../img/fc2-window-before.jpg" width="1600" height="1000" alt="The snail lighthouse open in FundaCAD 1, with thin line icons and a name beside every tool"></div>
<div class="fc-compare-side"><p class="fc-compare-label">FundaCAD 2</p><img src="../img/fc2-window-after.jpg" width="1600" height="1000" alt="The same model and view in FundaCAD 2, with large colored icons in a slim rail"></div>
<figcaption>The main window with the Items and History cards open.</figcaption>
</figure>

## try it

this is all in the development build on the [download page](../../download/), the release candidate there is a bit older. both install beside v1, but keep a copy of your parts before you save them in v2.

if something breaks, or you made something cool, come tell us on the [discord](https://discord.gg/Hu86UjRwMD) <3
