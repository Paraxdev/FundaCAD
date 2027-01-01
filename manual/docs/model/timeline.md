# History

Every sketch, extrude and fillet adds a step to the History card. The model is those steps run in order, so change a number in one and everything after it rebuilds.

Ctrl+Shift+2 shows or hides the card.

![The History card of a wall bracket with one row for each step](../img/history-steps.png)

## Working with steps

1. Click a step to open its values under it, and click it again to fold it.
2. Double-click a step to edit it with its own tool, such as Extrude, Sweep, Loft or Split Body. Esc goes back.
3. Press F2 to rename the selected step.
4. Ctrl-click or Shift-click to take several steps, then right-click to suppress or delete them together.
5. With something selected, Related to Selection shows only the steps that made it.

Right-click a step for Edit, Rename, Suppress, Add condition, Roll back before this, Roll to here, Add note and Delete. After a delete the line at the bottom of the view says what went, and names the steps that used it. Ctrl+Z brings it back. [Reorder and suppress](suppress.md) has more on suppressing and conditions.

## Find and group steps

Type in **Search steps** to find a step by its name, type, note or group. A search opens folded groups to show matching steps. Clear it to return to the previous view.

To keep related steps together, choose **Group steps**, enter a group name, select adjacent steps and choose **Save group**. Click the group heading to fold or expand it. **Rename group** changes its label. **Ungroup steps** removes the heading and leaves the steps in their original order.

## Undo and Redo

Ctrl+Z takes back the last change and Ctrl+Y or Ctrl+Shift+Z puts it back. The line at the bottom of the view names it, such as "Undid Fillet 2". In a sketch, Ctrl+Z takes back a sketch edit instead.

## Failed steps

A failed step is red, and hovering it tells you why. An amber step built, but has a note for you.

The red count on the card's header says how many steps fail. Click it to jump to the next one.

## Rolling back

The marker between the steps switches off everything after it. Use it to look at an earlier state, or to add a step in the middle. The four arrows under the header move it: to the start, one step back, one step forward and to the end.

Roll back before this on a step's menu is a quick way to find which step causes a problem.
