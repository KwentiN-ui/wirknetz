//! L3 Teil B: Unschärfe (Kasten) bleibt auf dem Ast des Arbeitspunkts.
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "Tests: Abbruch bei verletzter Annahme, Formelzeichen wie im Modell"
)]
use wirknetz_kern::{Belegung, Frage, Kastengroesse, Kastensuche, Struktur, lies_modell};

const RECHTECK: &str = "quantity x [m] 0.1..9.9\nquantity A [m^2] 0..\n\
block Flaeche: A = x*(10[m] - x)\n";

fn kasten(a: f64, start_x: Option<f64>, von: f64, bis: f64) -> (f64, f64) {
    let modell = lies_modell(RECHTECK).unwrap();
    let struktur = Struktur::neu(&modell);
    let (x, aa) = (
        modell.groesse_id("x").unwrap(),
        modell.groesse_id("A").unwrap(),
    );
    let frage = Frage::aus_namen(&modell, &["A"], &["x"])
        .unwrap()
        .mit_streuung([Kastengroesse::neu(aa, von, bis).unwrap()]);
    let frage = struktur.pruefe(&frage).unwrap();
    let mut b = Belegung::neu();
    b.setze(aa, a);
    if let Some(s) = start_x {
        b.setze(x, s);
    }
    let erg = Kastensuche::neu(
        &frage,
        &b,
        &[Kastengroesse::neu(aa, von, bis).unwrap()],
        1000,
    )
    .unwrap()
    .loese();
    let band = erg.groesse(x).unwrap().band().unwrap().clone();
    eprintln!("{band:?}");
    (band.kleinster().wert(), band.groesster().wert())
}

#[test]
fn sonde() {
    for (a, s) in [
        (16.0, Some(8.0)),
        (16.0, Some(2.0)),
        (16.0, None),
        (24.0, Some(8.0)),
        (24.0, Some(2.0)),
        (24.0, None),
    ] {
        let (lo, hi) = kasten(a, s, a * 0.75, a * 1.04f64.min(25.0 / a));
        eprintln!("A={a} start={s:?}: x {lo:.3}..{hi:.3}");
    }
}
