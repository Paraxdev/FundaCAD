# Accessibility

FundaCAD is made to be used with a keyboard alone, with a screen reader, with larger text and with more contrast. This page says what is checked and what is not yet, how to set it up and how to tell us when something does not work for you.

## What every build checks

Each change to FundaCAD's code runs the app's own tests on Windows and Linux, and one that fails turns the build red. These are the ones for accessibility:

1. F6 walks the parts of the window both ways, F10 goes to the menu bar and back, and Tab stays inside an open dialog, menu or question.
2. With keys alone, a tile on Home is opened, faces and edges are stepped through and picked, and a shortcut is changed.
3. In every theme that ships with FundaCAD, text has a contrast of at least 4.5:1 on panels and floating cards, the label of an accent button 4.5:1 and the focus ring 3:1. High Contrast Dark and High Contrast Light are held to 7:1 for text on floating cards and those labels, and 4.5:1 for the ring. An accent of your own is held to the same.
4. Larger click targets makes the controls in Preferences at least 32 pixels high.
5. With Animations off, menus and camera moves land at once.

The pages of this manual are scanned against the WCAG rules a scan can test when they change, once light and once dark.

No build checks these yet:

1. What a screen reader gets from the app, on Windows, Linux or macOS.
2. The app's own screens against the WCAG rules, the size of every button, and the layout at Interface size 150 and 200 percent.
3. The keys on macOS, the tests run on Windows and Linux only.

## What is still checked by hand

No build can listen to a screen reader, so a person runs the same twenty steps with each one before a release, the [screen reader smoke test](https://github.com/Paraxdev/fundacad/blob/main/docs/a11y-smoke.md). No run has been recorded yet, so nothing a screen reader says in FundaCAD has been confirmed by ear. These runs are planned:

| System | Package | Screen reader | Last run |
| --- | --- | --- | --- |
| Ubuntu 24.04, GNOME on Wayland | Flatpak | Orca | not run yet |
| Ubuntu 22.04, GNOME on X11 | `.deb` | Orca | not run yet |
| Windows 11 | installer | NVDA | not run yet |
| macOS 14 or later | `.dmg` | VoiceOver | not run yet |

Also by hand:

1. GNOME on Wayland at 125 and 200 percent display scale: text and lines stay sharp.
2. Narrator and JAWS on Windows, Voice Control and Switch Control on macOS, when there is time.
3. The system's high contrast and reduced motion settings with a screen reader on.

## Settings

Edit, Preferences… (Ctrl+,), Accessibility holds these.

| Setting | What it does |
| --- | --- |
| Contrast | Follow system, Standard, More or Maximum. Follow system is the default and uses the high contrast setting of Windows, and the page says what the system asks for now. More brightens muted text and edges, Maximum draws everything in the full text color |
| Solid panels | Panels and menus are opaque instead of glass. More and Maximum contrast turn it on |
| Animations | Off makes menus, panels and camera moves jump at once |
| Hover delay | How long the pointer rests before one face lights up instead of the whole part |
| Larger click targets | Buttons and handles react over about 32 pixels, with nothing changing size on screen |
| Single key shortcuts | Turn off when voice control or a screen reader types letters |
| Reset to defaults | Puts every choice of this page back, after asking |

Interface size, 80 to 200 percent, is under Appearance, also with Ctrl+Plus, Ctrl+Minus and Ctrl+0. Theme there has High Contrast Dark, High Contrast Light and Color-Blind Safe among the others. See [Preferences](preferences.md) for the rest.

## Keyboard

1. F6 moves between the areas of the window, and Tab and the arrows move inside one.
2. Ctrl+K opens the command palette, which runs any command by its name.
3. ? lists every key, and any of them [can be changed](shortcuts.md#change-a-key).
4. Esc ends a tool, and Shift+F10 opens the menu of a row.
5. On a Mac, use Cmd for Ctrl. File, Edit, View, Tools and Help are in the menu bar of the system too, not tried with VoiceOver yet.

These pages show the keys for each part of the work:

1. [Draw with keys](../sketch/keyboard.md)
2. [Pick with keys](../model/picking.md#pick-with-keys) and [the view as text](../model/picking.md#the-view-as-text)
3. [Keys in the Geometry tab](../model/items.md#keys-in-the-list)
4. [Shortcuts](shortcuts.md)

[Model without sight](../ai/without-sight.md) puts the routes that need no screen together.

## Screen readers

FundaCAD is made to work with NVDA and Narrator on Windows, VoiceOver on macOS and Orca on Linux. [The table above](#what-is-still-checked-by-hand) lists the runs planned, none made yet.

1. FundaCAD opens with Home, a dialog with Blank and the examples. Escape closes it.
2. Press Ctrl+, to open Preferences, move to its list of pages and press Down Arrow until you hear Accessibility. Turn Single key shortcuts off there, so a letter typed in browse mode does not start a tool.
3. FundaCAD hands messages and tool prompts to the screen reader as they appear. Show Last Message, in the command palette (Ctrl+K), brings the newest one back.
4. In browse mode a screen reader may keep some keys for itself, such as the brackets of [Pick with keys](../model/picking.md#pick-with-keys). Switch to focus mode if a key does nothing.

## Linux

Orca finds FundaCAD through the accessibility bus, which the at-spi2-core package brings. GNOME and KDE Plasma start it for you. A minimal desktop, such as i3 or sway, or a container may not have it.

1. If Orca is silent, check that `/usr/share/dbus-1/services/org.a11y.Bus.service` exists. If not, install at-spi2-core from your distribution's packages. The AppImage checks this for you: started from a terminal, it prints the install command when the bus is missing.
2. `NO_AT_BRIDGE=1` in your environment keeps every GTK app, FundaCAD too, from a screen reader. FundaCAD says so when it starts, in the terminal it was started from or in its [log](../start/install.md#where-fundacad-keeps-its-files). Start it without that variable.
3. On GNOME, Super+Alt+S turns Orca on and off. On other desktops, start `orca` from a terminal or your launcher.
4. The Flatpak reaches the bus through Flatpak itself, so only your system needs it.

## Report a problem

Open Report a Problem… from the command palette (Ctrl+K), or press F10 for the menu bar and find it under Help. It works as for any [problem](../start/report.md): the report goes to GitHub, which needs an account. In the description, say:

1. the screen reader or other tool, and its version;
2. the keys you pressed;
3. what you heard, and what you expected to hear.

On Linux the report adds an accessibility line, such as `accessibility: AT-SPI bus up · wayland`. It says whether the bus answered and what in your setup turns screen readers off.
