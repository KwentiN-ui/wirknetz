//! Anschlussarten mit Fluss: `connector`, `flow`, Knoten und offene Flüsse (Auftrag S2).
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen"
)]

use wirknetz_kern::bild::Hinweisursache;
use wirknetz_kern::lesen::lies_modell_alles;
use wirknetz_kern::{
    BausteinFehler, Belegung, Frage, GroesseId, LeseUrsache, Modell, Ort, Struktur, Wertart,
    lies_modell,
};

const ART: &str = "\
connector Flange
    quantity s [m] -10..10 \"Weg\"
    flow     F [N]          \"Kraft in den Baustein\"
end
";

const BAUSTEINE: &str = "\
component Fixed
    port a: Flange
    quantity s0 [m] -10..10 \"Lage\"
    block Position: a.s = s0
end

component Spring
    port a: Flange \"linkes Ende\"
    port b: Flange \"rechtes Ende\"
    quantity c [N/m] \"Federsteifigkeit\"
    block Balance: a.F + b.F = 0
    block Hooke:   b.F = c*(b.s - a.s)
end

component Force
    port a: Flange
    quantity F [N] -1e6..1e6 \"Kraft\"
    block Load: a.F = -F
end
";

/// Fester Punkt, eine Feder, dann zwei parallel, am Ende die Kraft.
const NETZ: &str = "\
part fix:  Fixed
part f1:   Spring (a = fix.a)
part f2:   Spring (a = f1.b)
part f3:   Spring (a = f1.b, b = f2.b)
part last: Force  (a = f2.b)
";

/// Dasselbe Netz mit einzelnen Größen und handgeschriebenen Knotenblöcken.
const VON_HAND: &str = "\
component Fixed
    port a_s [m] -10..10 \"Weg\"
    port a_F [N] -1e6..1e6 \"Kraft\"
    quantity s0 [m] -10..10 \"Lage\"
    block Position: a_s = s0
end

component Spring
    port a_s [m] -10..10 \"Weg\"
    port a_F [N] -1e6..1e6 \"Kraft\"
    port b_s [m] -10..10 \"Weg\"
    port b_F [N] -1e6..1e6 \"Kraft\"
    quantity c [N/m] \"Federsteifigkeit\"
    block Balance: a_F + b_F = 0
    block Hooke:   b_F = c*(b_s - a_s)
end

component Force
    port a_s [m] -10..10 \"Weg\"
    port a_F [N] -1e6..1e6 \"Kraft\"
    quantity F [N] -1e6..1e6 \"Kraft\"
    block Load: a_F = -F
end

part fix:  Fixed
part f1:   Spring (a_s = fix.a_s)
part f2:   Spring (a_s = f1.b_s)
part f3:   Spring (a_s = f1.b_s, b_s = f2.b_s)
part last: Force  (a_s = f2.b_s)
block K0: fix.a_F + f1.a_F = 0
block K1: f1.b_F + f2.a_F + f3.a_F = 0
block K2: f2.b_F + f3.b_F + last.a_F = 0
";

fn id(modell: &Modell, name: &str) -> GroesseId {
    modell
        .groesse_id(name)
        .unwrap_or_else(|| panic!("Größe {name} fehlt"))
}

fn loese(modell: &Modell, bekannt: &[(&str, f64)], gesucht: &[&str]) -> Vec<f64> {
    let struktur = Struktur::neu(modell);
    let b: Vec<&str> = bekannt.iter().map(|(n, _)| *n).collect();
    let frage = Frage::aus_namen(modell, &b, gesucht).unwrap();
    let frage = struktur.pruefe(&frage).unwrap();
    let mut belegung = Belegung::default();
    for (name, wert) in bekannt {
        belegung.setze(id(modell, name), *wert);
    }
    let loesung = Ort::neu(&frage, &belegung).unwrap().loese().unwrap();
    gesucht
        .iter()
        .map(|n| loesung.wert(id(modell, n)).unwrap())
        .collect()
}

#[test]
fn art_und_anschluss_werden_gelesen() {
    let text = format!("{ART}{BAUSTEINE}part f1: Spring\n");
    let modell = lies_modell(&text).unwrap();
    let arten = modell.anschlussarten();
    assert_eq!(arten.len(), 1);
    assert!(arten[0].hat_fluss());
    // Ein Fluss ohne Bereich hat Vorzeichen.
    let f = id(&modell, "f1.a.F");
    assert_eq!(modell.groesse(f).unwrap().wertart(), Wertart::MitVorzeichen);
    assert!(modell.groesse_id("f1.b.s").is_some());
    assert!(modell.buendel_namens("f1.b").unwrap().ist_offen());
}

#[test]
fn netz_aus_drei_federn_wie_von_hand() {
    let bekannt = [
        ("fix.s0", 0.0),
        ("f1.c", 1000.0),
        ("f2.c", 1000.0),
        ("f3.c", 1000.0),
        ("last.F", 100.0),
    ];
    let mit_art = lies_modell(&format!("{ART}{BAUSTEINE}{NETZ}")).unwrap();
    let werte = loese(&mit_art, &bekannt, &["f1.b.s", "f2.b.s", "f3.a.F"]);
    assert!((werte[0] - 0.1).abs() < 1e-9, "s1 = {}", werte[0]);
    assert!((werte[1] - 0.15).abs() < 1e-9, "s2 = {}", werte[1]);
    let hand = lies_modell(VON_HAND).unwrap();
    let soll = loese(&hand, &bekannt, &["f1.b_s", "f2.b_s", "f3.a_F"]);
    for (ist, soll) in werte.iter().zip(&soll) {
        assert!((ist - soll).abs() < 1e-9, "{ist} statt {soll}");
    }
    // Die Knotenblöcke sind innere Blöcke mit ihrem Knoten.
    let knoten: Vec<String> = mit_art
        .bloecke()
        .iter()
        .filter_map(|(b, _)| mit_art.knoten_von(b).map(|k| k.name.clone()))
        .collect();
    assert_eq!(knoten, ["fix.a", "f1.b", "f2.b"]);
    for (b, _) in mit_art.bloecke().iter() {
        if mit_art.knoten_von(b).is_some() {
            assert!(mit_art.ist_innenblock(b));
        }
    }
}

#[test]
fn offener_anschluss_ist_eine_groesse_der_frage() {
    // Ohne die Kraft am Ende ist f2.b offen; seine Kraft ist die Last.
    let text = format!(
        "{ART}{BAUSTEINE}part fix: Fixed\npart f1: Spring (a = fix.a)\npart f2: Spring (a = f1.b)\n"
    );
    let gelesen = lies_modell_alles(&text);
    let modell = gelesen.modell.as_ref().unwrap();
    let offen: Vec<&str> = gelesen
        .hinweise
        .iter()
        .filter_map(|h| match &h.ursache {
            Hinweisursache::AnschlussOffen { anschluss, .. } => Some(anschluss.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(offen, ["f2.b"]);
    let werte = loese(
        modell,
        &[
            ("fix.s0", 0.0),
            ("f1.c", 1000.0),
            ("f2.c", 500.0),
            ("f2.b.F", 100.0),
        ],
        &["f2.b.s"],
    );
    assert!((werte[0] - 0.3).abs() < 1e-9, "{}", werte[0]);
}

#[test]
fn durchgereichter_anschluss_im_baustein() {
    // Zwei Federn in Reihe als eigener Baustein: Sein Anschluss reicht den Fluss durch.
    let text = format!(
        "{ART}{BAUSTEINE}\
component Pair
    port a: Flange
    port b: Flange
    part i1: Spring (a = a)
    part i2: Spring (a = i1.b, b = b)
end
part fix: Fixed
part p: Pair (a = fix.a)
part last: Force (a = p.b)
"
    );
    let modell = lies_modell(&text).unwrap();
    let werte = loese(
        &modell,
        &[
            ("fix.s0", 0.0),
            ("p.i1.c", 1000.0),
            ("p.i2.c", 1000.0),
            ("last.F", 100.0),
        ],
        &["p.b.s", "p.a.F"],
    );
    assert!((werte[0] - 0.2).abs() < 1e-9, "{}", werte[0]);
    assert!((werte[1] + 100.0).abs() < 1e-9, "{}", werte[1]);
}

#[test]
fn verschiedene_arten_lassen_sich_nicht_verbinden() {
    let text = format!(
        "{ART}connector Pin\n    quantity v [V] -10..10 \"Potential\"\n    flow i [A] \"Strom\"\nend\n\
component R\n    port p: Pin\n    port n: Pin\n    quantity R [Ohm] \"Widerstand\"\n    block Ohm: p.v - n.v = R*p.i\n    block Strom: p.i + n.i = 0\nend\n\
{BAUSTEINE}part f1: Spring\npart r: R (p = f1.b)\n"
    );
    let gelesen = lies_modell_alles(&text);
    assert!(gelesen.fehler.iter().any(|f| matches!(
        &f.ursache,
        LeseUrsache::Baustein(BausteinFehler::ArtUngleich { .. })
    )));
}

#[test]
fn fluss_ausserhalb_und_positiver_fluss_sind_fehler() {
    let gelesen = lies_modell_alles("component X\n    flow F [N]\nend\n");
    assert!(gelesen.fehler.iter().any(|f| matches!(
        &f.ursache,
        LeseUrsache::Baustein(BausteinFehler::FlussAusserhalbArt)
    )));
    let gelesen = lies_modell_alles("connector X\n    flow F [N] 1..2\nend\n");
    assert!(gelesen.fehler.iter().any(|f| matches!(
        &f.ursache,
        LeseUrsache::Baustein(BausteinFehler::FlussPositiv { .. })
    )));
    let gelesen = lies_modell_alles("connector X\n    block B: x = 1\nend\n");
    assert!(gelesen.fehler.iter().any(|f| matches!(
        &f.ursache,
        LeseUrsache::Baustein(BausteinFehler::VerbotenInArt { .. })
    )));
}

#[test]
fn buendel_ohne_fluss_und_katalog_ueber_glieder() {
    // Ein Werkstoff-Bündel: eine Linie für mehrere Kennwerte, ein Katalog setzt sie.
    let text = "\
connector Material
    quantity E [GPa] \"Elastizitätsmodul\"
    quantity Re [MPa] \"Streckgrenze\"
end

component Steel
    port m: Material
    variants Grade: m.E, m.Re
        S235: 210, 235
        C45:  210, 490
end

component Rod
    port m: Material
    quantity sig [MPa] \"Spannung\"
    quantity S [1] \"Sicherheit\"
    block Safety: S = m.Re/sig
end

part mat: Steel
part rod: Rod (m = mat.m)
";
    let modell = lies_modell(text).unwrap();
    assert!(!modell.buendel_namens("rod.m").unwrap().ist_offen());
    // Die Glieder ohne Fluss sind dieselbe Größe.
    assert_eq!(id(&modell, "rod.m.Re"), id(&modell, "mat.m.Re"));
}

#[test]
fn offener_bereich_auf_beiden_seiten() {
    // `..` ist dasselbe wie kein Bereich: frei.
    let modell = lies_modell("quantity v [m/s] .. \"Geschwindigkeit\"\n").unwrap();
    let v = modell.groesse(id(&modell, "v")).unwrap();
    assert!(v.bereich().is_none());
    assert_eq!(v.wertart(), Wertart::MitVorzeichen);
}

#[test]
fn offener_anschluss_bietet_fluss_null_an() {
    use wirknetz_kern::bibliothek::KeineQuelle;
    use wirknetz_kern::korrektur::Korrektur;
    use wirknetz_kern::quelltext::Quelltext;
    let text = format!("{ART}{BAUSTEINE}part fix: Fixed\npart f1: Spring (a = fix.a)\n");
    let q = Quelltext::lies(&text);
    let gelesen = q.modell();
    let hinweis = gelesen
        .hinweise
        .iter()
        .find(|h| matches!(h.ursache, Hinweisursache::AnschlussOffen { .. }))
        .unwrap();
    let korrekturen = q
        .verzeichnis()
        .korrekturen_zu_hinweis(hinweis, &KeineQuelle);
    let [
        Korrektur::Ersetze {
            stelle, text: neu, ..
        },
    ] = korrekturen.as_slice()
    else {
        panic!("eine Ersetzung erwartet: {korrekturen:?}");
    };
    let mut zeilen: Vec<String> = text.lines().map(str::to_owned).collect();
    let zeile = &mut zeilen[stelle.zeile - 1];
    assert_eq!(stelle.spalte - 1, zeile.chars().count());
    zeile.push_str(neu);
    let behoben = zeilen.join("\n");
    assert!(
        behoben.contains("block f1_b_frei: f1.b.F = 0")
            || behoben.contains("block f1_b_free: f1.b.F = 0")
    );
    let gelesen = Quelltext::lies(&behoben).modell();
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    assert!(
        !gelesen
            .hinweise
            .iter()
            .any(|h| matches!(h.ursache, Hinweisursache::AnschlussOffen { .. })),
        "Der Block setzt den Fluss: kein Hinweis mehr"
    );
}

#[test]
fn importierter_baustein_bringt_seine_art_mit() {
    use std::collections::HashMap;
    use wirknetz_kern::lesen::lies_modell_mit;
    let mut dateien = HashMap::new();
    dateien.insert("translation.wn".to_owned(), format!("{ART}{BAUSTEINE}"));
    let text =
        "import \"translation.wn\": Fixed, Spring\npart fix: Fixed\npart f1: Spring (a = fix.a)\n";
    let modell = lies_modell_mit(text, &dateien).unwrap();
    assert_eq!(modell.anschlussarten().len(), 1);
    assert!(!modell.buendel_namens("f1.a").unwrap().ist_offen());
    // Die Art selbst lässt sich auch importieren und im eigenen Baustein nutzen.
    let text = "import \"translation.wn\": Flange, Spring\ncomponent Wall\n    port a: Flange\n    block Fest: a.s = 0[m]\nend\npart w: Wall\npart f1: Spring (a = w.a)\n";
    lies_modell_mit(text, &dateien).unwrap();
}

#[test]
fn spannungsteiler() {
    let text = "\
connector Pin
    quantity v [V] -1000..1000 \"Potential\"
    flow     i [A]             \"Strom in den Baustein\"
end
component Ground
    port p: Pin
    block Zero: p.v = 0[V]
end
component Resistor
    port p: Pin
    port n: Pin
    quantity R [Ohm] \"Widerstand\"
    block Current: p.i + n.i = 0
    block Ohm:     p.v - n.v = R*p.i
end
component Source
    port p: Pin
    port n: Pin
    quantity U [V] -1000..1000 \"Quellspannung\"
    block Current: p.i + n.i = 0
    block Voltage: p.v - n.v = U
end
part gnd: Ground
part q:   Source   (n = gnd.p)
part r1:  Resistor (p = q.p)
part r2:  Resistor (p = r1.n, n = gnd.p)
";
    let modell = lies_modell(text).unwrap();
    let werte = loese(
        &modell,
        &[("q.U", 10.0), ("r1.R", 100.0), ("r2.R", 300.0)],
        &["r1.n.v", "q.p.i"],
    );
    assert!((werte[0] - 7.5).abs() < 1e-9, "{}", werte[0]);
    // Strom in die Quelle am Pluspol: −25 mA (sie gibt ihn ab).
    assert!((werte[1] + 0.025).abs() < 1e-12, "{}", werte[1]);
}

#[test]
fn wand_mit_konvektion() {
    let text = "\
connector HeatPort
    quantity T [K] \"Temperatur\"
    flow     Q [W] \"Wärmestrom in den Baustein\"
end
component FixedTemperature
    port a: HeatPort
    quantity T0 [K] \"Temperatur\"
    block Temperature: a.T = T0
end
component Wall
    port a: HeatPort
    port b: HeatPort
    quantity lambda [W/(m*K)] \"Wärmeleitfähigkeit\"
    quantity A      [m^2]     \"Fläche\"
    quantity s      [m]       \"Dicke\"
    block Balance:    a.Q + b.Q = 0
    block Conduction: a.Q = lambda*A/s*(a.T - b.T)
end
component Convection
    port a: HeatPort
    port b: HeatPort
    quantity alpha [W/(m^2*K)] \"Wärmeübergangskoeffizient\"
    quantity A     [m^2]       \"Fläche\"
    block Balance:  a.Q + b.Q = 0
    block Transfer: a.Q = alpha*A*(a.T - b.T)
end
part innen: FixedTemperature
part wand:  Wall       (a = innen.a)
part luft:  Convection (a = wand.b)
part aussen: FixedTemperature (a = luft.b)
";
    let modell = lies_modell(text).unwrap();
    let werte = loese(
        &modell,
        &[
            ("innen.T0", 300.0),
            ("aussen.T0", 270.0),
            ("wand.lambda", 1.0),
            ("wand.A", 1.0),
            ("wand.s", 0.1),
            ("luft.alpha", 10.0),
            ("luft.A", 1.0),
        ],
        &["wand.a.Q", "wand.b.T"],
    );
    // Widerstände 0,1 und 0,1 K/W: 150 W, Oberfläche bei 285 K.
    assert!((werte[0] - 150.0).abs() < 1e-6, "{}", werte[0]);
    assert!((werte[1] - 285.0).abs() < 1e-6, "{}", werte[1]);
}

#[test]
fn zwei_ebenen_mit_parallelen_federn() {
    // Ein Baustein mit zwei parallelen Federn zwischen seinen Anschlüssen, außen zweimal in
    // Reihe: prüft das Vorzeichen des Durchreichens über die Ebenen.
    let text = format!(
        "{ART}{BAUSTEINE}\
component Parallel
    port a: Flange
    port b: Flange
    part i1: Spring (a = a, b = b)
    part i2: Spring (a = a, b = b)
end
part fix:  Fixed
part p1:   Parallel (a = fix.a)
part p2:   Parallel (a = p1.b)
part last: Force    (a = p2.b)
"
    );
    let modell = lies_modell(&text).unwrap();
    let werte = loese(
        &modell,
        &[
            ("fix.s0", 0.0),
            ("p1.i1.c", 1000.0),
            ("p1.i2.c", 1000.0),
            ("p2.i1.c", 1000.0),
            ("p2.i2.c", 1000.0),
            ("last.F", 100.0),
        ],
        &[
            "p1.b.s",
            "p2.b.s",
            "p1.a.F",
            "p2.a.F",
            "p2.b.F",
            "p2.i1.b.F",
        ],
    );
    let soll = [0.05, 0.1, -100.0, -100.0, 100.0, 50.0];
    for (ist, soll) in werte.iter().zip(soll) {
        assert!((ist - soll).abs() < 1e-9, "{werte:?}");
    }
}

#[test]
fn last_aus_der_frage_ist_nicht_offen() {
    let text = format!(
        "{ART}{BAUSTEINE}part fix: Fixed\npart f1: Spring (a = fix.a)\n\
question Dehnung\n    known fix.s0 = 0[m], f1.c = 1000[N/m], f1.b.F = 100[N]\n    find f1.b.s\nend\n"
    );
    let gelesen = lies_modell_alles(&text);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    assert!(
        !gelesen
            .hinweise
            .iter()
            .any(|h| matches!(h.ursache, Hinweisursache::AnschlussOffen { .. })),
        "{:?}",
        gelesen.hinweise
    );
}

#[test]
fn symbol_mit_platz_fuer_anschluss_mit_art() {
    let text = format!(
        "{ART}component Spring\n    port a: Flange\n    port b: Flange\n    quantity c [N/m] \"c\"\n    block Balance: a.F + b.F = 0\n    block Hooke: b.F = c*(b.s - a.s)\n    symbol\n        port a: -100, 0\n        port b: 100, 0\n    end\nend\npart f: Spring\n"
    );
    let gelesen = lies_modell_alles(&text);
    assert!(
        !gelesen
            .hinweise
            .iter()
            .any(|h| matches!(h.ursache, Hinweisursache::SymbolOhneAnschluss { .. })),
        "{:?}",
        gelesen.hinweise
    );
    let modell = gelesen.modell.unwrap();
    let (_, baustein) = modell.bausteine().iter().next().unwrap();
    for (id, _) in baustein.anschluesse() {
        assert!(baustein.symbol().platz(id).is_some());
    }
}
