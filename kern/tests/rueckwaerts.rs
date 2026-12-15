//! R1 Teil 2b: Eine Größe, die eine Formelspalte ist, darf in der Frage bekannt sein; die
//! gewählte Zeile wird dann rückwärts gelöst (gesucht: das Maß, dessen Fläche sie ist).
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use wirknetz_kern::{Ort, Struktur, lies_modell};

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
