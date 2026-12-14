//! M28 Teil A: Gitteranpassung, Kennstellen als Knoten, Fälle und Kennlinien über `x`.
#![expect(
    clippy::many_single_char_names,
    reason = "Formelzeichen wie im Konzept"
)]
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{Antwort, Ausdruck, Belegung, Frage, Inhalt, Loesung, Modell, Ort, Struktur};

const BALKEN: &str = include_str!("../../modelle/balken.wn");

fn modell(text: &str) -> &'static Modell {
    let gelesen = Quelltext::lies(text).modell();
    assert!(gelesen.fehler.is_empty(), "{:#?}", gelesen.fehler);
    Box::leak(Box::new(gelesen.modell.unwrap()))
}

fn loese(
    m: &'static Modell,
    bekannt: &[(&str, f64)],
    gesucht: &[&str],
) -> Loesung<'static, 'static> {
    loese_mit(m, bekannt, gesucht, &[])
}

fn loese_mit(
    m: &'static Modell,
    bekannt: &[(&str, f64)],
    gesucht: &[&str],
    nachweise: &[&str],
) -> Loesung<'static, 'static> {
    let namen: Vec<&str> = bekannt.iter().map(|(n, _)| *n).collect();
    let frage = Frage::aus_namen(m, &namen, gesucht)
        .unwrap()
        .mit_nachweisen_aus_namen(m, nachweise)
        .unwrap();
    let s: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(m)));
    let gf = Box::leak(Box::new(s.pruefe(&frage).unwrap()));
    let mut b = Belegung::neu();
    for (n, w) in bekannt {
        b.setze(m.groesse_id(n).unwrap(), *w);
    }
    Ort::neu(gf, &b).unwrap().loese().unwrap()
}

fn wert(los: &Loesung<'_, '_>, m: &Modell, name: &str) -> f64 {
    los.wert(m.groesse_id(name).unwrap()).unwrap()
}

/// Nur Streckenlast: größte Durchbiegung und ihr Ort exakt (Kennstelle als Knoten).
#[test]
fn streckenlast_groesste_durchbiegung_und_ort() {
    let text = format!(
        "{BALKEN}\nquantity xf [m] 0.. \"Ort der größten Durchbiegung\"\nblock Ort: xf = argmax(abs(w))\n"
    );
    let m = modell(&text);
    let (q, l, e, b, h) = (10e3, 2.0, 210e9, 0.05, 0.1);
    let los = loese(
        m,
        &[
            ("q", q),
            ("F", 0.0),
            ("a", 1.0),
            ("L", l),
            ("E", e),
            ("b", b),
            ("h", h),
        ],
        &["f", "xf"],
    );
    let i = b * h * h * h / 12.0;
    let s33 = 33.0_f64.sqrt();
    let f_soll = q * l.powi(4) / (e * i) * (39.0 + 55.0 * s33) / 65536.0;
    let x_soll = (15.0 - s33) / 16.0 * l;
    let f = wert(&los, m, "f");
    let xf = wert(&los, m, "xf");
    assert!((f / f_soll - 1.0).abs() < 1e-8, "f = {f}, soll {f_soll}");
    assert!((xf / x_soll - 1.0).abs() < 1e-8, "xf = {xf}, soll {x_soll}");
}

/// Nachweis über einem Verlauf: die ungünstigste Stelle ist ein Knoten und genau; die
/// Kennstelle eines `max` liefert Ort und Wert (Schnittstelle für die Oberfläche).
#[test]
fn ungunstige_stelle_und_kennort_genau() {
    let text = format!(
        "{BALKEN}\nquantity w_zul [m] 0.. \"zulässige Durchbiegung\"\nblock Nachweis frei: abs(w) <= w_zul\n"
    );
    let m = modell(&text);
    let (q, l, e, b, h) = (10e3, 2.0_f64, 210e9, 0.05, 0.1);
    let bekannt = [
        ("q", q),
        ("F", 0.0),
        ("a", 1.0),
        ("L", l),
        ("E", e),
        ("b", b),
        ("h", h),
        ("w_zul", 0.01),
    ];
    let i = b * h * h * h / 12.0;
    let s33 = 33.0_f64.sqrt();
    let f_soll = q * l.powi(4) / (e * i) * (39.0 + 55.0 * s33) / 65536.0;
    let x_soll = (15.0 - s33) / 16.0 * l;
    // Nur der Nachweis legt die Kennstelle an.
    let los = loese_mit(m, &bekannt, &["w"], &["Nachweis frei"]);
    let antwort = Antwort::aus(&los).unwrap();
    let n = antwort
        .nachweis(m.block_id("Nachweis frei").unwrap())
        .unwrap();
    let stelle = n.stelle().unwrap();
    assert!(
        (stelle / x_soll - 1.0).abs() < 1e-8,
        "Stelle {stelle}, soll {x_soll}"
    );
    let Ok(wirknetz_kern::Bewertung::Auslastung(r)) = n.bewertung() else {
        panic!("{:?}", n.bewertung());
    };
    assert!((r.links() / f_soll - 1.0).abs() < 1e-8, "{}", r.links());
    // Kennort des `max(abs(w))` aus dem Block "Größte Durchbiegung".
    let los = loese(m, &bekannt, &["f"]);
    let block = m.block(m.block_id("Größte Durchbiegung").unwrap()).unwrap();
    let Inhalt::Gleichung { rechts, .. } = block.inhalt() else {
        panic!("Gleichung erwartet");
    };
    let Ausdruck::Feld(k) = rechts else {
        panic!("Feldknoten erwartet: {rechts:?}");
    };
    let ort = los.kennort(k).unwrap();
    assert!((ort.ort() / x_soll - 1.0).abs() < 1e-8, "Ort {}", ort.ort());
    assert!(
        (ort.wert_si() / f_soll - 1.0).abs() < 1e-8,
        "Wert {}",
        ort.wert_si()
    );
}

const EINFELD: &str = "domain x [m] 0..L \"Ort\"
quantity L [m] 0.. \"Länge\"
quantity q [N/m] 0.. \"Streckenlast\"
quantity EI [N*m^2] 0.. \"Biegesteifigkeit\"
quantity xm [m] 0.. \"Ort der größten Durchbiegung\"
quantity R [N] 0.. \"Lagerkraft rechts\"
quantity Ma [N*m] 0.. \"Moment an der Lastgrenze\"
quantity w(x) [m] \"Durchbiegung\"
quantity phi(x) [1] \"Neigung\"
quantity M(x) [N*m] \"Biegemoment\"
quantity V(x) [N] \"Querkraft\"
quantity qx(x) [N/m] \"Last\"
block Biegelinie: der(w) = phi
block Krümmung: der(phi) = M/EI
block Momentenverlauf: der(M) = V
block Gleichgewicht: der(V) = -qx
block Lager links: w(0) = 0
block Gelenk links: M(0) = 0
block Lager rechts: w(L) = 0
block Gelenk rechts: M(L) = 0
block Ort: xm = argmax(abs(w))
block Lagerkraft: R = -V(L)
";

/// Einfeldträger mit Streckenlast: Ort der größten Durchbiegung in der Mitte.
#[test]
fn einfeldtraeger_maximum_in_der_mitte() {
    let text = format!("{EINFELD}block Last: qx = q\n");
    let m = modell(&text);
    let l = 3.0;
    let los = loese(m, &[("L", l), ("q", 5e3), ("EI", 2e6)], &["xm"]);
    let xm = wert(&los, m, "xm");
    assert!((xm / (l / 2.0) - 1.0).abs() < 1e-9, "xm = {xm}");
}

/// Abschnittsweise Last per `cases` über `x`: Streckenlast nur bis `a`.
#[test]
fn abschnittsweise_last_mit_faellen() {
    let text = format!(
        "{EINFELD}quantity a [m] 0.. \"Lastende\"\nblock Moment an a: Ma = M(a)\ncases Last:\n  if x < a: qx = q\n  else: qx = 0[N/m]\n"
    );
    let m = modell(&text);
    let (l, q, a) = (3.0, 5e3, 1.1);
    let los = loese(
        m,
        &[("L", l), ("q", q), ("EI", 2e6), ("a", a)],
        &["R", "Ma"],
    );
    let r_soll = q * a * a / (2.0 * l);
    let ma_soll = (q * a - r_soll) * a - q * a * a / 2.0;
    let r = wert(&los, m, "R");
    let ma = wert(&los, m, "Ma");
    assert!((r / r_soll - 1.0).abs() < 1e-10, "R = {r}, soll {r_soll}");
    assert!(
        (ma / ma_soll - 1.0).abs() < 1e-10,
        "Ma = {ma}, soll {ma_soll}"
    );
}

/// Dreieckslast aus einer Kennlinie über `x`: Stützstellen sind Knoten.
#[test]
fn dreieckslast_aus_kennlinie() {
    let text = format!("{EINFELD}curve Last: qx over x\n  0: 0\n  1.5: 4000\n  3: 0\n");
    let m = modell(&text);
    let los = loese(m, &[("L", 3.0), ("EI", 2e6)], &["R", "xm"]);
    // Gesamtlast 4000 * 3 / 2, symmetrisch.
    let r = wert(&los, m, "R");
    assert!((r / 3000.0 - 1.0).abs() < 1e-10, "R = {r}");
    let xm = wert(&los, m, "xm");
    assert!((xm / 1.5 - 1.0).abs() < 1e-9, "xm = {xm}");
}
