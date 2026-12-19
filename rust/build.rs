//! Embeds the editor UI (`ui/`, with its WebAssembly build in `ui/pkg`) into
//! the `spacegen` binary, so `spacegen ui` needs no files next to it.
//!
//! Writes `$OUT_DIR/ui_files.rs`: `UI_FILES`, a table of (path, bytes). The
//! table is empty when `ui/` is missing; build the UI first with
//! `scripts/build-ui.ps1`.

use std::path::{Path, PathBuf};
use std::{env, fs};

/// Files and folders of `ui/` that are not part of the app.
const SKIP: &[&str] = &["node_modules", ".gitignore", "README.md"];

fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if SKIP.contains(&name.as_str()) || name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            walk(&path, root, out);
        } else if let Ok(rel) = path.strip_prefix(root) {
            let rel = rel.to_string_lossy().replace('\\', "/");
            out.push((rel, path.canonicalize().unwrap_or(path)));
        }
    }
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"));
    let ui = manifest.join("ui");
    println!("cargo:rerun-if-changed=ui");
    println!("cargo:rerun-if-changed=build.rs");

    let mut files = Vec::new();
    walk(&ui, &ui, &mut files);
    files.sort();

    let mut code = String::from("/// The editor UI: (path relative to `ui/`, file bytes).\npub static UI_FILES: &[(&str, &[u8])] = &[\n");
    for (rel, abs) in &files {
        code.push_str(&format!("    ({rel:?}, include_bytes!({:?})),\n", abs.to_string_lossy()));
    }
    code.push_str("];\n");
    let out = PathBuf::from(env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("ui_files.rs");
    fs::write(out, code).expect("cannot write ui_files.rs");
}
