//! K9 A4: Die Schreibweise für Verläufe über mehreren Laufgrößen steht fest. `T(X, Time)`
//! liest der Kern und sagt „noch nicht“; `der(T, X)`, `der(T, X, 2)` nennen die Laufgröße,
//! nach der abgeleitet wird, `der(w, 2)` bleibt gültig.

use wirknetz_kern::Inhalt;
use wirknetz_kern::lesen::{LeseUrsache, lies_modell_alles};

const BALKEN: &str = "\
domain x [m] 0..L \"Ort\"
domain y [m] 0..L \"Quer\"
quantity L [m] \"Länge\"
quantity q [1/m] \"Krümmung\"
quantity w(x) [m] .. \"Biegelinie\"
quantity v(y) [m] .. \"Quer\"
quantity w_L [m] .. \"Ende\"
block Kruemmung: DER = q
block Einspannung: w(0) = 0[m]
block Neigung: der(w)(0) = 0
block Ende: w_L = w(L)
";

fn mit(der: &str) -> wirknetz_kern::lesen::Gelesen {
    lies_modell_alles(&BALKEN.replace("DER", der))
}

/// `der(w, x, 2)` ist dasselbe wie `der(w, 2)` und wird so geschrieben, wie es dasteht.
#[test]
fn ableitung_nennt_ihre_laufgroesse() {
    for der in ["der(w, 2)", "der(w, x, 2)"] {
        let g = mit(der);
        assert!(g.fehler.is_empty(), "{der}: {:#?}", g.fehler);
        let m = g.modell.unwrap();
        let block = m.block(m.block_id("Kruemmung").unwrap()).unwrap();
        let Inhalt::Gleichung { links, .. } = block.inhalt() else {
            panic!("{der}: keine Gleichung");
        };
        let name = |id| m.name(id);
        let text = links.schreibe(&name).to_string();
        assert_eq!(text, der);
    }
    let g = mit("der(der_w, x)");
    assert!(!g.fehler.is_empty());
}

/// Eine fremde Laufgröße in `der` ist ein Fehler mit Abhilfe.
#[test]
fn fremde_laufgroesse_in_der() {
    let g = mit("der(w, y, 2)");
    let text = format!("{:?}", g.fehler);
    assert!(text.contains("FremdeLaufgroesse"), "{text}");
}

/// Ein Verlauf über zwei Laufgrößen: „noch nicht“ an der Größe.
#[test]
fn zwei_laufgroessen_noch_nicht() {
    let g = lies_modell_alles(
        &format!("{BALKEN}quantity T(x, y) [K] .. \"Temperatur\"\n").replace("DER", "der(w, 2)"),
    );
    assert!(
        g.fehler.iter().any(
            |f| matches!(&f.ursache, LeseUrsache::MehrereLaufgroessen { feld } if feld == "T(x, y)")
        ),
        "{:#?}",
        g.fehler
    );
}

/// Die Klammer hält nur das erste Wort zusammen: Frage-Zeilen, die nach dem Schlüsselwort
/// Klammern mit Leerzeichen tragen, lesen sich wie bisher.
#[test]
fn klammern_in_fragezeilen() {
    let text = format!(
        "{BALKEN}question Ende
    known L = 2[m], q = 0.1[1/m]
    find   w_L
end
question Stelle
    known L = 2[m], q = 0.1[1/m]
    find   w(L, x), w_L
end
"
    )
    .replace("DER", "der(w, x, 2)");
    let g = lies_modell_alles(&text);
    assert!(g.fehler.is_empty(), "{:#?}", g.fehler);
    let m = g.modell.unwrap();
    let ende = m.frage("Ende").unwrap();
    assert!(ende.ist_stellbar(), "{:#?}", ende.hindernisse());
    assert_eq!(ende.stellung().unwrap().frage().gesucht().len(), 1);
    // Der Eintrag mit Klammer bleibt ein Eintrag an seiner Stelle.
    let stelle = m.frage("Stelle").unwrap();
    let [hindernis] = stelle.hindernisse() else {
        panic!("{:#?}", stelle.hindernisse());
    };
    let text = format!("{hindernis:?}");
    assert!(text.contains("\"w(L, x)\""), "{text}");
    assert_eq!(hindernis.stelle.spalte, 12, "{text}");
}
