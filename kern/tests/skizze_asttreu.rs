//! A7: Die Skizze bleibt beim Lösen auf dem gezeichneten Ast. Maße, die weit vom
//! gezeichneten Wert liegen, ergeben die Gestalt der Zeichnung (nicht die gespiegelte
//! zweite Lösung); gibt es diese Gestalt nicht, meldet der Kern es weiter.
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use std::f64::consts::PI;

use wirknetz_kern::{Modell, Ort, Struktur, lies_modell};

/// Löst die Frage `name` und liefert den Wert der Größen `gesucht`.
fn frage(m: &Modell, name: &str, gesucht: &[&str]) -> Result<Vec<f64>, String> {
    let f = m.fragen().iter().find(|f| f.name() == name).unwrap();
    let s = f.stellung().unwrap();
    let g = Struktur::neu(m)
        .pruefe(s.frage())
        .map_err(|e| e.to_string())?;
    let los = Ort::neu(&g, s.belegung())
        .map_err(|e| e.to_string())?
        .ohne_einfluss()
        .loese()
        .map_err(|e| e.to_string())?;
    Ok(gesucht
        .iter()
        .map(|n| los.wert(m.groesse_id(n).unwrap()).unwrap())
        .collect())
}

fn nahe(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * b.abs().max(1e-12)
}

/// Rohrleitung (Weg in einer Skizze): Länge `50 + H + π r` auf dem gezeichneten Ast, für
/// Steighöhen und Radien weit von der Zeichnung (H = 10 m, r = 5 m).
#[test]
#[cfg_attr(debug_assertions, ignore = "zu langsam im Debug-Profil")]
fn rohrleitung_bleibt_auf_dem_gezeichneten_ast() {
    let text = include_str!("../../modelle/rohrleitung.wn");
    for h in [1.0, 12.0, 19.0, 25.0, 60.0] {
        for r in [1.0, 3.0, 5.0, 10.0] {
            let t = text.replace(
                "known H = 10[m], r = 5[m], d = 0.1[m]",
                &format!("known H = {h}[m], r = {r}[m], d = 0.1[m]"),
            );
            let m = lies_modell(&t).unwrap();
            let l = frage(&m, "Druck", &["L"]).unwrap_or_else(|e| panic!("H={h} r={r}: {e}"));
            let erwartet = 50.0 + h + PI * r;
            assert!(
                nahe(l[0], erwartet, 1e-9),
                "H={h} r={r}: L={} statt {erwartet}",
                l[0]
            );
        }
    }
}

/// Gesuchtes Maß weit weg von der Zeichnung: Restdruck 0,5 bar braucht eine große Steighöhe.
#[test]
#[cfg_attr(debug_assertions, ignore = "zu langsam im Debug-Profil")]
fn gesuchte_steighoehe_weit_weg_bleibt_auf_dem_ast() {
    let text = include_str!("../../modelle/rohrleitung.wn")
        .replace("p_ende = 2e5[Pa]", "p_ende = 0.5e5[Pa]");
    let m = lies_modell(&text).unwrap();
    let a = frage(&m, "Steighöhe", &["H"]).unwrap();
    let h = a[0];
    // p_ende = p0 - Reibung * (50 + H + 5π) - ρ g (H + 10)
    let v = 4.0 * 0.01 / (PI * 0.1 * 0.1);
    let reibung = 0.02 / 0.1 * 500.0 * v * v;
    let p_ende = 5e5 - reibung * (50.0 + h + 5.0 * PI) - 1000.0 * 9.81 * (h + 10.0);
    assert!((p_ende - 0.5e5).abs() < 50.0, "H = {h}, p_ende = {p_ende}");
}

/// Rechteckrohr: Alle Maße mit 2,5 und 0,4 (die Bereiche der Größen lassen kein Dreifaches zu), das Profil bleibt ein Rohr.
#[test]
#[expect(clippy::many_single_char_names, reason = "b, h, t, i, f wie im Modell")]
fn rechteckrohr_mit_weit_anderen_massen() {
    let text = include_str!("../../modelle/rechteckrohr.wn");
    for k in [2.5_f64, 0.4] {
        let (b, h, t): (f64, f64, f64) = (80.0 * k, 50.0 * k, 4.0 * k);
        let t_text = text.replace(
            "b = 80[mm], h = 50[mm], t = 4[mm]\n    find  f, m, I",
            &format!("b = {b}[mm], h = {h}[mm], t = {t}[mm]\n    find  f, m, I"),
        );
        let m = lies_modell(&t_text).unwrap();
        let a = frage(&m, "Durchbiegung", &["I", "A"]).unwrap_or_else(|e| panic!("k={k}: {e}"));
        let i = (b * h.powi(3) - (b - 2.0 * t) * (h - 2.0 * t).powi(3)) / 12.0;
        let f = b * h - (b - 2.0 * t) * (h - 2.0 * t);
        assert!(nahe(a[0], i, 1e-9), "k={k}: I={} statt {i}", a[0]);
        assert!(nahe(a[1], f, 1e-9), "k={k}: A={} statt {f}", a[1]);
    }
}

/// Eine Wand, die dicker ist als das halbe Profil, hat keine Gestalt wie die Zeichnung: Der
/// Kern meldet es, statt still eine andere Lösung zu rechnen.
#[test]
fn unmoegliche_wanddicke_wird_gemeldet() {
    let text = include_str!("../../modelle/rechteckrohr.wn").replace(
        "b = 80[mm], h = 50[mm], t = 4[mm]\n    find  f, m, I",
        "b = 80[mm], h = 50[mm], t = 30[mm]\n    find  f, m, I",
    );
    let m = lies_modell(&text).unwrap();
    assert!(frage(&m, "Durchbiegung", &["I"]).is_err());
}

/// Welle: alle Längen und Radien dreifach und ein Drittel; die Gesamtlänge folgt, und die
/// Durchbiegung wächst mit `1/k` (`f ~ F L^3 / (E I)`, `I ~ k^4`).
#[test]
fn welle_mit_dreifachen_und_drittel_massen() {
    let text = include_str!("../../modelle/welle.wn");
    for k in [3.0_f64, 1.0 / 3.0] {
        let t_text = text.replace(
            "known r1 = 15[mm], r2 = 20[mm], l1 = 40[mm], l2 = 80[mm], l3 = 40[mm], E = 210[GPa], F = 1[kN], a = 80[mm], b = 20[mm]\n    find f, phi_A, w, d",
            &format!(
                "known r1 = {}[mm], r2 = {}[mm], l1 = {}[mm], l2 = {}[mm], l3 = {}[mm], E = 210[GPa], F = 1[kN], a = {}[mm], b = {}[mm]\n    find f, phi_A, w, d",
                15.0 * k, 20.0 * k, 40.0 * k, 80.0 * k, 40.0 * k, 80.0 * k, 20.0 * k
            ),
        );
        let m = lies_modell(&t_text).unwrap();
        let a = frage(&m, "Durchbiegung", &["L", "f"]).unwrap_or_else(|e| panic!("k={k}: {e}"));
        assert!(nahe(a[0], 0.16 * k, 1e-9), "k={k}: L={}", a[0]);
        assert!(
            nahe(a[1], 2.319_177_262_064_146_7e-6 / k, 1e-6),
            "k={k}: f={}",
            a[1]
        );
    }
}

/// Kurvenscheibe: Grundkreis, Spitze, Flanken und Hub dreifach und ein Drittel; der größte
/// Hub ist das Maß `h`.
#[test]
#[cfg_attr(debug_assertions, ignore = "zu langsam im Debug-Profil")]
fn kurvenscheibe_mit_dreifachen_und_drittel_massen() {
    let text = include_str!("../../modelle/kurvenscheibe.wn");
    for k in [3.0_f64, 1.0 / 3.0] {
        let t_text = text.replace(
            "known rg = 20[mm], rs = 8[mm], rf = 40[mm], h = 18[mm], omega = 10[rad/s]\n    find s_max, v_max, a_max, s, v, a",
            &format!(
                "known rg = {}[mm], rs = {}[mm], rf = {}[mm], h = {}[mm], omega = 10[rad/s]\n    find s_max, v_max, a_max, s, v, a",
                20.0 * k, 8.0 * k, 40.0 * k, 18.0 * k
            ),
        );
        let m = lies_modell(&t_text).unwrap();
        let a = frage(&m, "Hub", &["s_max"]).unwrap_or_else(|e| panic!("k={k}: {e}"));
        assert!(nahe(a[0], 0.018 * k, 1e-6), "k={k}: s_max={}", a[0]);
    }
}

/// Ein Verlauf über die Skizze (`top`) wird nach einer Fortsetzung frisch gerechnet: Der
/// größte Durchmesser der Welle ist `2 r2`, auch wenn alle Maße weit von der Zeichnung liegen.
#[test]
fn verlauf_ueber_der_skizze_folgt_der_fortsetzung() {
    let text = format!(
        "{}\nquantity dmax [mm] \"größter Durchmesser\"\nblock Dmax: dmax = max(d)\n\nquestion Kontur \"Durchmesser\"\n    known r1 = {{r1}}[mm], r2 = {{r2}}[mm], l1 = {{l1}}[mm], l2 = {{l2}}[mm], l3 = {{l3}}[mm], a = {{a}}[mm], b = {{b}}[mm]\n    find dmax\nend\n",
        include_str!("../../modelle/welle.wn")
    );
    for k in [1.5_f64, 1.0 / 3.0] {
        let t = text
            .replace("{r1}", &format!("{}", 15.0 * k))
            .replace("{r2}", &format!("{}", 20.0 * k))
            .replace("{l1}", &format!("{}", 40.0 * k))
            .replace("{l2}", &format!("{}", 80.0 * k))
            .replace("{l3}", &format!("{}", 40.0 * k))
            .replace("{a}", &format!("{}", 80.0 * k))
            .replace("{b}", &format!("{}", 20.0 * k));
        let m = lies_modell(&t).unwrap();
        let a = frage(&m, "Kontur", &["dmax"]).unwrap_or_else(|e| panic!("k={k}: {e}"));
        assert!(nahe(a[0], 40.0 * k, 1e-6), "k={k}: dmax={}", a[0]);
    }
}
