# Printability

Printability looks through the model and lists what is likely to go wrong when you print it. Find it under Inspect on the rail, in the Analyze button.

![The Printability panel with its settings and two overhang findings, each naming its face and height above the bed](../img/printability-panel.png)

## Run a check

1. Select the bodies to check, or none to check them all. The Bodies line shows which.
2. Set the numbers in the table below to match your printer, with the arrows beside each.
3. Press Check.

| Setting | At first | Flags |
|---|---|---|
| Nozzle | 0.4 mm | walls thinner than two nozzle widths |
| Layer | 0.2 mm | floors thinner than two layers |
| Overhang angle | 45° | faces that lean further than this |
| Smallest gap | 0.2 mm | gaps narrower than this |
| Longest bridge | 10 mm | bridges longer than this |

The settings are kept until FundaCAD closes.

## Read the findings

The card says how many things there are to look at, then lists the findings per body: Overhang, Thin wall, Thin floor, Narrow gap, Gap fuses, Long bridge, Open shell and Flat triangle. Each has a colour that matches its tint in the view. Under each finding is its place: the face number, as the Geometry tab shows it, and how high above the bed it sits. A finding between two faces names both.

Point at a finding to pick out its face in the view.

If you change the model, press Check again to see the findings for the new one.

The check is a guide, your slicer has the last word.
