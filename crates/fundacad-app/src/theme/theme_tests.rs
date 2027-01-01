use super::*;

fn same(a: Rgb, b: Rgb) {
    let d = [(a.r, b.r), (a.g, b.g), (a.b, b.b), (a.a, b.a)].iter().map(|(x, y)| (x - y).abs()).fold(0., f32::max);
    assert!(d < 1e-4, "{a:?} != {b:?}");
}

fn theme(id: &str, s: Settings) -> Theme {
    ThemeState::build(&Settings { choice: id.into(), ..s }, OsAppearance::default(), &[])
}

#[test]
fn system_follows_the_os() {
    let s = Settings::default();
    let dark = OsAppearance { dark: true, contrast: false };
    assert_eq!(ThemeState::build(&s, dark, &[]).id, palette::NOIR_ID);
    assert_eq!(ThemeState::build(&s, OsAppearance::default(), &[]).id, palette::LIGHT_ID);
    let hc = OsAppearance { dark: true, contrast: true };
    assert_eq!(ThemeState::build(&s, hc, &[]).id, palette::HIGH_CONTRAST_DARK_ID);
}

#[test]
fn a_removed_upload_falls_back_to_system() {
    let t = theme("custom-gone", Settings::default());
    assert_eq!(t.id, palette::LIGHT_ID);
}

#[test]
fn derived_fills_follow_the_mode() {
    let noir = theme(palette::NOIR_ID, Settings::default());
    same(noir.float_bg_solid, palette::NOIR.panel.alpha(0.92));
    same(noir.control_edge, palette::NOIR.text.alpha(0.5));
    let light = theme(palette::LIGHT_ID, Settings::default());
    assert_eq!(light.mode, Mode::Light);
    same(light.float_bg_solid, Rgb::WHITE.mix(0.7, palette::LIGHT.bg));
    same(light.control_edge, palette::LIGHT.text.alpha(0.68));
    assert_eq!(light.shadow_3.len(), 2);
    // High contrast sets its own edge, which beats the mode's.
    let hc = theme(palette::HIGH_CONTRAST_LIGHT_ID, Settings::default());
    same(hc.control_edge, Rgb::hex(0x333333));
}

#[test]
fn contrast_setting_swaps_tokens() {
    let more = theme(palette::NOIR_ID, Settings { contrast: Contrast::More, ..Default::default() });
    same(more.text_mute, palette::NOIR.text_dim);
    same(more.control_edge, palette::NOIR.text_dim);
    assert_eq!(more.focus_ring_width, 3.);
    let max = theme(palette::NOIR_ID, Settings { contrast: Contrast::Maximum, ..Default::default() });
    same(max.text_dim, palette::NOIR.text);
    same(max.line_strong, palette::NOIR.text);
    same(max.text_faint, palette::NOIR.text.mix(0.7, palette::NOIR.panel));
}

#[test]
fn shipped_text_reads_on_its_panel() {
    for sh in palette::SHIPPED {
        let t = theme(sh.id, Settings::default());
        for (name, fg) in [("text", t.text), ("text_dim", t.text_dim), ("text_mute", t.text_mute)] {
            let c = fg.contrast(t.panel);
            assert!(c >= 4.5, "{} {name} on panel is {c:.2}", sh.id);
        }
    }
}

fn state(s: Settings, os: OsAppearance, custom: Vec<Custom>) -> ThemeState {
    ThemeState::new(s, os, custom)
}

fn custom(id: &str, mode: Mode, palette: Palette) -> Custom {
    Custom { id: id.into(), label: id.into(), mode, palette }
}

#[test]
fn update_ignores_a_change_that_changes_nothing() {
    let st = state(Settings::default(), OsAppearance::default(), vec![custom("mine", Mode::Dark, palette::NOIR)]);
    assert!(st.edited(|_, _| {}).is_none());
    assert!(st.edited(|s, _| s.choice = SYSTEM_ID.into()).is_none());
    assert!(st.edited(|_, c| c[0] = c[0].clone()).is_none());
    let next = st.edited(|s, _| s.contrast = Contrast::More).expect("a new contrast is a change");
    assert_eq!(next.settings().contrast, Contrast::More);
    assert_eq!(next.theme().focus_ring_width, 3.);
    assert!(st.edited(|_, c| c.clear()).is_some());
}

#[test]
fn a_taken_id_does_not_make_a_palette() {
    let taken = |id: &str| custom(id, Mode::Light, palette::LIGHT);
    let st = state(
        Settings::default(),
        OsAppearance::default(),
        vec![taken(palette::NOIR_ID), taken(SYSTEM_ID), taken("mine"), taken("mine"), taken("other")],
    );
    let ids: Vec<_> = st.custom().iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["mine", "other"]);
    let listed: Vec<_> = st.entries().iter().map(|e| e.id.to_string()).collect();
    let mut unique = listed.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(listed.len(), unique.len());
    // An edit that adds one is a no-op.
    assert!(st.edited(|_, c| c.push(taken(palette::LIGHT_ID))).is_none());
}

#[test]
fn set_os_reaches_system_only() {
    let system = state(Settings::default(), OsAppearance::default(), vec![]);
    assert!(system.with_os(OsAppearance::default()).is_none());
    let dark = system.with_os(OsAppearance { dark: true, contrast: false }).expect("dark is a change");
    assert_eq!(dark.theme().id, palette::NOIR_ID);
    let hc = dark.with_os(OsAppearance { dark: true, contrast: true }).expect("contrast is a change");
    assert_eq!(hc.theme().id, palette::HIGH_CONTRAST_DARK_ID);
    let hc_light = hc.with_os(OsAppearance { dark: false, contrast: true }).unwrap();
    assert_eq!(hc_light.theme().id, palette::HIGH_CONTRAST_LIGHT_ID);

    let pinned = Settings { choice: palette::NOIR_ID.into(), ..Default::default() };
    let fixed = state(pinned, OsAppearance::default(), vec![]);
    let moved = fixed.with_os(OsAppearance { dark: false, contrast: true }).unwrap();
    assert_eq!(moved.theme().id, palette::NOIR_ID);
    assert!(moved.os.contrast);
}

#[test]
fn follow_system_reads_the_window_and_the_platform_flag() {
    use WindowAppearance::*;
    for (w, dark) in [(Dark, true), (VibrantDark, true), (Light, false), (VibrantLight, false)] {
        assert_eq!(OsAppearance::from_window(w, false), OsAppearance { dark, contrast: false });
        assert_eq!(OsAppearance::from_window(w, true), OsAppearance { dark, contrast: true });
    }
    // HCF_HIGHCONTRASTON is bit 0 of dwFlags, the other flags (available, hotkey) do not turn it on.
    assert!(high_contrast_on(0x1));
    assert!(high_contrast_on(0x1 | 0x4 | 0x40));
    assert!(!high_contrast_on(0));
    assert!(!high_contrast_on(0x2 | 0x4));
    let os = OsAppearance::from_window(Dark, high_contrast_on(0x1));
    let st = state(Settings::default(), OsAppearance::default(), vec![]).with_os(os).unwrap();
    assert_eq!(st.theme().id, palette::HIGH_CONTRAST_DARK_ID);
}

#[test]
fn more_contrast_keeps_a_palette_text_faint() {
    let set = Rgb::hex(0x123456);
    let mine = custom("mine", Mode::Dark, Palette { text_faint: Some(set), ..palette::NOIR });
    let more = Settings { choice: "mine".into(), contrast: Contrast::More, ..Default::default() };
    let t = ThemeState::build(&more, OsAppearance::default(), &[mine.clone()]);
    same(t.text_faint, set);
    same(t.text_mute, palette::NOIR.text_dim);
    let max = Settings { contrast: Contrast::Maximum, ..more };
    same(ThemeState::build(&max, OsAppearance::default(), &[mine]).text_faint, set);
    // Left out, it follows the swapped text_mute.
    let t = theme(palette::NOIR_ID, Settings { contrast: Contrast::More, ..Default::default() });
    same(t.text_faint, palette::NOIR.text_dim.mix(0.7, palette::NOIR.panel));
}

#[test]
fn hit_honours_larger_click_targets() {
    let normal = theme(palette::NOIR_ID, Settings::default());
    assert_eq!(normal.hit(20.), HIT_MIN);
    assert_eq!(normal.hit(40.), 40.);
    let large = theme(palette::NOIR_ID, Settings { large_targets: true, ..Default::default() });
    assert_eq!(large.hit(20.), HIT_MIN_LARGE);
    assert_eq!(large.hit(24.), HIT_MIN_LARGE);
    assert_eq!(large.hit(40.), 40.);
}

/// The minimum ratios of ui/contrast.ts: text and lines or edges, 4.5 and 3 as shipped, 7 and 4.5 in the High
/// Contrast themes.
fn bar(id: &str) -> (f32, f32) {
    if id == palette::HIGH_CONTRAST_DARK_ID || id == palette::HIGH_CONTRAST_LIGHT_ID {
        (7., 4.5)
    } else {
        (4.5, 3.)
    }
}

#[test]
fn text_reads_on_the_solid_float_over_a_white_model() {
    for sh in palette::SHIPPED {
        let t = theme(sh.id, Settings::default());
        let solid = t.float_bg_solid.over(Rgb::WHITE);
        let (text, _) = bar(sh.id);
        for (name, fg) in [("text", t.text), ("text_dim", t.text_dim), ("text_mute", t.text_mute)] {
            let c = fg.contrast(solid);
            assert!(c >= text, "{} {name} on float_bg_solid is {c:.2}", sh.id);
        }
    }
}

#[test]
fn a_field_edge_stands_clear_of_the_well_and_what_is_around_it() {
    for sh in palette::SHIPPED {
        let t = theme(sh.id, Settings::default());
        let (_, edge) = bar(sh.id);
        let glass = t.float_bg.over(t.viewport_bg);
        for (on, under) in [("panel", t.panel), ("panel_2", t.panel_2), ("glass", glass)] {
            let well = t.field_bg.over(under);
            let line = t.control_edge.over(well);
            let (outer, inner) = (line.contrast(under), line.contrast(well));
            assert!(outer >= edge, "{} edge on the field against {on} is {outer:.2}", sh.id);
            assert!(inner >= edge, "{} edge on the field well on {on} is {inner:.2}", sh.id);
        }
    }
}

#[test]
fn accent_and_its_label_read_each_other() {
    for sh in palette::SHIPPED {
        let t = theme(sh.id, Settings::default());
        let (text, ring) = bar(sh.id);
        let label = t.on_accent.contrast(t.accent);
        assert!(label >= text, "{} on_accent on accent is {label:.2}", sh.id);
        for (on, bg) in [("panel", t.panel), ("panel_2", t.panel_2), ("raised", t.raised), ("raised_2", t.raised_2)] {
            let c = t.accent.contrast(bg);
            assert!(c >= ring, "{} focus ring on {on} is {c:.2}", sh.id);
        }
    }
}

#[test]
fn without_the_blur_raised_panels_fill_solid_with_the_panel() {
    for id in [palette::NOIR_ID, palette::LIGHT_ID] {
        let glass = theme(id, Settings::default());
        assert!(glass.float_bg.a < 1., "{id} glass is see-through");
        for s in [
            Settings { glass: false, ..Default::default() },
            Settings { contrast: Contrast::More, ..Default::default() },
        ] {
            let t = theme(id, s);
            same(t.float_bg, t.panel);
            same(t.float_bg_solid, t.panel);
            assert_eq!((t.float_tile_bg.a, t.float_chip_bg.a), (1., 1.), "{id} tiles and chips fill solid");
        }
    }
}

#[test]
fn contrast_follows_the_os_until_one_is_chosen_and_solid_panels_drop_the_glass() {
    let os = OsAppearance { dark: true, contrast: true };
    let pinned = |contrast, solid| Settings { choice: palette::NOIR_ID.into(), contrast, solid, ..Default::default() };
    let follows = state(pinned(Contrast::System, false), OsAppearance::default(), vec![]);
    assert_eq!((follows.contrast(), follows.theme().focus_ring_width), (Contrast::Standard, 2.));
    let asked = follows.with_os(os).unwrap();
    assert_eq!((asked.contrast(), asked.theme().focus_ring_width), (Contrast::More, 3.));
    assert_eq!(asked.theme().float_bg.a, 1.);
    let chosen = state(pinned(Contrast::Standard, false), os, vec![]);
    assert_eq!((chosen.contrast(), chosen.theme().focus_ring_width), (Contrast::Standard, 2.));
    assert!(chosen.theme().float_bg.a < 1.);
    assert_eq!(state(pinned(Contrast::Standard, true), os, vec![]).theme().float_bg.a, 1.);
}

#[test]
fn a_chosen_accent_reads_in_every_theme_at_every_contrast() {
    let steps = [0x00, 0x55, 0xaa, 0xff];
    let colors: Vec<u32> =
        steps.iter().flat_map(|r| steps.iter().flat_map(move |g| steps.map(|b| r << 16 | g << 8 | b))).collect();
    for sh in palette::SHIPPED {
        let (text, edge) = bar(sh.id);
        for contrast in [Contrast::Standard, Contrast::More, Contrast::Maximum] {
            for own in &colors {
                let t = theme(sh.id, Settings { accent: Some(*own), contrast, ..Default::default() });
                let label = t.on_accent.contrast(t.accent);
                assert!(label >= text, "{} #{own:06x} label is {label:.2}", sh.id);
                for bg in [t.panel, t.panel_2, t.raised, t.raised_2] {
                    let c = t.accent.contrast(bg);
                    assert!(c >= edge, "{} #{own:06x} on {bg:?} is {c:.2}", sh.id);
                }
            }
        }
    }
}

#[test]
fn an_accent_that_reads_is_kept_as_it_was_chosen() {
    for own in [0x9a9ff0, 0x3fa9f5, 0xff4d6d, 0xff8a3d] {
        let t = theme(palette::NOIR_ID, Settings { accent: Some(own), ..Default::default() });
        assert_eq!(t.accent, Rgb::hex(own));
        assert_ne!(t.accent_hot, palette::NOIR.accent_hot);
    }
}

#[test]
fn own_colors_stay_over_another_theme_and_are_left_out_of_its_own_ones() {
    let s = Settings { accent: Some(0x3fa9f5), select: Some(0xff4d6d), ..Default::default() };
    for id in [palette::NOIR_ID, palette::LIGHT_ID, "mine"] {
        let mine = custom("mine", Mode::Dark, Palette { select: Some(Rgb::hex(0x00ff00)), ..palette::NOIR });
        let st = state(Settings { choice: id.into(), ..s.clone() }, OsAppearance::default(), vec![mine]);
        assert_eq!(st.theme().select, Some(Rgb::hex(0xff4d6d)));
        assert_eq!(st.exported().palette.select, Some(Rgb::hex(0xff4d6d)));
        let own = st.plain();
        assert_eq!(own.select, (id == "mine").then(|| Rgb::hex(0x00ff00)));
        assert_ne!(own.accent, st.theme().accent);
    }
}
