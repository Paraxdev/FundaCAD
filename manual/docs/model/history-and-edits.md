# History, parameters and direct edits

You can change a part in three ways: by a number in its History, by a parameter, or by pulling on the part itself. All three end up in the same place, so you can mix them freely.

![The History card of a wall bracket with one row for each step](../img/history-steps.png)

## One list of steps

A part is a list of steps, such as Sketch, Extrude, Fillet and Hole. FundaCAD runs them from top to bottom, and the [History card](timeline.md) shows them.

1. A step can only use what the steps above it made.
2. When you change a step, everything below it is built again.

## Which way to change something

| You want to | Do this |
| --- | --- |
| Set one size you know | Open the step in the History and type it |
| Use the same size in several places | Make a [parameter](parameters.md) and type its name in each place |
| Try sizes by eye | Pull the face with [Press/Pull](press-pull.md), or [drag it](drag.md) |
| Change a part that came from a file | Pull its faces, it has no steps of its own to open |

## What a pull on the part changes

A pull with the Press/Pull tool adds a Press/Pull step at the end of the History. Your sketch and your extrude keep their numbers, and the new step moves the face from there.

Dragging a face with no tool open looks for the step that made the face:

1. If that step has a number for it, such as the height of an extrude, the drag changes that number and the History gets no new step.
2. If it has none, such as a face of an imported part, the drag adds a Press/Pull step.

The line at the bottom of the view says which one happened. Press Direct edit there to have a Press/Pull step instead, or Edit original to go back to the changed number.

## When the number is a parameter

If the height of the extrude is a parameter, the drag changes the parameter, so everything else that uses it moves along.

If it is an expression with more than one parameter, such as `wall + gap`, FundaCAD asks which one to change. Pick Change wall or Change gap, then drag again.

## Keep the History easy to change

1. Change the original number while you still can. Ten Press/Pull steps on one face build fine, but nobody can read them later.
2. Use a parameter for sizes you expect to change, such as the wall thickness or the size of a screw.
3. Add fillets and chamfers late. They hold on to edges, and an edge can go when a step above changes.
4. When a step turns red, hover it to read why. Often its face or edge is gone, and Re-pick face… or Re-pick edge… on its menu lets you point at the new one.
