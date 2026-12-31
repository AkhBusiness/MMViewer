//! The black area the video is drawn in. It is a small window of its own, under the page, so the page's
//! buttons can lie over the video. The page says where it goes.
use std::ffi::c_void;

type Procedure = unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> isize;

#[repr(C)]
struct Class {
    style: u32,
    procedure: Procedure,
    class_extra: i32,
    window_extra: i32,
    program: *mut c_void,
    icon: *mut c_void,
    cursor: *mut c_void,
    background: *mut c_void,
    menu: *const u16,
    name: *const u16,
}

#[link(name = "gdi32")]
extern "system" {
    fn GetStockObject(which: i32) -> *mut c_void;
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(class: *const Class) -> u16;
    fn DefWindowProcW(window: *mut c_void, message: u32, more: usize, extra: isize) -> isize;
    fn CreateWindowExW(
        more: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32, width: i32, height: i32,
        parent: *mut c_void, menu: *mut c_void, program: *mut c_void, extra: *mut c_void,
    ) -> *mut c_void;
    fn SetWindowPos(window: *mut c_void, after: *mut c_void, x: i32, y: i32, width: i32, height: i32, flags: u32) -> i32;
}

const CHILD: u32 = 0x4000_0000;
const VISIBLE: u32 = 0x1000_0000;
const CLIP_CHILDREN: u32 = 0x0200_0000;
const BLACK_BRUSH: i32 = 4;
const UNDER_THE_PAGE: *mut c_void = 1 as *mut c_void;
const KEEP_FOCUS: u32 = 0x10;

pub struct Stage(*mut c_void);

// SAFETY: only a window's number is kept, and Windows takes it from any thread.
unsafe impl Send for Stage {}
unsafe impl Sync for Stage {}

impl Stage {
    /// Made on the window's own thread, inside the app's window.
    pub fn new(parent: *mut c_void) -> Option<Self> {
        let name: Vec<u16> = "MMViewerStage\0".encode_utf16().collect();
        let none = std::ptr::null_mut();
        // SAFETY: the name ends with a zero and outlives both calls, the window does nothing of its own
        // (Windows' standard handling), and `parent` is the app's window.
        let window = unsafe {
            let class = Class {
                style: 0,
                procedure: DefWindowProcW,
                class_extra: 0,
                window_extra: 0,
                program: none,
                icon: none,
                cursor: none,
                background: GetStockObject(BLACK_BRUSH),
                menu: std::ptr::null(),
                name: name.as_ptr(),
            };
            RegisterClassW(&class);
            CreateWindowExW(0, name.as_ptr(), std::ptr::null(), CHILD | VISIBLE | CLIP_CHILDREN, 0, 0, 0, 0, parent, none, none, none)
        };
        (!window.is_null()).then_some(Self(window))
    }

    /// The window's number, as the engine wants it.
    pub fn id(&self) -> String {
        (self.0 as usize).to_string()
    }

    /// In screen dots, counted from the top left of the app's window.
    pub fn place(&self, x: i32, y: i32, width: i32, height: i32) {
        // SAFETY: Windows checks the number itself.
        unsafe { SetWindowPos(self.0, UNDER_THE_PAGE, x, y, width.max(0), height.max(0), KEEP_FOCUS) };
    }
}
