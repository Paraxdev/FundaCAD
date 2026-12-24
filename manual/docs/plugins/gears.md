# Gears

Gears makes gears you can print and run together. A gear can be outer or a ring, with straight, helical or herringbone teeth. It is on by default, under Insert on the rail.

<!-- shot: gear-pair | gear with its mating gear, card and sizes panel open -->

## Making a gear

1. Pick Gear. The gear stands at the origin, or on the flat or round face you had picked.
2. Set Module and Teeth. Two gears run together only when their module and pressure angle are the same.
3. Turn on Mating gear for the gear that runs with it, and set Mate teeth.
4. Press Enter to keep it. Esc leaves without it.

The Gear sizes panel shows the center distance, which is how far apart the two shafts stand, and the diameters of each gear.

To change a gear later, double-click it in the History. Every number there can be a parameter.

## Rows

1. **Place on**: a flat or round face the gear stands on. A round face stands it on the axis of that shaft.
2. **Gear**: Outer, or Ring for teeth on the inside.
3. **Tooth**: Straight, Helical or Herringbone. The last two run quieter and add Hand and Helix angle.
4. **Avoid undercut**: moves the teeth of a small gear outward so their roots stay strong. Off lets Profile shift stand as you typed it.
5. **Rim**: the material around a ring's teeth.
6. **Bore**, **Bore clearance** and **Flat depth**: the hole for the shaft, what is added so the shaft fits, and the flat of a D shaft. A Bore of 0 makes no hole.
7. **Backlash**: the play between the teeth of the pair. Raise it when printed gears bind.
8. **Mate direction**, **Turn**, **Offset X**, **Offset Y** and **Lift**: where the gears stand.

When a gear cannot be built, the card says why, for example that a ring needs more teeth than the gear inside it.

## Settings

Open Edit, Preferences, Plugins and click Settings on the Gears row. Backlash and Bore clearance there are what a new gear starts with. Gears already in a design keep their own.
