# GPUI fork for FundaCAD 2

The crates.io snapshots of Zed's GPUI at 0.3.14 (zed@f126950), Apache-2.0, with the changes below. `crates/fundacad-app`
pulls them in through `[patch.crates-io]`. The `examples` folder and its `[[example]]` entries were dropped from
`gpui-pre`.

| Crate | File | Change |
|---|---|---|
| gpui-pre | src/window.rs | `Window::paint_external_texture` paints an app rendered texture as a polychrome sprite, with clip, corner radii and opacity; drop shadows pass the casting element's bounds and corner radii so the shader paints them only outside it; a drop shadow's corners grow with its spread, as in CSS |
| gpui-pre | src/window.rs | `Window::set_ui_zoom` scales the UI as a browser's page zoom: the scale factor is multiplied and the viewport, mouse position, mouse, scroll, pinch and file drop events and the IME position are divided or multiplied to match; touch and long press events scale too |
| gpui-pre | src/elements/zoom.rs, src/elements/mod.rs, src/elements/div.rs, src/window.rs, src/taffy.rs, src/platform.rs, src/interactive.rs, src/gestures.rs | `zoomed(factor, child)` lays out and paints one part of the window at a size of its own: inside it pixels, rem, text, mouse events and hitboxes count in the area's pixels, `Window::area_zoom`, `from_area` and `from_area_at` turn them into the window's |
| gpui-pre | src/window.rs, src/elements/div.rs | `Window::set_press_reach`: a control takes a left press in at least that width and height, also where it is drawn smaller, the nearer of two controls takes one between them, and the event's position moves onto it |
| gpui-pre | src/window.rs, src/elements/div.rs | `Window::reveal_focus` scrolls the containers around the focused field until it shows, for an on screen keyboard that takes most of the window |
| gpui-pre | src/window.rs | a pointer that leaves the window, or a finger that scrolled, takes the mouse position with it, also through a zoom or resize, and draws a frame, so what it was on does not stay hovered |
| gpui-pre | src/window.rs | `Window::with_element_opacity` is public, so the app fades an external texture it paints |
| gpui-pre | src/scene.rs | `Shadow` carries `caster_bounds`, the element that casts the shadow |
| gpui-pre | src/scene.rs, src/window.rs, src/style.rs, src/styled.rs | `CornerShape` (`Auto`, `Squircle`): `Style::corner_shape`, set by `Styled::squircle()`, goes through `Window::paint_shaped_quad` (`PaintQuad` is unchanged, gpui-base builds it) to `Quad` in the second byte of the border style word (`BorderStyle` is a byte now, `Quad` keeps its size) and to `Shadow` in its last word; `paint_drop_shadows` and `paint_inset_shadows` take it |
| gpui-pre | src/app.rs, src/window.rs | `KeystrokeEvent::is_held` tells keystroke interceptors that a held key repeats |
| gpui-pre | src/pointer.rs, src/gpui.rs, src/window.rs | new: `last_pointer` tells a mouse press from a finger's or a pen's, and `hold_virtual_keyboard` keeps the virtual keyboard shut while the app shows keys of its own |
| gpui-pre | src/fingers.rs, src/gpui.rs | new: `Fingers` makes taps, drags, scrolls, pans, pinches and long presses of the fingers on a window, for gpui-pre-android, gpui-pre-ios and gpui-pre-windows |
| gpui-pre | src/debug_overlay.rs | its quads carry `CornerShape::Auto` |
| gpui-pre | src/app.rs, src/platform.rs | `App::on_quit_request` and `App::cancel_quit`: the app is asked before macOS ends it and may answer later |
| gpui-pre | src/app/test_context.rs, src/platform/test/platform.rs | `simulate_quit_request` and `quit_answer` test the same |
| gpui-pre | src/app/test_context.rs | `simulate_app_lifecycle` tells the app that a phone shows or hides it |
| gpui-pre-wgpu | Cargo.toml | the wgpu backends (Vulkan, GL, Metal) are enabled on Windows too |
| gpui-pre-wgpu | src/gpui_wgpu.rs | `register_external_texture`, `shared_context` and `shared_context_generation`: the app draws on GPUI's device into textures GPUI composites |
| gpui-pre-wgpu | src/wgpu_context.rs | each native context is published for `shared_context`; OpenGL 3.3 and GLES 3.0 adapters without storage buffers take the WebGL2 limits and the texture based instance data |
| gpui-pre-wgpu | src/wgpu_atlas.rs | `WgpuTextureInfo` is `Clone` |
| gpui-pre-wgpu | src/wgpu_renderer.rs | texture lookups fall back to the external textures; `mod readback`; the record size test counts the larger `Shadow`; the quad tests set a `CornerShape` |
| gpui-pre-wgpu | src/wgpu_renderer/readback.rs | new: `WgpuRenderer::render_to_image` draws a scene offscreen and reads it back, behind `test-support` |
| gpui-pre-wgpu | src/shaders.wgsl | drop shadows are clipped to outside the casting element, as in CSS; rounded corners are squircles (CSS `corner-shape: squircle`) unless the radius makes a pill or a circle, or always with `CornerShape::Squircle`, which quads read from the border style word's second byte and shadows from their last word; blurred and inset shadows and dashed border spacing still model circular corners, close enough at UI sizes; the DirectX path keeps circles |
| gpui-pre-wgpu | src/shaders_webgl.wgsl | the `Shadow` record read is 32 words, with `caster_bounds` |
| gpui-pre | src/gpui.rs | the priority queue is there on Android too |
| gpui-pre | src/interactive.rs, src/elements/div.rs, src/elements/list.rs | `ScrollEvent::starts_touch_along`: a container with room to scroll answers a finger's first scroll event along its axis with `prevent_default`, so gpui-pre-android tells a scroll from the drag of what the finger is on |
| gpui-pre | src/elements/div.rs | `aria_live`: a screen reader says the element when it appears or its text changes |
| gpui-pre-wgpu | src/cosmic_text_system.rs | `CosmicTextSystem::new_with_font_dir` reads the fonts of one folder, for Android |
| gpui-pre-wgpu | src/wgpu_renderer.rs | a renderer can draw on a `CAMetalLayer` (`new_on_layer`, `recover_on_layer`); on macOS a transparent window also takes the premultiplied alpha mode's post multiplied sibling, the only one Metal has, and text keeps the coverage Core Graphics gives it, without gamma or contrast correction |
| gpui-pre-wgpu | src/wgpu_context.rs | macOS uses the Metal backend |
| gpui-pre-wgpu | src/wgpu_context.rs | Windows keeps one instance for the process and never drops it, the exit of its OpenGL thread can deadlock the driver with a Vulkan device being made. A recovery that fails 10 times in a row gets a new one, at most 3 times |
| gpui-pre-macos | Cargo.toml | depends on gpui-pre-wgpu; `test-support` turns on its readback |
| gpui-pre-macos | src/mac_renderer.rs | new: windows draw through gpui-pre-wgpu on Metal, `FUNDA_GPUI_RENDERER=metal` keeps the old Metal renderer |
| gpui-pre-macos | src/window.rs | uses `MacRenderer`; a wgpu window is paced by `CVDisplayLink`, as `CAMetalDisplayLink` cannot be combined with the `nextDrawable` wgpu calls, and draws a frame again that the layer had no drawable for |
| gpui-pre-macos | src/window.rs | activating a minimized window brings it back from the Dock |
| gpui-pre-macos | src/platform.rs | activating a hidden app shows it; `applicationShouldTerminate` asks the app through `on_quit_request` and answers AppKit later; the Window menu, which AppKit fills with the open windows, is found by its name in all of FundaCAD's languages |
| gpui-pre-macos | src/gpui_macos.rs | wires `mac_renderer` in |
| gpui-pre-windows | Cargo.toml | depends on gpui-pre-wgpu; `test-support` turns on its readback |
| gpui-pre-windows | src/win_renderer.rs | new: windows draw through gpui-pre-wgpu, `FUNDA_GPUI_RENDERER=dx` keeps DirectX 11 |
| gpui-pre-windows | src/window.rs | uses `WinRenderer`; no `WS_EX_NOREDIRECTIONBITMAP` with wgpu, since Vulkan and GL cannot present without it |
| gpui-pre-windows | src/window.rs | a normal window opened with `focus: false` goes to the bottom of the z-order before it is shown, so it never covers the active window |
| gpui-pre-windows | src/events.rs | a press says whether a mouse, a finger or a pen made it; the pointer messages of fingers go to `Pointers` and not to Windows, which would make mouse messages of them |
| gpui-pre-windows | src/pointer.rs, src/window.rs | new: `Pointers` turns the pointer messages of one window into `Fingers`, holds back the hand beside a pen and tells the eraser end from the tip; Windows draws no ripple under a finger; `FUNDA_TOUCH=0` leaves fingers to Windows as before |
| gpui-pre-windows | src/gpui_windows.rs | wires `win_renderer` and `pointer` in |
| gpui-pre-windows | src/shaders.hlsl | drop shadows are clipped to outside the casting element, as in CSS; the dashed border check reads only the border style word's low byte |
| gpui-pre-wgpu | src/wgpu_context.rs, src/wgpu_renderer.rs | what macOS gets on Metal iOS gets too |
| gpui-pre-ios | src/ios.rs, src/gpui_ios.rs, src/ios/window.rs, src/ios/renderer.rs | windows draw through gpui_wgpu on Metal instead of the own renderer, so the viewport shares GPUI's device; fingers go through the shared recognizer in `gpui-pre/src/fingers.rs` |
| gpui-pre-ios | src/ios/pointer.rs, src/ios/events.rs | a pencil and a mouse press and drag as a mouse does |
| gpui-pre-ios | src/ios/text_input.rs | the return key is a key press, and the app can keep the keyboard shut |
| gpui-pre-ios | src/ios/files.rs, src/ios/platform.rs, src/ios/application.rs | opening and saving go through the system's file picker, and documents another app hands over are opened |

Each changed file says so on its first line (`Modified by FundaCAD:`), as Apache 2.0 section 4(b) asks.

Findings behind these: the spike notes in breadcrumb mcanqs62 (viewport) and fas3x9a9 (OpenGL).

To move to a newer GPUI, diff this folder against the 0.3.14 sources from crates.io to list the changes, then carry
them over to the new snapshots by hand.

## gpui-pre-android

GPUI's window, input and life cycle on Android, written for FundaCAD and pulled in by `crates/fundacad-app` as a path
dependency. GPUI itself has no Android part. `callback_slot`, `clipboard`, `dispatcher`, `display`, `keys`, `platform`,
`raw_window` and `window` are adapted from `gpui_platform_android` of [pgpui](https://github.com/tridtsatx/pgpui)
(crate pgpui-platform-android 0.3.0-pled.2, commit d7d2171815432f78a69e7899ccc296265662659c), Apache-2.0, which is in
`gpui-pre-android/LICENSE-APACHE`. Its touchpad, text, key name, mouse and file parts and the Java half are FundaCAD's
own, under the same license, and so is the recognizer in `gpui-pre/src/fingers.rs`. Three others were looked at and not
used: gpui-pre-mobile (its source is AGPL now), parallax-android (a large Java embedding of its own) and gpui-android
(Android views behind GPUI's names, not GPUI).

- `java/dev/fundacad/gpui` holds the activity (a `NativeActivity`), the file picker and the provider that lends a file to
  another app, and `Installer`, which hands a newer APK of the app to Android (`src/installer.rs`).
  `packaging/fc2/android/build-apk.sh` compiles them with the app.
- A finger is a mouse: a tap clicks, holding still is the right button, moving drags or scrolls, two fingers pan and
  pinch as a touchpad does.
- A touchpad's two finger swipe and pinch come as fingers of a mouse without a button, `touchpad` makes scroll and pinch
  events of them.
- `names` holds the names of Android's key codes, for a keyboard with keys and for the arrows of the one on the screen.
- The input method starts over when another field gets the focus, or it would type its unfinished text there again.
- `files` keeps a document that came from the system's picker tied to its original through the app's `Keeper`.

## gpui-pre-ios

The upstream 0.3.14 crate opens a UIKit window and reports scene activation, backgrounding, return to the foreground
and disconnection. It reports the safe area and keyboard frame, handles marked text and delivers individual touches.
It has no equivalent of Android's `Fingers` gestures or FundaCAD's control over when the keyboard appears. Both path
prompts return errors. Its Metal renderer owns a separate device and cannot paint the viewport's wgpu textures.

The fork keeps the UIKit window, scene callbacks and text input. It uses the shared `Fingers` recognizer, handles
Return and keyboard dismissal, and draws on the window's Metal layer with the same wgpu device as the viewport.
`files.rs` presents the system document picker. Files in Documents open in place. For other locations it keeps a
bookmark and uses coordinated reads and writes with the same `Keeper` as Android.
