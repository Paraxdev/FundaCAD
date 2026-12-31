# Press/Pull

Press/Pull (Q) moves a face in or out, and the body grows or shrinks with it. It is the quickest way to make a wall 2 mm thicker.

![The top of a block pulled up by 8 mm, with the arrow and the value box on it](../img/presspull-top.png)

1. Click a flat face. Ctrl+click adds more faces of the same body.
2. Drag the arrow, or type a distance. A negative distance cuts.
3. Press Enter, or click empty space. A click on another face or an edge makes the push and starts Press/Pull or Fillet there.

Letting go of the arrow does not finish the push, so you can still change the box before Enter. Esc drops it. In the box, Up and Down [step it by keys](../reference/shortcuts.md#value-box-keys).

## Stop at a face

Press T, then click the face to stop at, and the face moves up to it. Once you type in the value box, T is a letter there instead. Without T, a click on a face carries on instead, see below.

## Carry on

You can go from one change to the next without picking the tool again. A click finishes the push first.

| Click | What happens |
| --- | --- |
| Another face | Press/Pull starts on it |
| An edge | [Fillet](fillet-chamfer.md) starts on it |
| Empty space, or the face you pushed | The push is done |
| Ctrl+click on a face | The face joins the push |

If the push cannot be built, the tool stays open and the line at the bottom says why. Ctrl+Z takes a push back in one go.

## Box options

1. Angle slopes the sides as the face moves, like a draft. The curved handle beside the arrow drags it.
2. Auto grows or shrinks the face. Join, Cut, New and Intersect extrude it instead and combine it with any body it reaches.
3. Along axis shows on the end of a hole. It slides the end down the hole, so the hole gets deeper. Along normal offsets the face.

## Round faces

On a round face, such as the wall of a hole, the drag resizes it. The box starts at the size the face has now.

1. Pick R, Diameter or Offset in the box, or type r2.5, d5 or +0.5.
2. Shrinking a full round under a tenth of its radius removes the face when you press Enter.
3. Tangent faces follow, on by default, moves the faces that run smoothly into it too, so a slot narrows as one. Off, a size they cannot meet is refused.
