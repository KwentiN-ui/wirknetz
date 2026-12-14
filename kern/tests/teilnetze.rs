//! K9-Nachzug: Verläufe über einer geteilten Laufgröße zerfallen in unabhängige Teilnetze
//! und Stufen. Eine Spannenfrage braucht nur die Werte der Teilnetze und Stufen auf ihrem
//! Weg; eine Frage über zwei Teilnetze rechnet jedes in einem eigenen Plan.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::collections::BTreeMap;

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{GepruefteFrage, Loesung, Modell, Ort, STD, Struktur};

const TIME: &str = include_str!("../../bibliothek/time.wn");
const GLEICHSTROM: &str = include_str!("../../bibliothek/elektrik/gleichstrom.wn");

/// Das Gleichstrom-Beispiel mit einer Frage über beide Netze (Teiler und RC/RL).
fn modell() -> &'static Modell {
    let text = format!(
        "{GLEICHSTROM}
quantity u_div [V] .. de \"größte Spannung am Teiler\" en \"largest divider voltage\"
block DividerPeak: u_div = max(rl.p.v)

question Both
    span  Time = 0[s]..1[s]
    known src.U = 10[V], r1.R = 1000[Ohm], r2.R = 1000[Ohm], rl.R = 2000[Ohm], inj.I = 0[A]
    known step.U = 10[V], rc.R = 1000[Ohm], c1.C = 1[mF], c1.u_0 = 0[V], rs.R = 5[Ohm], l1.L = 2[H], l1.i_0 = 0[A]
    find  u_max, i_max, u_div
end
"
    );
    let pfad = format!("{STD}elektrik/gleichstrom.wn");
    let dateien = BTreeMap::from([
        (format!("{STD}time.wn"), TIME.to_owned()),
        (pfad.clone(), text.clone()),
    ]);
    let gelesen = Quelltext::lies_in(&pfad, &text, &dateien).modell();
    assert!(gelesen.fehler.is_empty(), "{:#?}", gelesen.fehler);
    Box::leak(Box::new(gelesen.modell.unwrap()))
}

fn geprueft(
    m: &'static Modell,
    frage: &str,
) -> (&'static Modell, &'static GepruefteFrage<'static>) {
    let stellung = m.frage(frage).unwrap().stellung().unwrap();
    let an = stellung.modell(m);
    let s: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(an)));
    let gf = Box::leak(Box::new(
        s.pruefe(stellung.frage())
            .unwrap_or_else(|f| panic!("{frage}: {f:?}")),
    ));
    (an, gf)
}

fn loese(m: &'static Modell, frage: &str) -> (&'static Modell, Loesung<'static, 'static>) {
    let stellung = m.frage(frage).unwrap().stellung().unwrap();
    let (an, gf) = geprueft(m, frage);
    let los = Ort::neu(gf, stellung.belegung())
        .and_then(Ort::loese)
        .unwrap_or_else(|f| panic!("{frage}: {f:?}"));
    (an, los)
}

fn wert(m: &Modell, los: &Loesung<'_, '_>, name: &str) -> f64 {
    los.wert(m.groesse_id(name).unwrap()).unwrap()
}

/// Teiler, RC- und RL-Glied: Der Teiler ist ein eigenes Teilnetz. RC und RL hängen an
/// derselben Quelle (ein Teilnetz), aber die Spannung am Kondensator hängt nicht von der
/// Spule ab: eigene Stufen.
#[test]
fn teilnetze_und_stufen_des_beispiels() {
    let (an, gf) = geprueft(modell(), "Both");
    let system = an.feldsystem();
    let netz = |name: &str| system.netz_von(an.groesse_id(name).unwrap()).unwrap();
    assert_eq!(netz("c1.u"), netz("l1.a.i"));
    assert_ne!(netz("c1.u"), netz("rl.p.v"));
    assert_eq!(gf.bedarf().netze().count(), 2);
    // Die Stufen, die c1.u braucht, enthalten die Spule nicht.
    let bedarf = system.bedarf_von_feldern([an.groesse_id("c1.u").unwrap()]);
    let (_, stufen) = bedarf.netze().next().unwrap();
    let felder: Vec<&str> = system
        .ausschnitt(netz("c1.u"), stufen)
        .unwrap()
        .felder()
        .iter()
        .map(|(g, _)| an.name(*g).unwrap())
        .collect();
    assert!(felder.contains(&"c1.u"), "{felder:?}");
    assert!(!felder.iter().any(|f| f.starts_with("l1.")), "{felder:?}");
}

/// Die Frage `Charge` der Bibliothek kennt nur step, rc und c1 und rechnet wie die
/// Handrechnung; sie zieht weder den Teiler noch das RL-Glied in den Ausschnitt.
#[test]
fn spannenfrage_kennt_nur_ihr_netz() {
    let m = modell();
    let (an, gf) = geprueft(m, "Charge");
    let namen: Vec<&str> = gf
        .bekannt_im_ausschnitt()
        .iter()
        .map(|g| an.name(*g).unwrap())
        .collect();
    for n in &namen {
        assert!(
            ["step.", "rc.", "c1.", "Time."]
                .iter()
                .any(|p| n.starts_with(p)),
            "{n} im Ausschnitt: {namen:?}"
        );
    }
    let (an, los) = loese(m, "Charge");
    let soll = 10.0 * (1.0 - (-1.0_f64).exp());
    let u = wert(an, &los, "u_max");
    assert!((u - soll).abs() < 1e-8 * soll, "{u}");
}

/// Eine Frage über zwei Teilnetze rechnet dasselbe wie je eine Frage: RC nach 1 s, RL
/// nach 1 s = 2,5 τ, der Teiler konstant 4 V. Der Einfluss bleibt in seinem Netz.
#[test]
fn zwei_teilnetze_in_einer_frage() {
    let m = modell();
    let (an, los) = loese(m, "Both");
    let u = wert(an, &los, "u_max");
    let i = wert(an, &los, "i_max");
    let d = wert(an, &los, "u_div");
    let u_soll = 10.0 * (1.0 - (-1.0_f64).exp());
    let i_soll = 2.0 * (1.0 - (-2.5_f64).exp());
    assert!((u - u_soll).abs() < 1e-8 * u_soll, "{u}");
    assert!((i - i_soll).abs() < 1e-8 * i_soll, "{i}");
    assert!((d - 4.0).abs() < 1e-9, "{d}");
    let id = |n: &str| an.groesse_id(n).unwrap();
    assert!(los.einfluss(id("u_max"), id("rc.R")).is_some());
    let fremd = los.einfluss(id("u_max"), id("r1.R")).map(|e| e.wert());
    assert!(fremd.is_none_or(|w| w == 0.0), "{fremd:?}");
}
