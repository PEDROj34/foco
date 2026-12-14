#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod blocker;
mod model;
mod pomodoro;
mod quickadd;
mod stats;
mod store;
mod ui;

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{AppContext, Bounds, TaskExt, TitlebarOptions, WindowBounds, WindowOptions, px, size};

fn main() {
    // Na versão final, se a opção estiver ligada, reabre-se como administrador.
    // Se cancelares o UAC, abre na mesma, só sem bloqueio de sites.
    #[cfg(not(debug_assertions))]
    {
        let already_tried = std::env::args().any(|a| a == blocker::NO_ELEVATE_ARG);
        if !already_tried
            && !blocker::can_edit_hosts()
            && store::load().settings.always_admin
            && blocker::relaunch_as_admin()
        {
            return;
        }
    }

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);

            let bounds = Bounds::centered(None, size(px(1120.), px(760.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions { title: Some("Foco".into()), ..Default::default() }),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| ui::FocoApp::new(window, cx)))
                .detach_and_log_err(cx);
            cx.activate(true);
        });
}
