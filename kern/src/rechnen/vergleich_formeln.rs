//! Vergleichstests für Formeln: dieselbe Größe auf zwei Wegen gerechnet, auf zufälligen
//! Bäumen und Belegungen, auch an heiklen Stellen (0, negativ, sehr groß, sehr klein, nahe
//! an den Grenzen von `sqrt`, `ln`, `asin`).
//!
//! 1. `Ausdruck::ableitung` gegen einen Differenzenquotienten,
//! 2. `Ausdruck::vereinfacht` ändert Wert und Definiertheit nicht,
//! 3. das Stapelprogramm (`Programm`) rechnet wie `Ausdruck::wert`,
//! 4. `schreibe` und `lies` ergeben wieder dieselbe Formel.
//!
//! Die Fallzahl ist klein und der Startwert fest, damit die CI schnell und stabil bleibt.
//! Von Hand: `WN_FAELLE=300000 cargo test -p wirknetz-kern --release vergleich_formeln`
//! (`WN_STARTWERT=…` wählt einen anderen Startwert).
#![expect(
    clippy::float_cmp,
    clippy::many_single_char_names,
    reason = "Tests: Vergleiche bitgenau sind hier der Test; die Rechnung steht wie auf dem Papier"
)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use proptest::prelude::*;
use proptest::test_runner::{Config, RngAlgorithm, RngSeed, TestCaseError, TestRunner};

use super::*;
use crate::ausdruck::{Extrem as E, Funktion as F, lies};
use crate::id::Kennung;

const NAMEN: [&str; 3] = ["x", "y", "z"];

fn id(nummer: usize) -> GroesseId {
    GroesseId::aus_nummer(nummer).unwrap()
}

fn finde(name: &str) -> Option<GroesseId> {
    NAMEN.iter().position(|n| *n == name).map(id)
}

/// Die Formel als Text, mit den Namen der Größen.
fn text(a: &Ausdruck) -> String {
    a.schreibe(&|g: GroesseId| NAMEN.get(g.nummer()).copied())
        .to_string()
}

fn runner(standard: u32) -> TestRunner {
    let faelle = std::env::var("WN_FAELLE")
        .ok()
        .and_then(|f| f.parse().ok())
        .unwrap_or(standard);
    let start = std::env::var("WN_STARTWERT")
        .ok()
        .and_then(|f| f.parse().ok())
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    TestRunner::new(Config {
        cases: faelle,
        rng_algorithm: RngAlgorithm::ChaCha,
        rng_seed: RngSeed::Fixed(start),
        failure_persistence: None,
        max_shrink_iters: 2000,
        ..Config::default()
    })
}

// ---------------------------------------------------------------------------------------
// Erzeuger
// ---------------------------------------------------------------------------------------

fn zahl() -> impl Strategy<Value = f64> {
    prop_oneof![
        4 => prop::sample::select(vec![0.0, 1.0, -1.0, 2.0, -2.0, 3.0, 0.5, -0.5, 10.0, 1e-8, 1e4, -1e4]),
        2 => -100.0f64..100.0,
        1 => (-8i32..8).prop_map(|e| 10f64.powi(e)),
    ]
}

fn funktion() -> impl Strategy<Value = F> {
    prop::sample::select(vec![
        F::Sin,
        F::Cos,
        F::Tan,
        F::Exp,
        F::Ln,
        F::Sqrt,
        F::Asin,
        F::Acos,
        F::Atan,
        F::Abs,
    ])
}

fn blatt() -> impl Strategy<Value = Ausdruck> {
    prop_oneof![
        3 => (0..NAMEN.len()).prop_map(|i| Ausdruck::Groesse(id(i))),
        3 => zahl().prop_map(Ausdruck::Zahl),
        1 => Just(Ausdruck::Pi),
        1 => Just(Ausdruck::ZahlMitEinheit {
            zahl: 2.5,
            einheit: "mm".into(),
            si: 2.5e-3,
        }),
    ]
}

/// Ein Baum aus dem, was die Formelsprache lesen kann.
fn lesbar() -> BoxedStrategy<Ausdruck> {
    blatt()
        .prop_recursive(5, 40, 3, |innen| {
            let k = |a: Ausdruck| Box::new(a);
            prop_oneof![
                2 => innen.clone().prop_map(move |a| Ausdruck::Neg(k(a))),
                3 => (innen.clone(), innen.clone()).prop_map(move |(a, b)| Ausdruck::Add(k(a), k(b))),
                2 => (innen.clone(), innen.clone()).prop_map(move |(a, b)| Ausdruck::Sub(k(a), k(b))),
                3 => (innen.clone(), innen.clone()).prop_map(move |(a, b)| Ausdruck::Mul(k(a), k(b))),
                2 => (innen.clone(), innen.clone()).prop_map(move |(a, b)| Ausdruck::Div(k(a), k(b))),
                3 => (innen.clone(), innen.clone()).prop_map(move |(a, b)| Ausdruck::Pot(k(a), k(b))),
                // Potenz mit fester Zahl als Exponent, der häufigste Fall.
                2 => (innen.clone(), prop::sample::select(vec![-2.0, -1.0, 0.5, 2.0, 3.0, 1.5])).prop_map(move |(a, n)| Ausdruck::Pot(k(a), k(Ausdruck::Zahl(n)))),
                3 => (funktion(), innen.clone()).prop_map(move |(f, a)| Ausdruck::Fkt(f, k(a))),
                1 => (prop::sample::select(vec![E::Min, E::Max]), innen.clone(), innen.clone())
                    .prop_map(move |(e, a, b)| Ausdruck::Extrem(e, k(a), k(b))),
            ]
        })
        .boxed()
}

/// Dazu, was nur beim Rechnen entsteht: Fallunterscheidung und Umrechnung.
fn alles() -> BoxedStrategy<Ausdruck> {
    lesbar()
        .prop_recursive(2, 12, 2, |innen| {
            let k = |a: Ausdruck| Box::new(a);
            prop_oneof![
                3 => (innen.clone(), innen.clone(), innen.clone(), innen.clone()).prop_map(
                    move |(l, r, d, s)| Ausdruck::Zweig { links: k(l), rechts: k(r), dann: k(d), sonst: k(s) }),
                2 => (
                    innen.clone(),
                    prop::sample::select(vec![1e-3, 25.4, 1e3, 0.5, 2.0, -1.0]),
                    Just(0.0),
                ).prop_map(move |(a, faktor, versatz)| Ausdruck::Umgerechnet { innen: k(a), faktor, versatz }),
                2 => (innen.clone(), innen.clone()).prop_map(move |(a, b)| Ausdruck::Add(k(a), k(b))),
                2 => (innen.clone(), innen.clone()).prop_map(move |(a, b)| Ausdruck::Mul(k(a), k(b))),
                1 => (funktion(), innen.clone()).prop_map(move |(f, a)| Ausdruck::Fkt(f, k(a))),
            ]
        })
        .boxed()
}

/// Wert einer Größe: Null, Einsen, Werte nahe an Definitionsgrenzen, sehr große und sehr
/// kleine, negative.
fn belegungswert() -> impl Strategy<Value = f64> {
    prop_oneof![
        3 => prop::sample::select(vec![
            0.0, 1.0, -1.0, 2.0, -2.0, 0.5, -0.5, 3.0, -3.0,
            1.0 - 1e-9, -1.0 + 1e-9, 1e-9, -1e-9, 1e9, -1e9, 1e-300, 1e300,
        ]),
        3 => -10.0f64..10.0,
        1 => -1.0f64..1.0,
        1 => (-20i32..20).prop_map(|e| 10f64.powi(e)),
    ]
}

/// Für den Differenzenquotienten: Werte, an denen er mit `f64` noch etwas auflöst. Bei
/// `x = 1e13` schwingt `sin(x*z)` schneller, als `z` Stellen hat; die Ableitung ist dort
/// rechnerisch richtig, aber kein Quotient kann sie bestätigen.
fn belegungswert_mittel() -> impl Strategy<Value = f64> {
    prop_oneof![
        3 => prop::sample::select(vec![
            0.0, 1.0, -1.0, 2.0, -2.0, 0.5, -0.5, 3.0, -3.0, 1.0 - 1e-6, -1.0 + 1e-6, 1e-6,
            -1e-6, 1e4, -1e4,
        ]),
        3 => -10.0f64..10.0,
        1 => -1.0f64..1.0,
        1 => (-6i32..5).prop_map(|e| 10f64.powi(e)),
    ]
}

fn belegung_mittel() -> impl Strategy<Value = [f64; 3]> {
    [
        belegungswert_mittel(),
        belegungswert_mittel(),
        belegungswert_mittel(),
    ]
}

fn belegung() -> impl Strategy<Value = [f64; 3]> {
    [belegungswert(), belegungswert(), belegungswert()]
}

fn wert_mit(a: &Ausdruck, w: &[f64; 3]) -> Option<f64> {
    a.wert(&|g| w.get(g.nummer()).copied())
}

/// Gleich: beide ohne Wert, beide `NaN`, oder `==` (`0.0 == -0.0`).
fn gleich(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => x == y || (x.is_nan() && y.is_nan()),
        _ => false,
    }
}

// ---------------------------------------------------------------------------------------
// 1. Ableitung gegen Differenzenquotient
// ---------------------------------------------------------------------------------------

/// Wert und Schranke des Rundungsfehlers (fortgepflanzt, erste Ordnung) einer Formel,
/// wenn alles unterwegs eine endliche, nicht unterlaufene Zahl ist; sonst `None`. Wo ein
/// Zwischenergebnis unendlich wird oder unterläuft (`0 * unendlich`, `1/-0`, `x^1.5` bei
/// `x = 1e-300`), hängt das Ergebnis von der Schreibweise der Formel ab und taugt nicht für
/// einen Vergleich. Die Größen und Zahlen sind exakt; jede Rechnung rundet um `u * |Ergebnis|`,
/// die Funktionen der Bibliothek um zwei Einheiten.
fn wert_und_fehler(a: &Ausdruck, w: &[f64; 3]) -> Option<(f64, f64)> {
    const U: f64 = f64::EPSILON / 2.0;
    // `unter`: das Ergebnis darf nicht 0 oder unternormal sein, obwohl es eine Rechnung war.
    let ok = |(v, e): (f64, f64), nicht_null: bool| {
        (v.is_finite()
            && e.is_finite()
            && (!nicht_null || v.abs() >= f64::MIN_POSITIVE)
            && (nicht_null || v == 0.0 || v.abs() >= f64::MIN_POSITIVE))
            .then_some((v, e))
    };
    match a {
        Ausdruck::Zahl(x) => Some((*x, 0.0)),
        Ausdruck::Pi => Some((std::f64::consts::PI, U * std::f64::consts::PI)),
        Ausdruck::ZahlMitEinheit { si, .. } => Some((*si, 0.0)),
        Ausdruck::Groesse(g) => Some((*w.get(g.nummer())?, 0.0)),
        Ausdruck::Neg(x) => {
            let (v, e) = wert_und_fehler(x, w)?;
            Some((-v, e))
        }
        Ausdruck::Add(x, y) | Ausdruck::Sub(x, y) => {
            let ((p, ep), (q, eq)) = (wert_und_fehler(x, w)?, wert_und_fehler(y, w)?);
            let v = if matches!(a, Ausdruck::Add(..)) {
                p + q
            } else {
                p - q
            };
            ok((v, ep + eq + U * v.abs()), false)
        }
        Ausdruck::Mul(x, y) => {
            let ((p, ep), (q, eq)) = (wert_und_fehler(x, w)?, wert_und_fehler(y, w)?);
            let v = p * q;
            let echt = p != 0.0 && q != 0.0;
            ok(
                (v, p.abs() * eq + q.abs() * ep + ep * eq + U * v.abs()),
                echt,
            )
        }
        Ausdruck::Div(x, y) => {
            let ((p, ep), (q, eq)) = (wert_und_fehler(x, w)?, wert_und_fehler(y, w)?);
            let v = p / q;
            ok((v, (ep + v.abs() * eq) / q.abs() + U * v.abs()), p != 0.0)
        }
        Ausdruck::Pot(x, y) => {
            let ((p, ep), (q, eq)) = (wert_und_fehler(x, w)?, wert_und_fehler(y, w)?);
            let v = p.powf(q);
            let nach_basis = (q * p.powf(q - 1.0)).abs() * ep;
            let nach_exponent = if eq == 0.0 {
                0.0
            } else {
                (v * p.abs().ln()).abs() * eq
            };
            ok(
                (v, nach_basis + nach_exponent + 2.0 * U * v.abs()),
                p != 0.0,
            )
        }
        Ausdruck::Fkt(f, x) => {
            let (p, ep) = wert_und_fehler(x, w)?;
            let v = f.wert(p);
            let steigung = match f {
                F::Sin => p.cos().abs(),
                F::Cos => p.sin().abs(),
                F::Tan => 1.0 + v * v,
                F::Exp => v.abs(),
                F::Ln => 1.0 / p.abs(),
                F::Sqrt => 0.5 / v.abs(),
                F::Asin | F::Acos => 1.0 / (1.0 - p * p).abs().sqrt(),
                F::Atan => 1.0 / (1.0 + p * p),
                F::Abs => 1.0,
            };
            // Bei `sin`, `cos`, `tan`, `asin`, `atan`, `abs` ist 0 ein echter Wert.
            ok((v, steigung * ep + 2.0 * U * v.abs()), matches!(f, F::Exp))
        }
        Ausdruck::Extrem(e, x, y) => {
            let ((p, ep), (q, eq)) = (wert_und_fehler(x, w)?, wert_und_fehler(y, w)?);
            ok((e.wert(p, q), ep.max(eq)), false)
        }
        Ausdruck::Zweig {
            links,
            rechts,
            dann,
            sonst,
        } => {
            let (l, r) = (wert_und_fehler(links, w)?.0, wert_und_fehler(rechts, w)?.0);
            wert_und_fehler(if l <= r { dann } else { sonst }, w)
        }
        Ausdruck::Umgerechnet {
            innen,
            faktor,
            versatz,
        } => {
            let (p, ep) = wert_und_fehler(innen, w)?;
            let v = faktor * p + versatz;
            ok((v, faktor.abs() * ep + U * v.abs()), false)
        }
        Ausdruck::Feld(_) => None,
    }
}

/// Wert einer Formel, wenn alle Zwischenergebnisse endlich und nicht unterlaufen sind.
fn rein(a: &Ausdruck, w: &[f64; 3]) -> bool {
    wert_und_fehler(a, w).is_some()
}

/// `true`, wenn ein `abs`, `min` oder `max` in der Formel zwischen `x - spanne` und
/// `x + spanne` (Größe `v`) das Vorzeichen seines Arguments wechselt oder trifft: dort liegt
/// ein Knick im Schritt, und der Differenzenquotient mittelt über beide Seiten.
fn knick_im_schritt(a: &Ausdruck, w: &[f64; 3], v: usize, spanne: f64) -> bool {
    let belegungen = [-spanne, 0.0, spanne].map(|d| {
        let mut w2 = *w;
        w2[v] += d;
        w2
    });
    let wechsel = |f: &dyn Fn(&[f64; 3]) -> Option<f64>| {
        let werte: Vec<Option<f64>> = belegungen.iter().map(f).collect();
        werte.iter().any(Option::is_none)
            || werte
                .windows(2)
                .any(|p| p[0].unwrap_or(0.0) * p[1].unwrap_or(0.0) <= 0.0)
    };
    match a {
        Ausdruck::Fkt(F::Abs, x) => {
            wechsel(&|b| wert_mit(x, b)) || knick_im_schritt(x, w, v, spanne)
        }
        Ausdruck::Extrem(_, x, y) => {
            wechsel(&|b| Some(wert_mit(x, b)? - wert_mit(y, b)?))
                || knick_im_schritt(x, w, v, spanne)
                || knick_im_schritt(y, w, v, spanne)
        }
        Ausdruck::Neg(x) | Ausdruck::Fkt(_, x) => knick_im_schritt(x, w, v, spanne),
        Ausdruck::Add(x, y)
        | Ausdruck::Sub(x, y)
        | Ausdruck::Mul(x, y)
        | Ausdruck::Div(x, y)
        | Ausdruck::Pot(x, y) => {
            knick_im_schritt(x, w, v, spanne) || knick_im_schritt(y, w, v, spanne)
        }
        _ => false,
    }
}

static FD_GETESTET: AtomicUsize = AtomicUsize::new(0);
static FD_NICHT_ENDLICH: AtomicUsize = AtomicUsize::new(0);
static FD_KNICK: AtomicUsize = AtomicUsize::new(0);

/// Ein zentraler Differenzenquotient mit Schrittweite `h`: Wert, Schranke der Rundung, zweite
/// Differenz und deren Rundung, dazu Wert und Rundung der Stützstellen. Gerechnet wird mit
/// dem Schritt, den die Gleitkommazahl `x + h` wirklich hat.
struct Quotient {
    z: f64,
    rz: f64,
    zweite: f64,
    rzweite: f64,
    bereich: f64,
}

fn quotient(a: &Ausdruck, w: &[f64; 3], v: usize, h: f64, f0: (f64, f64)) -> Option<Quotient> {
    let punkt = |schritt: f64| {
        let xs = w[v] + schritt;
        let mut w2 = *w;
        w2[v] = xs;
        wert_und_fehler(a, &w2).map(|(f, e)| (f, e, xs - w[v]))
    };
    let (p, m) = (punkt(h)?, punkt(-h)?);
    let breite = p.2 - m.2;
    let kleinste = (p.2 * -m.2).max(f64::MIN_POSITIVE);
    Some(Quotient {
        z: (p.0 - m.0) / breite,
        rz: (p.1 + m.1) / breite,
        zweite: (p.0 - 2.0 * f0.0 + m.0) / kleinste,
        rzweite: 4.0 * (p.1 + 2.0 * f0.1 + m.1) / kleinste,
        bereich: p.0.abs().max(m.0.abs()).max(f0.0.abs()) + p.1.max(m.1).max(f0.1),
    })
}

#[test]
fn ableitung_gegen_differenzenquotient() {
    let strategie = (lesbar(), belegung_mittel(), 0..NAMEN.len());
    let result = runner(3000).run(&strategie, |(a, w, v)| {
        // Die Schrittweite ist groß genug gegen die Rundung (Fehler ~ u*|f|/h) und klein
        // genug für den Abbruchfehler (~ h^2 mal dritte Ableitung) und für Schwingungen
        // der Formel (`sin(1e4*x)` darf nicht überspringen).
        let h = (1e-6 * w[v].abs()).clamp(1e-9, 1e-3);
        let (Some((analytisch, fehler_a)), Some(f0)) = (
            wert_und_fehler(&a.ableitung(id(v)), &w),
            wert_und_fehler(&a, &w),
        ) else {
            FD_NICHT_ENDLICH.fetch_add(1, Ordering::Relaxed);
            return Ok(());
        };
        // Vier Schrittweiten: 2h, h, h/2, h/4.
        let q: Option<Vec<Quotient>> = [2.0, 1.0, 0.5, 0.25]
            .iter()
            .map(|k| quotient(&a, &w, v, h * k, f0))
            .collect();
        let Some(q) = q else {
            FD_NICHT_ENDLICH.fetch_add(1, Ordering::Relaxed);
            return Ok(());
        };
        // Liegt ein Knick von `abs`, `min` oder `max` im Schritt, mittelt der zentrale Quotient
        // über beide Seiten, während die Ableitung eine Seite wählt (`<=`). Bei einem
        // Knick ist die Steigung zwar auf beiden Seiten gleich, aber nicht als einseitige
        // Ableitung nachprüfbar.
        if knick_im_schritt(&a, &w, v, 2.0 * h) {
            FD_KNICK.fetch_add(1, Ordering::Relaxed);
            return Ok(());
        }
        // Glatt auf dem Maßstab der Schritte: Der Quotient ändert sich von Schritt zu Schritt
        // nur um wenig mehr als seine Rundung, und die zweite Differenz bleibt gleich. An
        // einem Knick (abs, min, max, Fallgrenze) steigt sie mit `1/h`, auch bei kleinen
        // Sprüngen der Steigung; bei Schwingungen oder einem Pol springt sie.
        let glatt = q.windows(2).all(|p| {
            (p[0].z - p[1].z).abs() <= 1e-3 * p[1].z.abs() + 8.0 * p[1].rz.max(p[0].rz)
                && (p[0].zweite - p[1].zweite).abs()
                    <= 0.25 * p[0].zweite.abs().max(p[1].zweite.abs())
                        + 2.0 * p[0].rzweite.max(p[1].rzweite)
        });
        // Ein linearer Anstieg über den Schritt muss in dem Bereich bleiben, den die Funktion
        // an den Stützstellen hat (samt Rundung); sonst ändert sie sich schneller als der
        // Schritt auflöst (`sin(1/y)` bei `y = 1e-16`).
        let glatt = glatt && analytisch.abs() * h <= 8.0 * q[1].bereich;
        if !glatt {
            FD_KNICK.fetch_add(1, Ordering::Relaxed);
            return Ok(());
        }
        FD_GETESTET.fetch_add(1, Ordering::Relaxed);
        // Richardson: der Abbruchfehler von `h/2` ist etwa ein Drittel von `|z(h) - z(h/2)|`;
        // vier Mal so viel Abstand ist die Schranke dazu, dazu die fortgepflanzte Rundung, ein
        // kleiner Anteil für die Zahl selbst und die fortgepflanzte Rundung der Ableitungsformel
        // (`y*(pi/y)` leitet sich zu einer Differenz gleich großer Zahlen ab, deren Rest nur
        // Rundung ist).
        let (z1, z2) = (q[1].z, q[2].z);
        let schranke = 1e-6 * analytisch.abs().max(z2.abs())
            + 4.0 * (z1 - z2).abs()
            + 8.0 * q[2].rz
            + 8.0 * fehler_a;
        prop_assert!(
            (analytisch - z2).abs() <= schranke,
            "d/d{} von {} bei {:?}: Ableitung {} gegen Quotient {} (Schranke {})",
            NAMEN[v],
            text(&a),
            w,
            analytisch,
            z2,
            schranke
        );
        Ok(())
    });
    melde(result);
    let (getestet, knick, nicht_endlich) = (
        FD_GETESTET.load(Ordering::Relaxed),
        FD_KNICK.load(Ordering::Relaxed),
        FD_NICHT_ENDLICH.load(Ordering::Relaxed),
    );
    eprintln!(
        "Ableitung: {getestet} verglichen, {knick} ausgenommen (Knick, Pol oder zu rau), {nicht_endlich} ausgenommen (Wert oder Ableitung nicht endlich)"
    );
    // Nicht stillschweigend alles ausnehmen.
    assert!(
        getestet * 5 >= (getestet + knick + nicht_endlich),
        "zu wenig verglichen: {getestet} von {}",
        getestet + knick + nicht_endlich
    );
}

fn melde(ergebnis: Result<(), proptest::test_runner::TestError<impl std::fmt::Debug>>) {
    if let Err(fehler) = ergebnis {
        panic!("{fehler}");
    }
}

// ---------------------------------------------------------------------------------------
// 2. vereinfacht ändert nichts
// ---------------------------------------------------------------------------------------

/// Gleich bis auf `schranke` mal Betrag (Umgerechnet in Umgerechnet fasst die Faktoren
/// zusammen: `1000*(25.4*w)` wird `25400*w`, das ist eine Rundung anders).
fn nahe(a: Option<f64>, b: Option<f64>, schranke: f64) -> bool {
    match (a, b) {
        (Some(x), Some(y)) if x.is_finite() && y.is_finite() => {
            x == y || (x - y).abs() <= schranke * x.abs().max(y.abs())
        }
        _ => gleich(a, b),
    }
}

fn pruefe_vereinfacht(
    a: &Ausdruck,
    w: [f64; 3],
    v: usize,
    fehlt: usize,
    schranke: f64,
) -> Result<(), TestCaseError> {
    // Wo ein Zwischenergebnis unendlich wird (Pol, `1/-0` gegen `1/+0`) oder unterläuft,
    // hängt der Wert von der Schreibweise ab; dort gibt es nichts zu vergleichen.
    if !rein(a, &w) {
        return Ok(());
    }
    let v2 = a.vereinfacht();
    // `fehlt`: die Größen ab dieser Nummer haben keinen Wert (Definiertheit).
    let teil = |ausdruck: &Ausdruck| {
        ausdruck.wert(&|g: GroesseId| (g.nummer() < fehlt).then(|| w[g.nummer()]))
    };
    prop_assert!(
        nahe(teil(a), teil(&v2), schranke),
        "{} → {}: {:?} gegen {:?}",
        text(a),
        text(&v2),
        teil(a),
        teil(&v2)
    );
    // Die vereinfachte Formel ist stabil: noch einmal vereinfachen ändert den Wert nicht.
    prop_assert!(nahe(teil(&v2), teil(&v2.vereinfacht()), schranke));
    // Die vereinfachte Ableitung hat denselben Wert wie die Ableitung.
    let d = a.ableitung(id(v));
    prop_assert!(
        nahe(teil(&d), teil(&d.vereinfacht()), schranke),
        "d/d{} von {}",
        NAMEN[v],
        text(a)
    );
    Ok(())
}

/// Ohne Umrechnungen: Wert und Definiertheit bleiben bitgenau.
#[test]
fn vereinfacht_aendert_den_wert_nicht() {
    let strategie = (lesbar(), belegung(), 0..NAMEN.len(), 0..=NAMEN.len());
    melde(runner(3000).run(&strategie, |(a, w, v, fehlt)| {
        pruefe_vereinfacht(&a, w, v, fehlt, 0.0)
    }));
}

/// Mit Fallunterscheidung und Umrechnung (nur Faktoren): ineinander gesteckte Umrechnungen
/// werden zusammengefasst, das ändert den Wert um Rundung (hier 16 Einheiten der letzten
/// Stelle). Mit Versatz steht die Rundung im Verhältnis zu den Summanden, nicht zum Ergebnis;
/// das prüft `umrechnungen_zusammenfassen`.
#[test]
fn vereinfacht_mit_umrechnung_aendert_den_wert_nicht() {
    let strategie = (alles(), belegung(), 0..NAMEN.len(), 0..=NAMEN.len());
    melde(runner(3000).run(&strategie, |(a, w, v, fehlt)| {
        pruefe_vereinfacht(&a, w, v, fehlt, 16.0 * f64::EPSILON)
    }));
}

static ABL_GLEICH: AtomicUsize = AtomicUsize::new(0);
static ABL_UNREIN: AtomicUsize = AtomicUsize::new(0);

/// Ableitung der vereinfachten Formel gegen die vereinfachte Ableitung: derselbe Wert bis auf
/// die Rundung beider Formeln. Ausgenommen sind Stellen, an denen ein Zwischenergebnis einer
/// der Formeln unendlich wird oder unterläuft: Die Ableitung einer nicht vereinfachten Formel
/// ist dort `NaN` (`0 * unendlich`), die der vereinfachten nicht, und umgekehrt.
#[test]
fn ableitung_der_vereinfachten_gleicht_vereinfachter_ableitung() {
    let strategie = (lesbar(), belegung(), 0..NAMEN.len());
    melde(runner(3000).run(&strategie, |(a, w, v)| {
        let links = a.vereinfacht().ableitung(id(v));
        let rechts = a.ableitung(id(v)).vereinfacht();
        let (Some((l, el)), Some((r, er))) =
            (wert_und_fehler(&links, &w), wert_und_fehler(&rechts, &w))
        else {
            ABL_UNREIN.fetch_add(1, Ordering::Relaxed);
            return Ok(());
        };
        ABL_GLEICH.fetch_add(1, Ordering::Relaxed);
        let schranke = 1e-9 * (l.abs() + r.abs()) + 8.0 * (el + er);
        prop_assert!(
            (l - r).abs() <= schranke,
            "d/d{} von {} bei {:?}: {} gegen {}",
            NAMEN[v],
            text(&a),
            w,
            l,
            r
        );
        Ok(())
    }));
    let (gleich, unrein) = (
        ABL_GLEICH.load(Ordering::Relaxed),
        ABL_UNREIN.load(Ordering::Relaxed),
    );
    eprintln!(
        "d(vereinfacht) gegen vereinfacht(d): {gleich} verglichen, {unrein} ausgenommen (Zwischenergebnis unendlich oder unterlaufen)"
    );
    assert!(gleich * 5 >= gleich + unrein, "zu wenig verglichen");
}

// ---------------------------------------------------------------------------------------
// 3. Stapelprogramm gegen Ausdruck::wert
// ---------------------------------------------------------------------------------------

#[test]
fn programm_rechnet_wie_ausdruck_wert() {
    let strategie = (alles(), belegung(), 0..=NAMEN.len(), any::<bool>());
    melde(runner(3000).run(&strategie, |(a, w, fehlt, ableiten)| {
        let a = if ableiten { a.ableitung(id(0)) } else { a };
        let index: HashMap<GroesseId, usize> = (0..NAMEN.len()).map(|i| (id(i), i)).collect();
        let programm = Programm::aus(&a, &index).unwrap();
        let mut stapel = Vec::new();
        // Vollständig belegt: bitgenau gleich, auch `NaN` und unendlich.
        let ist = programm.wert(&w, &mut stapel);
        let soll = wert_mit(&a, &w);
        prop_assert!(
            gleich(ist, soll),
            "{}: {:?} gegen {:?}",
            text(&a),
            ist,
            soll
        );
        // Fehlen Werte: das Programm rechnet jeden Zweig einer Fallunterscheidung, `wert`
        // nur den gewählten; hat das Programm einen Wert, ist es derselbe.
        let kurz = &w[..fehlt];
        let ist = programm.wert(kurz, &mut stapel);
        let soll = a.wert(&|g: GroesseId| kurz.get(g.nummer()).copied());
        if ist.is_some() {
            prop_assert!(gleich(ist, soll), "{} bei {} Werten", text(&a), fehlt);
        } else {
            // Kein Wert im Programm ist nur erlaubt, wenn auch ein Zweig oder ein Teil der
            // Formel ohne Wert vorkommt.
            let braucht: Vec<usize> = a.groessen().iter().map(|g| g.nummer()).collect();
            prop_assert!(
                braucht.iter().any(|n| *n >= fehlt),
                "Programm ohne Wert trotz aller Größen"
            );
        }
        // Das Betragsprogramm (Größenordnung) rechnet ebenso vollständig.
        if let Ok(b) = Programm::betrag(&a, &index) {
            let _ = b.wert(&w, &mut stapel);
        }
        Ok(())
    }));
}

// ---------------------------------------------------------------------------------------
// 4. schreibe und lies
// ---------------------------------------------------------------------------------------

#[test]
fn schreiben_und_lesen() {
    let strategie = (lesbar(), prop::collection::vec(belegung(), 4));
    melde(runner(3000).run(&strategie, |(a, belegungen)| {
        let geschrieben = text(&a);
        let gelesen: Ausdruck = lies(&geschrieben, &finde)
            .map_err(|e| TestCaseError::fail(format!("`{geschrieben}` nicht lesbar: {e:?}")))?;
        // Der Leser faltet Minus vor Zahlen (`-(-5)`), ein Baum mit `Neg(Zahl(-5))` kommt
        // aus dem Lesen nie heraus. Nach einem Lesen ist also alles stabil: derselbe Baum,
        // derselbe Text, Klammern und Rang bleiben.
        let nochmal = text(&gelesen);
        let zweite: Ausdruck = lies(&nochmal, &finde)
            .map_err(|e| TestCaseError::fail(format!("`{nochmal}` nicht lesbar: {e:?}")))?;
        prop_assert_eq!(
            &gelesen,
            &zweite,
            "Baum von `{}` nach `{}`",
            geschrieben,
            nochmal
        );
        prop_assert_eq!(&nochmal, &text(&zweite));
        // Derselbe Wert an allen Belegungen (`2.5[mm]` rechnet in SI: Rundung erlaubt).
        for w in &belegungen {
            let (x, y) = (wert_mit(&a, w), wert_mit(&gelesen, w));
            let ok = match (x, y) {
                (Some(x), Some(y)) => {
                    x == y
                        || (x.is_nan() && y.is_nan())
                        || (x - y).abs() <= 1e-12 * (x.abs() + y.abs())
                }
                (None, None) => true,
                _ => false,
            };
            prop_assert!(ok, "`{geschrieben}` bei {w:?}: {x:?} gegen {y:?}");
        }
        Ok(())
    }));
}

/// `faktor * (f2 * w + v2) + v` zusammengefasst zu einem Faktor und einem Versatz: gleich bis auf
/// Rundung im Maßstab der Summanden (bei Auslöschung steht die Rundung im Verhältnis zu ihnen,
/// nicht zum Ergebnis).
#[test]
fn umrechnungen_zusammenfassen() {
    let faktor = || prop::sample::select(vec![1e-3, 25.4, 1e3, 0.5, 2.0, -1.0, 1.8, 1e-9]);
    let versatz = || prop::sample::select(vec![0.0, 273.15, -32.0, -273.15, 459.67]);
    let strategie = (
        belegungswert(),
        (faktor(), versatz()),
        (faktor(), versatz()),
    );
    melde(runner(3000).run(&strategie, |(w, (f2, v2), (f1, v1))| {
        let innen = Ausdruck::Umgerechnet {
            innen: Box::new(Ausdruck::Zahl(w)),
            faktor: f2,
            versatz: v2,
        };
        let aussen = crate::ausdruck::umgerechnet(innen.clone(), f1, v1);
        let soll = f1 * (f2 * w + v2) + v1;
        let ist = aussen.wert(&|_: GroesseId| None).unwrap();
        let masse = (f1 * f2 * w).abs() + (f1 * v2).abs() + v1.abs() + 1e-290;
        prop_assert!(
            !ist.is_finite() || (ist - soll).abs() <= 16.0 * f64::EPSILON * masse,
            "{ist} gegen {soll}"
        );
        Ok(())
    }));
}

/// Gezielt: `-0.0` bleibt durch eine Umrechnung ohne Versatz `-0.0` (`-0.0 + 0.0` wäre `+0.0`),
/// so wie im Programm; sonst ist `1/(0.001*sqrt(-x))` bei `x = 0` einmal `-inf`, einmal `inf`.
#[test]
fn umrechnung_ohne_versatz_erhaelt_vorzeichen_der_null() {
    let wurzel = Ausdruck::Fkt(
        F::Sqrt,
        Box::new(Ausdruck::Neg(Box::new(Ausdruck::Groesse(id(0))))),
    );
    let a = Ausdruck::Div(
        Box::new(Ausdruck::Zahl(1.0)),
        Box::new(Ausdruck::Umgerechnet {
            innen: Box::new(wurzel),
            faktor: 1e-3,
            versatz: 0.0,
        }),
    );
    let w = [0.0; 3];
    let index: HashMap<GroesseId, usize> = (0..NAMEN.len()).map(|i| (id(i), i)).collect();
    let ist = Programm::aus(&a, &index).unwrap().wert(&w, &mut Vec::new());
    assert_eq!(ist, Some(f64::NEG_INFINITY));
    assert_eq!(wert_mit(&a, &w), ist);
}
