//! R1 Teil 4: Eine Skizze als Spalte einer Variantentabelle (`sketch Profil`). Der Platz steht
//! in Formeln für die Skizze der gewählten Zeile und rechnet wie je eine Formelspalte.
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use wirknetz_kern::{Ort, Struktur, lies_modell};

const FORMEN: &str = include_str!("../../modelle/kragarm_formen.wn");

/// Der Kragarm mit Skizzenplatz (das Modell selbst).
fn mit_platz() -> String {
    FORMEN.to_owned()
}

/// Dasselbe Modell mit Formelspalten statt Skizzenplatz, wie vor der Umstellung.
fn mit_formelspalten() -> String {
    let ohne = FORMEN
        .replace(
            "quantity A [mm^2] 0.. = area(Profil)       \"Fläche\"\n",
            "",
        )
        .replace(
            "quantity I [mm^4] 0.. = inertia_x(Profil)  \"Flächenmoment\"\n",
            "",
        );
    let kopf = ohne.find("variants Form:").unwrap();
    let ende = ohne[kopf..].find("\n\n").unwrap() + kopf;
    format!(
        "{}variants Form: A [mm^2] 0.. \"Fläche\", I [mm^4] 0.. \"Flächenmoment\"\n    Rechteck: area(Rechteck), inertia_x(Rechteck)\n    Rohr:     area(Rohr),     inertia_x(Rohr)\n    Kreis:    area(Kreis),    inertia_x(Kreis){}",
        &ohne[..kopf],
        &ohne[ende..]
    )
}

#[test]
fn platz_liest_ohne_meldung_und_kennt_seine_skizzen() {
    let m = lies_modell(&mit_platz()).unwrap();
    let p = &m.skizzenplaetze()[0];
    assert_eq!(p.name(), "Profil");
    assert_eq!(p.beschreibung(), "Skizze des Trägers");
    assert_eq!(p.skizzen(), ["Rechteck", "Rohr", "Kreis"]);
}

#[test]
fn kreis_braucht_nur_d() {
    let text = format!(
        "{}\nquestion K\n    known F = 1[kN], L = 1.5[m], E = 210[GPa], d = 40[mm], Form = Kreis\n    find f\nend\n",
        mit_platz()
    );
    let m = lies_modell(&text).unwrap();
    let f = m.fragen().iter().find(|f| f.name() == "K").unwrap();
    assert!(f.ist_stellbar(), "{:?}", f.hindernisse());
    let s = f.stellung().unwrap();
    let g = Struktur::neu(&m).pruefe(s.frage()).unwrap();
    let l = Ort::neu(&g, s.belegung()).and_then(Ort::loese).unwrap();
    // Dieselbe Durchbiegung wie die Frage `Kreis` des Modells mit Formelspalten.
    let alt = lies_modell(&mit_formelspalten()).unwrap();
    let af = alt.fragen().iter().find(|f| f.name() == "Kreis").unwrap();
    let as_ = af.stellung().unwrap();
    let ag = Struktur::neu(&alt).pruefe(as_.frage()).unwrap();
    let al = Ort::neu(&ag, as_.belegung()).and_then(Ort::loese).unwrap();
    let wert = l.wert(m.groesse_id("f").unwrap()).unwrap();
    let alt_wert = al.wert(alt.groesse_id("f").unwrap()).unwrap();
    assert!(
        (wert - alt_wert).abs() < 1e-9 * alt_wert.abs(),
        "{wert} {alt_wert}"
    );
}

#[test]
fn formatieren_ist_stabil() {
    use wirknetz_kern::quelltext::Quelltext;
    let text = mit_platz();
    let einmal = Quelltext::lies(&text).formatiert().text;
    let zweimal = Quelltext::lies(&einmal).formatiert().text;
    assert_eq!(einmal, zweimal);
    assert!(
        einmal.contains("variants Form: sketch Profil \"Skizze des Trägers\""),
        "{einmal}"
    );
    lies_modell(&einmal).unwrap();
}

#[test]
fn range_ueber_alle_skizzen_rechnet_wie_die_formelspalten() {
    use wirknetz_kern::Variantenliste;
    let liste = |text: &str| -> Variantenliste {
        let m = lies_modell(text).unwrap();
        let f = m.fragen().iter().find(|f| f.name() == "Vergleich").unwrap();
        assert!(f.ist_stellbar(), "{:?}", f.hindernisse());
        let s = f.stellung().unwrap();
        let g = Struktur::neu(&m).pruefe(s.frage()).unwrap();
        s.varianten(&g).unwrap().unwrap().loese()
    };
    let neu_text = mit_platz();
    let neu = lies_modell(&neu_text).unwrap();
    let alt = lies_modell(&mit_formelspalten()).unwrap();
    let ln = liste(&mit_platz());
    let la = liste(&mit_formelspalten());
    assert_eq!(ln.varianten().len(), la.varianten().len());
    let wert = |m: &wirknetz_kern::Modell, v: &wirknetz_kern::Variante, n: &str| {
        let g = m.groesse_id(n).unwrap();
        v.ergebnis()
            .ok()
            .and_then(|s| s.werte().iter().find(|(x, _)| *x == g).map(|(_, w)| *w))
    };
    for (a, b) in la.varianten().iter().zip(ln.varianten()) {
        assert_eq!(wert(&alt, a, "f"), wert(&neu, b, "f"));
        assert_eq!(wert(&alt, a, "m"), wert(&neu, b, "m"));
    }
    assert!(wert(&neu, &ln.varianten()[0], "f").is_some());
}

mod meldungen {
    use super::*;
    use wirknetz_kern::bibliothek::KeineQuelle;
    use wirknetz_kern::korrektur::{Ersetzungsart, Korrektur};
    use wirknetz_kern::quelltext::Quelltext;
    use wirknetz_kern::{LeseUrsache, lies_modell};

    #[test]
    fn zelle_ohne_skizze_nennt_die_skizzen_zur_wahl() {
        let text = mit_platz().replace("Rohr:     Rohr", "Rohr:     Dreieck");
        let f = lies_modell(&text).unwrap_err();
        assert!(
            matches!(f.ursache, LeseUrsache::ZelleOhneSkizze { .. }),
            "{f:?}"
        );
        assert!(
            f.ursache.to_string().contains("keine Skizze"),
            "{}",
            f.ursache
        );
        let k = Quelltext::lies(&text)
            .verzeichnis()
            .korrekturen(&f, &KeineQuelle);
        assert_eq!(k.len(), 3, "{k:?}");
        let Korrektur::Ersetze {
            art,
            stelle,
            text: neu,
        } = &k[0]
        else {
            panic!("{k:?}")
        };
        assert_eq!(*art, Ersetzungsart::SkizzeWaehlen);
        assert_eq!(*stelle, f.stelle);
        assert!(["Rechteck", "Rohr", "Kreis"].contains(&neu.as_str()));
    }

    #[test]
    fn platzname_gleich_groesse_ist_ein_fehler() {
        let text = mit_platz().replace("sketch Profil", "sketch F");
        let f = lies_modell(&text).unwrap_err();
        assert!(
            matches!(f.ursache, LeseUrsache::SkizzenplatzNameBelegt { .. }),
            "{f:?}"
        );
    }

    #[test]
    fn bezugspunkt_fehlt_in_einer_skizze_der_spalte() {
        let text = mit_platz().replace("inertia_x(Profil)  ", "inertia_x(Profil, A)");
        let f = lies_modell(&text).unwrap_err();
        let meldung = f.ursache.to_string();

        assert!(
            meldung.contains("Kreis") && meldung.contains("Skizzenplatz"),
            "{meldung}"
        );
        assert!(matches!(f.ursache, LeseUrsache::SkizzenpunktFehlt { .. }));
    }
}

#[test]
fn umbenennen_von_skizze_und_platz_zieht_zellen_und_formeln_nach() {
    use std::collections::BTreeMap;
    use wirknetz_kern::textstelle::Textort;
    use wirknetz_kern::umbenennen::benenne_um;
    use wirknetz_kern::verzeichnis::{Auskunft, Verzeichnis};

    let text = mit_platz();
    let dateien: BTreeMap<String, String> = BTreeMap::from([("k.wn".to_owned(), text.clone())]);
    let ziel = |zeile: &str, wort: &str| {
        let (nummer, inhalt) = text
            .lines()
            .enumerate()
            .find(|(_, z)| z.trim_start().starts_with(zeile))
            .unwrap();
        let byte = inhalt.rfind(wort).unwrap();
        let ort = Textort {
            zeile: nummer + 1,
            spalte: inhalt[..byte].chars().count() + 1,
        };
        let Auskunft::Name(n) = Verzeichnis::neu("k.wn", &text, &dateien).auskunft(ort) else {
            panic!("kein Name bei {wort}");
        };
        n.ziel
    };
    // Die Skizze: ihre Zelle in der Tabelle folgt.
    let neu = benenne_um(&dateien, &ziel("sketch Rohr", "Rohr"), "Hohl").unwrap();
    let neu = &neu.dateien.first().unwrap().text;
    assert!(neu.contains("Rohr:     Hohl"), "{neu}");
    lies_modell(neu).unwrap();
    // Der Platz: Kopf und Formeln folgen.
    let neu = benenne_um(&dateien, &ziel("quantity A", "Profil"), "Form_a").unwrap();
    let neu = &neu.dateien.first().unwrap().text;
    assert!(
        neu.contains("sketch Form_a \"Skizze des Trägers\""),
        "{neu}"
    );
    assert!(
        neu.contains("area(Form_a)") && neu.contains("inertia_x(Form_a)"),
        "{neu}"
    );
    lies_modell(neu).unwrap();
}

#[test]
fn groesse_mit_platzformel_ist_keine_spalte_der_tabelle() {
    let m = lies_modell(&mit_platz()).unwrap();
    let a = m.groesse_id("A").unwrap();
    // Der Tabelle gehört nur, was ihr Kopf erklärt; A ist eine gewöhnliche Größe.
    assert!(m.spalte_von(a).is_none());
    assert!(m.spalte_von(m.groesse_id("b").unwrap()).is_none());
    // Die eigene Auskunft nennt trotzdem die Tabelle des Platzes.
    let t = m.platz_tabelle(a).unwrap();
    assert_eq!(m.auswahl(t).unwrap().name(), "Form");
}

#[test]
fn platz_mit_zahl_als_stelle_geht_mit_laufgroesse_meldet_es() {
    // Eine Zahl als Stelle rechnet je Zeile wie `area(Profil)`.
    let zahl = FORMEN.replace(
        "quantity A [mm^2] 0.. = area(Profil)       \"Fläche\"\n",
        "quantity A [mm^2] 0.. = area(Profil)       \"Fläche\"\nquantity H [mm] 0.. = top(Profil, 5[mm]) \"Höhe\"\n",
    );
    assert!(lies_modell(&zahl).is_ok());
    // Mit einer Laufgröße als Stelle sagt der Kern in Worten, dass es noch nicht geht.
    let lauf = FORMEN.replace(
        "quantity A [mm^2] 0.. = area(Profil)       \"Fläche\"\n",
        "quantity A [mm^2] 0.. = area(Profil)       \"Fläche\"\ndomain z [mm] 0..50\nquantity H(z) [mm] 0.. = top(Profil, z) \"Höhe\"\n",
    );
    let e = lies_modell(&lauf).err().unwrap().to_string();
    assert!(
        e.contains("Skizzenplatz") && e.contains("top(Profil"),
        "{e}"
    );
}
