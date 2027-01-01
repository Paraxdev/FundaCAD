# View modes

The three buttons on the view controls pick how the model is shaded. The same choice sits in the Display window, under Shading, with everything else the viewport can show or hide.

![The Display window beside the view controls, with Shading, Overlays and Surface analysis](../img/display-options.png)

| Mode | What it shows | When to use it |
| --- | --- | --- |
| Matcap | Clay, with no materials and no lights | To judge the shape, or on a slow computer |
| Realtime | The real materials and lights, the default | While you model |
| Path traced | Light followed around the scene until the picture is clean | For a picture to share |

1. Press Z for the next mode and Shift+Z for the one before.
2. The Model and Render workspaces each keep their own mode.
3. In Matcap, Display also has the finish (studio, clay, metal or wax) and Tint with body colors.
4. Glass bends what lies behind it only in Path traced. Realtime tints it.

## Choose what traces

Preferences, Viewport, Path tracer has three choices.

| Choice | What it does |
| --- | --- |
| Auto | Uses the graphics card, and the processor when the card fails or does not answer for 60 seconds |
| GPU | Uses the graphics card only |
| CPU | Needs no graphics card, much slower |

## Set how clean the picture gets

1. Switch to the Render workspace and choose Path traced.
2. Open the Camera tab and scroll to Path tracer.
3. Pick View for what you see on screen, or Picture for what Save picture… writes. Each keeps its own numbers, and Copy from picture or Copy from view takes the other's.
4. Raise Samples per pixel for less grain. Time limit (s) stops earlier, and 0 is no limit.
5. Leave Denoise on. It smooths away the grain that is left. Quality set to High quality takes a few seconds longer.

## When Path traced pauses

1. Section View, X-Ray, Wireframe or an open sketch pauses it. It goes on when they close, and the button's tooltip names the reason.
2. While you orbit or edit, the view shows Realtime, and the traced picture comes back once it is clean enough. Turn off Realtime while moving in Display to keep the traced picture up, grainy until the view rests.

## When Path traced does not start

Hover its button to read why.

| The tooltip says | What to do |
| --- | --- |
| Checking whether this system can path trace | Wait, it takes a moment after the start |
| The graphics driver has not answered yet | Wait, or choose CPU as the Path tracer |
| Path tracing stopped after a GPU error, or could not start | Choose Path traced to try again |
| No graphics card, software graphics or too few storage buffers | Choose CPU as the Path tracer |
| Getting ready on the CPU | Wait, it can take many minutes after each start |

If FundaCAD closed while path tracing was starting, it opens in Realtime next time and says so.
