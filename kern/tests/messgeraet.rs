//! Testmodell Seilkraft-Messgerät: Lesen und Plausibilität.
#![expect(clippy::many_single_char_names, reason = "Formelzeichen wie im Modell")]

use wirknetz_kern::{Inhalt, lies_modell};

const MESSGERAET: &str = include_str!("../../modelle/messgeraet.wn");

#[test]
fn liest_das_messgeraet() {
    let modell = lies_modell(MESSGERAET).unwrap();
    assert_eq!(modell.groessen().len(), 18);
    assert_eq!(modell.bloecke().len(), 11);
    assert_eq!(modell.punkte().len(), 1);
    assert!(
        modell
            .bloecke()
            .iter()
            .all(|(_, b)| matches!(b.inhalt(), Inhalt::Gleichung { .. }))
    );
    let bezug = modell.punkt("Bezug").unwrap();
    assert_eq!(bezug.werte().len(), 7);
    assert_eq!(bezug.wert(modell.groesse_id("E").unwrap()), Some(210e9));
    let ring = modell
        .block(modell.block_id("Auslenkung").unwrap())
        .unwrap();
    let namen: Vec<&str> = ring
        .ports()
        .into_iter()
        .map(|g| modell.name(g).unwrap())
        .collect();
    assert_eq!(namen, vec!["c", "d", "w"]);
}

#[test]
fn gleichungen_gelten_am_python_bezugspunkt() {
    // Werte der Referenzrechnung messgeraet_check.py (auf vier Stellen gerundet),
    // die übrigen aus den Formeln. Jede Gleichung muss auf 1e-3 relativ stimmen.
    let modell = lies_modell(MESSGERAET).unwrap();
    let (s, l, c, b, h, e, rho): (f64, f64, f64, f64, f64, f64, f64) =
        (50e3, 0.2, 0.01, 0.076, 0.0133, 210e9, 7850.0);
    let (p, w, d): (f64, f64, f64) = (9454.0, 5.036e-4, 9.496e-3);
    let ww = b * h * h / 6.0;
    let ii = b * h.powi(3) / 12.0;
    let k = 48.0 * e * ii / l.powi(3);
    let alpha = (2.0 * d / l).atan();
    let g = 4.0 * s / (l * k);
    let werte = [
        ("S", s),
        ("L", l),
        ("c", c),
        ("b", b),
        ("h", h),
        ("E", e),
        ("rho", rho),
        ("W", ww),
        ("I", ii),
        ("alpha", alpha),
        ("d", d),
        ("P", p),
        ("w", w),
        ("eps", 1.005e-3),
        ("k", k),
        ("g", g),
        ("N", g / (1.0 + g)),
        ("m", 1.587),
    ];
    let belegung = |id| {
        let name = modell.name(id)?;
        werte.iter().find(|(n, _)| *n == name).map(|(_, v)| *v)
    };
    for (_, block) in modell.bloecke().iter() {
        let Inhalt::Gleichung { links, rechts } = block.inhalt() else {
            panic!("nur Gleichungen erwartet");
        };
        let (lw, rw) = (
            links.wert(&belegung).unwrap(),
            rechts.wert(&belegung).unwrap(),
        );
        let abweichung = (lw - rw).abs() / lw.abs().max(rw.abs());
        assert!(abweichung < 1e-3, "{}: {lw} gegen {rw}", block.name());
    }
}
