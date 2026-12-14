//! Bettet die Standardbibliothek (`bibliothek/` an der Wurzel des Repos) ein: erzeugt
//! `$OUT_DIR/standardbibliothek.rs` mit je `.wn`-Datei ihrem Pfad unter `@std/` und
//! `include_str!` ihres Texts. Keine fremde Crate.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let wurzel = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?)
        .join("..")
        .join("bibliothek");
    println!("cargo:rerun-if-changed={}", wurzel.display());
    let mut dateien = Vec::new();
    if wurzel.is_dir() {
        sammle(&wurzel, &wurzel, &mut dateien)?;
    }
    dateien.sort();
    let mut code = String::from(
        "/// Die Dateien der Standardbibliothek: Pfad unter `@std/` und Text, nach Pfad sortiert.\n\
         pub(crate) static DATEIEN: &[(&str, &str)] = &[\n",
    );
    for (relativ, voll) in &dateien {
        writeln!(code, "    ({relativ:?}, include_str!({voll:?})),")?;
    }
    code.push_str("];\n");
    let ziel = PathBuf::from(std::env::var("OUT_DIR")?).join("standardbibliothek.rs");
    std::fs::write(ziel, code)?;
    Ok(())
}

/// Alle `.wn` unter `ordner` (ohne versteckte), als Pfad relativ zu `wurzel` mit `/` und
/// voller Pfad.
fn sammle(
    wurzel: &Path,
    ordner: &Path,
    dateien: &mut Vec<(String, String)>,
) -> Result<(), Box<dyn std::error::Error>> {
    for eintrag in std::fs::read_dir(ordner)? {
        let pfad = eintrag?.path();
        let name = pfad.file_name().and_then(|n| n.to_str()).unwrap_or(".");
        if name.starts_with('.') {
            continue;
        }
        if pfad.is_dir() {
            sammle(wurzel, &pfad, dateien)?;
        } else if pfad.extension().is_some_and(|e| e == "wn") {
            let glieder: Option<Vec<&str>> = pfad
                .strip_prefix(wurzel)?
                .components()
                .map(|c| c.as_os_str().to_str())
                .collect();
            let Some(glieder) = glieder else { continue };
            let voll = pfad.canonicalize()?.to_str().map(str::to_owned);
            let Some(voll) = voll else { continue };
            dateien.push((glieder.join("/"), voll));
        }
    }
    Ok(())
}
