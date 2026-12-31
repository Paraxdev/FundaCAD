# Model without sight

An AI assistant [connected over MCP](connect.md) builds and checks parts with the same engine as the app, and tells you the results in words: sizes, volumes, sections, clashes, print problems and stress. You talk to it in its own window, so pick one your screen reader can read, such as a terminal it supports.

The window of FundaCAD 2 itself does not give its controls names a screen reader can read yet, so an assistant is the way that works today. See [Accessibility](../reference/accessibility.md).

| System | Assistants that can connect |
| --- | --- |
| Windows | Claude Code, in a terminal, and Claude Desktop |
| macOS | Claude Code, in a terminal, and Claude Desktop |
| Linux | Claude Code, in a terminal. Claude Desktop has no Linux version |
| Any | Another program that supports MCP, see [Connect an AI assistant](connect.md) |

## Ask for sizes, then for checks

1. Ask for real sizes and named parameters, for example "make a box 60 by 40 by 20 mm with 2 mm walls, and tell me its volume".
2. Ask it to check what you need, such as "is anything thinner than 1.2 mm" or "does it clash with the lid".
3. Ask it to save the part, or to export an STL for your slicer.

With Live document set to Share, and allow edits, it changes the document you have open in FundaCAD, and Ctrl+Z undoes each change as one step ([Share your document](sharing.md)).
