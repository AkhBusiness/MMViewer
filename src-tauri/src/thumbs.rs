//! Small pictures of a video at any time, for the preview over the seek bar. A second engine makes
//! them: it has no window and no sound, and decodes only the pictures it is asked for.
use crate::mpv::{Event, Frame, Mpv};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// How the second engine is set up: nothing shown, nothing heard, and as little work as possible.
const QUIET: &[(&str, &str)] = &[
    ("vo", "null"),
    ("ao", "null"),
    ("aid", "no"),
    ("sid", "no"),
    ("sub-auto", "no"),
    ("audio-display", "no"),
    ("pause", "yes"),
    ("idle", "yes"),
    ("keep-open", "yes"),
    ("config", "no"),
    ("terminal", "no"),
    ("osc", "no"),
    ("load-scripts", "no"),
    ("load-stats-overlay", "no"),
    ("load-console", "no"),
    ("load-osd-console", "no"),
    ("load-auto-profiles", "no"),
    ("load-select", "no"),
    ("load-positioning", "no"),
    ("load-commands", "no"),
    ("load-context-menu", "no"),
    ("input-default-bindings", "no"),
    ("stop-screensaver", "no"),
    ("ytdl", "no"),
    // Only the nearest full picture of the file is decoded, by the processor, a little rough but fast.
    ("hwdec", "no"),
    ("hr-seek", "no"),
    ("vd-lavc-fast", "yes"),
    ("vd-lavc-skiploopfilter", "all"),
    ("vd-lavc-threads", "2"),
    ("cache", "no"),
    ("demuxer-readahead-secs", "0"),
];

/// How wide a preview is, in dots.
const WIDE: usize = 240;

pub struct Thumbs {
    mpv: Mpv,
    /// The file the second engine has open.
    file: PathBuf,
}

impl Thumbs {
    pub fn new(dll: &Path) -> Option<Self> {
        Some(Self { mpv: Mpv::start(dll, QUIET, &[], false)?, file: PathBuf::new() })
    }

    /// Waits until the engine says `wanted`, but not longer than `most`. False when it did not, or
    /// when the file could not be opened.
    fn until(&self, wanted: fn(&Event) -> bool, most: Duration) -> bool {
        let start = Instant::now();
        while start.elapsed() < most {
            match self.mpv.wait_for(0.1) {
                Event::Failed | Event::Closed => return false,
                event if wanted(&event) => return true,
                _ => {}
            }
        }
        false
    }

    /// The picture of `file` nearest to this time: how wide and high it is, and four bytes for every
    /// dot (red, green, blue, solid). None for a file without a picture, or when it takes too long.
    pub fn at(&mut self, file: &Path, seconds: f64) -> Option<(usize, usize, Vec<u8>)> {
        if self.file != file {
            self.file = PathBuf::new();
            self.mpv.command(&["loadfile", &file.to_string_lossy()]);
            if !self.until(|event| matches!(event, Event::Loaded), Duration::from_secs(3)) {
                return None;
            }
            self.file = file.to_owned();
        }
        self.mpv.command(&["seek", &format!("{:.2}", seconds.max(0.0)), "absolute+keyframes"]);
        if !self.until(|event| matches!(event, Event::Shown), Duration::from_millis(1500)) {
            return None;
        }
        small(&self.mpv.frame()?)
    }
}

/// Makes a frame WIDE dots wide, by taking the nearest dot, and puts its colors in the order a page wants.
fn small(frame: &Frame) -> Option<(usize, usize, Vec<u8>)> {
    if frame.width == 0 || frame.height == 0 || frame.stride < frame.width * 4 || frame.pixels.len() < frame.stride * frame.height {
        return None;
    }
    let wide = WIDE.min(frame.width);
    let high = (frame.height * wide / frame.width).max(1);
    let mut dots = Vec::with_capacity(wide * high * 4);
    for row in 0..high {
        let from_row = row * frame.height / high * frame.stride;
        for column in 0..wide {
            let from = from_row + column * frame.width / wide * 4;
            // The engine gives blue, green, red.
            dots.extend([frame.pixels[from + 2], frame.pixels[from + 1], frame.pixels[from], 255]);
        }
    }
    Some((wide, high, dots))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_a_frame_small() {
        // 480 dots wide and 2 high, every dot blue 1, green 2, red 3.
        let frame = Frame { width: 480, height: 2, stride: 480 * 4, pixels: [1u8, 2, 3, 0].repeat(480 * 2) };
        let (wide, high, dots) = small(&frame).unwrap();
        assert_eq!((wide, high, dots.len()), (240, 1, 240 * 4));
        assert_eq!(&dots[..4], [3, 2, 1, 255]);
        // A frame that is already small stays as wide as it is.
        assert_eq!(small(&Frame { width: 100, height: 50, stride: 400, pixels: vec![0; 400 * 50] }).unwrap().0, 100);
    }
}
