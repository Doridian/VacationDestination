//! The free data (`docs/free-data.md`): a zip that `tools/free-data/build.py`
//! makes, with everything the game reads from its CD, in German and
//! English. A [`View`] of it in one language is mounted ([`fs::mount`])
//! as the game's folder.
//!
//! German is at the zip's root; what differs in English is below `EN/`
//! and goes over it. Names are upper case and found in any case.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read, Seek};
use std::sync::{Arc, Mutex, PoisonError};

use zip::ZipArchive;

use crate::fs::{self, Kind};

/// Every free data zip has this file, which says what it is.
const MARKER: &str = "FREEDATA.TXT";
/// The folder of what differs in English.
const ENGLISH: &str = "EN/";

/// Where the zip's bytes are: a file, or memory in the browser.
pub trait Bytes: Read + Seek + Send {}
impl<T: Read + Seek + Send> Bytes for T {}

/// The zip, opened.
pub struct FreeData {
    archive: Mutex<ZipArchive<Box<dyn Bytes>>>,
    /// Each file's number in the archive, by its path in upper case.
    files: BTreeMap<String, usize>,
}

impl FreeData {
    /// Opens the zip.
    ///
    /// # Errors
    /// If it isn't one, or not the free data's.
    pub fn open(bytes: Box<dyn Bytes>) -> Result<Arc<FreeData>, String> {
        let archive = ZipArchive::new(bytes).map_err(|e| e.to_string())?;
        let files: BTreeMap<String, usize> = (0..archive.len())
            .filter_map(|i| Some((archive.name_for_index(i)?.ok()?.to_ascii_uppercase(), i)))
            .filter(|(name, _)| !name.ends_with('/'))
            .collect();
        if !files.contains_key(MARKER) {
            return Err(format!("it has no {MARKER}"));
        }
        Ok(Arc::new(FreeData {
            archive: Mutex::new(archive),
            files,
        }))
    }

    /// Opens the zip at `path`.
    ///
    /// # Errors
    /// As [`FreeData::open`], and if the file can't be opened.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open_file(path: &std::path::Path) -> Result<Arc<FreeData>, String> {
        let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        FreeData::open(Box::new(io::BufReader::new(file)))
    }

    /// The game's folder in English or German.
    #[must_use]
    pub fn view(self: &Arc<Self>, english: bool) -> View {
        let mut files = BTreeMap::new();
        for (name, &i) in &self.files {
            match name.strip_prefix(ENGLISH) {
                Some(over) if english => {
                    files.insert(over.to_owned(), i);
                }
                Some(_) => {}
                // (`EN/…` sorts among the others: it may be there already)
                None => {
                    files.entry(name.clone()).or_insert(i);
                }
            }
        }
        View {
            data: Arc::clone(self),
            files,
        }
    }
}

/// Whether the file at `path` is a zip (the free data) rather than a CD
/// image.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn is_zip(path: &std::path::Path) -> bool {
    let mut magic = [0; 4];
    std::fs::File::open(path).is_ok_and(|mut f| f.read_exact(&mut magic).is_ok()) && magic == *b"PK\x03\x04"
}

/// The free data in one language ([`FreeData::view`]).
pub struct View {
    data: Arc<FreeData>,
    files: BTreeMap<String, usize>,
}

fn not_found(path: &str) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, format!("{path}: not found"))
}

impl View {
    /// The files below the directory `path` (upper case), relative to it.
    fn below<'a>(&'a self, path: &str) -> impl Iterator<Item = &'a str> {
        let prefix = if path.is_empty() {
            String::new()
        } else {
            format!("{path}/")
        };
        self.files.keys().filter_map(move |n| n.strip_prefix(&prefix))
    }
}

impl fs::Source for View {
    fn read(&self, path: &str) -> io::Result<Vec<u8>> {
        let i = *self
            .files
            .get(&path.to_ascii_uppercase())
            .ok_or_else(|| not_found(path))?;
        let mut archive = self.data.archive.lock().unwrap_or_else(PoisonError::into_inner);
        let mut file = archive.by_index(i).map_err(io::Error::other)?;
        let mut out = Vec::new();
        file.read_to_end(&mut out)?;
        Ok(out)
    }

    fn kind(&self, path: &str) -> Option<Kind> {
        let path = path.to_ascii_uppercase();
        if self.files.contains_key(&path) {
            Some(Kind::File)
        } else {
            self.below(&path).next().map(|_| Kind::Dir)
        }
    }

    fn list(&self, path: &str) -> io::Result<Vec<(String, Kind)>> {
        let entries: BTreeSet<(String, bool)> = self
            .below(&path.to_ascii_uppercase())
            .map(|n| match n.split_once('/') {
                Some((dir, _)) => (dir.to_owned(), true),
                None => (n.to_owned(), false),
            })
            .collect();
        if entries.is_empty() {
            return Err(not_found(path));
        }
        Ok(entries
            .into_iter()
            .map(|(name, dir)| (name, if dir { Kind::Dir } else { Kind::File }))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs::Source;
    use std::io::{Cursor, Write};

    fn zipped(files: &[(&str, &str)]) -> Box<dyn Bytes> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, text) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        Box::new(zip.finish().unwrap())
    }

    #[test]
    fn languages() {
        let data = FreeData::open(zipped(&[
            ("DATA/A.DAT", "both"),
            ("EN/TEXTE/START.TXT", "Start"),
            ("EN/TEXTE/ONLY.TXT", "English"),
            ("FREEDATA.TXT", ""),
            ("TEXTE/START.TXT", "Los"),
        ]))
        .unwrap();
        let (de, en) = (data.view(false), data.view(true));
        assert_eq!(de.read("texte/start.txt").unwrap(), b"Los");
        assert_eq!(en.read("Texte/Start.txt").unwrap(), b"Start");
        assert_eq!(en.read("DATA/A.DAT").unwrap(), b"both");
        assert!(de.read("TEXTE/ONLY.TXT").is_err());
        assert_eq!(de.kind("EN"), None);
        assert_eq!(de.kind("texte"), Some(Kind::Dir));
        assert_eq!(de.kind("TEXTE/START.TXT"), Some(Kind::File));
        assert_eq!(de.kind("TEX"), None);
        assert_eq!(
            en.list("").unwrap(),
            [
                ("DATA".to_owned(), Kind::Dir),
                (MARKER.to_owned(), Kind::File),
                ("TEXTE".to_owned(), Kind::Dir)
            ]
        );
        assert_eq!(en.list("TEXTE").unwrap().len(), 2);
        assert!(de.list("GRAFIK").is_err());
        assert!(de.write("DATA/A.DAT", b"").is_err());
    }

    #[test]
    fn other_files() {
        assert!(FreeData::open(zipped(&[("A.TXT", "")])).is_err());
        assert!(FreeData::open(Box::new(Cursor::new(b"not a zip".to_vec()))).is_err());
    }
}
