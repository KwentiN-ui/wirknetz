//! Bereiche mit einer offenen Seite: `0..` (nach oben offen, positiv) und `..50` (nach unten
//! offen). Lesen und Schreiben, Wertart, Lösen mit Startwert null, Meldungen und die
//! Korrektur am Punktwert null einer Größe mit Bereich ab null.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::float_cmp,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen; exakte Grenzen"
)]

use wirknetz_kern::bibliothek::KeineQuelle;
use wirknetz_kern::bild::Hinweisursache;
use wirknetz_kern::korrektur::Korrektur;
use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::textstelle::Element;
use wirknetz_kern::{
    Belegung, Frage, GroesseId, Modell, Ort, RechenFehler, Struktur, Wertart, lies_modell,
};

fn id(modell: &Modell, name: &str) -> GroesseId {
    modell
        .groesse_id(name)
        .unwrap_or_else(|| panic!("Größe {name} fehlt"))
}

/// Ein Fahrzeug, das aus `v0` um `dv` schneller wird; `v0` darf null sein, `v` ist frei.
const FAHRT: &str = "quantity v0 [m/s] -5.. \"Anfangsgeschwindigkeit\"\n\
                     quantity dv [m/s] ..50 \"Zuwachs\"\n\
                     quantity v  [m/s]\n\
                     quantity t  [s]   1..\n\
                     quantity s  [m]   0..\n\
                     block Ende: v = v0 + dv\n";

fn rechne(modell: &Modell, bekannt: &[(&str, f64)], gesucht: &str) -> Result<f64, RechenFehler> {
    let struktur = Struktur::neu(modell);
    let namen: Vec<&str> = bekannt.iter().map(|(n, _)| *n).collect();
    let frage = Frage::aus_namen(modell, &namen, &[gesucht]).unwrap();
    let frage = struktur.pruefe(&frage).unwrap();
    let mut belegung = Belegung::neu();
    for (name, wert) in bekannt {
        belegung.setze(id(modell, name), *wert);
    }
    let loesung = Ort::neu(&frage, &belegung)?.loese()?;
    Ok(loesung.wert(id(modell, gesucht)).unwrap())
}

#[test]
fn liest_und_schreibt_offene_seiten() {
    let modell = lies_modell(FAHRT).unwrap();
    let bereich = |n: &str| modell.groesse(id(&modell, n)).unwrap().bereich().unwrap();
    let wertart = |n: &str| modell.groesse(id(&modell, n)).unwrap().wertart();
    assert_eq!(
        (bereich("v0").untere(), bereich("v0").obere()),
        (Some(-5.0), None)
    );
    assert_eq!(
        (bereich("dv").untere(), bereich("dv").obere()),
        (None, Some(50.0))
    );
    // Untere Grenze unter null, offen oder kein Bereich: mit Vorzeichen; ab null positiv.
    assert_eq!(wertart("v0"), Wertart::MitVorzeichen);
    assert_eq!(wertart("dv"), Wertart::MitVorzeichen);
    assert_eq!(wertart("v"), Wertart::MitVorzeichen);
    assert_eq!(wertart("t"), Wertart::Positiv);
    assert_eq!(wertart("s"), Wertart::Positiv);
    // Der Kern schreibt die offene Seite leer, wie sie dasteht.
    let text = modell
        .schreibe(Element::Groesse(id(&modell, "v0")))
        .unwrap();
    assert_eq!(text, "quantity v0 [m/s] -5.. \"Anfangsgeschwindigkeit\"");
    let text = modell
        .schreibe(Element::Groesse(id(&modell, "dv")))
        .unwrap();
    assert_eq!(text, "quantity dv [m/s] ..50 \"Zuwachs\"");
    // Beide Seiten offen (`..`) ist dasselbe wie kein Bereich: frei, ohne Bereich geschrieben.
    let frei = lies_modell("quantity x [1] .. \"frei\"\n").unwrap();
    let x = frei.groesse(id(&frei, "x")).unwrap();
    assert_eq!((x.bereich(), x.wertart()), (None, Wertart::MitVorzeichen));
    assert_eq!(
        frei.schreibe(Element::Groesse(id(&frei, "x"))).unwrap(),
        "quantity x [1] \"frei\""
    );
}

#[test]
fn massbreite_und_start_einer_offenen_seite() {
    let modell = lies_modell(FAHRT).unwrap();
    let bereich = |n: &str| modell.groesse(id(&modell, n)).unwrap().bereich().unwrap();
    // `0..`: Maßstab 1 in der Einheit, Start bei 1; `..50`: Maßstab 50, Start bei 0.
    assert_eq!(bereich("s").massbreite(), 1.0);
    assert_eq!(bereich("s").mitte(), 1.0);
    assert_eq!(bereich("dv").massbreite(), 50.0);
    assert_eq!(bereich("dv").mitte(), 0.0);
    assert_eq!(bereich("t").mitte(), 2.0);
    assert_eq!(bereich("v0").mitte(), 0.0);
    assert!(bereich("s").enthaelt(1e30) && !bereich("s").enthaelt(-1e-9));
    assert!(bereich("dv").enthaelt(-1e30) && !bereich("dv").enthaelt(50.1));
    // Vorgabespanne um 20 für `-5..`: so weit nach oben wie die Grenze unten entfernt ist.
    assert_eq!(bereich("v0").spanne_um(20.0), (-5.0, 45.0));
    assert_eq!(bereich("v0").spanne_um(-5.0), (-5.0, 0.0));
}

#[test]
fn rechnet_mit_null_und_negativ_im_offenen_bereich() {
    let modell = lies_modell(FAHRT).unwrap();
    let v = rechne(&modell, &[("v0", 0.0), ("dv", 12.5)], "v").unwrap();
    assert!((v - 12.5).abs() < 1e-9, "{v}");
    let v = rechne(&modell, &[("v0", 3.0), ("dv", -3.0)], "v").unwrap();
    assert!(v.abs() < 1e-9, "{v}");
    // Rückwärts: gesucht ist `v0` ohne Wert, Start bei 0 im offenen Bereich.
    let v0 = rechne(&modell, &[("v", 30.0), ("dv", 30.0)], "v0").unwrap();
    assert!(v0.abs() < 1e-9, "{v0}");
    // Unter der unteren Grenze: außerhalb, die Meldung nennt den offenen Bereich.
    let fehler = rechne(&modell, &[("v0", -6.0), ("dv", 1.0)], "v").unwrap_err();
    assert!(
        matches!(fehler, RechenFehler::AusserhalbBereich { .. }),
        "{fehler:?}"
    );
    assert!(fehler.to_string().contains("-5.."), "{fehler}");
}

/// Ohne Bereich wächst eine Größe mit Vorzeichen über viele Maßbreiten: `F` liegt bei
/// rund 31623 bei Maßbreite 1, vorwärts wie rückwärts.
#[test]
fn offene_seite_erreicht_grosse_werte() {
    let modell =
        lies_modell("quantity F [N]\nquantity G [N]\nquantity k [N] 0..\nblock A: F*F = k*G\n")
            .unwrap();
    let f = rechne(&modell, &[("G", 5e4), ("k", 2e4)], "F").unwrap();
    assert!((f / 1e9_f64.sqrt() - 1.0).abs() < 1e-9, "{f}");
    let g = rechne(&modell, &[("F", 5e4), ("k", 2e4)], "G").unwrap();
    assert!((g / 1.25e5 - 1.0).abs() < 1e-9, "{g}");
}

#[test]
fn null_bei_bereich_ab_null_sagt_wie() {
    let modell = lies_modell(
        "quantity a [m] 0.. \"positiv\"\nquantity b [m]\nquantity c [m]\nblock S: c = a + b\n",
    )
    .unwrap();
    let fehler = rechne(&modell, &[("a", 0.0), ("b", 1.0)], "c").unwrap_err();
    assert!(
        matches!(fehler, RechenFehler::NichtPositiv { .. }),
        "{fehler:?}"
    );
    assert!(fehler.to_string().contains("`0..`"), "{fehler}");
}

#[test]
fn punktwert_null_bei_bereich_ab_null_bietet_entfernen_an() {
    for (zeile, erwartet) in [
        (
            "quantity a [m] 0.. \"Abstand\"",
            "quantity a [m] \"Abstand\"",
        ),
        ("quantity a [m] 0..", "quantity a [m]"),
        ("quantity a [m]   0..   \"A\"", "quantity a [m]   \"A\""),
    ] {
        let text = format!(
            "{zeile}\nquantity b [m]\nquantity c [m]\nblock S: c = a + b\n\
             point P: a = 0[m], b = 1[m]\n"
        );
        let q = Quelltext::lies(&text);
        let gelesen = q.modell();
        assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
        let hinweis = gelesen
            .hinweise
            .iter()
            .find(|h| matches!(h.ursache, Hinweisursache::PunktwertNichtPositiv { .. }))
            .unwrap_or_else(|| panic!("kein Hinweis: {:?}", gelesen.hinweise));
        let korrekturen = q
            .verzeichnis()
            .korrekturen_zu_hinweis(hinweis, &KeineQuelle);
        let [
            Korrektur::Ersetze {
                stelle, text: neu, ..
            },
        ] = korrekturen.as_slice()
        else {
            panic!("eine Ersetzung erwartet: {korrekturen:?}");
        };
        let erste = text.lines().next().unwrap();
        let vorn: String = erste.chars().take(stelle.spalte - 1).collect();
        let hinten: String = erste
            .chars()
            .skip(stelle.spalte - 1 + stelle.laenge)
            .collect();
        assert_eq!(format!("{vorn}{neu}{hinten}"), erwartet);
        // Ohne den Bereich ist der Hinweis weg.
        let behoben = text.replacen(zeile, erwartet, 1);
        let gelesen = Quelltext::lies(&behoben).modell();
        assert!(
            !gelesen
                .hinweise
                .iter()
                .any(|h| matches!(h.ursache, Hinweisursache::PunktwertNichtPositiv { .. })),
            "{:?}",
            gelesen.hinweise
        );
    }
}
