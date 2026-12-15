//! M24 Teil 2: Hinweise beim Bauen, Bilanz der Freiheiten, gekürzte Zahlen.
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use std::collections::BTreeMap;
use std::path::Path;

use wirknetz_kern::lesen::lies_modell;
use wirknetz_kern::modell::{Gleichungszahl, zahl_gekuerzt};
use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::textstelle::Datei;
use wirknetz_kern::{Hinweisursache, STD, Struktur, lies_zahl};

/// Alle `.wn`-Dateien eines Ordners mit Unterordnern, nach Pfad ab dem Ordner.
fn dateien(ordner: &Path) -> BTreeMap<String, String> {
    fn sammle(wurzel: &Path, ordner: &Path, aus: &mut BTreeMap<String, String>) {
        for eintrag in std::fs::read_dir(ordner).unwrap() {
            let pfad = eintrag.unwrap().path();
            if pfad.is_dir() {
                sammle(wurzel, &pfad, aus);
            } else if pfad.extension().is_some_and(|e| e == "wn") {
                let name = pfad.strip_prefix(wurzel).unwrap().to_str().unwrap();
                aus.insert(
                    name.replace('\\', "/"),
                    std::fs::read_to_string(&pfad).unwrap(),
                );
            }
        }
    }
    let mut aus = BTreeMap::new();
    sammle(ordner, ordner, &mut aus);
    aus
}

/// Je Modell die Zahl der Hinweise beim Bauen: (ohne Verwendung, in einem Block,
/// Baustein ohne Verwendung).
fn zaehle(ordner: &str) -> Vec<(String, [usize; 3])> {
    let ordner = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(ordner);
    let alle = dateien(&ordner);
    // Die Quelle wie in der App: die Standardbibliothek liegt unter ihren `@std/…`-Pfaden.
    let bibliothek = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bibliothek");
    let mut quelle = alle.clone();
    for (pfad, text) in dateien(&bibliothek) {
        quelle.insert(format!("{STD}{pfad}"), text);
    }
    alle.iter()
        .map(|(pfad, text)| {
            let gelesen = Quelltext::lies_in(pfad, text, &quelle).modell();
            assert!(gelesen.fehler.is_empty(), "{pfad}: {:?}", gelesen.fehler);
            let mut zahl = [0; 3];
            for hinweis in &gelesen.hinweise {
                match &hinweis.ursache {
                    Hinweisursache::GroesseOhneVerwendung { .. } => zahl[0] += 1,
                    Hinweisursache::GroesseInEinemBlock { .. } => zahl[1] += 1,
                    Hinweisursache::BausteinOhneVerwendung { .. } => zahl[2] += 1,
                    _ => {}
                }
            }
            (pfad.clone(), zahl)
        })
        .collect()
}

#[test]
fn gepflegte_modelle_werden_nicht_zugeschuettet() {
    for ordner in ["modelle", "pruefung/modelle"] {
        for (pfad, zahl) in zaehle(ordner) {
            println!(
                "{ordner}/{pfad}: ohne Verwendung {}, in einem Block {}, Baustein ohne Verwendung {}",
                zahl[0], zahl[1], zahl[2]
            );
            // Die lauten Hinweise treffen kein gepflegtes Modell, die leisen bleiben eine
            // Handvoll (jeder Eingang wie die Last zählt mit).
            assert_eq!((zahl[0], zahl[2]), (0, 0), "{pfad}");
            assert!(zahl[1] <= 12, "{pfad}: {}", zahl[1]);
        }
    }
}

/// Die Hinweise beim Bauen eines Texts als (Zeile, Ursache), ohne Fehler beim Lesen und
/// ohne fehlende Beschreibungen (die prüft [`beschreibung_fehlt_als_leiser_hinweis`]).
fn hinweise(text: &str, quelle: &BTreeMap<String, String>) -> Vec<(usize, Hinweisursache)> {
    alle_hinweise(text, quelle)
        .into_iter()
        .filter(|(_, u)| !matches!(u, Hinweisursache::BeschreibungFehlt { .. }))
        .collect()
}

fn alle_hinweise(text: &str, quelle: &BTreeMap<String, String>) -> Vec<(usize, Hinweisursache)> {
    let gelesen = Quelltext::lies_in("modell.wn", text, quelle).modell();
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    gelesen
        .hinweise
        .into_iter()
        .filter(|h| h.stelle.datei == Datei::HAUPT)
        .map(|h| (h.stelle.zeile, h.ursache))
        .collect()
}

fn ohne(groesse: &str, baustein: Option<&str>) -> Hinweisursache {
    Hinweisursache::GroesseOhneVerwendung {
        groesse: groesse.to_owned(),
        baustein: baustein.map(str::to_owned),
    }
}

fn einer(groesse: &str, block: &str, baustein: Option<&str>) -> Hinweisursache {
    Hinweisursache::GroesseInEinemBlock {
        groesse: groesse.to_owned(),
        block: block.to_owned(),
        baustein: baustein.map(str::to_owned),
    }
}

#[test]
fn groesse_ohne_verwendung_und_in_einem_block() {
    let text = "\
quantity F [N] 0..
quantity A [m^2] 0..
quantity sig [Pa] 0..
quantity sig_zul [Pa] 0..
quantity lose [1] 0..
quantity nur_punkt [1] 0..
quantity nur_nachweis [1] 0..
block Spannung: sig = F/A
block Nachweis: sig <= sig_zul
block Grenze: nur_nachweis <= 1
point P: nur_punkt = 1, F = 1[N]
question Q
    known lose = 1
    find sig
end
";
    assert_eq!(
        hinweise(text, &BTreeMap::new()),
        [
            // F und A stehen nur in der Formel, sig steht auch im Nachweis.
            (1, einer("F", "Spannung", None)),
            (2, einer("A", "Spannung", None)),
            (4, einer("sig_zul", "Nachweis", None)),
            // Punkt und Frage zählen nicht.
            (5, ohne("lose", None)),
            (6, ohne("nur_punkt", None)),
            // Ein Nachweis ist ein Block; allein gibt er den leisen Hinweis.
            (7, einer("nur_nachweis", "Grenze", None)),
        ]
    );
}

#[test]
fn bausteine_anschluesse_und_uebergaben() {
    let text = "\
component Feder
    port F [N] 0..
    port s [m] 0..
    port frei [1] 0..
    quantity c [N/m] 0..
    quantity innen [1] 0..
    block Gesetz: F = c*s
end
component Unbenutzt
    port x [1] 0..
    quantity y [1] 0..
    block B: y = 2*x
end
quantity Last [N] 0..
quantity weg [m] 0..
part f1: Feder (F = Last)
block Weg: weg = 2*f1.s
";
    assert_eq!(
        hinweise(text, &BTreeMap::new()),
        [
            // Ein Anschluss, den der Baustein innen nicht verwendet.
            (4, ohne("frei", Some("Feder"))),
            // c hat innen nur das Gesetz; F und s sind Anschlüsse und bekommen nichts.
            (5, einer("c", "Gesetz", Some("Feder"))),
            (6, ohne("innen", Some("Feder"))),
            (
                9,
                Hinweisursache::BausteinOhneVerwendung {
                    baustein: "Unbenutzt".to_owned()
                }
            ),
            (11, einer("y", "B", Some("Unbenutzt"))),
            // Last ist dem Teil übergeben: kein Hinweis. weg steht nur in einem Block.
            (15, einer("weg", "Weg", None)),
        ]
    );
}

#[test]
fn bibliothek_bekommt_keinen_hinweis_auf_unbenutzte_bausteine() {
    let bibliothek = "\
component Feder
    port F [N] 0..
    port s [m] 0..
    quantity c [N/m] 0..
    quantity vergessen [1] 0..
    block Gesetz: F = c*s
end
";
    // Die Datei trägt nur Bausteine: kein Hinweis auf den Baustein, wohl auf die Größe.
    assert_eq!(
        hinweise(bibliothek, &BTreeMap::new()),
        [
            (4, einer("c", "Gesetz", Some("Feder"))),
            (5, ohne("vergessen", Some("Feder")))
        ]
    );
    // Wer die Bibliothek nutzt, bekommt ihre Hinweise nicht.
    let quelle: BTreeMap<String, String> = [("federn.wn".to_owned(), bibliothek.to_owned())]
        .into_iter()
        .collect();
    let text = "import \"federn.wn\": *\nquantity Last [N] 0..\npart f1: Feder (F = Last)\n";
    assert_eq!(hinweise(text, &quelle), []);
}

#[test]
fn freiheiten_am_kran_zaehlen_wie_die_struktur() {
    let kran = include_str!("../../modelle/kran_katalog.wn");
    let m = lies_modell(kran).unwrap();
    let f = m.freiheiten();
    assert!(f.teile.is_empty());
    assert_eq!(f.groessen, m.groessen().len());
    assert_eq!(f.groessen, 38);
    // 25 Gleichungen nach Wissensform, dazu ein Nachweis.
    assert_eq!(
        f.gleichungen,
        Gleichungszahl {
            abhaengigkeit: 0,
            richtung: 13,
            staerke: 2,
            verlauf: 10,
        }
    );
    assert_eq!(f.nachweise, 1);
    assert_eq!(f.wahlen, 1);
    // So zählt die Struktur: jeder Block außer dem Nachweis mit seinen Größen.
    let struktur = Struktur::neu(&m);
    let gleichungen = m
        .bloecke()
        .iter()
        .filter(|(id, _)| !struktur.groessen_von(*id).is_empty())
        .count();
    assert_eq!(f.gleichungen_gesamt(), gleichungen);
    // 38 Größen, 25 Gleichungen: 13 Werte vorgeben, dazu die Zeile des Werkstoffs. Die
    // gespeicherte Frage Kosten gibt genau 13 Größen bekannt.
    assert_eq!(f.vorzugeben(), 13);
}

#[test]
fn freiheiten_mit_teilen_und_im_baustein() {
    let kette = include_str!("../../modelle/getriebe_kette.wn");
    let m = lies_modell(kette).unwrap();
    let f = m.freiheiten();
    let stufe = m.baustein_id("Stufe").unwrap();
    let innen = m.freiheiten_im_baustein(stufe).unwrap();
    assert!(innen.teile.is_empty());
    // Oben sechs eigene Größen, ein eigener Block (Drehzahl der Zwischenwelle), zwei Teile.
    assert_eq!((f.groessen, f.gleichungen.summe(), f.nachweise), (6, 1, 0));
    let [s1, s2] = f.teile.as_slice() else {
        panic!("{:?}", f.teile);
    };
    assert_eq!(m.teile().get(s1.teil).unwrap().name(), "s1");
    assert_eq!((s1.uebergeben, s2.uebergeben), (5, 6));
    // Jedes Teil bringt die Größen seines Bausteins ohne die übergebenen und alle seine
    // Gleichungen und Nachweise.
    assert_eq!(s1.groessen + s1.uebergeben, innen.groessen);
    assert_eq!(s2.groessen + s2.uebergeben, innen.groessen);
    assert_eq!(s1.gleichungen, innen.gleichungen);
    assert_eq!(s1.nachweise, innen.nachweise);
    assert_eq!(
        s1.anschluesse,
        m.baustein(stufe).unwrap().anschluesse().count()
    );
    assert_eq!(f.groessen_gesamt(), m.groessen().len());
    assert_eq!(
        f.gleichungen_gesamt() + f.nachweise + s1.nachweise + s2.nachweise,
        m.bloecke().len()
    );
    // Zwei Stufen brauchen zusammen so viele Werte wie zwei einzelne, weniger die fünf
    // geteilten Größen und die Drehzahl, die der Block oben festlegt.
    assert_eq!(f.vorzugeben(), 2 * innen.vorzugeben() - 6);
    assert_eq!(m.freiheiten_im_baustein(stufe), Some(innen));
}

#[test]
fn gerechnete_zahl_fuer_den_text() {
    let kurz = |x: f64, stellen| zahl_gekuerzt(x, stellen).unwrap();
    assert_eq!(kurz(1.249_999_999_999_996_6e8, 6), "1.25e8");
    assert_eq!(kurz(0.333_333_333_333_333_3, 4), "0.3333");
    assert_eq!(kurz(42_571.437_067_937_82, 6), "42571.4");
    // Die Hochzahl steht nur, wo sie mindestens drei Zeichen spart (wie `zahl`).
    assert_eq!(kurz(156_666_666.666_666_7, 4), "156700000");
    assert_eq!(kurz(1_566_666_666.666_666_7, 4), "1.567e9");
    assert_eq!(kurz(0.005_757_585_914_120_929, 3), "0.00576");
    assert_eq!(kurz(-1.000_000_000_000_000_2, 6), "-1");
    assert_eq!(kurz(1999.6, 4), "2000");
    assert_eq!(kurz(1e-9, 6), "1e-9");
    assert_eq!(kurz(0.0, 6), "0");
    assert_eq!(kurz(2.6, 0), "3");
    // Volle Genauigkeit lässt den Wert, wie er ist.
    assert_eq!(kurz(0.1 + 0.2, 17), "0.30000000000000004");
    // Der gekürzte Text liest sich als die gerundete Zahl.
    for x in [1.249_999_999_999_996_6e8, 3.0e-7, 123_456.789, -0.004_567] {
        let text = kurz(x, 6);
        let gelesen: f64 = text.parse().unwrap();
        assert!((gelesen - x).abs() <= x.abs() * 1e-5, "{text}");
        assert_eq!(lies_zahl(&text), Ok(gelesen));
    }
    assert_eq!(zahl_gekuerzt(f64::NAN, 6), None);
    assert_eq!(zahl_gekuerzt(f64::INFINITY, 6), None);
}

#[test]
fn beschreibung_fehlt_als_leiser_hinweis() {
    let text = "\
component Feder
    port F [N] 0.. \"Kraft\"
    port s [m] 0..
end
quantity a [m] 0.. \"Breite\"
quantity b [m] 0.. \"  \"
quantity v0 [m/s] 0.. = 2*a/1[s]
quantity Last [N] 0.. \"Last\"
part f1: Feder (F = Last, s = a)
";
    let fehlt = |groesse: &str, baustein: Option<&str>| Hinweisursache::BeschreibungFehlt {
        groesse: groesse.to_owned(),
        baustein: baustein.map(str::to_owned),
    };
    let liste: Vec<_> = alle_hinweise(text, &BTreeMap::new())
        .into_iter()
        .filter(|(_, u)| matches!(u, Hinweisursache::BeschreibungFehlt { .. }))
        .collect();
    // Anschlüsse und Größen gleich, leere Beschreibung zählt als fehlend; Größen der Teile
    // (f1.F) gehören dem Baustein.
    assert_eq!(
        liste,
        [
            (3, fehlt("s", Some("Feder"))),
            (6, fehlt("b", None)),
            (7, fehlt("v0", None)),
        ]
    );
    assert!(
        liste
            .iter()
            .all(|(_, u)| u.ist_leise() && u.ist_bauhinweis())
    );
}
