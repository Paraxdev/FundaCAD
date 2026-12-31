# Properties

Properties shows the size and weight of your bodies. Open it from the Analyze menu on the rail, or right-click a body and pick Properties.

![The Properties card with volume, surface area and a print estimate in PLA](../img/properties-card.png)

It measures the selected bodies, or all bodies when nothing is selected. It lists:

1. Volume
2. Surface area
3. Center of mass, also marked in the view
4. Bounding box, as width × depth × height

Press Esc to close it.

## Print estimate

Below those is an estimate for printing. Your choices are kept for next time.

| Setting | At first | Options |
|---|---|---|
| Material | PLA | PLA, PETG, ABS, ASA, TPU, Nylon, or Custom… with a Density of your own |
| Infill | 20 % | 0 to 100 % in steps of 5 |
| Wall thickness | 0.8 mm | the outer shell, counted as solid |

It gives Mass, estimate in grams and the filament length in meters for 1.75 mm and 2.85 mm spools.

## A body that is not solid

A body with an open shell, or with faces that point the wrong way, has no inside to measure. Properties then says it is not a sound solid and names what is wrong with each body.

Its Volume, Center of mass and print estimate are left out. Surface area and Bounding box still show.

To change the numbers of a step instead, see [History](../model/timeline.md).
