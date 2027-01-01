//! A picture of the video as it is shown right now: its file name, and the copy for other programs.
use crate::mpv::Frame;
use std::{
    ffi::c_void,
    path::{Path, PathBuf},
};

/// A name that says which video the picture is from and where in it, and that is not taken yet:
/// "Holiday 0-12-34.png", then "Holiday 0-12-34 (2).png".
pub fn file_for(folder: &Path, video: &str, at: f64) -> PathBuf {
    let stem = Path::new(video).file_stem().map(|s| s.to_string_lossy().into_owned()).filter(|s| !s.is_empty()).unwrap_or_else(|| "MMViewer".into());
    let at = at.max(0.0) as u64;
    let name = format!("{stem} {}-{:02}-{:02}", at / 3600, at / 60 % 60, at % 60);
    let mut file = folder.join(format!("{name}.png"));
    let mut count = 2;
    while file.exists() {
        file = folder.join(format!("{name} ({count}).png"));
        count += 1;
    }
    file
}

/// The picture in the form Windows' clipboard takes (a "DIB"): a header of 40 bytes, then the rows
/// from the bottom one up, four bytes for every dot.
pub fn as_dib(frame: &Frame) -> Option<Vec<u8>> {
    let (width, height) = (frame.width, frame.height);
    if width == 0 || height == 0 || frame.stride < width * 4 || frame.pixels.len() < frame.stride * height {
        return None;
    }
    let mut dib = Vec::with_capacity(40 + width * height * 4);
    for number in [40, width as u32, height as u32] {
        dib.extend(number.to_le_bytes());
    }
    dib.extend(1u16.to_le_bytes()); // one plane
    dib.extend(32u16.to_le_bytes()); // bits for every dot
    dib.extend(0u32.to_le_bytes()); // not compressed
    dib.extend(((width * height * 4) as u32).to_le_bytes());
    dib.extend([0u8; 16]);
    for row in (0..height).rev() {
        let start = row * frame.stride;
        dib.extend(&frame.pixels[start..start + width * 4]);
    }
    // The fourth byte of every dot is unused in a video picture. Some programs read it as
    // "see-through", so it is set to "solid".
    for dot in dib[40..].chunks_exact_mut(4) {
        dot[3] = 255;
    }
    Some(dib)
}

#[link(name = "user32")]
extern "system" {
    fn OpenClipboard(owner: *mut c_void) -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(kind: u32, data: *mut c_void) -> *mut c_void;
    fn CloseClipboard() -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GlobalAlloc(flags: u32, size: usize) -> *mut c_void;
    fn GlobalLock(memory: *mut c_void) -> *mut c_void;
    fn GlobalUnlock(memory: *mut c_void) -> i32;
    fn GlobalFree(memory: *mut c_void) -> *mut c_void;
}

const MOVEABLE: u32 = 2;
const DIB: u32 = 8;

/// Puts the picture on the clipboard, in place of what was there. False when Windows did not take it.
pub fn copy(dib: &[u8]) -> bool {
    // SAFETY: the memory is as big as the picture and is filled before Windows gets it. Once
    // Windows has taken it, it is Windows' own; until then it is freed here.
    unsafe {
        let memory = GlobalAlloc(MOVEABLE, dib.len());
        if memory.is_null() {
            return false;
        }
        let place = GlobalLock(memory);
        if place.is_null() {
            GlobalFree(memory);
            return false;
        }
        std::ptr::copy_nonoverlapping(dib.as_ptr(), place.cast::<u8>(), dib.len());
        GlobalUnlock(memory);
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            GlobalFree(memory);
            return false;
        }
        EmptyClipboard();
        let taken = !SetClipboardData(DIB, memory).is_null();
        if !taken {
            GlobalFree(memory);
        }
        CloseClipboard();
        taken
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_a_picture_after_its_video_and_time() {
        let folder = std::env::temp_dir().join(format!("mmviewer-picture-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let first = file_for(&folder, "Holiday in Rome.mkv", 754.9);
        assert_eq!(first.file_name().unwrap(), "Holiday in Rome 0-12-34.png");
        std::fs::write(&first, b"").unwrap();
        assert_eq!(file_for(&folder, "Holiday in Rome.mkv", 754.0).file_name().unwrap(), "Holiday in Rome 0-12-34 (2).png");
        assert_eq!(file_for(&folder, "", 3725.0).file_name().unwrap(), "MMViewer 1-02-05.png");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn turns_a_frame_into_a_clipboard_picture() {
        // Two dots wide, two rows, with two unused bytes at the end of every row.
        let pixels = vec![1, 2, 3, 0, 4, 5, 6, 0, 9, 9, 7, 8, 9, 0, 10, 11, 12, 0, 9, 9];
        let dib = as_dib(&Frame { width: 2, height: 2, stride: 10, pixels }).unwrap();
        assert_eq!(dib.len(), 40 + 16);
        assert_eq!(&dib[..12], [40, 0, 0, 0, 2, 0, 0, 0, 2, 0, 0, 0]);
        // The bottom row comes first, and every dot is solid.
        assert_eq!(&dib[40..], [7, 8, 9, 255, 10, 11, 12, 255, 1, 2, 3, 255, 4, 5, 6, 255]);
        assert!(as_dib(&Frame { width: 2, height: 2, stride: 10, pixels: vec![0; 5] }).is_none());
    }
}
