# Reading the stress result

When a run finishes, the Results tab opens. The part is colored from low stress in dark violet to high stress in bright yellow, and drawn bent, larger than it really bends. Set up takes you back to the inputs.

The results, the warnings and the verdict follow the language you picked in Preferences. A warning FundaCAD does not know yet shows in English.

![The Stress panel listing safety factor, peak stress, deflection and where the highest values are, beside the bracket shaded dark violet, lightest at the gusset's tip](../img/stress-results.png)

## The verdict

The first line says in plain words how the part does. A colored bar beside it is green, amber or red.

| Verdict | What it means |
| --- | --- |
| Holds, about 3.2x safe. | The part holds with room to spare. |
| Holds, but only about 1.2x safe, keep about 1.5x. | It holds, but the margin is thin. |
| Likely to bend for good at the marked spot. | The load is more than the part can take. A small overload is given in percent, such as about 3% more. |
| Likely to split between layers at the marked spot. | The load pulls or slides two layers of a printed part apart. Print it turned, so the load runs along the layers. |
| Likely to snap at the marked spot. | The material breaks with no bend to warn you, as a stiff resin does. |
| Only the bend is shown, this material has no strength to judge by. | TPU and flexible resin stretch far before they break, so look at the deflection. |
| Nothing is stressed, check the loads. | The loads put no stress in the part. |

A part that would bend is kept at 1.5x or more. One that would snap or split gives no warning, so it is kept at 2x.

A pin in the view marks the weakest spot, which for a printed part can lie away from the peak stress. When the part holds, the text under the verdict says how it would give under too much load. Below it stands how far the part bends, and how much larger the view draws it.

When the weakest spot is a sharp inside corner or the edge of a support, the verdict says it is a rough reading. The stress there keeps growing as the mesh gets finer, and rounding the corner makes the part stronger.

## The numbers

| Row | What it is |
| --- | --- |
| Safety factor | The strength divided by the stress at the weakest spot. It turns red below 1. |
| Peak stress | The highest stress in the part, in MPa. |
| Max deflection | The furthest any point of the part moves. |

The color bar is marked at each quarter of the range, with the stress in MPa at each mark. Under it, Color map picks Perceptual, which runs from dark to light, Rainbow, or Grayscale, and Bands draws the colors in eight steps instead of smoothly. The choice is kept for the next study. Perceptual also reads right for color blind eyes. Details opens the rest: the material and its strength, for a printed part how much of it holds across the layers, the loads and the reactions at the supports, and the mesh.

Under the numbers, Where the highest values are lists Peak stress and Max deflection with their x, y and z. Press one to fly the view to that point.

The study is linear and approximate, use it to compare designs, not to predict when a part breaks.

## Look closer

1. Play swings the part between still and bent, Pause holds it where it is.
2. The Exaggeration slider draws the bend larger or smaller. True size draws it as it really is. The line under the verdict says which, such as drawn 25x larger or drawn at 0.5x true size.
3. Colors turns the stress colors on and off. Deformed shape turns the bent shape on and off.
4. Read a point, then click the part to read the stress and the bend there. Each reading is listed as Point 1, Point 2 and so on, with a button to remove it.

## After a change

If you change the model or the setup after a run, Results says so. Run again brings it up to date.
