# Dimensions

A dimension is a constraint with a number in it, such as a length of 40 mm.

Most shapes already show their own sizes, such as a rectangle's width and height. Use the Dimension tool for the distances and angles between shapes.

![The Dimension tool placing the distance from a hole to a rectangle's edge, with its value box](../img/sketch-dimension.png)

1. Press D, or click Dimension on the rail.
2. Click a line or circle, or a point such as a corner, a line end or the origin. Click a second one for the distance or angle between them.
3. Click where the number goes, then type the value and press Enter.

Double-click a number to change it later, right-click it to delete it. A dimension also takes a parameter name or an expression such as `width / 2`, which the [parameters page](../model/parameters.md) explains.

## The Dimensions list

The palette lists every dimension under **Dimensions**, one row each, such as "Width of Rectangle 1". It shows while **Show Dimensions** is on. Click or Tab to a row's number, type a new value and press Enter, or Escape to put the old one back. A row takes the same units, parameter names and expressions as the number on the sketch. While a row has focus, its number is outlined on the sketch. Click a row's name to select the shapes it measures.

A dimension you placed has two buttons on its row: one makes it a reference dimension or lets it drive again with the size it has now, the other deletes it. A reference dimension is read only and follows the drawing.

## The Shapes list

Open **Shapes** in the palette for a row per shape, with whether it is construction and, up to 60 shapes, where it can still move. Click a row to select the shape, hold Shift or Ctrl to add to the selection. What you select on the sketch is marked in the list. The cross deletes the shape.

## The Dimension menu

Right-click while the Dimension tool runs for the choices a click cannot make.

1. Pick Circle/Arc Tangent: the next click on a circle or arc measures to its edge, not its center.
2. Reflex angle: an angle measures the outside of the wedge.
3. Radius or Diameter: what a lone circle or arc shows.
4. Driven (reference): the dimensions you place next are reference dimensions.

A reference dimension shows a size but never moves the sketch, and you cannot type into it. Reference Dim in the palette is the same switch.
