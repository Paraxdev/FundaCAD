# FundaCAD 2 UI kit

The kit lives in `crates/fundacad-app/src/ui/`. Each component sits in its own module, follows one FC1 Vue
component or SCSS class, and takes every size, padding, colour and timing from `ui/tokens.rs` and the theme.

## How a component is built

| Piece | What it does |
|---|---|
| `tokens.rs` | FC1 `_tokens.scss` by name (`S_*`, `R_*`, `FS_*`, `W_*`, `T_*`, `Z_*`, `FLOAT_*`) plus the class sizes FC1 hard codes (`ICON_BTN`, `PREF_CONTROL`, switch sizes, disabled opacities) |
| `look::Status` | hover, press and on (eased 0 to 1), focus, disabled |
| `*look(theme, .., Status) -> Look` | the style for one state, a pure function the tests call |
| `look::stateful` | eases hover, press and on over `T_FAST`, or paints a forced state for the gallery |
| `Control` trait | the builders every control shares: `disabled`, `selected`, `focused`, `force`, `on_click` |

## Components

| Component | Module | FC1 source |
|---|---|---|
| `Button` (Plain, Secondary, Primary, Ghost, Accent, Danger, Link; Default and Pref size) | button.rs | _layout.scss `button`, _modals.scss `.btn`, `.btn-primary`, _prefs.scss `.sc-reset` as Link, _float.scss `.pop-wide`, `.pop-wide.ghost`, `.ctx-item.danger` colours, under the _glass.scss finish |
| `IconButton`, `badge` | icon_button.rs | IconButton.vue, `.icon-btn`, `.icon-btn-badge`, `.float-card-close` / `.float-card-more` as the card size |
| `RailButton` | rail_button.rs | RailButton.vue, `.rail-btn`, `.rail-tile`, `.rail-pill`, `.rail-label`, `.rail-sub` |
| `KeyChip`, `kbd`, `sc_kbd`, `sc_key_look` | key_chip.rs | KeyChip.vue, `.key-chip`, `.key-chip kbd`; _prefs.scss `.sc-key`, `.sc-key kbd` |
| `ChoiceList`, `OptRow` | choice_list.rs | ChoiceList.vue, `.opt-list`, `.opt-row`, `.opt-hint` |
| `Tabs`, `Tab` | tabs.rs | Tabs.vue, `.float-tabs`, `.float-tab`, `.active::after` |
| `Toggle`, `Switch` | toggle.rs | Toggle.vue, `.float-toggle`, `.ft-label`, `.ft-state`, `.ft-switch`; _inspector.scss `.param-switch` |
| `Popover` | popover.rs | Popover.vue, `.float-popover`, `.float-popover.select-pop` |
| `Select` | select.rs | Select.vue, `.sm-select.select-trigger`, `.pref-card .sm-select` |
| `Card` (Float, Solid, Glass) | card.rs | `.float-card` with head, title, body and foot, `.modal-panel` as Glass |
| `Chip` (chip, pill, badge; tones) | chip.rs | `.section-chip`, `.rail-pill`, `.home-badge`, tones as `.toast-error` / `.toast-warning` |
| `Field` (Text, Param, Pref; unit, error, stale, fx) | field.rs | `.sm-input`, `.param-row input`, `.input-error`, `.param-stale`, `.pref-number .sm-input`, `.dim-unit` |
| `Slider` | controls.rs | `.sm-slider` (Chrome range with `accent-color`) |
| `Checkbox` | controls.rs | `input[type=checkbox]` of `.sm-inv` and the palette rows |
| `Segmented` (a segment or all can be disabled) | controls.rs | `.pref-seg`, `.pref-seg button:disabled` |
| `Menu`, `MenuItem`, `separator` | menu.rs | _timeline.scss `.context-menu`, `.ctx-item`, `.ctx-label`, `.ctx-key`, `.ctx-caret`, `.ctx-item.danger`, `.ctx-sep` |
| `ListRow` | rows.rs | `.choice-check`, sized like `.palette-row`, `.tree-folder`, `.home-nav-row`, picked as `.home-nav-row.active` |
| `InspectorRow` | rows.rs | `.param-row`, `.param-row label`, `.param-value`, `.fx-row label::before`, `.param-note` |
| `SectionHeader`, `Divider` | section.rs | `.sm-section`, `.pop-section`, `.pop-rule`, `.ctx-sep`, the `.float-card-foot` edge |
| `PrefsCard`, `NavButton`, `hint`, `error`, `readout`, `warning`, `pane_title` | prefs_card.rs | `.pref-card`, `.pref-head`, `.pref-sub`, `.pref-title`, `.pref-hint`, `.prefs-nav-btn`, `.prefs-readout`, `.pref-warning`, `.prefs-pane h2` |
| `Tooltip`, `Tip`, `tooltip::text` | tooltip.rs | native `title` hint (FC1 has no tooltip class), themed `--panel-2` on `--line-strong` |

The older helpers in `ui/mod.rs` (`float_card`, `chip`, `icon_button`, `tile`) stay until phase 2 moves their
callers onto the components above.

## Colour tokens

Colours live in the theme. FC1 names map to these fields:

| FC1 | FC2 |
|---|---|
| `--bg`, `--viewport-bg`, `--panel`, `--panel-2`, `--raised`, `--raised-2` | `bg`, `viewport_bg`, `panel`, `panel_2`, `raised`, `raised_2` |
| `--line`, `--line-strong`, `--pick-line` | `line`, `line_strong`, `pick_line` |
| `--text`, `--text-dim`, `--text-mute`, `--on-accent` | `text`, `text_dim`, `text_mute`, `on_accent` |
| `--accent`, `--accent-hot`, `--accent-tint`, `--accent-tint-2`, `--accent-blue` | `accent`, `accent_hot`, `accent_tint`, `accent_tint_2`, `accent` |
| `--accent-glow` | `Fc1Colors::accent_glow()` |
| `--ok`, `--warn`, `--error`, `--error-tint` | `ok`, `warn`, `error`, `error_tint` |
| `--float-bg`, `--float-bg-solid`, `--float-line` | `float_bg`, `float_bg_solid`, `Fc1Colors::float_line()` |
| `--shadow-1`, `--shadow-2`, `--shadow-3`, `--shadow-pill`, `--float-shadow` | `SHADOW_1` (none), `shadow_2`, `shadow_3`, `shadow_pill`, `float_shadow` |
| `--glass-sheen`, `--glass-inset`, `--glass-rim` | `Fc1Colors::glass_sheen()` (flat), `rail_button::glass_inset()`, flat edge (GPUI has no gradient border) |

## Gallery

`FUNDA_KIT=<1..3>` with the `shot` feature opens the gallery in place of the app, each component in each state,
forced rather than hovered. Page 1: buttons, icon buttons, rail, tabs, chips. Page 2: choices, switches, checkbox,
slider, segmented, select, fields. Page 3: cards, popover, menu, list rows, tooltip, prefs cards.

## Phase 2: screens onto the kit

`ui/ratchet_tests.rs` counts raw pixel literals (`px(12.)`, which `rounded` and `text_size` take) outside `src/ui`
and `src/theme`. It started at 487, the count once the lanes built before the kit had landed, and fails when the count grows. Lower `LIMIT` as screens move. Now 467, after prefs moved.

Counts at the start of phase 2 (style calls are every `px(`, `rounded(` and `text_size(`; raw are numeric `px(`):

| Order | Area | Style calls | Raw | Moves onto |
|---|---|---|---|---|
| 1 | prefs (view.rs, shortcuts.rs), moved, 1 raw left in the `checkbox` the plugins share | 131 | 20 | PrefsCard, Segmented, Select, Field, Checkbox, KeyChip |
| 2 | overlay (menu, palette, toast, notice, radial) | 109 | 33 | Menu, MenuItem, ListRow, Card, Tooltip |
| 3 | shell inspector and params (inspector, params, items, items_params, inspect) | about 190 | about 40 | InspectorRow, Field, Switch, SectionHeader |
| 4 | shell tool cards and panels (tool_card, mirror_*, blend_panel, value_popup, tool_chrome, stress) | about 230 | about 60 | Card, Button, Tabs, Toggle, Popover |
| 5 | shell chrome (rail, rail_menu, titlebar, status, history, view_controls, render_dock, ref_image) | about 330 | about 110 | RailButton, IconButton, Chip, Menu |
| 6 | home (mod.rs, drawer.rs) | 139 | 9 | ListRow, Card, Button |
| 7 | plugins | 126 | 41 | Card, InspectorRow, Field |
| 8 | viewport overlays (sketching, blend, gizmo_paint) | 176 | 50 | mostly geometry, tokens only where it is chrome |

Prefs and overlay go first: they are self contained, and almost every row in them has a kit component already.
Shell goes in small groups because other lanes edit it. Viewport goes last, since most of its pixels are
geometry rather than chrome.
