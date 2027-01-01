#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod mpv;
mod playlist;
mod stage;
mod window;

use mpv::{Event, Mpv};
use playlist::{Playlist, AUDIO, LISTS, VIDEO};
use pmm_common::settings::Settings;
use serde::Serialize;
use serde_json::{json, Value};
use stage::Stage;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicI32, AtomicU8, AtomicUsize, Ordering},
        Arc, Mutex, OnceLock,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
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
    list: Mutex<Playlist>,
    /// The last file could not be played. Kept for a page that was not listening yet.
    failed: AtomicBool,
    /// How many files in a row could not be played, and which way the list was going: a file that
    /// cannot be played is passed over in the same direction.
    failures: AtomicUsize,
    backward: AtomicBool,
    full: AtomicBool,
    /// A test is running: the window stays behind the others and never takes the keyboard.
    behind: bool,
    /// How wide the playlist is in the window, in screen dots. 0 while it is closed.
    list_width: AtomicI32,
    /// Where something is being dragged: 0 nowhere, 1 over the video, 2 over the playlist.
    dragging: AtomicU8,
    /// When a file last came from Windows, and that file if it was opened by itself. Several files
    /// opened together in Windows arrive one by one, a moment apart.
    arrival: Mutex<(Instant, Option<PathBuf>)>,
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

fn show_list(app: &AppHandle, shared: &Shared) {
    tell(app, "list", shared.list.lock().unwrap().state());
}

/// Plays the file at this place of the list.
fn start(app: &AppHandle, shared: &Shared, mpv: &Mpv, index: usize) {
    let file = {
        let mut list = shared.list.lock().unwrap();
        let Some(file) = list.files.get(index).cloned() else { return };
        list.now = Some(index);
        file
    };
    shared.failed.store(false, Ordering::Release);
    // The file before may have ended, which leaves the engine paused.
    mpv.set("pause", "no");
    mpv.command(&["loadfile", &file.to_string_lossy()]);
    show_list(app, shared);
}

/// Nothing is playing any more.
fn stop(app: &AppHandle, mpv: &Mpv) {
    mpv.command(&["stop"]);
    title(app, "MMViewer");
    tell(app, "file", Value::Null);
}

/// The file after or before the one playing. False when there is none.
fn step(app: &AppHandle, shared: &Shared, mpv: &Mpv, forward: bool) -> bool {
    shared.backward.store(!forward, Ordering::Release);
    let beside = shared.list.lock().unwrap().beside(forward);
    if let Some(index) = beside {
        start(app, shared, mpv, index);
    }
    beside.is_some()
}

/// Files, folders and playlists that were opened or dropped. They replace the list and start playing,
/// or are added to its end.
fn load(app: &AppHandle, shared: &Shared, chosen: &[PathBuf], add: bool) {
    let Some(mpv) = shared.engine.get() else { return };
    let (files, first) = playlist::gather(chosen, !add);
    if files.is_empty() {
        return;
    }
    let begin = {
        let mut list = shared.list.lock().unwrap();
        if add && !list.files.is_empty() {
            let count = list.files.len();
            list.add(files);
            // Only when nothing is playing does the first new file start.
            list.now.is_none().then_some(count)
        } else {
            list.replace(files, first);
            Some(first)
        }
    };
    shared.failures.store(0, Ordering::Release);
    shared.backward.store(false, Ordering::Release);
    match begin {
        Some(index) => start(app, shared, mpv, index),
        None => show_list(app, shared),
    }
}

/// Says which file is playing, and whether it has a picture. A song without a cover has none.
fn announce(app: &AppHandle, mpv: &Mpv) {
    let name = mpv.get("filename").unwrap_or_default();
    title(app, &format!("{name} - MMViewer"));
    tell(app, "video", json!(mpv.get("vid").is_some_and(|track| track != "no")));
    tell(app, "file", json!(name));
}

/// The page is there and listening. It is told everything from the start, also what happened before.
#[tauri::command(async)]
fn ready(app: AppHandle, shared: State<Shared>) {
    let Some(mpv) = shared.engine.get() else { return tell(&app, "broken", Value::Null) };
    mpv.watch(&["time-pos", "duration", "volume", "speed"], &["pause", "mute", "eof-reached"]);
    show_list(&app, &shared);
    if shared.failed.load(Ordering::Acquire) {
        tell(&app, "failed", Value::Null);
    } else if mpv.get("idle-active").as_deref() == Some("no") {
        announce(&app, mpv);
    }
}

/// `names` are what the file window calls its five choices, in the page's language.
#[tauri::command(async)]
fn open(names: [String; 5], add: bool, window: WebviewWindow, shared: State<Shared>) {
    let media: Vec<&str> = VIDEO.iter().chain(AUDIO).copied().collect();
    let [all_media, video, audio, lists, all_files] = &names;
    let picked = window
        .app_handle()
        .dialog()
        .file()
        .set_parent(&window)
        .add_filter(all_media, &media)
        .add_filter(video, VIDEO)
        .add_filter(audio, AUDIO)
        .add_filter(lists, LISTS)
        .add_filter(all_files, &["*"])
        .blocking_pick_files();
    let files: Vec<PathBuf> = picked.into_iter().flatten().filter_map(|p| p.into_path().ok()).collect();
    load(window.app_handle(), &shared, &files, add);
}

#[tauri::command(async)]
fn open_folder(add: bool, window: WebviewWindow, shared: State<Shared>) {
    let picked = window.app_handle().dialog().file().set_parent(&window).blocking_pick_folder();
    if let Some(folder) = picked.and_then(|p| p.into_path().ok()) {
        load(window.app_handle(), &shared, &[folder], add);
    }
}

/// False when the playlist could not be written. `name` is what the file window calls the file kind.
#[tauri::command(async)]
fn save_list(name: String, window: WebviewWindow, shared: State<Shared>) -> bool {
    let files = shared.list.lock().unwrap().files.clone();
    if files.is_empty() {
        return true;
    }
    let picked = window.app_handle().dialog().file().set_parent(&window).add_filter(name, &["m3u8"]).set_file_name("Playlist.m3u8").blocking_save_file();
    match picked.and_then(|p| p.into_path().ok()) {
        Some(file) => playlist::write_list(&file, &files).is_ok(),
        None => true,
    }
}

#[tauri::command(async)]
fn play_item(index: usize, app: AppHandle, shared: State<Shared>) {
    if let Some(mpv) = shared.engine.get() {
        shared.failures.store(0, Ordering::Release);
        shared.backward.store(false, Ordering::Release);
        start(&app, &shared, mpv, index);
    }
}

#[tauri::command(async)]
fn next(app: AppHandle, shared: State<Shared>) {
    if let Some(mpv) = shared.engine.get() {
        step(&app, &shared, mpv, true);
    }
}

/// Back to the start of this file first. From there, or right after the start, to the file before.
#[tauri::command(async)]
fn previous(app: AppHandle, shared: State<Shared>) {
    let Some(mpv) = shared.engine.get() else { return };
    let far_in = mpv.get("time-pos").and_then(|t| t.parse::<f64>().ok()).is_some_and(|t| t > 3.0);
    if far_in || !step(&app, &shared, mpv, false) {
        mpv.command(&["seek", "0", "absolute"]);
    }
}

#[tauri::command(async)]
fn remove_item(index: usize, app: AppHandle, shared: State<Shared>) {
    let Some(mpv) = shared.engine.get() else { return };
    let (was_playing, count) = {
        let mut list = shared.list.lock().unwrap();
        (list.remove(index), list.files.len())
    };
    // The file that took its place plays on. After the last one there is nothing to play.
    match (was_playing, index < count) {
        (true, true) => start(&app, &shared, mpv, index),
        (true, false) => stop(&app, mpv),
        _ => {}
    }
    show_list(&app, &shared);
}

#[tauri::command(async)]
fn move_item(from: usize, to: usize, app: AppHandle, shared: State<Shared>) {
    shared.list.lock().unwrap().shift(from, to);
    show_list(&app, &shared);
}

#[tauri::command(async)]
fn clear_list(app: AppHandle, shared: State<Shared>) {
    shared.list.lock().unwrap().replace(Vec::new(), 0);
    if let Some(mpv) = shared.engine.get() {
        stop(&app, mpv);
    }
    show_list(&app, &shared);
}

/// "off", "all" (the whole list again) or "one" (the same file again).
#[tauri::command(async)]
fn set_repeat(mode: String, app: AppHandle, shared: State<Shared>) {
    if !["off", "all", "one"].contains(&mode.as_str()) {
        return;
    }
    if let Some(mpv) = shared.engine.get() {
        mpv.set("loop-file", if mode == "one" { "inf" } else { "no" });
    }
    let _ = shared.settings.set("repeat", &mode);
    shared.list.lock().unwrap().repeat = mode;
    show_list(&app, &shared);
}

#[tauri::command(async)]
fn set_shuffle(on: bool, app: AppHandle, shared: State<Shared>) {
    {
        let mut list = shared.list.lock().unwrap();
        list.shuffle = on;
        list.mix();
    }
    let _ = shared.settings.set("shuffle", if on { "on" } else { "off" });
    show_list(&app, &shared);
}

/// How wide the playlist is, so that a drop knows whether it landed on it.
#[tauri::command]
fn list_area(width: i32, shared: State<Shared>) {
    shared.list_width.store(width, Ordering::Release);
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
fn frame(forward: bool, shared: State<Shared>) {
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
const CHOICES: [&str; 3] = ["language", "theme", "list"];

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
        let shared = app.state::<Shared>();
        // The time changes with every picture. While playing, the page hears of it ten times a second.
        // While paused it hears of every change, or a step of one picture would not show.
        let mut shown = f64::NAN;
        let mut paused = false;
        loop {
            match mpv.wait() {
                // Only closing the window closes the engine.
                Event::Closed => return app.exit(0),
                Event::Loaded => {
                    shared.failures.store(0, Ordering::Release);
                    announce(&app, mpv);
                }
                Event::Failed => {
                    // A file that is gone or broken is passed over, as long as the list has others.
                    let failures = shared.failures.fetch_add(1, Ordering::AcqRel) + 1;
                    let count = shared.list.lock().unwrap().files.len();
                    let forward = !shared.backward.load(Ordering::Acquire);
                    if failures >= count || !step(&app, &shared, mpv, forward) {
                        shared.failed.store(true, Ordering::Release);
                        title(&app, "MMViewer");
                        tell(&app, "failed", Value::Null);
                    }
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
                    let ended = name == "eof-reached" && value == json!(true);
                    tell(&app, &name, value);
                    // The next file of the list plays by itself.
                    if ended {
                        step(&app, &shared, mpv, true);
                    }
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

/// A file that Windows opened with MMViewer. Opened by itself it replaces the list. Several opened
/// together arrive one by one within a moment, and become a list of just those.
fn arrived(app: &AppHandle, shared: &Shared, file: PathBuf) {
    let before = {
        let mut arrival = shared.arrival.lock().unwrap();
        let together = arrival.0.elapsed() < Duration::from_millis(1500);
        let first = std::mem::replace(&mut *arrival, (Instant::now(), (!together).then(|| file.clone()))).1;
        together.then_some(first)
    };
    match before {
        None => load(app, shared, &[file], false),
        Some(None) => load(app, shared, &[file], true),
        // The first one brought its whole folder along. Now only the files that were opened stay.
        Some(Some(first)) => {
            shared.list.lock().unwrap().replace(vec![first, file], 0);
            show_list(app, shared);
        }
    }
}

/// A second MMViewer was started. Its file plays in this one, which comes to the front.
fn started_again(app: &AppHandle, words: Vec<String>, folder: String) {
    let Some(shared) = app.try_state::<Shared>() else { return };
    if let Some(window) = app.get_webview_window("main").filter(|_| !shared.behind) {
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    if let Some(file) = file_in(&words, Path::new(&folder)) {
        arrived(app, &shared, file);
    }
}

/// Shows on the page where a drop would land: on the playlist it adds, anywhere else it plays.
fn dragging(window: &tauri::Window, x: Option<f64>) -> bool {
    let shared = window.state::<Shared>();
    let on_list = x.is_some_and(|x| (x as i32) < shared.list_width.load(Ordering::Acquire));
    let area = match (x, on_list) {
        (None, _) => 0,
        (_, false) => 1,
        (_, true) => 2,
    };
    if shared.dragging.swap(area, Ordering::AcqRel) != area {
        tell(window.app_handle(), "dropping", [json!(false), json!("video"), json!("list")][area as usize].clone());
    }
    on_list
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
        ready, open, open_folder, save_list, play_item, next, previous, remove_item, move_item, clear_list, set_repeat, set_shuffle, list_area,
        toggle_play, seek, jump, frame, speed, volume, toggle_mute, fullscreen, stage, settings, set_setting, probe
    ]);
    #[cfg(not(debug_assertions))]
    let app = tauri::Builder::default().invoke_handler(tauri::generate_handler![
        ready, open, open_folder, save_list, play_item, next, previous, remove_item, move_item, clear_list, set_repeat, set_shuffle, list_area,
        toggle_play, seek, jump, frame, speed, volume, toggle_mute, fullscreen, stage, settings, set_setting
    ]);
    app
        // First, so that a second MMViewer ends before it starts anything else.
        .plugin(tauri_plugin_single_instance::init(started_again))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // Tests run while the owner uses the PC, so they ask for a window that stays out of the way.
            let behind = std::env::var_os("MMVIEWER_TEST").is_some_and(|how| how == "behind");
            // A test, and a copy made for testing, keep their settings apart from the installed app's.
            let testing = behind || app.config().identifier.ends_with(".test");
            let settings = Settings::new(if testing { "MMViewer-Test" } else { "MMViewer" });
            let list = Playlist::new(settings.get("repeat"), settings.get("shuffle").is_some_and(|s| s == "on"));
            let volume = settings.get("volume").and_then(|v| v.parse::<f64>().ok()).filter(|v| (0.0..=100.0).contains(v));
            let mute = settings.get("mute").filter(|m| m == "yes");
            let again = (list.repeat == "one").then(|| ("loop-file", "inf".to_owned()));
            let remembered = volume.map(|v| ("volume", v.to_string())).into_iter().chain(mute.map(|m| ("mute", m))).chain(again).collect();
            let folder = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.to_path_buf())).unwrap_or_default();
            let engine = Arc::new(Engine::start(folder.join("libmpv-2.dll"), remembered));

            // The page is see-through where the video goes. Shown once it is in its place, so that it does not jump.
            let window = WebviewWindowBuilder::from_config(app.handle(), &app.config().app.windows[0])?
                .background_color(Color(0, 0, 0, 0))
                // The keys belong to MMViewer: no reloading, printing or searching as in a browser.
                .browser_accelerator_keys(false)
                .theme(window::theme(settings.get("theme").as_deref()))
                .visible(false)
                .focused(!behind)
                .build()?;
            if let Some(place) = settings.get("window") {
                window::set_place(window.hwnd()?.0, &place, !behind);
            }
            if behind {
                window::show_behind(window.hwnd()?.0);
            } else {
                window.show()?;
            }

            let stage = Stage::new(window.hwnd()?.0);
            if let (Some(stage), Some(mpv)) = (&stage, engine.get()) {
                mpv.set("wid", &stage.id());
            }
            app.manage(Shared {
                engine: engine.clone(),
                stage,
                settings,
                list: Mutex::new(list),
                failed: AtomicBool::new(false),
                failures: AtomicUsize::new(0),
                backward: AtomicBool::new(false),
                full: AtomicBool::new(false),
                behind,
                list_width: AtomicI32::new(0),
                dragging: AtomicU8::new(0),
                arrival: Mutex::new((Instant::now() - Duration::from_secs(60), None)),
            });
            listen(app.handle().clone(), engine);
            // The file starts loading before the page is there.
            let words: Vec<String> = std::env::args().collect();
            if let Some(file) = file_in(&words, &std::env::current_dir().unwrap_or_default()) {
                arrived(app.handle(), &app.state::<Shared>(), file);
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => close(window, api),
            WindowEvent::DragDrop(DragDropEvent::Enter { position, .. } | DragDropEvent::Over { position }) => {
                dragging(window, Some(position.x));
            }
            WindowEvent::DragDrop(DragDropEvent::Leave) => {
                dragging(window, None);
            }
            WindowEvent::DragDrop(DragDropEvent::Drop { paths, position }) => {
                let on_list = dragging(window, Some(position.x));
                dragging(window, None);
                load(window.app_handle(), &window.state::<Shared>(), paths, on_list);
            }
            _ => {}
        })
        .run(tauri::generate_context!())
        .expect("MMViewer could not start");
}
