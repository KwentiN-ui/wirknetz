//! K9 A3 im Dienst: Eine Frage ohne Spanne geht an das stationäre Modell, eine mit
//! `spanne` an das zeitliche. Was es nur mit Zeitspanne gibt, sagt die Meldung.
#![expect(
    clippy::unwrap_used,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use dienst::{Bestand, Quelle};
use protokoll::{
    Bereichsangabe, DateiPfad, Eintrag, Frage, FrageFehler, GroesseName, ModellName, Rolle,
};

const ZEIT: &str = "domain Time [s] de \"Zeit\" en \"time\"\n";

const MECH: &str = r#"import "time.wn": Time
connector Flange
    quantity s(Time) [mm] .. "Weg"
    flow     F(Time) [N]     "Kraft"
end
component Fixed
    port a: Flange "a"
    quantity s0 [mm] .. "s0"
    block Position: a.s = s0
end
component Spring
    port a: Flange "a"
    port b: Flange "b"
    quantity c [N/mm] "c"
    block Balance: a.F + b.F = 0
    block Hooke:   b.F = c*(b.s - a.s)
end
component Damper
    port a: Flange "a"
    port b: Flange "b"
    quantity d [N*s/m] 0.. "d"
    block Balance: a.F + b.F = 0
    block Damping: b.F = d*(der(b.s) - der(a.s))
end
component Force
    port a: Flange "a"
    quantity F [N] .. "F"
    block Load: a.F = -F
end
component Mass
    port a: Flange "a"
    quantity m [kg] "m"
    quantity s_0 [mm] .. "s0"
    quantity v_0 [m/s] .. "v0"
    block Newton: m*der(a.s, 2) = a.F
    block Startlage: a.s(0) = s_0
    block Startgeschwindigkeit: der(a.s)(0) = v_0
end
"#;

const SCHWINGER: &str = r#"
import "mech.wn": *
part wall: Fixed
part k: Spring (a = wall.a)
part dd: Damper (a = wall.a, b = k.b)
part m1: Mass (a = k.b)
part pull: Force (a = k.b)
quantity s_max [mm] .. "größter Weg"
block Max: s_max = max(k.b.s)
"#;

fn bestand() -> Bestand {
    Bestand::aus_dateien([
        (
            DateiPfad::neu("time.wn").unwrap(),
            Quelle::Text(ZEIT.to_owned()),
        ),
        (
            DateiPfad::neu("mech.wn").unwrap(),
            Quelle::Text(MECH.to_owned()),
        ),
        (
            DateiPfad::neu("schwinger.wn").unwrap(),
            Quelle::Text(SCHWINGER.to_owned()),
        ),
    ])
}

fn frage(gesucht: &str, spanne: Option<(&str, &str)>) -> Frage {
    let mut f = Frage::leer(ModellName::neu("schwinger"));
    for (g, w) in [
        ("wall.s0", "0"),
        ("k.c", "0.2"),
        ("dd.d", "8"),
        ("m1.m", "2"),
        ("pull.F", "100"),
        ("m1.s_0", "0"),
        ("m1.v_0", "0"),
    ] {
        f.groessen.push(Eintrag {
            groesse: GroesseName::neu(g),
            rolle: Rolle::Bekannt(w.to_owned()),
        });
    }
    f.groessen.push(Eintrag {
        groesse: GroesseName::neu(gesucht),
        rolle: Rolle::Gesucht,
    });
    f.spanne = spanne.map(|(von, bis)| Bereichsangabe {
        groesse: GroesseName::neu("Time"),
        von: von.to_owned(),
        bis: bis.to_owned(),
    });
    f
}

fn wert(b: &Bestand, f: &Frage, gesucht: &str) -> f64 {
    let a = b.frage(f).unwrap();
    a.ergebnisse
        .iter()
        .find(|e| e.gesucht().als_str() == gesucht)
        .and_then(|e| e.mit_zahl().map(|z| z.wert))
        .unwrap()
}

#[test]
fn stationaer_und_ueber_die_spanne() {
    let b = bestand();
    let s = wert(&b, &frage("k.b.s", None), "k.b.s");
    assert!((s - 500.0).abs() < 1e-6, "{s}");
    let s = wert(&b, &frage("s_max", Some(("0[s]", "2[s]"))), "s_max");
    assert!((s - 763.31).abs() < 0.01, "{s}");
    // Die Spanne steht in der Adresse und kommt aus ihr zurück.
    let f = frage("s_max", Some(("0[s]", "2[s]")));
    let paare = f.als_abfrage();
    let zurueck = Frage::aus_abfrage(
        f.modell.clone(),
        paare.iter().map(|(k, w)| (*k, w.as_str())),
    );
    assert_eq!(zurueck.spanne, f.spanne);
}

/// Stationär gibt es `s_max` nicht: Die Meldung sagt „nur mit Zeitspanne“.
#[test]
fn nur_mit_zeitspanne() {
    let b = bestand();
    let FrageFehler::Struktur { fehlt, .. } = b.frage(&frage("s_max", None)).unwrap_err() else {
        panic!("Strukturfehler erwartet");
    };
    let s_max = fehlt
        .iter()
        .find(|f| f.gesucht.als_str() == "s_max")
        .unwrap();
    assert!(s_max.nur_mit_spanne);
}
