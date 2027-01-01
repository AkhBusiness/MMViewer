//! The list of files to play: what is in it, which one is playing, and which one comes next.
use serde_json::{json, Value};
use std::{
    cmp::Ordering,
    fs, io,
    path::{Path, PathBuf},
};

// The setup offers MMViewer for the same files: keep `installer.nsh` in step with these.
pub const VIDEO: &[&str] = &[
    "mp4", "mkv", "webm", "avi", "mov", "wmv", "flv", "m4v", "mpg", "mpeg", "ts", "m2ts", "mts", "3gp", "ogv", "vob", "divx", "asf", "rm",
    "rmvb", "f4v",
];
pub const AUDIO: &[&str] = &["mp3", "m4a", "aac", "flac", "wav", "ogg", "opus", "wma", "mka", "aiff", "ape", "ac3", "dts", "amr"];
pub const LISTS: &[&str] = &["m3u8", "m3u"];
pub const SUBS: &[&str] = &["srt", "ass", "ssa", "vtt", "sub", "idx", "sup", "smi"];

/// A folder gives at most this many files, and is searched this many folders deep.
const MOST: usize = 5000;
const DEEP: u8 = 6;

fn is_one_of(file: &Path, kinds: &[&str]) -> bool {
    file.extension().and_then(|e| e.to_str()).is_some_and(|e| kinds.contains(&e.to_ascii_lowercase().as_str()))
}

pub fn is_subtitle(file: &Path) -> bool {
    file.is_file() && is_one_of(file, SUBS)
}

fn is_media(file: &Path) -> bool {
    is_one_of(file, VIDEO) || is_one_of(file, AUDIO)
}

/// The order people expect: "Part 2" before "Part 10", and capital letters do not matter.
fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let number = |text: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut digits = String::new();
                    while let Some(d) = text.next_if(char::is_ascii_digit) {
                        digits.push(d);
                    }
                    digits.trim_start_matches('0').to_owned()
                };
                let (x, y) = (number(&mut a), number(&mut b));
                // Without leading zeros, the longer number is the bigger one.
                match x.len().cmp(&y.len()).then_with(|| x.cmp(&y)) {
                    Ordering::Equal => {}
                    different => return different,
                }
            }
            (Some(x), Some(y)) => {
                match x.to_lowercase().cmp(y.to_lowercase()) {
                    Ordering::Equal => {}
                    different => return different,
                }
                a.next();
                b.next();
            }
        }
    }
}

fn by_name(files: &mut [PathBuf]) {
    let name = |file: &PathBuf| file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    files.sort_by(|a, b| natural(&name(a), &name(b)));
}

/// The video and audio files of a folder, and of the folders inside it.
fn media_in(folder: &Path, deep: u8, found: &mut Vec<PathBuf>) {
    let mut inside: Vec<PathBuf> = fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
    by_name(&mut inside);
    let (folders, files): (Vec<_>, Vec<_>) = inside.into_iter().partition(|path| path.is_dir());
    found.extend(files.into_iter().filter(|file| is_media(file)));
    for folder in folders {
        if deep > 0 && found.len() < MOST {
            media_in(&folder, deep - 1, found);
        }
    }
    found.truncate(MOST);
}

/// The files a saved playlist names that are still there. Links are left out.
fn read_list(list: &Path) -> Vec<PathBuf> {
    let text = fs::read(list).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    let folder = list.parent().unwrap_or(Path::new(""));
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#') && !line.contains("://"))
        .map(|line| folder.join(line))
        .filter(|file| file.is_file())
        .take(MOST)
        .collect()
}

/// Saves a playlist as M3U, which other players read too.
pub fn write_list(list: &Path, files: &[PathBuf]) -> io::Result<()> {
    let lines: Vec<String> = files.iter().map(|file| file.to_string_lossy().into_owned()).collect();
    fs::write(list, format!("#EXTM3U\r\n{}\r\n", lines.join("\r\n")))
}

/// What the chosen files, folders and playlists stand for, and where to start playing. A single
/// video or audio file chosen by itself brings the other files of its folder along, so that the
/// next one plays when it ends.
pub fn gather(chosen: &[PathBuf], by_itself: bool) -> (Vec<PathBuf>, usize) {
    if let ([one], true) = (chosen, by_itself) {
        if one.is_file() && !is_one_of(one, LISTS) {
            let mut beside = Vec::new();
            if let Some(folder) = one.parent() {
                media_in(folder, 0, &mut beside);
            }
            return match beside.iter().position(|file| file == one) {
                Some(place) => (beside, place),
                // Not a kind MMViewer knows, or a folder that cannot be read: only the file itself.
                None => (vec![one.clone()], 0),
            };
        }
    }
    let mut files = Vec::new();
    for path in chosen {
        if path.is_dir() {
            media_in(path, DEEP, &mut files);
        } else if is_one_of(path, LISTS) {
            files.extend(read_list(path));
        } else if path.is_file() {
            files.push(path.clone());
        }
    }
    files.truncate(MOST);
    (files, 0)
}

#[derive(Default)]
pub struct Playlist {
    pub files: Vec<PathBuf>,
    pub now: Option<usize>,
    /// "off", "all" or "one".
    pub repeat: String,
    pub shuffle: bool,
    /// The files in the mixed order, when shuffle is on.
    mixed: Vec<usize>,
    luck: u64,
}

impl Playlist {
    pub fn new(repeat: Option<String>, shuffle: bool) -> Self {
        let repeat = repeat.filter(|r| r == "all" || r == "one").unwrap_or_else(|| "off".into());
        let luck = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |t| t.as_nanos() as u64) | 1;
        Self { repeat, shuffle, luck, ..Self::default() }
    }

    /// What the page shows. Folders stay in the app; the page gets the names.
    pub fn state(&self) -> Value {
        let names: Vec<String> = self.files.iter().map(|f| f.file_name().unwrap_or(f.as_os_str()).to_string_lossy().into_owned()).collect();
        json!({ "names": names, "now": self.now, "repeat": self.repeat, "shuffle": self.shuffle })
    }

    /// A new mixed order, beginning with the file that is playing.
    pub fn mix(&mut self) {
        self.mixed = (0..self.files.len()).collect();
        for last in (1..self.mixed.len()).rev() {
            // A small generator of chance (xorshift). Nothing here needs better.
            self.luck ^= self.luck << 13;
            self.luck ^= self.luck >> 7;
            self.luck ^= self.luck << 17;
            self.mixed.swap(last, (self.luck % (last as u64 + 1)) as usize);
        }
        if let Some(place) = self.now.and_then(|now| self.mixed.iter().position(|&i| i == now)) {
            self.mixed.swap(0, place);
        }
    }

    pub fn replace(&mut self, files: Vec<PathBuf>, start: usize) {
        self.now = (start < files.len()).then_some(start);
        self.files = files;
        self.mix();
    }

    pub fn add(&mut self, files: Vec<PathBuf>) {
        self.files.extend(files);
        self.files.truncate(MOST);
        self.mix();
    }

    /// The file after or before the one playing, in the order in use. At the end it starts again
    /// only when everything repeats.
    pub fn beside(&mut self, forward: bool) -> Option<usize> {
        let count = self.files.len();
        let now = self.now?;
        let again = self.repeat == "all";
        if !self.shuffle {
            return match (forward, now) {
                (true, n) if n + 1 < count => Some(n + 1),
                (true, _) => again.then_some(0),
                (false, 0) => again.then(|| count - 1),
                (false, n) => Some(n - 1),
            };
        }
        let place = self.mixed.iter().position(|&i| i == now)?;
        match (forward, place) {
            (true, p) if p + 1 < count => Some(self.mixed[p + 1]),
            (true, _) if again => {
                // Every round in another order.
                self.now = None;
                self.mix();
                self.now = Some(now);
                self.mixed.first().copied()
            }
            (false, p) if p > 0 => Some(self.mixed[p - 1]),
            _ => None,
        }
    }

    /// Takes a file out of the list. True when it was the one playing.
    pub fn remove(&mut self, index: usize) -> bool {
        if index >= self.files.len() {
            return false;
        }
        self.files.remove(index);
        let was_playing = self.now == Some(index);
        self.now = match self.now {
            Some(now) if now > index => Some(now - 1),
            Some(now) if now == index => None,
            other => other,
        };
        self.mix();
        was_playing
    }

    /// Moves a file to another place in the list. `to` is its place once it is there.
    pub fn shift(&mut self, from: usize, to: usize) {
        let count = self.files.len();
        if from >= count || to >= count || from == to {
            return;
        }
        let playing = self.now.map(|now| self.files[now].clone());
        let file = self.files.remove(from);
        self.files.insert(to, file);
        // Two equal files in the list are rare; the first of them then counts as the one playing.
        self.now = playing.and_then(|playing| {
            let follows = |index: usize| if index == from { to } else if from < index && index <= to { index - 1 } else if to <= index && index < from { index + 1 } else { index };
            self.now.map(follows).filter(|&index| self.files[index] == playing)
        });
        self.mix();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_as_people_expect() {
        let mut names = vec!["Part 10.mp4", "part 2.mp4", "Part 1.mp4", "b.mp3", "A.mp3", "Part 02b.mp4"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["A.mp3", "b.mp3", "Part 1.mp4", "part 2.mp4", "Part 02b.mp4", "Part 10.mp4"]);
    }

    fn list(count: usize, now: usize) -> Playlist {
        let mut list = Playlist::new(None, false);
        list.replace((0..count).map(|i| PathBuf::from(format!("{i}.mp4"))).collect(), now);
        list
    }

    #[test]
    fn goes_to_the_next_and_stops_at_the_end() {
        let mut l = list(3, 1);
        assert_eq!((l.beside(true), l.beside(false)), (Some(2), Some(0)));
        l.now = Some(2);
        assert_eq!(l.beside(true), None);
        l.repeat = "all".into();
        assert_eq!(l.beside(true), Some(0));
        l.now = Some(0);
        assert_eq!(l.beside(false), Some(2));
    }

    #[test]
    fn mixed_order_plays_every_file_once() {
        let mut l = list(20, 7);
        l.shuffle = true;
        l.mix();
        let mut played = vec![7];
        while let Some(next) = l.beside(true) {
            l.now = Some(next);
            played.push(next);
        }
        played.sort_unstable();
        assert_eq!(played, (0..20).collect::<Vec<_>>());
    }

    #[test]
    fn keeps_the_playing_file_when_the_list_changes() {
        let mut l = list(5, 3);
        l.shift(0, 4);
        assert_eq!((l.now, l.files[4].to_str()), (Some(2), Some("0.mp4")));
        l.shift(2, 0);
        assert_eq!(l.now, Some(0));
        assert!(!l.remove(4));
        assert_eq!(l.now, Some(0));
        assert!(l.remove(0));
        assert_eq!((l.now, l.files.len()), (None, 3));
    }

    #[test]
    fn saves_and_opens_a_list() {
        let folder = std::env::temp_dir().join(format!("mmviewer-test-{}", std::process::id()));
        fs::create_dir_all(folder.join("inside")).unwrap();
        for name in ["2.mp3", "10.mp3", "1.mp3", "notes.txt", "inside/a.mkv"] {
            fs::write(folder.join(name), b"").unwrap();
        }
        let (files, start) = gather(&[folder.clone()], true);
        let names: Vec<_> = files.iter().map(|f| f.file_name().unwrap().to_str().unwrap()).collect();
        assert_eq!((names, start), (vec!["1.mp3", "2.mp3", "10.mp3", "a.mkv"], 0));
        // One file chosen by itself brings its folder along, but not the folders inside.
        let (beside, start) = gather(&[folder.join("10.mp3")], true);
        assert_eq!((beside.len(), start), (3, 2));
        assert_eq!(gather(&[folder.join("10.mp3")], false).0.len(), 1);
        let saved = folder.join("list.m3u8");
        write_list(&saved, &files).unwrap();
        fs::write(folder.join("other.m3u"), "#EXTM3U\n2.mp3\nhttps://example.com/a.mp4\ngone.mp3\n").unwrap();
        assert_eq!(gather(&[saved], true).0, files);
        assert_eq!(gather(&[folder.join("other.m3u")], true).0, vec![folder.join("2.mp3")]);
        fs::remove_dir_all(folder).unwrap();
    }
}
