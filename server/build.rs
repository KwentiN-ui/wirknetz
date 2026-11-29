//! Bettet die Dateien unter `<site-root>/pkg` (WASM, JS, CSS) in die Binary ein, wenn
//! sie beim Bauen vorliegen. `cargo leptos build --release` baut sie vor dem Server.
//! Fehlen sie (etwa bei `cargo test`), bleibt die Liste leer und der Server liest sie zur
//! Laufzeit vom Datenträger.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::{env, fs};

fn main() {
    println!("cargo::rerun-if-env-changed=LEPTOS_SITE_ROOT");
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    let wurzel = env::var_os("LEPTOS_SITE_ROOT").map_or_else(
        || manifest.join("..").join("target").join("site"),
        |w| manifest.join("..").join(w),
    );
    let pkg = wurzel.join("pkg");
    println!("cargo::rerun-if-changed={}", pkg.display());

    let mut dateien: Vec<PathBuf> = fs::read_dir(&pkg)
        .map(|liste| {
            liste
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| {
                    p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| matches!(e, "js" | "wasm" | "css"))
                })
                .collect()
        })
        .unwrap_or_default();
    dateien.sort();

    let mut code = String::from("/// Eingebettete Dateien: Name unter `/pkg` und Inhalt.\n");
    code.push_str("pub(crate) const DATEIEN: &[(&str, &[u8])] = &[\n");
    for datei in &dateien {
        println!("cargo::rerun-if-changed={}", datei.display());
        let Some(name) = datei.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let pfad = datei.canonicalize().unwrap_or_else(|_| datei.clone());
        let _ = writeln!(
            code,
            "    ({name:?}, include_bytes!({:?})),",
            pfad.display().to_string()
        );
    }
    code.push_str("];\n");
    let ziel = PathBuf::from(env::var_os("OUT_DIR").unwrap_or_default()).join("eingebettet.rs");
    if let Err(fehler) = fs::write(&ziel, code) {
        println!("cargo::error=eingebettet.rs nicht schreibbar: {fehler}");
    }
}
