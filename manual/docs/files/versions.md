# Versions

A version is a checkpoint inside a document, with a note that says what changed. FundaCAD 1 could save them. FundaCAD 2 opens the ones a document already has, it does not save new ones.

![The versions of a document in Home, with a branch at the top and the saved versions under it](../img/versions-panel.png)

## Open the list

1. In a document, open Versions in the view controls, on the right of the view.
2. On [Home](home.md), press Versions on a document's card. The document does not have to be open.

A document you never saved has no list yet, and a message says so.

## Go back

1. **Restore** puts the document back to that version. Ctrl+Z brings back what you had.
2. **Open copy** starts a new, untitled document from the version. The document itself stays as it is, so this is the safe way to look at an old state.

## Branches

A branch is a second line of versions in the same document. The branches are at the top of the list, and the one you are on is marked current. Click a branch to see its versions, or press Open beside it to open the document there.

## Keep your own checkpoints

To keep a state you may want again, use File > Save As… and give the copy a new name. Inside a document, [History](../model/timeline.md) lets you roll back, and Ctrl+Z undoes step by step.
