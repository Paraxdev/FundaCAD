# Reorder and suppress

Steps can be dragged to a new place, switched off, or made conditional.

<!-- shot: suppress-step | grayed step with right-click menu -->

## Reorder

Drag a step up or down the History card to move it. A step can only use what was made before it, so a fillet does not go above its extrude. The place turns red while you drag, and the line at the bottom of the view says what uses what.

## Suppress

Suppress on a step's right-click menu turns it off without deleting it. It is a safe way to test whether a fillet causes trouble, and Unsuppress brings it back.

## Conditions

1. Right-click a step and pick Add condition. Sketches have none.
2. A box opens with 1 in it, which builds the step. 0 skips it.
3. Type an expression there, such as `thick > 2`, and press Enter.

The step runs only while that value is not zero. A switched off step is grayed, and hovering it says why. Edit condition and Remove condition are on its menu from then on.

## Re-pick face

An early change can leave a later step unsure which face it used. Its menu then gains Re-pick face… or Re-pick edge…, so you can click the right one again.
