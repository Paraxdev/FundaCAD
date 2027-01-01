//! FundaCAD 2, the native app (docs/dev/NATIVE-DIRECTION.md).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "android")]
mod android;
#[cfg(any(test, target_os = "android"))]
mod android_folders;
// Linked for the calls it takes over.
#[cfg(target_os = "android")]
use fundacad_android_keys as _;
mod assets;
mod commands;
mod diag;
mod display_fallback;
mod document;
mod edgedrag;
mod engine;
mod files;
mod freeform;
mod guide;
mod home;
mod i18n;
mod inspect;
mod inspector;
mod instance;
#[cfg(target_os = "ios")]
mod ios;
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
mod ios_folders;
mod items;
#[cfg(test)]
mod kept_instance_tests;
mod live;
mod motion;
#[cfg(feature = "portable")]
mod multicall;
#[cfg(feature = "one-process")]
mod one_process;
mod overlay;
mod plastic;
mod plugins;
mod prefs;
mod recovery;
mod refimage;
mod ribbon;
mod safe_mode;
mod selection;
mod settings;
mod shell;
#[cfg(feature = "shot")]
mod shot;
mod sketch;
mod theme;
mod timeline;
mod tools;
mod ui;
mod viewport;
mod workbench;

use gpui::*;
#[cfg(target_os = "android")]
use gpui_android as phone;
#[cfg(target_os = "ios")]
use gpui_ios as phone;

/// The Flatpak app id, and the Wayland app id and X11 class the .desktop files match.
pub const APP_ID: &str = "dev.fundacad.Experimental";

#[cfg_attr(target_os = "android", allow(dead_code, reason = "the library starts in android_main"))]
fn main() -> std::process::ExitCode {
    #[cfg(target_os = "ios")]
    ios::prepare();
    #[cfg(feature = "portable")]
    if let Some(code) = multicall::dispatch() {
        return code;
    }
    if let Some(code) = files::thumbnail::dispatch() {
        return code;
    }
    if let Some(code) = viewport::trace::trial::dispatch() {
        return code;
    }
    #[cfg(not(feature = "shot"))]
    if std::env::var_os("FUNDA_SHOT").is_some() {
        eprintln!("FUNDA_SHOT needs a build with --features shot");
        return std::process::ExitCode::from(2);
    }
    app();
    std::process::ExitCode::SUCCESS
}

fn app() {
    // An app started by an update waits for the one it replaces, which still holds the single instance.
    diag::update_install::wait_for_previous();
    // Before the safe mode marker, which a launch that hands its files on would leave as a failed start.
    let server = match instance::claim_launch() {
        instance::Claim::Forwarded => return,
        instance::Claim::Primary(server) => Some(server),
        instance::Claim::Alone => None,
    };
    diag::start();
    safe_mode::start();
    #[cfg(all(windows, not(test)))]
    diag::file_types::check_in_background();
    // Safe mode keeps to itself, so its Restart normally and later launches start a normal app of their own.
    let server = server.filter(|_| safe_mode::active().is_none()).map(|s| s.serve(instance::WAITS.ack));
    let (packages, paths) = files::drop::split_packages(files::startup_paths(std::env::args_os().collect()));
    plugins::manager::open_at_start(packages);

    // macOS hands Finder's documents to a running app as URLs, not on the command line.
    let (opened_tx, opened_rx) = async_channel::unbounded::<Vec<std::path::PathBuf>>();
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let application = Application::with_platform(phone::current_platform(false));
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let application = gpui_kit::application();
    let application = application.with_assets(assets::Assets);
    application.on_open_urls(move |urls| {
        let _ = opened_tx.try_send(urls.iter().filter_map(|u| files::drop::file_url_path(u)).collect());
    });
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let no_window = std::rc::Rc::<std::cell::Cell<Option<String>>>::default();
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let failed = no_window.clone();
    let display = display_fallback::Watch::default();
    let watch = display.clone();
    application.run(move |cx| {
        gpui_kit::init(cx);
        watch.start(cx);
        ui::reach::init(cx);
        // FC1 draws grayscale text in WebView2, ClearType subpixel text leaves red and blue fringes on the dark UI.
        cx.set_text_rendering_mode(TextRenderingMode::Grayscale);
        settings::init(cx);
        i18n::init(cx);
        let doc = document::Document::named(files::shown_name(paths.first().map(std::path::PathBuf::as_path)));
        let title: SharedString = files::window_title(&doc.name, false).into();
        prefs::move_retired_theme();
        let mut settings = prefs::theme_settings();
        // FUNDA_THEME=<palette id> overrides the stored theme, for the light capture.
        if let Ok(id) = std::env::var("FUNDA_THEME") {
            settings.choice = id;
        }
        theme::init(settings, theme::custom::load(), cx);
        theme::kit::bind(cx);
        overlay::init(cx);
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            let used = files::recent::list(cx).into_iter().map(|r| r.path).collect();
            #[cfg(target_os = "android")]
            let lasting = std::env::var_os("HOME").map(Into::into);
            #[cfg(target_os = "ios")]
            let lasting = ios::lasting_folder();
            files::originals::install(&lasting.unwrap_or_else(std::path::PathBuf::new), used, cx);
        }
        prefs::install(cx);
        prefs::rotation::apply();
        commands::bind(cx);
        if cfg!(target_os = "macos") {
            shell::mac_menu::install(cx);
        }
        diag::init(cx);
        home::init(cx, home::welcome::shows_at_launch(!paths.is_empty(), home::welcome::on_startup()));
        files::set_startup(cx, paths);
        live::install(cx);
        guide::install(cx);
        cx.bind_keys([KeyBinding::new(
            crate::primary!("alt-p"),
            shell::OpenParameters,
            Some(commands::workspace_predicate()),
        )]);
        let start_size = size(px(1440.), px(900.));
        #[cfg(feature = "shot")]
        let start_size = shot::window_size().unwrap_or(start_size);
        let min_size = Some(size(px(ui::compact::DESKTOP.0), px(ui::compact::DESKTOP.1)));
        #[cfg(feature = "shot")]
        let min_size = min_size.filter(|_| shot::window_size().is_none());
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, start_size, cx))),
            // Below this the left and right float clusters overlap.
            window_min_size: min_size,
            titlebar: Some(TitlebarOptions { title: Some(title.clone()), ..Default::default() }),
            app_id: Some(APP_ID.into()),
            icon: window_icon(),
            #[cfg(feature = "shot")]
            focus: !shot::active(),
            ..Default::default()
        };
        #[cfg(feature = "shot")]
        if let Some(page) = ui::gallery::page() {
            let (window, _) =
                gpui_kit::open_window(options, cx, move |_, cx| cx.new(|_| ui::gallery::Gallery { page }))
                    .expect("open the kit gallery");
            return shot::arm(window, cx);
        }
        let first = watch.clone();
        let opened = gpui_kit::open_window(options, cx, move |window, cx| {
            prefs::apply_size(window, cx);
            window.on_next_frame(|_, cx| safe_mode::mounted(cx));
            window.on_next_frame(move |_, _| first.drawn());
            let viewport = cx.new(|_| viewport::Viewport::new());
            cx.new(|cx| shell::Shell::new(viewport, doc, window, cx))
        });
        let (main_window, _) = match opened {
            Ok(window) => window,
            Err(error) => {
                log::error!("open the main window: {error:#}");
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                {
                    watch.no_window();
                    failed.set(Some(format!("{error:#}")));
                    cx.quit();
                }
                #[cfg(target_os = "android")]
                if !gpui_android::show_startup_error(&i18n::t("android.startupError"), &i18n::t("common.close")) {
                    cx.quit();
                }
                return;
            }
        };
        diag::updater::set_home(main_window.into(), cx);
        cx.spawn(async move |cx| {
            while let Ok(paths) = opened_rx.recv().await {
                let _ = main_window.update(cx, |_, window, cx| files::drop::open_paths(paths, window, cx));
            }
        })
        .detach();
        if let Some(requests) = server {
            cx.spawn(async move |cx| {
                while let Ok(request) = requests.recv().await {
                    let _ = main_window.update(cx, |_, window, cx| {
                        let Some(paths) = request.take() else { return };
                        instance::to_front(window);
                        files::drop::open_paths(paths, window, cx);
                    });
                }
            })
            .detach();
        }
        #[cfg(feature = "shot")]
        shot::arm(main_window, cx);
    });
    // Only now, as GPUI panics when a dialog runs its message loop inside the closure above.
    display.settle();
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if let Some(error) = no_window.take() {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("FundaCAD")
            .set_description(i18n::t_with("startup.noWindow", &[("error", error.into())]))
            .show();
    }
}

/// X11 takes the window icon from the window, Windows from the exe's icon resource and Wayland and macOS from the
/// installed app.
fn window_icon() -> Option<std::sync::Arc<image::RgbaImage>> {
    if !cfg!(any(target_os = "linux", target_os = "freebsd")) {
        return None;
    }
    let png = include_bytes!("../assets/brand/icons/fundacad-64.png");
    image::load_from_memory_with_format(png, image::ImageFormat::Png).ok().map(|i| std::sync::Arc::new(i.into_rgba8()))
}
