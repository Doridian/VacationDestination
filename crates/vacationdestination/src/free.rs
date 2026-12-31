//! Playing without the CD, on the free data (`docs/free-data.md`):
//! `--free`, a free data zip as the game, or the player's choice when the
//! port asks for the game (`pick`; in the browser the page, `web`). It's
//! downloaded when it's first asked for and kept in the port's data
//! directory; the browser build gets it from beside its page.

use std::path::Path;
use std::sync::Arc;

use formats::data::Land;
use game::lang::{self, Language};
use platform::free::FreeData;
use platform::fs::Source;

/// The free data's file. The number goes up with each new version
/// (here, in `tools/free-data/build.py` and in
/// `.github/workflows/build.yml`), so that a player with an older one
/// gets it.
pub const FILE: &str = "free-data-1.zip";

/// Where the project's page has it, beside the browser build.
#[cfg(not(target_arch = "wasm32"))]
const URL: &str = "https://doridian.github.io/VacationDestination/";

/// The language the free data is played in: the player's setting, else
/// the system's (it has both, unlike a CD), English for others.
fn language(setting: lang::Setting) -> Language {
    let german = sys_locale::get_locale().is_some_and(|l| l.to_ascii_lowercase().starts_with("de"));
    setting.language(if german { Land::Deutschland } else { Land::England })
}

/// Makes `data` the game's folder `dir`, and its texts the game's.
pub fn mount(dir: &Path, data: &Arc<FreeData>, setting: lang::Setting) {
    for l in Language::ALL {
        let view = data.view(l == Language::En);
        lang::replace_files(l, |name| view.read(name).ok());
    }
    let view = data.view(language(setting) == Language::En);
    platform::fs::mount(dir, Arc::new(view));
}

/// The free data's zip in the port's data directory, downloaded if it
/// isn't there yet.
///
/// # Errors
/// If there's no such directory, or the download fails.
#[cfg(not(target_arch = "wasm32"))]
pub fn file() -> Result<std::path::PathBuf, String> {
    let dir = platform::storage::data_dir().ok_or("no data directory to keep it in")?;
    let path = dir.join(FILE);
    if path.is_file() {
        return Ok(path);
    }
    let url = format!("{URL}{FILE}");
    eprintln!("downloading the free data: {url}");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    download(&url, &path).map_err(|e| format!("{url}: {e}"))?;
    Ok(path)
}

/// Downloads `url` to `path`, which is there only once it's whole.
#[cfg(not(target_arch = "wasm32"))]
fn download(url: &str, path: &Path) -> Result<(), String> {
    let mut response = ureq::get(url).call().map_err(|e| e.to_string())?;
    let part = path.with_extension("part");
    let saved = std::fs::File::create(&part)
        .and_then(|mut f| std::io::copy(&mut response.body_mut().as_reader(), &mut f))
        .map_err(|e| e.to_string())
        .and_then(|_| FreeData::open_file(&part).map(drop))
        .and_then(|()| std::fs::rename(&part, path).map_err(|e| e.to_string()));
    if saved.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    saved
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    /// Answers one HTTP request with `body`; its address.
    fn serve(body: Vec<u8>) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/{FILE}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut byte = [0];
            while !request.ends_with(b"\r\n\r\n") && stream.read_exact(&mut byte).is_ok() {
                request.push(byte[0]);
            }
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        });
        url
    }

    /// A zip with only `FREEDATA.TXT`, empty, and `padding` bytes before it.
    fn zip(padding: usize) -> Vec<u8> {
        let name = b"FREEDATA.TXT";
        let len = u8::try_from(name.len()).unwrap();
        let mut out = vec![0; padding];
        let mut local = b"PK\x03\x04\x14\0".to_vec();
        local.extend([0; 20]);
        local.extend([len, 0, 0, 0]);
        local.extend(name);
        let mut central = b"PK\x01\x02\x14\0\x14\0".to_vec();
        central.extend([0; 20]);
        central.extend([len, 0]);
        central.extend([0; 12]);
        central.extend(u32::try_from(padding).unwrap().to_le_bytes());
        central.extend(name);
        let at = u32::try_from(padding + local.len()).unwrap();
        let mut end = b"PK\x05\x06\0\0\0\0\x01\0\x01\0".to_vec();
        end.extend(u32::try_from(central.len()).unwrap().to_le_bytes());
        end.extend(at.to_le_bytes());
        end.extend([0, 0]);
        for part in [local, central, end] {
            out.extend(part);
        }
        out
    }

    /// The download is there once it's whole and the free data, and leaves
    /// nothing otherwise. (Larger than the 10 MB an HTTP client may stop at.)
    #[test]
    fn downloads() {
        let dir = std::env::temp_dir().join(format!("vacationdestination-free-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FILE);
        assert!(download(&serve(b"<html>".to_vec()), &path).is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        let whole = zip(12 << 20);
        download(&serve(whole.clone()), &path).unwrap();
        assert!(std::fs::read(&path).unwrap() == whole);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
