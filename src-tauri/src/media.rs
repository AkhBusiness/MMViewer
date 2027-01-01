//! What Windows offers a player outside its own window: the media keys of keyboards and headsets,
//! the small player Windows shows beside the volume, and three buttons on the window's picture in
//! the taskbar. Nothing here may stop a file from playing, so every failure is passed over.
use std::{
    ffi::c_void,
    sync::atomic::{AtomicBool, Ordering},
};
use windows::{
    core::{factory, w, Result, HSTRING},
    Foundation::TypedEventHandler,
    Media::{
        MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls, SystemMediaTransportControlsButton as Key,
        SystemMediaTransportControlsButtonPressedEventArgs as KeyPress,
    },
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Graphics::Gdi::{CreateBitmap, DeleteObject},
        System::{
            Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
            Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD},
            WinRT::ISystemMediaTransportControlsInterop,
        },
        UI::{
            Shell::{DefSubclassProc, ITaskbarList3, SetWindowSubclass, TaskbarList, THBF_DISABLED, THBF_ENABLED, THB_FLAGS, THB_ICON, THB_TOOLTIP, THUMBBUTTON},
            WindowsAndMessaging::{CreateIconIndirect, GetSystemMetrics, RegisterWindowMessageW, HICON, ICONINFO, SM_CXSMICON, WM_COMMAND},
        },
    },
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Press {
    Play,
    Pause,
    /// Play when paused, pause when playing.
    Toggle,
    Next,
    Previous,
    Stop,
}

/// What is playing, as Windows is told it.
#[derive(Clone, Default, PartialEq)]
pub struct Now {
    /// None when nothing is open.
    pub title: Option<String>,
    pub picture: bool,
    pub playing: bool,
    /// Whether the playlist has more than this file.
    pub others: bool,
    pub arabic: bool,
}

type Pressed = Box<dyn Fn(Press) + Send + Sync>;

// ---- Media keys ----

pub struct Keys(SystemMediaTransportControls);

impl Keys {
    /// `live` is false in a test: the keys and Windows' small player belong to the owner then.
    pub fn new(window: *mut c_void, live: bool, pressed: Pressed) -> Result<Self> {
        let windows: ISystemMediaTransportControlsInterop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
        // SAFETY: `window` is the app's own window, and it is open.
        let keys: SystemMediaTransportControls = unsafe { windows.GetForWindow(HWND(window))? };
        keys.SetIsPlayEnabled(true)?;
        keys.SetIsPauseEnabled(true)?;
        keys.SetIsStopEnabled(true)?;
        keys.ButtonPressed(&TypedEventHandler::<SystemMediaTransportControls, KeyPress>::new(move |_, press| {
            let Some(press) = press.as_ref() else { return Ok(()) };
            let key = press.Button()?;
            let known = [(Key::Play, Press::Play), (Key::Pause, Press::Pause), (Key::Next, Press::Next), (Key::Previous, Press::Previous), (Key::Stop, Press::Stop)];
            if let Some((_, press)) = known.iter().find(|(this, _)| *this == key) {
                pressed(*press);
            }
            Ok(())
        }))?;
        keys.SetIsEnabled(live)?;
        Ok(Self(keys))
    }

    pub fn show(&self, now: &Now) -> Result<()> {
        let shown = self.0.DisplayUpdater()?;
        let Some(title) = &now.title else {
            shown.ClearAll()?;
            shown.Update()?;
            return self.0.SetPlaybackStatus(MediaPlaybackStatus::Closed);
        };
        if now.picture {
            shown.SetType(MediaPlaybackType::Video)?;
            shown.VideoProperties()?.SetTitle(&HSTRING::from(title.as_str()))?;
        } else {
            shown.SetType(MediaPlaybackType::Music)?;
            shown.MusicProperties()?.SetTitle(&HSTRING::from(title.as_str()))?;
        }
        shown.Update()?;
        self.0.SetIsNextEnabled(now.others)?;
        self.0.SetIsPreviousEnabled(now.others)?;
        self.0.SetPlaybackStatus(if now.playing { MediaPlaybackStatus::Playing } else { MediaPlaybackStatus::Paused })
    }
}

// ---- Taskbar buttons ----

const PREVIOUS: u32 = 1;
const PLAY: u32 = 2;
const NEXT: u32 = 3;
/// Windows says with this that one of the buttons was clicked.
const CLICKED: usize = 0x1800;

/// The shapes of the four signs, in a square from 0 to 1.
fn inside(sign: u32, playing: bool, x: f32, y: f32) -> bool {
    // A triangle that points to the right, from `left` to `right`.
    let arrow = |left: f32, right: f32| x >= left && (y - 0.5).abs() <= 0.36 * (1.0 - (x - left) / (right - left)) && x <= right;
    let bar = |left: f32, right: f32| x >= left && x <= right && (y - 0.5).abs() <= 0.36;
    match (sign, playing) {
        (PLAY, false) => arrow(0.24, 0.86),
        (PLAY, true) => bar(0.22, 0.42) || bar(0.58, 0.78),
        (NEXT, _) => arrow(0.14, 0.66) || bar(0.70, 0.86),
        // The same as next, seen in a mirror.
        _ => inside(NEXT, playing, 1.0 - x, y),
    }
}

/// Draws a sign as a small icon, light for a dark taskbar or dark for a light one.
fn icon(sign: u32, playing: bool, light: bool) -> Result<HICON> {
    // SAFETY: only numbers and buffers of the stated sizes are passed, and what is made is freed
    // again, except the icon, which lives as long as the app.
    unsafe {
        let size = GetSystemMetrics(SM_CXSMICON).clamp(16, 64);
        let shade: u8 = if light { 255 } else { 32 };
        let mut dots = Vec::with_capacity((size * size * 4) as usize);
        for row in 0..size {
            for column in 0..size {
                // Sixteen points in every dot make the edges smooth.
                let mut hits = 0u32;
                for part in 0..16 {
                    let (x, y) = (column as f32 + (part % 4) as f32 / 4.0 + 0.125, row as f32 + (part / 4) as f32 / 4.0 + 0.125);
                    hits += u32::from(inside(sign, playing, x / size as f32, y / size as f32));
                }
                let solid = (hits * 255 / 16) as u8;
                // Blue, green, red and how solid, the colors already weakened by it.
                let color = (u32::from(shade) * u32::from(solid) / 255) as u8;
                dots.extend([color, color, color, solid]);
            }
        }
        let color = CreateBitmap(size, size, 1, 32, Some(dots.as_ptr().cast()));
        let mask = CreateBitmap(size, size, 1, 1, None);
        let made = CreateIconIndirect(&ICONINFO { fIcon: true.into(), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color });
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        made
    }
}

/// Whether Windows' taskbar is the light one.
fn light_taskbar() -> bool {
    let (mut light, mut size) = (0u32, 4u32);
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    // SAFETY: the value is read into four bytes, and the size says so.
    let read = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, w!("SystemUsesLightTheme"), RRF_RT_REG_DWORD, None, Some((&raw mut light).cast()), Some(&mut size)) };
    read.is_ok() && light == 1
}

struct Buttons {
    taskbar: ITaskbarList3,
    /// Previous, play, pause and next.
    icons: [HICON; 4],
    pressed: Pressed,
    /// Windows has made the window's button on the taskbar, so the three buttons are on it.
    there: AtomicBool,
    now: std::sync::Mutex<Now>,
}

impl Buttons {
    fn three(&self, now: &Now) -> [THUMBBUTTON; 3] {
        let names: [&str; 4] = if now.arabic { ["السابق", "تشغيل", "إيقاف مؤقت", "التالي"] } else { ["Previous", "Play", "Pause", "Next"] };
        let button = |id: u32, picture: usize, enabled: bool| {
            let mut tip = [0u16; 260];
            for (place, letter) in names[picture].encode_utf16().take(259).enumerate() {
                tip[place] = letter;
            }
            THUMBBUTTON { dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS, iId: id, iBitmap: 0, hIcon: self.icons[picture], szTip: tip, dwFlags: if enabled { THBF_ENABLED } else { THBF_DISABLED } }
        };
        let open = now.title.is_some();
        [button(PREVIOUS, 0, open && now.others), button(PLAY, if now.playing { 2 } else { 1 }, open), button(NEXT, 3, open && now.others)]
    }

    /// Puts the buttons on the taskbar the first time, and changes them after that.
    fn show(&self, window: HWND) {
        let now = self.now.lock().unwrap().clone();
        let three = self.three(&now);
        // SAFETY: the window is the app's own, and this runs on its thread.
        unsafe {
            if self.there.load(Ordering::Acquire) {
                let _ = self.taskbar.ThumbBarUpdateButtons(window, &three);
            } else if self.taskbar.ThumbBarAddButtons(window, &three).is_ok() {
                self.there.store(true, Ordering::Release);
            }
        }
    }
}

/// Windows calls this for everything it tells the window. Two things are for the buttons.
unsafe extern "system" fn told(window: HWND, message: u32, more: WPARAM, extra: LPARAM, _id: usize, buttons: usize) -> LRESULT {
    // SAFETY: `buttons` is the address given in `Taskbar::new`, of something that is never freed.
    let buttons = &*(buttons as *const Buttons);
    if message == RegisterWindowMessageW(w!("TaskbarButtonCreated")) {
        // Also after Windows' own taskbar was started again.
        buttons.there.store(false, Ordering::Release);
        buttons.show(window);
    } else if message == WM_COMMAND && (more.0 >> 16) & 0xffff == CLICKED {
        match (more.0 & 0xffff) as u32 {
            PREVIOUS => (buttons.pressed)(Press::Previous),
            PLAY => (buttons.pressed)(Press::Toggle),
            NEXT => (buttons.pressed)(Press::Next),
            _ => {}
        }
    }
    DefSubclassProc(window, message, more, extra)
}

/// The three buttons under the window's picture in the taskbar. Made and used on the window's thread.
pub struct Taskbar {
    buttons: &'static Buttons,
    window: HWND,
}

impl Taskbar {
    pub fn new(window: *mut c_void, pressed: Pressed) -> Result<Self> {
        let window = HWND(window);
        let light = !light_taskbar();
        // SAFETY: called on the window's own thread, where the app has already started COM.
        unsafe {
            let taskbar: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
            // Where there is no taskbar this fails, and so does adding the buttons later. Nothing else does.
            let _ = taskbar.HrInit();
            let icons = [icon(PREVIOUS, false, light)?, icon(PLAY, false, light)?, icon(PLAY, true, light)?, icon(NEXT, false, light)?];
            // Kept for as long as the app runs, because Windows holds its address.
            let buttons: &'static Buttons = Box::leak(Box::new(Buttons { taskbar, icons, pressed, there: AtomicBool::new(false), now: Default::default() }));
            SetWindowSubclass(window, Some(told), 1, buttons as *const Buttons as usize).ok()?;
            // The window may already have its place on the taskbar.
            buttons.show(window);
            Ok(Self { buttons, window })
        }
    }

    pub fn show(&self, now: &Now) {
        *self.buttons.now.lock().unwrap() = now.clone();
        self.buttons.show(self.window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_the_signs() {
        // The middle of the play sign is filled, its corners are not.
        assert!(inside(PLAY, false, 0.5, 0.5) && !inside(PLAY, false, 0.8, 0.2) && !inside(PLAY, false, 0.1, 0.5));
        // The pause sign has a gap in the middle.
        assert!(inside(PLAY, true, 0.3, 0.5) && !inside(PLAY, true, 0.5, 0.5) && inside(PLAY, true, 0.7, 0.5));
        // Previous is next in a mirror.
        assert!(inside(NEXT, false, 0.8, 0.5) && inside(PREVIOUS, false, 0.2, 0.5) && !inside(PREVIOUS, false, 0.95, 0.5));
    }
}
