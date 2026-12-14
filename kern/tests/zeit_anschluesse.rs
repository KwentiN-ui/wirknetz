//! K9 A2: Verläufe über der geteilten Zeit als Glieder von Anschlussarten. Die Knoten
//! werden Blöcke für alle Stellen; Pfade stehen in Feldfunktionen (`der(a.s, 2)`, `a.s(0)`,
//! `der(a.s)(0)`, `max(k.b.s)`), auch durch einen Baustein mit eigenen Anschlüssen hindurch.
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use std::collections::HashMap;

use wirknetz_kern::lesen::{Gelesen, LeseUrsache, lies_modell_alles_mit};
use wirknetz_kern::{Blockart, FeldFehler, Feldrolle, Modell, ModellFehler};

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

fn gelesen(text: &str) -> Gelesen {
    let dateien: HashMap<String, String> = [("time.wn", ZEIT), ("mech.wn", MECH)]
        .into_iter()
        .map(|(p, t)| (p.to_owned(), t.to_owned()))
        .collect();
    lies_modell_alles_mit(text, &dateien)
}

fn modell(text: &str) -> Modell {
    let g = gelesen(text);
    assert!(g.fehler.is_empty(), "{:#?}", g.fehler);
    g.modell.unwrap()
}

fn blockart(m: &Modell, name: &str) -> Blockart {
    m.feldsystem().blockart(m.block_id(name).unwrap())
}

/// Masse, Feder und Dämpfer in einem Baustein mit eigenen Anschlüssen: Alle Glieder sind
/// Verläufe über der einen Zeit, die Knoten gelten für alle Stellen, Anfangswerte und
/// Kennwerte über Pfade sind Bezüge.
#[test]
fn schwinger_aus_anschluessen() {
    let m = modell(
        r#"
import "mech.wn": *
component Schwinger
    port a: Flange "a"
    port b: Flange "b"
    part k: Spring (a = a)
    part dd: Damper (a = a, b = k.b)
    part m1: Mass (a = k.b)
    part b2: Spring (a = k.b, b = b)
end
part wall: Fixed
part sw: Schwinger (a = wall.a)
part pull: Force (a = sw.b)
quantity s_max [mm] .. "größter Weg"
block Max: s_max = max(sw.b.s)
"#,
    );
    assert_eq!(m.laeufe().alle().len(), 1);
    for name in ["wall.a.s", "sw.k.b.s", "sw.b.s", "sw.m1.a.F", "pull.a.F"] {
        assert!(
            matches!(
                m.feldrolle(m.groesse_id(name).unwrap()),
                Some(Feldrolle::Feld(_))
            ),
            "{name}"
        );
    }
    for knoten in ["wall.a.F", "sw.k.b.F", "sw.b.F"] {
        assert!(
            matches!(blockart(&m, knoten), Blockart::Feldblock(_)),
            "{knoten}"
        );
    }
    assert!(matches!(
        blockart(&m, "sw.m1.Newton"),
        Blockart::Feldblock(_)
    ));
    for bezug in ["sw.m1.Startlage", "sw.m1.Startgeschwindigkeit", "Max"] {
        assert!(matches!(blockart(&m, bezug), Blockart::Bezug(_)), "{bezug}");
    }
}

/// Ein Glied einer Anschlussart verläuft nur über einer geteilten Laufgröße, die die Datei
/// sieht.
#[test]
fn glied_ohne_geteilte_laufgroesse() {
    let g = gelesen("connector C\n    quantity s(x) [m] .. \"s\"\nend\n");
    assert!(
        g.fehler.iter().any(|f| matches!(
            &f.ursache,
            LeseUrsache::Modell(ModellFehler::Feld(f)) if matches!(**f, FeldFehler::KeineLaufgroesse { .. })
        )),
        "{:#?}",
        g.fehler
    );
}
