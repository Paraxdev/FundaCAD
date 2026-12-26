---
title: What's in FundaCAD 2
date: 2026-12-26
summary: the first release candidate of v2 is out, here's a tour with a snail, a flower and some before and after sliders :D
---
the first release candidate of FundaCAD 2 is out, you can grab it on the [download page](../../download/) :D

last time was a quick peek, so here's a proper look around. on this website some of the pictures have a handle, drag it to go from v1 to v2. it's the same file and the same camera on both sides. and yes, that's a snail carrying a lighthouse.

## a tidier window

<figure class="fc-compare fc-wide">
<div class="fc-compare-side"><p class="fc-compare-label">FundaCAD 1</p><img src="../img/fc2-window-before.jpg" width="1600" height="1000" alt="The snail lighthouse open in FundaCAD 1, with line icons, a name beside every tool and purple highlights"></div>
<div class="fc-compare-side"><p class="fc-compare-label">FundaCAD 2</p><img src="../img/fc2-window-after.jpg" width="1600" height="1000" alt="The same model and view in FundaCAD 2, with solid icons, a slim tool rail and green highlights"></div>
<figcaption>The main window with the Items and History cards open.</figcaption>
</figure>

the tools are solid little icons now instead of thin lines, so they're easier to tell apart. their names stay out of the way until your pointer is over the rail, which leaves more room for the part.

most things are also one shortcut away. press Ctrl+K, type a bit of what you want and hit Enter

![The command palette open over the snail lighthouse, listing sketch commands with their shortcuts](../img/fc2-palette.jpg){ .fc-wide width="1600" height="1000" }

## ribs and webs

Rib and Web are new in v2. draw a line, pick a thickness, and it becomes a wall that runs down to the part. the dividers in this flower tray are four curved lines and one Web

![A flower shaped desk tray with four curved dividers, and the Web step open in the History with its thickness](../img/fc2-web-tray.jpg){ .fc-wide width="1600" height="1000" }

want them thicker later? open the step in the History and type another number.

## sketching

when you open a sketch the rail switches to the sketch tools, and the Sketch palette on the right shows what's switched on and which constraints hold your lines

![The middle cup of the flower tray open as a sketch, with the sketch tools on the left and the Sketch palette on the right](../img/fc2-sketch.jpg){ .fc-wide width="1600" height="1000" }

splines got better too. right-click one and pick Edit as Control Points to shape it with control points, double-click to add another and press Delete to take one out.

## look inside, look closer

Section cuts the model open so you can see what's going on in there. the cut stays on while you orbit, measure and use other tools, and it's saved with the file

![The snail lighthouse cut in half, with hatched cut surfaces and the Section on chip with Edit, Flip and Off](../img/fc2-section.jpg){ .fc-wide width="1600" height="1000" }

all the looks of the 3D view live in one Display menu. every extra line and marker has its own switch, and Shift+V hides them all at once. Zebra is in there too, if the stripes run on without a kink your surfaces join smoothly. it also looks great on a snail

![Zebra stripes on the snail lighthouse with the Display menu open beside it](../img/fc2-zebra.jpg){ .fc-wide width="1600" height="1000" }

## better light without waiting

<figure class="fc-compare fc-wide" data-fc-at="38">
<div class="fc-compare-side"><p class="fc-compare-label">FundaCAD 1</p><img src="../img/fc2-light-before.jpg" width="1600" height="1000" alt="The Render workspace in FundaCAD 1 with the Warm key room, the snail has a soft shadow under it"></div>
<div class="fc-compare-side"><p class="fc-compare-label">FundaCAD 2</p><img src="../img/fc2-light-after.jpg" width="1600" height="1000" alt="The same scene in FundaCAD 2, with the shadow of an eye on the floor behind the neck and a faint reflection in front"></div>
<figcaption>The Realtime view in the Render workspace, with the same Warm key room and backdrop.</figcaption>
</figure>

this isn't a finished render, it's the Realtime view you work in. with the Shadow catcher floor you now get a shadow in the shape of the part and a faint reflection of it, with nothing extra to switch on. look behind the snail's neck, that's the shadow of its eye.

when you want the really nice picture, switch to Path traced and let it settle. the lamp in there is just a body with a glowing material

![A path traced picture of the snail lighthouse at dusk, with its lamp glowing behind the glass](../img/fc2-path-traced.jpg){ .fc-wide width="1600" height="1000" }

you can also add your own lights now. there's a point, spot, area and sun light under Insert, and you move them by dragging their mark in the view.

## a new node editor

<figure class="fc-compare fc-wide" data-fc-at="30">
<div class="fc-compare-side"><p class="fc-compare-label">FundaCAD 1</p><img src="../img/fc2-nodes-before.jpg" width="1600" height="1000" alt="The Surface graph editor in FundaCAD 1, three nodes with sliders"></div>
<div class="fc-compare-side"><p class="fc-compare-label">FundaCAD 2</p><img src="../img/fc2-nodes-after.jpg" width="1600" height="1000" alt="The Material nodes editor in FundaCAD 2, with small previews inside the nodes and a spotted snail above it"></div>
<figcaption>The same material opened in both node editors.</figcaption>
</figure>

the nodes now hold the whole material, not only its surface pattern. pattern nodes show a small preview of what they do, and it's the same material as in the Material tab, so change it wherever you like. there's a Picture node as well, for putting a logo or a photo on a part.

## already in the development build

these are **not** in the release candidate yet. they're in the development build, which is newer and less tested:

1. an Android version, as an APK you install by hand
2. pick an edge or hold a face, type a number, and that's its new size
3. click a length in Measure and type another one
4. brick, tile, checker, wood and marble pattern nodes, and a node that mixes two materials
5. 21 new finishes, plus chipped paint and dusty plastic
6. rounds and chamfers on straight edges are drawn on the part while you drag

## try it

FundaCAD 2 installs beside FundaCAD 1, so you can keep both. it's still a release candidate, so please keep a copy of your parts before you save them in v2, they can come out different when you open them in v1 again.

get it on the [download page](../../download/), and if something breaks or you made something cool, come tell us on the [discord](https://discord.gg/Hu86UjRwMD) <3
