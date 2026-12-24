//! Bettet jede Datei aus `locales/` ein: Eine neue Sprache ist nur eine neue Datei.
use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=locales");
    let dir = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("locales");
    let mut files: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "toml"))
        .collect();
    files.sort();
    let entries: String = files
        .iter()
        .map(|path| {
            let code = path.file_stem().unwrap().to_str().unwrap();
            format!("    ({code:?}, include_str!({:?})),\n", path.to_str().unwrap())
        })
        .collect();
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("locales.rs");
    fs::write(out, format!("&[\n{entries}]\n")).unwrap();
}
