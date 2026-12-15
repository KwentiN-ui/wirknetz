//! R1 Teil 2b: Eine Größe, die eine Formelspalte ist, darf in der Frage bekannt sein; die
//! gewählte Zeile wird dann rückwärts gelöst (gesucht: das Maß, dessen Fläche sie ist).
#![expect(clippy::many_single_char_names, reason = "Namen wie im Modell")]

use wirknetz_kern::{Ort, Struktur, StrukturFehler, Variantengrund, lies_modell};

const FORMEN: &str = include_str!("../../modelle/kragarm_formen.wn");

#[test]
fn bekannte_flaeche_loest_den_durchmesser_rueckwaerts() {
    let text = format!(
        "{FORMEN}\nquestion Rueck\n    known F = 1[kN], L = 1.5[m], E = 210[GPa], A = 1256.6370614359173[mm^2]\n    known Form = Kreis\n    find  d\nend\n"
    );
    let m = lies_modell(&text).unwrap();
    let f = m.fragen().iter().find(|f| f.name() == "Rueck").unwrap();
    assert!(f.ist_stellbar(), "{:?}", f.hindernisse());
    let s = f.stellung().unwrap();
    let geprueft = Struktur::neu(&m).pruefe(s.frage()).unwrap();
    let l = Ort::neu(&geprueft, s.belegung())
        .and_then(Ort::loese)
        .unwrap();
    let d = l.wert(m.groesse_id("d").unwrap()).unwrap();
    assert!((d - 40.0).abs() < 1e-6, "{d}");
}

/// Eine Zeile mit Zahlzelle in der Spalte, deren Größe bekannt ist, ist überbestimmt.
#[test]
fn zahlzelle_unter_bekannter_spaltengroesse_ist_ueberbestimmt() {
    let text = "quantity d [mm] 0..\nquantity w [mm] 0..\nquantity K [1] 0..\n\
variants Form: A [mm^2] 0.., k [1] 0..\n    Kreis: pi/4*d^2, 1\n    Fest: 100, 2\n    Quadrat: w^2, 3\n\
block Kosten: K = k*2\n\
question Q\n    known A = 400[mm^2]\n    range Form\n    find d, K\nend\n";
    let m = lies_modell(text).unwrap();
    let f = m.fragen().iter().find(|f| f.name() == "Q").unwrap();
    assert!(f.ist_stellbar(), "{:?}", f.hindernisse());
    let s = f.stellung().unwrap();
    let geprueft = Struktur::neu(&m).pruefe(s.frage()).unwrap();
    let liste = s.varianten(&geprueft).unwrap().unwrap().loese();
    let v = liste.varianten();
    // Kreis löst rückwärts: d = 2·sqrt(400/π).
    let stand = v[0].ergebnis().unwrap();
    let d = m.groesse_id("d").unwrap();
    let wert = stand.werte().iter().find(|(g, _)| *g == d).unwrap().1;
    assert!(
        (wert - 2.0 * (400.0 / std::f64::consts::PI).sqrt()).abs() < 1e-6,
        "{wert}"
    );
    // Die Zahlzelle legt A schon fest: überbestimmt, mit Grund.
    let grund = v[1].ergebnis().unwrap_err();
    assert!(
        matches!(grund, Variantengrund::Ueberbestimmt { .. }),
        "{grund:?}"
    );
    assert!(grund.to_string().contains("überbestimmt"), "{grund}");
    // Die Formelzelle `w^2` mit unbekanntem w hat nur die andere Lücke.
    assert!(!matches!(
        v[2].ergebnis().unwrap_err(),
        Variantengrund::Ueberbestimmt { .. }
    ));
}

#[test]
fn bekannte_groesse_und_feste_zahlzelle_sind_ueberzaehlig() {
    let text = "quantity d [mm] 0..\nquantity w [mm] 0..\nquantity K [1] 0..\n\
variants Form: A [mm^2] 0.., k [1] 0..\n    Kreis: pi/4*d^2, 1\n    Fest: 100, 2\n    Quadrat: w^2, 3\n\
block Kosten: K = k*2\n\
question Q\n    known A = 400[mm^2], Form = Fest\n    find K\nend\n";
    let m = lies_modell(text).unwrap();
    let f = m.fragen().iter().find(|f| f.name() == "Q").unwrap();
    let s = f.stellung().unwrap();
    let fehler = Struktur::neu(&m).pruefe(s.frage()).err().unwrap();
    assert!(
        matches!(fehler, StrukturFehler::Ueberzaehlig { .. }),
        "{fehler:?}"
    );
}
