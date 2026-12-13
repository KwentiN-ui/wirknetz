//! `wirknetz-server --modelle <Verzeichnis> [--adresse 127.0.0.1:3000] [--nur-lesen]`

#![forbid(unsafe_code)]

use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

const HILFE: &str = "Aufruf: wirknetz-server --modelle <Verzeichnis> [--adresse 127.0.0.1:3000] [--seite target/site] [--nur-lesen]";

struct Aufruf {
    modelle: PathBuf,
    adresse: SocketAddr,
    seite: String,
    nur_lesen: bool,
}

fn lies_aufruf() -> Result<Aufruf, String> {
    let mut modelle = None;
    let mut adresse = SocketAddr::from(([127, 0, 0, 1], 3000));
    let mut seite = "target/site".to_owned();
    let mut nur_lesen = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut wert = || {
            args.next()
                .ok_or_else(|| format!("{arg} braucht einen Wert"))
        };
        match arg.as_str() {
            "--modelle" => modelle = Some(PathBuf::from(wert()?)),
            "--adresse" => {
                let text = wert()?;
                adresse = text
                    .parse()
                    .map_err(|_| format!("Adresse \"{text}\" ist unlesbar"))?;
            }
            "--seite" => seite = wert()?,
            "--nur-lesen" => nur_lesen = true,
            "--hilfe" | "--help" | "-h" => return Err(String::new()),
            _ => return Err(format!("unbekanntes Argument {arg}")),
        }
    }
    Ok(Aufruf {
        modelle: modelle.ok_or("--modelle fehlt")?,
        adresse,
        seite,
        nur_lesen,
    })
}

#[tokio::main]
async fn main() -> ExitCode {
    let aufruf = match lies_aufruf() {
        Ok(a) => a,
        Err(fehler) => {
            if !fehler.is_empty() {
                eprintln!("{fehler}");
            }
            eprintln!("{HILFE}");
            return ExitCode::from(2);
        }
    };
    let ordner = match server::lade_ordner(&aufruf.modelle) {
        Ok(o) if aufruf.nur_lesen => Arc::new(o.nur_lesend()),
        Ok(o) => Arc::new(o),
        Err(fehler) => {
            eprintln!(
                "Modellverzeichnis {} nicht lesbar: {fehler}",
                aufruf.modelle.display()
            );
            return ExitCode::FAILURE;
        }
    };
    for eintrag in ordner.bestand().modellliste().eintraege() {
        match &eintrag.zustand {
            protokoll::ModellZustand::Geladen {
                groessen, bloecke, ..
            } => {
                println!(
                    "Modell {}: {groessen} Größen, {bloecke} Blöcke",
                    eintrag.name
                );
            }
            protokoll::ModellZustand::Fehlerhaft(f) => {
                println!("Modell {}: fehlerhaft, {f:?}", eintrag.name);
            }
        }
    }
    let optionen = server::einstellungen(aufruf.adresse, &aufruf.seite);
    // Änderungen von außen (anderer Editor, Git) werden zu neuen Ständen. Ohne Beobachtung
    // läuft der Server weiter; gespeichert wird dann nur, was die Oberfläche setzt.
    let _beobachter =
        match server::platte::beobachte(Arc::clone(&ordner), aufruf.modelle.clone(), || {}) {
            Ok(b) => Some(b),
            Err(fehler) => {
                eprintln!("Modellordner wird nicht beobachtet: {fehler}");
                None
            }
        };
    let anwendung = server::anwendung(ordner, optionen);
    let horcher = match tokio::net::TcpListener::bind(aufruf.adresse).await {
        Ok(h) => h,
        Err(fehler) => {
            eprintln!("Adresse {} nicht belegbar: {fehler}", aufruf.adresse);
            return ExitCode::FAILURE;
        }
    };
    if !aufruf.adresse.ip().is_loopback() {
        eprintln!(
            "WARNUNG: wirknetz horcht auf {} und ist damit aus dem Netz erreichbar. Es gibt keine Anmeldung: {}",
            aufruf.adresse,
            if aufruf.nur_lesen {
                "jeder im Netz kann die Modelle lesen und rechnen."
            } else {
                "Jeder im Netz kann Modelle ändern. Mit --nur-lesen werden Setzen und Anlegen abgelehnt."
            }
        );
    }
    if aufruf.nur_lesen {
        println!("Nur lesend: Setzen und Anlegen werden abgelehnt.");
    }
    println!(
        "wirknetz läuft auf http://{} ({} Dateien eingebettet)",
        aufruf.adresse,
        server::eingebettete_dateien()
    );
    match axum::serve(horcher, anwendung).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(fehler) => {
            eprintln!("Server beendet: {fehler}");
            ExitCode::FAILURE
        }
    }
}
