# Gears

Gears makes gears you can print and run together, pulleys for toothed belts, and roller bearings that come off the printer in one go. A gear can be outer or a ring, with straight, helical or herringbone teeth. It is on by default, under Insert, Gears on the rail.

![A gear with its card and the Gear sizes window with the pitch and outside diameter](../img/gear-card.png)

## Making a gear

1. Pick Gear. The gear stands at the origin, or on the flat or round face you had picked.
2. Set Module and Teeth. Two gears run together only when their module and pressure angle are the same.
3. Turn on Mating gear for the gear that runs with it, and set Mate teeth.
4. Press Enter to keep it. Esc leaves without it.

The Gear sizes panel shows the center distance, which is how far apart the two shafts stand, and the diameters of each gear.

To change a gear later, double-click it in the History. Every number there can be a parameter.

### Rows

1. **Place on**: a flat or round face the gear stands on. A round face stands it on the axis of that shaft.
2. **Gear**: Outer, or Ring for teeth on the inside.
3. **Tooth**: Straight, Helical or Herringbone. The last two run quieter and add Hand and Helix angle.
4. **Avoid undercut**: moves the teeth of a small gear outward so their roots stay strong. Off lets Profile shift stand as you typed it.
5. **Rim**: the material around a ring's teeth.
6. **Bore**, **Bore clearance** and **Flat depth**: the hole for the shaft, what is added so the shaft fits, and the flat of a D shaft. A Bore of 0 makes no hole.
7. **Backlash**: the play between the teeth of the pair. Raise it when printed gears bind.
8. **Mate direction**, **Turn**, **Offset X**, **Offset Y** and **Lift**: where the gears stand.

When a gear cannot be built, the card says why, for example that a ring needs more teeth than the gear inside it.

## Making a belt pulley

1. Pick Belt Pulley. It stands at the origin, or on the flat or round face you had picked.
2. Set Belt to the belt you have. The type is usually printed on its back.
3. Set Teeth and Belt width. Two pulleys on one belt turn in the ratio of their teeth: one with 60 teeth turns once while one with 20 turns three times.
4. Set Bore to the diameter of your shaft.
5. Press Enter to keep it. Esc leaves without it.

The Pulley sizes panel shows the pitch diameter, the outside diameter over the teeth, the flange diameter and the total height.

Print a short test pulley before a big part. Printed grooves usually come out narrower than drawn, by an amount that depends on the printer and the filament, and a belt that does not sit fully in them can skip. Change Groove clearance until the belt drops in, then put that number in the settings.

### Pulley rows

1. **Belt**: GT2 2 mm, HTD 3M or HTD 5M. Their teeth have different shapes, so a belt runs only on its own kind of pulley.
2. **Flanges**: the rims that keep the belt from running off. The upper one slopes at 45 degrees underneath and prints without support.
3. **Teeth**: 10 to 200.
4. **Belt width**: the toothed part is made 1 mm longer than this.
5. **Groove clearance**: how far the outline of each groove is moved outward.
6. **Flange height**: how far the flanges stand out past the teeth. Each is 1 mm thick at its rim.
7. **Hub height** and **Hub diameter**: a plain cylinder on top, for example for a set screw. A height of 0 makes none.

**Bore**, **Bore clearance**, **Flat depth**, **Place on**, **Turn**, **Offset X**, **Offset Y** and **Lift** work as they do for a gear.

## Making a printed bearing

1. Pick Printed Bearing. It stands at the origin, or on the flat or round face you had picked.
2. Set Bore to the diameter of your shaft, and Outside diameter and Height to the space you have.
3. Press Enter to keep it. Esc leaves without it.

You get three bodies: the outer ring, the inner ring and all the rollers. Export them together and do not join them. The rollers sit behind a small lip at both ends of the rings, so they cannot fall out.

The Bearing sizes panel shows how many rollers fit, their diameter and the diameter of the hole that is cut.

Print the bearing lying flat and without supports, since supports between the rollers cannot be taken out. Print one alone before you build it into a big part. When the rollers stay stuck after a firm turn, raise Roller clearance, then put the number that works in the settings.

### Bearing rows

1. **Outside diameter**: the space left between the rings sets how thick the rollers get. They need a diameter of at least 2 mm, and at least 6 of them must fit.
2. **Ring thickness**: how thick each ring is behind the rollers. Raise it when the bearing is pressed into a tight seat.
3. **Roller clearance**: the air between the rollers and each ring. More turns more easily and wobbles more. 0.33 mm is the most, and small or low bearings take less, because the rollers would slip past the lip.
4. **Bore clearance**: what is added to the Bore so the shaft fits.

**Place on**, **Turn**, **Offset X**, **Offset Y** and **Lift** work as they do for a gear.

## Settings

Open Edit, Preferences, Plugins and click Settings on the Gears row. Backlash, Groove clearance, Roller clearance and Bore clearance there are what a new gear, pulley or bearing starts with. The ones already in a design keep their own.
