//! Verträge der App mit `dienst`, ohne Fenster: je Arbeitsgang dieselben Aufrufe, die die
//! Ansichten auf ihrem Arbeitsfaden machen (dieselben `fn` aus `app`, wo es sie gibt).
//! Prüft nicht, wie es aussieht, sondern dass die Antworten tragen, was die App braucht.
//!
//! Arbeitsgänge: Projekt öffnen (Ordner lesen, Ebene, Einstieg), ein großes Modell öffnen,
//! Befehle mit Rückgängig über Dateien, Frage stellen und speichern, Bestes, Skizze,
//! passende Nachweise, Finder, neue Datei.

#![expect(
    clippy::unwrap_used,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use app::aendern::{Geschichte, Richtung, Schritt, ziel_des_schritts};
use app::ebene::{Bildantwort, Ebenenort};
use app::fragen::Fragestand;
use app::fragen::daten;
use app::projekt::OrdnerZeiger;
use app::werkzeuge::Ladung;
use dienst::Ordner;
use protokoll::{
    Befehl, BefehlAnfrage, Befehlsergebnis, BestesErgebnis, DateiPfad, Ebenenwahl, GroesseName,
    Rolle, Skizzenbefehl, WerkzeugAnfrage, Werkzeugbefehl, Werkzeugeigen, Werkzeuginhalt,
    Wertquelle, Zielrichtung,
};

/// Ein frischer Projektordner unter dem Temp-Verzeichnis; wird am Ende entfernt.
struct Projektplatz(PathBuf);

impl Projektplatz {
    fn neu(dateien: &[(&str, &str)]) -> Self {
        static ZAEHLER: AtomicUsize = AtomicUsize::new(0);
        let pfad = std::env::temp_dir().join(format!(
            "wirknetz-vertraege-{}-{}",
            std::process::id(),
            ZAEHLER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&pfad);
        std::fs::create_dir_all(&pfad).unwrap();
        for (name, text) in dateien {
            std::fs::write(pfad.join(name), text).unwrap();
        }
        Self(pfad)
    }

    /// Mit Modellen aus `modelle/` des Arbeitsbereichs.
    fn mit_modellen(namen: &[&str]) -> Self {
        let quelle = Path::new(env!("CARGO_MANIFEST_DIR")).join("../modelle");
        let texte: Vec<(String, String)> = namen
            .iter()
            .map(|n| {
                (
                    (*n).to_owned(),
                    std::fs::read_to_string(quelle.join(n)).unwrap(),
                )
            })
            .collect();
        let paare: Vec<(&str, &str)> = texte
            .iter()
            .map(|(n, t)| (n.as_str(), t.as_str()))
            .collect();
        Self::neu(&paare)
    }

    /// Liest den Ordner wie `app::projekt::oeffne`.
    fn oeffne(&self) -> OrdnerZeiger {
        OrdnerZeiger(Arc::new(wirknetz_platte::lade_ordner(&self.0).unwrap()))
    }

    fn text(&self, datei: &str) -> String {
        std::fs::read_to_string(self.0.join(datei)).unwrap()
    }
}

impl Drop for Projektplatz {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn datei(name: &str) -> DateiPfad {
    DateiPfad::neu(name).unwrap()
}

fn g(name: &str) -> GroesseName {
    GroesseName::neu(name)
}

/// Wie `app::aendern::sende`: ein Befehl an eine Datei auf dem Stand des Ordners.
fn befehl(o: &Ordner, ziel: &app::aendern::Ziel, befehl: Befehl) -> Befehlsergebnis {
    o.befehl(&BefehlAnfrage {
        datei: ziel.datei.clone(),
        ebene: ziel.ebene.clone(),
        stand: o.stand(),
        befehl,
        nur_vorschau: false,
    })
    .unwrap()
}

/// Die gespeicherte Frage `name` aus `datei`, wie die Spalte Frage sie öffnet.
fn gespeicherte_frage(o: &OrdnerZeiger, d: &str, name: &str) -> Fragestand {
    let fragen = daten::gespeicherte((o.clone(), datei(d), o.0.stand())).unwrap();
    let f = fragen.iter().find(|f| f.name == name).unwrap();
    Fragestand::aus_paaren(datei(d).modell(), &f.abfrage, Some(name.to_owned()))
}

/// Die Zahl zur gesuchten Größe `name` in der Antwort auf `stand`.
fn zahl(o: &OrdnerZeiger, stand: &Fragestand, name: &str) -> Option<f64> {
    let antwort = daten::antwort((o.clone(), stand.frage.clone(), o.0.stand()))
        .unwrap()
        .unwrap();
    antwort
        .mit_zahl()
        .find(|e| e.gesucht == g(name))
        .map(|e| e.wert)
}

#[test]
fn projekt_oeffnen_zeigt_ebene_und_einstieg() {
    let platz = Projektplatz::mit_modellen(&["balken.wn", "messgeraet_nachweise.wn"]);
    let o = platz.oeffne();
    let liste = o.0.bestand().dateiliste();
    // Die Dateien des Projekts und die der eingebetteten Standardbibliothek (`@std/…`).
    let (standard, eigene): (Vec<_>, Vec<_>) = liste
        .dateien
        .iter()
        .partition(|d| d.pfad.bibliothek().is_some());
    assert_eq!(eigene.len(), 2);
    assert!(!standard.is_empty());
    // Das Bild der obersten Ebene, wie Bauen es holt (mit Kurzstatus am ersten Punkt).
    let d = datei("messgeraet_nachweise.wn");
    let bild = app::ebene::hole((
        o.clone(),
        d.clone(),
        o.0.stand(),
        Ebenenort::Oberste,
        app::ebene::kurzstatus_punkt(true, &Ebenenort::Oberste, None),
        Vec::new(),
    ));
    let Bildantwort::Lage(lage) = bild else {
        panic!("{bild:?}");
    };
    assert_eq!(lage.0.offen, d);
    assert!(!lage.0.namen.is_empty(), "Ebene ohne Elemente");
    assert_eq!(lage.0.namen.len(), lage.0.nachbarn.len());
    // Einstieg in Fragen: Vorschläge aus den gespeicherten Fragen und Punkten.
    let einstieg = daten::einstieg((o.clone(), d, o.0.stand())).unwrap();
    assert!(!einstieg.vorschlaege.is_empty());
}

/// Kette wie `kern/tests/gross.rs`: je Ring drei Blöcke.
fn kette(ringe: usize) -> String {
    let mut text = String::from("quantity x0 [1] 0..\n");
    for i in 1..=ringe {
        let p = i - 1;
        writeln!(
            text,
            "quantity x{i} [1]\nquantity y{i} [1]\nquantity z{i} [1]"
        )
        .unwrap();
        writeln!(text, "block R{i}a: y{i}*z{i} = 2*x{p}").unwrap();
        writeln!(text, "block R{i}b: z{i} = y{i} + x{i}").unwrap();
        writeln!(text, "block R{i}c: 2*x{i}*y{i} = z{i}").unwrap();
    }
    text
}

#[test]
fn grosses_modell_bleibt_begrenzt() {
    let platz = Projektplatz::neu(&[("kette.wn", &kette(33_334))]);
    let o = platz.oeffne();
    // Die Ebene mit 100 000 Blöcken: keine Lage ohne Grenze, sondern „zu groß“ oder eine
    // begrenzte Lage.
    let bild = app::ebene::hole((
        o.clone(),
        datei("kette.wn"),
        o.0.stand(),
        Ebenenort::Oberste,
        None,
        Vec::new(),
    ));
    match bild {
        Bildantwort::ZuGross { elemente, grenze } => assert!(elemente > grenze),
        Bildantwort::Lage(l) => assert!(l.0.namen.len() <= 5_000, "{}", l.0.namen.len()),
        Bildantwort::Fehler(f) => panic!("{f:?}"),
    }
    // Eine Frage im Inneren rechnet nur ihren Ausschnitt.
    let mut stand = Fragestand::leer(datei("kette.wn").modell());
    stand.nimm_auf(g("x100"), Rolle::Bekannt("1".into()));
    stand.nimm_auf(g("x166"), Rolle::Gesucht);
    assert!(zahl(&o, &stand, "x166").is_some());
    let angaben =
        daten::angaben((o.clone(), daten::Gestalt::von(&stand.frage), o.0.stand())).unwrap();
    assert_eq!(angaben.groessen.len(), 2);
}

const A: &str = "quantity x  [m]  0..  \"Erste\"\nquantity y  [m]  0..  \"Zweite\"\n";
const B: &str = "quantity u  [m]  0..  \"Dritte\"\nquantity v  [m]  0..  \"Vierte\"\n";

#[test]
fn rueckgaengig_ueber_dateien() {
    let platz = Projektplatz::neu(&[("a.wn", A), ("b.wn", B)]);
    let o = platz.oeffne();
    let mut geschichte = Geschichte::default();
    // Wie `aendern::fuehre`: erst in a.wn, dann in b.wn; die Geschichte bleibt beim
    // Dateiwechsel stehen.
    for (d, element) in [("a.wn", "groesse:x"), ("b.wn", "groesse:u")] {
        let ziel = app::aendern::Ziel {
            datei: datei(d),
            ebene: Ebenenwahl::Oberste,
        };
        let e = befehl(&o.0, &ziel, Befehl::Entfernen(vec![element.to_owned()]));
        let Befehlsergebnis::Gespeichert { aenderungen, .. } = e else {
            panic!("{e:?}");
        };
        geschichte.gespeichert(Richtung::Neu, aenderungen);
    }
    assert!(!platz.text("a.wn").contains("quantity x"));
    assert!(!platz.text("b.wn").contains("quantity u"));

    // Rückgängig: erst b.wn, dann a.wn, jeweils an die Datei des Schritts.
    for erwartet in [("b.wn", B), ("a.wn", A)] {
        let schritt = geschichte.nimm_zurueck().and_then(Schritt::befehl).unwrap();
        let ziel = ziel_des_schritts(&schritt).unwrap();
        assert_eq!(ziel.datei, datei(erwartet.0));
        let e = befehl(&o.0, &ziel, schritt);
        let Befehlsergebnis::Gespeichert { aenderungen, .. } = e else {
            panic!("{e:?}");
        };
        geschichte.gespeichert(Richtung::Zurueck, aenderungen);
        assert_eq!(platz.text(erwartet.0), erwartet.1);
    }
    // Wiederholen bringt a.wn wieder in den geänderten Stand.
    let schritt = geschichte.nimm_vor().and_then(Schritt::befehl).unwrap();
    let ziel = ziel_des_schritts(&schritt).unwrap();
    let e = befehl(&o.0, &ziel, schritt);
    let Befehlsergebnis::Gespeichert { aenderungen, .. } = e else {
        panic!("{e:?}");
    };
    geschichte.gespeichert(Richtung::Vor, aenderungen);
    assert!(!platz.text("a.wn").contains("quantity x"));

    // Ändert jemand a.wn von außen, darf Rückgängig sie nicht überschreiben; der Schritt
    // bleibt in der Geschichte.
    let aussen = "quantity w [m] 0..\n";
    std::fs::write(platz.0.join("a.wn"), aussen).unwrap();
    assert!(wirknetz_platte::gleiche_ab(&o.0, &platz.0));
    let schritt = geschichte.nimm_zurueck().and_then(Schritt::befehl).unwrap();
    let ziel = ziel_des_schritts(&schritt).unwrap();
    let e = befehl(&o.0, &ziel, schritt.clone());
    assert!(
        !matches!(e, Befehlsergebnis::Gespeichert { .. }),
        "Rückgängig überschrieb eine Änderung von außen: {e:?}"
    );
    geschichte.zuruecklegen(Richtung::Zurueck, &schritt);
    assert!(geschichte.kann_zurueck());
    assert_eq!(platz.text("a.wn"), aussen);
}

#[test]
fn frage_stellen_rollen_und_speichern() {
    let platz = Projektplatz::mit_modellen(&["messgeraet_nachweise.wn"]);
    let o = platz.oeffne();
    let pfad = "messgeraet_nachweise.wn";
    let mut stand = gespeicherte_frage(&o, pfad, "Analyse");
    for gesucht in ["eps", "N", "m"] {
        assert!(zahl(&o, &stand, gesucht).is_some(), "{gesucht} ohne Zahl");
    }
    // Die Angaben zur Tabelle der Spalte kennen jede Größe der Frage.
    let angaben =
        daten::angaben((o.clone(), daten::Gestalt::von(&stand.frage), o.0.stand())).unwrap();
    assert_eq!(angaben.groessen.len(), stand.frage.groessen.len());
    // Rollen tauschen: m bekannt, rho gesucht; die Antwort rechnet rückwärts.
    let m = zahl(&o, &stand, "m").unwrap();
    stand.setze_rolle(
        &g("m"),
        app::fragen::Rollenwahl::Bekannt,
        Some(format!("{m}")),
    );
    stand.setze_rolle(&g("rho"), app::fragen::Rollenwahl::Gesucht, None);
    let rho = zahl(&o, &stand, "rho").unwrap();
    assert!((rho - 7850.0).abs() < 1e-6 * 7850.0, "rho = {rho}");
    // Speichern wie die Spalte Frage (über `aendern`: oberste Ebene der Datei): Danach ist
    // sie unter den gespeicherten und öffnet sich gleich.
    let ergebnis = o.0.befehl(&BefehlAnfrage {
        datei: datei(pfad),
        ebene: Ebenenwahl::Oberste,
        stand: o.0.stand(),
        befehl: Befehl::FrageSpeichern {
            name: "Rueckwaerts".into(),
            beschreibung: String::new(),
            abfrage: stand.paare(),
            ersetzen: false,
        },
        nur_vorschau: false,
    });
    assert!(
        matches!(ergebnis, Ok(Befehlsergebnis::Gespeichert { .. })),
        "{ergebnis:?}"
    );
    let wieder = gespeicherte_frage(&o, pfad, "Rueckwaerts");
    // Der Text ordnet Bekannte vor Gesuchte; dieselbe Frage heißt dieselben Rollen.
    let rollen = |s: &Fragestand| {
        let mut r: Vec<_> = s
            .frage
            .groessen
            .iter()
            .map(|e| (e.groesse.clone(), e.rolle.clone()))
            .collect();
        r.sort_by(|a, b| a.0.als_str().cmp(b.0.als_str()));
        r
    };
    assert_eq!(rollen(&wieder), rollen(&stand));
    assert_eq!(wieder.frage.start, stand.frage.start);
    assert!(platz.text(pfad).contains("question Rueckwaerts"));
}

#[test]
fn bestes_findet_und_uebernimmt() {
    let platz = Projektplatz::mit_modellen(&["messgeraet_nachweise.wn"]);
    let o = platz.oeffne();
    let mut stand = gespeicherte_frage(&o, "messgeraet_nachweise.wn", "Analyse");
    stand.nimm_auf(g("sig_zul"), Rolle::Bekannt("250e6".into()));
    stand.nimm_nachweis(protokoll::BlockName::neu("Spannungsnachweis"));
    stand.setze_ziel(Some(g("m")));
    stand.setze_richtung(Zielrichtung::Kleinstes);
    // Wie die Spalte Bestes: anhaken, dann den Suchbereich eintragen.
    for (frei, unten, oben) in [("b", 0.02, 0.2), ("h", 0.005, 0.05)] {
        stand.optimiere(&g(frei), true, None);
        stand.setze_suchbereich(&g(frei), Some(protokoll::Bereich { unten, oben }));
    }
    let anfrage = stand.bestes_anfrage().unwrap();
    let (zurueck, e) = daten::bestes((o.clone(), anfrage.clone(), o.0.stand()));
    assert_eq!(zurueck, anfrage);
    let antwort = e.unwrap();
    let BestesErgebnis::Gefunden { vorschlag, .. } = antwort.ergebnis else {
        panic!("{:?}", antwort.ergebnis);
    };
    let vorher = vorschlag.ziel_vorher.unwrap();
    assert!(vorschlag.ziel_nachher < vorher);
    // Übernehmen setzt die freien Größen; die Masse der Antwort ist dann die gefundene.
    let werte: Vec<(GroesseName, f64)> = vorschlag
        .frei
        .iter()
        .map(|f| (f.groesse.clone(), f.nachher))
        .collect();
    stand.uebernimm_vorschlag(&werte);
    let m = zahl(&o, &stand, "m").unwrap();
    assert!(
        (m - vorschlag.ziel_nachher).abs() < 1e-6 * m.abs(),
        "{m} gegen {}",
        vorschlag.ziel_nachher
    );
}

#[test]
fn skizze_laden_und_ziehen() {
    let platz = Projektplatz::mit_modellen(&["kragarm_formen.wn"]);
    let o = platz.oeffne();
    let anfrage = WerkzeugAnfrage {
        datei: datei("kragarm_formen.wn"),
        werkzeug: "Rechteck".into(),
        werte: Wertquelle::Zeichnung,
    };
    let lade = || match app::werkzeuge::lade((o.clone(), anfrage.clone(), o.0.stand())) {
        Ladung::Da(s) => s,
        anders => panic!("{anders:?}"),
    };
    let flaeche = |s: &protokoll::Werkzeugstand| {
        s.ergebnisse
            .iter()
            .find(|e| e.einheit.contains("mm^2") || e.einheit.contains("mm²"))
            .and_then(|e| e.wert)
            .unwrap()
    };
    let s = lade();
    let Werkzeuginhalt::Skizze(bild) = &s.inhalt;
    assert_eq!(bild.punkte.len(), 4);
    assert!((flaeche(&s) - 2400.0).abs() < 1e-6, "{}", flaeche(&s));
    // Ziehen und Loslassen wie die Skizze: die neuen Lagen der Punkte als Befehl.
    let ziel = app::aendern::Ziel {
        datei: anfrage.datei.clone(),
        ebene: Ebenenwahl::Oberste,
    };
    let e = befehl(
        &o.0,
        &ziel,
        Befehl::Werkzeug {
            werkzeug: anfrage.werkzeug.clone(),
            befehl: Werkzeugbefehl::Eigen(Werkzeugeigen::Skizze(Skizzenbefehl::Lagen(vec![
                ("B".into(), 80.0, 0.0),
                ("C".into(), 80.0, 40.0),
            ]))),
        },
    );
    assert!(matches!(e, Befehlsergebnis::Gespeichert { .. }), "{e:?}");
    let s = lade();
    assert!((flaeche(&s) - 3200.0).abs() < 1e-6, "{}", flaeche(&s));
}

#[test]
fn passende_nachweise_ohne_die_gewaehlten() {
    let platz = Projektplatz::mit_modellen(&["messgeraet_nachweise.wn"]);
    let o = platz.oeffne();
    let mut stand = gespeicherte_frage(&o, "messgeraet_nachweise.wn", "Auslegung");
    let passend = |s: &Fragestand| -> Vec<String> {
        daten::passende_nachweise((o.clone(), s.frage.clone(), o.0.stand()))
            .unwrap()
            .iter()
            .map(|b| b.name.name().als_str().to_owned())
            .collect()
    };
    // Beide Nachweise stehen schon in der Frage: keiner kommt noch dazu.
    assert!(!passend(&stand).iter().any(|n| n == "Spannungsnachweis"));
    // Herausgenommen lässt er sich wieder auswerten.
    stand.entferne_nachweis(&protokoll::BlockName::neu("Spannungsnachweis"));
    assert!(passend(&stand).iter().any(|n| n == "Spannungsnachweis"));
}

#[test]
fn finder_findet_und_fuehrt_hin() {
    let platz = Projektplatz::mit_modellen(&["getriebe_kette.wn"]);
    let o = platz.oeffne();
    let d = datei("getriebe_kette.wn");
    let funde =
        o.0.bestand()
            .finde(&protokoll::FindAnfrage {
                datei: d.clone(),
                text: "sigH".to_owned(),
            })
            .unwrap();
    // Die Größe im Teil s1 wird mit Teilpfad aufgenommen und führt in die Ebene.
    let fund = funde
        .iter()
        .find(|f| {
            matches!(app::finder::aufnahme(f),
                Some(app::finder::Aufnahme::Groesse(n)) if n == "s1.sigH1")
        })
        .unwrap();
    assert!(matches!(
        app::finder::ziel_von(fund),
        app::finder::Ziel::Ebene { .. }
    ));
    // Leerer Text in Fragen: Vorschläge zur Frage, jeder mit Grund.
    let mut stand = Fragestand::aus_paaren(d.modell(), &[], None);
    stand.nimm_auf(g("s1.sigH1"), Rolle::Gesucht);
    let vorschlaege = o.0.bestand().vorschlage(&d, &stand.frage).unwrap();
    assert!(!vorschlaege.is_empty());
}

#[test]
fn neue_datei_anlegen() {
    let platz = Projektplatz::neu(&[("balken.wn", "")]);
    let o = platz.oeffne();
    let pfad = app::dateiwahl::mit_endung("lager/neu");
    let a = o.0.lege_an(&protokoll::AnlegeAnfrage { pfad }).unwrap();
    assert_eq!(a.pfad, datei("lager/neu.wn"));
    assert!(platz.0.join("lager/neu.wn").exists());
    assert!(
        o.0.bestand()
            .dateiliste()
            .dateien
            .iter()
            .any(|e| e.pfad == a.pfad)
    );
    // Anlegen über eine bestehende Datei geht nicht.
    assert!(
        o.0.lege_an(&protokoll::AnlegeAnfrage {
            pfad: "balken.wn".to_owned()
        })
        .is_err()
    );
}

const LAGER: &str = "quantity F     [N] 0.. \"Last\"
quantity L     [1] 0.. \"Lebensdauer\"
quantity L_min [1] 0.. \"Geforderte Lebensdauer\"
block Lebensdauer: L = (C/F)^3
block Nachweis Lebensdauer: L >= L_min

variants Lager: C [N] 0.. \"Tragzahl\"
    \"L1\": 1000
    \"L2\": 2000
    \"L3\": 3000
    \"L4\": 4000
    \"L5\": 5000

question Lebensdauer \"Welches Lager hält?\"
    known F = 1000[N], L_min = 20
    find  L
    checks Nachweis Lebensdauer
    known  Lager = \"L1\"
end
";

#[test]
fn katalog_je_zeile_mit_fortschritt_und_erster_haltender() {
    let platz = Projektplatz::neu(&[("lager.wn", LAGER)]);
    let o = platz.oeffne();
    let stand = gespeicherte_frage(&o, "lager.wn", "Lebensdauer");
    let anfrage = protokoll::WahlverlaufAnfrage {
        frage: stand.frage.clone(),
        auswahl: protokoll::AuswahlName::neu("Lager"),
    };
    // Wie die Ansicht: mit Griff für Fortschritt.
    let f = app::arbeit::Fortschritt::default();
    let w = daten::wahlverlauf(Some((
        o.clone(),
        anfrage.clone(),
        o.0.stand(),
        f.clone(),
        0,
    )))
    .unwrap()
    .unwrap();
    assert_eq!(w.gesamt, 5);
    assert_eq!(f.stand(), (5, 5));
    // L = (C/F)^3 >= 20 heißt C/F >= 2,72: erst L3 hält.
    assert_eq!(w.erste_haltende, Some(protokoll::ZeilenName::neu("L3")));
    // Abbruch nach zwei Zeilen.
    let r =
        o.0.bestand()
            .wahlverlauf_mit(&anfrage, &mut |fertig, _| fertig < 2);
    assert!(r.is_err());
}

/// Die Welle aus dem Konzept (Kern-Test `abtasten.rs`).
const WELLE_TEXT: &str = "\
sketch Welle [mm] \"Kontur der Welle über der Drehachse\"
    point O 0, 0
    point A 0, 15
    point B 40, 15
    point C 40, 20
    point D 120, 20
    point E 120, 15
    point F 160, 15
    point G 160, 0
    line O A
    line A B
    line B C
    line C D
    line D E
    line E F
    line F G
    line G O
    fix O = 0, 0
    fix A = 0, 15
    fix B = 40, 15
    fix C = 40, 20
    fix D = 120, 20
    fix E = 120, 15
    fix F = 160, 15
    fix G = 160, 0
end
";

#[test]
fn verlauf_abgreifen_schreibt_gueltigen_text_in_einem_schritt() {
    use app::werkzeuge::abgreifen::{Richtung as R, Wahl, Was};
    let platz = Projektplatz::neu(&[("w.wn", WELLE_TEXT)]);
    let o = platz.oeffne();
    let ziel = app::aendern::Ziel {
        datei: datei("w.wn"),
        ebene: Ebenenwahl::Oberste,
    };
    let wahl = |was: Was, name: &str, lauf_neu: bool| Wahl {
        skizze: "Welle".into(),
        einheit: "mm".into(),
        richtung: R::Dreh,
        was,
        lauf: "z".into(),
        lauf_neu,
        bezug: None,
        weg: None,
        name: name.into(),
        groesse_einheit: was.einheit("mm"),
        beschreibung: "Test".into(),
    };
    let stand = o.0.stand();
    let e = befehl(&o.0, &ziel, wahl(Was::Durchmesser, "d", true).befehl());
    let Befehlsergebnis::Gespeichert { aenderungen, .. } = e else {
        panic!("{e:?}");
    };
    assert_eq!(aenderungen.len(), 1, "ein Rückgängig-Schritt");
    assert_eq!(o.0.stand(), stand.naechster());
    // Die zweite Größe nutzt die vorhandene Laufgröße.
    let e = befehl(&o.0, &ziel, wahl(Was::Axial, "I", false).befehl());
    assert!(matches!(e, Befehlsergebnis::Gespeichert { .. }), "{e:?}");
    // Der Text ist ausgerichtet; Leerraum zählt nicht.
    let text = platz
        .text("w.wn")
        .lines()
        .map(|z| z.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("quantity L_z [mm] = Welle.max_x()"), "{text}");
    assert!(text.contains("domain z [mm] 0..L_z"), "{text}");
    assert!(
        text.contains("quantity d(z) [mm] = 2*Welle.top(z)"),
        "{text}"
    );
    assert!(
        text.contains("quantity I(z) [mm^4] = Welle.revolve_inertia(z)"),
        "{text}"
    );
    // Die Skizze weiß, über welcher Laufgröße sie abgetastet wird (für das Lineal).
    let anfrage = WerkzeugAnfrage {
        datei: datei("w.wn"),
        werkzeug: "Welle".into(),
        werte: Wertquelle::Zeichnung,
    };
    let Ladung::Da(stand) = app::werkzeuge::lade((o.clone(), anfrage, o.0.stand())) else {
        panic!("Skizze lädt nicht");
    };
    let Werkzeuginhalt::Skizze(bild) = &stand.inhalt;
    assert_eq!(bild.abtastungen.len(), 1, "{:?}", bild.abtastungen);
    let abt = &bild.abtastungen[0];
    assert_eq!(abt.lauf, "z");
    assert_eq!(abt.achse, protokoll::Skizzenachse::X);
    assert_eq!(abt.bezug, None);
    assert_eq!(abt.nullpunkt, Some(0.0));
    assert!(abt.funktionen.contains(&"top".to_owned()), "{abt:?}");
    assert!(
        abt.funktionen.contains(&"revolve_inertia".to_owned()),
        "{abt:?}"
    );
    // Die Spanne `0..L_z` hängt an der Skizze selbst und lässt sich ohne Lösung des Modells
    // nicht bilden; das Lineal zeigt dann die Ausdehnung der Skizze.
    assert_eq!(abt.spanne, None, "{abt:?}");
    // Was das Werkzeug schreibt, lädt der Kern fehlerfrei.
    let dateiinfo =
        o.0.bestand()
            .uebersicht(&protokoll::UebersichtAnfrage {
                datei: datei("w.wn"),
                unter: None,
            })
            .unwrap();
    assert!(dateiinfo.groessen.iter().any(|g| g.name.to_string() == "I"));
}

#[test]
fn verlauf_bild_enthaelt_die_abgetastete_skizze_in_der_lage_der_antwort() {
    let text = format!(
        "{WELLE_TEXT}
domain z [m] 0..L \"Ort entlang der Welle\"

quantity L [m] 0..10 \"Länge\"
quantity E [Pa] 0.. \"Elastizitätsmodul\"
quantity F [N] -1e7..1e7 \"Einzellast\"
quantity a [m] 0.. \"Ort der Last\"
quantity I(z) [m^4] \"Flächenmoment\"
quantity w(z) [m] \"Durchbiegung\"
quantity phi(z) [1] \"Neigung\"
quantity M(z) [N*m] \"Biegemoment\"
quantity V(z) [N] \"Querkraft\"

block Flächenmoment: I = Welle.revolve_inertia(z)
block Balken:
    Biegelinie: der(w) = phi
    Krümmung: der(phi) = -M/(E*I)
    Momentenverlauf: der(M) = V
    Gleichgewicht: der(V) = 0[N/m]
block Last: jump(V, a) = -F
block Lagerung:
    Lager links: w(0[m]) = 0[m]
    Lager rechts: w(L) = 0[m]
    Moment links: M(0[m]) = 0[N*m]
    Moment rechts: M(L) = 0[N*m]

question Biegung \"Biegelinie\"
    known E = 210[GPa], F = 1000[N], a = 0.08[m], L = 0.16[m]
    find  w
end
"
    );
    let platz = Projektplatz::neu(&[("w.wn", &text)]);
    let o = platz.oeffne();
    let stand = gespeicherte_frage(&o, "w.wn", "Biegung");
    let a = daten::antwort((o.clone(), stand.frage.clone(), o.0.stand()))
        .unwrap()
        .unwrap();
    let bild = a.laeufe.first().expect("Verlauf über z");
    assert_eq!(bild.skizzen.len(), 1, "{:?}", bild.skizzen);
    let s = &bild.skizzen[0];
    assert_eq!(s.name, "Welle");
    // Kontur in der Einheit der Laufgröße (m): die Welle ist 160 mm lang, bis 20 mm hoch.
    let (zmax, ymax) = s
        .umriss
        .iter()
        .flatten()
        .fold((f64::MIN, f64::MIN), |(z, y), p| (z.max(p[0]), y.max(p[1])));
    assert!((zmax - 0.16).abs() < 1e-9, "{zmax}");
    assert!((ymax - 0.02).abs() < 1e-9, "{ymax}");
    assert!(s.funktionen.contains(&"revolve_inertia".to_owned()));
    assert!(
        s.punkte
            .iter()
            .any(|(n, z)| n == "B" && (z - 0.04).abs() < 1e-9)
    );
}

#[test]
fn streifen_folgt_den_bekannten_massen_der_frage() {
    // „Live“: Ein Regler der Frage (hier l1) ändert die Lage der Skizze in der Antwort; der
    // Streifen über den Kurven folgt, ohne dass die Skizze gezogen wird.
    let platz = Projektplatz::mit_modellen(&["welle.wn"]);
    let ordner = platz.oeffne();
    let mut stand = gespeicherte_frage(&ordner, "welle.wn", "Durchbiegung");
    let punkt_b = |stand: &Fragestand| {
        let antwort = daten::antwort((ordner.clone(), stand.frage.clone(), ordner.0.stand()))
            .unwrap()
            .unwrap();
        let bild = antwort.laeufe.first().expect("Verlauf über z");
        let skizze = bild.skizzen.first().expect("abgetastete Skizze");
        skizze
            .punkte
            .iter()
            .find(|(n, _)| n == "B")
            .map(|(_, z)| *z)
            .expect("Punkt B")
    };
    let vorher = punkt_b(&stand);
    // Der Regler setzt den Wert des bekannten l1.
    for e in &mut stand.frage.groessen {
        if e.groesse == g("l1") {
            e.rolle = Rolle::Bekannt("60[mm]".to_owned());
        }
    }
    let nachher = punkt_b(&stand);
    assert!((vorher - 0.04).abs() < 1e-9, "{vorher}");
    assert!((nachher - 0.06).abs() < 1e-9, "{nachher}");
}

/// Skizze mit Weg (Strecke, Viertelkreis, Strecke) und einem Verlauf über seine Bogenlänge.
const WEG_TEXT: &str = "\
sketch Bahn [mm] \"Bahn\"
    point O 0, 0
    point A 100, 0
    point M 100, 50
    point B 150, 50
    point C 150, 150
    line O A
    arc M A B
    line B C
    path Weg O A B C
    fix O = 0, 0
    fix A = 100, 0
    fix M = 100, 50
    horizontal M B
    fix C = 150, 150
end
";

#[test]
fn weg_abgreifen_zeigt_wege_marken_und_stuetzen() {
    use app::werkzeuge::abgreifen::{Richtung as R, Wahl, Was};
    let platz = Projektplatz::neu(&[("b.wn", WEG_TEXT)]);
    let o = platz.oeffne();
    let ziel = app::aendern::Ziel {
        datei: datei("b.wn"),
        ebene: Ebenenwahl::Oberste,
    };
    let wahl = Wahl {
        skizze: "Bahn".into(),
        einheit: "mm".into(),
        richtung: R::Weg,
        was: Was::WegHoehe,
        lauf: "s".into(),
        lauf_neu: true,
        bezug: None,
        weg: Some("Weg".into()),
        name: "h".into(),
        groesse_einheit: Was::WegHoehe.einheit("mm"),
        beschreibung: String::new(),
    };
    assert_eq!(wahl.formel(), "Bahn.Weg.y_at(s)");
    let e = befehl(&o.0, &ziel, wahl.befehl());
    assert!(matches!(e, Befehlsergebnis::Gespeichert { .. }), "{e:?}");
    let text = platz
        .text("b.wn")
        .lines()
        .map(|z| z.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        text.contains("domain s [mm] 0..Bahn.Weg.length()"),
        "{text}"
    );
    assert!(
        text.contains("quantity h(s) [mm] = Bahn.Weg.y_at(s)"),
        "{text}"
    );
    // Die Skizze nennt Weg und Abtastung: Marken statt Lineal.
    let anfrage = WerkzeugAnfrage {
        datei: datei("b.wn"),
        werkzeug: "Bahn".into(),
        werte: Wertquelle::Zeichnung,
    };
    let Ladung::Da(stand) = app::werkzeuge::lade((o.clone(), anfrage, o.0.stand())) else {
        panic!("Skizze lädt nicht");
    };
    let Werkzeuginhalt::Skizze(bild) = &stand.inhalt;
    assert_eq!(bild.wege.len(), 1, "{:?}", bild.wege);
    let w = &bild.wege[0];
    assert_eq!(w.name, "Weg");
    assert_eq!(w.stuecke.len(), 3);
    assert!(
        (w.laenge - (200.0 + 25.0 * std::f64::consts::PI)).abs() < 1e-6,
        "{w:?}"
    );
    let abt = bild.abtastungen.first().expect("Abtastung über s");
    assert_eq!(abt.achse, protokoll::Skizzenachse::Weg);
    assert_eq!(abt.weg.as_deref(), Some("Weg"));
}

#[test]
fn streifen_zeigt_den_weg_mit_stuetzen_in_der_einheit_der_laufgroesse() {
    let platz = Projektplatz::mit_modellen(&["rohrleitung.wn"]);
    let ordner = platz.oeffne();
    let stand = gespeicherte_frage(&ordner, "rohrleitung.wn", "Druck");
    let antwort = daten::antwort((ordner.clone(), stand.frage.clone(), ordner.0.stand()))
        .unwrap()
        .unwrap();
    let bild = antwort.laeufe.first().expect("Verlauf über s");
    let k = bild.skizzen.first().expect("Skizze des Wegs");
    let weg = k.weg.as_ref().expect("Weg");
    assert_eq!(weg.name, "Weg");
    let (erste, letzte) = (weg.stuetzen.first().unwrap(), weg.stuetzen.last().unwrap());
    // Bogenlänge in m (Einheit von s), Lage in m (Einheit der Skizze).
    let laenge = 60.0 + 5.0 * std::f64::consts::PI;
    assert!(erste.0.abs() < 1e-12 && erste.1 == [0.0, 0.0], "{erste:?}");
    assert!((letzte.0 - laenge).abs() < 1e-9, "{letzte:?}");
    assert!((letzte.1[0] - 60.0).abs() < 1e-9 && (letzte.1[1] - 20.0).abs() < 1e-9);
    assert!(weg.stuetzen.windows(2).all(|p| p[0].0 <= p[1].0));
}

const RECHTECK: &str = "quantity x [m] 0.1..9.9\nquantity A [m^2] 0..\n\
block Flaeche: A = x*(10[m] - x)\n";

fn rechteck_frage() -> Fragestand {
    let mut stand = Fragestand::leer(datei("rechteck.wn").modell());
    stand.nimm_auf(g("A"), Rolle::Bekannt("16[m^2]".to_owned()));
    stand.nimm_auf(g("x"), Rolle::Gesucht);
    stand
}

#[test]
fn weitere_loesung_wird_gefunden_und_die_suche_laesst_sich_abbrechen() {
    use app::arbeit::Fortschritt;
    use app::fragen::weitere::suche;
    let platz = Projektplatz::neu(&[("rechteck.wn", RECHTECK)]);
    let o = platz.oeffne();
    let stand = rechteck_frage();
    let schluessel = (o.clone(), stand.frage.clone(), o.0.stand());
    let a = suche(schluessel.clone(), Some(128), &Fortschritt::default()).unwrap();
    let wert = |l: &[protokoll::Groessenwert]| l.iter().find(|w| w.groesse == g("x")).unwrap().wert;
    assert_eq!(a.teile.len(), 1, "{a:?}");
    assert!((wert(&a.teile[0].jetzt) - 2.0).abs() < 1e-6);
    assert!((wert(&a.teile[0].nebenloesungen[0].belegung) - 8.0).abs() < 1e-6);
    assert!(!a.begrenzt && !a.abgebrochen);
    // Ein Griff, der schon abgebrochen ist, beendet die Suche vor dem ersten Lauf.
    let griff = Fortschritt::default();
    griff.brich_ab();
    let a = suche(schluessel, None, &griff).unwrap();
    assert!(a.abgebrochen && a.teile.is_empty(), "{a:?}");
}

#[test]
fn diese_nehmen_macht_die_andere_loesung_zur_antwort() {
    use app::arbeit::Fortschritt;
    use app::fragen::weitere::{punkt_befehl, suche};
    let platz = Projektplatz::neu(&[("rechteck.wn", RECHTECK)]);
    let o = platz.oeffne();
    let mut stand = rechteck_frage();
    let erste = suche(
        (o.clone(), stand.frage.clone(), o.0.stand()),
        None,
        &Fortschritt::default(),
    )
    .unwrap();
    assert!((zahl(&o, &stand, "x").unwrap() - 2.0).abs() < 1e-6);
    // Ein Punkt mit den Werten der Nebenlösung, in einem Befehl.
    let ziel = app::aendern::Ziel {
        datei: datei("rechteck.wn"),
        ebene: Ebenenwahl::Oberste,
    };
    let anlegen = punkt_befehl(
        "Loesung_2",
        &erste.teile[0].nebenloesungen[0],
        &erste.verzeichnis,
    );
    let Befehlsergebnis::Gespeichert { waehle, .. } = befehl(&o.0, &ziel, anlegen) else {
        panic!("Punkt nicht gespeichert");
    };
    // Der Dienst nennt den Namen, den der Punkt bekam; ihn trägt die App als Startpunkt ein.
    assert_eq!(waehle.as_deref(), Some("punkt:Loesung_2"));
    stand.frage.start = Some(protokoll::PunktName::neu("Loesung_2"));
    assert!((zahl(&o, &stand, "x").unwrap() - 8.0).abs() < 1e-6);
    // Die bisherige Lösung erscheint jetzt als Nebenlösung.
    let a = suche(
        (o.clone(), stand.frage.clone(), o.0.stand()),
        None,
        &Fortschritt::default(),
    )
    .unwrap();
    let teil = &a.teile[0];
    let wert = |l: &[protokoll::Groessenwert]| l.iter().find(|w| w.groesse == g("x")).unwrap().wert;
    assert!((wert(&teil.jetzt) - 8.0).abs() < 1e-6);
    assert!((wert(&teil.nebenloesungen[0].belegung) - 2.0).abs() < 1e-6);
}

#[test]
fn startpunkt_der_nicht_erreicht_wird_steht_in_der_antwort() {
    let platz = Projektplatz::neu(&[("rechteck.wn", RECHTECK)]);
    let o = platz.oeffne();
    let mut stand = rechteck_frage();
    let ziel = app::aendern::Ziel {
        datei: datei("rechteck.wn"),
        ebene: Ebenenwahl::Oberste,
    };
    // x = 5 m ist der Scheitel der Parabel: Von dort kommt Newton nicht zu A = 16 m².
    befehl(
        &o.0,
        &ziel,
        Befehl::PunktAnlegen {
            name: "Scheitel".into(),
            werte: vec![("x".into(), "5[m]".into())],
            wahlen: Vec::new(),
            ersetzen: false,
        },
    );
    stand.frage.start = Some(protokoll::PunktName::neu("Scheitel"));
    let antwort = daten::antwort((o.clone(), stand.frage.clone(), o.0.stand()))
        .unwrap()
        .unwrap();
    let s = antwort.start_auskunft;
    assert!(s.start_verfehlt + s.nach_anlauf > 0, "{s:?}");
    assert_eq!(antwort.start, stand.frage.start);
}

#[test]
fn bereich_einengen_schreibt_den_bereich_und_die_frage_bleibt_bei_einer_loesung() {
    use app::arbeit::Fortschritt;
    use app::fragen::weitere::{engen_ein, suche};
    let platz = Projektplatz::neu(&[("rechteck.wn", RECHTECK)]);
    let o = platz.oeffne();
    let stand = rechteck_frage();
    let angaben =
        daten::angaben((o.clone(), daten::Gestalt::von(&stand.frage), o.0.stand())).unwrap();
    let info = angaben.groessen.iter().find(|i| i.name == g("x")).unwrap();
    let ziel = app::aendern::Ziel {
        datei: datei("rechteck.wn"),
        ebene: Ebenenwahl::Oberste,
    };
    // Grenze 5 m, die größere Hälfte behalten: Aus 0.1..9.9 wird 5..9.9; die Suche findet
    // keine weitere Lösung mehr, die Antwort ist x = 8 m.
    let b = engen_ein(info, 5.0, false).unwrap();
    assert!(matches!(
        befehl(&o.0, &ziel, b),
        Befehlsergebnis::Gespeichert { .. }
    ));
    assert!(platz.text("rechteck.wn").contains("5..9.9"));
    let a = suche(
        (o.clone(), stand.frage.clone(), o.0.stand()),
        None,
        &Fortschritt::default(),
    )
    .unwrap();
    assert!(a.teile.is_empty(), "{a:?}");
    assert!((zahl(&o, &stand, "x").unwrap() - 8.0).abs() < 1e-6);
}

#[test]
fn rueckgaengig_nach_diese_nehmen_geht_auf_den_vorigen_startpunkt_zurueck() {
    use app::arbeit::Fortschritt;
    use app::fragen::weitere::{punkt_befehl, startpunkt_zurueck, suche};
    let platz = Projektplatz::neu(&[("rechteck.wn", RECHTECK)]);
    let o = platz.oeffne();
    let mut stand = rechteck_frage();
    let erste = suche(
        (o.clone(), stand.frage.clone(), o.0.stand()),
        None,
        &Fortschritt::default(),
    )
    .unwrap();
    let ziel = app::aendern::Ziel {
        datei: datei("rechteck.wn"),
        ebene: Ebenenwahl::Oberste,
    };
    let anlegen = punkt_befehl(
        "Loesung_2",
        &erste.teile[0].nebenloesungen[0],
        &erste.verzeichnis,
    );
    let Befehlsergebnis::Gespeichert { aenderungen, .. } = befehl(&o.0, &ziel, anlegen) else {
        panic!("Punkt nicht gespeichert");
    };
    let mut geschichte = Geschichte::default();
    geschichte.gespeichert(Richtung::Neu, aenderungen);
    let neu = protokoll::PunktName::neu("Loesung_2");
    stand.frage.start = Some(neu.clone());
    let genommen = (neu, None);
    // Rückgängig: Der Punkt ist weg, die Frage zeigt noch auf ihn.
    let schritt = geschichte.nimm_zurueck().and_then(Schritt::befehl).unwrap();
    let ziel = ziel_des_schritts(&schritt).unwrap();
    befehl(&o.0, &ziel, schritt);
    let fehler = daten::antwort((o.clone(), stand.frage.clone(), o.0.stand()))
        .unwrap()
        .unwrap_err();
    assert_eq!(
        startpunkt_zurueck(stand.frage.start.as_ref(), &fehler, Some(&genommen)),
        Some(None)
    );
    // Ohne den Vermerk, oder bei einem anderen Fehler, bleibt die Frage, wie sie ist.
    assert_eq!(
        startpunkt_zurueck(stand.frage.start.as_ref(), &fehler, None),
        None
    );
    stand.frage.start = None;
    assert!(zahl(&o, &stand, "x").is_some());
}

#[test]
fn auf_erreichbaren_wert_setzen_loest_die_frage() {
    use app::fragen::weitere::erreichbar_text;
    let platz = Projektplatz::neu(&[("rechteck.wn", RECHTECK)]);
    let o = platz.oeffne();
    let mut stand = rechteck_frage();
    stand.setze_wert(&g("A"), "25.1[m^2]".to_owned());
    let fehler = daten::antwort((o.clone(), stand.frage.clone(), o.0.stand()))
        .unwrap()
        .unwrap_err();
    let protokoll::FrageFehler::NichtErreichbar { erreichbar, .. } = fehler else {
        panic!("{fehler:?}");
    };
    assert!(erreichbar.erreichbar <= 25.0 + 1e-9, "{erreichbar:?}");
    stand.setze_wert(&g("A"), erreichbar_text(&erreichbar));
    let x = zahl(&o, &stand, "x").unwrap();
    assert!((x - 5.0).abs() < 0.2, "x = {x}");
}

#[test]
fn befehle_aus_dem_bild_formatieren_die_geschriebene_datei() {
    let platz = Projektplatz::neu(&[(
        "a.wn",
        "quantity x [m] 0.. \"Erste\"\nquantity yy [mm] 0.. \"Zweite\"\nquantity z [m] \"Dritte\"\n",
    )]);
    let o = platz.oeffne();
    let ziel = app::aendern::Ziel {
        datei: datei("a.wn"),
        ebene: Ebenenwahl::Oberste,
    };
    let e = befehl(&o.0, &ziel, Befehl::Entfernen(vec!["groesse:z".to_owned()]));
    assert!(matches!(e, Befehlsergebnis::Gespeichert { .. }), "{e:?}");
    // Die Spalten der übrigen Zeilen sind ausgerichtet, obwohl der Befehl sie nicht anfasst.
    assert_eq!(
        platz.text("a.wn"),
        "quantity x   [m]   0..  \"Erste\"\nquantity yy  [mm]  0..  \"Zweite\"\n"
    );
}
