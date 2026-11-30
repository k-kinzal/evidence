mod dialogs;
mod graph;
mod input;
mod inspector;
mod menus;
mod model;
mod screens;
mod theme;
mod workbench;

use std::path::PathBuf;
use std::process::ExitCode;

use gpui::{
    AppContext, Application, Bounds, KeyBinding, TitlebarOptions, WindowBounds, WindowOptions, px,
    size,
};

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let first = args.next();
    if first
        .as_deref()
        .is_some_and(|arg| arg == "--help" || arg == "-h")
    {
        println!("Usage: evidence-gui [PROJECT_DIRECTORY]");
        return ExitCode::SUCCESS;
    }
    if args.next().is_some() {
        eprintln!("Usage: evidence-gui [PROJECT_DIRECTORY]");
        return ExitCode::FAILURE;
    }
    let explicit = first.is_some();
    let path = first
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok());
    Application::new().run(move |cx| {
        input::bind_keys(cx);
        workbench::bind_keys(cx);
        let modifier = if cfg!(target_os = "macos") {
            "cmd"
        } else {
            "ctrl"
        };
        cx.bind_keys([KeyBinding::new(
            &format!("{modifier}-q"),
            workbench::Quit,
            None,
        )]);
        cx.on_action(|_: &workbench::Quit, cx| cx.quit());
        menus::install(cx);
        let bounds = Bounds::centered(None, size(px(1360.), px(844.)), cx);
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Evidence Workbench".into()),
                    ..Default::default()
                }),
                window_min_size: Some(size(px(980.), px(640.))),
                app_id: Some("org.evidence.workbench".into()),
                ..Default::default()
            },
            move |window, cx| {
                let workbench = cx.new(workbench::Workbench::new);
                workbench.update(cx, |view, cx| {
                    view.focus(window);
                    if let Some(path) = path {
                        view.open(path, !explicit, cx);
                    }
                });
                workbench
            },
        );
        match window {
            Ok(_) => {
                cx.on_window_closed(|cx| {
                    if cx.windows().is_empty() {
                        cx.quit();
                    }
                })
                .detach();
                cx.activate(true);
            }
            Err(error) => {
                eprintln!("{error}");
                cx.quit();
            }
        }
    });
    ExitCode::SUCCESS
}
