//! Selbstaktualisierung: beim Start fragt die App bei GitHub, ob es ein neueres Release gibt.
//! Gibt es eines, erscheint in der Kopfleiste ein Symbol; der Dialog dahinter zeigt die
//! Änderungen des Releases (die Notes von GitHub) und bietet an, die neue Version gleich
//! zu installieren.
//!
//! Installiert wird das Paket, das zum laufenden Programm passt: als `AppImage` ersetzt die
//! neue Datei die laufende (und startet neu), unter Windows läuft der MSI-Installer. Bei
//! anderen Arten (Archiv mit dem Programm) öffnet der Dialog stattdessen die Seite des
//! Releases. Das Herunterladen übernimmt `curl` (auf Linux üblich, in Windows 10 und 11
//! mitgeliefert), damit die App keine eigene TLS-Bibliothek braucht. Jeder Fehler (kein
//! Netz, Antwortformat) bleibt still, außer wenn man selbst installieren will.
//! `WIRKNETZ_KEIN_UPDATE=1` schaltet die Prüfung aus.

use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use dioxus::prelude::*;
use serde::Deserialize;

use crate::arbeit::im_hintergrund;

/// Wo die Releases liegen (`owner/repo`).
const REPO: &str = "KwentiN-ui/wirknetz";

/// Die laufende Version.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Ein neueres Release samt der Datei, die zu diesem Rechner passt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Neu {
    /// Version ohne `v` („0.3.4“).
    pub version: String,
    /// Die Notes des Releases (Markdown, als Text gezeigt).
    pub notizen: String,
    /// Seite des Releases im Browser.
    pub seite: String,
    /// Das Installationspaket für diesen Rechner: Name und Adresse, wenn es eines gibt.
    pub paket: Option<(String, String)>,
}

#[derive(Deserialize)]
struct Anlage {
    name: String,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct Veroeffentlichung {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    html_url: String,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Anlage>,
}

/// Zerlegt „v0.3.4“ oder „0.3.4“ in Zahlen; `None`, wenn es keine Versionsnummer ist.
fn zahlen(version: &str) -> Option<Vec<u64>> {
    version
        .trim()
        .trim_start_matches('v')
        .split('.')
        .map(|teil| teil.parse().ok())
        .collect()
}

/// Ob `neu` eine höhere Version ist als `alt`.
#[must_use]
pub fn ist_neuer(neu: &str, alt: &str) -> bool {
    match (zahlen(neu), zahlen(alt)) {
        (Some(n), Some(a)) => n > a,
        _ => false,
    }
}

/// Endung des Pakets, das auf diesem Rechner zu installieren ist.
const fn paket_endung() -> Option<&'static str> {
    if cfg!(target_os = "windows") {
        Some(".msi")
    } else if cfg!(target_os = "linux") {
        Some(".AppImage")
    } else {
        None
    }
}

/// Liest die Antwort von GitHub; `Some`, wenn das Release neuer ist als `aktuell`.
fn auswerten(json: &str, aktuell: &str, endung: Option<&str>) -> Result<Option<Neu>, String> {
    let r: Veroeffentlichung = serde_json::from_str(json).map_err(|e| e.to_string())?;
    if r.prerelease || !ist_neuer(&r.tag_name, aktuell) {
        return Ok(None);
    }
    let paket = endung.and_then(|e| {
        r.assets
            .into_iter()
            .find(|a| a.name.ends_with(e))
            .map(|a| (a.name, a.browser_download_url))
    });
    Ok(Some(Neu {
        version: r.tag_name.trim_start_matches('v').to_owned(),
        notizen: r.body.unwrap_or_default().trim().to_owned(),
        seite: r.html_url,
        paket,
    }))
}

/// `curl` ohne Konsolenfenster (Windows).
fn curl() -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new("curl");
        c.creation_flags(0x0800_0000);
        c
    }
    #[cfg(not(windows))]
    Command::new("curl")
}

/// Fragt GitHub nach dem neuesten Release.
fn pruefe() -> Result<Option<Neu>, String> {
    let adresse = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let aus = curl()
        .args(["-fsSL", "--max-time", "15"])
        .args(["-H", "Accept: application/vnd.github+json"])
        .args(["-H", "User-Agent: wirknetz"])
        .arg(adresse)
        .output()
        .map_err(|e| e.to_string())?;
    if !aus.status.success() {
        return Err(String::from_utf8_lossy(&aus.stderr).trim().to_owned());
    }
    auswerten(
        &String::from_utf8_lossy(&aus.stdout),
        VERSION,
        paket_endung(),
    )
}

/// Lädt `adresse` nach `ziel`.
fn lade(adresse: &str, ziel: &std::path::Path) -> Result<(), String> {
    let status = curl()
        .args(["-fsSL", "--max-time", "900", "-o"])
        .arg(ziel)
        .arg(adresse)
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(t!("Der Download ist fehlgeschlagen.", "The download failed.").to_owned())
    }
}

/// Öffnet eine Adresse im Browser.
fn oeffne(adresse: &str) {
    let mut befehl = if cfg!(target_os = "windows") {
        let mut b = Command::new("cmd");
        b.args(["/c", "start", ""]);
        b
    } else if cfg!(target_os = "macos") {
        Command::new("open")
    } else {
        Command::new("xdg-open")
    };
    if let Err(fehler) = befehl.arg(adresse).spawn() {
        eprintln!("Browser startet nicht: {fehler}");
    }
}

/// Wie die Installation ausgeht.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Ausgang {
    /// Die neue Version läuft schon oder der Installer ist gestartet: die App beendet sich.
    Beenden,
    /// Die Seite des Releases wurde geöffnet (kein Paket für diese Art der Installation).
    Seite,
}

/// Installiert `neu`. Bei `Ok(Ausgang::Beenden)` muss die App sich beenden.
fn installiere(neu: &Neu) -> Result<Ausgang, String> {
    let Some((name, adresse)) = &neu.paket else {
        oeffne(&neu.seite);
        return Ok(Ausgang::Seite);
    };
    if cfg!(target_os = "windows") {
        let ziel = std::env::temp_dir().join(name);
        lade(adresse, &ziel)?;
        Command::new("msiexec")
            .arg("/i")
            .arg(&ziel)
            .arg("/passive")
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(Ausgang::Beenden);
    }
    // Linux: nur eine AppImage lässt sich selbst ersetzen.
    let Some(abbild) = std::env::var_os("APPIMAGE").map(std::path::PathBuf::from) else {
        oeffne(&neu.seite);
        return Ok(Ausgang::Seite);
    };
    ersetze_abbild(adresse, &abbild)?;
    let mut befehl = Command::new(&abbild);
    befehl.args(std::env::args_os().skip(1));
    // Die Umgebung der laufenden AppImage darf die neue nicht beeinflussen.
    for var in ["APPDIR", "APPIMAGE", "ARGV0", "OWD", "WIRKNETZ_IM_ABBILD"] {
        befehl.env_remove(var);
    }
    befehl.spawn().map_err(|e| e.to_string())?;
    Ok(Ausgang::Beenden)
}

/// Lädt die neue `AppImage` neben die laufende und tauscht sie atomar aus (das laufende
/// Abbild bleibt bis zum Ende gültig, auch wenn seine Datei ersetzt wird).
#[cfg(unix)]
fn ersetze_abbild(adresse: &str, abbild: &std::path::Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let mut neben = abbild.as_os_str().to_owned();
    neben.push(".neu");
    let neben = std::path::PathBuf::from(neben);
    let ergebnis = lade(adresse, &neben)
        .and_then(|()| {
            std::fs::set_permissions(&neben, std::fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())
        })
        .and_then(|()| std::fs::rename(&neben, abbild).map_err(|e| e.to_string()));
    if ergebnis.is_err() {
        let _ = std::fs::remove_file(&neben);
    }
    ergebnis
}

#[cfg(not(unix))]
fn ersetze_abbild(_adresse: &str, _abbild: &std::path::Path) -> Result<(), String> {
    Err("AppImage".to_owned())
}

/// Was die Prüfung ergeben hat; die Kopfleiste zeigt das Symbol nur bei `Neu`.
static STAND: GlobalSignal<Option<Neu>> = Signal::global(|| None);

/// Ob schon geprüft wurde (ein Sprachwechsel baut die Kopfleiste neu auf, fragt aber nicht
/// noch einmal).
static GEPRUEFT: AtomicBool = AtomicBool::new(false);

/// Das Symbol in der Kopfleiste mit dem Dialog. Fragt beim ersten Zeichnen bei GitHub nach.
#[component]
pub fn Aktualisierung() -> Element {
    let mut offen = use_signal(|| false);
    let mut laeuft = use_signal(|| false);
    let mut fehler = use_signal(|| None::<String>);
    use_hook(|| {
        if GEPRUEFT.swap(true, Ordering::Relaxed)
            || std::env::var_os("WIRKNETZ_KEIN_UPDATE").is_some_and(|v| v == "1")
        {
            return;
        }
        spawn(async move {
            match im_hintergrund(pruefe).await {
                Some(Ok(neu)) => *STAND.write() = neu,
                Some(Err(f)) => eprintln!("Update-Prüfung: {f}"),
                None => {}
            }
        });
    });
    let Some(neu) = STAND() else {
        return rsx! {};
    };
    let selbst = neu.paket.is_some();
    let knopf = if selbst {
        t!("Jetzt installieren", "Install now")
    } else {
        t!("Release-Seite öffnen", "Open release page")
    };
    let titel = t!(
        format!("Neue Version {} verfügbar", neu.version),
        format!("New version {} available", neu.version)
    );
    let zu_installieren = neu.clone();
    rsx! {
        button {
            r#type: "button",
            class: "update-knopf",
            title: "{titel}",
            onclick: move |_| offen.set(true),
            "⬆ {neu.version}"
        }
        if offen() {
            div { class: "finder-grund", onclick: move |_| if !laeuft() { offen.set(false) },
                div { class: "update-dialog", role: "dialog", onclick: move |e| e.stop_propagation(),
                    h3 { "{titel}" }
                    p { class: "leise",
                        {t!(format!("Installiert ist {VERSION}."), format!("Installed: {VERSION}."))}
                    }
                    h4 { {t!("Änderungen", "Changes")} }
                    pre { class: "update-notizen",
                        if neu.notizen.is_empty() {
                            {t!("Das Release hat keine Beschreibung.", "The release has no description.")}
                        } else {
                            "{neu.notizen}"
                        }
                    }
                    if let Some(f) = fehler() {
                        p { class: "update-fehler", "{f}" }
                    }
                    if laeuft() {
                        p { {t!("Lädt und installiert …", "Downloading and installing …")} }
                    }
                    div { class: "zeile",
                        button {
                            r#type: "button",
                            disabled: laeuft(),
                            onclick: move |_| offen.set(false),
                            {t!("Später", "Later")}
                        }
                        button {
                            r#type: "button",
                            class: "primaer",
                            disabled: laeuft(),
                            onclick: move |_| {
                                let neu = zu_installieren.clone();
                                laeuft.set(true);
                                fehler.set(None);
                                spawn(async move {
                                    let ergebnis = im_hintergrund(move || installiere(&neu)).await;
                                    laeuft.set(false);
                                    match ergebnis {
                                        Some(Ok(Ausgang::Beenden)) => std::process::exit(0),
                                        Some(Ok(Ausgang::Seite)) | None => {}
                                        Some(Err(f)) => fehler.set(Some(f)),
                                    }
                                });
                            },
                            "{knopf}"
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANTWORT: &str = r###"{"tag_name":"v0.4.0","html_url":"https://example.org/r","body":"## Neu\n- x","prerelease":false,
      "assets":[{"name":"wirknetz_0.4.0_x86_64.AppImage","browser_download_url":"https://example.org/a"},
                {"name":"Wirknetz_0.4.0_x64.msi","browser_download_url":"https://example.org/m"}]}"###;

    #[test]
    fn versionen_vergleichen_zahlenweise() {
        assert!(ist_neuer("v0.3.10", "0.3.9"));
        assert!(ist_neuer("1.0.0", "0.99.99"));
        assert!(!ist_neuer("v0.3.3", "0.3.3"));
        assert!(!ist_neuer("v0.3.2", "0.3.3"));
        assert!(!ist_neuer("nightly", "0.3.3"));
    }

    #[test]
    fn neueres_release_mit_passendem_paket() {
        let neu = auswerten(ANTWORT, "0.3.3", Some(".msi")).ok().flatten();
        let neu = neu.expect("neuer");
        assert_eq!(neu.version, "0.4.0");
        assert_eq!(neu.notizen, "## Neu\n- x");
        assert_eq!(
            neu.paket,
            Some((
                "Wirknetz_0.4.0_x64.msi".into(),
                "https://example.org/m".into()
            ))
        );
    }

    #[test]
    fn gleiche_oder_alte_version_meldet_nichts() {
        assert_eq!(auswerten(ANTWORT, "0.4.0", None), Ok(None));
        assert_eq!(auswerten(ANTWORT, "0.5.0", None), Ok(None));
    }

    #[test]
    fn ohne_passendes_paket_bleibt_die_seite() {
        let neu = auswerten(ANTWORT, "0.3.3", None)
            .ok()
            .flatten()
            .expect("neuer");
        assert_eq!(neu.paket, None);
        assert_eq!(neu.seite, "https://example.org/r");
    }

    #[test]
    fn kaputte_antwort_ist_ein_fehler() {
        assert!(auswerten("{", "0.3.3", None).is_err());
    }
}
