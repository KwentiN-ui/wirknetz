//! M19 Teil 1b und 1c: Auskunft an einer Stelle des Texts und Gliederung der Datei.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::collections::HashMap;
use std::fmt::Write as _;
use std::time::Instant;

use wirknetz_kern::gliederung::{Eintrag, Eintragsart};
use wirknetz_kern::quelltext::{Elementart, Quelltext};
use wirknetz_kern::textstelle::{Datei, Element, Stelle, Textort};
use wirknetz_kern::verzeichnis::{
    Auskunft, Bedeutung, Modellelement, Namensauskunft, Verzeichnis, Ziel,
};
use wirknetz_kern::{Art, lies_modell};

const KETTE: &str = include_str!("../../modelle/getriebe_kette.wn");
const KRAN: &str = include_str!("../../modelle/kran_katalog.wn");
const KETTE_GETEILT: &str = include_str!("../../pruefung/modelle/kette_mit_nutze.wn");
const STUFE: &str = include_str!("../../pruefung/modelle/bibliothek/stufe.wn");

/// Ort des `vorkommen`-ten `wort` (ab 0) in der Zeile, `versatz` Zeichen hinter seinem
/// Anfang.
fn ort(text: &str, zeile: usize, wort: &str, vorkommen: usize, versatz: usize) -> Textort {
    let inhalt = text.lines().nth(zeile - 1).unwrap();
    let (byte, _) = inhalt.match_indices(wort).nth(vorkommen).unwrap();
    Textort {
        zeile,
        spalte: inhalt[..byte].chars().count() + 1 + versatz,
    }
}

/// Nummer der ersten Zeile, die `anfang` enthält.
fn zeile_mit(text: &str, anfang: &str) -> usize {
    text.lines().position(|z| z.contains(anfang)).unwrap() + 1
}

fn name(auskunft: Auskunft) -> Namensauskunft {
    match auskunft {
        Auskunft::Name(n) => *n,
        andere => panic!("kein Name: {andere:?}"),
    }
}

#[test]
fn groesse_in_einer_formel_im_baustein() {
    let v = Quelltext::lies(KETTE).verzeichnis();
    let zeile = zeile_mit(KETTE, "block Pressung Ritzel:");
    let n = name(v.auskunft(ort(KETTE, zeile, "sigH1", 0, 2)));
    assert_eq!(n.name, "sigH1");
    assert!(matches!(&n.ziel, Ziel::Groesse { bereich, name }
        if bereich.baustein.as_deref() == Some("Stufe") && name == "sigH1"));
    let Bedeutung::Groesse(Some(g)) = &n.bedeutung else {
        panic!("{:?}", n.bedeutung)
    };
    assert_eq!(
        (g.einheit(), g.art(), g.beschreibung()),
        ("MPa", None, Some("Flankenpressung Ritzel"))
    );
    let fest = n.festlegung.unwrap();
    assert_eq!(fest.zeile, zeile_mit(KETTE, "quantity sigH1"));
    assert_eq!((fest.datei, fest.laenge), (Datei::HAUPT, 5));
    // Verwendet in der Formel und im Nachweis, im Baustein; nicht die Festlegung.
    let zeilen: Vec<usize> = n.verwendungen.iter().map(|s| s.zeile).collect();
    assert_eq!(
        zeilen,
        [zeile, zeile_mit(KETTE, "block Flanke Ritzel:")],
        "{:?}",
        n.verwendungen
    );
    // Auf der Festlegung dieselbe Auskunft, auch mit der Schreibmarke hinter dem Namen.
    let auf_fest = name(v.auskunft(Textort {
        zeile: fest.zeile,
        spalte: fest.spalte + fest.laenge,
    }));
    assert_eq!(auf_fest.ziel, n.ziel);
    assert_eq!(auf_fest.verwendungen, n.verwendungen);
    // Der Block selbst ist ein Nachweis oder keiner.
    let flanke = name(v.auskunft(ort(
        KETTE,
        zeile_mit(KETTE, "block Flanke Ritzel:"),
        "Flanke",
        0,
        0,
    )));
    assert_eq!(flanke.bedeutung, Bedeutung::Block { nachweis: true });
    let pressung = name(v.auskunft(ort(KETTE, zeile, "Pressung", 0, 0)));
    assert_eq!(pressung.bedeutung, Bedeutung::Block { nachweis: false });
}

#[test]
fn teil_und_uebergabe() {
    let v = Quelltext::lies(KETTE).verzeichnis();
    let zeile = zeile_mit(KETTE, "part s2:");
    let s2 = name(v.auskunft(ort(KETTE, zeile, "s2", 0, 1)));
    assert_eq!(
        s2.bedeutung,
        Bedeutung::Teil {
            baustein: "Stufe".into()
        }
    );
    assert_eq!(s2.festlegung.unwrap().zeile, zeile);
    // `Stufe` hinter dem Doppelpunkt ist der Baustein, festgelegt in seiner Kopfzeile.
    let stufe = name(v.auskunft(ort(KETTE, zeile, "Stufe", 0, 0)));
    assert_eq!(stufe.bedeutung, Bedeutung::Baustein);
    assert_eq!(
        stufe.festlegung.unwrap().zeile,
        zeile_mit(KETTE, "component Stufe")
    );
    assert_eq!(stufe.verwendungen.len(), 2);
    // `n = n2`: links die Größe des Bausteins, rechts die der Ebene.
    let innen = name(v.auskunft(ort(KETTE, zeile, "n = n2", 0, 0)));
    assert!(matches!(&innen.ziel, Ziel::Groesse { bereich, name }
        if bereich.baustein.as_deref() == Some("Stufe") && name == "n"));
    let Bedeutung::Groesse(Some(g)) = &innen.bedeutung else {
        panic!()
    };
    assert_eq!(g.art(), Some(Art::Abzudecken));
    assert_eq!(g.beschreibung(), Some("Drehzahl des Ritzels"));
    let aussen = name(v.auskunft(ort(KETTE, zeile, "n2", 0, 1)));
    assert!(matches!(&aussen.ziel, Ziel::Groesse { bereich, name }
        if bereich.baustein.is_none() && name == "n2"));
    // `n` des Bausteins ist außen als Übergabe, als `s1.n` im Block und im Punkt verwendet.
    let aussen_zeilen: Vec<usize> = innen
        .verwendungen
        .iter()
        .map(|s| s.zeile)
        .filter(|z| *z >= zeile)
        .collect();
    assert_eq!(
        aussen_zeilen,
        [
            zeile,
            zeile_mit(KETTE, "block Drehzahl 1-2"),
            zeile_mit(KETTE, "point AP2_Stufe1")
        ]
    );
}

#[test]
fn pfad_im_punkt_loest_je_glied_auf() {
    let v = Quelltext::lies(KETTE).verzeichnis();
    let zeile = zeile_mit(KETTE, "point AP2_Stufe1");
    let s1 = name(v.auskunft(ort(KETTE, zeile, "s1.T", 0, 0)));
    assert!(matches!(s1.bedeutung, Bedeutung::Teil { .. }));
    assert_eq!(s1.stelle.laenge, 2);
    let t = name(v.auskunft(ort(KETTE, zeile, "s1.T", 0, 3)));
    assert_eq!(t.stelle.laenge, 1);
    let Bedeutung::Groesse(Some(g)) = &t.bedeutung else {
        panic!()
    };
    assert_eq!(g.beschreibung(), Some("Drehmoment am Ritzel"));
    assert_eq!(t.festlegung.unwrap().zeile, zeile_mit(KETTE, "quantity T "));
    let punkt = name(v.auskunft(ort(KETTE, zeile, "AP2_Stufe1", 0, 0)));
    assert_eq!(punkt.bedeutung, Bedeutung::Punkt);
}

#[test]
fn baustein_aus_genutzter_datei() {
    let quelle = HashMap::from([("bibliothek/stufe.wn".to_owned(), STUFE.to_owned())]);
    let q = Quelltext::lies_mit(KETTE_GETEILT, &quelle);
    let v = q.verzeichnis();
    assert_eq!(v.dateien(), ["", "bibliothek/stufe.wn"]);
    let zeile = zeile_mit(KETTE_GETEILT, "part s1:");
    let stufe = name(v.auskunft(ort(KETTE_GETEILT, zeile, "Stufe", 0, 3)));
    let fest = stufe.festlegung.unwrap();
    assert_eq!(fest.datei.nummer(), 1);
    assert_eq!(fest.zeile, zeile_mit(STUFE, "component Stufe"));
    assert_eq!(
        stufe.ziel,
        Ziel::Baustein {
            datei: "bibliothek/stufe.wn".into(),
            name: "Stufe".into()
        }
    );
    // Eine Größe des Bausteins: Festlegung in der genutzten Datei, Verwendungen hier.
    let u = name(v.auskunft(ort(
        KETTE_GETEILT,
        zeile_mit(KETTE_GETEILT, "block Drehzahl"),
        "s1.u",
        0,
        3,
    )));
    assert_eq!(u.festlegung.unwrap().datei.nummer(), 1);
    assert_eq!(u.verwendungen.len(), 1);
    // Die Datei hinter `nutze`.
    let datei = name(v.auskunft(ort(
        KETTE_GETEILT,
        zeile_mit(KETTE_GETEILT, "use"),
        "bibliothek",
        0,
        0,
    )));
    assert_eq!(datei.bedeutung, Bedeutung::Datei);
    assert_eq!(
        datei.ziel,
        Ziel::Datei {
            pfad: "bibliothek/stufe.wn".into()
        }
    );
    // Vom Ziel zum Element des Modells und zurück zur Stelle.
    let modell = q.modell().modell.unwrap();
    let Some(Modellelement::ImBaustein(id, Element::Groesse(g))) = u.ziel.element(&modell) else {
        panic!("{:?}", u.ziel.element(&modell))
    };
    let baustein = modell.baustein(id).unwrap();
    assert_eq!(
        baustein
            .beschreibung()
            .stelle(Element::Groesse(g))
            .unwrap()
            .name,
        u.festlegung.unwrap()
    );
    let Some(Modellelement::ImModell(element)) = stufe.ziel.element(&modell) else {
        panic!()
    };
    assert_eq!(modell.stelle(element).unwrap().name, fest);
}

const WAHL: &str = "\
choice Werkstoff: S235, S355
quantity sig [Pa] \"Spannung\"
quantity x [1] design 0.1..10
catalog Profil: sig
    IPE100: 1e6
    IPE200: 2e6
cases Grenze:
    if x < 1 and Werkstoff is S355: sig = 2*sqrt(x) + pi
    else: sig = 1
point P: Werkstoff = S235, Profil = IPE200, x = 2
";

#[test]
fn werte_einer_auswahl_schluesselwoerter_und_funktionen() {
    let v = Quelltext::lies(WAHL).verzeichnis();
    let wert = name(v.auskunft(ort(WAHL, 8, "S355", 0, 2)));
    assert_eq!(
        wert.bedeutung,
        Bedeutung::Wert {
            auswahl: "Werkstoff".into()
        }
    );
    assert_eq!(
        (wert.festlegung.unwrap().zeile, wert.verwendungen.len()),
        (1, 1)
    );
    let auswahl = name(v.auskunft(ort(WAHL, 8, "Werkstoff", 0, 0)));
    assert_eq!(
        auswahl.bedeutung,
        Bedeutung::Auswahl {
            werte: vec!["S235".into(), "S355".into()]
        }
    );
    assert_eq!(auswahl.verwendungen.len(), 2);
    // Im Punkt: der Wert der Auswahl und die Zeile des Katalogs.
    assert_eq!(
        name(v.auskunft(ort(WAHL, 10, "S235", 0, 0)))
            .festlegung
            .unwrap()
            .zeile,
        1
    );
    let zeile = name(v.auskunft(ort(WAHL, 10, "IPE200", 0, 0)));
    assert_eq!(zeile.festlegung.unwrap().zeile, 6);
    let katalog = name(v.auskunft(ort(WAHL, 10, "Profil", 0, 0)));
    assert_eq!(
        katalog.bedeutung,
        Bedeutung::Katalog {
            zeilen: vec!["IPE100".into(), "IPE200".into()]
        }
    );
    // Spalte des Katalogs ist die Größe.
    assert_eq!(
        name(v.auskunft(ort(WAHL, 4, "sig", 0, 0)))
            .festlegung
            .unwrap()
            .zeile,
        2
    );
    let schluessel = |zeile, wort: &str| match v.auskunft(ort(WAHL, zeile, wort, 0, 1)) {
        Auskunft::Schluesselwort { wort, .. } => wort,
        andere => panic!("{andere:?}"),
    };
    assert_eq!(schluessel(7, "cases"), "cases");
    assert_eq!(schluessel(8, "if"), "if");
    assert_eq!(schluessel(8, "is"), "is");
    assert_eq!(schluessel(3, "design"), "design");
    assert!(matches!(
        v.auskunft(ort(WAHL, 8, "sqrt", 0, 0)),
        Auskunft::Funktion { name, stelle: Stelle { laenge: 4, .. } } if name == "sqrt"
    ));
    assert!(matches!(
        v.auskunft(ort(WAHL, 8, "pi", 0, 0)),
        Auskunft::Konstante { .. }
    ));
    // Zahl, Beschreibung, Leerraum: nichts.
    assert_eq!(v.auskunft(ort(WAHL, 9, "1", 0, 0)), Auskunft::Nichts);
    assert_eq!(v.auskunft(ort(WAHL, 2, "Spannung", 0, 2)), Auskunft::Nichts);
    assert_eq!(
        v.auskunft(Textort {
            zeile: 99,
            spalte: 1
        }),
        Auskunft::Nichts
    );
}

#[test]
fn auskunft_in_einer_datei_mit_fehlern() {
    // Die zweite Zeile ist unlesbar, die dritte nennt eine unbekannte Größe, die letzte
    // ist unfertig; was sich erkennen lässt, hat trotzdem seine Auskunft.
    let text = "quantity a [m] \"Länge\"\ngrosse b [m]\nblock B: a = 2*c\nblock C: a + \n";
    let q = Quelltext::lies(text);
    assert!(q.modell().fehler.len() >= 3);
    let v = q.verzeichnis();
    let a = name(v.auskunft(ort(text, 3, "a =", 0, 0)));
    assert_eq!(a.festlegung.unwrap().zeile, 1);
    assert_eq!(a.verwendungen.len(), 2);
    assert_eq!(v.auskunft(ort(text, 3, "c", 1, 0)), Auskunft::Nichts);
    assert_eq!(v.auskunft(ort(text, 2, "b", 0, 0)), Auskunft::Nichts);
    assert!(matches!(
        v.auskunft(ort(text, 4, "a", 0, 0)),
        Auskunft::Name(_)
    ));
}

fn kette_als_text(ringe: usize) -> String {
    let mut text = String::from("quantity x0 [1]\n");
    for i in 1..=ringe {
        let p = i - 1;
        writeln!(
            text,
            "quantity x{i} [1]\nquantity y{i} [1]\nquantity z{i} [1]"
        )
        .unwrap();
        writeln!(text, "# Ring {i}\nblock R{i}a: y{i}*z{i} = 2*x{p}").unwrap();
        writeln!(text, "block R{i}b: z{i} = y{i} + x{i}").unwrap();
        writeln!(text, "block R{i}c: 2*x{i}*y{i} = z{i}\n").unwrap();
    }
    text
}

#[test]
fn zeit_der_auskunft() {
    let gross = kette_als_text(33_334);
    let t = Instant::now();
    let q = Quelltext::lies(&gross);
    let gelesen = q.modell();
    let lesen = t.elapsed();
    assert!(gelesen.fehler.is_empty());
    let t = Instant::now();
    let v = q.verzeichnis();
    let bauen = t.elapsed();
    let zeile = zeile_mit(&gross, "block R20000b:");
    let stelle = ort(&gross, zeile, "y20000", 0, 1);
    let t = Instant::now();
    let runden = 1000;
    let mut verwendungen = 0;
    for _ in 0..runden {
        verwendungen += name(v.auskunft(stelle)).verwendungen.len();
    }
    let gross_je = t.elapsed() / runden;
    assert_eq!(verwendungen, 3000);
    let v = Verzeichnis::neu("", KETTE, &HashMap::<String, String>::new());
    let stelle = ort(
        KETTE,
        zeile_mit(KETTE, "block Pressung Ritzel:"),
        "sigH1",
        0,
        0,
    );
    let t = Instant::now();
    for _ in 0..runden {
        verwendungen += name(v.auskunft(stelle)).verwendungen.len();
    }
    assert_eq!(verwendungen, 5000);
    let kette_je = t.elapsed() / runden;
    println!(
        "Auskunft: Kette {kette_je:?}; 100 000 Blöcke: Modell lesen {lesen:?}, Verzeichnis \
         bauen {bauen:?}, Auskunft {gross_je:?}"
    );
    if !cfg!(debug_assertions) {
        assert!(gross_je < std::time::Duration::from_millis(1));
        assert!(kette_je < std::time::Duration::from_millis(1));
    }
}

/// Die Gliederung als Text: je Eintrag Zeilen, Art und Name, Kinder eingerückt.
fn als_text(eintraege: &[Eintrag], tiefe: usize, aus: &mut String) {
    for e in eintraege {
        let art = match e.art {
            Eintragsart::Element(art) => format!("{art:?}"),
            andere => format!("{andere:?}"),
        };
        let name = e.name.as_ref().map_or("", |n| n.text.as_str());
        writeln!(
            aus,
            "{}{}-{} {art} {name}",
            "  ".repeat(tiefe),
            e.zeilen.erste,
            e.zeilen.letzte
        )
        .unwrap();
        als_text(&e.kinder, tiefe + 1, aus);
    }
}

/// Die Einträge decken die Zeilen `erste..=letzte` ohne Lücke und ohne Überlappung.
fn deckt(eintraege: &[Eintrag], erste: usize, letzte: usize) {
    let mut naechste = erste;
    for e in eintraege {
        assert_eq!(e.zeilen.erste, naechste, "{e:?}");
        assert!(e.zeilen.letzte >= e.zeilen.erste);
        naechste = e.zeilen.letzte + 1;
        if e.art == Eintragsart::Element(Elementart::Baustein) {
            deckt(&e.kinder, e.zeilen.erste + 1, e.zeilen.letzte - 1);
        } else {
            assert!(e.kinder.is_empty());
        }
    }
    assert_eq!(naechste, letzte + 1);
}

#[test]
fn gliederung_von_kran_und_kette() {
    let q = Quelltext::lies(KRAN);
    let g = q.gliederung();
    deckt(&g, 1, KRAN.lines().count());
    let mut text = String::new();
    als_text(&g, 0, &mut text);
    let zeilen: Vec<&str> = text.lines().collect();
    assert_eq!(
        zeilen[..6],
        [
            "1-9 Kommentar ",
            "10-10 Leerzeilen ",
            "11-11 Kommentar ",
            "12-12 Groesse Q",
            "13-13 Groesse L",
            "14-14 Groesse HK",
        ]
    );
    assert_eq!(
        zeilen[zeilen.len() - 5..],
        [
            "84-85 Kommentar ",
            "86-86 Punkt Beispielkran",
            "87-87 Leerzeilen ",
            "88-89 Kommentar ",
            "90-101 Frage Kosten",
        ]
    );
    // Der Name steht an seiner Stelle.
    let katalog = g
        .iter()
        .find(|e| e.art == Eintragsart::Element(Elementart::Katalog))
        .unwrap();
    let stelle = katalog.name.as_ref().unwrap().stelle;
    assert_eq!((stelle.zeile, stelle.spalte, stelle.laenge), (79, 9, 9));

    let g = Quelltext::lies(KETTE).gliederung();
    deckt(&g, 1, KETTE.lines().count());
    let oben: Vec<String> = g
        .iter()
        .filter(|e| matches!(e.art, Eintragsart::Element(_)))
        .map(|e| format!("{:?} {}", e.art, e.name.as_ref().unwrap().text))
        .collect();
    assert_eq!(
        oben,
        [
            "Element(Baustein) Stufe",
            "Element(Groesse) alpha",
            "Element(Groesse) KA",
            "Element(Groesse) ZE",
            "Element(Groesse) sigHzul",
            "Element(Groesse) x_max",
            "Element(Groesse) n2",
            "Element(Teil) s1",
            "Element(Teil) s2",
            "Element(Block) Drehzahl 1-2",
            "Element(Punkt) AP2_Stufe1",
        ]
    );
    let stufe = &g.iter().find(|e| !e.kinder.is_empty()).unwrap();
    assert_eq!(
        (stufe.zeilen.erste, stufe.zeilen.letzte),
        (
            zeile_mit(KETTE, "component Stufe"),
            KETTE.lines().position(|z| z == "end").unwrap() + 1
        )
    );
    let groessen = stufe
        .kinder
        .iter()
        .filter(|e| e.art == Eintragsart::Element(Elementart::Groesse))
        .count();
    assert_eq!(
        groessen,
        lies_modell(KETTE)
            .unwrap()
            .bausteine()
            .iter()
            .next()
            .unwrap()
            .1
            .groessen()
            .count()
    );
}

#[test]
fn gliederung_einer_datei_mit_fehlern() {
    let text = "# Kopf\n\n\ncomponent B\n  quantity a [m]\n  was soll das\n\nquantity b [m]\nblock : a = b\nend zu viel";
    let g = Quelltext::lies(text).gliederung();
    deckt(&g, 1, 10);
    let mut aus = String::new();
    als_text(&g, 0, &mut aus);
    assert_eq!(
        aus,
        "1-1 Kommentar \n2-3 Leerzeilen \n4-10 Baustein B\n  5-5 Groesse a\n  6-6 Unlesbar \n  \
         7-7 Leerzeilen \n  8-8 Groesse b\n  9-9 Unlesbar \n"
    );
    // Ohne `ende` reicht der Baustein bis zum Ende der Datei.
    let g = Quelltext::lies("component B\nquantity a [m]\n").gliederung();
    assert_eq!(g.len(), 1);
    assert_eq!((g[0].zeilen.erste, g[0].zeilen.letzte), (1, 2));
    assert_eq!(g[0].kinder.len(), 1);
}
