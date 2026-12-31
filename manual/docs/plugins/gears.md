# Gears

Gears makes gears you can print and run together, pulleys for toothed belts, and roller bearings that come off the printer in one go. Once [installed](index.md#install-one), they are in the Gears button, under Insert on the rail.

![A gear with its card and the Gear sizes window with the pitch and outside diameter](../img/gear-card.png)

Each one stands at the origin, or on the flat or round face you had picked. A round face stands it on the axis of that shaft. Double-click its step in the History to change it later. Every number can be a parameter.

## Make a gear

1. Pick Gear.
2. Set Module and Teeth. Two gears run together only when their module and pressure angle are the same.
3. Turn on Mating gear for the gear that runs with it, and set Mate teeth.
4. Press Enter to keep it. Esc leaves without it.

The Gear sizes window shows how far apart the two shafts stand, and the diameters of each gear. When a gear cannot be built, the card says why.

| Row | When you need it |
| --- | --- |
| Gear | Ring puts the teeth on the inside, Rim is the material around them |
| Tooth | Helical and Herringbone run quieter than Straight, and add Hand and Helix angle |
| Avoid undercut | Keeps the roots of a small gear strong, by moving its teeth outward |
| Backlash | The play between the teeth. Raise it when printed gears bind |

## Make a belt pulley

1. Pick Belt Pulley.
2. Set Belt to the belt you have: GT2 2 mm, HTD 3M or HTD 5M. The type is usually printed on its back, and a belt runs only on its own kind of pulley.
3. Set Teeth and Belt width. Two pulleys on one belt turn in the ratio of their teeth: one with 60 teeth turns once while one with 20 turns three times.
4. Set Bore to the diameter of your shaft, then press Enter.

| Row | When you need it |
| --- | --- |
| Flanges, Flange height | Rims that keep the belt from running off. They print without support |
| Hub height, Hub diameter | A plain cylinder on top, for example for a set screw. 0 makes none |
| Groove clearance | Widens the grooves for the belt |

Print a short test pulley first. Printed grooves usually come out too narrow, and a belt that does not sit fully in them can skip. Raise Groove clearance until the belt drops in.

## Make a printed bearing

1. Pick Printed Bearing.
2. Set Bore to the diameter of your shaft, and Outside diameter and Height to the space you have.
3. Press Enter to keep it.

You get three bodies: the outer ring, the inner ring and all the rollers. Export them together and do not join them. A small lip at both ends keeps the rollers in.

Print it lying flat and without supports, since you cannot take supports out from between the rollers. Print one alone before you build it into a big part.

| Row | When you need it |
| --- | --- |
| Roller clearance | The air around the rollers. Raise it when they stay stuck after a firm turn, more also wobbles more |
| Ring thickness | Raise it when you press the bearing into a tight seat |

The rollers need a diameter of at least 2 mm and at least 6 of them have to fit, so a very thin bearing cannot be built.

## Rows they share

| Row | What it does |
| --- | --- |
| Place on | The flat or round face it stands on |
| Bore, Bore clearance | The hole for the shaft, and what is added so the shaft fits. A gear with a Bore of 0 has no hole |
| Flat depth | The flat of a D shaft |
| Turn, Offset X, Offset Y, Lift | Where it stands |

## Settings

Once you know what works on your printer, open Edit, Preferences, Plugins and click Settings on the Gears row. Backlash, Groove clearance, Roller clearance and Bore clearance there are what a new part starts with. The ones already in a design keep their own.
