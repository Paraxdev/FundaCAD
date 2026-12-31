# View modes

The three view mode buttons on the viewport pick how the model is shaded. The same choice sits under Display, Shading.

![The Display window beside the view controls, with Shading, Overlays and Surface analysis](../img/display-options.png)

| Mode        | What it shows                                                                                                                         |
| ----------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| Matcap      | Flat studio clay, the lightest on the computer. Under Display pick its finish (studio, clay, metal or wax) and Tint with body colors. |
| Realtime    | The real materials and lights, and the default.                                                                                       |
| Path traced | Follows the light around the scene until the picture is clean, then stops.                                                            |

In Realtime, glass tints what lies behind it and reflects the room, but does not bend the view behind it. Path traced bends it.

Press Z for the next mode and Shift+Z for the one before. The Model and Render workspaces each keep their own mode.

## Where Path traced runs

Pick the tracer under Preferences, Viewport, Path tracer.

1. **GPU** traces on the graphics card.
2. **CPU** needs no graphics card but is much slower.
3. **Auto** uses the CPU only when the GPU fails, or when its driver has not answered for a minute. Once the driver answers, it moves to the GPU.

## Denoise

Once the picture reaches its sample count, the grain is smoothed away. Denoise in the Render workspace sets how: Off, Standard or High quality, which takes a few seconds longer.

On the native tracer an edge aware filter cleans the picture, keeping edges and shading. For a cleaner picture, download Intel Open Image Denoise:

1. Press High quality denoise under Denoise in the Render workspace, or in Preferences, Viewport. The button shows its size, about 52 MB.
2. FundaCAD downloads it once, checks every file and uses it straight away, with no restart.

The line under Denoise names the denoiser in use, and says why when a download fails. The download is not offered on macOS yet.

## When Path traced is grayed out

Hover the Path traced button to read why.

1. FundaCAD is still checking whether this system can path trace, just after it starts.
2. The tracer could not start. Click Path traced to try again.
3. Performance mode is on, or FundaCAD found the computer low powered. Click Path traced, then click it again while the warning shows, to trace anyway until FundaCAD restarts.
4. No graphics card was found.
5. The computer only offers software graphics, which is too slow to path trace.
6. The graphics card binds too few storage buffers. The tooltip names how many it has, path tracing needs 13.
7. The graphics card drew the tracer's test scene wrong.
8. Path traced stopped twice after a graphics error. Click it to try again.
9. The graphics driver has not answered yet. Path traced turns on once it does.
10. The CPU is getting ready, which can take many minutes. After 30 minutes it stops, click Path traced to try again.

If FundaCAD closed while path tracing was starting, it opens in Realtime next time and says so.

A model over 3 million triangles is not traced, and a note says so. Raise the limit under Preferences, Experimental, Most triangles traced.

## When Path traced pauses

1. Section View, X-Ray, Wireframe or an open sketch pauses it, and it carries on when they close. The button's tooltip names the pause.
2. While you orbit, move a body or edit, it shows the Realtime look and traces again once the view rests. Turn off Realtime while moving under Display to keep the traced picture up, noisy and restarting with every move. On a slow graphics card the first picture after a move can look blocky. The screen only ever shows whole pictures, so the last one stays until the next is ready.
3. After a minute in another mode it lets go of the graphics memory it used.
