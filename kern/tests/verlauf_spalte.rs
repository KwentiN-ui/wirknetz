//! R5: Ein Verlauf als Spalte einer Variantentabelle (`variants Last: q(x) [N/m]`).
#![expect(clippy::many_single_char_names, reason = "Formelzeichen wie im Modell")]
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{Ort, Struktur, lies_modell};

const BALKEN: &str = include_str!("../../modelle/balken.wn");
const QUANTITY_Q: &str = "quantity q       [N/m]          -1e6..1e6 \"Streckenlast\"\n";
const FELD_Q: &str = "quantity q(x)    [N/m]   \"Streckenlast\"\n";
const TABELLE: &str = "\nvariants Last: q(x) [N/m] \"Streckenlast\"\n    konstant: 10e3\n    rampe: 10e3[N/m]*x/1[m]\n";
const FRAGE: &str = "\nquestion Z\n    known F = 0[N], a = 1[m], L = 2[m], E = 210[GPa], b = 50[mm], h = 100[mm]KNOWN\n    find f\nend\n";

/// Der Balken ohne die Skalar-Zeile von `q`; `q(x)` kommt aus `quantity` oder dem Kopf.
fn balken(mit_quantity: bool, extra: &str) -> String {
    let kopf = if mit_quantity { FELD_Q } else { "" };
    let t = BALKEN.replace(QUANTITY_Q, kopf);
    assert!(t.contains("der(V) = -q"));
    t + extra
}

fn frage(wahl: Option<&str>) -> String {
    FRAGE.replace(
        "KNOWN",
        &wahl.map_or(String::new(), |w| format!(", Last = {w}")),
    )
}

fn durchbiegung(text: &str) -> f64 {
    let m = lies_modell(text).unwrap();
    let f = m.fragen().iter().find(|f| f.name() == "Z").unwrap();
    assert!(f.ist_stellbar(), "{:?}", f.hindernisse());
    let s = f.stellung().unwrap();
    let g = Struktur::neu(&m).pruefe(s.frage()).unwrap();
    let l = Ort::neu(&g, s.belegung()).and_then(Ort::loese).unwrap();
    l.wert(m.groesse_id("f").unwrap()).unwrap()
}

fn fehler(text: &str) -> String {
    format!("{:?}", Quelltext::lies(text).modell().fehler)
}

#[test]
fn spalte_rechnet_wie_formelblock() {
    for (zeile, formel) in [("konstant", "10e3[N/m]"), ("rampe", "10e3[N/m]*x/1[m]")] {
        let mit = balken(false, TABELLE) + &frage(Some(zeile));
        let ohne = balken(true, &format!("\nblock Last: q = {formel}\n")) + &frage(None);
        let (a, b) = (durchbiegung(&mit), durchbiegung(&ohne));
        assert!(
            a > 0.0 && (a - b).abs() < 1e-9 * b.abs(),
            "{zeile}: {a} {b}"
        );
    }
}

#[test]
fn zeilen_unterscheiden_sich() {
    let k = durchbiegung(&(balken(false, TABELLE) + &frage(Some("konstant"))));
    let r = durchbiegung(&(balken(false, TABELLE) + &frage(Some("rampe"))));
    assert!((k - r).abs() > 1e-3 * k);
}

#[test]
fn kopf_ist_beim_formatieren_stabil() {
    let einmal = Quelltext::lies(&balken(false, TABELLE)).formatiert().text;
    let zweimal = Quelltext::lies(&einmal).formatiert().text;
    assert_eq!(einmal, zweimal);
    assert!(einmal.contains("variants Last: q(x) [N/m]"), "{einmal}");
}

#[test]
fn quantity_neben_dem_kopf_meldet_groesse_im_kopf() {
    let f = fehler(&balken(true, TABELLE));
    assert!(f.contains("GroesseImKopf"), "{f}");
}

#[test]
fn streuung_und_freie_zelle_sind_lesefehler() {
    for zelle in ["10e3±5", "10e3+-5", "-", "1..2", "from (1, 2)"] {
        let t = format!("\nvariants Last: q(x) [N/m]\n    konstant: 10e3\n    rampe: {zelle}\n");
        let f = fehler(&(balken(false, &t)));
        assert!(f.contains("ZelleBeiVerlauf"), "{zelle}: {f}");
    }
}

#[test]
fn bereich_ueber_die_tabelle_rechnet_jede_zeile() {
    let t = balken(false, TABELLE)
        + &frage(None)
            .replace("question Z", "question R")
            .replace("find f", "find f\n    range Last");
    let m = lies_modell(&t).unwrap();
    let f = m.fragen().iter().find(|f| f.name() == "R").unwrap();
    assert!(f.ist_stellbar(), "{:?}", f.hindernisse());
    let s = f.stellung().unwrap();
    let g = Struktur::neu(&m).pruefe(s.frage()).unwrap();
    let liste = s.varianten(&g).unwrap().unwrap().loese();
    assert_eq!(liste.varianten().len(), 2);
    let fg = m.groesse_id("f").unwrap();
    let w: Vec<f64> = liste
        .varianten()
        .iter()
        .map(|v| v.ergebnis().unwrap().wert(fg).unwrap())
        .collect();
    let einzeln = |z| durchbiegung(&(balken(false, TABELLE) + &frage(Some(z))));
    assert!((w[0] - einzeln("konstant")).abs() < 1e-9 * w[0].abs());
    assert!((w[1] - einzeln("rampe")).abs() < 1e-9 * w[1].abs());
    assert!((w[0] - w[1]).abs() > 1e-3 * w[0]);
}

/// Der Einfluss von `E` auf `f` für die gewählte Zeile.
fn einfluss_e(text: &str) -> (bool, f64) {
    let m = lies_modell(text).unwrap();
    let f = m.fragen().iter().find(|f| f.name() == "Z").unwrap();
    let s = f.stellung().unwrap();
    let g = Struktur::neu(&m).pruefe(s.frage()).unwrap();
    let l = Ort::neu(&g, s.belegung()).and_then(Ort::loese).unwrap();
    let (fg, e) = (m.groesse_id("f").unwrap(), m.groesse_id("E").unwrap());
    (l.einfluss_offen(), l.einfluss(fg, e).unwrap().wert())
}

#[test]
fn einfluss_fuer_die_gewaehlte_zeile() {
    let mit = einfluss_e(&(balken(false, TABELLE) + &frage(Some("rampe"))));
    let ohne = einfluss_e(&(balken(true, "\nblock Last: q = 10e3[N/m]*x/1[m]\n") + &frage(None)));
    assert!(!mit.0);
    assert!((mit.1 - ohne.1).abs() < 1e-9, "{mit:?} {ohne:?}");
}
