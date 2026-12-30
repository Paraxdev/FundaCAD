---
title: What's in FundaCAD 2
date: 2026-12-26
summary: a house at dusk, a glowing snail and some honest numbers. what v2 can draw that v1 couldn't, and how long it takes :D
---
FundaCAD 2 has a release candidate on the [download page](../../download/), and a development build that's already quite a bit further. this post is about the development build, because that's where the fun stuff is :D

the short version: v2 can draw this

![A house with a stone chimney, a slanted cedar roof and lit rooms behind glass at dusk, mirrored in a dark pool](../img/fc2-house.jpg){ .fc-wide width="1920" height="1200" }

that's a FundaCAD file, drawn by FundaCAD, and nothing was painted over afterwards. the walls, the roof, the windows and the shelves are normal sketches and extrudes, about 190 of them. the trees, the grass, the stones and the chairs are imported meshes. 16 lamps light it, and the wood, stone and fabric are photo textures from [Poly Haven](https://polyhaven.com), tuned with nodes.

so how do you get from a plain part to that? it's three things: lights, materials and a renderer that follows the light.

## 1. lights

v1 had no lamps. you got one studio setup and that was it. v2 has point, spot, area and sun lights that you put next to your part and drag around in the view.

here's a snail that carries a lighthouse, the same file with the same camera in both versions. drag the handle

<figure class="fc-compare fc-wide" data-fc-at="50">
<div class="fc-compare-side"><p class="fc-compare-label">FundaCAD 1</p><img src="../img/fc2-night-before.jpg" width="1600" height="1000" alt="The snail lighthouse in FundaCAD 1, evenly lit on a plain background"></div>
<div class="fc-compare-side"><p class="fc-compare-label">FundaCAD 2</p><img src="../img/fc2-night-after.jpg" width="1600" height="1000" alt="The same file in FundaCAD 2, a night scene with a warm lamp, colored light on the shell and soft shadows"></div>
<figcaption>Both sides are Realtime, the view you turn and work in. FundaCAD 1 opens the file, but it leaves out the lamps and the nodes it doesn't know.</figcaption>
</figure>

## 2. materials

the library comes with 230 materials now, sorted into metals, plastics, wood, glass, stone and more. drop one on a body and you're done.

![Rows of balls, each in another material: metals, plastics, wood, glass, stone, wax and paint](../img/fc2-materials.jpg){ .fc-wide width="1600" height="611" }

there's wax that light shines into, velvet with a soft edge, brushed metal with a stretched highlight, and glass that works for a solid block and for a thin window pane.

if none of them fits, build your own from nodes. in v1 the nodes could only make a pattern, in v2 they are the whole material, and every node shows a small picture of what it does

![The node editor with a mushroom cap material, small pictures in the nodes and the result on a ball](../img/fc2-node-editor.jpg){ .fc-wide width="1280" height="900" }

some of my favorites:

- **Picture** and **Projection** put a photo or a logo on a part, and you choose how it lies there. that's how the stone and the wood on the house work
- **Displacement** moves the surface up and down in the picture, the part itself stays as it is
- **Nearby bodies** changes the material where another body is close, good for dirt in corners
- **Flakes** for car paint and glitter
- **Mix materials** blends two whole materials
- **Script** runs a pattern written in Open Shading Language, if the other nodes aren't enough

your own materials go in groups, and you can save them as a `.fmat` file for another document or for a friend.

## 3. the renderer

you can look at all of this in two ways.

**Realtime** is for working. it's what you see while you turn the part, and the snail above is Realtime.

**Path traced** is for the finished picture. it follows the light through the glass, off the water and back out the window. you switch to it, let go of the mouse and the picture clears up while you watch. the house is Path traced.

here's the same house, the same file and the same camera, Path traced in both versions

<figure class="fc-compare fc-wide" data-fc-at="50">
<div class="fc-compare-side"><p class="fc-compare-label">FundaCAD 1</p><img src="../img/fc2-house-before.jpg" width="1920" height="1200" alt="The house in FundaCAD 1, with milky white windows, pale stone and a flat, almost white pool"></div>
<div class="fc-compare-side"><p class="fc-compare-label">FundaCAD 2</p><img src="../img/fc2-house-after.jpg" width="1920" height="1200" alt="The same house in FundaCAD 2, with clear windows, a lit living room, rough stone and a dark pool with small waves"></div>
<figcaption>Look at the windows and the pool. FundaCAD 1 doesn't know the lamps, the thin window glass, the waves or the raised stone in this file, so it leaves them out.</figcaption>
</figure>

up close you can see the small waves too. they're only in the material, the pool itself is a flat box

![The living room behind the windows, with its reflection broken up by small waves on the pool](../img/fc2-house-water.jpg){ .fc-wide width="1920" height="1200" }

## how long does it take

same PC, same files, the last FundaCAD 1 against the development build of FundaCAD 2. it's a Ryzen 9 9950X3D with an RTX 4060 Ti. each number is the middle one of seven runs, in seconds, and lower is better.

| Building a part | FundaCAD 1 | FundaCAD 2 |
|---|--:|--:|
| Plate with 400 holes | 3.1 | **1.2** |
| The same plate after changing the hole size | 3.3 | **1.2** |
| Capsule holder | 8.3 | **5.4** |
| 100 counterbored M5 holes | 0.51 | **0.41** |
| Block with 64 pockets, every edge rounded | 2.4 | **2.2** |
| Plate with 256 square cuts | 0.96 | 0.97 |
| Heat sink | **2.4** | 2.5 |
| Snail lighthouse | **2.5** | 3.6 |

| Opening a file | FundaCAD 1 | FundaCAD 2 |
|---|--:|--:|
| STEP file, 78 MB | 11.6 | **9.6** |
| STEP file, 2 MB | 0.15 | **0.13** |
| SVG with 625 shapes | 0.07 | **0.06** |
| A house with 334 bodies, first time | 8.1 | **7.0** |
| The same house, second time | 1.0 | **0.7** |

so holes got a lot faster, most other things a bit, and some things not at all. the snail is slower because v2 gives round shapes a finer mesh, that's also why it looks smoother up close.

and the pictures. this is the time from the click on Path traced to a clean view, 256 samples per pixel in a normal window, the middle one of three runs

| Path traced | FundaCAD 1 | FundaCAD 2 |
|---|--:|--:|
| Snail lighthouse | 1.4 | **1.0** |
| The house with 334 bodies | **3.2** | 4.0 |
| The detailed house, 4.2 million triangles | **14.8** | 17.8 |

so v1 is done with the house first, but it also draws less of it: no lamps, no light through the windows, no waves. it stops at 3 million triangles too, so I raised that limit in its Preferences for the last row. the FundaCAD 1 times come from a test setup that runs its view in a browser, so they can be a bit off from the real app.

the big house picture at the top took longer, about 13 minutes for 2048 samples at 2696 x 1702.

## and the modeling part?

that got most of the work, it's just harder to show off in a picture. the bigger things:

- **Freeform** makes a smooth body that you shape by pulling its points, edges and faces. it can start from a sketch too
- **Rib** and **Web** turn a line into a wall that runs down to the part, like the dividers in the tray below
- **Path Pattern** repeats a hole or a body along a curve
- the **Drawings** plugin makes technical drawings with dimensions, and saves them as PDF, DXF or SVG
- **fasteners** can be dragged into the view and land where you let go
- **sketches** tell you when they're fully defined, and count the open ends that keep an area from closing
- click a length in **Measure** and type another one, or pick an edge and type its new size
- it runs on **Android**, with a finger or a pen

![A flower shaped desk tray with four curved dividers, and the Web step open in the History with its thickness](../img/fc2-web-tray.jpg){ .fc-wide width="1600" height="1000" }

## the window

<figure class="fc-compare fc-wide">
<div class="fc-compare-side"><p class="fc-compare-label">FundaCAD 1</p><img src="../img/fc2-window-before.jpg" width="1600" height="1000" alt="The snail lighthouse open in FundaCAD 1, with thin line icons and a name beside every tool"></div>
<div class="fc-compare-side"><p class="fc-compare-label">FundaCAD 2</p><img src="../img/fc2-window-after.jpg" width="1600" height="1000" alt="The same model and view in FundaCAD 2, with large colored icons in a slim rail"></div>
<figcaption>The main window with the Items and History cards open.</figcaption>
</figure>

the icons are new, large and colored, so you can tell them apart from further away. the names stay hidden until your pointer is over the rail, which leaves more room for the part. and if you can't find something, press Ctrl+K and type a bit of its name.

## try it

the development build is newer and less tested than the release candidate. both install beside FundaCAD 1, so you can keep what you have. please keep a copy of your parts before you save them in v2, they can look different when you open them in v1 again.

both are on the [download page](../../download/). if something breaks, or you made something cool, come tell us on the [discord](https://discord.gg/Hu86UjRwMD) <3
