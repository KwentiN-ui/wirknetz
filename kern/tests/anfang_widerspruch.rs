//! Bedingungen an einer Stelle, die über die Gleichungen dieselben Werte doppelt festlegen
//! und andere offen lassen, werden gemeldet statt still gerechnet (Einmassenschwinger mit
//! `x(0)` und `der(x, 2)(0)` statt `der(x)(0)`).
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{
    Belegung, DoppelteBedingungen, Frage, Loesung, Modell, Ort, Randstelle, RechenFehler, Struktur,
    Verlaufsgrund,
};
use wirknetz_sprache::Sprache;

fn modell(text: &str) -> &'static Modell {
    let gelesen = Quelltext::lies(text).modell();
    assert!(gelesen.fehler.is_empty(), "{:#?}", gelesen.fehler);
    Box::leak(Box::new(gelesen.modell.unwrap()))
}

fn loese(
    m: &'static Modell,
    bekannt: &[(&str, f64)],
    gesucht: &[&str],
) -> Result<Loesung<'static, 'static>, RechenFehler> {
    let namen: Vec<&str> = bekannt.iter().map(|(n, _)| *n).collect();
    let frage = Frage::aus_namen(m, &namen, gesucht).unwrap();
    let s: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(m)));
    let gf = Box::leak(Box::new(s.pruefe(&frage).unwrap()));
    let mut b = Belegung::neu();
    for (n, w) in bekannt {
        b.setze(m.groesse_id(n).unwrap(), *w);
    }
    Ort::neu(gf, &b).unwrap().loese()
}

/// Quentins Modell, wie es in der App stand.
const SCHWINGER: &str = "domain   t       [s]      0..t_max                      \"zeit\"
quantity x(t)    [m]                                    \"position_masse\"
quantity t_max   [s]                                    \"Simulationszeit\"
quantity c       [N/m]                                  \"Federsteifigkeit\"
quantity x0      [m]                = x(0)              \"Startpos\"
quantity v0      [m/s]    -100..100 = der(x)(0)         \"Startgeschwindigkeit\"
quantity ddx(t)  [m/s^2]            = der(x, 2)         \"Beschleunigung\"
quantity ddx0    [m/s^2]            = ddx(0)            \"Startbeschleunigung\"
quantity m       [kg]                                   \"masse\"
quantity x_max   [m]                = max(x)            \"Größter Ausschlag X\"

block Kräftegleichgewicht: c*x = -m*ddx
";

const WERTE: [(&str, f64); 3] = [("t_max", 10.0), ("c", 1.0), ("m", 1.0)];

fn mit(weitere: &[(&'static str, f64)]) -> Vec<(&'static str, f64)> {
    WERTE.iter().chain(weitere).copied().collect()
}

#[test]
fn lage_und_beschleunigung_am_anfang_werden_gemeldet() {
    let m = modell(SCHWINGER);
    let fehler = loese(m, &mit(&[("x0", 1.0), ("ddx0", 0.0)]), &["x_max"])
        .expect_err("darf keine Zahl liefern");
    let RechenFehler::Verlauf(Verlaufsgrund::BedingungenDoppelt(d)) = &fehler else {
        panic!("falscher Fehler: {fehler:?}");
    };
    let DoppelteBedingungen {
        lauf,
        stelle,
        bedingungen,
        ueber,
        abgeleitet,
        offen,
    } = &**d;
    assert_eq!(lauf, "t");
    assert_eq!(*stelle, Randstelle::Anfang);
    assert_eq!(bedingungen, &["x0", "ddx0"]);
    assert_eq!(ueber, &["Kräftegleichgewicht"]);
    assert_eq!(abgeleitet, &["ddx(0)"]);
    assert_eq!(offen, &["der(x)(0)"]);
    let de = wirknetz_sprache::mit(Sprache::De, || fehler.to_string());
    assert_eq!(
        de,
        "am Anfang von t legen „x0“ und „ddx0“ dieselben Werte doppelt fest: ddx(0) folgt \
         über „Kräftegleichgewicht“ schon aus den übrigen Werten, dafür legt nichts \
         der(x)(0) fest. Gib der(x)(0) vor statt ddx(0)"
    );
    let en = wirknetz_sprache::mit(Sprache::En, || fehler.to_string());
    assert!(en.contains("Give der(x)(0) instead of ddx(0)"), "{en}");
}

/// Gegenprobe: Lage und Geschwindigkeit am Anfang, `x_max = x0`.
#[test]
fn lage_und_geschwindigkeit_rechnen() {
    let m = modell(SCHWINGER);
    let los = loese(m, &mit(&[("x0", 1.0), ("v0", 0.0)]), &["x_max"]).unwrap();
    let x_max = los.wert(m.groesse_id("x_max").unwrap()).unwrap();
    assert!((x_max - 1.0).abs() < 1e-7, "x_max = {x_max}");
}

/// Gegenprobe: Geschwindigkeit und Beschleunigung legen über die Gleichung die Lage fest
/// (`x0 = -m ddx0 / c`); das ist kein Widerspruch.
#[test]
fn geschwindigkeit_und_beschleunigung_rechnen() {
    let m = modell(SCHWINGER);
    let los = loese(m, &mit(&[("v0", 0.0), ("ddx0", 2.0)]), &["x_max"]).unwrap();
    let x_max = los.wert(m.groesse_id("x_max").unwrap()).unwrap();
    // x = -2 cos t: größter Wert bei t = π: 2.
    assert!((x_max - 2.0).abs() < 1e-7, "x_max = {x_max}");
}

/// Randwertproblem: Eine Bedingung auf eine Ableitung, die der Feldblock schon festlegt
/// (`der(V)(0)` aus `der(V) = -q`), wird gemeldet, auch wenn an der Stelle nicht alle
/// Zustände Bedingungen haben.
const BALKEN: &str = "domain x [m] 0..L \"Ort\"
quantity L [m] \"Länge\"
quantity q [N/m] 0..1e6 \"Streckenlast\"
quantity EI [N*m^2] \"Biegesteifigkeit\"
quantity f [m] \"größte Durchbiegung\"
quantity w(x) [m] \"Durchbiegung\"
quantity phi(x) [1] \"Neigung\"
quantity M(x) [N*m] \"Moment\"
quantity V(x) [N] \"Querkraft\"
block Biegelinie: der(w) = phi
block Krümmung: der(phi) = M/EI
block Momentenverlauf: der(M) = V
block Gleichgewicht: der(V) = -q
block Lage links: w(0) = 0[m]
block Lastfrei links: der(V)(0) = 0[N/m]
block Lage rechts: w(L) = 0[m]
block Gelenk rechts: M(L) = 0[N*m]
block Größte Durchbiegung: f = max(abs(w))
";

#[test]
fn randwert_mit_abgeleiteter_bedingung_wird_gemeldet() {
    let m = modell(BALKEN);
    let fehler = loese(m, &[("L", 2.0), ("q", 1e3), ("EI", 1e5)], &["f"])
        .expect_err("darf keine Zahl liefern");
    let RechenFehler::Verlauf(Verlaufsgrund::BedingungenDoppelt(d)) = &fehler else {
        panic!("falscher Fehler: {fehler:?}");
    };
    let DoppelteBedingungen {
        bedingungen,
        ueber,
        abgeleitet,
        offen,
        ..
    } = &**d;
    assert_eq!(bedingungen, &["Lastfrei links"]);
    assert_eq!(ueber, &["Gleichgewicht"]);
    assert_eq!(abgeleitet, &["der(V)(0)"]);
    assert!(offen.is_empty());
    let de = wirknetz_sprache::mit(Sprache::De, || fehler.to_string());
    assert!(
        de.ends_with("Gib statt der(V)(0) einen Wert vor, der nicht daraus folgt"),
        "{de}"
    );
}
