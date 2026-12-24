//! Reading parts of book files on request. The reader asks for the bytes it
//! needs (a zip's index, one chapter, one PDF page) instead of copying a whole
//! book, some of them over 100 MB, into the window before showing anything.
//!
//! The last few files stay open between reads, then are closed, so Windows
//! never finds one still open when a book is removed or the library moves.
use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::os::windows::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const IDLE: Duration = Duration::from_secs(8);
const MAX_OPEN: usize = 6;

struct Entry {
    file: Arc<File>,
    size: u64,
    used: Instant,
}

#[derive(Default)]
pub struct BookFiles {
    open: Mutex<HashMap<PathBuf, Entry>>,
}

impl BookFiles {
    fn get(&self, path: &Path) -> io::Result<(Arc<File>, u64)> {
        let mut open = self.open.lock().unwrap();
        if !open.contains_key(path) {
            if open.len() >= MAX_OPEN {
                if let Some(oldest) = open.iter().min_by_key(|(_, e)| e.used).map(|(p, _)| p.clone()) {
                    open.remove(&oldest);
                }
            }
            let file = File::open(path)?;
            let size = file.metadata()?.len();
            open.insert(path.to_path_buf(), Entry { file: Arc::new(file), size, used: Instant::now() });
        }
        let e = open.get_mut(path).unwrap();
        e.used = Instant::now();
        Ok((e.file.clone(), e.size))
    }

    pub fn size(&self, path: &Path) -> io::Result<u64> {
        self.get(path).map(|(_, size)| size)
    }

    /// Bytes [start, end) of a file; without an end, the rest of it.
    pub fn read(&self, path: &Path, start: u64, end: Option<u64>) -> io::Result<Vec<u8>> {
        let (file, size) = self.get(path)?;
        let start = start.min(size);
        let end = end.unwrap_or(size).clamp(start, size);
        let mut buf = vec![0; (end - start) as usize];
        let mut got = 0;
        while got < buf.len() {
            match file.seek_read(&mut buf[got..], start + got as u64) {
                Ok(0) => break,
                Ok(n) => got += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        buf.truncate(got);
        Ok(buf)
    }

    pub fn close(&self, path: &Path) {
        self.open.lock().unwrap().remove(path);
    }

    pub fn close_all(&self) {
        self.open.lock().unwrap().clear();
    }

    /// Closes files nobody has read from in a while.
    pub fn close_idle(&self) {
        self.open.lock().unwrap().retain(|_, e| e.used.elapsed() < IDLE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_any_part_of_a_file_and_lets_go_of_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("book.epub");
        std::fs::write(&path, b"0123456789").unwrap();
        let files = BookFiles::default();
        assert_eq!(files.size(&path).unwrap(), 10);
        assert_eq!(files.read(&path, 2, Some(5)).unwrap(), b"234");
        assert_eq!(files.read(&path, 7, None).unwrap(), b"789");
        assert_eq!(files.read(&path, 8, Some(99)).unwrap(), b"89");
        assert_eq!(files.read(&path, 20, Some(30)).unwrap(), b"");
        files.close(&path);
        std::fs::remove_file(&path).unwrap();
        assert!(files.read(&path, 0, None).is_err());
    }

    #[test]
    fn keeps_only_a_few_files_open() {
        let dir = tempfile::tempdir().unwrap();
        let files = BookFiles::default();
        for i in 0..10 {
            let path = dir.path().join(format!("{i}"));
            std::fs::write(&path, [i]).unwrap();
            assert_eq!(files.read(&path, 0, None).unwrap(), [i]);
        }
        assert_eq!(files.open.lock().unwrap().len(), MAX_OPEN);
    }
}
