//! K9 A1: Eine `domain`-Zeile ohne Spanne auf oberster Ebene ist eine geteilte Laufgröße.
//! Sie ist importierbar (auch mit `as`), Bausteine nennen sie direkt, und dieselbe Herkunft
//! ist im Modell genau eine Laufgröße, gleich unter welchem Namen.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::collections::HashMap;

use wirknetz_kern::korrektur::{Ersetzungsart, Korrektur};
use wirknetz_kern::lesen::{Gelesen, LeseUrsache, lies_modell_alles_mit};
use wirknetz_kern::verzeichnis::Verzeichnis;
use wirknetz_kern::{BausteinFehler, FeldFehler, Feldrolle, Modell, ModellFehler};

const ZEIT: &str = "domain Time [s] de \"Zeit\" en \"time\"\n";

const SPEICHER: &str = r#"import "zeit.wn": Time
# Ein Speicher mit eigenem Verlauf über der Zeit.
component Speicher
    port u(Time) [V] .. "Spannung"
    quantity u_0 [V] ..     "Anfangsspannung"
    block Start: u(0) = u_0
end
"#;

/// Eine zweite Datei, die ebenfalls `domain Time [s]` anbietet, und ein Baustein über ihr.
const ANDERE: &str = r#"import "zeit2.wn": Time
# Über der anderen Zeit.
component Anders
    port v(Time) [V] .. "v"
end
"#;

fn dateien() -> HashMap<String, String> {
    [
        ("zeit.wn", ZEIT),
        ("zeit2.wn", ZEIT),
        ("speicher.wn", SPEICHER),
        ("anders.wn", ANDERE),
    ]
    .into_iter()
    .map(|(p, t)| (p.to_owned(), t.to_owned()))
    .collect()
}

fn gelesen(text: &str) -> Gelesen {
    lies_modell_alles_mit(text, &dateien())
}

fn modell(text: &str) -> Modell {
    let g = gelesen(text);
    assert!(g.fehler.is_empty(), "{:#?}", g.fehler);
    g.modell.unwrap()
}

/// Die Namen der Verläufe über der Laufgröße `lauf`.
fn felder(m: &Modell, lauf: &str) -> Vec<String> {
    let Some(Feldrolle::Laufgroesse(l)) = m.feldrolle(m.groesse_id(lauf).unwrap()) else {
        panic!("{lauf} ist keine Laufgröße");
    };
    m.laeufe()
        .felder(l)
        .into_iter()
        .map(|g| m.groesse(g).unwrap().name().to_owned())
        .collect()
}

/// Zwei Teile desselben Bausteins teilen eine Zeit; das Modell hat genau eine Laufgröße.
#[test]
fn teile_teilen_eine_zeit() {
    let m = modell("import \"speicher.wn\": Speicher\npart a: Speicher\npart b: Speicher\n");
    assert_eq!(m.laeufe().alle().len(), 1);
    assert_eq!(felder(&m, "Time"), ["a.u", "b.u"]);
    let lauf = m.laeufe().alle().iter().next().unwrap().1;
    let herkunft = lauf.geteilt().unwrap().herkunft();
    assert_eq!((herkunft.datei(), herkunft.name()), ("zeit.wn", "Time"));
    assert!(lauf.spanne().is_none());
}

/// `as` gibt dieselbe Zeit unter anderem Namen: ein eigener Verlauf über `t` und der Verlauf
/// im Teil laufen über dieselbe Laufgröße.
#[test]
fn alias_ist_dieselbe_zeit() {
    let m = modell(
        "import \"speicher.wn\": Speicher\nimport \"zeit.wn\": Time as t\n\
         quantity y(t) [V] .. \"y\"\npart a: Speicher\nblock Gleich: y = a.u\n",
    );
    assert_eq!(m.laeufe().alle().len(), 1);
    assert!(m.groesse_id("Time").is_none());
    assert_eq!(felder(&m, "t"), ["y", "a.u"]);
}

/// Eine eigene Zeile ohne Spanne auf oberster Ebene ist ebenfalls geteilt (Herkunft: die
/// gelesene Datei).
#[test]
fn eigene_geteilte_laufgroesse() {
    let m = modell(
        "domain Kurbelwinkel [rad] \"Winkel\"\nquantity p(Kurbelwinkel) [Pa] .. \"p\"\nblock B: p(0) = 1[Pa]\n",
    );
    let lauf = m.laeufe().alle().iter().next().unwrap().1;
    assert_eq!(lauf.geteilt().unwrap().herkunft().datei(), "");
}

/// Im Baustein braucht eine Laufgröße eine Spanne; die Korrektur ergänzt ` 0..L`.
#[test]
fn ohne_spanne_im_baustein() {
    let text = "component B\n    domain x [m] \"Ort\"\nend\n";
    let g = gelesen(text);
    let fehler = g.fehler.first().unwrap();
    assert!(matches!(
        fehler.ursache,
        LeseUrsache::LaufOhneBereich { .. }
    ));
    let liste = Verzeichnis::neu("modell.wn", text, &dateien()).korrekturen(fehler, &dateien());
    let Some(Korrektur::Ersetze {
        art: Ersetzungsart::SpanneErgaenzen,
        text: neu,
        stelle,
    }) = liste.first()
    else {
        panic!("keine Spanne angeboten: {liste:?}");
    };
    assert_eq!(
        (neu.as_str(), stelle.zeile, stelle.spalte),
        (" 0..L", 2, 17)
    );
}

/// Ein Verlauf über einer eigenen Laufgröße ist kein Anschluss; die geteilte Zeit ist nicht
/// gleichzusetzen.
#[test]
fn eigene_laufgroesse_bleibt_im_teil() {
    let g = gelesen(
        "component B\n    quantity L [m] \"L\"\n    domain x [m] 0..L \"x\"\n    port w(x) [m] .. \"w\"\nend\n",
    );
    assert!(
        g.fehler.iter().any(|f| matches!(
            &f.ursache,
            LeseUrsache::Modell(ModellFehler::Feld(f)) if matches!(**f, FeldFehler::FeldAlsAnschluss { .. })
        )),
        "{:#?}",
        g.fehler
    );
    let g = gelesen(
        "import \"speicher.wn\": Speicher\nimport \"zeit.wn\": Time\npart a: Speicher (Time = Time)\n",
    );
    assert!(
        g.fehler.iter().any(|f| matches!(
            f.ursache,
            LeseUrsache::Baustein(BausteinFehler::LaufGleichgesetzt { .. })
        )),
        "{:#?}",
        g.fehler
    );
}

/// Zahl gegen Verlauf gleichsetzen ist ein Fehler.
#[test]
fn zahl_gegen_verlauf() {
    let g = gelesen(
        "import \"speicher.wn\": Speicher\nquantity z [V] .. \"z\"\npart a: Speicher (u = z)\n",
    );
    assert!(
        g.fehler.iter().any(|f| matches!(
            &f.ursache,
            LeseUrsache::Baustein(BausteinFehler::VerlaufUngleich { laeufe, .. })
                if laeufe.as_ref() == &[Some("Time".to_owned()), None]
        )),
        "{:#?}",
        g.fehler
    );
}

/// Zwei Dateien mit `domain Time [s]` bieten zwei verschiedene Laufgrößen an. Unter
/// demselben Namen stoßen sie zusammen (die Meldung nennt `as`); mit `as` sind es zwei, und
/// ein Block, der beide mischt, ist ein Fehler.
#[test]
fn zwei_dateien_zwei_zeiten() {
    let g = gelesen(
        "import \"speicher.wn\": Speicher\nimport \"anders.wn\": Anders\n\
         part a: Speicher\npart b: Anders\n",
    );
    assert!(
        g.fehler.iter().any(|f| matches!(
            &f.ursache,
            LeseUrsache::Modell(ModellFehler::LaufNameBelegt { datei, .. }) if datei == "zeit2.wn"
        )),
        "{:#?}",
        g.fehler
    );
    let text = "import \"speicher.wn\": Speicher\nimport \"anders.wn\": Anders\n\
                import \"zeit2.wn\": Time as Time2\npart a: Speicher\npart b: Anders\n";
    let m = modell(text);
    assert_eq!(m.laeufe().alle().len(), 2);
    assert_eq!(felder(&m, "Time"), ["a.u"]);
    assert_eq!(felder(&m, "Time2"), ["b.v"]);
    let g = gelesen(&format!("{text}block Mix: a.u = b.v\n"));
    assert!(
        g.fehler.iter().any(|f| matches!(
            &f.ursache,
            LeseUrsache::Modell(ModellFehler::Feld(f)) if matches!(**f, FeldFehler::Typ { .. })
        )),
        "{:#?}",
        g.fehler
    );
}
