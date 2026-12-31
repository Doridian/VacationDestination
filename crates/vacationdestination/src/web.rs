//! The browser build's start (`docs/web.md`). The browser can't block,
//! so this runs as a future on the page's event loop: it asks for the
//! game's CD image (once; the browser keeps it), reads it into memory
//! and mounts it where the game's folder would be ([`CD`]), mounts the
//! browser's storage where the saves and the settings go
//! (`platform::storage::WEB_STORAGE`), takes the options from the
//! page's query, and then [`crate::start`]s the game as natively. If the
//! player plays without the CD, the free data (`crate::free`), fetched
//! from beside the page, is the game's folder instead.
//!
//! The page (`web/index.html`, written by `tools/build-web.sh`) has the
//! form that picks the files and the canvas; `web.ts` beside this
//! (compiled into `web.js` by `build.rs`) keeps the files in the browser's
//! `IndexedDB`, and takes saved games dropped onto the page and hands them
//! out as downloads.

use std::ffi::OsString;
use std::sync::Arc;

use platform::data::{CdImage, MemoryFiles};
use platform::free::FreeData;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

/// Where the CD image is mounted: the game's folder.
pub(crate) const CD: &str = "/cd";

/// How much of the image is read at a time.
const CHUNK: f64 = 16.0 * 1024.0 * 1024.0;

#[wasm_bindgen(module = "/src/web.js")]
extern "C" {
    /// Shows the start form and resolves to the CD image (a `Blob`) once
    /// the player starts with one; a new one is stored first. To `null`
    /// for the free data; `free` asks for that only.
    #[wasm_bindgen(js_name = chooseCd)]
    fn choose_cd(error: &str, free: bool) -> js_sys::Promise;
    /// The free data's file `name`, a `Blob`.
    #[wasm_bindgen(js_name = fetchFree)]
    fn fetch_free(name: &str) -> js_sys::Promise;
    /// Forgets the stored CD image.
    #[wasm_bindgen(js_name = forgetCd)]
    fn forget_cd() -> js_sys::Promise;
    /// `blob`'s bytes from `start` to `end`, a `Uint8Array`.
    #[wasm_bindgen(js_name = readBlob)]
    fn read_blob(blob: &web_sys::Blob, start: f64, end: f64) -> js_sys::Promise;
    /// The stored files: an array of `[path, Uint8Array]`.
    #[wasm_bindgen(js_name = storedFiles)]
    fn stored_files() -> js_sys::Promise;
    /// Stores the file `path`.
    #[wasm_bindgen(js_name = putFile)]
    fn put_file(path: &str, data: &[u8]);
    /// Removes the stored file `path`.
    #[wasm_bindgen(js_name = deleteFile)]
    fn delete_file(path: &str);
    /// From now on files dropped onto the page wait for [`take_dropped`].
    #[wasm_bindgen(js_name = watchDrops)]
    fn watch_drops();
    /// The oldest file dropped onto the page, `[name, Uint8Array]`, or
    /// `undefined`.
    #[wasm_bindgen(js_name = takeDropped)]
    fn take_dropped_js() -> JsValue;
    /// Hands `data` to the browser as a download called `name`.
    #[wasm_bindgen(js_name = downloadFile)]
    pub(crate) fn download_file(name: &str, data: &[u8]);
}

/// The oldest file dropped onto the page that the game hasn't taken: its
/// name and its bytes.
pub(crate) fn take_dropped() -> Option<(String, Vec<u8>)> {
    let entry: js_sys::Array = take_dropped_js().dyn_into().ok()?;
    let name = entry.get(0).as_string()?;
    let data: js_sys::Uint8Array = entry.get(1).dyn_into().ok()?;
    Some((name, data.to_vec()))
}

/// The module's start: shows a panic on the page and starts [`run`].
pub(crate) fn main() {
    std::panic::set_hook(Box::new(|info| platform::web::show_error(&info.to_string())));
    wasm_bindgen_futures::spawn_local(async {
        if let Err(e) = run().await {
            platform::web::show_error(&e);
        }
    });
}

fn js_error(e: &JsValue) -> String {
    e.as_string()
        .or_else(|| e.dyn_ref::<js_sys::Error>().map(|e| String::from(e.message())))
        .unwrap_or_else(|| format!("{e:?}"))
}

async fn wait(p: js_sys::Promise) -> Result<JsValue, String> {
    JsFuture::from(p).await.map_err(|e| js_error(&e))
}

/// `blob`'s bytes.
async fn bytes(blob: &web_sys::Blob) -> Result<Vec<u8>, String> {
    let size = blob.size();
    // A file's size, whole and below 2^53.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let mut out = Vec::with_capacity(size as usize);
    let mut at = 0.0;
    while at < size {
        let end = (at + CHUNK).min(size);
        let chunk: js_sys::Uint8Array = wait(read_blob(blob, at, end)).await?.unchecked_into();
        let start = out.len();
        out.resize(start + chunk.length() as usize, 0);
        chunk.copy_to(&mut out[start..]);
        at = end;
    }
    Ok(out)
}

/// What the game's files come from.
enum Game {
    Cd(CdImage),
    Free(Arc<FreeData>),
}

/// The free data, fetched and opened.
async fn free_data() -> Result<Arc<FreeData>, String> {
    platform::web::show_status("Downloading the free data…", false);
    let blob: web_sys::Blob = wait(fetch_free(crate::free::FILE))
        .await?
        .dyn_into()
        .map_err(|e| js_error(&e))?;
    FreeData::open(Box::new(std::io::Cursor::new(bytes(&blob).await?)))
}

/// The CD image the player picks (or picked before), read and opened, or
/// the free data (`free`: only that); asks again while it doesn't open.
async fn game(free: bool) -> Result<Game, String> {
    let mut error = String::new();
    loop {
        let picked = wait(choose_cd(&error, free)).await?;
        if picked.is_null() {
            match free_data().await {
                Ok(data) => return Ok(Game::Free(data)),
                Err(e) => error = format!("Can't get the free data: {e}."),
            }
            platform::web::show_status("", false);
            continue;
        }
        let blob: web_sys::Blob = picked.dyn_into().map_err(|e| js_error(&e))?;
        platform::web::show_status("Reading the CD image…", false);
        error = match CdImage::open(Box::new(bytes(&blob).await?)) {
            Ok(cd) if platform::fs::Source::kind(&cd, "HOLIDAY.EXE").is_some() => {
                platform::web::log(&format!("the CD image: {}", cd.volume));
                return Ok(Game::Cd(cd));
            }
            Ok(_) => "That CD image isn't Holiday Island's: it has no HOLIDAY.EXE.".to_owned(),
            Err(e) => format!("That file doesn't open as a CD image: {e}."),
        };
        platform::web::show_status("", false);
        wait(forget_cd()).await?;
    }
}

/// The page's query as command-line options: `?host=ROOM&lang=en` is
/// `--host=ROOM --lang=en`, a key without a value (`?original`) the
/// switch `--original`.
fn query_args() -> Vec<OsString> {
    let search = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .unwrap_or_default();
    let decode = |s: &str| {
        let s = s.replace('+', " ");
        js_sys::decode_uri_component(&s).map_or(s, String::from)
    };
    search
        .trim_start_matches('?')
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| match p.split_once('=') {
            Some((k, v)) if !v.is_empty() => OsString::from(format!("--{}={}", decode(k), decode(v))),
            Some((k, _)) => OsString::from(format!("--{}", decode(k))),
            None => OsString::from(format!("--{}", decode(p))),
        })
        .collect()
}

async fn run() -> Result<(), String> {
    let query = query_args();
    let mut free = None;
    match game(query.iter().any(|a| a == "--free")).await? {
        Game::Cd(cd) => platform::fs::mount(CD, Arc::new(cd)),
        Game::Free(data) => free = Some(data),
    }
    let files: js_sys::Array = wait(stored_files()).await?.unchecked_into();
    let files = files
        .iter()
        .filter_map(|entry| {
            let entry: js_sys::Array = entry.unchecked_into();
            let path = entry.get(0).as_string()?;
            let data: js_sys::Uint8Array = entry.get(1).dyn_into().ok()?;
            Some((path, data.to_vec()))
        })
        .collect();
    let persist: platform::data::Persist = Box::new(|path, data| match data {
        Some(d) => put_file(path, d),
        None => delete_file(path),
    });
    platform::fs::mount(
        platform::storage::WEB_STORAGE,
        Arc::new(MemoryFiles::new(files, Some(persist))),
    );
    platform::web::show_status("", false);
    watch_drops();
    let args = crate::args(query);
    // (in the language the options and the stored settings say)
    if let Some(data) = free {
        crate::free::mount(&args.dir, &data, args.enhance.language);
    }
    crate::start(args).map_err(|e| e.to_string())
}
