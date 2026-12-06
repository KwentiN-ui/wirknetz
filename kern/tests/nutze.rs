//! M16 Teil 3: Bausteine aus anderen Dateien (`nutze`): geteilte Kette, Fehler mit Datei
//! und Stelle.
#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::collections::HashMap;

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::textstelle::{Datei, Element};
use wirknetz_kern::{
    BausteinFehler, Belegung, Fehlerart, Frage, Gelesen, LeseUrsache, Modell, NutzeFehler, Ort,
    Struktur, lies_modell, lies_modell_alles_mit, lies_modell_mit,
};

const KETTE: &str = include_str!("../../modelle/getriebe_kette.wn");
const KETTE_GETEILT: &str = include_str!("../../pruefung/modelle/kette_mit_nutze.wn");
const STUFE: &str = include_str!("../../pruefung/modelle/bibliothek/stufe.wn");

fn quelle(dateien: &[(&str, &str)]) -> HashMap<String, String> {
    dateien
        .iter()
        .map(|(p, t)| ((*p).to_owned(), (*t).to_owned()))
        .collect()
}

/// Löst die Kette am Punkt `AP2_Stufe1` und gibt `gesucht` zurück.
fn kette_ap2(modell: &Modell, gesucht: &[&str]) -> Vec<f64> {
    let punkt = modell.punkt("AP2_Stufe1").unwrap();
    let bekannt: Vec<&str> = punkt
        .werte()
        .iter()
        .map(|(g, _)| modell.name(*g).unwrap())
        .collect();
    let frage = Frage::aus_namen(modell, &bekannt, gesucht).unwrap();
    let struktur = Struktur::neu(modell);
    let frage = struktur.pruefe(&frage).unwrap();
    let mut belegung = Belegung::default();
    for (g, w) in punkt.werte() {
        belegung.setze(*g, *w);
    }
    let loesung = Ort::neu(&frage, &belegung).unwrap().loese().unwrap();
    gesucht
        .iter()
        .map(|n| loesung.wert(modell.groesse_id(n).unwrap()).unwrap())
        .collect()
}

#[test]
fn geteilte_kette_gibt_dieselben_zahlen() {
    let gesucht = ["s1.sigH1", "s1.epsa", "s2.n", "n2"];
    let ganz = kette_ap2(&lies_modell(KETTE).unwrap(), &gesucht);
    let bibliothek = quelle(&[("bibliothek/stufe.wn", STUFE)]);
    let modell = lies_modell_mit(KETTE_GETEILT, &bibliothek).unwrap();
    assert_eq!(kette_ap2(&modell, &gesucht), ganz);

    // Stellen nennen ihre Datei.
    assert_eq!(modell.dateien(), ["", "bibliothek/stufe.wn"]);
    let baustein = modell.stelle(Element::Baustein("Stufe")).unwrap();
    assert_eq!(baustein.name.datei.nummer(), 1);
    assert_eq!(baustein.name.zeile, 4);
    let t = modell.groesse_id("s1.T").unwrap();
    let fundort = modell.stelle(Element::Groesse(t)).unwrap();
    assert_eq!((fundort.name.datei.nummer(), fundort.name.zeile), (1, 5));
    assert_eq!(fundort.teile.len(), 1);
    assert_eq!(fundort.teile[0].datei, Datei::HAUPT);

    // Ohne Quelle fehlt die Datei.
    let fehler = lies_modell(KETTE_GETEILT).unwrap_err();
    assert_eq!(
        fehler.ursache,
        LeseUrsache::Nutze(NutzeFehler::DateiFehlt {
            pfad: "bibliothek/stufe.wn".into()
        })
    );
}

/// Liest mit allen Fehlern.
fn alles(haupt: &str, dateien: &[(&str, &str)]) -> Gelesen {
    lies_modell_alles_mit(haupt, &quelle(dateien))
}

/// Prüft, dass der einzige Fehler `ursache` ist und in `datei`, Zeile `zeile` das Stück
/// `stueck` trifft.
fn einziger(
    gelesen: &Gelesen,
    texte: &[(&str, &str)],
    ursache: &LeseUrsache,
    datei: &str,
    zeile: usize,
    stueck: &str,
) {
    assert_eq!(gelesen.fehler.len(), 1, "{:?}", gelesen.fehler);
    let f = &gelesen.fehler[0];
    assert_eq!(&f.ursache, ursache);
    assert_eq!(gelesen.dateien[f.stelle.datei.nummer()], datei);
    let text = texte.iter().find(|(p, _)| *p == datei).unwrap().1;
    let zeilentext = text.lines().nth(zeile - 1).unwrap();
    assert_eq!(f.stelle.zeile, zeile, "{f}");
    let getroffen: String = zeilentext
        .chars()
        .skip(f.stelle.spalte - 1)
        .take(f.stelle.laenge)
        .collect();
    assert_eq!(getroffen, stueck, "{f}");
}

const NUTZER: &str = "groesse x [m]\nteil s: S (x = x)\n";

#[test]
fn kreis_aus_zwei_dateien() {
    let haupt = "nutze \"lib/a.wn\"\n";
    let texte = [
        ("", haupt),
        ("lib/a.wn", "nutze \"b.wn\"\n"),
        ("lib/b.wn", "# b nutzt a\nnutze \"./a.wn\"\n"),
    ];
    let gelesen = alles(haupt, &texte[1..]);
    let kreis = NutzeFehler::Kreis {
        dateien: vec!["lib/a.wn".into(), "lib/b.wn".into(), "lib/a.wn".into()],
    };
    einziger(
        &gelesen,
        &texte,
        &LeseUrsache::Nutze(kreis),
        "lib/b.wn",
        2,
        "./a.wn",
    );
}

#[test]
fn fehlende_datei() {
    let haupt = format!("nutze \"fehlt.wn\"\n{NUTZER}");
    let texte = [("", haupt.as_str())];
    let gelesen = alles(&haupt, &[]);
    // Der Teil nennt einen Baustein, den es ohne die Datei nicht gibt.
    assert_eq!(gelesen.fehler.len(), 2);
    let ursache = LeseUrsache::Nutze(NutzeFehler::DateiFehlt {
        pfad: "fehlt.wn".into(),
    });
    let erster = Gelesen {
        modell: None,
        fehler: gelesen.fehler[..1].to_vec(),
        hinweise: Vec::new(),
        dateien: gelesen.dateien.clone(),
    };
    einziger(&erster, &texte, &ursache, "", 1, "fehlt.wn");
}

#[test]
fn punkte_ueber_die_wurzel() {
    let haupt = "nutze \"lib/a.wn\"\n";
    let texte = [("", haupt), ("lib/a.wn", "nutze \"../../b.wn\"\n")];
    let gelesen = alles(haupt, &texte[1..]);
    let ursache = LeseUrsache::Nutze(NutzeFehler::UeberDieWurzel {
        pfad: "../../b.wn".into(),
    });
    einziger(&gelesen, &texte, &ursache, "lib/a.wn", 1, "../../b.wn");

    // Absolute Pfade und `\` sind ungültig, ein Pfad ohne Anführungszeichen fehlt.
    for (zeile, ursache) in [
        (
            "nutze \"/b.wn\"",
            NutzeFehler::UngueltigerPfad {
                pfad: "/b.wn".into(),
            },
        ),
        (
            "nutze \"lib\\b.wn\"",
            NutzeFehler::UngueltigerPfad {
                pfad: "lib\\b.wn".into(),
            },
        ),
        ("nutze b.wn", NutzeFehler::PfadFehlt),
    ] {
        let fehler = lies_modell(zeile).unwrap_err();
        assert_eq!(fehler.ursache, LeseUrsache::Nutze(ursache), "{zeile}");
        assert_eq!(
            fehler.stelle.spalte,
            if zeile.contains('"') { 8 } else { 7 }
        );
    }
}

#[test]
fn genutzte_datei_nur_mit_bausteinen() {
    let haupt = "nutze \"a.wn\"\n";
    let a = "baustein S\n  groesse x [m]\nende\n\n  größe y [m]\n";
    let texte = [("", haupt), ("a.wn", a)];
    let gelesen = alles(haupt, &texte[1..]);
    let ursache = LeseUrsache::Nutze(NutzeFehler::NurBausteine {
        wort: "größe".into(),
    });
    einziger(&gelesen, &texte, &ursache, "a.wn", 5, "größe");
    // Der Baustein selbst ist heil.
    assert!(gelesen.modell.is_some());

    // `nutze` in einem Baustein ist verboten.
    let fehler = lies_modell("baustein S\n  nutze \"a.wn\"\nende\n").unwrap_err();
    assert!(matches!(
        fehler.ursache,
        LeseUrsache::Baustein(BausteinFehler::VerbotenImBaustein { .. })
    ));
}

#[test]
fn zwei_bausteine_gleichen_namens() {
    let haupt = "nutze \"a.wn\"\nnutze \"b.wn\"\n";
    let texte = [
        ("", haupt),
        ("a.wn", "baustein S\n  groesse x [m]\nende\n"),
        ("b.wn", "# anderer\nbaustein S\n  groesse y [m]\nende\n"),
    ];
    let gelesen = alles(haupt, &texte[1..]);
    let ursache = LeseUrsache::Nutze(NutzeFehler::BausteinInZweiDateien {
        name: "S".into(),
        dateien: Box::new(["a.wn".into(), "b.wn".into()]),
    });
    einziger(&gelesen, &texte, &ursache, "b.wn", 2, "S");
    assert!(ursache.to_string().contains("\"a.wn\" und in \"b.wn\""));
}

#[test]
fn derselbe_baustein_ueber_zwei_wege() {
    let haupt = format!("nutze \"a.wn\"\nnutze \"b/b.wn\"\n{NUTZER}teil a: A\nteil b: B\n");
    let gemeinsam = "baustein S\n  groesse x [m]\n  groesse y [m]\n  block B: y = 2*x\nende\n";
    let bibliothek = [
        (
            "a.wn",
            "nutze \"gemeinsam.wn\"\nbaustein A\n  teil s: S\nende\n",
        ),
        (
            "b/b.wn",
            "nutze \"../gemeinsam.wn\"\nbaustein B\n  teil s: S\nende\n",
        ),
        ("gemeinsam.wn", gemeinsam),
    ];
    // Die gelesene Datei sieht S nicht: Sie nutzt gemeinsam.wn nicht selbst.
    let gelesen = alles(&haupt, &bibliothek);
    assert_eq!(gelesen.fehler.len(), 1, "{:?}", gelesen.fehler);
    assert_eq!(
        gelesen.fehler[0].ursache,
        LeseUrsache::Baustein(BausteinFehler::UnbekannterBaustein { name: "S".into() })
    );

    let haupt = haupt.replace("nutze \"a.wn\"", "nutze \"a.wn\"\nnutze \"gemeinsam.wn\"");
    let modell = lies_modell_mit(&haupt, &quelle(&bibliothek)).unwrap();
    // gemeinsam.wn ist einmal gelesen, S ist ein Baustein.
    let mut dateien = modell.dateien().to_vec();
    dateien.sort();
    assert_eq!(dateien, ["", "a.wn", "b/b.wn", "gemeinsam.wn"]);
    let mit_s: Vec<&str> = modell
        .teile()
        .iter()
        .filter(|(_, t)| t.baustein().eq_ignore_ascii_case("s"))
        .map(|(_, t)| t.name())
        .collect();
    assert_eq!(mit_s.len(), 3, "{mit_s:?}");
    let s = modell.stelle(Element::Baustein("S")).unwrap();
    assert_eq!(modell.dateien()[s.name.datei.nummer()], "gemeinsam.wn");
}

#[test]
fn fehler_in_der_genutzten_datei() {
    let haupt = format!("nutze \"lib/s.wn\"\n{NUTZER}");
    let s = "baustein S\n  groesse x [m]\n  block B: x = 2*zz\nende\n";
    let texte = [("", haupt.as_str()), ("lib/s.wn", s)];
    let gelesen = alles(&haupt, &texte[1..]);
    assert_eq!(gelesen.fehler.len(), 2, "{:?}", gelesen.fehler);
    // Zuerst die gelesene Datei: das Teil als Folge des kaputten Bausteins.
    let teil = &gelesen.fehler[0];
    assert_eq!(teil.stelle.datei, Datei::HAUPT);
    assert_eq!(teil.art, Fehlerart::Folge);
    // Dann der Fehler in lib/s.wn mit seiner Stelle in der Formel.
    let formel = &gelesen.fehler[1];
    assert_eq!(gelesen.dateien[formel.stelle.datei.nummer()], "lib/s.wn");
    assert_eq!(
        (
            formel.stelle.zeile,
            formel.stelle.spalte,
            formel.stelle.laenge
        ),
        (3, 18, 2)
    );
}

#[test]
fn quelltext_mit_genutzten_dateien() {
    let bibliothek = quelle(&[("bibliothek/stufe.wn", STUFE)]);
    let mut quelltext = Quelltext::lies_mit(KETTE_GETEILT, &bibliothek);
    assert_eq!(quelltext.schreibe(), KETTE_GETEILT);
    assert!(quelltext.modell().fehler.is_empty());
    // Eine Änderung an einem Teil mit einem Baustein aus der Bibliothek wird geprüft wie
    // in der Datei.
    let platz = quelltext
        .finde(wirknetz_kern::quelltext::Elementart::Teil, "s2", None)
        .unwrap();
    quelltext
        .ersetze(platz, "teil s2: Stufe (alpha = alpha, KA = KA, ZE = ZE)")
        .unwrap();
    assert!(quelltext.modell().fehler.is_empty());
    assert!(quelltext.ersetze(platz, "teil s2: Stuf").is_err());
}

#[test]
fn umbenennen_in_der_bibliothek_nennt_die_datei() {
    use wirknetz_kern::quelltext::{Aenderungsfehler, Umbenennung};
    let bibliothek = quelle(&[("bibliothek/stufe.wn", STUFE)]);
    let mut quelltext = Quelltext::lies_mit(KETTE_GETEILT, &bibliothek);
    let erwartet = |name: &str| Aenderungsfehler::InAndererDatei {
        name: name.into(),
        datei: "bibliothek/stufe.wn".into(),
    };
    assert_eq!(
        quelltext.benenne_um(Umbenennung::Baustein, "Stufe", "X"),
        Err(erwartet("Stufe"))
    );
    assert_eq!(
        quelltext.benenne_um(Umbenennung::Groesse(Some("Stufe")), "T", "M"),
        Err(erwartet("T"))
    );
    assert!(matches!(
        quelltext.benenne_um(Umbenennung::Baustein, "Gibtsnicht", "X"),
        Err(Aenderungsfehler::UnbekannterName { .. })
    ));
    // Umbenennen in der gelesenen Datei behält die genutzten Texte.
    quelltext
        .benenne_um(Umbenennung::Groesse(None), "n2", "n_zw")
        .unwrap();
    assert!(quelltext.modell().fehler.is_empty());
}

#[test]
fn bibliothek_hinzufuegen() {
    use wirknetz_kern::quelltext::{Aenderungsfehler, Einfuegeort};
    let haupt = "groesse x [m]\n";
    let s = "baustein S\n  groesse x [m]\n  groesse y [m]\n  block B: y = 2*x\nende\n";
    let bibliothek = quelle(&[("lib/s.wn", s)]);
    let mut quelltext = Quelltext::lies_mit(haupt, &bibliothek);
    // Ohne Quelle ist die Datei nicht geladen, nicht fehlend.
    let ohne = quelltext
        .clone()
        .fuege_ein(Einfuegeort::Dateiende, "nutze \"lib/s.wn\"");
    let Err(Aenderungsfehler::Lesen(fehler)) = ohne else {
        panic!("{ohne:?}");
    };
    assert_eq!(
        fehler.ursache,
        LeseUrsache::Nutze(NutzeFehler::DateiNichtGeladen {
            pfad: "lib/s.wn".into()
        })
    );
    quelltext
        .fuege_ein_mit(Einfuegeort::Dateiende, "nutze \"lib/s.wn\"", &bibliothek)
        .unwrap();
    quelltext
        .fuege_ein(Einfuegeort::Dateiende, "teil s: S (x = x)")
        .unwrap();
    let gelesen = quelltext.modell();
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    assert!(gelesen.modell.unwrap().groesse_id("s.y").is_some());
}

#[test]
fn baustein_in_gelesener_datei_und_bibliothek() {
    let haupt = "nutze \"a.wn\"\nbaustein S\n  groesse y [m]\nende\n";
    let gelesen = alles(haupt, &[("a.wn", "baustein S\n  groesse x [m]\nende\n")]);
    let text = gelesen.fehler[0].ursache.to_string();
    assert!(
        text.ends_with("in \"a.wn\" und in der gelesenen Datei"),
        "{text}"
    );
}
