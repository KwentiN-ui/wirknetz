//! Eigenschaftstests der Einheiten gegen eine unabhängige Rechnung: `Bruch` gegen `i128`,
//! die Dimension gelesener Einheitentexte gegen die Rechnung auf den Exponenten, Umrechnung
//! nach SI und zurück.
//!
//! Die Fallzahl ist klein und der Startwert fest, damit die CI schnell und stabil bleibt.
//! Von Hand: `WN_FAELLE=300000 cargo test -p wirknetz-einheit --release eigenschaften`
//! (`WN_STARTWERT=…` wählt einen anderen Startwert).

#![expect(
    clippy::many_single_char_names,
    clippy::cast_precision_loss,
    clippy::float_cmp,
    reason = "Tests: Rechnung wie auf dem Papier; Exponenten sind klein, Versatz ist exakt 0"
)]

use super::*;
use proptest::prelude::*;
use proptest::test_runner::{Config, RngAlgorithm, RngSeed};

fn faelle(standard: u32) -> Config {
    let faelle = std::env::var("WN_FAELLE")
        .ok()
        .and_then(|f| f.parse().ok())
        .unwrap_or(standard);
    let start = std::env::var("WN_STARTWERT")
        .ok()
        .and_then(|f| f.parse().ok())
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    Config {
        cases: faelle,
        rng_algorithm: RngAlgorithm::ChaCha,
        rng_seed: RngSeed::Fixed(start),
        failure_persistence: None,
        max_shrink_iters: 2000,
        ..Config::default()
    }
}

// ---------------------------------------------------------------------------------------
// Bruch
// ---------------------------------------------------------------------------------------

fn ggt128(a: i128, b: i128) -> i128 {
    let (mut a, mut b) = (a.abs(), b.abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// Unabhängig gekürzt: Nenner positiv, `None` bei Nenner 0 oder wenn etwas nicht in `i16` passt.
fn soll(zaehler: i128, nenner: i128) -> Option<(i16, i16)> {
    if nenner == 0 {
        return None;
    }
    let g = ggt128(zaehler, nenner).max(1);
    let vz = if nenner < 0 { -1 } else { 1 };
    Some((
        i16::try_from(zaehler / g * vz).ok()?,
        i16::try_from(nenner / g * vz).ok()?,
    ))
}

fn paar(b: Option<Bruch>) -> Option<(i16, i16)> {
    b.map(|b| (b.zaehler, b.nenner))
}

/// `i64` mit Gewicht auf den Rändern und kleinen Werten.
fn zahl64() -> impl Strategy<Value = i64> {
    prop_oneof![
        3 => any::<i64>(),
        3 => -40_000i64..40_000,
        1 => Just(i64::MIN),
        1 => Just(i64::MAX),
        1 => Just(i64::MIN + 1),
        1 => Just(0i64),
    ]
}

fn bruch() -> impl Strategy<Value = Bruch> {
    (any::<i16>(), any::<i16>()).prop_filter_map("Nenner null", |(z, n)| {
        Bruch::neu(i64::from(z), i64::from(n))
    })
}

proptest! {
    #![proptest_config(faelle(2000))]

    /// 8a: `neu` ist für alle `i64` ohne Panik, gekürzt, mit positivem Nenner, und gleich der
    /// Rechnung in `i128`.
    #[test]
    fn bruch_neu(z in zahl64(), n in zahl64()) {
        let ist = paar(Bruch::neu(z, n));
        prop_assert_eq!(ist, soll(i128::from(z), i128::from(n)), "neu({}, {})", z, n);
        if let Some((zz, nn)) = ist {
            prop_assert!(nn > 0);
            // Wertgleich ohne ggT: zz/nn = z/n, also zz*n = z*nn.
            prop_assert_eq!(i128::from(zz) * i128::from(n), i128::from(z) * i128::from(nn));
            prop_assert!(zz == 0 && nn == 1 || zz != 0 && ggt128(i128::from(zz), i128::from(nn)) == 1);
        }
    }

    /// 8b: `plus` und `mal` sind vertauschbar und gleich der Rechnung in `i128`.
    #[test]
    fn bruch_plus_mal(a in bruch(), b in bruch()) {
        let (z1, n1, z2, n2) = (
            i128::from(a.zaehler), i128::from(a.nenner),
            i128::from(b.zaehler), i128::from(b.nenner),
        );
        prop_assert_eq!(paar(a.plus(b)), paar(b.plus(a)));
        prop_assert_eq!(paar(a.mal(b)), paar(b.mal(a)));
        prop_assert_eq!(paar(a.plus(b)), soll(z1 * n2 + z2 * n1, n1 * n2));
        prop_assert_eq!(paar(a.mal(b)), soll(z1 * z2, n1 * n2));
        // Wert in Gleitkomma passt dazu.
        if let Some(s) = a.plus(b) {
            prop_assert!((s.wert() - (a.wert() + b.wert())).abs() <= 1e-9);
        }
    }

    /// `aus_zahl` paniert für keine Zahl; ein Treffer ist die Zahl, höchstens mit Nenner 12.
    #[test]
    fn bruch_aus_zahl(x in prop_oneof![any::<f64>(), -50.0f64..50.0, Just(f64::NAN), Just(f64::INFINITY)]) {
        if let Some(b) = Bruch::aus_zahl(x) {
            prop_assert!(b.nenner <= 12);
            prop_assert!((b.wert() - x).abs() <= 1e-8 * (1.0 + x.abs()));
        }
    }

    /// Die Dimension von Quotient und Potenz folgt der Rechnung auf den Exponenten.
    #[test]
    fn dimension_rechnen(a in dimension(), b in dimension(), e in bruch()) {
        prop_assert_eq!(a.mal(&b), b.mal(&a));
        prop_assert_eq!(a.durch(&b), b.hoch(Bruch::ganz(-1)).and_then(|k| a.mal(&k)));
        // `None` nur, wenn das Negieren eines Exponenten (-32768) überläuft.
        if let Some(d) = a.durch(&a) {
            prop_assert_eq!(d, Dimension::EINS);
        } else {
            prop_assert!(a.0.iter().any(|b| b.zaehler == i16::MIN));
        }
        if let Some(h) = a.hoch(e) {
            for (x, y) in h.0.iter().zip(&a.0) {
                prop_assert_eq!(paar(Some(*x)), paar(y.mal(e)));
            }
        }
    }
}

fn dimension() -> impl Strategy<Value = Dimension> {
    prop::array::uniform7(bruch()).prop_map(Dimension)
}

// ---------------------------------------------------------------------------------------
// Gelesene Einheitentexte
// ---------------------------------------------------------------------------------------

/// Namen mit ihren Exponenten (kg, m, s, A, K, mol, cd) und Faktor, unabhängig von `NAMEN`
/// aufgeschrieben.
const MODELL: &[(&str, [i64; 7], f64)] = &[
    ("kg", [1, 0, 0, 0, 0, 0, 0], 1.0),
    ("g", [1, 0, 0, 0, 0, 0, 0], 1e-3),
    ("m", [0, 1, 0, 0, 0, 0, 0], 1.0),
    ("mm", [0, 1, 0, 0, 0, 0, 0], 1e-3),
    ("km", [0, 1, 0, 0, 0, 0, 0], 1e3),
    ("s", [0, 0, 1, 0, 0, 0, 0], 1.0),
    ("ms", [0, 0, 1, 0, 0, 0, 0], 1e-3),
    ("min", [0, 0, 1, 0, 0, 0, 0], 60.0),
    ("h", [0, 0, 1, 0, 0, 0, 0], 3600.0),
    ("A", [0, 0, 0, 1, 0, 0, 0], 1.0),
    ("K", [0, 0, 0, 0, 1, 0, 0], 1.0),
    ("mol", [0, 0, 0, 0, 0, 1, 0], 1.0),
    ("cd", [0, 0, 0, 0, 0, 0, 1], 1.0),
    ("N", [1, 1, -2, 0, 0, 0, 0], 1.0),
    ("kN", [1, 1, -2, 0, 0, 0, 0], 1e3),
    ("Pa", [1, -1, -2, 0, 0, 0, 0], 1.0),
    ("MPa", [1, -1, -2, 0, 0, 0, 0], 1e6),
    ("bar", [1, -1, -2, 0, 0, 0, 0], 1e5),
    ("J", [1, 2, -2, 0, 0, 0, 0], 1.0),
    ("Nm", [1, 2, -2, 0, 0, 0, 0], 1.0),
    ("W", [1, 2, -3, 0, 0, 0, 0], 1.0),
    ("kW", [1, 2, -3, 0, 0, 0, 0], 1e3),
    ("Hz", [0, 0, -1, 0, 0, 0, 0], 1.0),
    ("V", [1, 2, -3, -1, 0, 0, 0], 1.0),
    ("Ohm", [1, 2, -3, -2, 0, 0, 0], 1.0),
    ("l", [0, 3, 0, 0, 0, 0, 0], 1e-3),
    ("rad", [0; 7], 1.0),
    ("%", [0; 7], 1e-2),
    ("1", [0; 7], 1.0),
];

/// Ein Exponent als Text und als Bruch (`z/n`).
#[derive(Debug, Clone)]
struct Pot {
    text: String,
    z: i64,
    n: i64,
}

fn potenz() -> impl Strategy<Value = Pot> {
    let ganz = (-4i64..=4).prop_flat_map(|e| {
        let mut v = vec![format!("^{e}")];
        if e < 0 {
            v.push(format!("^({e})"));
        }
        if (2..=3).contains(&e) {
            v.push(["", "", "²", "³"][usize::try_from(e).unwrap_or(0)].to_owned());
        }
        prop::sample::select(v).prop_map(move |text| Pot { text, z: e, n: 1 })
    });
    let bruch = prop::sample::select(vec![
        (1i64, 2i64),
        (-1, 2),
        (3, 2),
        (-3, 2),
        (1, 3),
        (2, 3),
        (-2, 3),
        (4, 3),
        (1, 4),
        (3, 4),
        (-3, 4),
        (5, 4),
    ])
    .prop_map(|(z, n)| Pot {
        text: format!("^({z}/{n})"),
        z,
        n,
    });
    prop_oneof![
        3 => Just(Pot { text: String::new(), z: 1, n: 1 }),
        4 => ganz,
        1 => bruch,
    ]
}

/// Ein Ausdruck: Faktoren mit Rechenzeichen. Ein Faktor ist ein Name oder eine Klammer, beide
/// mit Potenz.
#[derive(Debug, Clone)]
struct Folge {
    /// `true`: durch.
    durch: Vec<bool>,
    faktoren: Vec<Faktor>,
}

#[derive(Debug, Clone)]
enum Kern {
    Name(usize),
    Klammer(Box<Folge>),
}

#[derive(Debug, Clone)]
struct Faktor {
    kern: Kern,
    pot: Pot,
}

fn folge(tiefe: u32) -> BoxedStrategy<Folge> {
    let faktor: BoxedStrategy<Faktor> = if tiefe == 0 {
        (0..MODELL.len(), potenz())
            .prop_map(|(i, pot)| Faktor {
                kern: Kern::Name(i),
                pot,
            })
            .boxed()
    } else {
        prop_oneof![
            4 => (0..MODELL.len(), potenz()).prop_map(|(i, pot)| Faktor { kern: Kern::Name(i), pot }),
            1 => (folge(tiefe - 1), potenz()).prop_map(|(f, pot)| Faktor { kern: Kern::Klammer(Box::new(f)), pot }),
        ]
        .boxed()
    };
    prop::collection::vec((any::<bool>(), faktor), 1..=4)
        .prop_map(|v| {
            let (durch, faktoren) = v.into_iter().unzip();
            Folge { durch, faktoren }
        })
        .boxed()
}

/// Text, Exponenten als Brüche `(z, n)` je Basisgröße, Faktor. Das erste Rechenzeichen
/// (vor dem ersten Faktor) gibt es nicht.
fn schreibe(f: &Folge) -> (String, [(i128, i128); 7], f64) {
    let mut text = String::new();
    let mut e = [(0i128, 1i128); 7];
    let mut faktor = 1.0f64;
    for (i, (durch, fk)) in f.durch.iter().zip(&f.faktoren).enumerate() {
        let (t, e2, f2) = match &fk.kern {
            Kern::Name(k) => {
                let (name, ex, fa) = MODELL[*k];
                (name.to_owned(), ex.map(|x| (i128::from(x), 1i128)), fa)
            }
            Kern::Klammer(inner) => {
                let (t, e, f) = schreibe(inner);
                (format!("({t})"), e, f)
            }
        };
        let p = (i128::from(fk.pot.z), i128::from(fk.pot.n));
        // Name mit Potenz hochnehmen: Exponent mal Potenz.
        let hoch = e2.map(|(z, n)| (z * p.0, n * p.1));
        let fa = f2.powf(fk.pot.z as f64 / fk.pot.n as f64);
        let vorzeichen: i128 = if i > 0 && *durch { -1 } else { 1 };
        if i > 0 {
            text.push_str(if *durch { " / " } else { " * " });
        }
        text.push_str(&t);
        text.push_str(&fk.pot.text);
        for (a, b) in e.iter_mut().zip(hoch) {
            let (z, n) = (a.0 * b.1 + vorzeichen * b.0 * a.1, a.1 * b.1);
            let g = ggt128(z, n).max(1);
            *a = (z / g, n / g);
        }
        faktor *= if vorzeichen < 0 { 1.0 / fa } else { fa };
    }
    (text, e, faktor)
}

proptest! {
    #![proptest_config(faelle(1500))]

    /// 9a: Dimension und Faktor eines gelesenen Textes folgen der Rechnung auf den Exponenten
    /// (`/` ist linksassoziativ, Potenz bindet stärker, Klammern wirken auf alles darin).
    #[test]
    fn gelesene_dimension(f in folge(2)) {
        let (text, soll_e, soll_faktor) = schreibe(&f);
        let einheit = lies(&text).map_err(|e| TestCaseError::fail(format!("{text}: {e:?}")))?;
        for (i, (z, n)) in soll_e.iter().enumerate() {
            let ist = einheit.dimension.0[i];
            let g = ggt128(*z, *n).max(1);
            prop_assert_eq!(
                (i128::from(ist.zaehler), i128::from(ist.nenner)),
                (*z / g, *n / g),
                "{} Basis {}", text, i
            );
        }
        // Läuft der Faktor über oder unter, ist ein Vergleich der Zahlen sinnlos.
        if (1e-250..1e250).contains(&soll_faktor) {
            prop_assert!(
                (einheit.faktor() - soll_faktor).abs() <= 1e-9 * soll_faktor,
                "{}: {} gegen {}", text, einheit.faktor(), soll_faktor
            );
        }
        prop_assert_eq!(einheit.versatz(), 0.0);
    }

    /// 9b: `in_si` und `aus_si` heben sich auf, auch mit Versatz (`°C`).
    #[test]
    fn in_si_aus_si(
        f in folge(1),
        celsius in any::<bool>(),
        x in prop_oneof![-1e9f64..1e9, -1.0f64..1.0, Just(0.0)],
    ) {
        let einheit = if celsius {
            lies("°C").unwrap()
        } else {
            lies(&schreibe(&f).0).unwrap()
        };
        let si = einheit.in_si(x);
        let zurueck = einheit.aus_si(si);
        let schranke = 1e-12 * (x.abs() + (einheit.versatz() / einheit.faktor()).abs()) + 1e-300;
        prop_assert!((zurueck - x).abs() <= schranke, "{} -> {} -> {}", x, si, zurueck);
        // Umrechnung in sich selbst ist die Identität.
        let u = einheit.nach(&einheit).unwrap();
        prop_assert!((u.wert(x) - x).abs() <= schranke);
    }
}
