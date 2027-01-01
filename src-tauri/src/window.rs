//! The window outside the page: its theme and its place on the screen.
use std::ffi::c_void;
use tauri::Theme;

pub fn theme(name: Option<&str>) -> Option<Theme> {
    match name {
        Some("light") => Some(Theme::Light),
        Some("dark") => Some(Theme::Dark),
        _ => None, // the same as Windows
    }
}

/// Left, top, right and bottom while not maximized, and whether it is maximized.
type Place = ([i32; 4], bool);

fn read_place(text: &str) -> Option<Place> {
    let n: Vec<i32> = text.split(',').map(|n| n.parse().ok()).collect::<Option<_>>()?;
    let &[left, top, right, bottom, maximized] = &n[..] else { return None };
    let fits = |a: i32, b: i32| (100..20000).contains(&(i64::from(b) - i64::from(a)));
    (fits(left, right) && fits(top, bottom)).then_some(([left, top, right, bottom], maximized == 1))
}

#[repr(C)]
#[derive(Default)]
struct Placement {
    length: u32,
    flags: u32,
    show: u32,
    min: [i32; 2],
    max: [i32; 2],
    normal: [i32; 4],
}

#[link(name = "user32")]
extern "system" {
    fn GetWindowPlacement(window: *mut c_void, placement: *mut Placement) -> i32;
    fn SetWindowPlacement(window: *mut c_void, placement: *const Placement) -> i32;
    fn GetThreadDesktop(thread: u32) -> *mut c_void;
    fn GetUserObjectInformationW(object: *mut c_void, which: i32, into: *mut c_void, size: u32, needed: *mut u32) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThreadId() -> u32;
}

const HIDDEN: u32 = 0;
const MAXIMIZED: u32 = 3;
const RESTORE_TO_MAXIMIZED: u32 = 2;

fn empty() -> Placement {
    Placement { length: std::mem::size_of::<Placement>() as u32, min: [-1; 2], max: [-1; 2], ..Default::default() }
}

/// Puts a window that is not shown yet where it was the last time. Windows itself moves it back into
/// view when the screen it was on is gone.
pub fn set_place(window: *mut c_void, text: &str) {
    let Some((normal, maximized)) = read_place(text) else { return };
    let placement = Placement { show: if maximized { MAXIMIZED } else { HIDDEN }, normal, ..empty() };
    // SAFETY: the window was just made, and `length` is the size of the struct.
    unsafe { SetWindowPlacement(window, &placement) };
}

/// Puts a window that is showing back where it was, without bringing it to the front.
pub fn put_back(window: *mut c_void, text: &str) {
    const WITHOUT_FOCUS: u32 = 4;
    let Some((normal, maximized)) = read_place(text) else { return };
    let placement = Placement { show: if maximized { MAXIMIZED } else { WITHOUT_FOCUS }, normal, ..empty() };
    // SAFETY: the window is open, and `length` is the size of the struct.
    unsafe { SetWindowPlacement(window, &placement) };
}

/// Whether this program runs on the desktop the owner sees and works on. Tests run on a desktop of
/// their own (see common/testing), which has another name.
pub fn on_owner_desktop() -> bool {
    const NAME: i32 = 2;
    let mut name = [0u16; 64];
    let mut needed = 0u32;
    // SAFETY: the size given is that of `name` in bytes, and Windows ends the name with a zero.
    let known = unsafe { GetUserObjectInformationW(GetThreadDesktop(GetCurrentThreadId()), NAME, name.as_mut_ptr().cast(), 128, &mut needed) } != 0;
    let name = String::from_utf16_lossy(&name);
    !known || name.trim_end_matches('\0').eq_ignore_ascii_case("Default")
}

/// Where the window is now, as text for the settings file.
pub fn place(window: *mut c_void, minimized: bool) -> Option<String> {
    let mut now = empty();
    // SAFETY: the window is still open, and `length` is the size of the struct.
    if unsafe { GetWindowPlacement(window, &mut now) } == 0 {
        return None;
    }
    let maximized = now.show == MAXIMIZED || (minimized && now.flags & RESTORE_TO_MAXIMIZED != 0);
    let [left, top, right, bottom] = now.normal;
    Some(format!("{left},{top},{right},{bottom},{}", u8::from(maximized)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_places() {
        assert_eq!(read_place("-1200,40,-440,680,1"), Some(([-1200, 40, -440, 680], true)));
        for bad in ["", "1,2,3", "0,0,5,5,0", "0,0,a,700,0", "700,0,0,700,0", "-2147483648,0,2147483647,700,0"] {
            assert_eq!(read_place(bad), None, "{bad}");
        }
    }
}
