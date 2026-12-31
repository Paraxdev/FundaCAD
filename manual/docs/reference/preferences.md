# Preferences

Preferences holds the settings that belong to you, not to a document. Open it from Edit, Preferences…, or press Ctrl+,. Most changes apply at once.

![The Appearance page of Preferences, with the list of pages on the left](../img/appearance-page.png)

## Pages

| Page | What it sets |
| --- | --- |
| Appearance | Theme, Home background, Units, Interface size, Language, Reset settings… |
| Viewport | Rendering mode, Background, Reflections, Environment brightness, Bloom, Tangent edges, Path tracer |
| Navigation | Mouse and keys, Camera smoothing, Orbit pivot, Release inertia, Drag faces to push and pull, Drag edges to fillet, Scrolling, Two-finger scroll |
| Accessibility | Contrast, Solid panels, Animations, Hover delay, click targets, labels and messages, see [Accessibility](accessibility.md) |
| AI assistants | See [Connect an AI assistant](../ai/connect.md) |
| Plugins | See [Plugins](../plugins/index.md) |
| Updates | When and where FundaCAD looks for a new version, see [Updates](#updates) |
| Experimental | Log level and the limits FundaCAD keeps for stability |
| Keyboard shortcuts | See [Shortcuts](shortcuts.md) |

## Settings worth knowing

| When | Set | To |
| --- | --- | --- |
| The view is slow or jerky | Viewport, Rendering mode | Performance, or Potato on a very slow computer |
| A metal part looks nearly black | Viewport, Reflections | Another room than Flat, such as Studio |
| Lines across smooth fillets get in the way | Viewport, Tangent edges | Faint or Hide |
| The view turns about the wrong place | Navigation, Orbit pivot | Under cursor, Origin or Selection |
| Two fingers on a touchpad do the wrong thing | Navigation, Scrolling and Two-finger scroll | Touchpad, then Orbits or Pans |
| You want to push a face without opening a tool | Navigation, Drag faces to push and pull | On, it is off at first |
| You fillet edges by accident | Navigation, Drag edges to fillet | Off, it is on at first |
| Path traced fails on your graphics card | Viewport, Path tracer | CPU, much slower but always works |

Units changes only what you see, a document always keeps millimeters.

## Size

Interface size, under Appearance, makes every panel, menu and label larger or smaller. Ctrl+Plus and Ctrl+Minus step it from anywhere in the app, and Ctrl+0 puts it back to 100%.

At a large size, or in a small window, the tool rail scrolls when it no longer fits. An arrow at its top or bottom pages through the tools out of sight.

## Language

Language, under Appearance, changes FundaCAD's text at once. It starts in English. Deutsch, Français, Español, 简体中文 and 日本語 are machine translated, and some parts stay English. To correct a line or add a language, see [Correct a translation](language.md).

The command palette also finds a command by its English name in every language.

Numbers follow the language. In Deutsch, Français and Español a comma is the decimal mark, so `1,5` means 1.5, and lists take a semicolon. A number that could also mean a thousand, such as `1,500` in English, is refused, so write `1.5` or `1500`.

## Themes

Theme colors the whole app. FundaCAD Noir is the default, with four tints of it. FundaCAD Light, Dracula and Solarized Light are there too, High Contrast Dark and Light for strong contrast, and Color-Blind Safe, whose colors stay apart for every common kind of color blindness. System follows your computer's light, dark and contrast settings.

Upload theme… adds your own from a JSON file of colors, such as `--bg` and `--accent`, in hex or rgb(). If its text is hard to read somewhere, the page names the color pairs that fall short.

## Updates

1. **Check for updates automatically** is on to start with. Off, nothing is sent until you use Help, Check for Updates….
2. **Check** picks how often: Every launch, Daily or Weekly.
3. **Channel** picks which versions you get. Changing it can install an older one, and FundaCAD asks first.
4. **Check now** looks at once.

| Channel | What you get |
| --- | --- |
| Stable | Finished versions only |
| Release Candidate | The next version early, for testing |
| Develop | Every new build first, some things in it may not work yet |

How a new version is installed is on the [Install](../start/install.md#updates) page.

## Put things back

Reset settings… at the end of Appearance puts every setting back, your shortcuts too. Your recent documents, materials, environments, themes, language files and plugins stay. A backup of the settings is saved first.

## Experimental

Experimental raises the limits FundaCAD keeps for stability, mostly those of [Path traced](../render/view-modes.md): samples, bounces and the denoiser. Log level sets how much the [log](../start/install.md#where-fundacad-keeps-its-files) and the console show. These can make FundaCAD unstable or crash it, Reset to defaults puts every one back.
