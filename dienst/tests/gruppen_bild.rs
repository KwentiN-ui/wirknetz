//! Blöcke mit mehreren Zeilen im Bild der Ebene (G2 Teil A): ein Knoten je Gruppe mit seinen
//! Zeilen, die Kanten als Vereinigung der Kanten der Zeilen.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]
#![expect(
    clippy::many_single_char_names,
    reason = "kurze Namen für Lage, Knoten und Enden"
)]

use dienst::{Bestand, Quelle};
use protokoll::{
    DateiPfad, EbenenAnfrage, Ebenenbild, Ebenenelement, Ebeneninhalt, Ebenenlage, Ebenenwahl,
};

fn bild(text: &str, eingeklappt: &[&str]) -> Ebenenbild {
    let datei = DateiPfad::neu("m.wn").unwrap();
    Bestand::aus_dateien([(datei.clone(), Quelle::Text(text.to_owned()))])
        .ebene_ganz(&EbenenAnfrage {
            datei,
            ebene: Ebenenwahl::Oberste,
            fenster: None,
            frage: None,
            um: None,
            punkt: None,
            eingeklappt: eingeklappt.iter().map(|s| (*s).to_owned()).collect(),
        })
        .unwrap()
}

fn lage(b: &Ebenenbild) -> &Ebenenlage {
    match &b.inhalt {
        Ebeneninhalt::Lage(l) => l,
        anders => panic!("keine Lage: {anders:?}"),
    }
}

fn knoten<'a>(l: &'a Ebenenlage, name: &str) -> Option<(usize, &'a protokoll::BlockInfo)> {
    l.knoten
        .iter()
        .enumerate()
        .find_map(|(i, k)| match &k.element {
            Ebenenelement::Block(b) if b.name.name().als_str() == name => Some((i, b)),
            _ => None,
        })
}

const BALKEN: &str = include_str!("../../modelle/balken.wn");

#[test]
fn balken_ist_ein_knoten_mit_vier_zeilen() {
    let b = bild(BALKEN, &[]);
    let l = lage(&b);
    let (_, balken) = knoten(l, "Balken").unwrap();
    let namen: Vec<_> = balken.zeilen.iter().map(|z| z.name.as_deref()).collect();
    assert_eq!(
        namen,
        [
            Some("Biegelinie"),
            Some("Krümmung"),
            Some("Momentenverlauf"),
            Some("Gleichgewicht")
        ]
    );
    assert!(balken.zeilen[1].formel.contains("der(phi)"));
    let krummung: Vec<_> = balken.zeilen[1]
        .groessen
        .iter()
        .map(|g| g.name.als_str())
        .collect();
    assert!(krummung.contains(&"M") && krummung.contains(&"E") && krummung.contains(&"I"));
    // Kein Knoten je abgesenktem Block.
    assert!(
        l.knoten.iter().all(|k| match &k.element {
            Ebenenelement::Block(b) => !b.name.name().als_str().starts_with("Balken: "),
            _ => true,
        }),
        "abgesenkter Block als eigener Knoten"
    );
    // Ein einzeiliger Block: ein Knoten mit genau einer Zeile ohne Namen.
    let (_, w) = knoten(l, "Widerstandsmoment").unwrap();
    assert_eq!(w.zeilen.len(), 1);
    assert!(w.zeilen[0].name.is_none());
}

#[test]
fn kanten_nennen_die_zeilen_und_einklappen_macht_den_knoten_niedriger() {
    let offen = bild(BALKEN, &[]);
    let zu = bild(BALKEN, &["Balken"]);
    let (i, _) = knoten(lage(&offen), "Balken").unwrap();
    let (j, _) = knoten(lage(&zu), "Balken").unwrap();
    assert!(lage(&zu).knoten[j].kasten.hoehe < lage(&offen).knoten[i].kasten.hoehe);
    // Die Linie des Balkens zu `E` kommt nur aus der Zeile `Krümmung`.
    let l = lage(&offen);
    let e = l
        .knoten
        .iter()
        .position(|k| matches!(&k.element, Ebenenelement::Groesse(g) if g.name.als_str() == "E"))
        .unwrap();
    let kante = l
        .verbindungen
        .iter()
        .find(|v| {
            let (a, b) = (v.a.stelle(), v.b.stelle());
            (a == i && b == e) || (a == e && b == i)
        })
        .unwrap();
    assert_eq!(kante.zeilen, [1]);
}

#[test]
fn knotenbreite_waechst_mit_der_laengsten_zeile_bis_zur_grenze() {
    let kurz = "quantity a [1] 0..10\nquantity b [1] 0..10\nblock G:\n    a = 1\n    b = 2\n";
    let lang = "quantity a [1] 0..10\nquantity b [1] 0..10\nblock G:\n    a = 1\n    Biegung: b = a*a*a + a*a*a*a + a*a*a*a*a\n";
    let sehr = format!(
        "quantity a [1] 0..10\nquantity b [1] 0..10\nblock G:\n    a = 1\n    b = a{}\n",
        " + a".repeat(80)
    );
    let breite = |t: &str| {
        let b = bild(t, &[]);
        let (i, _) = knoten(lage(&b), "G").unwrap();
        lage(&b).knoten[i].kasten.breite
    };
    let (k, l, s) = (breite(kurz), breite(lang), breite(&sehr));
    assert!(l > k, "{l} <= {k}");
    assert!(s <= 320.0 + 1e-9, "{s}");
    // die längste Zeile (Name plus Formel) passt ungekürzt hinein
    let zeichen = "Biegung: b = a*a*a + a*a*a*a + a*a*a*a*a".chars().count();
    assert!(protokoll::zeichen_in(l) >= zeichen, "{l}");
}

#[test]
fn jede_zeile_nennt_ihre_zeile_in_der_datei_fuer_den_codesprung() {
    let b = bild(BALKEN, &[]);
    let (i, balken) = knoten(lage(&b), "Balken").unwrap();
    let kopf = lage(&b).knoten[i].zeilen.erste;
    let nummern: Vec<usize> = balken.zeilen.iter().map(|z| z.zeile).collect();
    assert!(
        nummern.iter().all(|n| *n > kopf),
        "{nummern:?} nach Kopf {kopf}"
    );
    assert!(nummern.windows(2).all(|w| w[0] < w[1]), "{nummern:?}");
    let text = BALKEN.lines().collect::<Vec<_>>();
    for (z, n) in balken.zeilen.iter().zip(&nummern) {
        let formel = z.formel.replace(' ', "");
        let in_datei = text[n - 1].replace(' ', "");
        assert!(
            in_datei.contains(&formel),
            "{in_datei} enthält nicht {formel}"
        );
    }
}
