# 3D Printing Toolbox

This plugin collects the usual fixes for shapes that are hard to print, as tools under Print on the rail. [Install it](index.md#install-one) first.

<!-- shot: teardrop-hole | sideways hole before and after Teardrop -->

## Using a tool

1. Select what the tool asks for, for example the inside face of a sideways hole.
2. Pick the tool, for example Teardrop.

You can also pick the tool first, click the faces and press Enter. Each tool adds an ordinary step to the History.

Each step has a Build direction, the way your printer stacks layers. It is taken from Build dir in [Overhang](../inspect/overhang.md), +Z unless you set another there.

## The tools

| Tool | Select | What it does |
| --- | --- | --- |
| Teardrop | the inside face of a sideways hole | gives the hole a pointed roof that prints without support |
| Roof Bridge | the inside face of a sideways hole | squares the top of the hole |
| Counterbore Bridge | the flat floor of a counterbore | layers the ceiling of a screw recess so it bridges |
| Sacrificial Layer | a hole's inside face, or the face it opens onto | closes the hole with a thin layer you drill out after printing |
| Thread-Forming Ribs | the inside face of a screw hole | adds ribs a screw cuts its own thread into |
| Zip-Tie Channel | the face to cut a channel under | cuts a loop for a zip tie |
| Elephant-Foot Chamfer | the body, or its bottom face | chamfers the bottom edge, 0.4 mm, against a squashed first layer |
| Vertical Edge Fillet | the body | rounds the edges that run along the build direction, 2 mm |
| Lip and Groove | the rim of the box, then the rim of the lid | gives the box a raised lip and the lid the groove it slides into |
| Screw Boss | the flat floor of a box, then the lid if you want | stands posts with holes for screws or heat-set inserts |
| Snap Hook | the face the arm stands on, then a wall of the other part | makes a hook and the pocket it catches in |

## Lip and Groove

A raised lip on the box slides into a groove in the lid, so the lid sits in line and light and dust stay out.

1. Draw the box and the lid as two bodies, the lid closed onto the box.
2. Pick Lip and Groove under Print.
3. Click the rim of the box, then the underside of the lid. The first one gets the lip, the second one the groove. While the case is closed both are covered, so point at the spot, press G and choose the face from the list.
4. Set Lip height, and press Enter.

Lip width takes half the wall when it is 0. Clearance is the room between lip and groove on each side, 0.2 mm suits most printers. End gap is how much deeper the groove is than the lip is high, so the two rims meet first.

If the wall or the lid is too thin, the step says how thick it has to be and changes nothing. Add the lip before you cut openings into the rim, and make the lid at least 3 mm thick for a 2 mm lip.

## Screw Boss

Posts to screw a lid or a circuit board onto, each with the hole its fastener needs.

1. Pick Screw Boss under Print.
2. Click the flat floor inside the box. Under a closed lid, press G over it and choose it from the list.
3. Click the lid too if the posts reach up to it. They end at its underside, and the lid gets a hole over each one.
4. Under Hole for, choose Insert for a heat-set insert or Screw for a self-tapping screw, and the Size.
5. Press Enter.

There is a post in every corner, as far from both walls as Distance from the walls says. To place them yourself:

1. Set Position to By hand.
2. Click the floor for each post. Hide the lid first if it covers the floor.
3. Drag a dot to move its post, or click it to take the post away. The rows Post 1 X and Post 1 Y take typed numbers.

Outer diameter and Hole depth fit the fastener when they are 0. The holes for inserts are those of the Hole tool and of the inserts in [Fasteners](screws.md). Screw head on the lid sinks the head with Countersink or Counterbore, when the lid is thick enough.

## Snap Hook

A hook that bends as the case closes and catches in a pocket in the other part, so it needs no screws.

1. Close the lid onto the box, as two bodies.
2. Pick Snap Hook under Print.
3. Click the face the arm stands on, for example the underside of the lid.
4. Click the inner wall of the box it catches in. Click more walls for more hooks. G lists covered faces here too.
5. Press Enter.

The hook stands at the middle of the wall, Sideways offset moves it along. Once closed decides whether the hook lets go when you pull, or stays shut. For one that stays shut, turn on Pocket through the wall, so you can push it back from outside.

A short or thick arm can break. When closing it bends the arm more than PLA, ABS, PETG or nylon should take again and again, the step is still made and tells you the strain in percent. Make the arm longer or thinner, or Catch depth smaller, until the note is gone. Print the hook lying flat if you can, an arm printed standing up breaks between its layers.

## Checks

[Bed Fit Check](../inspect/bed-fit.md) and [Printability](../inspect/printability.md) come with this plugin too.
