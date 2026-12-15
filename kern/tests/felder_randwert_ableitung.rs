//! Ein Randwert an einem abgeleiteten Verlauf (`v0 = v(0)` mit `v = der(x)`) zählt als
//! Bedingung: der Doppelintegrator hat dann genau zwei.

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{Antwort, Belegung, Frage, Ort, Struktur};

const TEXT: &str = r#"
quantity t_max  [s]                          "Ende von t"
domain   t      [s]      0..t_max            "Zeit"
quantity x(t)   [m]                          "Ort"
quantity v(t)   [m/s]              = der(x)  "Geschwindigkeit"
quantity a      [m/s^2]            = der(v)  "Beschleunigung"
quantity v0     [m/s]              = v(0)    "Randwert v(0)"
quantity x0     [m]                = x(0)    "Randwert x(0)"
point Punkt: t_max = 10[s], a = 1[m/s^2], v0 = 0[m/s], x0 = 0[m]
"#;

#[test]
fn doppelintegrator_loest_zu_halbe_t_quadrat() {
    let gelesen = Quelltext::lies(TEXT).modell();
    assert!(gelesen.fehler.is_empty(), "{:#?}", gelesen.fehler);
    let m = gelesen.modell.unwrap();
    let frage = Frage::aus_namen(&m, &["t_max", "a", "v0", "x0"], &["x"]).unwrap();
    let s = Struktur::neu(&m);
    let gf = s.pruefe(&frage).unwrap();
    let mut b = Belegung::neu();
    for (n, w) in [("t_max", 10.0), ("a", 1.0), ("v0", 0.0), ("x0", 0.0)] {
        b.setze(m.groesse_id(n).unwrap(), w);
    }
    let los = Ort::neu(&gf, &b).unwrap().loese().unwrap();
    let antwort = Antwort::aus(&los).unwrap();
    let [x] = antwort.verlaeufe() else {
        panic!("{}", antwort.verlaeufe().len());
    };
    assert!(x.x().len() > 2);
    for (t, w) in x.x().iter().zip(x.werte()) {
        assert!((w - t * t / 2.0).abs() < 1e-9, "x({t}) = {w}");
    }
    assert!((x.x().last().unwrap() - 10.0).abs() < 1e-12);
}

/// Fehlt der Randwert an `v`, ist die Meldung vollständig; ist stattdessen `a` unbekannt,
/// zählt der Randwert `v0` trotzdem als gegeben und `a` als eigene Unbekannte.
#[test]
fn meldung_zaehlt_randwert_an_der_ableitung() {
    let gelesen = Quelltext::lies(TEXT).modell();
    let m = gelesen.modell.unwrap();
    let frage = Frage::aus_namen(&m, &["t_max", "v0", "x0"], &["a"]).unwrap();
    let fehler = Struktur::neu(&m).pruefe(&frage).err().unwrap().to_string();
    assert!(
        fehler.contains("3 Bedingungen") && fehler.contains("gegeben sind 2 (v0, x0)"),
        "{fehler}"
    );
}
