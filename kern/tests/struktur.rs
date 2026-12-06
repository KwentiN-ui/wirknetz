//! Strukturanalyse: Sackgassen der lokalen Suche und linearer Aufwand.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::fmt::Write as _;

use wirknetz_kern::{
    Belegung, Frage, GepruefteFrage, Modell, Ort, Struktur, StrukturFehler, lies_modell,
};

fn modell(groessen: &str, bloecke: &str) -> Modell {
    let mut text = String::new();
    for g in groessen.split_whitespace() {
        writeln!(text, "groesse {g} [1]").unwrap();
    }
    text.push_str(bloecke);
    lies_modell(&text).unwrap()
}

fn pruefe<'m>(
    struktur: &Struktur<'m>,
    bekannt: &[&str],
    gesucht: &[&str],
) -> Result<GepruefteFrage<'m>, StrukturFehler> {
    struktur.pruefe(&Frage::aus_namen(struktur.modell(), bekannt, gesucht).unwrap())
}

fn bloecke_im_ausschnitt(frage: &GepruefteFrage<'_>) -> Vec<String> {
    let mut namen: Vec<String> = frage
        .teile()
        .iter()
        .flat_map(wirknetz_kern::Teil::bloecke)
        .map(|b| frage.blockname(b).name().to_owned())
        .collect();
    namen.sort();
    namen
}

/// Löst die Frage mit Startwert 1 für alles und gibt den Wert der ersten gesuchten Größe.
fn loese(frage: &GepruefteFrage<'_>, bekannt: &[(&str, f64)]) -> f64 {
    let modell = frage.modell();
    let mut belegung = Belegung::neu();
    for g in frage.groessen_im_ausschnitt() {
        belegung.setze(g, 1.0);
    }
    for (name, wert) in bekannt {
        belegung.setze(modell.groesse_id(name).unwrap(), *wert);
    }
    let loesung = Ort::neu(frage, &belegung).unwrap().loese();
    let loesung = match loesung {
        Ok(l) => l,
        Err(f) => panic!("{f}"),
    };
    loesung.wert(frage.gesucht()[0]).unwrap()
}

#[test]
fn sackgasse_wird_verlassen() {
    // A fuehrt zu y, C kann y nur mit zwei weiteren Unbekannten festlegen: Sackgasse.
    // Richtig ist x = u + v = 2k + 3k.
    let modell = modell(
        "x y q r u v k",
        "block A: x = y\nblock C: y = q*r\nblock B: x = u + v\nblock U: u = 2*k\nblock V: v = 3*k\n",
    );
    let struktur = Struktur::neu(&modell);
    let frage = pruefe(&struktur, &["k"], &["x"]).unwrap();
    assert_eq!(bloecke_im_ausschnitt(&frage), vec!["B", "U", "V"]);
    assert!((loese(&frage, &[("k", 1.0)]) - 5.0).abs() < 1e-12);
}

#[test]
fn sackgasse_in_tiefe_zwei() {
    let modell = modell(
        "x y z q r u v k",
        "block A: x = y\nblock A2: y = 2*z\nblock C: z = q*r\n\
         block B: x = u + v\nblock U: u = 2*k\nblock V: v = 3*k\n",
    );
    let struktur = Struktur::neu(&modell);
    let frage = pruefe(&struktur, &["k"], &["x"]).unwrap();
    assert_eq!(bloecke_im_ausschnitt(&frage), vec!["B", "U", "V"]);
    assert!((loese(&frage, &[("k", 2.0)]) - 10.0).abs() < 1e-12);
}

#[test]
fn sackgasse_hinter_einem_ring() {
    // y, w, p bilden einen Ring (R1, R2), hinter dem die Sackgasse C liegt.
    let modell = modell(
        "x y w p q r u v k",
        "block A: x = y\nblock R1: y*w = 2*p\nblock R2: y + w = 3*p\nblock C: p = q*r\n\
         block B: x = u + v\nblock U: u = 2*k\nblock V: v = 3*k\n",
    );
    let struktur = Struktur::neu(&modell);
    let frage = pruefe(&struktur, &["k"], &["x"]).unwrap();
    assert_eq!(bloecke_im_ausschnitt(&frage), vec!["B", "U", "V"]);
    // Ist x bekannt, legt der Ausschnitt für y den Ring mit fest.
    let frage = pruefe(&struktur, &["k"], &["x", "p"]).unwrap();
    assert_eq!(
        bloecke_im_ausschnitt(&frage),
        vec!["A", "B", "R1", "R2", "U", "V"]
    );
}

#[test]
fn echte_unbestimmtheit_bleibt_ein_fehler() {
    let modell = modell(
        "x y q r k",
        "block A: x = y\nblock C: y = q*r\nblock K: q = 2*k\n",
    );
    let struktur = Struktur::neu(&modell);
    let fehler = pruefe(&struktur, &["k"], &["x"]).unwrap_err();
    let StrukturFehler::Unbestimmt { gesucht, frei, .. } = &fehler else {
        panic!("Unbestimmt erwartet, nicht {fehler}");
    };
    assert_eq!(gesucht, &vec!["x".to_owned()]);
    assert_eq!(frei.len(), 1, "{fehler}");
    assert!(
        fehler
            .to_string()
            .starts_with("unbestimmt: x; es fehlt 1 Gleichung oder bekannte Größe, etwa: ")
    );
    // Mit r bekannt ist alles bestimmt.
    let frage = pruefe(&struktur, &["k", "r"], &["x"]).unwrap();
    assert!((loese(&frage, &[("k", 1.0), ("r", 3.0)]) - 6.0).abs() < 1e-12);
}

/// Kette `x0 = k`, `x_i = 1.001 * x_(i-1)`, gesucht das letzte Glied.
fn kette(glieder: usize) -> Modell {
    let mut text = String::from("groesse k [1]\ngroesse x0 [1]\nblock K: x0 = k\n");
    for i in 1..=glieder {
        let p = i - 1;
        writeln!(text, "groesse x{i} [1]\nblock G{i}: x{i} = 1.001*x{p}").unwrap();
    }
    lies_modell(&text).unwrap()
}

#[test]
fn rechenkette_kostet_linear() {
    let mut je_block = Vec::new();
    for glieder in [999, 99_999] {
        let modell = kette(glieder);
        let struktur = Struktur::neu(&modell);
        let letzte = format!("x{glieder}");
        let t = std::time::Instant::now();
        let frage = pruefe(&struktur, &["k"], &[&letzte]).unwrap();
        let zeit_pruefen = t.elapsed();
        assert_eq!(frage.anzahl_bloecke(), glieder + 1);
        je_block.push(frage.besuchte_nachbarn() / frage.anzahl_bloecke());
        let t = std::time::Instant::now();
        let wert = loese(&frage, &[("k", 1.0)]);
        println!(
            "Rechenkette mit {} Blöcken im Ausschnitt: prüfen {zeit_pruefen:.2?}, rechnen {:.2?}, {} Nachbarschaften gelesen",
            frage.anzahl_bloecke(),
            t.elapsed(),
            frage.besuchte_nachbarn()
        );
        let soll = 1.001_f64.powi(i32::try_from(glieder).unwrap());
        assert!((wert / soll - 1.0).abs() < 1e-9, "{wert} statt {soll}");
    }
    // Gleich viele gelesene Nachbarschaften je Block bei 1 000 und 100 000 Blöcken.
    assert_eq!(je_block[0], je_block[1]);
    assert!(je_block[0] <= 3, "{je_block:?}");
}

#[test]
fn messgeraet_ohne_h_nennt_einen_freiheitsgrad() {
    let modell = lies_modell(include_str!("../../modelle/messgeraet.wn")).unwrap();
    let struktur = Struktur::neu(&modell);
    let fehler = pruefe(&struktur, &["S", "L", "c", "b", "E", "rho"], &["eps"]).unwrap_err();
    let StrukturFehler::Unbestimmt { gesucht, frei, .. } = &fehler else {
        panic!("Unbestimmt erwartet, nicht {fehler}");
    };
    assert_eq!(gesucht, &vec!["eps".to_owned()]);
    assert_eq!(frei.len(), 1, "{fehler}");
}
