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
    fn ShowWindow(window: *mut c_void, how: i32) -> i32;
    fn SetWindowPos(window: *mut c_void, after: *mut c_void, x: i32, y: i32, width: i32, height: i32, flags: u32) -> i32;
    fn GetWindowLongPtrW(window: *mut c_void, which: i32) -> isize;
    fn SetWindowLongPtrW(window: *mut c_void, which: i32, value: isize) -> isize;
}

const HIDDEN: u32 = 0;
const MAXIMIZED: u32 = 3;
const RESTORE_TO_MAXIMIZED: u32 = 2;

fn empty() -> Placement {
    Placement { length: std::mem::size_of::<Placement>() as u32, min: [-1; 2], max: [-1; 2], ..Default::default() }
}

/// Puts a window that is not shown yet where it was the last time. Windows itself moves it back into
/// view when the screen it was on is gone. Maximizing shows the window and brings it to the front,
/// so a test leaves that out.
pub fn set_place(window: *mut c_void, text: &str, may_maximize: bool) {
    let Some((normal, maximized)) = read_place(text) else { return };
    let placement = Placement { show: if maximized && may_maximize { MAXIMIZED } else { HIDDEN }, normal, ..empty() };
    // SAFETY: the window was just made, and `length` is the size of the struct.
    unsafe { SetWindowPlacement(window, &placement) };
}

/// Shows the window behind all others, and without taking the keyboard. For tests, which run while
/// the owner is using the PC.
pub fn show_behind(window: *mut c_void) {
    const WITHOUT_FOCUS: i32 = 4;
    const BEHIND: *mut c_void = 1 as *mut c_void;
    const SAME_PLACE_AND_SIZE_NO_FOCUS: u32 = 0x1 | 0x2 | 0x10;
    const MORE_STYLE: i32 = -20;
    const NEVER_ACTIVE: isize = 0x0800_0000;
    // SAFETY: the window was just made by this app.
    unsafe {
        // Windows then never makes it the active window, whatever happens around it.
        SetWindowLongPtrW(window, MORE_STYLE, GetWindowLongPtrW(window, MORE_STYLE) | NEVER_ACTIVE);
        ShowWindow(window, WITHOUT_FOCUS);
        SetWindowPos(window, BEHIND, 0, 0, 0, 0, SAME_PLACE_AND_SIZE_NO_FOCUS);
    }
}

/// Where the window is now, as text for the settings file.
pub fn place(window: &tauri::Window) -> Option<String> {
    let mut now = empty();
    // SAFETY: the window is still open, and `length` is the size of the struct.
    if unsafe { GetWindowPlacement(window.hwnd().ok()?.0, &mut now) } == 0 {
        return None;
    }
    let maximized = now.show == MAXIMIZED || (window.is_minimized().ok()? && now.flags & RESTORE_TO_MAXIMIZED != 0);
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
