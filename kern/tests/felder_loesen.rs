//! M27 Teil 2: Verläufe auf festem Gitter lösen (Abnahme aus dem Auftrag).
#![expect(
    clippy::many_single_char_names,
    reason = "Formelzeichen wie im Konzept"
)]
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{Antwort, Belegung, Bewertung, Frage, Loesung, Modell, Ort, Struktur};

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

/// Balken mit Lagerkraft und Einspannmoment als Größen.
fn balken_mit_kraeften() -> String {
    format!(
        "{BALKEN}\nquantity R [N] -1e9..1e9 \"Lagerkraft rechts\"\nquantity M0 [N*m] -1e9..1e9 \"Einspannmoment\"\nblock Lagerkraft: R = -V(L)\nblock Moment links: M0 = M(0)\n"
    )
}

#[test]
fn streckenlast_gibt_drei_achtel() {
    let m = modell(&balken_mit_kraeften());
    let (q, l) = (10e3, 2.0);
    let los = loese(
        m,
        &[
            ("q", q),
            ("F", 0.0),
            ("a", 1.0),
            ("L", l),
            ("E", 210e9),
            ("b", 0.05),
            ("h", 0.1),
        ],
        &["R", "M0", "f"],
    );
    let r = los.wert(m.groesse_id("R").unwrap()).unwrap();
    let soll = 3.0 * q * l / 8.0;
    assert!((r / soll - 1.0).abs() < 1e-12, "R = {r}, soll {soll}");
    let m0 = los.wert(m.groesse_id("M0").unwrap()).unwrap();
    assert!((m0 / (-q * l * l / 8.0) - 1.0).abs() < 1e-12, "M0 = {m0}");
    let f = los.wert(m.groesse_id("f").unwrap()).unwrap();
    let i = 0.05 * 0.1_f64.powi(3) / 12.0;
    let exakt = q * l.powi(4) / (210e9 * i) * (39.0 + 55.0 * 33.0_f64.sqrt()) / 65536.0;
    eprintln!("f = {f}, exakt {exakt}, rel {}", f / exakt - 1.0);
    assert!((f / exakt - 1.0).abs() < 1e-6);
}

#[test]
fn einzellast_gibt_lagerkraft_und_einspannmoment() {
    let m = modell(&balken_mit_kraeften());
    let los = loese(
        m,
        &[
            ("q", 0.0),
            ("F", 20e3),
            ("a", 1.2),
            ("L", 2.0),
            ("E", 210e9),
            ("b", 0.05),
            ("h", 0.1),
        ],
        &["R", "M0"],
    );
    let r = los.wert(m.groesse_id("R").unwrap()).unwrap();
    let m0 = los.wert(m.groesse_id("M0").unwrap()).unwrap();
    assert!((r / 8640.0 - 1.0).abs() < 1e-10, "R = {r}");
    assert!((m0 / -6720.0 - 1.0).abs() < 1e-10, "M0 = {m0}");
}

#[test]
fn umkehrfrage_hoehe_fuer_l_durch_500() {
    let m = modell(BALKEN);
    let los = loese(
        m,
        &[
            ("q", 10e3),
            ("F", 0.0),
            ("a", 1.0),
            ("L", 2.0),
            ("E", 210e9),
            ("b", 0.05),
            ("f", 0.004),
        ],
        &["h"],
    );
    let h = los.wert(m.groesse_id("h").unwrap()).unwrap();
    eprintln!("h = {h}");
    assert!((h - 0.06279).abs() < 1e-4, "h = {h}");
}

const KNICK: &str = "domain x [m] 0..L \"Ort\"
quantity L [m] 0.. \"Länge\"
quantity E [Pa] 0.. \"E-Modul\"
quantity I [m^4] 0.. \"Flächenmoment\"
quantity F [N] 1e3..1e6 \"Druckkraft\"
quantity w(x) [m] \"Auslenkung\"
quantity phi(x) [1] \"Neigung\"
block Neigung: der(w) = phi
block Knickgleichung: der(phi) = -F/(E*I)*w
block Lager links: w(0) = 0
block Lager rechts: w(L) = 0
block Normierung: phi(0) = 1e-3
";

#[test]
fn knicklast_nach_euler() {
    let m = modell(KNICK);
    let (e, i, l) = (210e9, 8.33e-8, 2.0);
    let los = loese(m, &[("L", l), ("E", e), ("I", i)], &["F"]);
    let f = los.wert(m.groesse_id("F").unwrap()).unwrap();
    let euler = std::f64::consts::PI.powi(2) * e * i / (l * l);
    eprintln!("F = {f}, Euler {euler}, rel {}", f / euler - 1.0);
    assert!((f / euler - 1.0).abs() < 1e-8);
}

/// `find w` liefert eine Kurve, ein Nachweis für alle Stellen die ungünstigste Stelle.
#[test]
fn antwort_mit_verlauf_und_nachweisen() {
    let m = modell(BALKEN);
    let (q, l) = (10e3, 2.0);
    let los = loese_mit(
        m,
        &[
            ("q", q),
            ("F", 0.0),
            ("a", 1.0),
            ("L", l),
            ("E", 210e9),
            ("b", 0.05),
            ("h", 0.1),
            ("sig_zul", 160e6),
        ],
        &["f", "w", "M"],
        &["Nachweise: Durchbiegung", "Nachweise: Spannung"],
    );
    let antwort = Antwort::aus(&los).unwrap();
    assert!(!antwort.einfluss_offen(), "{:?}", los.einfluss_grund());
    assert_eq!(antwort.ergebnisse().len(), 1);
    let [w, mm] = antwort.verlaeufe() else {
        panic!("{:?}", antwort.verlaeufe().len());
    };
    assert_eq!(w.feld(), m.groesse_id("w").unwrap());
    assert_eq!(w.x().first(), Some(&0.0));
    assert!((w.x().last().unwrap() - l).abs() < 1e-12);
    assert!(w.werte().first().unwrap().abs() < 1e-15);
    // Moment an der Einspannung -qL²/8.
    assert!((mm.werte().first().unwrap() / (-q * l * l / 8.0) - 1.0).abs() < 1e-12);
    let spannung = antwort
        .nachweis(m.block_id("Nachweise: Spannung").unwrap())
        .unwrap();
    let Ok(Bewertung::Auslastung(r)) = spannung.bewertung() else {
        panic!("{:?}", spannung.bewertung());
    };
    // Größtes Moment an der Einspannung: qL²/8 / W.
    let w_mod = 0.05 * 0.1 * 0.1 / 6.0;
    assert!(
        (r.links() / (q * l * l / 8.0 / w_mod) - 1.0).abs() < 1e-10,
        "{}",
        r.links()
    );
    assert!(spannung.stelle().unwrap().abs() < 1e-12);
    let durchbiegung = antwort
        .nachweis(m.block_id("Nachweise: Durchbiegung").unwrap())
        .unwrap();
    assert!(durchbiegung.bewertung().is_ok());
}

const HOCHLAUF: &str = "domain t [s] 0..t_end \"Zeit\"
quantity t_end [s] 0.. \"betrachtete Dauer\"
quantity J [kg*m^2] 0.. \"Trägheitsmoment\"
quantity T_k [N*m] 0.. \"Kippmoment\"
quantity omega_0 [1/s] 0.. \"Leerlaufdrehzahl\"
quantity t_95 [s] 0.. \"Hochlaufzeit bis 95 %\"
quantity phi_end [1] 0.. \"Drehwinkel bis t_end\"
quantity omega(t) [1/s] \"Winkelgeschwindigkeit\"
block Bewegung: J*der(omega) = T_k*(1 - omega/omega_0)
block Stillstand: omega(0) = 0[1/s]
block Hochlaufzeit: t_95 = first(omega >= 0.95*omega_0)
block Winkel: phi_end = integral(omega)
";

/// `first` und `integral` über der Zeit: Hochlauf eines Antriebs (Konzept 2.4).
#[test]
fn hochlauf_mit_first_und_integral() {
    let m = modell(HOCHLAUF);
    let (j, tk, w0, te) = (2.0, 50.0, 150.0, 30.0);
    let los = loese(
        m,
        &[("t_end", te), ("J", j), ("T_k", tk), ("omega_0", w0)],
        &["t_95", "phi_end"],
    );
    let tau = j * w0 / tk;
    let t95 = los.wert(m.groesse_id("t_95").unwrap()).unwrap();
    assert!(
        (t95 / (tau * 20.0_f64.ln()) - 1.0).abs() < 1e-6,
        "t_95 = {t95}"
    );
    // Winkel: w0 (t - tau (1 - e^(-t/tau))).
    let phi = los.wert(m.groesse_id("phi_end").unwrap()).unwrap();
    let soll = w0 * (te - tau * (1.0 - (-te / tau).exp()));
    assert!((phi / soll - 1.0).abs() < 1e-9, "phi = {phi}, soll {soll}");
}

/// Balken, dessen Randbedingungen eine Auswahl der Lagerung umschaltet (Fallblöcke über
/// Stellenwerte, wie `Beam` der Standardbibliothek).
const LAGERUNG: &str = "domain x [m] 0..L \"Ort\"
quantity L [m] 0.. \"Länge\"
quantity F [N] 0.. \"Einzellast\"
quantity a [m] 0.. \"Ort der Last\"
quantity E [Pa] 0.. \"E-Modul\"
quantity I [m^4] 0.. \"Flächenmoment\"
quantity f [m] 0.. \"größte Durchbiegung\"
quantity w(x) [m] -10..10 \"Durchbiegung\"
quantity phi(x) [1] -1..1 \"Neigung\"
quantity M(x) [N*m] -1e9..1e9 \"Moment\"
quantity V(x) [N] -1e9..1e9 \"Querkraft\"
variants Lagerung
    Krag
    Einfeld
    EinGelenk
block Biegelinie: der(w) = phi
block Krümmung: der(phi) = -M/(E*I)
block Moment: der(M) = V
block Last: der(V) = 0[N/m]
block Einzellast: jump(V, a) = -F
block Links: w(0[m]) = 0
cases Links 2:
    if Lagerung is Einfeld: M(0[m]) = 0
    else:                   phi(0[m]) = 0
cases Rechts 1:
    if Lagerung is Krag: M(L) = 0
    else:                w(L) = 0
cases Rechts 2:
    if Lagerung is Krag: V(L) = 0
    else:                M(L) = 0
block Größte: f = max(abs(w))
";

/// Durchbiegung der gespeicherten Frage mit fester Lagerung.
fn durchbiegung_bei(lagerung: &str, a: f64) -> Result<f64, wirknetz_kern::RechenFehler> {
    let text = format!(
        "{LAGERUNG}question Q\n    known L = 2[m], F = 1000[N], a = {a}[m], E = 210e9[Pa], I = 4e-6[m^4]\n    find f\n    known Lagerung = {lagerung}\nend\n"
    );
    let m = modell(&text);
    let st = m.frage("Q").unwrap().stellung().unwrap();
    let s = Struktur::neu(m);
    let gf = s.pruefe(st.frage()).unwrap();
    let los = Ort::neu(&gf, st.belegung())?.loese()?;
    Ok(los.wert(m.groesse_id("f").unwrap()).unwrap())
}

/// Fallblöcke als Randbedingungen gelten, wenn die Frage die Auswahl fest wählt: je Lagerung
/// die Formel aus dem Lehrbuch. Ohne Wahl sagt der Kern, dass die Lagerung fehlt.
#[test]
fn randbedingungen_nach_fester_auswahl() {
    let (l, f, ei) = (2.0_f64, 1000.0, 210e9 * 4e-6);
    let a = 1.5;
    let krag = f * a * a * (3.0 * l - a) / (6.0 * ei);
    let einfeld = f * l.powi(3) / (48.0 * ei);
    let eingelenk = f * l.powi(3) / (48.0 * 5.0_f64.sqrt() * ei);
    for (lagerung, stelle, soll) in [
        ("Krag", a, krag),
        ("Einfeld", 1.0, einfeld),
        ("EinGelenk", 1.0, eingelenk),
    ] {
        let ist = durchbiegung_bei(lagerung, stelle).unwrap();
        assert!(
            (ist / soll - 1.0).abs() < 1e-6,
            "{lagerung}: {ist} statt {soll}"
        );
    }
    let text = format!(
        "{LAGERUNG}question Q\n    known L = 2[m], F = 1000[N], a = 1[m], E = 210e9[Pa], I = 4e-6[m^4]\n    find f\nend\n"
    );
    let m = modell(&text);
    let st = m.frage("Q").unwrap().stellung().unwrap();
    let s = Struktur::neu(m);
    let gf = s.pruefe(st.frage()).unwrap();
    let ohne_feste_wahl = Ort::neu(&gf, st.belegung()).and_then(Ort::loese);
    let Err(fehler) = ohne_feste_wahl else {
        panic!("ohne feste Wahl gelöst")
    };
    assert!(
        matches!(fehler, wirknetz_kern::RechenFehler::WahlFehlt { .. }),
        "{fehler:?}"
    );
}
