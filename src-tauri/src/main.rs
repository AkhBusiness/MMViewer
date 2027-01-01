#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod history;
mod mpv;
mod picture;
mod playlist;
mod stage;
mod window;

use history::History;
use mpv::{Event, Mpv};
use playlist::{Playlist, AUDIO, LISTS, SUBS, VIDEO};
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

/// The settings file, used by one thread at a time. Two changes at the same moment would otherwise
/// each write the file as they read it, and one of them, or everything, would be lost.
struct Kept {
    file: Settings,
    turn: Mutex<()>,
}

impl Kept {
    fn get(&self, key: &str) -> Option<String> {
        let _turn = self.turn.lock().unwrap();
        self.file.get(key)
    }

    fn set(&self, key: &str, value: &str) -> std::io::Result<()> {
        let _turn = self.turn.lock().unwrap();
        self.file.set(key, value)
    }
}

/// The file that is playing, and how far it has got.
struct Playing {
    file: PathBuf,
    at: f64,
    length: f64,
    /// The engine has opened it. Until then the times it tells still belong to the file before.
    loaded: bool,
    /// Where it went on from, until the page has been told.
    continued: Option<f64>,
    /// The user took it out of the history. It stays out until it is opened again.
    forgotten: bool,
}

struct Shared {
    engine: Arc<Engine>,
    stage: Option<Stage>,
    settings: Kept,
    list: Mutex<Playlist>,
    history: Mutex<History>,
    playing: Mutex<Option<Playing>>,
    /// The last file could not be played. Kept for a page that was not listening yet.
    failed: AtomicBool,
    /// How many files in a row could not be played, and which way the list was going: a file that
    /// cannot be played is passed over in the same direction.
    failures: AtomicUsize,
    backward: AtomicBool,
    full: AtomicBool,
    /// A test is running: the window stays behind the others and never takes the keyboard.
    behind: bool,
    /// Where pictures of the video are saved.
    pictures: PathBuf,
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

/// Writes down how far the file that is playing has got, for the history and for going on later.
fn remember(shared: &Shared) {
    if let Some(playing) = shared.playing.lock().unwrap().as_ref().filter(|p| p.loaded && !p.forgotten && p.length > 0.0) {
        shared.history.lock().unwrap().keep(&playing.file, playing.at, playing.length);
    }
}

/// Plays the file at this place of the list. It goes on where it was stopped the last time.
fn start(app: &AppHandle, shared: &Shared, mpv: &Mpv, index: usize) {
    let file = {
        let mut list = shared.list.lock().unwrap();
        let Some(file) = list.files.get(index).cloned() else { return };
        list.now = Some(index);
        file
    };
    remember(shared);
    let from = shared.history.lock().unwrap().place(&file);
    *shared.playing.lock().unwrap() = Some(Playing { file: file.clone(), at: 0.0, length: 0.0, loaded: false, continued: from, forgotten: false });
    shared.failed.store(false, Ordering::Release);
    // The file before may have ended, which leaves the engine paused.
    mpv.set("pause", "no");
    // A track chosen by hand and a changed timing belong to the file before.
    mpv.set("sid", if shared.settings.get("subs").is_some_and(|s| s == "off") { "no" } else { "auto" });
    mpv.set("sub-delay", "0");
    mpv.set("aid", "auto");
    mpv.set("audio-delay", "0");
    // So do the shape, the zoom and the turn. Brightness, contrast and color stay until MMViewer closes.
    mpv.set("video-aspect-override", "no");
    for name in ["video-zoom", "video-pan-x", "video-pan-y", "video-rotate"] {
        mpv.set(name, "0");
    }
    let file = file.to_string_lossy();
    match from {
        Some(at) => mpv.command(&["loadfile", &file, "replace", "-1", &format!("start={at:.3}")]),
        None => mpv.command(&["loadfile", &file]),
    };
    show_list(app, shared);
}

/// Nothing is playing any more.
fn stop(app: &AppHandle, shared: &Shared, mpv: &Mpv) {
    remember(shared);
    *shared.playing.lock().unwrap() = None;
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
    // Subtitle files are for the video that is playing.
    if !chosen.is_empty() && chosen.iter().all(|file| playlist::is_subtitle(file)) {
        if shared.playing.lock().unwrap().as_ref().is_some_and(|playing| playing.loaded) {
            for file in chosen {
                mpv.command(&["sub-add", &file.to_string_lossy(), "select"]);
            }
            let _ = shared.settings.set("subs", "on");
        }
        return;
    }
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

/// The subtitle and sound tracks of the file that is playing, as the page shows them.
fn tracks(mpv: &Mpv) -> Value {
    let all: Value = mpv.get("track-list").and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    let wanted = all.as_array().into_iter().flatten().filter(|track| track["type"] == "sub" || track["type"] == "audio");
    wanted
        .map(|track| {
            // A subtitle file is known by its name.
            let file = track["external-filename"].as_str().and_then(|file| Path::new(file).file_name()).map(|name| name.to_string_lossy().into_owned());
            json!({ "id": track["id"], "kind": track["type"], "title": track["title"], "language": track["lang"], "chosen": track["selected"], "file": file })
        })
        .collect()
}

/// Where the sound can go, and where it goes now. "auto" is what Windows itself uses.
fn speakers(mpv: &Mpv) -> Value {
    let all: Value = mpv.get("audio-device-list").and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    json!({ "all": all, "chosen": mpv.get("audio-device") })
}

/// Makes quiet parts louder and loud parts quieter, a little at a time.
const EVEN: &str = "lavfi=[dynaudnorm=g=5:f=250:r=0.9:p=0.5]";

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
    mpv.watch(&["time-pos", "duration", "volume", "speed", "sub-delay", "sub-scale", "sub-pos", "audio-delay", "video-zoom", "video-rotate", "video-pan-x", "video-pan-y", "brightness", "contrast", "saturation"], &["pause", "mute", "eof-reached"], &["track-list", "audio-device-list", "video-params"]);
    show_list(&app, &shared);
    tell(&app, "speakers", speakers(mpv));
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

/// Adds a subtitle file to the video that is playing. `names` are the file window's two choices.
#[tauri::command(async)]
fn open_subtitle(names: [String; 2], window: WebviewWindow, shared: State<Shared>) {
    let [subtitles, all_files] = &names;
    let picked = window.app_handle().dialog().file().set_parent(&window).add_filter(subtitles, SUBS).add_filter(all_files, &["*"]).blocking_pick_files();
    let files: Vec<PathBuf> = picked.into_iter().flatten().filter_map(|p| p.into_path().ok()).filter(|file| file.is_file()).collect();
    let (Some(mpv), true) = (shared.engine.get(), shared.playing.lock().unwrap().as_ref().is_some_and(|playing| playing.loaded)) else { return };
    for file in &files {
        mpv.command(&["sub-add", &file.to_string_lossy(), "select"]);
    }
    if !files.is_empty() {
        let _ = shared.settings.set("subs", "on");
    }
}

/// The letters of old subtitle files that are not UTF-8: found by itself, Arabic or Western.
const LETTERS: [&str; 3] = ["auto", "cp1256", "cp1252"];

fn is_color(text: &str) -> bool {
    text.len() == 7 && text.starts_with('#') && text[1..].chars().all(|c| c.is_ascii_hexdigit())
}

/// Changes one thing about the subtitles. What is meant for every file is kept in the settings.
#[tauri::command(async)]
fn subtitle(what: String, value: String, shared: State<Shared>) {
    let Some(mpv) = shared.engine.get() else { return };
    let number = value.parse::<f64>().ok();
    let keep = |key: &str, value: &str| {
        let _ = shared.settings.set(key, value);
    };
    match (what.as_str(), number) {
        // "no" turns them off, "auto" lets the engine choose, a number is the track.
        ("track", _) if value == "no" || value == "auto" || number.is_some() => {
            mpv.set("sid", &value);
            keep("subs", if value == "no" { "off" } else { "on" });
        }
        ("size", Some(size)) => {
            let size = format!("{:.2}", size.clamp(0.5, 3.0));
            mpv.set("sub-scale", &size);
            keep("sub_size", &size);
        }
        // 100 is the bottom of the picture, 0 its top.
        ("place", Some(place)) => {
            let place = format!("{:.0}", place.clamp(0.0, 100.0));
            mpv.set("sub-pos", &place);
            keep("sub_place", &place);
        }
        // Seconds, later or earlier. Only for this file.
        ("delay", Some(delay)) => {
            mpv.set("sub-delay", &format!("{:.1}", delay.clamp(-600.0, 600.0)));
        }
        ("color", _) if is_color(&value) => {
            mpv.set("sub-color", &value);
            keep("sub_color", &value);
        }
        ("letters", _) if LETTERS.contains(&value.as_str()) => {
            mpv.set("sub-codepage", &value);
            mpv.command(&["sub-reload"]);
            keep("sub_letters", &value);
        }
        _ => {}
    }
}

/// The shapes a video can be given. "no" is its own.
const SHAPES: [&str; 5] = ["no", "16:9", "4:3", "2.35:1", "1:1"];

/// Changes one thing about the picture.
#[tauri::command(async)]
fn picture(what: String, value: String, shared: State<Shared>) {
    let Some(mpv) = shared.engine.get() else { return };
    let number = value.parse::<f64>().ok();
    match (what.as_str(), number) {
        ("shape", _) if SHAPES.contains(&value.as_str()) => {
            mpv.set("video-aspect-override", &value);
        }
        // 1 is the whole picture in the window, 2 is twice as big. The engine counts in doublings.
        ("zoom", Some(zoom)) => {
            mpv.set("video-zoom", &format!("{:.3}", zoom.clamp(0.5, 4.0).log2()));
        }
        // How far the picture is moved, as parts of its own size: "across,down".
        ("move", _) => {
            let parts: Vec<f64> = value.split(',').filter_map(|part| part.parse().ok()).collect();
            if let [across, down] = parts[..] {
                mpv.set("video-pan-x", &format!("{:.4}", across.clamp(-1.0, 1.0)));
                mpv.set("video-pan-y", &format!("{:.4}", down.clamp(-1.0, 1.0)));
            }
        }
        ("turn", Some(turn)) if [0.0, 90.0, 180.0, 270.0].contains(&turn) => {
            mpv.set("video-rotate", &format!("{turn:.0}"));
        }
        ("brightness" | "contrast" | "color", Some(amount)) => {
            let name = if what == "color" { "saturation" } else { what.as_str() };
            mpv.set(name, &format!("{:.0}", amount.clamp(-100.0, 100.0)));
        }
        _ => {}
    }
}

/// How wide and high the picture is as it is shown, turned and shaped. For moving a zoomed picture.
#[tauri::command(async)]
fn picture_size(shared: State<Shared>) -> Option<(f64, f64)> {
    let mpv = shared.engine.get()?;
    let read = |name: &str| mpv.get(name).and_then(|value| value.parse::<f64>().ok());
    let (wide, high) = (read("video-out-params/dw")?, read("video-out-params/dh")?);
    let turned = read("video-out-params/rotate").is_some_and(|turn| turn as i64 % 180 == 90);
    Some(if turned { (high, wide) } else { (wide, high) })
}

/// Saves the picture that is showing as a PNG file. Gives its name, or nothing when it could not be saved.
#[tauri::command(async)]
fn save_picture(shared: State<Shared>) -> Option<String> {
    let mpv = shared.engine.get()?;
    let video = mpv.get("filename")?;
    let at = mpv.get("time-pos").and_then(|t| t.parse::<f64>().ok())?;
    std::fs::create_dir_all(&shared.pictures).ok()?;
    let file = picture::file_for(&shared.pictures, &video, at);
    let saved = mpv.command(&["screenshot-to-file", &file.to_string_lossy(), "subtitles"]) && file.is_file();
    saved.then(|| file.file_name().unwrap_or_default().to_string_lossy().into_owned())
}

/// Puts the picture that is showing on the clipboard, for pasting into another program.
#[tauri::command(async)]
fn copy_picture(shared: State<Shared>) -> bool {
    let Some(dib) = shared.engine.get().and_then(Mpv::frame).and_then(|frame| picture::as_dib(&frame)) else { return false };
    // A test leaves the clipboard alone: it is the owner's.
    shared.behind || picture::copy(&dib)
}

/// Opens the folder with the saved pictures in Windows.
#[tauri::command(async)]
fn open_pictures(shared: State<Shared>) {
    if !shared.behind && std::fs::create_dir_all(&shared.pictures).is_ok() {
        let _ = std::process::Command::new("explorer").arg(&shared.pictures).spawn();
    }
}

/// Changes one thing about the sound. What is meant for every file is kept in the settings.
#[tauri::command(async)]
fn sound(what: String, value: String, app: AppHandle, shared: State<Shared>) {
    let Some(mpv) = shared.engine.get() else { return };
    let number = value.parse::<f64>().ok();
    match (what.as_str(), number) {
        ("track", Some(_)) => {
            mpv.set("aid", &value);
        }
        // Seconds, later or earlier. Only for this file.
        ("delay", Some(delay)) => {
            mpv.set("audio-delay", &format!("{:.1}", delay.clamp(-10.0, 10.0)));
        }
        ("even", _) if value == "on" || value == "off" => {
            mpv.set("af", if value == "on" { EVEN } else { "" });
            let _ = shared.settings.set("even", &value);
        }
        // Only one that is there. A name that is not would leave the file without sound.
        ("speakers", _) if speakers(mpv)["all"].as_array().is_some_and(|all| all.iter().any(|one| one["name"] == value)) => {
            mpv.set("audio-device", &value);
            let _ = shared.settings.set("speakers", &value);
            tell(&app, "speakers", speakers(mpv));
        }
        _ => {}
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
        (true, false) => stop(&app, &shared, mpv),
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
        stop(&app, &shared, mpv);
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

/// What was played, newest first.
#[tauri::command(async)]
fn past(shared: State<Shared>) -> Value {
    shared.history.lock().unwrap().state()
}

/// The places in the history whose files are gone. Asked apart, because a slow disk takes its time.
#[tauri::command(async)]
fn past_missing(shared: State<Shared>) -> Vec<usize> {
    let files = shared.history.lock().unwrap().files();
    files.iter().enumerate().filter(|(_, file)| !file.exists()).map(|(index, _)| index).collect()
}

#[tauri::command(async)]
fn play_past(index: usize, app: AppHandle, shared: State<Shared>) {
    let file = shared.history.lock().unwrap().file(index);
    if let Some(file) = file {
        load(&app, &shared, &[file], false);
    }
}

/// The file that is playing is not written down again after this, until it is opened again.
fn forget_playing(shared: &Shared, only: Option<&Path>) {
    if let Some(playing) = shared.playing.lock().unwrap().as_mut().filter(|p| only.is_none_or(|file| file == p.file)) {
        playing.forgotten = true;
    }
}

#[tauri::command(async)]
fn remove_past(index: usize, app: AppHandle, shared: State<Shared>) {
    let gone = shared.history.lock().unwrap().remove(index);
    forget_playing(&shared, gone.as_deref().or(Some(Path::new(""))));
    tell(&app, "history", Value::Null);
}

#[tauri::command(async)]
fn clear_history(app: AppHandle, shared: State<Shared>) {
    shared.history.lock().unwrap().clear();
    forget_playing(&shared, None);
    tell(&app, "history", Value::Null);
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
    mpv.set("volume", &format!("{:.0}", level.clamp(0.0, 200.0)));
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

/// What the page may keep in the settings file, and what else it is told of it.
const CHOICES: [&str; 3] = ["language", "theme", "list"];
const TOLD: [&str; 3] = ["sub_color", "sub_letters", "even"];

#[tauri::command]
fn settings(app: AppHandle, shared: State<Shared>) -> HashMap<&'static str, String> {
    let mut all: HashMap<_, _> = CHOICES.iter().chain(&TOLD).filter_map(|key| Some((*key, shared.settings.get(key)?))).collect();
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
        let mut saved = Instant::now();
        loop {
            match mpv.wait() {
                // Only closing the window closes the engine.
                Event::Closed => return app.exit(0),
                Event::Loaded => {
                    shared.failures.store(0, Ordering::Release);
                    announce(&app, mpv);
                    let continued = shared.playing.lock().unwrap().as_mut().and_then(|playing| {
                        playing.loaded = true;
                        playing.length = mpv.get("duration").and_then(|d| d.parse().ok()).unwrap_or(0.0);
                        playing.at = playing.continued.unwrap_or(0.0);
                        playing.continued.take()
                    });
                    if let Some(at) = continued {
                        // Only this once: when the file repeats, it repeats from its start.
                        mpv.set("start", "none");
                        tell(&app, "continued", json!(at));
                    }
                    remember(&shared);
                    saved = Instant::now();
                    tell(&app, "history", Value::Null);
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
                Event::Changed(name, _) if name == "track-list" => tell(&app, "tracks", tracks(mpv)),
                Event::Changed(name, _) if name == "audio-device-list" => tell(&app, "speakers", speakers(mpv)),
                // An HDR video has more light and color than most screens show. The engine fits it to the screen.
                Event::Changed(name, _) if name == "video-params" => {
                    tell(&app, "hdr", json!(mpv.get("video-params/gamma").is_some_and(|curve| curve == "pq" || curve == "hlg")));
                }
                Event::Changed(name, value) => {
                    if name == "time-pos" {
                        let now = value.as_f64().unwrap_or(f64::NAN);
                        if let Some(playing) = shared.playing.lock().unwrap().as_mut().filter(|p| p.loaded && now.is_finite()) {
                            playing.at = now;
                        }
                        // Written down every few seconds, so that little is lost when the PC goes off.
                        if saved.elapsed() > Duration::from_secs(5) {
                            remember(&shared);
                            saved = Instant::now();
                        }
                        if !paused && (now - shown).abs() < 0.1 {
                            continue;
                        }
                        shown = now;
                    } else if name == "duration" {
                        if let (Some(playing), Some(length)) = (shared.playing.lock().unwrap().as_mut().filter(|p| p.loaded), value.as_f64()) {
                            playing.length = length;
                        }
                    } else if name == "pause" {
                        paused = value == json!(true);
                        if paused {
                            remember(&shared);
                        }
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
                        // Watched to the end: the next time it begins at its start.
                        if let Some(playing) = shared.playing.lock().unwrap().as_mut() {
                            playing.at = playing.length;
                        }
                        remember(&shared);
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
    remember(&shared);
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
        ready, open, open_folder, save_list, play_item, next, previous, remove_item, move_item, clear_list, set_repeat, set_shuffle, list_area, past, past_missing, play_past, remove_past, clear_history, open_subtitle, subtitle, sound, picture, picture_size, save_picture, copy_picture, open_pictures,
        toggle_play, seek, jump, frame, speed, volume, toggle_mute, fullscreen, stage, settings, set_setting, probe
    ]);
    #[cfg(not(debug_assertions))]
    let app = tauri::Builder::default().invoke_handler(tauri::generate_handler![
        ready, open, open_folder, save_list, play_item, next, previous, remove_item, move_item, clear_list, set_repeat, set_shuffle, list_area, past, past_missing, play_past, remove_past, clear_history, open_subtitle, subtitle, sound, picture, picture_size, save_picture, copy_picture, open_pictures,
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
            let kept_in = if testing { "MMViewer-Test" } else { "MMViewer" };
            let settings = Settings::new(kept_in);
            let list = Playlist::new(settings.get("repeat"), settings.get("shuffle").is_some_and(|s| s == "on"));
            let volume = settings.get("volume").and_then(|v| v.parse::<f64>().ok()).filter(|v| (0.0..=200.0).contains(v));
            let mute = settings.get("mute").filter(|m| m == "yes");
            let again = (list.repeat == "one").then(|| ("loop-file", "inf".to_owned()));
            // How the subtitles look, as the user left it.
            let subtitles = [
                ("sub-scale", settings.get("sub_size").filter(|s| s.parse::<f64>().is_ok_and(|s| (0.5..=3.0).contains(&s)))),
                ("sub-pos", settings.get("sub_place").filter(|p| p.parse::<f64>().is_ok_and(|p| (0.0..=100.0).contains(&p)))),
                ("sub-color", settings.get("sub_color").filter(|c| is_color(c))),
                ("sub-codepage", settings.get("sub_letters").filter(|l| LETTERS.contains(&l.as_str()))),
            ];
            let subtitles = subtitles.into_iter().filter_map(|(name, value)| Some((name, value?)));
            let even = settings.get("even").filter(|e| e == "on").map(|_| ("af", EVEN.to_owned()));
            let wanted_speakers = settings.get("speakers");
            let remembered = volume.map(|v| ("volume", v.to_string())).into_iter().chain(mute.map(|m| ("mute", m))).chain(again).chain(subtitles).chain(even).collect();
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
            // The speakers chosen the last time, if they are still there.
            if let (Some(wanted), Some(mpv)) = (wanted_speakers, engine.get()) {
                if speakers(mpv)["all"].as_array().is_some_and(|all| all.iter().any(|one| one["name"] == wanted.as_str())) {
                    mpv.set("audio-device", &wanted);
                }
            }
            // Saved pictures go to the user's Pictures folder. A test keeps its own out of there.
            let pictures = if testing { std::env::temp_dir().join("MMViewer-Test-Pictures") } else { app.path().picture_dir().unwrap_or_default().join("MMViewer") };
            app.manage(Shared {
                engine: engine.clone(),
                stage,
                settings: Kept { file: settings, turn: Mutex::new(()) },
                list: Mutex::new(list),
                history: Mutex::new(History::open(kept_in)),
                playing: Mutex::new(None),
                failed: AtomicBool::new(false),
                failures: AtomicUsize::new(0),
                backward: AtomicBool::new(false),
                full: AtomicBool::new(false),
                behind,
                pictures,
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
