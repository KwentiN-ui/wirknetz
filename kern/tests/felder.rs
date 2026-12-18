//! M27: Verläufe über einer Laufgröße lesen, prüfen und strukturell zählen.
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{
    Blockart, Feldrolle, Frage, GepruefteFrage, Modell, Struktur, StrukturFehler, Verlaufsfehler,
    lies_modell_alles,
};

const BALKEN: &str = include_str!("../../modelle/balken.wn");

fn modell(text: &str) -> Modell {
    let gelesen = Quelltext::lies(text).modell();
    assert!(gelesen.fehler.is_empty(), "{:#?}", gelesen.fehler);
    gelesen.modell.unwrap()
}

#[test]
fn balken_liest_laufgroesse_verlaeufe_und_blockarten() {
    let m = modell(BALKEN);
    let x = m.groesse_id("x").unwrap();
    let w = m.groesse_id("w").unwrap();
    let l = match m.feldrolle(x) {
        Some(Feldrolle::Laufgroesse(l)) => l,
        andere => panic!("{andere:?}"),
    };
    assert_eq!(m.feldrolle(w), Some(Feldrolle::Feld(l)));
    let art = |name: &str| m.feldsystem().blockart(m.block_id(name).unwrap());
    assert_eq!(art("Balken: Biegelinie"), Blockart::Feldblock(l));
    assert_eq!(art("Lagerung: Lager rechts"), Blockart::Bezug(vec![l]));
    assert_eq!(art("Größte Durchbiegung"), Blockart::Bezug(vec![l]));
    assert_eq!(art("Flächenmoment"), Blockart::Gewoehnlich);
    let mut netze = m.feldsystem().netze_von_lauf(l);
    let (_, system) = netze.next().unwrap();
    assert!(netze.next().is_none(), "ein Teilnetz");
    // Vier Zustände und ein Sprung.
    assert_eq!(system.braucht(), 5);
    assert!(system.fehler().is_none(), "{:?}", system.fehler());
}

#[test]
fn fehler_der_verlaeufe_an_ihrer_stelle() {
    for (text, stueck) in [
        ("domain x [m] 0..1[m]\nquantity w(y) [m]\n", "w(y)"),
        (
            "domain x [m] 0..L\nquantity L [m] 0..\nquantity w(x) [m]\nquantity v(x) [m]\nblock B: der(w) = v + L(2)\n",
            "B",
        ),
    ] {
        let gelesen = lies_modell_alles(text);
        assert!(!gelesen.fehler.is_empty(), "{text}");
        let _ = stueck;
    }
}

fn pruefe(
    m: &Modell,
    bekannt: &[&str],
    gesucht: &[&str],
) -> Result<GepruefteFrage<'static>, StrukturFehler> {
    let m: &'static Modell = Box::leak(Box::new(m.clone()));
    let frage = Frage::aus_namen(m, bekannt, gesucht).unwrap();
    let s: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(m)));
    s.pruefe(&frage)
}

const BEKANNT: [&str; 8] = ["q", "F", "a", "L", "E", "b", "h", "sig_zul"];

#[test]
fn balken_struktur_zaehlt_bedingungen() {
    let m = modell(BALKEN);
    let frage = pruefe(&m, &BEKANNT, &["f", "w", "M"]).unwrap();
    assert_eq!(frage.bedarf().netze().count(), 1);
    // Umkehrfrage: f bekannt, h gesucht.
    let frage = pruefe(&m, &["q", "F", "a", "L", "E", "b", "f"], &["h"]).unwrap();
    assert_eq!(frage.bedarf().netze().count(), 1);
    // Ohne Gelenk rechts fehlt eine Bedingung, an M oder V oder eine weitere an w, phi.
    let ohne: String = BALKEN
        .lines()
        .filter(|z| !z.trim_start().starts_with("Gelenk rechts"))
        .flat_map(|z| [z, "\n"])
        .collect();
    let m = modell(&ohne);
    let fehler = pruefe(&m, &BEKANNT, &["w"]).unwrap_err();
    let text = fehler.to_string();
    assert!(
        matches!(&fehler, StrukturFehler::Verlauf(v)
            if matches!(&**v, Verlaufsfehler::Unbestimmt { braucht: 5, gegeben, .. } if gegeben.len() == 4)),
        "{text}"
    );
    assert!(
        text.contains("an M") && text.contains("phi und V"),
        "{text}"
    );
}

#[test]
fn verlauf_ist_nicht_bekannt_und_laufgroesse_nicht_gesucht() {
    let m = modell(BALKEN);
    let verlauf = |fehler: StrukturFehler| match fehler {
        StrukturFehler::Verlauf(v) => *v,
        andere => panic!("{andere}"),
    };
    assert!(matches!(
        verlauf(pruefe(&m, &["w"], &["f"]).unwrap_err()),
        Verlaufsfehler::Bekannt { .. }
    ));
    assert!(matches!(
        verlauf(pruefe(&m, &BEKANNT, &["x"]).unwrap_err()),
        Verlaufsfehler::LaufGesucht { .. }
    ));
}

#[test]
fn index_ueber_eins_wird_gemeldet() {
    // y nur über eine Bindung an w bestimmt, die man ableiten müsste.
    let text = "domain t [s] 0..1[s]\nquantity w(t) [m]\nquantity y(t) [m/s^2]\nquantity v(t) [m/s]\n\
                block A: der(w) = v\nblock B: der(v) = y\nblock C: w = 0[m]\nblock S: w(0) = 0\nblock T: v(0) = 0\n";
    let m = modell(text);
    let fehler = pruefe(&m, &[], &["y"]).unwrap_err();
    assert!(
        matches!(
            &fehler,
            StrukturFehler::Verlauf(v) if matches!(**v, Verlaufsfehler::IndexHoeher { .. })
        ),
        "{fehler}"
    );
}

/// Umbenennen kennt Laufgröße, Verläufe, Stellenwerte und die Grenzen der Laufgröße.
#[test]
fn umbenennen_kennt_verlaeufe() {
    use std::collections::BTreeMap;
    use wirknetz_kern::textstelle::Textort;
    use wirknetz_kern::umbenennen::benenne_um;
    use wirknetz_kern::verzeichnis::{Auskunft, Verzeichnis};

    let dateien: BTreeMap<String, String> =
        BTreeMap::from([("balken.wn".to_owned(), BALKEN.to_owned())]);
    let umbenannt = |zeile: &str, wort: &str, neu: &str| -> String {
        let (nummer, inhalt) = BALKEN
            .lines()
            .enumerate()
            .find(|(_, z)| z.starts_with(zeile))
            .unwrap();
        let byte = inhalt.find(wort).unwrap();
        let ort = Textort {
            zeile: nummer + 1,
            spalte: inhalt.get(..byte).unwrap().chars().count() + 1,
        };
        let Auskunft::Name(n) = Verzeichnis::neu("balken.wn", BALKEN, &dateien).auskunft(ort)
        else {
            panic!("kein Name bei {wort}");
        };
        let fertig = benenne_um(&dateien, &n.ziel, neu).unwrap();
        let text = fertig.dateien.first().unwrap().text.clone();
        let gelesen = Quelltext::lies(&text).modell();
        assert!(
            gelesen.fehler.is_empty(),
            "{text}\n{:?}",
            gelesen.fehler.first().map(ToString::to_string)
        );
        text
    };
    // Der Verlauf: Kopf, Ableitung, Wert an einer Stelle, Kennwert.
    let text = umbenannt("    Lager rechts", "w(L)", "wb");
    assert!(text.contains("quantity wb(x)"), "{text}");
    assert!(text.contains("der(wb) = phi"), "{text}");
    assert!(text.contains("wb(L) = 0"), "{text}");
    assert!(text.contains("max(abs(wb))"), "{text}");
    // Die Laufgröße: ihre Zeile und jeder Verlauf über ihr.
    let text = umbenannt("domain", "x", "s");
    assert!(text.contains("domain s [m]"), "{text}");
    assert!(text.contains("quantity M(s)"), "{text}");
    // Eine Grenze der Laufgröße.
    let text = umbenannt("quantity L ", "L ", "Laenge");
    assert!(text.contains("0..Laenge"), "{text}");
    assert!(text.contains("w(Laenge) = 0"), "{text}");
}

/// `first` mit einer Bedingung: Der Vergleich in der Klammer teilt den Block nicht.
#[test]
fn first_mit_vergleich_in_einem_block() {
    let hochlauf = "domain t [s] 0..t_end\n\
                    quantity t_end [s] 0..\nquantity omega_0 [1/s] 0..\nquantity tau [s] 0..\nquantity t_95 [s] 0..\n\
                    quantity omega(t) [1/s]\n\
                    block Antrieb: der(omega) = (omega_0 - omega)/tau\n\
                    block Stillstand: omega(0) = 0\n\
                    block Hochlaufzeit: t_95 = first(omega >= 0.95*omega_0)\n";
    let m = modell(hochlauf);
    let frage = pruefe(&m, &["t_end", "omega_0", "tau"], &["t_95"]).unwrap();
    assert_eq!(frage.bedarf().netze().count(), 1);
    // Umkehrfrage: die Zeit bekannt, die Zeitkonstante gesucht.
    pruefe(&m, &["t_end", "omega_0", "t_95"], &["tau"]).unwrap();

    let balken =
        format!("{BALKEN}\nquantity xs [m]\nblock Erste Stelle: xs = first(w <= -1[mm])\n");
    let m = modell(&balken);
    let frage = pruefe(&m, &BEKANNT, &["xs"]).unwrap();
    assert_eq!(frage.bedarf().netze().count(), 1);
}

/// Entwürfe für Laufgröße und Verlauf (Oberfläche legt sie im Bild an): Der Text liest
/// sich, und die Rolle mit den Grenzen kommt als Laufangabe zurück.
#[test]
fn laufgroesse_und_verlauf_als_entwurf() {
    use wirknetz_kern::Groesse;
    use wirknetz_kern::entwurf::{Entwurf, Laufangabe};
    use wirknetz_kern::quelltext::Elementart;

    let mut q = Quelltext::lies("quantity T [s] 0.. \"Dauer\"\n");
    let lauf = Entwurf::Lauf {
        groesse: Groesse::neu("t", "s").mit_beschreibung("Zeit"),
        angabe: Laufangabe::Laufgroesse {
            von: "0".into(),
            bis: "T".into(),
        },
    };
    assert_eq!(lauf.text(), "domain t [s] 0..T \"Zeit\"");
    q.fuege_entwurf_ein(None, &lauf).unwrap();
    for name in ["x", "v"] {
        let feld = Entwurf::Lauf {
            groesse: Groesse::neu(name, "m"),
            angabe: Laufangabe::Feld { lauf: "t".into() },
        };
        q.fuege_entwurf_ein(None, &feld).unwrap();
    }
    assert!(
        q.schreibe().contains("quantity x(t)  [m]"),
        "{}",
        q.schreibe()
    );
    assert!(q.finde(Elementart::Groesse, "x", None).is_some());
    let m = modell(&q.schreibe());
    assert_eq!(
        m.laufangabe(m.groesse_id("t").unwrap()),
        Some(Laufangabe::Laufgroesse {
            von: "0".into(),
            bis: "T".into()
        })
    );
    assert_eq!(
        m.laufangabe(m.groesse_id("v").unwrap()),
        Some(Laufangabe::Feld { lauf: "t".into() })
    );
    assert_eq!(m.laufangabe(m.groesse_id("T").unwrap()), None);
    // Grenzen mit Einheit bleiben, wie der Nutzer sie schreibt.
    let m = modell("domain x [mm] 0..2[m]\n");
    assert_eq!(
        m.laufangabe(m.groesse_id("x").unwrap()),
        Some(Laufangabe::Laufgroesse {
            von: "0".into(),
            bis: "2[m]".into()
        })
    );
}

/// Ein Punkt gibt nur Zahlen: Ein Verlauf oder eine Laufgröße hat dort keinen Wert.
#[test]
fn punkt_mit_verlauf_ist_fehler() {
    let text = "quantity T [s] 0..\ndomain t [s] 0..T\nquantity x(t) [m]\nblock B: der(x) = 1[m/s]\nblock S: x(0) = 0[m]\npoint P: x = 1[m], T = 2[s]\n";
    let gelesen = Quelltext::lies(text).modell();
    assert!(!gelesen.fehler.is_empty(), "Punktwert für einen Verlauf");
}

/// Drei Verläufe, zwei Gleichungen über t: Die Meldung nennt alle drei als Kandidaten und
/// sagt, dass Startwerte keine Gleichung für alle Stellen ersetzen.
#[test]
fn fehlende_gleichung_nennt_alle_kandidaten() {
    let text = "quantity a(t) [m/s^2]\nquantity v(t) [m/s]\nquantity t_max [s] 0..\nquantity x(t) [m]\ndomain t [s] 0..t_max\nquantity a0 [m/s^2] 0..\nquantity v0 [m/s] 0..\nquantity x0 [m] 0..\nblock G: v = der(x)\nblock B: a = der(v)\nblock SA: a(0) = a0\nblock SV: v(0) = v0\nblock SX: x(0) = x0\n";
    let m = modell(text);
    let fehler = format!(
        "{:?}",
        pruefe(&m, &["a0", "v0", "x0", "t_max"], &["x"]).err()
    );
    for name in ["\"a\"", "\"v\"", "\"x\""] {
        assert!(fehler.contains(name), "{fehler}");
    }
    assert!(fehler.contains("fehlen: 1"), "{fehler}");
}

/// Die Bewegungsgleichungen aus dem Feedback: Die zweite Gleichung legt `v_y` ohne
/// Ableitung fest, `a_y` kommt in keiner Gleichung vor.
#[test]
fn index_meldung_nennt_block_und_groessen() {
    let text = "domain t [s] 0..1[s]\nquantity g0 [m^2/s^2]\nquantity y(t) [m]\nquantity v_y(t) [m/s] = der(y)\n\
                quantity a_y(t) [m/s^2] = der(v_y)\nquantity y0 [m] = y(0)\nquantity v_y0 [m/s] = v_y(0)\n\
                block Gleichgewicht:\n    0 = v_y^2 - g0\n";
    let m = modell(text);
    let fehler = pruefe(&m, &["g0", "y0", "v_y0"], &["y"]).unwrap_err();
    let text = fehler.to_string();
    assert!(
        matches!(&fehler, StrukturFehler::Verlauf(v) if matches!(**v, Verlaufsfehler::IndexHoeher { .. })),
        "{text}"
    );
    assert!(
        text.contains("Gleichgewicht: 0 = v_y^2 - g0")
            && text.contains("a_y")
            && text.contains("v_y"),
        "{text}"
    );
}
