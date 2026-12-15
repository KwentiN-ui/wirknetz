//! V1 Teil 1: Variantentabellen (`variants`). Einheit im Kopf, eigene Einheit einer Zelle,
//! Schreiben und Lesen geben dasselbe, und eine Zelle mit falscher Einheit ist ein
//! Lesefehler.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::many_single_char_names,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::textstelle::Element;
use wirknetz_kern::{Inhalt, LeseUrsache, Modell, lies_modell};

const TABELLE: &str = "\n\
\n\
variants Werkstoff: Re [MPa] \"Streckgrenze\", p [1] \"Preis\"\n\
\x20   S235: 235,         1.0\n\
\x20   S355: 0.355[GPa],  1.15\n\
point P: Werkstoff = S355\n\
";

/// Die Werte der Spalte `groesse` (in der Einheit der Größe).
fn spalte(m: &Modell, groesse: &str) -> Vec<f64> {
    let g = m.groesse_id(groesse).unwrap();
    let katalog = &m.kataloge()[0];
    let (_, block) = katalog
        .spalten()
        .iter()
        .copied()
        .find(|(s, _)| *s == g)
        .unwrap();
    let Inhalt::Katalogspalte { werte, .. } = m.block(block).unwrap().inhalt() else {
        panic!("keine Spalte");
    };
    werte.to_vec()
}

fn nah(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-9 * b.abs(), "{a} != {b}");
}

#[test]
fn einheit_im_kopf_und_in_der_zelle() {
    let m = lies_modell(TABELLE).unwrap();
    let re = spalte(&m, "Re");
    nah(re[0], 235.0);
    nah(re[1], 355.0);
    let p = spalte(&m, "p");
    nah(p[1], 1.15);
    let w = m.auswahl_id("Werkstoff").unwrap();
    assert_eq!(m.auswahl(w).unwrap().zeilen(), ["S235", "S355"]);
    // Das Modell schreibt die Spalte in der Einheit des Kopfs.
    let text = m.schreibe(Element::Auswahl(w)).unwrap();
    assert_eq!(
        text,
        "variants Werkstoff: Re [MPa] \"Streckgrenze\", p [1] \"Preis\"\n  S235: 235, 1\n  S355: 355, 1.15"
    );
    // Und liest es wieder so.
    let neu = TABELLE.replace(
        "variants Werkstoff: Re [MPa] \"Streckgrenze\", p [1] \"Preis\"\n    S235: 235,         1.0\n    S355: 0.355[GPa],  1.15",
        &text,
    );
    let wieder = lies_modell(&neu).unwrap();
    assert_eq!(spalte(&wieder, "Re"), re);
}

#[test]
fn tabelle_ohne_spalten_schreibt_ihre_zeilen() {
    let text = "variants Lager\n    fest\n    \"6204\"\n";
    let m = lies_modell(text).unwrap();
    let w = m.auswahl_id("Lager").unwrap();
    assert_eq!(m.auswahl(w).unwrap().zeilen(), ["fest", "6204"]);
    assert_eq!(
        m.schreibe(Element::Auswahl(w)).unwrap(),
        "variants Lager\n  fest\n  \"6204\""
    );
    let q = Quelltext::lies(text);
    assert_eq!(q.schreibe(), text);
    assert_eq!(q.formatiert().text, text);
}

#[test]
fn formatierer_richtet_zellen_mit_einheit_aus() {
    let text = "variants   W: Re [MPa] ,p [1]\n  S235 :235,1\n  S355:355 , 1.15\n";
    let formatiert = Quelltext::lies(text).formatiert().text;
    assert!(
        formatiert.contains("variants W: Re [MPa], p [1]\n    S235: 235, 1\n    S355: 355, 1.15\n"),
        "{formatiert}"
    );
    lies_modell(&formatiert).unwrap();
}

#[test]
fn falsche_einheit_einer_zelle_ist_ein_lesefehler() {
    let text = TABELLE.replace("0.355[GPa]", "0.355[s]");
    let fehler = lies_modell(&text).unwrap_err();
    assert!(
        matches!(&fehler.ursache, LeseUrsache::Wert { groesse, .. } if groesse == "Re"),
        "{fehler:?}"
    );
    assert_eq!(fehler.stelle.zeile, 5);
}

#[test]
fn known_waehlt_die_zeile_in_der_frage() {
    let text = format!(
        "{TABELLE}quantity s [Pa]\nblock B: s = Re\n\nquestion F\n    known Werkstoff = S235\n    find  s\nend\n"
    );
    let gelesen = wirknetz_kern::lies_modell_alles(&text);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    // Eine Tabelle unter `known`, die es nicht gibt, meldet die Frage, nicht "keine Zahl".
    let text = text.replace("known Werkstoff = S235", "known Stahl = S235");
    let gelesen = wirknetz_kern::lies_modell_alles(&text);
    assert!(
        !format!("{:?}", gelesen.fehler).contains("KeineZahl"),
        "{:?}",
        gelesen.fehler
    );
}

const FORMELN: &str = "quantity b [mm] 0..\n\
quantity h [mm] 0..\n\
\n\
\n\
variants Form: A [cm^2] 0.., k [1]\n\
\x20   Rechteck: b*h,  1\n\
\x20   Quadrat:  b^2,  2\n\
\x20   Fest:     5,    3\n\
point P: Form = Rechteck, b = 10[mm], h = 20[mm]\n\
";

/// Eine Spalte mit Formeln wird ein Fallblock der Tabelle, eine Spalte nur aus Zahlen
/// bleibt eine Spalte von Zahlen; beide gehören zur Tabelle und schreiben sich in ihr.
#[test]
fn formeln_in_zellen() {
    let m = lies_modell(FORMELN).unwrap();
    let katalog = &m.kataloge()[0];
    let [(a, block_a), (k, block_k)] = katalog.spalten() else {
        panic!("zwei Spalten");
    };
    assert_eq!(
        (*a, *k),
        (m.groesse_id("A").unwrap(), m.groesse_id("k").unwrap())
    );
    let Inhalt::Faelle(faelle) = m.block(*block_a).unwrap().inhalt() else {
        panic!("Formeln als Fälle");
    };
    assert_eq!(faelle.faelle().len(), 3);
    assert_eq!(faelle.faelle()[1].name(), "if Form is Quadrat");
    assert!(matches!(
        m.block(*block_k).unwrap().inhalt(),
        Inhalt::Katalogspalte { .. }
    ));
    assert_eq!(m.katalog_von(*block_a), Some(katalog));
    // Je Zeile die Größen ihrer Formeln.
    let g = |n: &str| m.groesse_id(n).unwrap();
    assert_eq!(
        m.zeilengroessen(m.auswahl_id("Form").unwrap()),
        [vec![g("b"), g("h")], vec![g("b")], vec![]]
    );
    // Der Fallblock steht nicht für sich, sondern in der Tabelle; die Zahl der Zelle
    // `Fest` steht wieder in der Einheit des Kopfs.
    assert_eq!(m.schreibe(Element::Block(*block_a)), None);
    let w = m.auswahl_id("Form").unwrap();
    assert_eq!(
        m.schreibe(Element::Auswahl(w)).unwrap(),
        "variants Form: A [cm^2] 0.., k [1]\n  Rechteck: b*h, 1\n  Quadrat: b^2, 2\n  Fest: 5, 3"
    );
    let q = Quelltext::lies(FORMELN);
    assert_eq!(q.schreibe(), FORMELN);
    assert!(
        q.formatiert()
            .text
            .contains("    Rechteck: b*h, 1\n    Quadrat:  b^2, 2\n    Fest:     5,   3\n"),
        "{}",
        q.formatiert().text
    );
}

/// Eine Formel, die sich nicht lesen lässt, ist ein Fehler an ihrer Zelle.
#[test]
fn unlesbare_formel_trifft_ihre_zelle() {
    let text = FORMELN.replace("b^2,", "b*q,");
    let fehler = lies_modell(&text).unwrap_err();
    assert_eq!(fehler.stelle.zeile, 7, "{fehler:?}");
    assert!(
        matches!(&fehler.ursache, LeseUrsache::Formel { .. }),
        "{fehler:?}"
    );
    // Eine Formel mit falscher Einheit meldet der Fallblock der Spalte.
    let text = FORMELN.replace("b^2,", "b,");
    assert!(lies_modell(&text).is_err());
}

/// `known Name = Zeile` mit einem Namen, der weder Größe noch Tabelle ist, lässt beides
/// offen.
#[test]
fn known_mit_unbekanntem_namen() {
    let text = format!(
        "{TABELLE}quantity s [Pa]\nblock B: s = Re\n\nquestion F\n    known Wekstoff = S235\n    find  s\nend\n"
    );
    let gelesen = wirknetz_kern::lies_modell_alles(&text);
    let m = gelesen.modell.unwrap();
    let hinweise = format!("{:?}", m.frage("F").unwrap().hindernisse());
    assert!(hinweise.contains("UnbekannterName"), "{hinweise}");
}

const KETTE: &str = "\n\
\n\
\n\
quantity F [N] 0..\n\
variants Werkstoff: Re [MPa] 0..\n\
\x20   S235: 235\n\
\x20   S355: 355\n\
variants Form: A [mm^2] 0..\n\
\x20   Rohr:  10[mm]*t\n\
\x20   Platte: 20[mm]*t\n\
variants Ausführung: Form, Werkstoff, t [mm] 0..\n\
\x20   leicht: Rohr,   S355, 2\n\
\x20   schwer: Platte, S235, 10\n\
block Last: F = Re*A\n\
point P: Ausführung = leicht\n\
";

/// Eine Tabelle als Spalte: Die Zeile der äußeren Tabelle legt die Zeilen der inneren
/// fest; ein Punkt wählt nur die äußere.
#[test]
fn tabelle_als_spalte() {
    let m = lies_modell(KETTE).unwrap();
    let aus = m.auswahl_id("Ausführung").unwrap();
    let form = m.auswahl_id("Form").unwrap();
    let werkstoff = m.auswahl_id("Werkstoff").unwrap();
    assert_eq!(m.ketten().len(), 2);
    assert_eq!(m.bestimmt_durch(form), Some(aus));
    assert_eq!(m.wurzel(werkstoff), aus);
    assert_eq!(
        m.mit_abgeleiteten(&[(aus, 1)]),
        [(aus, 1), (form, 1), (werkstoff, 0)]
    );
    let kette = m.ketten().iter().find(|k| k.innen() == form).unwrap();
    assert_eq!((kette.stelle(), kette.zeilen()), (0, &[0, 1][..]));
    // Der Punkt wählt nur die äußere Tabelle; die übrigen Zeilen folgen beim Rechnen.
    let wahlen = m.punkt("P").unwrap().wahlen();
    assert_eq!(wahlen, [(aus, 0)]);
    assert_eq!(
        m.mit_abgeleiteten(wahlen),
        [(aus, 0), (form, 0), (werkstoff, 1)]
    );
    assert_eq!(
        m.schreibe(Element::Punkt(0)).unwrap(),
        "point P: Ausführung = leicht"
    );
    // Schreiben gibt die Tabelle mit ihren Tabellenspalten an ihrer Stelle.
    assert_eq!(
        m.schreibe(Element::Auswahl(aus)).unwrap(),
        "variants Ausführung: Form, Werkstoff, t [mm] 0..\n  leicht: Rohr, S355, 2\n  schwer: Platte, S235, 10"
    );
}

#[test]
fn fehler_in_tabellenspalten() {
    // Eine Zeile, die die innere Tabelle nicht hat.
    let text = KETTE.replace("Platte, S235", "Platte, S999");
    let fehler = lies_modell(&text).unwrap_err();
    assert!(
        matches!(&fehler.ursache, LeseUrsache::UnbekannteAuswahlzeile { zeile, .. } if zeile == "S999"),
        "{fehler:?}"
    );
    assert_eq!(fehler.stelle.zeile, 13, "{fehler:?}");
    // Ein Punkt, der eine festgelegte Tabelle wählt.
    let text = KETTE.replace("point P: Ausführung = leicht", "point P: Form = Rohr");
    let fehler = lies_modell(&text).unwrap_err();
    assert!(
        format!("{fehler:?}").contains("BestimmteTabelle"),
        "{fehler:?}"
    );
    // Eine Tabelle als Spalte zweier Tabellen.
    let text = format!("{KETTE}variants Zweite: Form\n    a: Rohr\n");
    let fehler = lies_modell(&text).unwrap_err();
    assert!(
        format!("{fehler:?}").contains("TabelleSchonSpalte"),
        "{fehler:?}"
    );
    // Eine Größe als Spalte zweier Tabellen.
    let text = format!("{KETTE}variants Zweite: Re\n    a: 300\n");
    let fehler = lies_modell(&text).unwrap_err();
    assert_eq!(
        (fehler.stelle.zeile, fehler.stelle.spalte),
        (16, 18),
        "{fehler:?}"
    );
    assert!(
        format!("{fehler:?}").contains("GroesseSchonSpalte"),
        "{fehler:?}"
    );
    // Ein Kreis.
    let text = KETTE.replace(
        "variants Werkstoff: Re [MPa] 0..\n    S235: 235\n    S355: 355",
        "variants Werkstoff: Re [MPa] 0.., Ausführung\n    S235: 235, leicht\n    S355: 355, schwer",
    );
    let fehler = lies_modell(&text).unwrap_err();
    assert!(
        format!("{fehler:?}").contains("TabellenKreis"),
        "{fehler:?}"
    );
}

/// In einer Frage wählt `known Ausführung = leicht` die Zeilen der Spalten mit; die
/// festgelegte Tabelle selbst zu wählen, hindert die Frage.
#[test]
fn known_auf_festgelegte_tabelle() {
    let frage = "\nquestion Q\n    known Ausführung = leicht\n    find F\nend\n";
    let gelesen = wirknetz_kern::lies_modell_alles(&format!("{KETTE}{frage}"));
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let m = gelesen.modell.unwrap();
    assert!(m.frage("Q").unwrap().hindernisse().is_empty());
    let frage = frage.replace("Ausführung = leicht", "Form = Rohr");
    let gelesen = wirknetz_kern::lies_modell_alles(&format!("{KETTE}{frage}"));
    let m = gelesen.modell.unwrap();
    let hinweise = format!("{:?}", m.frage("Q").unwrap().hindernisse());
    assert!(hinweise.contains("BestimmteTabelle"), "{hinweise}");
}

/// Im Verzeichnis nennt die Zelle einer Tabellenspalte die Zeile der inneren Tabelle.
#[test]
fn zelle_einer_tabellenspalte_nennt_die_innere_zeile() {
    use std::collections::BTreeMap;
    use wirknetz_kern::verzeichnis::{Auskunft, Verzeichnis, Ziel};
    let quelle = BTreeMap::<String, String>::new();
    let v = Verzeichnis::neu("m.wn", KETTE, &quelle);
    let (nummer, zeile) = KETTE
        .lines()
        .enumerate()
        .find(|(_, z)| z.contains("schwer: Platte"))
        .unwrap();
    let spalte = zeile.find("Platte").unwrap();
    let Auskunft::Name(auskunft) = v.auskunft(wirknetz_kern::textstelle::Textort {
        zeile: nummer + 1,
        spalte: spalte + 2,
    }) else {
        panic!("Auskunft auf der Zelle");
    };
    assert!(
        matches!(&auskunft.ziel, Ziel::Wert { auswahl, name, .. } if auswahl == "Form" && name == "Platte"),
        "{:?}",
        auskunft.ziel
    );
}

/// Ein Baustein mit Tabellenspalten: Jedes Teil hat seine eigenen Ketten, ein Punkt wählt
/// je Teil die äußere Tabelle.
#[test]
fn tabellenspalten_im_baustein() {
    let mut innen = String::new();
    for z in KETTE.lines().filter(|z| !z.starts_with("point")) {
        innen.push_str("    ");
        innen.push_str(z);
        innen.push('\n');
    }
    let text = format!(
        "component Stab\n{innen}end\npart a: Stab\npart b: Stab\npoint P: a.Ausführung = leicht, b.Ausführung = schwer\n"
    );
    let m = lies_modell(&text).unwrap();
    assert_eq!(m.ketten().len(), 4);
    let id = |n: &str| m.auswahl_id(n).unwrap();
    let wahlen = m.mit_abgeleiteten(m.punkt("P").unwrap().wahlen());
    for (tabelle, zeile) in [
        ("a.Form", 0),
        ("a.Werkstoff", 1),
        ("b.Form", 1),
        ("b.Werkstoff", 0),
    ] {
        assert!(
            wahlen.contains(&(id(tabelle), zeile)),
            "{tabelle}: {wahlen:?}"
        );
    }
}

/// Der Rechengang nennt für eine Formel aus einer Zelle die Wahl, wie für eine Zahl.
#[test]
fn rechengang_nennt_die_wahl_der_formelzelle() {
    use wirknetz_kern::{Belegung, Frage, Ort, Rechengang, Schritt, Struktur};
    let m = lies_modell(FORMELN).unwrap();
    let struktur = Struktur::neu(&m);
    let f = struktur
        .pruefe(&Frage::aus_namen(&m, &["b", "h"], &["A"]).unwrap())
        .unwrap();
    let l = Ort::neu(&f, &Belegung::aus_punkt(m.punkt("P").unwrap()))
        .unwrap()
        .loese()
        .unwrap();
    let a = m.groesse_id("A").unwrap();
    nah(l.wert(a).unwrap(), 2.0);
    let gang = Rechengang::aus(&l);
    assert!(
        matches!(gang.schritt(a), Some(Schritt::Formel { .. })),
        "{:?}",
        gang.schritt(a)
    );
    let text = gang.text(&f);
    assert!(text.contains("für die Wahl Rechteck (Form)"), "{text}");
    assert!(!text.contains("im Fall"), "{text}");
}

/// Umbenennen einer Größe, einer Zeile oder einer Tabelle zieht Zellen, Kopf und Punkte mit.
#[test]
fn umbenennen_zieht_zellen_mit() {
    use std::collections::BTreeMap;
    use wirknetz_kern::umbenennen::benenne_um;
    use wirknetz_kern::verzeichnis::{Sichtbereich, Ziel};
    let dateien = BTreeMap::from([("m.wn".to_owned(), KETTE.to_owned())]);
    let bereich = Sichtbereich {
        datei: "m.wn".to_owned(),
        baustein: None,
    };
    let nach = |ziel: Ziel, neu: &str| {
        let u = benenne_um(&dateien, &ziel, neu).unwrap_or_else(|f| panic!("{f:?}"));
        let text = u.dateien[0].text.clone();
        lies_modell(&text).unwrap_or_else(|f| panic!("{f:?}\n{text}"));
        text
    };
    let text = nach(
        Ziel::Groesse {
            bereich: bereich.clone(),
            name: "t".to_owned(),
        },
        "dicke",
    );
    assert!(text.contains("Rohr:  10[mm]*dicke"), "{text}");
    assert!(text.contains("Werkstoff, dicke [mm]"), "{text}");
    let text = nach(
        Ziel::Wert {
            bereich: bereich.clone(),
            auswahl: "Form".to_owned(),
            name: "Rohr".to_owned(),
        },
        "Hohlprofil",
    );
    assert!(text.contains("leicht: Hohlprofil,"), "{text}");
    assert!(text.contains("    Hohlprofil:  10[mm]*t"), "{text}");
    let text = nach(
        Ziel::Auswahl {
            bereich: bereich.clone(),
            name: "Form".to_owned(),
        },
        "Profil",
    );
    assert!(
        text.contains("variants Ausführung: Profil, Werkstoff"),
        "{text}"
    );
    let text = nach(
        Ziel::Wert {
            bereich,
            auswahl: "Ausführung".to_owned(),
            name: "leicht".to_owned(),
        },
        "fein",
    );
    assert!(text.contains("point P: Ausführung = fein"), "{text}");
}

/// Zelle setzen nimmt eine Formel oder einen Zeilennamen; eine Spalte darf eine Tabelle
/// sein.
#[test]
fn bearbeiten_mit_formeln_und_zeilennamen() {
    use wirknetz_kern::quelltext::Aenderungsfehler;
    let mut q = Quelltext::lies(KETTE);
    q.setze_katalogzelle(None, "Form", "Platte", "A", "25[mm]*t")
        .unwrap();
    q.setze_katalogzelle(None, "Ausführung", "schwer", "Form", "Rohr")
        .unwrap();
    let text = q.schreibe();
    assert!(text.contains("Platte: 25[mm]*t"), "{text}");
    assert!(text.contains("schwer: Rohr, S235"), "{text}");
    let m = lies_modell(&text).unwrap();
    let aus = m.auswahl_id("Ausführung").unwrap();
    let form = m.auswahl_id("Form").unwrap();
    assert_eq!(m.mit_abgeleiteten(&[(aus, 1)])[1], (form, 0));
    // Was keine Zelle sein kann, bleibt draußen.
    for wert in ["", "1, 2", "1 # eins", "1/0", "2*"] {
        assert!(
            matches!(
                q.setze_katalogzelle(None, "Form", "Rohr", "A", wert),
                Err(Aenderungsfehler::KeineZahl { .. })
            ),
            "{wert}"
        );
    }
    // Eine Tabelle als neue Spalte, mit Zeilennamen als Zellen.
    let mut q = Quelltext::lies(
        "variants Form\n    Rohr\n    Platte\nvariants Ausführung\n    leicht\n    schwer\n",
    );
    q.fuege_katalogspalte_ein(None, "Ausführung", "Form", &["Rohr", "Platte"])
        .unwrap();
    let text = q.schreibe();
    let m = lies_modell(&text).unwrap_or_else(|f| panic!("{f:?}\n{text}"));
    assert_eq!(m.ketten().len(), 1, "{text}");
    // Eine Tabelle ist nicht ihre eigene Spalte.
    assert!(
        q.fuege_katalogspalte_ein(None, "Form", "Form", &["Rohr", "Platte"])
            .is_err()
    );
}

/// Je Zeile die Größen der Ebene, die nur sie braucht: durch die Skizzen hindurch.
#[test]
fn zeilen_eingaben_durch_die_skizzen() {
    let m = lies_modell(include_str!("../../modelle/kragarm_formen.wn")).unwrap();
    let form = m.auswahl_id("Form").unwrap();
    let namen: Vec<Vec<&str>> = m
        .zeilen_eingaben(form)
        .iter()
        .map(|z| z.iter().map(|g| m.name(*g).unwrap()).collect())
        .collect();
    let zeilen = m.auswahl(form).unwrap().zeilen();
    for (zeile, soll) in [
        ("Rechteck", vec!["b", "h"]),
        ("Rohr", vec!["b", "h", "t"]),
        ("Kreis", vec!["d"]),
    ] {
        let nr = zeilen.iter().position(|z| z == zeile).unwrap();
        let mut ist = namen[nr].clone();
        ist.sort_unstable();
        assert_eq!(ist, soll, "{zeile}: {namen:?}");
    }
}

/// Was fehlt: Eine Spalte einer Tabelle ist nie eine Angabe. Mit gewählter Zeile sind es
/// die Maße ihrer Zelle, ohne Zeile ist die Abhilfe, eine zu wählen.
#[test]
fn was_fehlt_geht_durch_die_zelle_der_zeile() {
    use wirknetz_kern::{Frage, Struktur, StrukturFehler};
    let m = lies_modell(include_str!("../../modelle/kragarm_formen.wn")).unwrap();
    let s = Struktur::neu(&m);
    let form = m.auswahl_id("Form").unwrap();
    let zeile = |n: &str| {
        m.auswahl(form)
            .unwrap()
            .zeilen()
            .iter()
            .position(|z| z == n)
    };
    let fehlt = |fest: Option<usize>| {
        let mut f = Frage::aus_namen(&m, &["F", "L", "E"], &["f"]).unwrap();
        if let Some(z) = fest {
            f = f.mit_festen_wahlen(vec![(form, z)]);
        }
        let Err(StrukturFehler::Unbestimmt { fehlt, .. }) = s.pruefe(&f) else {
            panic!("unbestimmt erwartet");
        };
        fehlt.into_iter().next().unwrap()
    };
    let namen = |f: &wirknetz_kern::Fehlend| -> Vec<Vec<String>> {
        f.vorschlaege().iter().map(|v| v.namen().to_vec()).collect()
    };
    let rechteck = fehlt(zeile("Rechteck"));
    assert_eq!(namen(&rechteck), [["b", "h"]]);
    assert!(rechteck.zeile_waehlen().is_empty());
    assert_eq!(namen(&fehlt(zeile("Kreis"))), [["d"]]);
    let ohne = fehlt(None);
    assert_eq!(ohne.zeile_waehlen(), [(form, "Form".to_owned())]);
    assert!(
        !namen(&ohne).iter().flatten().any(|n| n == "I"),
        "{:?}",
        namen(&ohne)
    );
    assert!(ohne.to_string().contains("Form"), "{ohne}");
}

/// Eine neue Tabelle hinter einer Tabelle steht mit einer Leerzeile davor.
#[test]
fn neue_tabelle_mit_leerzeile_davor() {
    use wirknetz_kern::entwurf::Entwurf;
    let mut q = Quelltext::lies(TABELLE);
    q.fuege_entwurf_ein(
        None,
        &Entwurf::Auswahl {
            name: "Toleranz".to_owned(),
            zeilen: vec!["fein".to_owned(), "grob".to_owned()],
        },
    )
    .unwrap();
    let text = q.schreibe();
    assert!(text.contains("1.15\n\nvariants Toleranz\n"), "{text}");
    lies_modell(&text).unwrap();
}

/// Der Kopf bricht nach einem Komma um; Lesen, Schreiben und Lesen geben dasselbe, auch bei
/// einem kaputten Kopf (Formatieren ändert dort nichts am Sinn).
#[test]
fn kopf_ueber_mehrere_zeilen() {
    let text = "variants Werkstoff: E [GPa] 0.. \"Elastizität\",\n\
                \x20   Re [MPa] 0.. \"Streckgrenze\",\n\
                \x20   p [1]\n\
                \x20   S235: 210, 235, 1\n\
                \x20   S355: 210, 355, 1.15\n";
    let m = lies_modell(text).unwrap();
    assert_eq!(spalte(&m, "Re"), [235.0, 355.0]);
    assert_eq!(
        m.groesse(m.groesse_id("E").unwrap())
            .unwrap()
            .beschreibung(),
        Some("Elastizität")
    );
    let q = Quelltext::lies(text);
    assert_eq!(q.schreibe(), text);
    let formatiert = q.formatiert().text;
    assert_eq!(Quelltext::lies(&formatiert).formatiert().text, formatiert);
    assert_eq!(
        spalte(&lies_modell(&formatiert).unwrap(), "Re"),
        [235.0, 355.0]
    );
    // Das Schreiben des Modells gibt den Kopf in einer Zeile.
    let w = m.auswahl_id("Werkstoff").unwrap();
    let geschrieben = m.schreibe(Element::Auswahl(w)).unwrap();
    assert!(geschrieben.starts_with("variants Werkstoff: E [GPa] 0.. \"Elastizität\", Re [MPa] 0.. \"Streckgrenze\", p [1]\n"), "{geschrieben}");
    // Ein Kopf mit Fehler (Einheit fehlt) meldet seine Zeile und bleibt beim Formatieren.
    let kaputt = text.replace(
        "Re [MPa] 0.. \"Streckgrenze\"",
        "Re [MPa 0.. \"Streckgrenze\"",
    );
    assert!(lies_modell(&kaputt).is_err());
    assert_eq!(Quelltext::lies(&kaputt).schreibe(), kaputt);
}

/// Eine Zelle darf ein Ausdruck ohne Namen sein: gerechnet, der Text bleibt.
#[test]
fn zellen_mit_konstanten_ausdruecken() {
    let text = "variants W: E [GPa] 0.., f [1]\n    a: 2*105, pi/4\n    b: 210e3/1.1[MPa], 1\n";
    let m = lies_modell(text).unwrap();
    nah(spalte(&m, "E")[0], 210.0);
    nah(spalte(&m, "f")[0], std::f64::consts::FRAC_PI_4);
    nah(spalte(&m, "E")[1], 190.909_090_909_090_9);
    let q = Quelltext::lies(text);
    assert_eq!(q.schreibe(), text);
    let fehler = lies_modell(&text.replace("2*105", "1/0")).unwrap_err();
    assert_eq!(fehler.stelle.zeile, 2, "{fehler:?}");
}
