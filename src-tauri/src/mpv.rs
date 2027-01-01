//! The playback engine: libmpv, loaded from the DLL beside the program. It stays a separate file that
//! can be replaced, which is what its license (LGPL) asks for.
use serde_json::{json, Value};
use std::{
    ffi::{c_char, c_int, c_void, CStr, CString},
    os::windows::ffi::OsStrExt,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

type Handle = *mut c_void;

#[repr(C)]
struct RawEvent {
    id: c_int,
    error: c_int,
    reply: u64,
    data: *mut c_void,
}

#[repr(C)]
struct RawProperty {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct RawEndFile {
    reason: c_int,
    error: c_int,
}

/// An answer of the engine that has parts: here, the picture of the video and what is known of it.
#[repr(C)]
struct Node {
    value: NodeValue,
    format: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
union NodeValue {
    text: *mut c_char,
    whole: i64,
    list: *mut NodeList,
    bytes: *mut ByteArray,
}

#[repr(C)]
struct NodeList {
    count: c_int,
    values: *mut Node,
    keys: *mut *mut c_char,
}

#[repr(C)]
struct ByteArray {
    data: *mut c_void,
    size: usize,
}

const WHOLE: c_int = 4;
const MAP: c_int = 8;
const BYTES: c_int = 9;

/// A picture of the video: four bytes for every dot (blue, green, red, one unused), row after row
/// from the top. A row is `stride` bytes long, which can be more than the dots need.
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub stride: usize,
    pub pixels: Vec<u8>,
}

const NO_VALUE: c_int = 0;
const FLAG: c_int = 3;
const DOUBLE: c_int = 5;
const SHUTDOWN: c_int = 1;
const END_FILE: c_int = 7;
const FILE_LOADED: c_int = 8;
const SHOWN_AGAIN: c_int = 21;
const PROPERTY_CHANGE: c_int = 22;
const ENDED_WITH_ERROR: c_int = 4;

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
}
/// Makes Windows look for what the DLL needs beside the DLL.
const BESIDE_THE_DLL: u32 = 8;

macro_rules! api {
    ($($name:ident($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        struct Api { $($name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)* }
        impl Api {
            /// None when the DLL is not libmpv, or an older one without these functions.
            unsafe fn load(module: *mut c_void) -> Option<Self> {
                Some(Self { $($name: {
                    let found = GetProcAddress(module, concat!("mpv_", stringify!($name), "\0").as_ptr());
                    if found.is_null() { return None }
                    std::mem::transmute::<*mut c_void, unsafe extern "C" fn($($arg),*) $(-> $ret)?>(found)
                },)* })
            }
        }
    };
}

api! {
    create() -> Handle;
    initialize(Handle) -> c_int;
    terminate_destroy(Handle);
    free(*mut c_void);
    set_option_string(Handle, *const c_char, *const c_char) -> c_int;
    set_property_string(Handle, *const c_char, *const c_char) -> c_int;
    get_property_string(Handle, *const c_char) -> *mut c_char;
    command(Handle, *const *const c_char) -> c_int;
    observe_property(Handle, u64, *const c_char, c_int) -> c_int;
    unobserve_property(Handle, u64) -> c_int;
    wait_event(Handle, f64) -> *mut RawEvent;
    command_ret(Handle, *const *const c_char, *mut Node) -> c_int;
    free_node_contents(*mut Node);
}

pub enum Event {
    /// The engine has closed. Nothing may be asked of it any more.
    Closed,
    Loaded,
    /// The file could not be played.
    Failed,
    Changed(String, Value),
    /// After a jump, the picture at the new place is there.
    Shown,
    /// Nothing happened in the time that was waited.
    Nothing,
    Other,
}

pub struct Mpv {
    api: Api,
    handle: Handle,
    open: AtomicBool,
}

// SAFETY: libmpv allows calls on one handle from any thread.
unsafe impl Send for Mpv {}
unsafe impl Sync for Mpv {}

fn text(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

/// What MMViewer sets before the engine starts. Names an engine does not know are skipped.
pub const PLAYER: &[(&str, &str)] = &[
    // The engine waits for a file, and stays on the last picture at the end.
    ("idle", "yes"),
    ("keep-open", "yes"),
    ("force-window", "no"),
    // Decoding on the graphics card, where it is known to work well.
    ("hwdec", "auto-safe"),
    // MMViewer has its own buttons, keys and settings. Nothing of the engine's own shows or listens.
    ("config", "no"),
    ("terminal", "no"),
    ("osc", "no"),
    ("osd-level", "0"),
    ("input-default-bindings", "no"),
    ("input-vo-keyboard", "no"),
    ("input-cursor", "no"),
    ("input-media-keys", "no"),
    ("cursor-autohide", "no"),
    ("load-scripts", "no"),
    ("load-stats-overlay", "no"),
    ("load-console", "no"),
    ("load-osd-console", "no"),
    ("load-auto-profiles", "no"),
    ("load-select", "no"),
    ("load-positioning", "no"),
    ("load-commands", "no"),
    ("load-context-menu", "no"),
    // A subtitle file beside the video, or in a folder for subtitles beside it, is found by itself.
    ("sub-auto", "fuzzy"),
    ("sub-file-paths", "subs;subtitles;Subs;Subtitles"),
    // A font that has Arabic letters too.
    ("sub-font", "Segoe UI"),
    // MMViewer itself keeps the screen on while a video plays.
    ("stop-screensaver", "no"),
    // Downloading is MMGrab's job.
    ("ytdl", "no"),
    // Up to twice as loud as the file is.
    ("volume-max", "200"),
    ("audio-client-name", "MMViewer"),
];

impl Mpv {
    /// None when the engine's file is missing or broken.
    /// `setup` is how this engine is to work, `remembered` what the user left it with. Only the
    /// player itself writes a log.
    pub fn start(dll: &Path, setup: &[(&str, &str)], remembered: &[(&str, String)], log: bool) -> Option<Self> {
        let name: Vec<u16> = dll.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: `name` ends with a zero. The functions are looked up by the names libmpv gives them,
        // and have the shapes its header (client.h, API 2) describes.
        unsafe {
            let module = LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), BESIDE_THE_DLL);
            if module.is_null() {
                return None;
            }
            let api = Api::load(module)?;
            let handle = (api.create)();
            if handle.is_null() {
                return None;
            }
            for (name, value) in setup {
                (api.set_option_string)(handle, text(name).as_ptr(), text(value).as_ptr());
            }
            for (name, value) in remembered {
                (api.set_option_string)(handle, text(name).as_ptr(), text(value).as_ptr());
            }
            // For finding out why a file does not play.
            if let Some(log) = std::env::var_os("MMVIEWER_LOG").filter(|_| log) {
                (api.set_option_string)(handle, text("log-file").as_ptr(), text(&log.to_string_lossy()).as_ptr());
            }
            if (api.initialize)(handle) < 0 {
                (api.terminate_destroy)(handle);
                return None;
            }
            Some(Self { api, handle, open: AtomicBool::new(true) })
        }
    }

    fn is_open(&self) -> bool {
        self.open.load(Ordering::Acquire)
    }

    pub fn set(&self, name: &str, value: &str) -> bool {
        // SAFETY: the handle is open, and both texts end with a zero.
        self.is_open() && unsafe { (self.api.set_property_string)(self.handle, text(name).as_ptr(), text(value).as_ptr()) } >= 0
    }

    pub fn get(&self, name: &str) -> Option<String> {
        if !self.is_open() {
            return None;
        }
        // SAFETY: the handle is open. The engine's text is copied, then given back to the engine to free.
        unsafe {
            let found = (self.api.get_property_string)(self.handle, text(name).as_ptr());
            if found.is_null() {
                return None;
            }
            let value = CStr::from_ptr(found).to_string_lossy().into_owned();
            (self.api.free)(found.cast());
            Some(value)
        }
    }

    pub fn command(&self, words: &[&str]) -> bool {
        let words: Vec<CString> = words.iter().map(|w| text(w)).collect();
        let mut list: Vec<*const c_char> = words.iter().map(|w| w.as_ptr()).collect();
        list.push(std::ptr::null());
        // SAFETY: the handle is open, and the list ends with a null.
        self.is_open() && unsafe { (self.api.command)(self.handle, list.as_ptr()) } >= 0
    }

    /// The picture that is showing now, with its subtitles, in the video's own size.
    pub fn frame(&self) -> Option<Frame> {
        if !self.is_open() {
            return None;
        }
        let words = [text("screenshot-raw"), text("subtitles")];
        let list = [words[0].as_ptr(), words[1].as_ptr(), std::ptr::null()];
        let mut answer = Node { value: NodeValue { whole: 0 }, format: NO_VALUE };
        // SAFETY: the handle is open and the list ends with a null. The answer is read as the kinds
        // its own numbers say, copied, and then given back to the engine to free.
        unsafe {
            if (self.api.command_ret)(self.handle, list.as_ptr(), &mut answer) < 0 {
                return None;
            }
            let mut frame = Frame { width: 0, height: 0, stride: 0, pixels: Vec::new() };
            if answer.format == MAP && !answer.value.list.is_null() {
                let parts = &*answer.value.list;
                for index in 0..parts.count.max(0) as usize {
                    let part = &*parts.values.add(index);
                    let name = CStr::from_ptr(*parts.keys.add(index)).to_bytes();
                    match (name, part.format) {
                        (b"w", WHOLE) => frame.width = part.value.whole.max(0) as usize,
                        (b"h", WHOLE) => frame.height = part.value.whole.max(0) as usize,
                        (b"stride", WHOLE) => frame.stride = part.value.whole.max(0) as usize,
                        (b"data", BYTES) if !part.value.bytes.is_null() => {
                            let bytes = &*part.value.bytes;
                            frame.pixels = std::slice::from_raw_parts(bytes.data.cast::<u8>(), bytes.size).to_vec();
                        }
                        _ => {}
                    }
                }
            }
            (self.api.free_node_contents)(&mut answer);
            (!frame.pixels.is_empty()).then_some(frame)
        }
    }

    /// Asks to be told the value now and at every change. Asking again tells all the values again.
    /// Of `others` only the change itself is told, without the value.
    pub fn watch(&self, numbers: &[&str], switches: &[&str], others: &[&str]) {
        if !self.is_open() {
            return;
        }
        // SAFETY: the handle is open, and the names end with a zero.
        unsafe {
            (self.api.unobserve_property)(self.handle, 1);
            for name in numbers {
                (self.api.observe_property)(self.handle, 1, text(name).as_ptr(), DOUBLE);
            }
            for name in switches {
                (self.api.observe_property)(self.handle, 1, text(name).as_ptr(), FLAG);
            }
            for name in others {
                (self.api.observe_property)(self.handle, 1, text(name).as_ptr(), NO_VALUE);
            }
        }
    }

    /// Waits for the next thing the engine has to say. Only one thread may wait.
    pub fn wait(&self) -> Event {
        self.wait_for(-1.0)
    }

    /// The same, but gives up after so many seconds.
    pub fn wait_for(&self, seconds: f64) -> Event {
        if !self.is_open() {
            return Event::Closed;
        }
        // SAFETY: the handle is open. The event and what it points to stay valid until the next wait,
        // and are read as the kinds their numbers say they are.
        unsafe {
            let event = &*(self.api.wait_event)(self.handle, seconds);
            match event.id {
                0 => Event::Nothing,
                SHOWN_AGAIN => Event::Shown,
                SHUTDOWN => {
                    // The engine waits for this before it closes its window and the sound.
                    self.open.store(false, Ordering::Release);
                    (self.api.terminate_destroy)(self.handle);
                    Event::Closed
                }
                FILE_LOADED => Event::Loaded,
                END_FILE if !event.data.is_null() && (*event.data.cast::<RawEndFile>()).reason == ENDED_WITH_ERROR => Event::Failed,
                PROPERTY_CHANGE if !event.data.is_null() => {
                    let property = &*event.data.cast::<RawProperty>();
                    let name = CStr::from_ptr(property.name).to_string_lossy().into_owned();
                    let value = match property.format {
                        _ if property.data.is_null() => Value::Null,
                        FLAG => json!(*property.data.cast::<c_int>() != 0),
                        DOUBLE => json!(*property.data.cast::<f64>()),
                        _ => Value::Null,
                    };
                    Event::Changed(name, value)
                }
                _ => Event::Other,
            }
        }
    }
}
