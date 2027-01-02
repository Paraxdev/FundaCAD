# Saving

A document is one file that holds the whole model, with its steps, parameters and imports.

## Save

Ctrl+S saves, and Ctrl+Shift+S (Save As…) asks where. Save As offers two formats:

| Format | What it is |
|---|---|
| `.funda` | The default for new documents. This binary format compresses large imports and can repair some damage. |
| `.funda.json` | Readable text for scripts and version control. |

FundaCAD recognizes the format from the contents. Save keeps a text document in text, even when its name ends in `.funda`. You can still open and save binary `.fundab` files. To change formats, use Save As and choose a new name.

Both formats keep saved versions and can store a preview of the model for [Home](home.md) and your file manager.

## Recovery

While you have unsaved changes, FundaCAD keeps a recovery copy. If the app closes first, the next start offers to recover it.

## Files from a newer version

A file saved by a newer version of FundaCAD still opens. A notice lists the steps this version does not know, and a chip in the title bar opens the list again.

1. The History shows those steps grayed, and saving writes them back unchanged.
2. The bodies after them may differ until you open the file in the newer version.
3. The file's saved versions are kept.
4. Only a binary file can keep extra sections this version does not read. FundaCAD asks before leaving them out of a text file.
