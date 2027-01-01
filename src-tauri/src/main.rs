#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod mpv;
mod stage;
mod window;

use mpv::{Event, Mpv};
use pmm_common::settings::Settings;
use serde::Serialize;
use serde_json::{json, Value};
use stage::Stage;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock,
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use tauri::{window::Color, AppHandle, DragDropEvent, Emitter, Manager, State, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_dialog::DialogExt;

/// The engine starts while the window is being made, so that neither waits for the other.
struct Engine {
    starting: Mutex<Option<JoinHandle<Option<Mpv>>>>,
    started: OnceLock<Option<Mpv>>,
}

impl Engine {
    fn start(dll: PathBuf, remembered: Vec<(&'static str, String)>) -> Self {
        Self { starting: Mutex::new(Some(thread::spawn(move || Mpv::start(&dll, &remembered)))), started: OnceLock::new() }
    }

    /// None when the engine's file is missing or broken.
    fn get(&self) -> Option<&Mpv> {
        self.started.get_or_init(|| self.starting.lock().unwrap().take().and_then(|t| t.join().ok()).flatten()).as_ref()
    }
}

struct Shared {
    engine: Arc<Engine>,
    stage: Option<Stage>,
    settings: Settings,
    /// The last file could not be played. Kept for a page that was not listening yet.
    failed: AtomicBool,
    full: AtomicBool,
}

#[derive(Clone, Serialize)]
struct Change<'a> {
    name: &'a str,
    value: Value,
}

fn tell(app: &AppHandle, name: &str, value: Value) {
    let _ = app.emit("player", Change { name, value });
}

fn title(app: &AppHandle, text: &str) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_title(text);
    }
}

fn play(shared: &Shared, mpv: &Mpv, file: &Path) {
    shared.failed.store(false, Ordering::Release);
    // The file before may have ended, which leaves the engine paused.
    mpv.set("pause", "no");
    mpv.command(&["loadfile", &file.to_string_lossy()]);
}

/// Says which file is playing, and whether it has a picture. A song without a cover has none.
fn announce(app: &AppHandle, mpv: &Mpv) {
    let name = mpv.get("filename").unwrap_or_default();
    title(app, &format!("{name} - MMViewer"));
    tell(app, "video", json!(mpv.get("vid").is_some_and(|track| track != "no")));
    tell(app, "file", json!(name));
}

// The setup offers MMViewer for the same files: keep `installer.nsh` in step with these.
const VIDEO: &[&str] = &[
    "mp4", "mkv", "webm", "avi", "mov", "wmv", "flv", "m4v", "mpg", "mpeg", "ts", "m2ts", "mts", "3gp", "ogv", "vob", "divx", "asf", "rm",
    "rmvb", "f4v",
];
const AUDIO: &[&str] = &["mp3", "m4a", "aac", "flac", "wav", "ogg", "opus", "wma", "mka", "aiff", "ape", "ac3", "dts", "amr"];

/// The page is there and listening. It is told everything from the start, also what happened before.
#[tauri::command(async)]
fn ready(app: AppHandle, shared: State<Shared>) {
    let Some(mpv) = shared.engine.get() else { return tell(&app, "broken", Value::Null) };
    mpv.watch(&["time-pos", "duration", "volume", "speed"], &["pause", "mute", "eof-reached"]);
    if shared.failed.load(Ordering::Acquire) {
        tell(&app, "failed", Value::Null);
    } else if mpv.get("idle-active").as_deref() == Some("no") {
        announce(&app, mpv);
    }
}

/// `names` are what the file window calls its four choices, in the page's language.
#[tauri::command(async)]
fn open(names: [String; 4], window: WebviewWindow, shared: State<Shared>) {
    let Some(mpv) = shared.engine.get() else { return };
    let both: Vec<&str> = VIDEO.iter().chain(AUDIO).copied().collect();
    let [all_media, video, audio, all_files] = &names;
    let picked = window
        .app_handle()
        .dialog()
        .file()
        .set_parent(&window)
        .add_filter(all_media, &both)
        .add_filter(video, VIDEO)
        .add_filter(audio, AUDIO)
        .add_filter(all_files, &["*"])
        .blocking_pick_file();
    if let Some(file) = picked.and_then(|p| p.into_path().ok()) {
        play(&shared, mpv, &file);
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

/// Forward or back by so many seconds, from where the file is now.
#[tauri::command(async)]
fn jump(by: f64, shared: State<Shared>) {
    if let Some(mpv) = shared.engine.get() {
        mpv.command(&["seek", &format!("{by:.3}"), "relative+exact"]);
    }
}

/// One picture forward or back. The file stays paused there.
#[tauri::command(async)]
fn step(forward: bool, shared: State<Shared>) {
    if let Some(mpv) = shared.engine.get() {
        mpv.command(&[if forward { "frame-step" } else { "frame-back-step" }]);
    }
}

/// 1 is the normal speed. The sound keeps its pitch.
#[tauri::command(async)]
fn speed(to: f64, shared: State<Shared>) {
    if let Some(mpv) = shared.engine.get() {
        mpv.set("speed", &format!("{:.2}", to.clamp(0.25, 4.0)));
    }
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
fn fullscreen(on: bool, window: WebviewWindow, shared: State<Shared>) {
    shared.full.store(on, Ordering::Release);
    let _ = window.set_fullscreen(on);
}

/// Where the page left room for the video, in screen dots.
#[tauri::command]
fn stage(x: i32, y: i32, width: i32, height: i32, shared: State<Shared>) {
    if let Some(stage) = &shared.stage {
        stage.place(x, y, width, height);
    }
}

/// What the page may keep in the settings file.
const CHOICES: [&str; 2] = ["language", "theme"];

#[tauri::command]
fn settings(app: AppHandle, shared: State<Shared>) -> HashMap<&'static str, String> {
    let mut all: HashMap<_, _> = CHOICES.iter().filter_map(|key| Some((*key, shared.settings.get(key)?))).collect();
    all.insert("version", app.package_info().version.to_string());
    all
}

#[tauri::command]
fn set_setting(key: String, value: String, window: WebviewWindow, shared: State<Shared>) -> bool {
    if !CHOICES.contains(&key.as_str()) {
        return false;
    }
    if key == "theme" {
        let _ = window.set_theme(window::theme(Some(&value)));
    }
    shared.settings.set(&key, &value).is_ok()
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
        // The time changes with every picture. While playing, the page hears of it ten times a second.
        // While paused it hears of every change, or a step of one picture would not show.
        let mut shown = f64::NAN;
        let mut paused = false;
        loop {
            match mpv.wait() {
                // Only closing the window closes the engine.
                Event::Closed => return app.exit(0),
                Event::Loaded => announce(&app, mpv),
                Event::Failed => {
                    app.state::<Shared>().failed.store(true, Ordering::Release);
                    title(&app, "MMViewer");
                    tell(&app, "failed", Value::Null);
                }
                Event::Changed(name, value) => {
                    if name == "time-pos" {
                        let now = value.as_f64().unwrap_or(f64::NAN);
                        if !paused && (now - shown).abs() < 0.1 {
                            continue;
                        }
                        shown = now;
                    } else if name == "pause" {
                        paused = value == json!(true);
                        // Where it stopped, exactly. A step of one picture plays for a moment and pauses again.
                        if let Some(now) = mpv.get("time-pos").and_then(|t| t.parse::<f64>().ok()).filter(|_| paused) {
                            shown = now;
                            tell(&app, "time-pos", json!(now));
                        }
                    }
                    tell(&app, &name, value);
                }
                Event::Other => {}
            }
        }
    });
}

/// The file a program was started with: the first word after its own name.
fn file_in(words: &[String], folder: &Path) -> Option<PathBuf> {
    words.get(1).map(|word| folder.join(word)).filter(|file| file.is_file())
}

/// A second MMViewer was started. Its file plays in this one, which comes to the front.
fn started_again(app: &AppHandle, words: Vec<String>, folder: String) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    let (Some(file), Some(shared)) = (file_in(&words, Path::new(&folder)), app.try_state::<Shared>()) else { return };
    if let Some(mpv) = shared.engine.get() {
        play(&shared, mpv, &file);
    }
}

/// Keeps what the next start begins with, then closes the engine. The app ends when the engine has closed.
fn close(window: &tauri::Window, api: &tauri::CloseRequestApi) {
    let shared = window.state::<Shared>();
    // Asked only once, also when Windows says it twice.
    static CLOSING: AtomicBool = AtomicBool::new(false);
    let first = !CLOSING.swap(true, Ordering::AcqRel);
    if first && !shared.full.load(Ordering::Acquire) {
        if let Some(place) = window::place(window) {
            let _ = shared.settings.set("window", &place);
        }
    }
    let engine = shared.engine.clone();
    let Some(mpv) = engine.get() else { return };
    // The engine closes its picture and sound first. The window is gone at once.
    api.prevent_close();
    if !first {
        return;
    }
    for name in ["volume", "mute"] {
        if let Some(value) = mpv.get(name) {
            let _ = shared.settings.set(name, &value);
        }
    }
    let _ = window.hide();
    thread::spawn(move || engine.get().map(|mpv| mpv.command(&["quit"])));
    thread::spawn(|| {
        thread::sleep(Duration::from_secs(3));
        std::process::exit(0);
    });
}

fn main() {
    #[cfg(debug_assertions)]
    let app = tauri::Builder::default().invoke_handler(tauri::generate_handler![
        ready, open, toggle_play, seek, jump, step, speed, volume, toggle_mute, fullscreen, stage, settings, set_setting, probe
    ]);
    #[cfg(not(debug_assertions))]
    let app = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![ready, open, toggle_play, seek, jump, step, speed, volume, toggle_mute, fullscreen, stage, settings, set_setting]);
    app
        // First, so that a second MMViewer ends before it starts anything else.
        .plugin(tauri_plugin_single_instance::init(started_again))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // A copy made for testing keeps its settings apart from the installed app's.
            let settings = Settings::new(if app.config().identifier.ends_with(".test") { "MMViewer-Test" } else { "MMViewer" });
            let volume = settings.get("volume").and_then(|v| v.parse::<f64>().ok()).filter(|v| (0.0..=100.0).contains(v));
            let mute = settings.get("mute").filter(|m| m == "yes");
            let remembered = volume.map(|v| ("volume", v.to_string())).into_iter().chain(mute.map(|m| ("mute", m))).collect();
            let folder = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.to_path_buf())).unwrap_or_default();
            let engine = Arc::new(Engine::start(folder.join("libmpv-2.dll"), remembered));

            // The page is see-through where the video goes. Shown once it is in its place, so that it does not jump.
            let window = WebviewWindowBuilder::from_config(app.handle(), &app.config().app.windows[0])?
                .background_color(Color(0, 0, 0, 0))
                // The keys belong to MMViewer: no reloading, printing or searching as in a browser.
                .browser_accelerator_keys(false)
                .theme(window::theme(settings.get("theme").as_deref()))
                .visible(false)
                .build()?;
            if let Some(place) = settings.get("window") {
                window::set_place(window.hwnd()?.0, &place);
            }
            window.show()?;

            let stage = Stage::new(window.hwnd()?.0);
            if let (Some(stage), Some(mpv)) = (&stage, engine.get()) {
                mpv.set("wid", &stage.id());
            }
            app.manage(Shared { engine: engine.clone(), stage, settings, failed: AtomicBool::new(false), full: AtomicBool::new(false) });
            listen(app.handle().clone(), engine.clone());
            // The file starts loading before the page is there.
            let words: Vec<String> = std::env::args().collect();
            if let (Some(file), Some(mpv)) = (file_in(&words, &std::env::current_dir().unwrap_or_default()), engine.get()) {
                play(&app.state::<Shared>(), mpv, &file);
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => close(window, api),
            WindowEvent::DragDrop(DragDropEvent::Enter { .. }) => tell(window.app_handle(), "dropping", json!(true)),
            WindowEvent::DragDrop(DragDropEvent::Leave) => tell(window.app_handle(), "dropping", json!(false)),
            // Only the first file for now.
            WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) => {
                tell(window.app_handle(), "dropping", json!(false));
                let shared = window.state::<Shared>();
                if let (Some(file), Some(mpv)) = (paths.iter().find(|file| file.is_file()), shared.engine.get()) {
                    play(&shared, mpv, file);
                }
            }
            _ => {}
        })
        .run(tauri::generate_context!())
        .expect("MMViewer could not start");
}
