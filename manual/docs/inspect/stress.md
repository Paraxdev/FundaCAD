# Stress

Stress shows how a part bends and where the material works hardest, so you can tell whether a bracket or clip will hold.

![A wall bracket beside the Set up tab of the Stress window, with one support and one load of 30 N](../img/stress-setup.png)

1. Under Inspect, open Analyze and pick Stress. The Set up tab opens.
2. Pick the part under Body. The first body is filled in for you.
3. Click a face that is held, such as the inside of a screw hole, and press Use selected faces under Support 1.
4. Click the face that is pushed, press Use selected faces under Load 1, and type the Force in newtons.
5. Pick a Material, such as PETG, and press Run.

The answer opens in the Results tab, see [Reading the stress result](stress-results.md). The setup is saved with your file.

## Placing supports and loads

Each support and load has two buttons. A label beside its name counts what it has, such as 2 faces.

1. Use selected faces: takes the faces you selected in the view, in place of the ones the row had. Select them first, Shift+click takes several.
2. Click on body: click the body to place a round spot, for a support or a load that is smaller than a face. Shift+click places more, Esc stops.

Each spot is listed in the row with its radius in mm and an X that removes it. You can also drag its rim in the view.

Add support and Add load add more rows. The X at the top right of a row removes it. The colors of the rows match the marks in the view.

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

## Material and more options

Material lists PLA, PETG, ABS, ASA, PA12 nylon, PC, aluminum 6061-T6 and steel S235, and starts at PLA. The line under it shows the numbers it stands for. Pick Custom to type your own E, Poisson's ratio, Yield and Density.

More options holds Mesh size, how finely the part is split for the calculation. Leave it blank and FundaCAD picks one. A smaller number is finer and slower, so set one only when a warning in the results asks for it.

While it runs, the panel shows Analyzing… with a Cancel button.
