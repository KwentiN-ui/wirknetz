//! Großes erzeugtes Modell: Kette aus Ringen mit je drei Gleichungs-Blöcken.
//!
//! Ring `i` hat die Größen `x_i`, `y_i`, `z_i` und hängt über `x_(i-1)` am vorigen Ring:
//! ```text
//! y_i * z_i   = 2 * x_(i-1)
//! z_i         = y_i + x_i
//! 2 * x_i * y_i = z_i
//! ```
//! Bei `x_(i-1) = 1` ist `x_i = 1`, `y_i = 1`, `z_i = 2`. Die Frage kennt `x_100` und sucht `x_166`;
//! ihr Ausschnitt sind die Ringe 101 bis 166, also 198 Blöcke, unabhängig von der Länge
//! der Kette. Zeiten mit `cargo test --release --test gross -- --nocapture`.
#![expect(
    clippy::unwrap_used,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use wirknetz_kern::{Belegung, Frage, Modell, ModellBauer, Ort, Struktur, lies_modell};
use wirknetz_kern::{Bereich, Groesse, Inhalt, ausdruck};

const BEKANNT_RING: usize = 100;
const GESUCHT_RING: usize = 166;

fn kette_als_text(ringe: usize) -> String {
    let mut text = String::from("quantity x0 [1] 0..\n");
    for i in 1..=ringe {
        let p = i - 1;
        writeln!(
            text,
            "quantity x{i} [1] 0..\nquantity y{i} [1] 0..\nquantity z{i} [1] 0.."
        )
        .unwrap();
        writeln!(text, "block R{i}a: y{i}*z{i} = 2*x{p}").unwrap();
        writeln!(text, "block R{i}b: z{i} = y{i} + x{i}").unwrap();
        writeln!(text, "block R{i}c: 2*x{i}*y{i} = z{i}").unwrap();
    }
    text
}

fn kette_ueber_bauer(ringe: usize) -> Modell {
    let mut bauer = ModellBauer::neu();
    let positiv = |g: Groesse| g.mit_bereich(Bereich::ab(0.0).unwrap());
    bauer.groesse(positiv(Groesse::neu("x0", "1"))).unwrap();
    for i in 1..=ringe {
        let p = i - 1;
        for n in ["x", "y", "z"] {
            bauer
                .groesse(positiv(Groesse::neu(format!("{n}{i}"), "1")))
                .unwrap();
        }
        for (name, links, rechts) in [
            (format!("R{i}a"), format!("y{i}*z{i}"), format!("2*x{p}")),
            (format!("R{i}b"), format!("z{i}"), format!("y{i} + x{i}")),
            (format!("R{i}c"), format!("2*x{i}*y{i}"), format!("z{i}")),
        ] {
            let finde = |n: &str| bauer.groesse_id(n);
            let inhalt = Inhalt::Gleichung {
                links: ausdruck::lies(&links, &finde).unwrap(),
                rechts: ausdruck::lies(&rechts, &finde).unwrap(),
            };
            bauer.block(name, inhalt).unwrap();
        }
    }
    bauer.fertig()
}

struct Messung {
    bloecke: usize,
    aufbau: Duration,
    struktur: Duration,
    pruefen: Duration,
    rechnen: Duration,
    ausschnitt: usize,
    besucht: usize,
    groesster_teil: usize,
}

fn miss(modell: &Modell, aufbau: Duration) -> Messung {
    let t = Instant::now();
    let struktur = Struktur::neu(modell);
    let zeit_struktur = t.elapsed();

    let x = |i: usize| modell.groesse_id(&format!("x{i}")).unwrap();
    let frage = Frage::neu(vec![x(BEKANNT_RING)], vec![x(GESUCHT_RING)]);
    let t = Instant::now();
    let geprueft = struktur.pruefe(&frage).unwrap();
    let zeit_pruefen = t.elapsed();

    let mut belegung = Belegung::neu();
    for g in geprueft.groessen_im_ausschnitt() {
        let start = if modell.name(g).unwrap().starts_with('z') {
            2.2
        } else {
            1.1
        };
        belegung.setze(g, start);
    }
    belegung.setze(x(BEKANNT_RING), 1.0);
    let t = Instant::now();
    let loesung = Ort::neu(&geprueft, &belegung).unwrap().loese().unwrap();
    let zeit_rechnen = t.elapsed();

    let wert = loesung.wert(x(GESUCHT_RING)).unwrap();
    assert!((wert - 1.0).abs() < 1e-10, "x{GESUCHT_RING} = {wert}");
    assert!(
        loesung
            .exponent(x(GESUCHT_RING), x(BEKANNT_RING))
            .unwrap()
            .is_finite()
    );

    Messung {
        bloecke: modell.bloecke().len(),
        aufbau,
        struktur: zeit_struktur,
        pruefen: zeit_pruefen,
        rechnen: zeit_rechnen,
        ausschnitt: geprueft.anzahl_bloecke(),
        besucht: geprueft.besuchte_nachbarn(),
        groesster_teil: geprueft
            .teile()
            .iter()
            .map(wirknetz_kern::Teil::len)
            .max()
            .unwrap(),
    }
}

fn zeige(m: &Messung) {
    println!(
        "{:>7} Blöcke: Aufbau {:>9.2?}, Struktur {:>9.2?}, Frage prüfen {:>9.2?}, Rechnen {:>9.2?}, \
         Ausschnitt {} Blöcke, {} Nachbarschaften gelesen",
        m.bloecke, m.aufbau, m.struktur, m.pruefen, m.rechnen, m.ausschnitt, m.besucht
    );
}

#[test]
fn ausschnitt_kostet_nicht_mit_der_modellgroesse() {
    // 333 Ringe = 999 Blöcke, 33 334 Ringe = 100 002 Blöcke.
    let t = Instant::now();
    let klein = lies_modell(&kette_als_text(333)).unwrap();
    let klein = miss(&klein, t.elapsed());
    let t = Instant::now();
    let gross = lies_modell(&kette_als_text(33_334)).unwrap();
    let gross = miss(&gross, t.elapsed());
    zeige(&klein);
    zeige(&gross);

    assert_eq!(klein.ausschnitt, 198);
    assert_eq!(gross.ausschnitt, 198);
    assert_eq!(klein.groesster_teil, 3);
    // Belegt, dass die Prüfung der Frage nicht mit dem Modell wächst:
    // dieselbe Zahl gelesener Nachbarschaften bei 1 000 und 100 000 Blöcken.
    assert_eq!(klein.besucht, gross.besucht);
}

#[test]
fn bauer_und_leser_ergeben_dasselbe() {
    let gelesen = lies_modell(&kette_als_text(400)).unwrap();
    let gebaut = kette_ueber_bauer(400);
    assert_eq!(gelesen.bloecke().len(), gebaut.bloecke().len());
    let a = miss(&gelesen, Duration::ZERO);
    let b = miss(&gebaut, Duration::ZERO);
    assert_eq!((a.ausschnitt, a.besucht), (b.ausschnitt, b.besucht));
}
