//! The Windows executable gets the port's icon (`res/icon.ico`,
//! `tools/make-icon.py`), when it's built on Windows.
//!
//! The browser build's storage code is TypeScript (`src/web.ts`,
//! `docs/web.md`): for the wasm32 target this compiles it with tsc into
//! `src/web.js` (ignored by git), which `src/web.rs` imports. The compiler
//! is the one `npm ci` installs in the repository root, or `$TSC`. Native
//! builds don't need it, nor node. Cargo reruns this when `src/web.js` is
//! gone, too (`backdate`).

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=res/icon.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("res/icon.ico");
        res.compile().expect("the icon resource");
    }
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        web_js();
    }
}

/// Compiles `src/web.ts` into `src/web.js`.
fn web_js() {
    println!("cargo:rerun-if-changed=src/web.ts");
    println!("cargo:rerun-if-changed=src/tsconfig.json");
    println!("cargo:rerun-if-env-changed=TSC");
    // Cargo reruns this when a listed file is missing, so a deleted web.js
    // is written again.
    println!("cargo:rerun-if-changed=src/web.js");
    let crate_dir = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let root = crate_dir.join("../..");
    let tsc = if let Some(t) = std::env::var_os("TSC") {
        PathBuf::from(t)
    } else {
        let t = root.join("node_modules/.bin/tsc");
        assert!(
            t.exists(),
            "the browser build needs the TypeScript compiler for src/web.ts: \
             run `npm ci` in the repository root ({}), or set TSC",
            root.display()
        );
        t
    };
    let project = crate_dir.join("src/tsconfig.json");
    let out = Command::new(&tsc)
        .arg("-p")
        .arg(&project)
        .output()
        .unwrap_or_else(|e| panic!("running {}: {e}", tsc.display()));
    assert!(
        out.status.success(),
        "{} -p {} failed:\n{}{}",
        tsc.display(),
        project.display(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let js = crate_dir.join("src/web.js");
    assert!(js.exists(), "tsc wrote no src/web.js");
    backdate(&js, &[crate_dir.join("src/web.ts"), project]);
}

/// Sets `js`'s modification time to its newest input's. Cargo takes a
/// listed file newer than the time it started this script for a change, and
/// tsc has just written `js`: left as it is, every build would run this
/// again. Its inputs are older than that (else Cargo reruns this anyway).
fn backdate(js: &Path, inputs: &[PathBuf]) {
    let newest = inputs
        .iter()
        .map(|p| {
            std::fs::metadata(p)
                .and_then(|m| m.modified())
                .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
        })
        .max()
        .expect("an input");
    std::fs::File::options()
        .write(true)
        .open(js)
        .and_then(|f| f.set_modified(newest))
        .unwrap_or_else(|e| panic!("setting the time of {}: {e}", js.display()));
}
