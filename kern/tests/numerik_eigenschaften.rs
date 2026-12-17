//! Vergleichstests für die Numerik des Lösers an den Modellen des Repositorys: dieselbe Größe
//! auf zwei Wegen gerechnet, mit zufällig gestreuten bekannten Werten in der Nähe des
//! Arbeitspunkts jeder gespeicherten Frage.
//!
//! 5. Der Einfluss der Lösung (`Loesung::einfluss`, adjungiert gerechnet) gegen den
//!    Differenzenquotienten aus zwei neuen Lösungen bei leicht verschobenem bekannten Wert.
//! 6. Dasselbe für Fragen mit Verläufen (vorwärts gerechnet), in kleinerem Umfang.
//! 7. Die gelöste Belegung erfüllt jede Gleichung des Modells, mit `Ausdruck::wert`
//!    unabhängig vom Löser nachgerechnet, innerhalb der Schranke, die der Löser verspricht.
//!
//! Die Fallzahl ist klein und der Startwert fest, damit die CI schnell und stabil bleibt.
//! Von Hand: `WN_FAELLE=2000 cargo test -p wirknetz-kern --release --test numerik_eigenschaften`
//! (`WN_STARTWERT=…` wählt einen anderen Startwert, `WN_FAELLE_VERLAUF` die Fallzahl für
//! Verläufe). Was ein solcher Lauf findet, gehört als gezielter Test in diese Datei.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "Tests: Abbruch bei verletzter Annahme; Formelzeichen wie im Modell; die größte \
              Abweichung wird als Ganzzahl in Billionstel gemerkt, nie negativ und klein"
)]

use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use proptest::prelude::*;
use proptest::test_runner::{Config, RngAlgorithm, RngSeed, TestRunner};
use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{
    Ausdruck, Belegung, Blockkennung, GepruefteFrage, Groesse, GroesseId, Inhalt, Loesung, Modell,
    Ort, Struktur, Wirkform,
};

/// Eine gespeicherte Frage eines Modells, geprüft, mit ihrem Arbeitspunkt.
struct Fall {
    name: String,
    modell: &'static Modell,
    frage: &'static GepruefteFrage<'static>,
    belegung: Belegung,
    bekannt: Vec<GroesseId>,
    ziele: Vec<GroesseId>,
    verlauf: bool,
}

fn faelle_aller_modelle() -> &'static [Fall] {
    static FAELLE: OnceLock<Vec<Fall>> = OnceLock::new();
    FAELLE.get_or_init(|| {
        let wurzel = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut dateien = Vec::new();
        for ordner in ["modelle", "pruefung/modelle"] {
            for eintrag in std::fs::read_dir(wurzel.join(ordner)).unwrap() {
                let pfad = eintrag.unwrap().path();
                if pfad.extension().is_some_and(|e| e == "wn") {
                    dateien.push(pfad);
                }
            }
        }
        dateien.sort();
        let mut aus = Vec::new();
        for pfad in dateien {
            let text = std::fs::read_to_string(&pfad).unwrap();
            let Some(modell) = Quelltext::lies(&text).modell().modell else {
                continue;
            };
            let modell: &'static Modell = Box::leak(Box::new(modell));
            let struktur: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(modell)));
            for frage in modell.fragen() {
                let Some(stellung) = frage.stellung() else {
                    continue;
                };
                let Ok(geprueft) = struktur.pruefe(stellung.frage()) else {
                    continue;
                };
                let geprueft: &'static GepruefteFrage<'static> = Box::leak(Box::new(geprueft));
                let datei = pfad.file_name().unwrap().to_string_lossy();
                aus.push(Fall {
                    name: format!("{datei}: {}", frage.name()),
                    modell,
                    frage: geprueft,
                    belegung: stellung.belegung().clone(),
                    bekannt: geprueft.bekannt().to_vec(),
                    ziele: geprueft.ziele().to_vec(),
                    verlauf: !geprueft.bedarf().is_empty(),
                });
            }
        }
        aus
    })
}

fn loese(fall: &Fall, belegung: &Belegung) -> Option<Loesung<'static, 'static>> {
    Ort::neu(fall.frage, belegung).and_then(Ort::loese).ok()
}

/// Die Belegung des Arbeitspunkts, jeder bekannte Wert mit `exp(breite * s)` multipliziert,
/// `s` aus `streuung` in -1..1: Werte in der Nähe des Punkts, Vorzeichen bleiben.
fn gestreut(fall: &Fall, breite: f64, streuung: &[f64]) -> Belegung {
    let mut b = fall.belegung.clone();
    for (g, s) in fall.bekannt.iter().zip(streuung.iter().cycle()) {
        if let Some(w) = b.wert(*g) {
            b.setze(*g, w * (breite * s).exp());
        }
    }
    b
}

/// Welche Fälle, Zeilen und Segmente am Ort gelten: ein Wechsel ist ein Sprung der Lösung,
/// kein glatter Verlauf, und für den Differenzenquotienten nicht vergleichbar.
fn diskret(l: &Loesung<'_, '_>) -> String {
    format!("{:?} {:?} {:?}", l.faelle(), l.segmente(), l.ort().wahlen())
}

/// `d ln z / d ln x` aus dem Einfluss in seiner Form (Größen mit Vorzeichen mal ihrem Wert).
fn elastizitaet(l: &Loesung<'_, '_>, z: GroesseId, x: GroesseId) -> Option<f64> {
    let e = l.einfluss(z, x)?;
    let (wz, wx) = (l.wert(z)?, l.wert(x)?);
    Some(match e.form() {
        Wirkform::Exponent => e.wert(),
        Wirkform::RelativJeEinheit => e.wert() * wx,
        Wirkform::EinheitenJeRelativ => e.wert() / wz,
        Wirkform::Steigung => e.wert() * wx / wz,
    })
}

fn runner(standard: u32, name: &str) -> TestRunner {
    let faelle = std::env::var(name)
        .or_else(|_| std::env::var("WN_FAELLE"))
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
        max_shrink_iters: 0,
        ..Config::default()
    })
}

fn melde(ergebnis: Result<(), proptest::test_runner::TestError<impl std::fmt::Debug>>) {
    if let Err(fehler) = ergebnis {
        panic!("{fehler}");
    }
}

/// Zähler eines Tests: Wie viele Vergleiche gelaufen sind und wie viele aus welchem Grund
/// ausgenommen wurden. Jeder Test hat seine eigenen, die Tests laufen nebeneinander.
struct Zaehler {
    getestet: AtomicUsize,
    ohne_loesung: AtomicUsize,
    einfluss_offen: AtomicUsize,
    sprung: AtomicUsize,
    null_oder_fehlt: AtomicUsize,
    groesste_abweichung: AtomicUsize,
}

impl Zaehler {
    const fn neu() -> Self {
        Self {
            getestet: AtomicUsize::new(0),
            ohne_loesung: AtomicUsize::new(0),
            einfluss_offen: AtomicUsize::new(0),
            sprung: AtomicUsize::new(0),
            null_oder_fehlt: AtomicUsize::new(0),
            groesste_abweichung: AtomicUsize::new(0),
        }
    }

    fn zaehle(feld: &AtomicUsize) {
        feld.fetch_add(1, Ordering::Relaxed);
    }

    fn lies(feld: &AtomicUsize) -> usize {
        feld.load(Ordering::Relaxed)
    }
}

static PUNKT: Zaehler = Zaehler::neu();
static VERLAEUFE: Zaehler = Zaehler::neu();
static RESTE: Zaehler = Zaehler::neu();

/// Relative Schrittweite des Differenzenquotienten. Die Lösung ist auf etwa 1e-12 genau
/// (Toleranz 1e-13 des Lösers, verstärkt um die Kondition), der Quotient daher auf
/// `1e-12 / delta` = 1e-8; der Abbruchfehler ist `delta^2 * dritte Ableitung` = 1e-8 mal
/// Größenordnung 1.
const DELTA: f64 = 1e-4;

/// Bei Verläufen löst der Feldlöser auf etwa 1e-8 genau (Fehlerschätzer des Netzes); der
/// Quotient braucht deshalb eine größere Schrittweite: Rundung 1e-8 / 0,02 = 5e-7, der
/// Abbruchfehler fällt mit Richardson auf `delta^4` (1,6e-7 mal Größenordnung 1).
const DELTA_VERLAUF: f64 = 0.05;

/// Prüft den Einfluss jedes Ziels nach einer bekannten Größe gegen den Quotienten.
fn pruefe_einfluss(
    zaehler: &Zaehler,
    fall: &Fall,
    breite: f64,
    streuung: &[f64],
    wahl: usize,
) -> Result<(), TestCaseError> {
    let Some(&x) = fall.bekannt.get(wahl % fall.bekannt.len().max(1)) else {
        return Ok(());
    };
    let basis = gestreut(fall, breite, streuung);
    let Some(l0) = loese(fall, &basis) else {
        Zaehler::zaehle(&zaehler.ohne_loesung);
        return Ok(());
    };
    if l0.einfluss_offen() {
        // Der Kern meldet selbst, dass der Einfluss hier nicht bestimmt ist.
        Zaehler::zaehle(&zaehler.einfluss_offen);
        return Ok(());
    }
    let Some(x0) = basis.wert(x).filter(|w| *w != 0.0 && w.is_finite()) else {
        Zaehler::zaehle(&zaehler.null_oder_fehlt);
        return Ok(());
    };
    // Zwei Schrittweiten, `DELTA` und die Hälfte: bei einer glatten Lösung stimmen beide
    // Quotienten bis auf den Abbruchfehler überein, springt die Lösung (eine andere Wurzel
    // bei mehreren, ein Fall, der nicht in den Wahlen steht), nicht.
    let delta0 = if fall.verlauf { DELTA_VERLAUF } else { DELTA };
    let schritte = [delta0, delta0 / 2.0];
    let mut paare = Vec::new();
    for delta in schritte {
        let mut plus = basis.clone();
        plus.setze(x, x0 * (1.0 + delta));
        let mut minus = basis.clone();
        minus.setze(x, x0 * (1.0 - delta));
        let (Some(lp), Some(lm)) = (loese(fall, &plus), loese(fall, &minus)) else {
            Zaehler::zaehle(&zaehler.ohne_loesung);
            return Ok(());
        };
        if diskret(&l0) != diskret(&lp) || diskret(&l0) != diskret(&lm) {
            Zaehler::zaehle(&zaehler.sprung);
            return Ok(());
        }
        paare.push((delta, lp, lm));
    }
    for &z in &fall.ziele {
        let (Some(z0), Some(e)) = (l0.wert(z), elastizitaet(&l0, z, x)) else {
            Zaehler::zaehle(&zaehler.null_oder_fehlt);
            continue;
        };
        if z0 == 0.0 || !z0.is_finite() {
            Zaehler::zaehle(&zaehler.null_oder_fehlt);
            continue;
        }
        let quotienten: Option<Vec<f64>> = paare
            .iter()
            .map(|(delta, lp, lm)| {
                let (zp, zm) = (lp.wert(z)?, lm.wert(z)?);
                let ln_x = (1.0 + delta).ln() - (1.0 - delta).ln();
                let ln_z = if zp * zm > 0.0 {
                    (zp / zm).ln()
                } else {
                    (zp - zm) / z0
                };
                Some(ln_z / ln_x)
            })
            .collect();
        let Some([q1, q2]) = quotienten.as_deref() else {
            Zaehler::zaehle(&zaehler.null_oder_fehlt);
            continue;
        };
        if (q1 - q2).abs() > 1e-4 * (1.0 + q2.abs()) {
            Zaehler::zaehle(&zaehler.sprung);
            continue;
        }
        Zaehler::zaehle(&zaehler.getestet);
        // Richardson: der Abbruchfehler (`delta^2`) fällt heraus, es bleibt die Rundung der
        // Lösung geteilt durch die Schrittweite.
        let q = (4.0 * q2 - q1) / 3.0;
        let abweichung = (e - q).abs() / (1.0 + e.abs());
        zaehler
            .groesste_abweichung
            .fetch_max((abweichung * 1e12) as usize, Ordering::Relaxed);
        prop_assert!(
            abweichung <= if fall.verlauf { 1e-4 } else { 1e-6 },
            "{}: d ln {} / d ln {}: Einfluss {e} gegen Quotient {q} (Breite {breite}, bekannt {:?})",
            fall.name,
            fall.modell.groesse(z).map_or("?", |g| g.name()),
            fall.modell.groesse(x).map_or("?", |g| g.name()),
            fall.bekannt
                .iter()
                .map(|g| (
                    fall.modell.groesse(*g).map_or("?", |g| g.name()),
                    basis.wert(*g)
                ))
                .collect::<Vec<_>>(),
        );
    }
    Ok(())
}

fn strategie_einfluss(verlauf: bool) -> impl Strategy<Value = (usize, f64, Vec<f64>, usize)> {
    let n = faelle_aller_modelle()
        .iter()
        .filter(|f| f.verlauf == verlauf && !f.bekannt.is_empty() && !f.ziele.is_empty())
        .count();
    (
        0..n.max(1),
        prop::sample::select(vec![0.0, 0.02, 0.1, 0.3]),
        prop::collection::vec(-1.0f64..1.0, 40),
        0usize..64,
    )
}

fn nur(verlauf: bool) -> Vec<&'static Fall> {
    faelle_aller_modelle()
        .iter()
        .filter(|f| f.verlauf == verlauf && !f.bekannt.is_empty() && !f.ziele.is_empty())
        .collect()
}

fn einfluss_gegen_quotient(
    z: &Zaehler,
    verlauf: bool,
    standard: u32,
    name: &str,
    mindestens: usize,
) {
    let faelle = nur(verlauf);
    assert!(!faelle.is_empty());
    melde(
        runner(standard, name).run(&strategie_einfluss(verlauf), |(i, breite, s, wahl)| {
            faelle
                .get(i % faelle.len())
                .map_or(Ok(()), |fall| pruefe_einfluss(z, fall, breite, &s, wahl))
        }),
    );
    let getestet = Zaehler::lies(&z.getestet);
    eprintln!(
        "Einfluss ({}): {getestet} Paare verglichen, größte Abweichung {:.2e}; ausgenommen: {} ohne Lösung, {} Einfluss offen (vom Kern gemeldet), {} Sprung (Fall, Segment oder Wahl wechselt, oder die Lösung springt), {} Wert null oder fehlt",
        if verlauf { "Verläufe" } else { "Punkt" },
        Zaehler::lies(&z.groesste_abweichung) as f64 * 1e-12,
        Zaehler::lies(&z.ohne_loesung),
        Zaehler::lies(&z.einfluss_offen),
        Zaehler::lies(&z.sprung),
        Zaehler::lies(&z.null_oder_fehlt),
    );
    // Nicht stillschweigend alles ausnehmen.
    assert!(getestet >= mindestens, "nur {getestet} Paare verglichen");
}

#[test]
fn einfluss_am_punkt_gegen_differenzenquotient() {
    einfluss_gegen_quotient(&PUNKT, false, 60, "WN_FAELLE", 60);
}

/// Fragen mit Verläufen (Feldlöser, Einfluss vorwärts): wenige Fälle, ein Lösen ist teuer.
#[test]
fn einfluss_mit_verlaeufen_gegen_differenzenquotient() {
    einfluss_gegen_quotient(&VERLAEUFE, true, 3, "WN_FAELLE_VERLAUF", 5);
}

// ---------------------------------------------------------------------------------------
// 7. Die Lösung erfüllt die Gleichungen
// ---------------------------------------------------------------------------------------

/// Größenordnung einer Seite: Summe der Beträge der Summanden, Produkt der Beträge bei
/// Produkten. Unabhängig vom Löser nachgebaut; sie misst die Seite auch dann, wenn sich große
/// Summanden fast aufheben.
fn betrag(a: &Ausdruck, wert: &dyn Fn(GroesseId) -> Option<f64>) -> Option<f64> {
    Some(match a {
        Ausdruck::Neg(x) => betrag(x, wert)?,
        Ausdruck::Add(x, y) | Ausdruck::Sub(x, y) => betrag(x, wert)? + betrag(y, wert)?,
        Ausdruck::Mul(x, y) => betrag(x, wert)? * betrag(y, wert)?,
        Ausdruck::Div(x, y) => betrag(x, wert)? / betrag(y, wert)?,
        Ausdruck::Pot(x, y) => betrag(x, wert)?.powf(y.wert(&wert)?),
        Ausdruck::Umgerechnet {
            innen,
            faktor,
            versatz,
        } => faktor.abs() * betrag(innen, wert)? + versatz.abs(),
        andere => andere.wert(&wert)?.abs(),
    })
}

/// Jede Gleichung der Teile, mit `Ausdruck::wert` an der gelösten Belegung nachgerechnet.
/// Der Löser verspricht einen skalierten Rest unter `1e-13` oder im Rundungsrauschen
/// (`4 u (b_l + b_r) / skala`), und mit mehr Spielraum, wenn kein Abstieg mehr geht, unter
/// `1e-10` oder `64 u ...`: Geprüft wird die weite Schranke, gezählt, wie viele die enge
/// erreichen.
fn pruefe_reste(fall: &Fall, breite: f64, streuung: &[f64]) -> Result<(), TestCaseError> {
    let Some(los) = loese(fall, &gestreut(fall, breite, streuung)) else {
        Zaehler::zaehle(&RESTE.ohne_loesung);
        return Ok(());
    };
    let wert = |g: GroesseId| los.wert(g);
    for teil in fall.frage.teile() {
        for block in teil.bloecke() {
            let Blockkennung::Modell(b) = block else {
                Zaehler::zaehle(&RESTE.einfluss_offen);
                continue;
            };
            let Some(Inhalt::Gleichung { links, rechts }) =
                fall.modell.block(b).map(wirknetz_kern::Block::inhalt)
            else {
                Zaehler::zaehle(&RESTE.einfluss_offen);
                continue;
            };
            let (Some(l), Some(r), Some(bl), Some(br)) = (
                links.wert(&wert),
                rechts.wert(&wert),
                betrag(links, &wert),
                betrag(rechts, &wert),
            ) else {
                Zaehler::zaehle(&RESTE.null_oder_fehlt);
                continue;
            };
            Zaehler::zaehle(&RESTE.getestet);
            let skala = bl.max(br).max(l.abs()).max(r.abs()).max(f64::MIN_POSITIVE);
            let rauschen = f64::EPSILON * (bl + br) / skala;
            // Der skalierte Rest folgt aus beiden Formen, die der Löser misst (`ln(l/r)` bei
            // gleichem Vorzeichen, sonst `(l - r) / skala`): `|l - r| / skala <= |ln(l/r)|`.
            let rest = ((l - r) / skala).abs();
            if rest < 1e-13_f64.max(4.0 * rauschen) {
                Zaehler::zaehle(&RESTE.sprung);
            }
            prop_assert!(
                rest < 1e-10_f64.max(64.0 * rauschen),
                "{}: Block {}: links {l:e}, rechts {r:e}, Rest {rest:e} (Rauschen {rauschen:e})",
                fall.name,
                fall.modell.block(b).map_or("?", |b| b.name()),
            );
        }
    }
    Ok(())
}

#[test]
fn geloeste_belegung_erfuellt_die_gleichungen() {
    let faelle: Vec<&Fall> = faelle_aller_modelle()
        .iter()
        .filter(|f| !f.verlauf)
        .collect();
    let strategie = (
        0..faelle.len(),
        prop::sample::select(vec![0.0, 0.02, 0.1, 0.3]),
        prop::collection::vec(-1.0f64..1.0, 40),
    );
    melde(runner(80, "WN_FAELLE").run(&strategie, |(i, breite, s)| {
        pruefe_reste(faelle[i], breite, &s)
    }));
    // Hier zählt `einfluss_offen` die Blöcke ohne Gleichung, `null_oder_fehlt` gleichungen ohne
    // Werte und `sprung` die Gleichungen unter der engen Schranke.
    let (gleichungen, streng) = (Zaehler::lies(&RESTE.getestet), Zaehler::lies(&RESTE.sprung));
    eprintln!(
        "Reste: {gleichungen} Gleichungen nachgerechnet, {streng} davon unter der engen Schranke; ausgenommen: {} ohne Lösung, {} Blöcke keine Gleichung (Fälle, Kennlinien, Katalogspalten, Zusatzblöcke), {} ohne Werte",
        Zaehler::lies(&RESTE.ohne_loesung),
        Zaehler::lies(&RESTE.einfluss_offen),
        Zaehler::lies(&RESTE.null_oder_fehlt),
    );
    assert!(gleichungen >= 200, "nur {gleichungen} Gleichungen geprüft");
}

static STARTWERT: Zaehler = Zaehler::neu();

/// Ein Startwert für eine Unbekannte macht die Lösung nie schlechter findbar als kein
/// Startwert: Fragen, die ohne Startwert lösbar sind, lösen sich auch mit dem Wert einer
/// zufälligen Unbekannten, mit `exp(±3 s)` verschoben (der Löser setzt ihn in den Bereich).
///
/// Eine andere Lösung als ohne Startwert ist erlaubt (Stoff für "mehrere Lösungen"), sie wird
/// gezählt (`sprung`) und gemeldet.
#[expect(clippy::many_single_char_names, reason = "Formelzeichen wie im Modell")]
fn pruefe_startwert(fall: &Fall, welche: usize, s: f64) -> Result<(), TestCaseError> {
    let Some(ohne) = loese(fall, &fall.belegung) else {
        Zaehler::zaehle(&STARTWERT.ohne_loesung);
        return Ok(());
    };
    let unbekannt: Vec<GroesseId> = fall
        .frage
        .groessen_im_ausschnitt()
        .filter(|g| !fall.bekannt.contains(g))
        // Ein Teil mit gezeichneter Skizze sucht nur vom Startwert aus (Ast-Treue): ein anderer
        // Startwert wählt dort den Ast und ist keine Störung.
        .filter(|&g| {
            !fall.frage.teile().iter().any(|t| {
                t.groessen().any(|x| x == g)
                    && t.groessen()
                        .any(|x| fall.modell.groesse(x).is_some_and(Groesse::ist_ast_treu))
            })
        })
        .collect();
    let Some(&g) = unbekannt.get(welche % unbekannt.len().max(1)) else {
        return Ok(());
    };
    let Some(w) = ohne.wert(g).filter(|w| w.is_finite() && *w != 0.0) else {
        Zaehler::zaehle(&STARTWERT.null_oder_fehlt);
        return Ok(());
    };
    let start = w * (3.0 * s).exp();
    let mut b = fall.belegung.clone();
    b.setze(g, start);
    Zaehler::zaehle(&STARTWERT.getestet);
    let Some(mit) = loese(fall, &b) else {
        let fehler = Ort::neu(fall.frage, &b)
            .and_then(Ort::loese)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        return Err(TestCaseError::fail(format!(
            "{}: keine Lösung mit Startwert {start:e} für {}; ohne Startwert gelöst: {}",
            fall.name,
            fall.modell.groesse(g).map_or("?", |x| x.name()),
            fehler.chars().take(300).collect::<String>()
        )));
    };
    let gleich = fall
        .ziele
        .iter()
        .all(|&z| match (ohne.wert(z), mit.wert(z)) {
            (Some(a), Some(c)) => (a - c).abs() <= 1e-6 * a.abs().max(c.abs()).max(1e-300),
            _ => true,
        });
    if !gleich {
        Zaehler::zaehle(&STARTWERT.sprung);
        eprintln!(
            "andere Lösung: {} mit Startwert {start:e} für {}",
            fall.name,
            fall.modell.groesse(g).map_or("?", |x| x.name())
        );
    }
    Ok(())
}

#[test]
fn startwert_macht_die_loesung_nicht_schlechter_findbar() {
    let faelle: Vec<&Fall> = faelle_aller_modelle()
        .iter()
        .filter(|f| !f.verlauf && !f.bekannt.is_empty())
        .collect();
    let strategie = (0..faelle.len(), 0usize..4096, -1.0f64..1.0);
    melde(runner(120, "WN_FAELLE").run(&strategie, |(i, welche, s)| {
        pruefe_startwert(faelle[i], welche, s)
    }));
    let getestet = Zaehler::lies(&STARTWERT.getestet);
    eprintln!(
        "Startwert: {getestet} Fälle gelöst; ausgenommen: {} ohne Lösung ohne Startwert, {} Wert null oder fehlt; andere Lösung als ohne Startwert: {}",
        Zaehler::lies(&STARTWERT.ohne_loesung),
        Zaehler::lies(&STARTWERT.null_oder_fehlt),
        Zaehler::lies(&STARTWERT.sprung),
    );
    assert!(getestet >= 60, "nur {getestet} Fälle geprüft");
}
