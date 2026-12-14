//! M28 Teil B: Anfangswertprobleme Schritt für Schritt (Radau IIA), `first` als Knoten.
#![expect(
    clippy::many_single_char_names,
    reason = "Formelzeichen wie im Konzept"
)]
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use std::time::Instant;

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{Belegung, Frage, Loesung, Modell, Ort, Struktur};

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
    let namen: Vec<&str> = bekannt.iter().map(|(n, _)| *n).collect();
    let frage = Frage::aus_namen(m, &namen, gesucht).unwrap();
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

const HOCHLAUF: &str = "domain t [s] 0..t_end \"Zeit\"
quantity t_end [s] 0.. \"betrachtete Dauer\"
quantity J [kg*m^2] 0.. \"Trägheitsmoment\"
quantity T_k [N*m] 0.. \"Kippmoment\"
quantity omega_0 [1/s] 0.. \"Leerlaufdrehzahl\"
quantity t_95 [s] 0.. \"Hochlaufzeit bis 95 %\"
quantity omega(t) [1/s] \"Winkelgeschwindigkeit\"
block Bewegung: J*der(omega) = T_k*(1 - omega/omega_0)
block Stillstand: omega(0) = 0[1/s]
block Hochlaufzeit: t_95 = first(omega >= 0.95*omega_0)
";

/// Hochlauf (Konzept 2.4) mit algebraischem Verlauf `M`: `t_95 = J ω0 / Tk · ln 20` auf 1e-9,
/// auch über `1000 τ`.
#[test]
fn hochlauf_t95_genau_auch_lange() {
    let m = modell(HOCHLAUF);
    let (j, tk, w0) = (2.0, 50.0, 150.0);
    let tau = j * w0 / tk;
    for dauer in [5.0 * tau, 1000.0 * tau] {
        let start = Instant::now();
        let los = loese(
            m,
            &[("t_end", dauer), ("J", j), ("T_k", tk), ("omega_0", w0)],
            &["t_95"],
        );
        let zeit = start.elapsed();
        let t95 = wert(&los, m, "t_95");
        let soll = tau * 20.0_f64.ln();
        eprintln!(
            "t_end = {dauer}: t_95 rel {:.1e}, {} Schritte, {zeit:?}",
            t95 / soll - 1.0,
            los.schritte()
        );
        assert!((t95 / soll - 1.0).abs() < 1e-9, "t_95 = {t95}, soll {soll}");
    }
}

const STEIF: &str = "domain t [s] 0..t_end \"Zeit\"
quantity t_end [s] 0.. \"Dauer\"
quantity T_1 [s] 0.. \"schnelle Zeitkonstante\"
quantity T_2 [s] 0.. \"langsame Zeitkonstante\"
quantity u_end [1] 0.. \"schneller Zustand am Ende\"
quantity v_end [1] 0.. \"langsamer Zustand am Ende\"
quantity flaeche [s] 0.. \"Fläche unter u\"
quantity u(t) [1] \"folgt v schnell\"
quantity v(t) [1] \"klingt langsam ab\"
block Schnell: T_1*der(u) = v - u
block Langsam: T_2*der(v) = -v
block Anfang u: u(0) = 0
block Anfang v: v(0) = 1
block Ende u: u_end = u(t_end)
block Ende v: v_end = v(t_end)
block Fläche: flaeche = integral(u)
";

/// Steifes System mit Zeitkonstanten 1e-4 s und 1 s: genau auf 1e-8 mit wenigen
/// Schritten (ein explizites Verfahren bräuchte über 10⁵).
#[test]
fn steifes_system_genau_mit_wenigen_schritten() {
    let m = modell(STEIF);
    let (t1, t2, te) = (1e-4, 1.0, 5.0);
    let start = Instant::now();
    let los = loese(
        m,
        &[("t_end", te), ("T_1", t1), ("T_2", t2)],
        &["u_end", "v_end", "flaeche"],
    );
    let zeit = start.elapsed();
    // u = (e^(-t/T2) - e^(-t/T1)) T2 / (T2 - T1), v = e^(-t/T2).
    let a = t2 / (t2 - t1);
    let u_soll = a * ((-te / t2).exp() - (-te / t1).exp());
    let v_soll = (-te / t2).exp();
    let f_soll = a * (t2 * (1.0 - (-te / t2).exp()) - t1 * (1.0 - (-te / t1).exp()));
    let u = wert(&los, m, "u_end");
    let v = wert(&los, m, "v_end");
    let f = wert(&los, m, "flaeche");
    eprintln!(
        "steif: u rel {:.1e}, v rel {:.1e}, Fläche rel {:.1e}, {} Schritte, {zeit:?}",
        u / u_soll - 1.0,
        v / v_soll - 1.0,
        f / f_soll - 1.0,
        los.schritte()
    );
    assert!((u / u_soll - 1.0).abs() < 1e-8, "u = {u}, soll {u_soll}");
    assert!((v / v_soll - 1.0).abs() < 1e-8, "v = {v}, soll {v_soll}");
    assert!(
        (f / f_soll - 1.0).abs() < 1e-8,
        "Fläche = {f}, soll {f_soll}"
    );
    assert!(los.schritte() < 2000, "{} Schritte", los.schritte());
}
