//! M21 Teil 1: Die Lage im Bild steht im Text (Abschnitt `bild`), Befehle ändern sie, und
//! Entwürfe legen neue Elemente an. Das Modell ist mit und ohne Abschnitt dasselbe.
#![expect(
    clippy::unwrap_used,
    clippy::too_many_lines,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::time::Instant;

use wirknetz_kern::bild::{Bildort, Hinweisursache};
use wirknetz_kern::entwurf::Entwurf;
use wirknetz_kern::gliederung::Eintragsart;
use wirknetz_kern::quelltext::{Aenderungsfehler, Elementart, Lagewunsch, Quelltext, Umbenennung};
use wirknetz_kern::textstelle::Textort;
use wirknetz_kern::umbenennen::benenne_um;
use wirknetz_kern::verzeichnis::{Auskunft, Verzeichnis};
use wirknetz_kern::vorschlag::Vorschlagsort;
use wirknetz_kern::{
    Art, Belegung, BildFehler, Bildart, Bildelement, Fehlerart, Frage, Groesse, LeseUrsache,
    Modell, Ort, Struktur, Wissensform, lies_modell, lies_modell_alles, lies_modell_alles_mit,
};

const KETTE: &str = include_str!("../../modelle/getriebe_kette.wn");
const STUFE: &str = include_str!("../../pruefung/modelle/bibliothek/stufe.wn");
const MIT_NUTZE: &str = include_str!("../../pruefung/modelle/kette_mit_nutze.wn");

const BILD_STUFE: &str = "    layout\n        quantity T:         40, 480\n        block Umfangskraft: 200, 480\n        quantity d1:        -20, 300\n    end\n";
const BILD_OBEN: &str = "\nlayout\n    part s1:            100, 100\n    part s2:            400, 100\n    block Drehzahl 1-2: 250, 40\n    quantity n2:        250, 160\nend\n";

fn ort(x: i32, y: i32) -> Bildort {
    Bildort { x, y }
}

/// Die Kette mit einem Abschnitt im Baustein `Stufe` und einem auf der obersten Ebene.
fn kette_mit_bild() -> String {
    let (vor, nach) = KETTE.split_once("end\n").unwrap();
    format!("{vor}{BILD_STUFE}end\n{nach}{BILD_OBEN}")
}

/// Die Flankenpressung der ersten Stufe am Punkt `AP2_Stufe1`: die feste Frage.
fn antwort(modell: &Modell) -> f64 {
    let punkt = modell.punkt("AP2_Stufe1").unwrap();
    let bekannt: Vec<_> = punkt.werte().iter().map(|(g, _)| *g).collect();
    let gesucht = modell.groesse_id("s1.sigH1").unwrap();
    let struktur = Struktur::neu(modell);
    let frage = struktur
        .pruefe(&Frage::neu(bekannt, vec![gesucht]))
        .unwrap();
    let mut belegung = Belegung::default();
    for (g, w) in punkt.werte() {
        belegung.setze(*g, *w);
    }
    let loesung = Ort::neu(&frage, &belegung).unwrap().loese().unwrap();
    loesung.wert(gesucht).unwrap()
}

/// Größen, Blöcke und Punkte eines Modells als Vergleichstext.
fn gestalt(m: &Modell) -> String {
    let mut s = String::new();
    for (_, g) in m.groessen().iter() {
        writeln!(s, "{g:?}").unwrap();
    }
    for (_, b) in m.bloecke().iter() {
        writeln!(s, "{} {:?}", b.name(), b.ports()).unwrap();
    }
    writeln!(s, "{:?}", m.punkte()).unwrap();
    s
}

fn namen(m: &Modell<impl wirknetz_kern::Ebene>) -> Vec<(Bildart, String, i32, i32)> {
    m.lage()
        .eintraege()
        .iter()
        .map(|e| {
            let (art, name) = m.bildname(e.element).unwrap();
            (art, name.to_owned(), e.ort.x, e.ort.y)
        })
        .collect()
}

#[test]
fn lage_je_ebene_und_dasselbe_modell() {
    let text = kette_mit_bild();
    let mut gelesen = lies_modell_alles(&text);
    gelesen.hinweise.retain(|h| !h.ursache.ist_bauhinweis());
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    assert!(gelesen.hinweise.is_empty(), "{:?}", gelesen.hinweise);
    let modell = gelesen.modell.unwrap();
    assert_eq!(
        namen(&modell),
        [
            (Bildart::Teil, "s1".to_owned(), 100, 100),
            (Bildart::Teil, "s2".to_owned(), 400, 100),
            (Bildart::Block, "Drehzahl 1-2".to_owned(), 250, 40),
            (Bildart::Groesse, "n2".to_owned(), 250, 160),
        ]
    );
    // Beide Teile zeigen die Lage ihres Bausteins.
    let stufe = modell
        .baustein(modell.baustein_id("Stufe").unwrap())
        .unwrap();
    let s1 = modell.teil(modell.oberste_teile().next().unwrap()).unwrap();
    let s2 = modell.teil(modell.oberste_teile().nth(1).unwrap()).unwrap();
    assert_eq!(s1.baustein_id(), stufe.id());
    assert_eq!(s2.baustein_id(), stufe.id());
    let netz = stufe.beschreibung();
    assert_eq!(
        namen(netz),
        [
            (Bildart::Groesse, "T".to_owned(), 40, 480),
            (Bildart::Block, "Umfangskraft".to_owned(), 200, 480),
            (Bildart::Groesse, "d1".to_owned(), -20, 300),
        ]
    );
    let t = Bildelement::Groesse(netz.groesse_id("T").unwrap());
    let eintrag = netz.lage().eintrag(t).unwrap();
    assert_eq!(
        text.lines().nth(eintrag.stelle.zeile - 1).unwrap().trim(),
        "quantity T:         40, 480"
    );
    let abschnitt = netz.lage().abschnitt().unwrap();
    assert_eq!(
        text.lines().nth(abschnitt.zeilen.erste - 1).unwrap().trim(),
        "layout"
    );
    assert_eq!(
        text.lines()
            .nth(abschnitt.zeilen.letzte - 1)
            .unwrap()
            .trim(),
        "end"
    );
    assert!(!netz.ohne_ort().contains(&t));
    assert_eq!(netz.ohne_ort().len(), netz.bildelemente().count() - 3);
    assert_eq!(modell.ohne_ort().len(), modell.bildelemente().count() - 4);

    // Ohne Abschnitt: dasselbe Modell, dieselbe Antwort, leere Lage, kein Hinweis.
    let mut ohne = lies_modell_alles(KETTE);
    ohne.hinweise.retain(|h| !h.ursache.ist_bauhinweis());
    assert!(ohne.hinweise.is_empty());
    let ohne = ohne.modell.unwrap();
    assert!(ohne.lage().ist_leer() && ohne.lage().abschnitt().is_none());
    assert_eq!(ohne.ohne_ort().len(), ohne.bildelemente().count());
    assert_eq!(gestalt(&ohne), gestalt(&modell));
    assert_eq!(antwort(&ohne).to_bits(), antwort(&modell).to_bits());
}

#[test]
fn jedes_modell_bleibt_mit_abschnitt_dasselbe() {
    let wurzel = env!("CARGO_MANIFEST_DIR");
    for eintrag in std::fs::read_dir(format!("{wurzel}/../modelle")).unwrap() {
        let pfad = eintrag.unwrap().path();
        if pfad.extension().is_none_or(|e| e != "wn") {
            continue;
        }
        let text = std::fs::read_to_string(&pfad).unwrap();
        let ohne = lies_modell(&text).unwrap();
        let mut q = Quelltext::lies(&text);
        let wuensche: Vec<(Bildart, String)> = ohne
            .bildelemente()
            .map(|e| ohne.bildname(e).unwrap())
            .map(|(art, name)| (art, name.to_owned()))
            .collect();
        let liste: Vec<Lagewunsch<'_>> = wuensche
            .iter()
            .enumerate()
            .map(|(i, (art, name))| Lagewunsch {
                art: *art,
                name,
                ort: ort(i32::try_from(i).unwrap() * 10, -5),
            })
            .collect();
        q.setze_lage(None, &liste).unwrap();
        let mut gelesen = q.modell();
        gelesen.hinweise.retain(|h| !h.ursache.ist_bauhinweis());
        assert!(gelesen.fehler.is_empty(), "{pfad:?}: {:?}", gelesen.fehler);
        assert!(
            gelesen.hinweise.is_empty(),
            "{pfad:?}: {:?}",
            gelesen.hinweise
        );
        let mit = gelesen.modell.unwrap();
        assert_eq!(gestalt(&ohne), gestalt(&mit), "{pfad:?}");
        assert!(mit.ohne_ort().is_empty(), "{pfad:?}");
        assert_eq!(mit.lage().eintraege().len(), wuensche.len());
        // Formatieren lässt den neuen Abschnitt stehen und ist beim zweiten Mal fertig.
        let f = q.formatiert().text;
        let abschnitt = q.schreibe();
        let abschnitt = abschnitt.rsplit_once("\nlayout\n").unwrap().1;
        assert!(f.ends_with(abschnitt), "{pfad:?}");
        assert_eq!(Quelltext::lies(&f).formatiert().text, f, "{pfad:?}");
    }
}

#[test]
fn hinweise_und_fehler_des_abschnitts() {
    // Eintrag für eine gelöschte Größe und ein doppelter: Hinweise, kein Fehler.
    let text = "quantity a [1]\nblock B: a = 2\nlayout\n    quantity a: 1, 2\n    quantity weg: 3, 4\n    quantity a: 5, 6\nend\n";
    let mut gelesen = lies_modell_alles(text);
    gelesen.hinweise.retain(|h| !h.ursache.ist_bauhinweis());
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let modell = gelesen.modell.unwrap();
    assert_eq!(namen(&modell), [(Bildart::Groesse, "a".to_owned(), 1, 2)]);
    assert_eq!(gelesen.hinweise.len(), 2);
    let h = &gelesen.hinweise[0];
    assert_eq!(
        (h.stelle.zeile, h.stelle.spalte, h.stelle.laenge),
        (5, 5, 18)
    );
    assert_eq!(
        h.ursache,
        Hinweisursache::BildOhneElement {
            art: Bildart::Groesse,
            name: "weg".into()
        }
    );
    assert!(matches!(
        &gelesen.hinweise[1].ursache,
        Hinweisursache::BildDoppelt { erster, .. } if erster.zeile == 4
    ));
    assert!(h.to_string().contains("weg"));

    // Unlesbare Zeile, zweiter Abschnitt, fehlendes `ende`: Lesefehler, das Modell bleibt.
    let text = "quantity a [1]\nlayout\n    quantity a: 1\n    kreis a: 1, 2\nend\nlayout\nend\ncomponent B\n    quantity x [1]\n    layout\n        quantity x: 1, 1\nend\n";
    let gelesen = lies_modell_alles(text);
    let ursachen: Vec<_> = gelesen
        .fehler
        .iter()
        .map(|f| (f.stelle.zeile, &f.ursache))
        .collect();
    assert!(
        matches!(
            ursachen[0],
            (3, LeseUrsache::Bild(BildFehler::OrtUnlesbar { .. }))
        ),
        "{ursachen:?}"
    );
    assert!(matches!(
        ursachen[1],
        (4, LeseUrsache::Bild(BildFehler::UnbekannteArt { .. }))
    ));
    assert!(matches!(
        ursachen[2],
        (6, LeseUrsache::Bild(BildFehler::ZweiterAbschnitt))
    ));
    assert!(gelesen.fehler.iter().all(|f| f.art == Fehlerart::Eigen));
    assert!(gelesen.fehler.len() == 4, "{ursachen:?}");
    assert!(gelesen.modell.unwrap().groesse_id("a").is_some());

    // `bild` als Name: `bild:` ist eine gewöhnliche Katalogzeile; mit Leerzeichen vor dem
    // Doppelpunkt nennt ein einziger Fehler das Schlüsselwort, ohne Folgefehler.
    let gelesen = lies_modell_alles("quantity s [1]\ncatalog W: s\n  layout: 1\n  B: 3\n");
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let gelesen = lies_modell_alles("quantity s [1]\ncatalog W: s\n  layout : 1\n  B: 3\n");
    assert_eq!(gelesen.fehler.len(), 1, "{:?}", gelesen.fehler);
    let fehler = &gelesen.fehler[0];
    assert_eq!(fehler.stelle.zeile, 3);
    assert_eq!(fehler.ursache, LeseUrsache::Bild(BildFehler::AlsName));
    assert!(fehler.to_string().contains("Schlüsselwort"));
}

#[test]
fn lage_setzen_und_entfernen_zeichengenau() {
    for zeilenende in ["\n", "\r\n"] {
        let kette = KETTE.replace('\n', zeilenende);
        let wuensche = [
            Lagewunsch {
                art: Bildart::Groesse,
                name: "T",
                ort: ort(40, 480),
            },
            Lagewunsch {
                art: Bildart::Block,
                name: "Umfangskraft",
                ort: ort(200, 480),
            },
            Lagewunsch {
                art: Bildart::Groesse,
                name: "d1",
                ort: ort(-20, 300),
            },
        ];
        // Ohne Abschnitt: Er entsteht vor dem `ende` des Bausteins.
        let mut q = Quelltext::lies(&kette);
        q.setze_lage(Some("Stufe"), &wuensche).unwrap();
        let (vor, nach) = kette.split_once(&format!("end{zeilenende}")).unwrap();
        let erwartet = format!(
            "{vor}{}end{zeilenende}{nach}",
            BILD_STUFE.replace('\n', zeilenende)
        );
        assert_eq!(q.schreibe(), erwartet);
        let netz_namen = |q: &Quelltext| {
            let m = q.modell().modell.unwrap();
            let b = m.baustein(m.baustein_id("Stufe").unwrap()).unwrap().clone();
            namen(b.beschreibung())
        };
        assert_eq!(netz_namen(&q).len(), 3);
        // Mit Abschnitt: nur die betroffene Zeile ändert sich, Neues kommt ans Ende.
        q.setze_lage(
            Some("Stufe"),
            &[
                Lagewunsch {
                    art: Bildart::Block,
                    name: "Umfangskraft",
                    ort: ort(7, -8),
                },
                Lagewunsch {
                    art: Bildart::Groesse,
                    name: "sigHzul",
                    ort: ort(1, 2),
                },
            ],
        )
        .unwrap();
        let neu = erwartet
            .replace("block Umfangskraft: 200, 480", "block Umfangskraft: 7, -8")
            .replace(
                &format!("-20, 300{zeilenende}"),
                &format!("-20, 300{zeilenende}        quantity sigHzul:   1, 2{zeilenende}"),
            );
        assert_eq!(q.schreibe(), neu);
        assert_eq!(
            netz_namen(&q)[1],
            (Bildart::Block, "Umfangskraft".to_owned(), 7, -8)
        );
        assert_eq!(Quelltext::lies(&q.schreibe()).schreibe(), neu);
        // Oberste Ebene: am Ende der Datei nach einer Leerzeile.
        q.setze_lage(
            None,
            &[Lagewunsch {
                art: Bildart::Teil,
                name: "s1",
                ort: ort(1, 1),
            }],
        )
        .unwrap();
        assert_eq!(
            q.schreibe(),
            format!(
                "{neu}{zeilenende}layout{zeilenende}    part s1: 1, 1{zeilenende}end{zeilenende}"
            )
        );
        // Entfernen: einzelne Zeilen, dann der leere Abschnitt ganz.
        q.entferne_lage(None, Some(&[(Bildart::Teil, "s1")]))
            .unwrap();
        assert_eq!(q.schreibe(), neu);
        q.entferne_lage(Some("Stufe"), Some(&[(Bildart::Groesse, "sigHzul")]))
            .unwrap();
        q.entferne_lage(Some("Stufe"), None).unwrap();
        assert_eq!(q.schreibe(), kette);
        // Unbekanntes Element und unbekannte Ebene ändern nichts.
        assert!(matches!(
            q.setze_lage(
                None,
                &[Lagewunsch {
                    art: Bildart::Groesse,
                    name: "T",
                    ort: ort(0, 0)
                }]
            ),
            Err(Aenderungsfehler::UnbekannterName { .. })
        ));
        assert!(matches!(
            q.setze_lage(Some("Welle"), &wuensche),
            Err(Aenderungsfehler::UnbekannterBaustein { .. })
        ));
        assert_eq!(q.schreibe(), kette);
    }
}

#[test]
fn entfernen_und_umbenennen_fuehren_die_lagezeile_mit() {
    let mut q = Quelltext::lies(&kette_mit_bild());
    let d1 = q.finde(Elementart::Groesse, "d1", Some("Stufe")).unwrap();
    q.entferne(d1).unwrap();
    assert!(!q.schreibe().contains("quantity d1"));
    q.benenne_um(
        Umbenennung::Block(Some("Stufe")),
        "Umfangskraft",
        "Kraft am Umfang",
    )
    .unwrap();
    q.benenne_um(Umbenennung::Groesse(Some("Stufe")), "T", "M_t")
        .unwrap();
    q.benenne_um(Umbenennung::Teil(None), "s2", "zweite")
        .unwrap();
    q.benenne_um(Umbenennung::Baustein, "Stufe", "Radpaar")
        .unwrap();
    let text = q.schreibe();
    assert!(text.contains("        quantity M_t:         40, 480\n        block Kraft am Umfang: 200, 480\n    end\n"), "{text}");
    assert!(text.contains("    part zweite:            400, 100\n"));
    // Das Verzeichnis kennt die Lagezeile als Verwendung (so findet sie auch das
    // Umbenennen über Dateien).
    let text = kette_mit_bild();
    let zeile = text
        .lines()
        .position(|z| z.trim() == "block Umfangskraft: 200, 480")
        .unwrap()
        + 1;
    let v = Quelltext::lies(&text).verzeichnis();
    let Auskunft::Name(a) = v.auskunft(Textort { zeile, spalte: 16 }) else {
        panic!("kein Name in der Lagezeile");
    };
    assert_eq!(a.name, "Umfangskraft");
    assert!(a.verwendungen.iter().any(|s| s.zeile == zeile));
    let dateien = BTreeMap::from([("modell.wn".to_owned(), text.clone())]);
    let Auskunft::Name(a) =
        Verzeichnis::neu("modell.wn", &text, &dateien).auskunft(Textort { zeile, spalte: 16 })
    else {
        panic!("kein Name in der Lagezeile");
    };
    let umbenannt = benenne_um(&dateien, &a.ziel, "Kraft").unwrap();
    let neu = &umbenannt.dateien[0].text;
    assert!(neu.contains("        block Kraft: 200, 480\n"), "{neu}");
    assert!(
        lies_modell_alles(neu)
            .hinweise
            .iter()
            .all(|h| h.ursache.ist_bauhinweis())
    );
    // Der Abschnitt als Ganzes ist ein Stück und ein Eintrag der Gliederung.
    let q = Quelltext::lies(&text);
    let gliederung = q.gliederung();
    let stufe = gliederung
        .iter()
        .find(|e| e.art == Eintragsart::Element(Elementart::Baustein))
        .unwrap();
    let bild = stufe.kinder.last().unwrap();
    assert_eq!(bild.art, Eintragsart::Element(Elementart::Bild));
    assert_eq!(bild.zeilen.letzte - bild.zeilen.erste, 4);
    assert_eq!(bild.zeilen.letzte + 1, stufe.zeilen.letzte);
    assert_eq!(
        gliederung.last().unwrap().art,
        Eintragsart::Element(Elementart::Bild)
    );
}

#[test]
fn entwuerfe_freie_namen_und_blockinhalt() {
    let mut q = Quelltext::lies(&kette_mit_bild());
    assert_eq!(
        q.freier_name(Some("Stufe"), Elementart::Groesse, "T")
            .unwrap(),
        "T2"
    );
    assert_eq!(
        q.freier_name(Some("Stufe"), Elementart::Teil, "x1")
            .unwrap(),
        "x12"
    );
    assert_eq!(q.freier_name(None, Elementart::Groesse, "T").unwrap(), "T");
    assert_eq!(
        q.freier_name(None, Elementart::Block, "Drehzahl 1-2")
            .unwrap(),
        "Drehzahl 1-22"
    );
    assert_eq!(
        q.freier_name(None, Elementart::Baustein, "Stufe").unwrap(),
        "Stufe2"
    );
    assert_eq!(q.freier_name(None, Elementart::Groesse, "block"), None);
    assert_eq!(q.freier_name(None, Elementart::Groesse, "a b"), None);

    let groesse = Groesse::neu("P", "W")
        .mit_art(Art::Abzudecken)
        .mit_beschreibung("Leistung am Ritzel");
    let platz = q
        .fuege_entwurf_ein(Some("Stufe"), &Entwurf::Groesse(groesse), Some(ort(60, 70)))
        .unwrap();
    let zeile_g = q.stueck(platz).unwrap().text().to_owned();
    let platz = q
        .fuege_entwurf_ein(
            Some("Stufe"),
            &Entwurf::Abhaengigkeit {
                name: "Leistung".into(),
                groessen: vec!["P".into(), "T".into(), "n".into()],
            },
            Some(ort(80, 90)),
        )
        .unwrap();
    let zeile_b = q.stueck(platz).unwrap().text().to_owned();
    assert_eq!(
        q.blockinhalt(platz).unwrap().wissensform,
        Wissensform::Abhaengigkeit
    );
    let text = q.schreibe();
    // An der erwarteten Stelle: hinter der letzten Größe, hinter dem letzten Block.
    assert!(
        text.contains(&format!(
            "\"Flankenpressung Rad\"\n{zeile_g}\n    block Zaehnezahlverhaeltnis"
        )),
        "{zeile_g}"
    );
    assert!(
        text.contains(&format!("x2 <= x_max\n{zeile_b}    layout\n")),
        "{zeile_b}"
    );
    assert!(text.contains(
        "        quantity P:         60, 70\n        block Leistung:     80, 90\n    end\n"
    ));
    let mut gelesen = q.modell();
    gelesen.hinweise.retain(|h| !h.ursache.ist_bauhinweis());
    assert!(gelesen.fehler.is_empty() && gelesen.hinweise.is_empty());
    let modell = gelesen.modell.unwrap();
    assert!(modell.groesse_id("s2.P").is_some() && modell.block_id("s1.Leistung").is_some());
    // Formatieren ändert die neuen Zeilen nicht mehr.
    let f = q.formatiert().text;
    for neu in [
        zeile_g.as_str(),
        zeile_b.as_str(),
        "        quantity P:         60, 70\n",
        "        block Leistung:     80, 90\n",
    ] {
        assert!(f.contains(neu), "{neu}");
    }
    // Ein ungültiger Entwurf ändert nichts.
    let vorher = q.schreibe();
    let doppelt = Entwurf::Groesse(Groesse::neu("P", "W"));
    assert!(matches!(
        q.fuege_entwurf_ein(Some("Stufe"), &doppelt, Some(ort(0, 0))),
        Err(Aenderungsfehler::Lesen(_))
    ));
    let nachweis = Entwurf::Nachweis {
        name: "Grenze".into(),
        links: "gibtsnicht".into(),
        rechts: "n2".into(),
    };
    assert!(q.fuege_entwurf_ein(None, &nachweis, None).is_err());
    // Eine unlesbare Seite: Fehler, nichts wird eingefügt.
    let unlesbar = Entwurf::Nachweis {
        name: "Grenze".into(),
        links: "n2 +".into(),
        rechts: "(s1.n".into(),
    };
    assert!(matches!(
        q.fuege_entwurf_ein(None, &unlesbar, Some(ort(1, 1))),
        Err(Aenderungsfehler::Lesen(_))
    ));
    assert_eq!(q.schreibe(), vorher);
    // Nachweis und Teil auf der obersten Ebene; Inhalt des Blocks für das Heben.
    let nachweis = Entwurf::Nachweis {
        name: "Grenze".into(),
        links: "n2".into(),
        rechts: "s1.n".into(),
    };
    let platz = q
        .fuege_entwurf_ein(None, &nachweis, Some(ort(5, 5)))
        .unwrap();
    let inhalt = q.blockinhalt(platz).unwrap();
    assert_eq!(inhalt.wissensform, Wissensform::Verlauf);
    let zeile = q
        .schreibe()
        .lines()
        .nth(inhalt.spanne.von.zeile - 1)
        .unwrap()
        .to_owned();
    let stueck: String = zeile
        .chars()
        .skip(inhalt.spanne.von.spalte - 1)
        .take(inhalt.spanne.bis.spalte - inhalt.spanne.von.spalte)
        .collect();
    assert_eq!(stueck, "n2 <= s1.n");
    let teil = Entwurf::Teil {
        name: "s3".into(),
        baustein: "Stufe".into(),
        uebergaben: vec![("alpha".into(), "alpha".into())],
    };
    q.fuege_entwurf_ein(None, &teil, Some(ort(700, 100)))
        .unwrap();
    let text = q.schreibe();
    assert!(
        text.contains("n = n2)\npart s3: Stufe (alpha = alpha)\n"),
        "{text}"
    );
    assert!(
        text.ends_with("    block Grenze:       5, 5\n    part s3:            700, 100\nend\n"),
        "{text}"
    );
    assert!(q.modell().fehler.is_empty());
}

#[test]
fn lage_aus_genutzter_datei() {
    let (vor, nach) = STUFE.split_once("end\n").unwrap();
    let stufe = format!("{vor}{BILD_STUFE}end\n{nach}");
    let quelle = HashMap::from([("bibliothek/stufe.wn".to_owned(), stufe)]);
    let gelesen = lies_modell_alles_mit(MIT_NUTZE, &quelle);
    assert!(gelesen.fehler.is_empty() && gelesen.hinweise.is_empty());
    let modell = gelesen.modell.unwrap();
    let b = modell
        .baustein(modell.baustein_id("Stufe").unwrap())
        .unwrap();
    assert_eq!(namen(b.beschreibung()).len(), 3);
    let abschnitt = b.beschreibung().lage().abschnitt().unwrap();
    assert_eq!(
        gelesen.dateien[abschnitt.datei.nummer()],
        "bibliothek/stufe.wn"
    );
    let mut q = Quelltext::lies_mit(MIT_NUTZE, &quelle);
    let wunsch = [Lagewunsch {
        art: Bildart::Groesse,
        name: "T",
        ort: ort(1, 1),
    }];
    assert!(matches!(
        q.setze_lage(Some("Stufe"), &wunsch),
        Err(Aenderungsfehler::InAndererDatei { datei, .. }) if datei == "bibliothek/stufe.wn"
    ));
    assert!(matches!(
        q.entferne_lage(Some("Stufe"), None),
        Err(Aenderungsfehler::InAndererDatei { .. })
    ));
    assert_eq!(q.schreibe(), MIT_NUTZE);
}

#[test]
fn formatieren_setzt_den_abschnitt_ans_ende_und_in_spalten() {
    let text = "layout\n  quantity a : 1,2\n  # Notiz\n  block Lang and breit:3 , -4\nend\n\nquantity a [1]\ncomponent B\n    layout\n    quantity x:1,1\n    end\n    quantity x [1]\nend\nblock Lang and breit: a = 2\n";
    let q = Quelltext::lies(text);
    let f = q.formatiert();
    assert_eq!(
        f.text,
        "quantity a  [1]\ncomponent B\n    quantity x  [1]\n    layout\n        quantity x: 1, 1\n    end\nend\nblock Lang and breit: a = 2\n\nlayout\n    quantity a:           1, 2\n    # Notiz\n    block Lang and breit: 3, -4\nend\n"
    );
    assert_eq!(Quelltext::lies(&f.text).formatiert().text, f.text);
    assert!(Quelltext::lies(&f.text).formatiert().ersetzungen.is_empty());
    let (a, b) = (lies_modell(text).unwrap(), lies_modell(&f.text).unwrap());
    assert_eq!(namen(&a), namen(&b));
}

#[test]
fn vorschlaege_im_abschnitt() {
    let text = kette_mit_bild();
    let v = Quelltext::lies(&text).verzeichnis();
    let keine = HashMap::<String, String>::new();
    let zeile = text
        .lines()
        .position(|z| z.trim() == "quantity d1:        -20, 300")
        .unwrap()
        + 1;
    // Am Zeilenanfang die Arten und `ende`.
    let anfang = v.vorschlaege(Textort { zeile, spalte: 9 }, &keine);
    assert_eq!(anfang.ort, Vorschlagsort::Zeilenanfang);
    let woerter: Vec<_> = anfang.liste.iter().map(|v| v.text.as_str()).collect();
    assert_eq!(
        woerter,
        [
            "quantity", "block", "part", "choice", "catalog", "sketch", "end"
        ]
    );
    // Hinter der Art die Elemente der Ebene ohne Eintrag (die eigene Zeile zählt nicht).
    let nach = v.vorschlaege(Textort { zeile, spalte: 18 }, &keine);
    assert_eq!(nach.ort, Vorschlagsort::Bildelemente);
    let woerter: Vec<_> = nach.liste.iter().map(|v| v.text.as_str()).collect();
    assert!(woerter.contains(&"d1") && woerter.contains(&"n") && !woerter.contains(&"T"));
    assert!(!woerter.contains(&"Umfangskraft") && !woerter.contains(&"n2"));
    let bloecke = v.vorschlaege(
        Textort {
            zeile: zeile - 1,
            spalte: 15,
        },
        &keine,
    );
    let woerter: Vec<_> = bloecke.liste.iter().map(|v| v.text.as_str()).collect();
    assert_eq!(woerter[0], "Zaehnezahlverhaeltnis");
    assert!(woerter.contains(&"Umfangskraft") && !woerter.contains(&"Drehzahl 1-2"));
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
        writeln!(text, "block R{i}a: y{i}*z{i} = 2*x{p}").unwrap();
        writeln!(text, "block R{i}b: z{i} = y{i} + x{i}").unwrap();
        writeln!(text, "block R{i}c: 2*x{i}*y{i} = z{i}").unwrap();
    }
    text
}

#[test]
fn zeit_mit_grossem_abschnitt() {
    let ringe = 33_334;
    let ohne = kette_als_text(ringe);
    let mut mit = ohne.clone();
    mit.push_str("layout\n");
    for i in 1..=ringe {
        writeln!(
            mit,
            "    block R{i}a: {i}, 0\n    block R{i}b: {i}, 40\n    block R{i}c: {i}, 80"
        )
        .unwrap();
    }
    mit.push_str("end\n");
    let miss = |text: &str| {
        (0..3)
            .map(|_| {
                let t = Instant::now();
                let m = lies_modell(text).unwrap();
                (t.elapsed(), m.lage().eintraege().len())
            })
            .min()
            .unwrap()
    };
    let (lesen_ohne, _) = miss(&ohne);
    let (lesen_mit, eintraege) = miss(&mit);
    assert_eq!(eintraege, 3 * ringe);
    let mut q = Quelltext::lies(&mit);
    let wunsch = [Lagewunsch {
        art: Bildart::Block,
        name: "R20000b",
        ort: ort(-1, -1),
    }];
    let t = Instant::now();
    q.setze_lage(None, &wunsch).unwrap();
    let setzen = t.elapsed();
    assert!(q.schreibe().contains("    block R20000b: -1, -1\n"));
    let neu = [Lagewunsch {
        art: Bildart::Groesse,
        name: "x7",
        ort: ort(3, 3),
    }];
    let mut q = Quelltext::lies(&ohne);
    let t = Instant::now();
    q.setze_lage(None, &neu).unwrap();
    let anlegen = t.elapsed();
    println!(
        "Lage, 100 000 Blöcke: Lesen ohne Abschnitt {lesen_ohne:?}, mit 100 000 Einträgen \
         {lesen_mit:?}; Lage eines Elements setzen {setzen:?}, Abschnitt anlegen {anlegen:?}"
    );
    if !cfg!(debug_assertions) {
        assert!(setzen < lesen_ohne, "{setzen:?} gegen {lesen_ohne:?}");
    }
}
