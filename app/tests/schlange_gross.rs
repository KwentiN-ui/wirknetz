//! Messung: Wie viele Rechnungen laufen, wenn am Schieber über einem großen Modell gezogen
//! wird? Ohne Schlange liefe jede Anfrage (60 je Sekunde Ziehen); mit [`Schlange`] läuft
//! höchstens eine, dazu wartet die neueste. Läuft nur auf Wunsch:
//! `cargo test -p app --release --test schlange_gross -- --ignored --nocapture`.

#![expect(clippy::unwrap_used, reason = "Messung")]

use std::fmt::Write as _;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use app::arbeit::Schlange;
use dienst::{Bestand, Quelle};
use protokoll::{Eintrag, Frage, GroesseName, ModellName, Rolle};

/// Kette wie `kern/tests/gross.rs`: je Ring drei Blöcke.
fn kette(ringe: usize) -> String {
    let mut text = String::from("quantity x0 [1] 0..\n");
    for i in 1..=ringe {
        let p = i - 1;
        writeln!(
            text,
            "quantity x{i} [1]\nquantity y{i} [1]\nquantity z{i} [1]"
        )
        .unwrap();
        writeln!(text, "block R{i}a: y{i}*z{i} = 2*x{p}").unwrap();
        writeln!(text, "block R{i}b: z{i} = y{i} + x{i}").unwrap();
        writeln!(text, "block R{i}c: 2*x{i}*y{i} = z{i}").unwrap();
    }
    text
}

fn frage(wert: f64, gesucht: usize) -> Frage {
    let mut f = Frage::leer(ModellName::neu("kette"));
    f.groessen = vec![
        Eintrag {
            groesse: GroesseName::neu("x0"),
            rolle: Rolle::Bekannt(format!("{wert}")),
        },
        Eintrag {
            groesse: GroesseName::neu(format!("x{gesucht}")),
            rolle: Rolle::Gesucht,
        },
    ];
    f
}

#[test]
#[ignore = "Messung, dauert"]
fn ziehen_ueber_grossem_modell() {
    for ringe in [3_334_usize, 33_334] {
        let bestand = std::sync::Arc::new(Bestand::aus_quellen([(
            ModellName::neu("kette"),
            Quelle::Text(kette(ringe)),
        )]));
        let t = Instant::now();
        let a = bestand.frage(&frage(1.0, ringe));
        let einzeln = t.elapsed();
        assert!(a.is_ok(), "{a:?}");

        // Eine Sekunde Ziehen: alle 16 ms eine neue Stellung (60 Anfragen).
        let schlange = Schlange::<f64>::default();
        let (fertig_tx, fertig_rx) = mpsc::channel::<f64>();
        let rechne = |k: f64| {
            let (b, tx) = (std::sync::Arc::clone(&bestand), fertig_tx.clone());
            std::thread::spawn(move || {
                let _ = b.frage(&frage(k, ringe));
                tx.send(k).unwrap();
            });
        };
        let mut gerechnet = Vec::new();
        let start = Instant::now();
        let anfragen = 60;
        for i in 0..anfragen {
            let k = 1.0 + f64::from(i) / 60.0;
            if let Some(k) = schlange.anfrage(k) {
                rechne(k);
            }
            let bis = start + Duration::from_millis(16 * (u64::from(i) + 1));
            while let Ok(k) = fertig_rx.recv_timeout(bis.saturating_duration_since(Instant::now()))
            {
                gerechnet.push(k);
                if let Some(n) = schlange.fertig() {
                    rechne(n);
                }
            }
        }
        let losgelassen = Instant::now();
        while schlange.laeuft() {
            let k = fertig_rx.recv().unwrap();
            gerechnet.push(k);
            if let Some(n) = schlange.fertig() {
                rechne(n);
            }
        }
        let nachlauf = losgelassen.elapsed();
        let letzte = gerechnet.last().copied().unwrap_or_default();
        println!(
            "{} Blöcke: eine Antwort {einzeln:?}; {anfragen} Anfragen beim Ziehen, {} gerechnet, letzte Stellung {letzte:.4} (soll {:.4}), nach dem Loslassen noch {nachlauf:?}; ohne Schlange wären es {:?}",
            ringe * 3,
            gerechnet.len(),
            1.0 + 59.0 / 60.0,
            einzeln * anfragen,
        );
        assert!(
            (letzte - (1.0 + 59.0 / 60.0)).abs() < 1e-12,
            "die neueste Stellung zählt"
        );
        assert!(gerechnet.len() <= anfragen as usize);
    }
}
