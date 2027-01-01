# Emboss and engrave

Use **Emboss** under **Modify** to raise a sketch from a face or cut it into the part. On a cylinder, a cone or a ball the shape follows the surface. Try a ring on the side of a knob. Its center stays open.

## Place a mark

1. Draw two circles with the same center, one inside the other. Finish the sketch. You can also use closed outlines from an [imported SVG](../files/import.md).
2. Choose **Modify** then **Emboss**. Click inside the ring for that area alone. To use the whole sketch, select it in Items or pick its outline from the outside. To use several areas from one sketch, select them before starting Emboss.
3. Pick a point on a flat, cylindrical or conical face, or on a ball such as the top of a dome. This centers the selected outlines on that point.
4. Drag the arrow or enter a positive depth. Turn on **Engrave** to cut into the face. The arrow now points inward.
5. Press Enter to apply or Esc to cancel.

## Fit the shape

**Scale** changes the size along the surface. A value of 1 keeps the original size, and 0.5 halves it. **Flip** mirrors the sketch left to right before **Angle** rotates it. Neither setting changes the depth.

If the shape would wrap all the way around a cylinder, reduce Scale or turn the long side along the axis. On a ball the outline keeps its size along the surface, measured from its middle. A wide outline gets narrower toward its sides. FundaCAD says so from 5 percent on, and refuses an outline that would lose more than 15 percent.

If no closed area is available, show the sketch in [Items](items.md) and check its outline for gaps.

## Change it later

The sketch hides after you apply the mark. Double-click the Emboss step in [History](timeline.md) to change its depth, size or direction. Edit the original sketch to change the outline. Undo removes a newly applied mark in one step and restores the sketch’s previous visibility.
