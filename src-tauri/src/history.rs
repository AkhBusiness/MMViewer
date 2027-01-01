//! What was played, newest first, and where each file was stopped, so that it goes on from there.
use pmm_common::store::Store;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const MOST: usize = 200;
/// A file goes on where it stopped only when that is this many seconds away from both of its ends.
/// Nearer to the start it begins again, and nearer to the end it counts as watched.
const FROM_START: f64 = 5.0;
const FROM_END: f64 = 10.0;

#[derive(Serialize, Deserialize)]
struct Entry {
    file: PathBuf,
    /// Seconds. 0 when there is nothing to go on from.
    at: f64,
    length: f64,
    /// Milliseconds since 1970.
    when: u64,
}

pub struct History {
    store: Store,
    entries: Vec<Entry>,
}

impl History {
    /// Kept in the app's own folder: %APPDATA%\<app>\history.json
    pub fn open(app: &str) -> Self {
        Self::from(Store::new(app, "history"))
    }

    fn from(store: Store) -> Self {
        let mut kept = store.load();
        let entries = serde_json::from_value(kept["files"].take()).unwrap_or_default();
        Self { store, entries }
    }

    fn save(&self) {
        let _ = self.store.save(&json!({ "files": self.entries }));
    }

    /// Where to go on in this file. None to begin at its start.
    pub fn place(&self, file: &Path) -> Option<f64> {
        self.entries.iter().find(|e| e.file == file).map(|e| e.at).filter(|at| *at > 0.0)
    }

    /// Writes down how far a file of this length has got. It becomes the newest one.
    pub fn keep(&mut self, file: &Path, at: f64, length: f64) {
        let at = if at < FROM_START || at > length - FROM_END { 0.0 } else { at };
        let when = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_millis() as u64);
        self.entries.retain(|e| e.file != file);
        self.entries.insert(0, Entry { file: file.to_owned(), at, length, when });
        self.entries.truncate(MOST);
        self.save();
    }

    pub fn file(&self, index: usize) -> Option<PathBuf> {
        self.entries.get(index).map(|e| e.file.clone())
    }

    pub fn files(&self) -> Vec<PathBuf> {
        self.entries.iter().map(|e| e.file.clone()).collect()
    }

    pub fn remove(&mut self, index: usize) -> Option<PathBuf> {
        let gone = (index < self.entries.len()).then(|| self.entries.remove(index).file);
        self.save();
        gone
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.save();
    }

    /// What the page shows. Folders stay in the app; the page gets the names.
    pub fn state(&self) -> Value {
        self.entries
            .iter()
            .map(|e| json!({ "name": e.file.file_name().unwrap_or(e.file.as_os_str()).to_string_lossy(), "at": e.at, "length": e.length, "when": e.when }))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goes_on_where_a_file_stopped() {
        let dir = std::env::temp_dir().join(format!("mmviewer-history-{}", std::process::id()));
        let mut history = History::from(Store::new(&dir.to_string_lossy(), "history"));
        let (film, song) = (Path::new("C:/a/film.mkv"), Path::new("C:/a/song.mp3"));
        history.keep(film, 600.0, 3600.0);
        history.keep(song, 3.0, 200.0);
        assert_eq!((history.place(film), history.place(song), history.place(Path::new("other"))), (Some(600.0), None, None));
        // Near its end a file counts as watched, and begins again the next time.
        history.keep(film, 3595.0, 3600.0);
        assert_eq!(history.place(film), None);
        assert_eq!(history.state()[0]["name"], "film.mkv");
        history.keep(song, 100.0, 200.0);
        drop(history);
        // It is still there after closing.
        let mut history = History::from(Store::new(&dir.to_string_lossy(), "history"));
        assert_eq!((history.place(song), history.files().len()), (Some(100.0), 2));
        assert_eq!(history.remove(0).as_deref(), Some(song));
        history.clear();
        assert!(history.files().is_empty());
        drop(history);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
