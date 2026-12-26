//! Embeds every PNG under assets/gfx, so art can be added without touching code.

use std::fmt::Write;
use std::path::{Path, PathBuf};

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    println!("cargo:rerun-if-changed={}", dir.display());
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|x| x == "png") {
            out.push(p);
        }
    }
}

/// Gives the .exe its icon and version details.
#[cfg(windows)]
fn exe_details() {
    let mut res = winresource::WindowsResource::new();
    // GPUI also shows icon 1 in the window and the taskbar.
    res.set_icon_with_id("assets/icon/Patzer.ico", "1").set("ProductName", "Patzer").set("FileDescription", "Patzer");
    res.compile().unwrap();
}

fn main() {
    #[cfg(windows)]
    exe_details();
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon");
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("assets/gfx");
    let mut files = Vec::new();
    walk(&root, &mut files);
    // Sorted by key, because `art::raw` looks keys up by binary search.
    let mut files: Vec<(String, PathBuf)> = files
        .into_iter()
        .map(|f| (f.strip_prefix(&root).unwrap().with_extension("").to_str().unwrap().replace('\\', "/"), f))
        .collect();
    files.sort();
    let mut code = String::from("static FILES: &[(&str, &[u8])] = &[\n");
    for (key, path) in files {
        writeln!(code, "    ({key:?}, include_bytes!({:?})),", path.to_str().unwrap()).unwrap();
    }
    code.push_str("];\n");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    std::fs::write(out.join("art.rs"), code).unwrap();
}
