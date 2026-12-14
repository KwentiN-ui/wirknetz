//! Anschlussarten mit Fluss im Quelltext: Verbinden, Trennen und Zusammenfassen arbeiten
//! mit Anschlüssen mit Art (Auftrag S2, Teil B Punkt 9).
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use wirknetz_kern::bild::Bildart;
use wirknetz_kern::quelltext::{Aenderungsfehler, Quelltext, Teilgroesse, Umbaunamen};
use wirknetz_kern::{Belegung, Frage, GroesseId, Modell, Ort, Struktur, lies_modell};

const KOPF: &str = "\
connector Flange
    quantity s [m] -10..10 \"Weg\"
    flow     F [N]          \"Kraft in den Baustein\"
end

connector Pin
    quantity v [V] 0.. \"Potenzial\"
    flow     i [A] \"Strom in den Baustein\"
end

component Fixed
    port a: Flange
    quantity s0 [m] -10..10 \"Lage\"
    block Position: a.s = s0
end

component Spring
    port a: Flange \"linkes Ende\"
    port b: Flange \"rechtes Ende\"
    quantity c [N/m] 0.. \"Federsteifigkeit\"
    block Balance: a.F + b.F = 0
    block Hooke:   b.F = c*(b.s - a.s)
end

component Force
    port a: Flange
    quantity F [N] -1e6..1e6 \"Kraft\"
    block Load: a.F = -F
end

component Ground
    port p: Pin
    block Null: p.v = 0
end

";

fn modell(q: &Quelltext) -> Modell {
    let text = q.schreibe();
    lies_modell(&text).unwrap_or_else(|f| panic!("{f:?}\n{text}"))
}

fn teil<'a>(teil: &'a str, groesse: &'a str) -> Teilgroesse<'a> {
    Teilgroesse { teil, groesse }
}

fn id(modell: &Modell, name: &str) -> GroesseId {
    modell
        .groesse_id(name)
        .unwrap_or_else(|| panic!("Größe {name} fehlt"))
}

fn loese(modell: &Modell, bekannt: &[(&str, f64)], gesucht: &str) -> f64 {
    let struktur = Struktur::neu(modell);
    let b: Vec<&str> = bekannt.iter().map(|(n, _)| *n).collect();
    let frage = Frage::aus_namen(modell, &b, &[gesucht]).unwrap();
    let frage = struktur.pruefe(&frage).unwrap();
    let mut belegung = Belegung::default();
    for (name, wert) in bekannt {
        belegung.setze(id(modell, name), *wert);
    }
    let loesung = Ort::neu(&frage, &belegung).unwrap().loese().unwrap();
    loesung.wert(id(modell, gesucht)).unwrap()
}

/// Ein Teil nennt nur Teile vor ihm: Die Übergabe steht im späteren, gleich in welcher
/// Reihenfolge die beiden Anschlüsse kommen.
#[test]
fn zwei_anschluesse_mit_art_verbinden() {
    let text = format!("{KOPF}part fix: Fixed\npart f1: Spring\npart f2: Spring\n");
    let mut q = Quelltext::lies(&text);
    let v = q
        .verbinde_teile(None, teil("fix", "a"), teil("f1", "a"))
        .unwrap();
    assert_eq!(
        (v.groesse.as_str(), v.angelegt, v.ersetzt),
        ("fix.a", None, None)
    );
    let v = q
        .verbinde_teile(None, teil("f2", "a"), teil("f1", "b"))
        .unwrap();
    assert_eq!(v.groesse, "f1.b");
    let geschrieben = q.schreibe();
    assert!(geschrieben.contains("part f1: Spring (a = fix.a)\npart f2: Spring (a = f1.b)\n"));
    // Noch einmal: schon verbunden, nichts ändert sich.
    q.verbinde_teile(None, teil("f1", "b"), teil("f2", "a"))
        .unwrap();
    assert_eq!(q.schreibe(), geschrieben);
    let m = modell(&q);
    assert_eq!(m.groesse_id("f2.a.s"), m.groesse_id("f1.b.s"));
    assert!(m.knoten_von(m.block_id("f1.b.F").unwrap()).is_some());
}

/// Hängt das spätere Teil schon an einem früheren, hängt sich das frühere dazu.
#[test]
fn frueheres_haengt_sich_an_denselben_knoten() {
    let text = format!("{KOPF}part fix: Fixed\npart f1: Spring\npart f2: Spring (a = fix.a)\n");
    let mut q = Quelltext::lies(&text);
    let v = q
        .verbinde_teile(None, teil("f2", "a"), teil("f1", "a"))
        .unwrap();
    assert_eq!((v.groesse.as_str(), v.ersetzt), ("fix.a", None));
    assert!(
        q.schreibe()
            .contains("part f1: Spring (a = fix.a)\npart f2: Spring (a = fix.a)\n")
    );
    let m = modell(&q);
    assert_eq!(m.groesse_id("f1.a.s"), m.groesse_id("f2.a.s"));
}

#[test]
fn verschiedene_arten_lassen_sich_nicht_verbinden() {
    let text = format!(
        "{KOPF}component Plain\n    port s [m] -10..10 \"Weg\"\nend\n\npart f1: Spring\npart g: Ground\npart p: Plain\n"
    );
    let mut q = Quelltext::lies(&text);
    let fehler = q
        .verbinde_teile(None, teil("f1", "b"), teil("g", "p"))
        .unwrap_err();
    assert!(
        matches!(&fehler, Aenderungsfehler::AnschlussartUngleich { arten, .. }
            if **arten == [Some("Flange".to_owned()), Some("Pin".to_owned())]),
        "{fehler:?}"
    );
    assert!(fehler.to_string().contains("Flange"));
    let fehler = q.verbinde(None, "g", "p", "f1.b").unwrap_err();
    assert!(matches!(
        fehler,
        Aenderungsfehler::AnschlussartUngleich { .. }
    ));
    // Anschluss mit Art gegen eine einfache Größe.
    let fehler = q
        .verbinde_teile(None, teil("f1", "a"), teil("p", "s"))
        .unwrap_err();
    assert!(
        matches!(&fehler, Aenderungsfehler::AnschlussartUngleich { arten, .. }
            if **arten == [Some("Flange".to_owned()), None]),
        "{fehler:?}"
    );
    assert_eq!(q.schreibe(), text);
}

#[test]
fn anschluss_mit_art_trennen() {
    let text = format!("{KOPF}part f1: Spring\npart f2: Spring (a = f1.b)\n");
    let mut q = Quelltext::lies(&text);
    let getrennt = q.trenne(None, "f2", "a").unwrap();
    assert_eq!(
        (getrennt.aussen.as_str(), getrennt.ohne_verwendung),
        ("f1.b", false)
    );
    assert!(q.schreibe().ends_with("part f1: Spring\npart f2: Spring\n"));
}

/// Zusammenfassen: Ein Pfad aus der Menge auf einen Anschluss mit Art außerhalb wird ein
/// Anschluss derselben Art; das Netz rechnet danach dasselbe.
#[test]
fn zusammenfassen_macht_anschluss_mit_art() {
    let text = format!(
        "{KOPF}part fix:  Fixed\npart f1:   Spring (a = fix.a)\npart f2:   Spring (a = f1.b)\npart last: Force  (a = f2.b)\n"
    );
    let q = Quelltext::lies(&text);
    let bekannt = [
        ("fix.s0", 0.0),
        ("f1.c", 1000.0),
        ("f2.c", 1000.0),
        ("last.F", 100.0),
    ];
    let vorher = loese(&modell(&q), &bekannt, "last.a.s");
    assert!((vorher - 0.2).abs() < 1e-9, "{vorher}");

    let menge = [(Bildart::Teil, "f1"), (Bildart::Teil, "f2")];
    let namen = Umbaunamen {
        baustein: Some("Pair"),
        teil: Some("pair"),
    };
    let neu = q.fasse_zusammen(None, &menge, namen).unwrap().quelltext;
    let geschrieben = neu.schreibe();
    // `fix.a` von innen nach außen und `f2.b` von außen nach innen: zwei Anschlüsse der
    // Art Flange; das neue Teil steht, wo f1 stand, vor `last`.
    assert!(
        geschrieben.contains(
            "component Pair\n    port fix_a: Flange\n    port f2_b: Flange \"rechtes Ende\"\n"
        ),
        "{geschrieben}"
    );
    assert!(
        geschrieben.contains("part f2:   Spring (a = f1.b, b = f2_b)"),
        "{geschrieben}"
    );
    assert!(
        geschrieben.ends_with(
            "part fix:  Fixed\npart pair: Pair (fix_a = fix.a)\npart last: Force  (a = pair.f2_b)\n"
        ),
        "{geschrieben}"
    );
    assert!(
        geschrieben.contains("part f1:   Spring (a = fix_a)"),
        "{geschrieben}"
    );
    assert!(
        geschrieben.contains("part pair: Pair (fix_a = fix.a)"),
        "{geschrieben}"
    );
    let m = modell(&neu);
    let bekannt = [
        ("fix.s0", 0.0),
        ("pair.f1.c", 1000.0),
        ("pair.f2.c", 1000.0),
        ("last.F", 100.0),
    ];
    let nachher = loese(&m, &bekannt, "last.a.s");
    assert!((nachher - vorher).abs() < 1e-9, "{nachher}\n{geschrieben}");
}
