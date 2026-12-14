//! Grundbibliothek (drei Flussarten): Jedes Beispielmodell unter `bibliothek/` rechnet wie
//! die Handrechnung mit Knoten- und Maschenregeln, ohne Fehler und ohne laute Hinweise;
//! die Speicher (Masse, Dämpfer, Kondensator, Spule, Wärmekapazität) stationär und über
//! eine Zeitspanne wie die geschlossene Lösung.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::collections::BTreeMap;

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{Modell, Ort, STD, Struktur};

const TIME: &str = include_str!("../../bibliothek/time.wn");
const TRANSLATION: &str = include_str!("../../bibliothek/mechanik/translation.wn");
const GLEICHSTROM: &str = include_str!("../../bibliothek/elektrik/gleichstrom.wn");
const WAERMELEITUNG: &str = include_str!("../../bibliothek/thermik/waermeleitung.wn");

/// Die Datei `pfad` unter `@std/` mit `text`; die Zeit liegt daneben wie in der App.
fn modell_in(pfad: &str, text: &str) -> Modell {
    let dateien = BTreeMap::from([
        (format!("{STD}time.wn"), TIME.to_owned()),
        (format!("{STD}{pfad}"), text.to_owned()),
    ]);
    let gelesen = Quelltext::lies_in(&format!("{STD}{pfad}"), text, &dateien).modell();
    assert!(gelesen.fehler.is_empty(), "{:#?}", gelesen.fehler);
    let laut: Vec<_> = gelesen
        .hinweise
        .iter()
        .filter(|h| !h.ursache.ist_leise())
        .collect();
    assert!(laut.is_empty(), "{laut:#?}");
    gelesen.modell.unwrap()
}

/// Die Werte einer gespeicherten Frage in der Einheit der Größen, in der Reihenfolge `namen`.
fn antwort(m: &Modell, frage: &str, namen: &[&str]) -> Vec<f64> {
    let gespeichert = m.frage(frage).unwrap();
    let stellung = gespeichert
        .stellung()
        .unwrap_or_else(|| panic!("{frage}: {:?}", gespeichert.hindernisse()));
    let struktur = Struktur::neu(stellung.modell(m));
    let geprueft = struktur.pruefe(stellung.frage()).unwrap();
    let loesung = Ort::neu(&geprueft, stellung.belegung())
        .and_then(Ort::loese)
        .unwrap_or_else(|f| panic!("{frage}: {f:?}"));
    namen
        .iter()
        .map(|n| {
            loesung
                .wert(m.groesse_id(n).unwrap_or_else(|| panic!("{n} fehlt")))
                .unwrap_or_else(|| panic!("{frage}: {n} ohne Wert"))
        })
        .collect()
}

fn gleich(ist: f64, soll: f64, was: &str) {
    nahe(ist, soll, 1e-9, was);
}

/// Gleich bis auf den Anteil `genau` (Verläufe rechnet der Löser auf etwa 1e-9 genau, die
/// Lage eines Höchstwerts auf seinem Netz weniger genau).
fn nahe(ist: f64, soll: f64, genau: f64, was: &str) {
    assert!(
        (ist - soll).abs() <= genau * soll.abs().max(1.0),
        "{was}: {ist:.12e} statt {soll:.12e}"
    );
}

fn translation() -> Modell {
    modell_in("mechanik/translation.wn", TRANSLATION)
}

fn gleichstrom() -> Modell {
    modell_in("elektrik/gleichstrom.wn", GLEICHSTROM)
}

fn waermeleitung() -> Modell {
    modell_in("thermik/waermeleitung.wn", WAERMELEITUNG)
}

/// Stab, Feder k1, dahinter k2 ∥ k3, Zug 100 N: Längungen F/c, Kraft teilt sich hälftig.
/// Kraftmesser vor k1 sieht den vollen Zug, Abstandsmesser die Längung von k1, Wegmesser
/// den Weg des Endes.
#[test]
fn federnetz() {
    let m = translation();
    let w = antwort(
        &m,
        "Network",
        &[
            "rod.b.s",
            "rod.sig",
            "load.F",
            "stretch.d",
            "tip.s",
            "k2.b.F",
            "k3.b.F",
            "ground.a.F",
        ],
    );
    let stab = 100.0 / (210e3 * 100.0 / 1000.0);
    gleich(w[0], stab, "rod.b.s");
    gleich(w[1], 1.0, "rod.sig");
    gleich(w[2], 100.0, "Kraftmesser");
    gleich(w[3], 100.0, "Längung k1");
    gleich(w[4], stab + 100.0 + 50.0, "Weg des Endes");
    gleich(w[5], 50.0, "k2.b.F");
    gleich(w[6], 50.0, "k3.b.F");
    gleich(w[7], 100.0, "Lagerkraft");
}

/// Spannungsteiler 10 V, R1 = 1 kΩ, R2 ∥ RL = 1 kΩ ∥ 2 kΩ; mit 1 mA Einspeisung nach der
/// Knotenregel (10 − v)/R1 + I = v/R2 + v/RL. Spannungsmesser an der Last, Strommesser
/// vor R1.
#[test]
fn spannungsteiler() {
    let m = gleichstrom();
    let w = antwort(&m, "Divider", &["vm.U", "am.I", "rl.p.i", "rl.P"]);
    let parallel = 1000.0 * 2000.0 / 3000.0;
    let v = 10.0 * parallel / (1000.0 + parallel);
    gleich(w[0], v, "v");
    gleich(w[1], (10.0 - v) / 1000.0, "i1");
    gleich(w[2], v / 2000.0, "iL");
    gleich(w[3], v * v / 2000.0, "PL");
    let w = antwort(&m, "Injection", &["vm.U", "am.I"]);
    let v = (10.0 / 1000.0 + 1e-3) / (1.0 / 1000.0 + 1.0 / 1000.0 + 1.0 / 2000.0);
    gleich(w[0], v, "v");
    gleich(w[1], (10.0 - v) / 1000.0, "i1");
}

/// Wand als Reihe von Wärmewiderständen 1/(alpha A) + s/(lambda A) + 1/(alpha A); die Sonne
/// außen teilt sich nach den Widerständen zu beiden Seiten. Wärmestrommesser vor der Wand,
/// Thermometer außen an der Wand (in °C), Differenz über die Wand.
#[test]
fn wand_mit_konvektion() {
    let m = waermeleitung();
    let (r_i, r_w, r_a) = (1.0 / (8.0 * 10.0), 0.24 / (0.8 * 10.0), 1.0 / (25.0 * 10.0));
    let q = 30.0 / (r_i + r_w + r_a);
    let w = antwort(&m, "Loss", &["flux.Q", "wall.a.T", "surface.T", "drop.dT"]);
    gleich(w[0], q, "Q");
    gleich(w[1], 273.15 + 20.0 - q * r_i, "T innen");
    gleich(w[2], -10.0 + q * r_a, "T außen in °C");
    gleich(w[3], q * r_w, "Differenz über die Wand");
    let w = antwort(&m, "Sun", &["flux.Q"]);
    gleich(w[0], q - 200.0 * r_a / (r_i + r_w + r_a), "Q mit Sonne");
}

/// Brücke im Abgleich (vier gleiche Widerstände): Die Brückenspannung ist null, also auch
/// ihre Änderung mit der Quellspannung. Die Quelle wirkt trotzdem strukturell und steht als
/// Wirkung 0 in der Antwort, statt zu fehlen; fehlen hieße „kein Weg zum Ergebnis“.
#[test]
fn bruecke_im_abgleich_zeigt_quelle_mit_null() {
    let text = format!(
        "{GLEICHSTROM}\n{}",
        "\
part b1: Resistor
part b2: Resistor (p = b1.n)
part b3: Resistor (p = b1.p)
part b4: Resistor (p = b3.n, n = b2.n)
part bq: VoltageSource (p = b3.p, n = b4.n)
part bg: Ground (p = bq.p)
point BStart: b1.R = 1000[Ohm], b2.R = 1000[Ohm], b3.R = 1000[Ohm], b4.R = 1000[Ohm], bq.U = 10[V]
question Bridge
    known b1.R = 1000[Ohm], b2.R = 1000[Ohm], b3.R = 1000[Ohm], b4.R = 1000[Ohm]
    known bq.U = 10[V]
    find  bdV
    start BStart
end
quantity bdV [V] .. = b1.n.v - b3.n.v
"
    );
    let m = modell_in("elektrik/gleichstrom.wn", &text);
    let stellung = m.frage("Bridge").unwrap().stellung().unwrap();
    let struktur = Struktur::neu(stellung.modell(&m));
    let geprueft = struktur.pruefe(stellung.frage()).unwrap();
    let loesung = Ort::neu(&geprueft, stellung.belegung())
        .and_then(Ort::loese)
        .unwrap();
    let antwort = wirknetz_kern::Antwort::aus(&loesung).unwrap();
    let e = antwort.ergebnisse().first().unwrap();
    gleich(e.wert(), 0.0, "Brückenspannung");
    let u = e
        .wirkung(m.groesse_id("bq.U").unwrap())
        .unwrap_or_else(|| panic!("Quellspannung fehlt in den Wirkungen"));
    assert_eq!(
        u.einfluss().richtung(),
        wirknetz_kern::Richtung::KeinEinfluss
    );
    assert_eq!(e.wirkungen().len(), 5, "vier Widerstände und die Quelle");
}

/// Schwinger m = 2 kg, c = 0,2 N/mm, d = 8 N·s/m, Kraftsprung 100 N aus der Ruhe.
/// Stationär: F/c = 500 mm, die Wand trägt die Kraft. Über 2 s: ω0 = √(c/m) = 10 1/s,
/// D = d/(2√(c m)) = 0,2, `s_max` = 500 mm (1 + exp(−πD/√(1−D²))) = 763,31 mm bei
/// t = π/(ω0 √(1−D²)) = 0,3206 s.
#[test]
fn schwinger() {
    let m = translation();
    let w = antwort(&m, "Rest", &["m1.a.s", "post.a.F"]);
    gleich(w[0], 500.0, "Ruhelage");
    gleich(w[1], 100.0, "Wandkraft");
    let w = antwort(&m, "Step", &["s_max", "t_max"]);
    let d = 8.0 / (2.0 * (200.0_f64 * 2.0).sqrt());
    let wurzel = (1.0 - d * d).sqrt();
    nahe(
        w[0],
        500.0 * (1.0 + (-std::f64::consts::PI * d / wurzel).exp()),
        1e-8,
        "s_max",
    );
    nahe(w[1], std::f64::consts::PI / (10.0 * wurzel), 1e-6, "t_max");
}

/// Kondensator 1 mF über 1 kΩ und Spule 2 H hinter 5 Ω an 10 V. Stationär sperrt der
/// Kondensator (volle 10 V) und die Spule leitet (10 V/5 Ω = 2 A). Über die Zeit:
/// 10 V (1 − e^(−1)) = 6,3212 V nach τ = R C = 1 s, 2 A (1 − e^(−1)) = 1,2642 A nach
/// τ = L/R = 0,4 s.
#[test]
fn kondensator_und_spule() {
    let m = gleichstrom();
    let w = antwort(&m, "Steady", &["c1.u", "l1.a.i", "am.I"]);
    gleich(w[0], 10.0, "Kondensator stationär");
    gleich(w[1], 2.0, "Spule stationär");
    gleich(
        w[2],
        10.0 / (1000.0 + 1000.0 * 2000.0 / 3000.0),
        "Teiler unberührt",
    );
    let anteil = 1.0 - (-1.0_f64).exp();
    let w = antwort(&m, "Charge", &["u_max"]);
    nahe(w[0], 10.0 * anteil, 1e-8, "RC nach 1 s");
    let w = antwort(&m, "Coil", &["i_max"]);
    nahe(w[0], 2.0 * anteil, 1e-8, "RL nach 0,4 s");
}

/// Zwei Wärmekapazitäten 300 J/K und 200 J/K auf einem Knoten kühlen über 5 W/K an 20 °C
/// ab, von 80 °C. Stationär: 20 °C, kein Wärmestrom. Über 100 s = τ: 20 °C + 60 K/e =
/// 42,0728 °C; die zweite übernimmt die Anfangstemperatur der ersten.
#[test]
fn zwei_waermekapazitaeten() {
    let m = waermeleitung();
    let w = antwort(&m, "Settled", &["c1.a.T", "cool.a.Q"]);
    gleich(w[0], 293.15, "Temperatur stationär in K");
    gleich(w[1], 0.0, "kein Wärmestrom");
    let w = antwort(&m, "Cooling", &["T_low", "c2.T_0"]);
    nahe(
        w[0],
        20.0 + 60.0 * (-1.0_f64).exp(),
        1e-8,
        "nach 100 s in °C",
    );
    gleich(w[1], 80.0, "Anfang der zweiten");
}

/// Quentins Vollbrücke (2026-12-14): `V_brücke` ohne Bereich ist frei. Der Verlauf über den
/// ersten Widerstand läuft durch den Abgleich bei 1000 Ω, links und rechts mit Lösungen,
/// und die Brückenspannung wechselt ihr Vorzeichen.
#[test]
fn bruecke_verlauf_durch_den_abgleich() {
    use wirknetz_kern::{Belegung, Ende, Frage, Verlaufsfrage, verlauf};
    let text = format!(
        "{GLEICHSTROM}\n{}",
        "\
part resistor: Resistor
part resistor2: Resistor (p = resistor.n)
part resistor3: Resistor (p = resistor.p)
part resistor4: Resistor (p = resistor3.n, n = resistor2.n)
part voltageSource: VoltageSource (p = resistor3.p, n = resistor4.n)
part ground: Ground (p = voltageSource.p)
quantity V_brücke [V] = resistor.n.v - resistor3.n.v \"Voltmeter\"
"
    );
    let gelesen = modell_in("elektrik/gleichstrom.wn", &text);
    let m = gelesen.stationaer();
    let bekannt = [
        ("resistor.R", 1000.0),
        ("resistor2.R", 1000.0),
        ("resistor3.R", 1000.0),
        ("resistor4.R", 1000.0),
        ("voltageSource.U", 10.0),
    ];
    let namen: Vec<&str> = bekannt.iter().map(|(n, _)| *n).collect();
    let struktur = Struktur::neu(m);
    let frage = struktur
        .pruefe(&Frage::aus_namen(m, &namen, &["V_brücke"]).unwrap())
        .unwrap();
    let mut belegung = Belegung::neu();
    for (n, w) in bekannt {
        belegung.setze(m.groesse_id(n).unwrap(), w);
    }
    let r1 = m.groesse_id("resistor.R").unwrap();
    let v = verlauf(&frage, &belegung, &Verlaufsfrage::neu(r1)).unwrap();
    assert_eq!(v.ende_unten(), &Ende::Vollstaendig, "{:?}", v.ende_unten());
    assert_eq!(v.ende_oben(), &Ende::Vollstaendig, "{:?}", v.ende_oben());
    let ziel = m.groesse_id("V_brücke").unwrap();
    let werte: Vec<f64> = v
        .punkte()
        .iter()
        .map(|p| p.wert(ziel).unwrap().wert())
        .collect();
    assert!(werte.len() > 10);
    assert!(
        werte.first().unwrap() * werte.last().unwrap() < 0.0,
        "{werte:?}"
    );
}

/// Dieselbe Brücke mit `V_brücke [V] 0..`: Hinter dem Abgleich würde die Spannung negativ.
/// Die Seite endet und nennt `V_brücke` am unteren Rand, statt stumm leer zu bleiben.
#[test]
fn bruecke_positiv_nennt_den_rand() {
    use wirknetz_kern::{Belegung, Ende, Frage, Rand, Verlaufsfrage, verlauf};
    let text = format!(
        "{GLEICHSTROM}\n{}",
        "\
part resistor: Resistor
part resistor2: Resistor (p = resistor.n)
part resistor3: Resistor (p = resistor.p)
part resistor4: Resistor (p = resistor3.n, n = resistor2.n)
part voltageSource: VoltageSource (p = resistor3.p, n = resistor4.n)
part ground: Ground (p = voltageSource.p)
quantity V_brücke [V] 0.. = resistor.n.v - resistor3.n.v \"Voltmeter\"
"
    );
    let gelesen = modell_in("elektrik/gleichstrom.wn", &text);
    let m = gelesen.stationaer();
    let bekannt = [
        ("resistor.R", 900.0),
        ("resistor2.R", 1000.0),
        ("resistor3.R", 1000.0),
        ("resistor4.R", 1000.0),
        ("voltageSource.U", 10.0),
    ];
    let namen: Vec<&str> = bekannt.iter().map(|(n, _)| *n).collect();
    let struktur = Struktur::neu(m);
    let frage = struktur
        .pruefe(&Frage::aus_namen(m, &namen, &["V_brücke"]).unwrap())
        .unwrap();
    let mut belegung = Belegung::neu();
    for (n, w) in bekannt {
        belegung.setze(m.groesse_id(n).unwrap(), w);
    }
    let r1 = m.groesse_id("resistor.R").unwrap();
    let ziel = m.groesse_id("V_brücke").unwrap();
    let v = verlauf(&frage, &belegung, &Verlaufsfrage::neu(r1)).unwrap();
    assert_eq!(v.ende_unten(), &Ende::Vollstaendig, "{:?}", v.ende_unten());
    let am_rand = match v.ende_oben().clone() {
        Ende::AstEndet { am_rand, .. } | Ende::NichtLoesbar { am_rand, .. } => am_rand,
        andere => panic!("{andere:?}"),
    };
    assert!(
        am_rand
            .iter()
            .any(|r| r.groesse() == ziel && r.rand() == Rand::Unten),
        "{am_rand:?}"
    );
}
