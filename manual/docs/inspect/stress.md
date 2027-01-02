# Stress

Stress shows how a part bends and where the material works hardest, so you can tell whether a bracket or clip will hold.

![A wall bracket beside the Set up tab of the Stress window, with one support and one load of 30 N](../img/stress-setup.png)

1. Under Inspect, open Analyze and pick Stress. The Set up tab opens.
2. Pick the part under Body. The first body is filled in for you.
3. Under How it is made pick the way, such as Printed in layers, then the Material, such as PETG.
4. For a printed part, pick which way its layers stack beside Layer lines.
5. Click a face that is held, such as the inside of a screw hole, and press Use selected faces under Support 1.
6. Click the face that is pushed, press Use selected faces under Load 1, and type the Force in newtons. Then press Run.

The answer opens in the Results tab, see [Reading the stress result](stress-results.md). The setup is saved with your file.

## Placing supports and loads

Each support and load has two buttons. A label beside its name counts what it has, such as 2 faces.

1. Use selected faces: takes the faces you selected in the view, in place of the ones the row had. Select them first, Shift+click takes several.
2. Click on body: click the body to place a round spot, for a support or a load that is smaller than a face. Shift+click places more, Esc stops.

Each spot is listed in the row with its radius in mm and an X that removes it. You can also drag its rim in the view.

Add support and Add load add more rows. The X at the top right of a row removes it. The colors of the rows match the marks in the view, and pointing at a row lights its faces and spots there.

## Supports

A support is where the part is held. Pick its type in the row.

1. Fixed: held every way.
2. Pinned: for a hole or a pin, held in place but free to turn about its axis.
3. Slider: held against the face, free to slide along it.

## Loads

A load is a Force in newtons or a Pressure in MPa. A new load starts at 100 N.

1. Direction starts at Into the face. You can also pick an axis, such as Down (-Z), or Custom vector and type X, Y, Z.
2. Drag a load's arrow in the view to change its size and direction. It snaps to each axis and to Into the face.
3. Turn on Own weight to add the part's weight, and pick which way is down.

Until the setup is complete, the line at the bottom says what is missing, such as The load has no faces yet.

## Material

How it is made comes first, and Material then lists what is made that way.

| How it is made | Materials |
| --- | --- |
| Printed in layers | PLA, PETG, ABS, ASA, PA12 nylon, PC, PP and TPU 95A |
| Printed in resin | standard, tough, ABS-like and flexible resin |
| Molded or machined plastic | PLA, PETG, ABS, ASA, PA12 nylon, PC, PP, POM and TPU 95A |
| Metal | steel S235, stainless steel 304, aluminum 6061-T6 and brass CW614N |

The line under Material shows its figures. They are typical values from data sheets and handbooks. Your filament or resin can differ, and a resin part only reaches them after curing. For a part that matters, pick Custom and type the values from the data sheet: Stiffness E, Poisson's ratio, Strength, Elongation and Density. Leave Elongation blank when you do not know it.

A printed part is weaker where the load pulls its layers apart. With Layer lines on, the study counts that in, so pick which way the layers stack: Up (+Z) when the part prints as it stands in the view. Off, the part is as strong every way. The part is taken as printed solid, sparse infill holds less.

A study from an older file keeps its material and gives the result it gave then, until you pick a way or a material.

## More options

More options holds Mesh detail, how closely a run looks at the part.

1. Coarse: one quick pass, for a first look.
2. Standard: runs again on a finer mesh where the stress is high, until the peak stops moving. This is the usual choice.
3. Fine: starts on a finer mesh and may use more of it, for thin walls and small details. It takes longer.

Mesh size sets how large one piece of the mesh is. Leave it blank and FundaCAD picks one, with smaller pieces at a few thin walls, or at a narrow face you hold or load, where the rest of the part does not need them. A number is used for the whole part. A smaller one is finer and slower.

When a part is too thin or too detailed for the usual run, the line at the bottom says so and **Run with finer detail** shows about how long that one run takes. When a warning in the results may go away with a finer mesh, **Run again with finer detail** stands under it. It sets Mesh detail to Fine and runs the study again.

While it runs, the panel shows Analyzing… with a Cancel button.
