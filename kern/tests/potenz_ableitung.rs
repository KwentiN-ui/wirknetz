//! Potenz mit einer Größe als Exponent (`x^n`) durch den Löser: Wert und Einfluss stimmen mit
//! `n * x^(n-1)` überein. Die Ableitung selbst an `x = 0` prüft ein Test in `ausdruck.rs`; als
//! gelöste Frage geht `x <= 0` nicht, weil die Ableitung nach dem bekannten Exponenten,
//! `x^n * ln(x)`, dort keinen Wert hat (unabhängig von der Potenzregel).
#![expect(
    clippy::many_single_char_names,
    reason = "Namen wie im Modell: x, n, y, m, f, s"
)]

use wirknetz_kern::{Ort, Struktur, lies_modell};

const MODELL: &str = "quantity x [1]\nquantity n [1] 0..\nquantity y [1]\n\
block Potenz: y = x^n\n\
question Q\n    known x = 3, n = 2\n    find y\nend\n";

#[test]
fn einfluss_von_x_hoch_n() {
    let m = lies_modell(MODELL).unwrap();
    let f = m.fragen().iter().find(|f| f.name() == "Q").unwrap();
    assert!(f.ist_stellbar(), "{:?}", f.hindernisse());
    let s = f.stellung().unwrap();
    let geprueft = Struktur::neu(&m).pruefe(s.frage()).unwrap();
    let los = Ort::neu(&geprueft, s.belegung())
        .and_then(Ort::loese)
        .unwrap();
    let (x, y) = (m.groesse_id("x").unwrap(), m.groesse_id("y").unwrap());
    assert_eq!(los.wert(y), Some(9.0));
    assert!(!los.einfluss_offen(), "{:?}", los.einfluss_grund());
    // dy/dx = n * x^(n-1) = 6; als Steigung d y / d x.
    let e = los.einfluss(y, x).unwrap();
    assert!((e.wert() - 6.0).abs() < 1e-9, "{e:?}");
    let n = m.groesse_id("n").unwrap();
    // dy/dn = x^n * ln x.
    let en = los.einfluss(y, n).unwrap();
    assert!(en.wert().is_finite(), "{en:?}");
}
