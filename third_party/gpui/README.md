# GPUI fork for FundaCAD 2

The crates.io snapshots of Zed's GPUI at 0.3.14 (zed@f126950), Apache-2.0, with the changes below. `crates/fundacad-app`
pulls them in through `[patch.crates-io]`. The `examples` folder and its `[[example]]` entries were dropped from
`gpui-pre`.

| Crate | File | Change |
|---|---|---|
| gpui-pre | src/window.rs | `Window::paint_external_texture` paints an app rendered texture as a polychrome sprite, with clip, corner radii and opacity; drop shadows pass the casting element's bounds and corner radii so the shader paints them only outside it |
| gpui-pre | src/window.rs | `Window::set_ui_zoom` scales the UI as a browser's page zoom: the scale factor is multiplied and the viewport, mouse position, mouse, scroll, pinch and file drop events and the IME position are divided or multiplied to match; touch gestures are not scaled |
| gpui-pre | src/window.rs | `Window::with_element_opacity` is public, so the app fades an external texture it paints |
| gpui-pre | src/scene.rs | `Shadow` carries `caster_bounds`, the element that casts the shadow |
| gpui-pre | src/scene.rs, src/window.rs, src/style.rs, src/styled.rs | `CornerShape` (`Auto`, `Squircle`): `Style::corner_shape`, set by `Styled::squircle()`, goes through `Window::paint_shaped_quad` (`PaintQuad` is unchanged, gpui-base builds it) to `Quad` in the second byte of the border style word (`BorderStyle` is a byte now, `Quad` keeps its size) and to `Shadow` in its last word; `paint_drop_shadows` and `paint_inset_shadows` take it |
| gpui-pre | src/debug_overlay.rs | its quads carry `CornerShape::Auto` |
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
| gpui-pre-wgpu | src/cosmic_text_system.rs | `CosmicTextSystem::new_with_font_dir` reads the fonts of one folder, for Android |
| gpui-pre-windows | Cargo.toml | depends on gpui-pre-wgpu; `test-support` turns on its readback |
| gpui-pre-windows | src/win_renderer.rs | new: windows draw through gpui-pre-wgpu, `FUNDA_GPUI_RENDERER=dx` keeps DirectX 11 |
| gpui-pre-windows | src/window.rs | uses `WinRenderer`; no `WS_EX_NOREDIRECTIONBITMAP` with wgpu, since Vulkan and GL cannot present without it |
| gpui-pre-windows | src/window.rs | a normal window opened with `focus: false` goes to the bottom of the z-order before it is shown, so it never covers the active window |
| gpui-pre-windows | src/gpui_windows.rs | wires `win_renderer` in |
| gpui-pre-windows | src/shaders.hlsl | drop shadows are clipped to outside the casting element, as in CSS; the dashed border check reads only the border style word's low byte |

Each changed file says so on its first line (`Modified by FundaCAD:`), as Apache 2.0 section 4(b) asks.

Findings behind these: the spike notes in breadcrumb mcanqs62 (viewport) and fas3x9a9 (OpenGL).

To move to a newer GPUI, diff this folder against the 0.3.14 sources from crates.io to list the changes, then carry
them over to the new snapshots by hand.

## gpui-pre-android

GPUI's window, input and life cycle on Android, written for FundaCAD and pulled in by `crates/fundacad-app` as a path
dependency. GPUI itself has no Android part. `callback_slot`, `clipboard`, `dispatcher`, `display`, `keys`, `platform`,
`raw_window` and `window` are adapted from `gpui_platform_android` of [pgpui](https://github.com/tridtsatx/pgpui)
(crate pgpui-platform-android 0.3.0-pled.2, commit d7d2171815432f78a69e7899ccc296265662659c), Apache-2.0, which is in
`gpui-pre-android/LICENSE-APACHE`. Its touch, text, mouse and file parts and the Java half are FundaCAD's own, under the
same license. Three others were looked at and not used: gpui-pre-mobile (its source is AGPL now), parallax-android (a
large Java embedding of its own) and gpui-android (Android views behind GPUI's names, not GPUI).

- `java/dev/fundacad/gpui` holds the activity (a `NativeActivity`), the file picker and the provider that lends a file to
  another app. `packaging/fc2/android/build-apk.sh` compiles them with the app.
- A finger is a mouse: a tap clicks, holding still is the right button, moving drags or scrolls, two fingers pan and
  pinch as a touchpad does.
