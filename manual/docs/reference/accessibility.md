# Accessibility

You can use FundaCAD with a keyboard alone, with larger text, with more contrast and without animations. It does not work with a screen reader yet.

![The Accessibility page of Preferences with Contrast, Solid panels, Animations and Hover delay](../img/accessibility-page.png)

## Settings

Open Preferences with Ctrl+, and pick Accessibility. Accessibility Settings… in the command palette (Ctrl+K) goes there too.

| Setting | What it does |
| --- | --- |
| Contrast | Follow system, Standard, More or Maximum. Follow system is the default and uses the high contrast setting of your system. More brightens muted text and edges, Maximum draws everything in the full text color |
| Solid panels | Panels and menus are opaque instead of glass. More and Maximum contrast turn it on |
| Animations | Off makes menus, panels and camera moves jump at once |
| Hover delay | How long the pointer rests before one face lights up instead of the whole part |
| Larger click targets | Buttons and handles react over a larger area, with nothing changing size on screen |
| Single key shortcuts | Turn it off when voice control types letters, so a word does not start a tool |
| Reset to defaults | Puts every choice of this page back |

Under Appearance, Interface size makes everything larger, also with Ctrl+Plus, Ctrl+Minus and Ctrl+0. Theme there has High Contrast Dark, High Contrast Light and Color-Blind Safe among the others. See [Preferences](preferences.md) for the rest.

## Keyboard

1. F6 moves between the areas of the window, and Shift+F6 goes back.
2. Ctrl+K opens the command palette, which runs any command by its name.
3. ? lists every key, and any of them [can be changed](shortcuts.md#change-a-key).
4. Esc ends a tool.
5. On a Mac, use Cmd for Ctrl. File, Edit, View, Tools and Help are in the menu bar of the system too.

A whole part can be made with keys: [draw with keys](../sketch/keyboard.md), then [pick with keys](../model/picking.md#pick-with-keys). A few things still need a pointer, such as picking a corner point or a spot on a face, and moving through the rows of Items and History.

## Screen readers

FundaCAD 2 does not name its buttons, lists and boxes for a screen reader yet, so NVDA, Narrator, VoiceOver and Orca find little in its window. [Model without sight](../ai/without-sight.md) has a way that works today: you tell an AI assistant what to build and it answers with sizes and checks.

## Report a problem

When something keeps you from working, open Help > [Report a Problem…](../start/report.md). Say what you tried to do, which setting or tool you use, and what happened instead.
