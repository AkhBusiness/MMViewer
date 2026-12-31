#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod mpv;
mod stage;

use mpv::{Event, Mpv};
use serde::Serialize;
use serde_json::{json, Value};
use stage::Stage;
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock,
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use tauri::{window::Color, AppHandle, Emitter, Manager, State, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_dialog::DialogExt;

/// The engine starts while the window is being made, so that neither waits for the other.
struct Engine {
    starting: Mutex<Option<JoinHandle<Option<Mpv>>>>,
    started: OnceLock<Option<Mpv>>,
}

impl Engine {
    fn start(dll: PathBuf) -> Self {
        Self { starting: Mutex::new(Some(thread::spawn(move || Mpv::start(&dll)))), started: OnceLock::new() }
    }

    /// None when the engine's file is missing or broken.
    fn get(&self) -> Option<&Mpv> {
        self.started.get_or_init(|| self.starting.lock().unwrap().take().and_then(|t| t.join().ok()).flatten()).as_ref()
    }
}

struct Shared {
    engine: Arc<Engine>,
    stage: Option<Stage>,
    /// The file MMViewer was started with, until the page is there to show it.
    first: Mutex<Option<PathBuf>>,
}

#[derive(Clone, Serialize)]
struct Change<'a> {
    name: &'a str,
    value: Value,
}

fn tell(app: &AppHandle, name: &str, value: Value) {
    let _ = app.emit("player", Change { name, value });
}

fn play(mpv: &Mpv, file: &Path) {
    // The file before may have ended, which leaves the engine paused.
    mpv.set("pause", "no");
    mpv.command(&["loadfile", &file.to_string_lossy()]);
}

const VIDEO: &[&str] = &[
    "mp4", "mkv", "webm", "avi", "mov", "wmv", "flv", "m4v", "mpg", "mpeg", "ts", "m2ts", "mts", "3gp", "ogv", "vob", "divx", "asf", "rm",
    "rmvb", "f4v",
];

/// The page is there and listening. It is told everything from the start.
#[tauri::command(async)]
fn ready(app: AppHandle, shared: State<Shared>) {
    let Some(mpv) = shared.engine.get() else { return tell(&app, "broken", Value::Null) };
    mpv.watch(&["time-pos", "duration", "volume"], &["pause", "mute", "eof-reached"]);
    if let Some(file) = shared.first.lock().unwrap().take() {
        play(mpv, &file);
    }
}

#[tauri::command(async)]
fn open(window: WebviewWindow, shared: State<Shared>) {
    let Some(mpv) = shared.engine.get() else { return };
    let picked = window.app_handle().dialog().file().set_parent(&window).add_filter("Video", VIDEO).add_filter("All files", &["*"]).blocking_pick_file();
    if let Some(file) = picked.and_then(|p| p.into_path().ok()) {
        play(mpv, &file);
    }
}

#[tauri::command(async)]
fn toggle_play(shared: State<Shared>) {
    let Some(mpv) = shared.engine.get() else { return };
    if mpv.get("eof-reached").as_deref() == Some("yes") {
        mpv.command(&["seek", "0", "absolute"]);
        mpv.set("pause", "no");
    } else {
        mpv.command(&["cycle", "pause"]);
    }
}

/// `exact` is slower, so it is for where the user lets go. While dragging, the nearest full picture is shown.
#[tauri::command(async)]
fn seek(to: f64, exact: bool, shared: State<Shared>) {
    let Some(mpv) = shared.engine.get() else { return };
    mpv.command(&["seek", &format!("{:.3}", to.max(0.0)), if exact { "absolute+exact" } else { "absolute+keyframes" }]);
}

#[tauri::command(async)]
fn volume(level: f64, shared: State<Shared>) {
    let Some(mpv) = shared.engine.get() else { return };
    mpv.set("volume", &format!("{:.0}", level.clamp(0.0, 100.0)));
    if level > 0.0 {
        mpv.set("mute", "no");
    }
}

#[tauri::command(async)]
fn toggle_mute(shared: State<Shared>) {
    if let Some(mpv) = shared.engine.get() {
        mpv.command(&["cycle", "mute"]);
    }
}

#[tauri::command]
fn fullscreen(on: bool, window: WebviewWindow) {
    let _ = window.set_fullscreen(on);
}

/// Where the page left room for the video, in screen dots.
#[tauri::command]
fn stage(x: i32, y: i32, width: i32, height: i32, shared: State<Shared>) {
    if let Some(stage) = &shared.stage {
        stage.place(x, y, width, height);
    }
}

/// Only in test builds: reads a value straight from the engine.
#[cfg(debug_assertions)]
#[tauri::command(async)]
fn probe(name: String, shared: State<Shared>) -> Option<String> {
    shared.engine.get()?.get(&name)
}

/// Passes on what the engine says, for as long as it runs.
fn listen(app: AppHandle, engine: Arc<Engine>) {
    thread::spawn(move || {
        let Some(mpv) = engine.get() else { return };
        let title = |text: &str| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_title(text);
            }
        };
        // The time changes with every picture. The page hears of it ten times a second.
        let mut shown = f64::NAN;
        loop {
            match mpv.wait() {
                // Only closing the window closes the engine.
                Event::Closed => return app.exit(0),
                Event::Loaded => {
                    let name = mpv.get("filename").unwrap_or_default();
                    title(&format!("{name} - MMViewer"));
                    tell(&app, "file", json!(name));
                }
                Event::Failed => {
                    title("MMViewer");
                    tell(&app, "failed", Value::Null);
                }
                Event::Changed(name, value) => {
                    if name == "time-pos" {
                        let now = value.as_f64().unwrap_or(f64::NAN);
                        if (now - shown).abs() < 0.1 {
                            continue;
                        }
                        shown = now;
                    }
                    tell(&app, &name, value);
                }
                Event::Other => {}
            }
        }
    });
}

fn main() {
    let folder = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.to_path_buf())).unwrap_or_default();
    let engine = Arc::new(Engine::start(folder.join("libmpv-2.dll")));
    let first = std::env::args_os().nth(1).map(PathBuf::from).filter(|file| file.is_file());
    #[cfg(debug_assertions)]
    let app = tauri::Builder::default().invoke_handler(tauri::generate_handler![ready, open, toggle_play, seek, volume, toggle_mute, fullscreen, stage, probe]);
    #[cfg(not(debug_assertions))]
    let app = tauri::Builder::default().invoke_handler(tauri::generate_handler![ready, open, toggle_play, seek, volume, toggle_mute, fullscreen, stage]);
    app
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            // The page is see-through where the video goes. The window behind it is black.
            let window = WebviewWindowBuilder::from_config(app.handle(), &app.config().app.windows[0])?.background_color(Color(0, 0, 0, 0)).build()?;
            let stage = Stage::new(window.hwnd()?.0);
            if let (Some(stage), Some(mpv)) = (&stage, engine.get()) {
                mpv.set("wid", &stage.id());
            }
            listen(app.handle().clone(), engine.clone());
            app.manage(Shared { engine, stage, first: Mutex::new(first) });
            Ok(())
        })
        .on_window_event(|window, event| {
            let WindowEvent::CloseRequested { api, .. } = event else { return };
            let engine = window.state::<Shared>().engine.clone();
            if engine.get().is_none() {
                return;
            }
            // The engine closes its picture and sound first, then the app ends. The window is gone at once.
            api.prevent_close();
            // Asked only once, also when Windows says it twice.
            static CLOSING: AtomicBool = AtomicBool::new(false);
            if CLOSING.swap(true, Ordering::AcqRel) {
                return;
            }
            let _ = window.hide();
            thread::spawn(move || engine.get().map(|mpv| mpv.command(&["quit"])));
            thread::spawn(|| {
                thread::sleep(Duration::from_secs(3));
                std::process::exit(0);
            });
        })
        .run(tauri::generate_context!())
        .expect("MMViewer could not start");
}
