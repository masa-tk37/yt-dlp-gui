mod dependency_screen;
mod download_card;
mod main_view;
pub mod model;
mod queue;
mod selectable_text;
mod settings_view;
mod style;
mod theme;

use std::sync::Arc;

use gpui::{
    AnyView, App, AppContext, Bounds, Entity, Global, KeyBinding, Menu, MenuItem, OsAction,
    QuitMode, SystemMenuType, TaskExt, TitlebarOptions, Window, WindowBounds, WindowHandle,
    WindowOptions, actions, point, px, size,
};
use gpui_component::Root;
use gpui_component::input::{Copy, Cut, Paste, Redo, SelectAll, Undo};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use yt_dlp_core::types::DownloadProgress;
use yt_dlp_core::{DownloadService, ytdlp};

use crate::APP_NAME;
use crate::assets::Assets;
use crate::platform;
use main_view::MainView;
use settings_view::SettingsView;

actions!(
    yt_dlp_gui,
    [
        About,
        CloseWindow,
        Hide,
        HideOthers,
        Minimize,
        OpenSettings,
        Quit,
        ShowAll,
        ShowMain,
        Zoom
    ]
);

struct MainWindow(Entity<MainView>);
impl Global for MainWindow {}

struct SettingsWindow(WindowHandle<Root>);
impl Global for SettingsWindow {}

pub fn run() {
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(e) => {
            log::error!("Cannot start the async runtime: {e}");
            std::process::exit(1);
        }
    };
    let _runtime_context = runtime.enter();
    let (events, progress) = unbounded_channel();
    let service = start_service(events);

    let app = gpui_platform::application()
        .with_assets(Assets)
        .with_quit_mode(QuitMode::Explicit);
    app.on_reopen(show_main);
    app.run(move |cx| {
        gpui_component::init(cx);
        theme::sync(cx);
        install_actions(cx);
        install_menus(cx);
        open_first_main_window(service, progress, cx);
        cx.activate(true);
    });
}

fn start_service(
    events: tokio::sync::mpsc::UnboundedSender<DownloadProgress>,
) -> Result<Arc<DownloadService>, String> {
    let data_dir = dirs::home_dir()
        .ok_or("Cannot determine your home folder.")?
        .join(".yt-dlp-gui")
        .join("data");
    DownloadService::new(&data_dir, ytdlp::find_ytdlp(), events)
        .map(Arc::new)
        .map_err(|e| {
            log::error!("Cannot start the download service: {e}");
            e.to_string()
        })
}

fn install_actions(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &About, _| platform::show_about_panel());
    // Both look up open windows, and the window dispatching the action is unreachable until
    // dispatch ends.
    cx.on_action(|_: &OpenSettings, cx| cx.defer(open_settings));
    cx.on_action(|_: &ShowMain, cx| cx.defer(show_main));
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &Minimize, cx| with_active_window(cx, |window| window.minimize_window()));
    cx.on_action(|_: &Zoom, cx| with_active_window(cx, |window| window.zoom_window()));
    cx.on_action(|_: &CloseWindow, cx| with_active_window(cx, Window::remove_window));
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-0", ShowMain, None),
        KeyBinding::new("cmd-w", CloseWindow, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
    ]);
}

fn with_active_window(cx: &mut App, f: impl FnOnce(&mut Window) + 'static) {
    let Some(handle) = cx.active_window() else {
        return;
    };
    cx.defer(move |cx| {
        if let Err(e) = handle.update(cx, |_, window, _| f(window)) {
            log::warn!("Active window went away: {e}");
        }
    });
}

fn install_menus(cx: &mut App) {
    cx.set_menus(vec![
        Menu::new(APP_NAME).items([
            MenuItem::action(format!("About {APP_NAME}"), About),
            MenuItem::separator(),
            MenuItem::action("Settings…", OpenSettings),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action(format!("Hide {APP_NAME}"), Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action(format!("Quit {APP_NAME}"), Quit),
        ]),
        Menu::new("File").items([MenuItem::action("Close Window", CloseWindow)]),
        // os_action routes these through the responder chain, which text fields need.
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", Undo, OsAction::Undo),
            MenuItem::os_action("Redo", Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", Cut, OsAction::Cut),
            MenuItem::os_action("Copy", Copy, OsAction::Copy),
            MenuItem::os_action("Paste", Paste, OsAction::Paste),
            MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
        ]),
        // A closed main window drops out of the system window list, so it needs its own entry.
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action("Zoom", Zoom),
            MenuItem::separator(),
            MenuItem::action(APP_NAME, ShowMain),
        ]),
    ]);
}

fn new_root(view: impl Into<AnyView>, window: &mut Window, cx: &mut App) -> Entity<Root> {
    cx.new(|cx| {
        window
            .observe_window_appearance(|_, cx| theme::sync(cx))
            .detach();
        // Accent changes have no event at all; returning from System Settings refocuses a window.
        cx.observe_window_activation(window, |_, window, cx| {
            if window.is_window_active() {
                theme::sync(cx);
            }
        })
        .detach();
        Root::new(view, window, cx)
    })
}

fn main_window_options(cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(720.), px(640.)),
            cx,
        ))),
        window_min_size: Some(size(px(560.), px(480.))),
        titlebar: Some(TitlebarOptions {
            title: Some(APP_NAME.into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(20.), px(20.))),
        }),
        ..Default::default()
    }
}

fn open_first_main_window(
    service: Result<Arc<DownloadService>, String>,
    progress: UnboundedReceiver<DownloadProgress>,
    cx: &mut App,
) {
    cx.open_window(main_window_options(cx), move |window, cx| {
        let view = cx.new(|cx| MainView::new(service, window, cx));
        cx.set_global(MainWindow(view.clone()));
        forward_progress(view.clone(), progress, cx);
        check_dependencies(view.clone(), cx);
        new_root(view, window, cx)
    })
    .detach_and_log_err(cx);
}

fn forward_progress(
    view: Entity<MainView>,
    mut progress: UnboundedReceiver<DownloadProgress>,
    cx: &mut App,
) {
    cx.spawn(async move |cx| {
        while let Some(event) = progress.recv().await {
            view.update(cx, |view, cx| view.apply_progress(&event, cx));
        }
    })
    .detach();
}

fn check_dependencies(view: Entity<MainView>, cx: &mut App) {
    let Some(service) = view.read(cx).service() else {
        return;
    };
    cx.spawn(async move |cx| {
        let status = cx
            .background_spawn(async move { service.dependency_status() })
            .await;
        view.update(cx, |view, cx| view.set_dependencies(status, cx));
    })
    .detach();
}

fn main_window(cx: &App) -> Option<WindowHandle<Root>> {
    let main_id = cx.try_global::<MainWindow>()?.0.entity_id();
    cx.windows().iter().find_map(|window| {
        let root = window.downcast::<Root>()?;
        root.read(cx)
            .is_ok_and(|root| root.view().entity_id() == main_id)
            .then_some(root)
    })
}

fn show_main(cx: &mut App) {
    if let Some(handle) = main_window(cx) {
        if let Err(e) = handle.update(cx, |_, window, _| window.activate_window()) {
            log::warn!("Cannot bring the main window forward: {e}");
        }
    } else if let Some(view) = cx.try_global::<MainWindow>().map(|m| m.0.clone()) {
        cx.open_window(main_window_options(cx), move |window, cx| {
            new_root(view, window, cx)
        })
        .detach_and_log_err(cx);
    }
    cx.activate(true);
}

fn open_settings(cx: &mut App) {
    if let Some(handle) = cx.try_global::<SettingsWindow>().map(|s| s.0)
        && handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
    {
        return;
    }
    let service = cx
        .try_global::<MainWindow>()
        .and_then(|main| main.0.read(cx).service());
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(520.), px(440.)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("Settings".into()),
            ..Default::default()
        }),
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        let view = cx.new(|cx| SettingsView::new(service, window, cx));
        let flushed = view.clone();
        window.on_window_should_close(cx, move |window, cx| {
            flushed.update(cx, |view, cx| view.flush(window, cx));
            true
        });
        new_root(view, window, cx)
    });
    cx.spawn(async move |cx| match opened.await {
        Ok(handle) => cx.update(|cx| cx.set_global(SettingsWindow(handle))),
        Err(e) => log::error!("Cannot open the Settings window: {e}"),
    })
    .detach();
}
