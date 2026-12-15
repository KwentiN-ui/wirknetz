//! M17: Bausteine als Beschreibung, mit und ohne Verwendung, aus der gelesenen und einer
//! genutzten Datei; Zuordnung zwischen Beschreibung und aufgelöstem Modell.
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use std::collections::HashMap;

use wirknetz_kern::textstelle::{Datei, Element};
use wirknetz_kern::{
    Baustein, Bausteinebene, Ebene, Modell, Wissensform, lies_modell, lies_modell_alles,
    lies_modell_alles_mit, lies_modell_mit,
};

const KETTE: &str = include_str!("../../modelle/getriebe_kette.wn");
const KETTE_GETEILT: &str = include_str!("../../pruefung/modelle/kette_mit_nutze.wn");
const STUFE: &str = include_str!("../../pruefung/modelle/bibliothek/stufe.wn");

fn baustein<'m>(modell: &'m Modell, name: &str) -> &'m Baustein {
    modell.baustein(modell.baustein_id(name).unwrap()).unwrap()
}

/// Namen der Ports eines Blocks, wie das Netz sie nennt.
fn portnamen<E: Ebene>(netz: &Modell<E>, ports: &[wirknetz_kern::GroesseId<E>]) -> Vec<String> {
    ports
        .iter()
        .map(|g| netz.name(*g).unwrap().to_owned())
        .collect()
}

/// Der Text an einer Stelle der Datei.
fn stueck(text: &str, zeile: usize, spalte: usize, laenge: usize) -> String {
    text.lines()
        .nth(zeile - 1)
        .unwrap()
        .chars()
        .skip(spalte - 1)
        .take(laenge)
        .collect()
}

#[test]
fn abnahme_1_baustein_ohne_verwendung() {
    let text = "# Feder\n\
                component Feder\n\
                quantity F [N] 0.. \"Kraft\"\n\
                quantity s [m] 0..0.1\n\
                quantity c [N/m]\n\
                block Gesetz: F = c*s\n\
                block Richtung: balance F | s\n\
                end\n";
    let gelesen = lies_modell_alles(text);
    assert!(gelesen.fehler.is_empty());
    let modell = gelesen.modell.unwrap();
    assert_eq!((modell.groessen().len(), modell.bloecke().len()), (0, 0));
    assert_eq!(modell.bausteine().len(), 1);

    let feder = baustein(&modell, "Feder");
    assert_eq!(feder.name(), "Feder");
    assert!(feder.verwendungen().is_empty());
    assert!(feder.sichtbar());
    assert_eq!(feder.datei(), Datei::HAUPT);
    assert_eq!(
        (feder.stelle().zeilen.erste, feder.stelle().zeilen.letzte),
        (2, 8)
    );
    assert_eq!(
        modell.stelle(Element::Baustein("Feder")),
        Some(feder.stelle())
    );

    let netz = feder.beschreibung();
    let groessen: Vec<&str> = feder.groessen().map(|(_, g)| g.name()).collect();
    assert_eq!(groessen, ["F", "s", "c"]);
    let s = netz.groesse(netz.groesse_id("s").unwrap()).unwrap();
    assert_eq!(s.einheit(), "m");
    assert_eq!(s.bereich().and_then(|b| b.obere()), Some(0.1));
    assert_eq!(
        netz.groesse(netz.groesse_id("F").unwrap())
            .unwrap()
            .beschreibung(),
        Some("Kraft")
    );

    let bloecke: Vec<(&str, Wissensform)> = feder
        .bloecke()
        .map(|(_, b)| (b.name(), b.wissensform()))
        .collect();
    assert_eq!(
        bloecke,
        [
            ("Gesetz", Wissensform::Verlauf),
            ("Richtung", Wissensform::Richtung)
        ]
    );
    let gesetz = netz.block_id("Gesetz").unwrap();
    assert_eq!(
        portnamen(netz, &netz.block(gesetz).unwrap().ports()),
        ["F", "s", "c"]
    );
    // Stellen liegen im Baustein, für Größe und Block.
    let stelle = netz.stelle(Element::Block(gesetz)).unwrap();
    assert_eq!(
        stueck(
            text,
            stelle.name.zeile,
            stelle.name.spalte,
            stelle.name.laenge
        ),
        "Gesetz"
    );
    let c = netz
        .stelle(Element::Groesse(netz.groesse_id("c").unwrap()))
        .unwrap();
    assert_eq!((c.name.zeile, c.name.spalte), (5, 10));
    assert!(c.teile.is_empty());
}

#[test]
fn abnahme_2_kette_mit_zwei_verwendungen() {
    let modell = lies_modell(KETTE).unwrap();
    let stufe = baustein(&modell, "Stufe");
    let verwendungen: Vec<&str> = stufe
        .verwendungen()
        .iter()
        .map(|t| modell.teil(*t).unwrap().name())
        .collect();
    assert_eq!(verwendungen, ["s1", "s2"]);

    let groessen = stufe.groessen().count();
    let bloecke = stufe.bloecke().count();
    assert_eq!((groessen, bloecke), (35, 25));
    for &teil in stufe.verwendungen() {
        let knoten = modell.teil(teil).unwrap();
        assert_eq!(knoten.baustein_id(), stufe.id());
        // Eigene Größen des Teils und die übergebenen.
        assert_eq!(
            knoten.groessen().len() + knoten.gleichgesetzt().len(),
            groessen
        );
        assert_eq!(knoten.bloecke().len(), bloecke);
    }

    let netz = stufe.beschreibung();
    let sig_innen = netz.groesse_id("sigH1").unwrap();
    let block_innen = netz.block_id("Pressung Ritzel").unwrap();
    let alpha_innen = netz.groesse_id("alpha").unwrap();
    for (teil, pfad) in stufe.verwendungen().iter().zip(["s1", "s2"]) {
        let sig = modell.groesse_id(&format!("{pfad}.sigH1")).unwrap();
        assert_eq!(
            modell.groesse_in_beschreibung(sig),
            Some((stufe.id(), sig_innen))
        );
        assert_eq!(modell.groesse_im_teil(*teil, sig_innen), Some(sig));
        let block = modell.block_id(&format!("{pfad}.Pressung Ritzel")).unwrap();
        assert_eq!(
            modell.block_in_beschreibung(block),
            Some((stufe.id(), block_innen))
        );
        assert_eq!(modell.block_im_teil(*teil, block_innen), Some(block));
        // Eine übergebene Größe ist im Teil die Größe außen.
        assert_eq!(
            modell.groesse_im_teil(*teil, alpha_innen),
            modell.groesse_id("alpha")
        );
    }
    // Eine Größe direkt im Modell hat kein Element in einer Beschreibung.
    assert_eq!(
        modell.groesse_in_beschreibung(modell.groesse_id("alpha").unwrap()),
        None
    );
}

#[test]
fn abnahme_3_baustein_aus_genutzter_datei() {
    let bibliothek: HashMap<String, String> =
        [("bibliothek/stufe.wn".to_owned(), STUFE.to_owned())].into();
    let modell = lies_modell_mit(KETTE_GETEILT, &bibliothek).unwrap();
    let stufe = baustein(&modell, "Stufe");
    assert_eq!(stufe.verwendungen().len(), 2);
    assert!(stufe.sichtbar());
    assert_eq!(
        modell.dateien()[stufe.datei().nummer()],
        "bibliothek/stufe.wn"
    );
    let netz = stufe.beschreibung();
    let sig = netz
        .stelle(Element::Groesse(netz.groesse_id("sigH1").unwrap()))
        .unwrap();
    assert_eq!(sig.name.datei, stufe.datei());
    assert_eq!(
        stueck(STUFE, sig.name.zeile, sig.name.spalte, sig.name.laenge),
        "sigH1"
    );

    // Die Bibliothek allein: Beschreibung vorhanden, Modell ohne Elemente, kein Fehler.
    let allein = lies_modell_alles(STUFE);
    assert!(allein.fehler.is_empty());
    let modell = allein.modell.unwrap();
    assert_eq!((modell.groessen().len(), modell.bloecke().len()), (0, 0));
    let stufe = baustein(&modell, "Stufe");
    assert!(stufe.verwendungen().is_empty());
    assert_eq!(stufe.groessen().count(), 35);

    // Ein Baustein, den ein importierter braucht, ist dabei; die gelesene Datei sieht ihn
    // nicht, weil sie ihn nicht selbst importiert.
    let quelle: HashMap<String, String> = [
        (
            "a.wn".to_owned(),
            "import \"b.wn\": *\ncomponent A\npart b: B\nend\n".to_owned(),
        ),
        (
            "b.wn".to_owned(),
            "component B\nquantity x [m] 0..\nend\n".to_owned(),
        ),
    ]
    .into();
    let gelesen = lies_modell_alles_mit("import \"a.wn\": *\n", &quelle);
    assert!(gelesen.fehler.is_empty());
    let modell = gelesen.modell.unwrap();
    assert!(!baustein(&modell, "B").sichtbar());
    assert!(baustein(&modell, "A").sichtbar());
}

const GESCHACHTELT: &str = "component Innen\n\
                            port x [m]\n\
                            port y [m]\n\
                            block B: y = 2*x\n\
                            end\n\
                            component Aussen\n\
                            quantity a [m]\n\
                            quantity b [m]\n\
                            part i: Innen (x = a)\n\
                            block C: b = i.y + a\n\
                            end\n\
                            part p: Aussen\n\
                            part q: Aussen\n";

#[test]
fn abnahme_4_geschachtelt() {
    let modell = lies_modell(GESCHACHTELT).unwrap();
    let innen = baustein(&modell, "Innen");
    let aussen = baustein(&modell, "Aussen");

    // Das äußere nennt sein Teil als Verweis, nicht dessen Inneres.
    let teile: Vec<_> = aussen.teile().collect();
    assert_eq!(teile.len(), 1);
    let (teil_i, knoten) = teile[0];
    assert_eq!((knoten.name(), knoten.baustein_id()), ("i", innen.id()));
    let netz = aussen.beschreibung();
    let uebergeben: Vec<(&str, &str)> = knoten
        .gleichgesetzt()
        .map(|(n, g)| (n, netz.name(g).unwrap()))
        .collect();
    assert_eq!(uebergeben, [("x", "a")]);
    let eigene: Vec<&str> = aussen.groessen().map(|(_, g)| g.name()).collect();
    assert_eq!(eigene, ["a", "b"]);
    let bloecke: Vec<&str> = aussen.bloecke().map(|(_, b)| b.name()).collect();
    assert_eq!(bloecke, ["C"]);
    // Ein Port eines eigenen Blocks auf eine Größe des Teils nennt das Teil.
    let block_c = netz.block(netz.block_id("C").unwrap()).unwrap();
    let iy = netz.groesse_id("i.y").unwrap();
    assert!(block_c.ports().contains(&iy));
    assert_eq!(netz.herkunft(iy).unwrap().teil(), Some(teil_i));
    assert_eq!(netz.herkunft(iy).unwrap().name(), "y");
    assert_eq!(
        netz.schreibe(Element::Teil(teil_i)).unwrap(),
        "part i: Innen (x = a)"
    );

    // Verwendungen des inneren: die Teile im Baum.
    let pfade: Vec<String> = innen
        .verwendungen()
        .iter()
        .map(|t| {
            let knoten = modell.teil(*t).unwrap();
            knoten
                .pfad()
                .iter()
                .map(|s| modell.teil(*s).unwrap().name())
                .collect::<Vec<_>>()
                .join(".")
        })
        .collect();
    assert_eq!(pfade, ["p.i", "q.i"]);
    assert_eq!(innen.eingesetzt_in(), [(aussen.id(), teil_i)]);
    assert!(aussen.eingesetzt_in().is_empty());
    let teil_p = aussen.verwendungen()[0];
    let pi = innen.verwendungen()[0];
    assert_eq!(modell.teil_im_teil(teil_p, teil_i), Some(pi));
    assert_eq!(modell.teil_in_beschreibung(pi), Some((aussen.id(), teil_i)));
    assert_eq!(modell.teil_in_beschreibung(teil_p), None);

    // Zuordnung über zwei Ebenen: `p.i.y` gehört zu `y` in Innen.
    let piy = modell.groesse_id("p.i.y").unwrap();
    let innen_y = innen.beschreibung().groesse_id("y").unwrap();
    assert_eq!(
        modell.groesse_in_beschreibung(piy),
        Some((innen.id(), innen_y))
    );
    assert_eq!(modell.groesse_im_teil(pi, innen_y), Some(piy));
    // Dieselbe Größe von der Ebene des äußeren aus.
    assert_eq!(modell.groesse_im_teil(teil_p, iy), Some(piy));
    // Übergeben: `p.i.x` ist `p.a`.
    let innen_x = innen.beschreibung().groesse_id("x").unwrap();
    assert_eq!(
        modell.groesse_im_teil(pi, innen_x),
        modell.groesse_id("p.a")
    );
}

/// Ein Baustein mit allen Wissensformen, Fallblock, Stufentabelle, Kennlinie, Auswahl und
/// Katalog; derselbe Inhalt steht im Vergleich direkt im Modell.
const INHALT: &str = "quantity a [1] 0..\n\
                      quantity b [1] 0..\n\
                      quantity c [1]\n\
                      quantity F [N]\n\
                      quantity s [m]\n\
                      quantity fF [1]\n\
                      quantity q [1]\n\
                      \n\
                      \n\
                      variants Werkstoff\n\
                      \x20   S235\n\
                      \x20   S355\n\
                      variants Qualitaet: K [1], KHb [1]\n\
                      \x20 Q8:  90,  1.5\n\
                      \x20 Q10: 174, 1.7\n\
                      block Ahnung: depends a, b\n\
                      block Waage: balance a | b, c\n\
                      block Stark: scaling a * b^-0.5\n\
                      block Gl: a = b*c\n\
                      block Un: a <= 2*c\n\
                      cases S:\n\
                      \x20 if a < 1: b = 0\n\
                      \x20 if Werkstoff is S355: b = 1\n\
                      \x20 else: b = 10\n\
                      steps Lastfaktor: fF over q per Qualitaet\n\
                      \x20 per:      Q8,   Q10\n\
                      \x20 upto 100: 2.95, 3.22\n\
                      \x20 else:   1.59, 1.67\n\
                      curve Feder: F over s\n\
                      \x20 0:    0\n\
                      \x20 0.01: 120\n\
";

#[test]
fn abnahme_5_alle_formen_wie_im_modell() {
    let flach = lies_modell(INHALT).unwrap();
    let modell = lies_modell(&format!("component Alles\n{INHALT}end\n")).unwrap();
    let alles = baustein(&modell, "Alles");
    let netz = alles.beschreibung();

    assert_eq!(alles.groessen().count(), flach.groessen().len());
    for (id, g) in alles.groessen() {
        let im_modell = flach.groesse(flach.groesse_id(g.name()).unwrap()).unwrap();
        assert_eq!(g, im_modell);
        assert_eq!(
            netz.schreibe(Element::Groesse(id)),
            flach.schreibe(Element::Groesse(flach.groesse_id(g.name()).unwrap()))
        );
    }
    assert_eq!(alles.bloecke().count(), flach.bloecke().len());
    for (id, block) in alles.bloecke() {
        let fid = flach.block_id(block.name()).unwrap();
        let f = flach.block(fid).unwrap();
        assert_eq!(block.wissensform(), f.wissensform(), "{}", block.name());
        assert_eq!(
            portnamen(netz, &block.ports()),
            portnamen(&flach, &f.ports()),
            "{}",
            block.name()
        );
        assert_eq!(
            netz.schreibe(Element::Block(id)),
            flach.schreibe(Element::Block(fid)),
            "{}",
            block.name()
        );
    }
    let wahlen: Vec<&str> = alles.auswahlen().map(|(_, a)| a.name()).collect();
    assert_eq!(wahlen, ["Werkstoff", "Qualitaet"]);
    let kataloge: Vec<_> = alles.kataloge().collect();
    assert_eq!(kataloge.len(), 1);
    assert_eq!(
        netz.auswahl(kataloge[0].auswahl()).unwrap().zeilen(),
        ["Q8", "Q10"]
    );
    for (id, a) in alles.auswahlen() {
        let fid = flach.auswahl_id(a.name()).unwrap();
        assert_eq!(
            netz.schreibe(Element::Auswahl(id)),
            flach.schreibe(Element::Auswahl(fid))
        );
    }
}

#[test]
fn abnahme_6_fehlerhafter_und_fehlerfreier_baustein() {
    let text = "component Kaputt\n\
                quantity x [m]\n\
                block B: y = x\n\
                end\n\
                component Gut\n\
                quantity x [m]\n\
                end\n";
    let gelesen = lies_modell_alles(text);
    assert_eq!(gelesen.fehler.len(), 1);
    let fehler = &gelesen.fehler[0];
    assert_eq!((fehler.stelle.zeile, fehler.stelle.spalte), (3, 10));
    let modell = gelesen.modell.unwrap();
    let namen: Vec<&str> = modell.bausteine().iter().map(|(_, b)| b.name()).collect();
    assert_eq!(namen, ["Gut"]);
    assert_eq!(modell.baustein_id("Kaputt"), None);
}

#[test]
fn abnahme_8_schreiben_und_wieder_lesen() {
    let modell = lies_modell(KETTE).unwrap();
    let stufe = baustein(&modell, "Stufe");
    let netz = stufe.beschreibung();
    let mut zeilen = vec!["component Stufe".to_owned()];
    zeilen.extend(
        stufe
            .groessen()
            .map(|(id, _)| netz.schreibe(Element::Groesse(id)).unwrap()),
    );
    zeilen.extend(
        stufe
            .bloecke()
            .map(|(id, _)| netz.schreibe(Element::Block(id)).unwrap()),
    );
    zeilen.push("end".to_owned());
    let neu = lies_modell(&zeilen.join("\n")).unwrap();
    let wieder = baustein(&neu, "Stufe");
    let zurueck = wieder.beschreibung();

    assert_eq!(wieder.groessen().count(), 35);
    let paare = stufe.groessen().zip(wieder.groessen());
    for ((a, g), (b, h)) in paare {
        assert_eq!(g, h);
        assert_eq!(
            netz.schreibe(Element::Groesse(a)),
            zurueck.schreibe(Element::Groesse(b))
        );
    }
    assert_eq!(wieder.bloecke().count(), 25);
    let paare = stufe.bloecke().zip(wieder.bloecke());
    for ((a, x), (b, y)) in paare {
        assert_eq!(x.name(), y.name());
        assert_eq!(x.wissensform(), y.wissensform());
        assert_eq!(portnamen(netz, &x.ports()), portnamen(zurueck, &y.ports()));
        assert_eq!(
            netz.schreibe(Element::Block(a)),
            zurueck.schreibe(Element::Block(b))
        );
    }
}

/// Kennungen der Beschreibung sind ein eigener Typ (Abnahme 7: der `compile_fail`-Test an
/// [`wirknetz_kern::Ebene`]); ihre Kurzform zeigt die Ebene.
#[test]
fn abnahme_7_kennungen_tragen_ihre_ebene() {
    let modell = lies_modell(KETTE).unwrap();
    let netz = baustein(&modell, "Stufe").beschreibung();
    let innen: wirknetz_kern::GroesseId<Bausteinebene> = netz.groesse_id("sigH1").unwrap();
    assert!(format!("{innen:?}").starts_with("bG"));
    assert!(format!("{:?}", modell.groesse_id("s1.sigH1").unwrap()).starts_with('G'));
}
