//! K9 A3: Fragen an ein Modell mit geteilter Zeit, stationär ohne `span` und über eine
//! Spanne. Der Schwinger aus Masse, Feder, Dämpfer und Kraftsprung rechnet in beiden
//! Fällen wirklich (Handrechnung im Konzept der Laufgrößen, Tabelle K10).
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use std::collections::HashMap;

use wirknetz_kern::lesen::{LeseUrsache, lies_modell_alles_mit};
use wirknetz_kern::{
    Belegung, Bestes, Frage, FragenFehler, Fragestellung, Loesung, Mehrstart, Modell, Ort,
    Struktur, Unschaerfesuche, Wirkform, Zeitspanne,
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

/// Die Werte der Probe: m = 2 kg, c = 0,2 N/mm, d = 8 N·s/m, F = 100 N, aus der Ruhe.
const WERTE: [(&str, f64); 7] = [
    ("wall.s0", 0.0),
    ("k.c", 0.2),
    ("dd.d", 8.0),
    ("m1.m", 2.0),
    ("pull.F", 100.0),
    ("m1.s_0", 0.0),
    ("m1.v_0", 0.0),
];

fn gelesen(text: &str) -> wirknetz_kern::lesen::Gelesen {
    let dateien: HashMap<String, String> = [("time.wn", ZEIT), ("mech.wn", MECH)]
        .into_iter()
        .map(|(p, t)| (p.to_owned(), t.to_owned()))
        .collect();
    lies_modell_alles_mit(text, &dateien)
}

fn modell(text: &str) -> &'static Modell {
    let g = gelesen(text);
    assert!(g.fehler.is_empty(), "{:#?}", g.fehler);
    Box::leak(Box::new(g.modell.unwrap()))
}

fn loese(
    m: &'static Modell,
    bekannt: &[(&str, f64)],
    gesucht: &[&str],
    spanne: Option<&Zeitspanne>,
) -> Loesung<'static, 'static> {
    let namen: Vec<&str> = bekannt.iter().map(|(n, _)| *n).collect();
    let mut frage = Frage::aus_namen(m, &namen, gesucht).unwrap();
    let mut b = Belegung::neu();
    for (n, w) in bekannt {
        b.setze(m.groesse_id(n).unwrap(), *w);
    }
    if let Some(spanne) = spanne {
        frage = frage.mit_spanne(spanne, &mut b).unwrap();
    }
    let s: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(m)));
    let gf = Box::leak(Box::new(s.pruefe(&frage).unwrap()));
    Ort::neu(gf, &b).unwrap().loese().unwrap()
}

fn wert(m: &Modell, los: &Loesung<'_, '_>, name: &str) -> f64 {
    los.wert(m.groesse_id(name).unwrap()).unwrap()
}

/// Ohne Spanne steht der Schwinger still: Weg = F/c = 500 mm. Anfangswerte und Kennwert
/// gibt es nur mit Zeitspanne.
#[test]
fn schwinger_stationaer() {
    let m = modell(SCHWINGER).stationaer();
    let los = loese(m, &WERTE[..5], &["k.b.s"], None);
    let s = wert(m, &los, "k.b.s");
    assert!((s - 500.0).abs() < 1e-6, "{s}");
    let mut nur: Vec<&str> = m
        .nur_mit_spanne()
        .iter()
        .map(|g| m.name(*g).unwrap())
        .collect();
    nur.sort_unstable();
    assert_eq!(nur, ["m1.s_0", "m1.v_0", "s_max"]);
}

/// Über 0..2 s schwingt er über: größter Weg 763,31 mm.
#[test]
fn schwinger_ueber_spanne() {
    let gelesen = modell(SCHWINGER);
    let m = gelesen.zeitlich();
    let spanne = Zeitspanne::lies(gelesen, "Time", "0[s]", "2[s]").unwrap();
    let los = loese(m, &WERTE, &["s_max"], Some(&spanne));
    let s = wert(m, &los, "s_max");
    assert!((s - 763.31).abs() < 0.01, "{s}");
}

const BEKANNT: &str = "wall.s0 = 0[mm], k.c = 0.2[N/mm], dd.d = 8[N*s/m], m1.m = 2[kg], \
                       pull.F = 100[N], m1.s_0 = 0[mm], m1.v_0 = 0[m/s]";

fn mit_fragen() -> &'static Modell {
    modell(&format!(
        "{SCHWINGER}
quantity T [s] \"Dauer\"
question Ruhe
    known {BEKANNT}
    uncertain pull.F = 90[N]..110[N]
    find k.b.s
end
question Sprung
    span Time = 0[s]..2[s]
    known {BEKANNT}
    uncertain pull.F = 90[N]..110[N]
    find s_max
end
question Formel
    span Time = 0[s]..T
    known {BEKANNT}, T = 2[s]
    find s_max
end
question Steifste
    known {BEKANNT}
    find k.b.s
    goal k.b.s min
    optimize k.c 0.1..0.4[N/mm]
end
question Ruhigste
    span Time = 0[s]..2[s]
    known {BEKANNT}
    find s_max
    goal s_max min
    optimize dd.d 4..20[N*s/m]
end
"
    ))
}

/// Die gespeicherte Frage an ihrem Modell, geprüft.
fn geprueft(
    m: &'static Modell,
    name: &str,
) -> (
    &'static Fragestellung,
    &'static wirknetz_kern::GepruefteFrage<'static>,
) {
    let stellung = m.frage(name).unwrap().stellung().unwrap();
    let an = stellung.modell(m);
    let s: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(an)));
    (
        stellung,
        Box::leak(Box::new(s.pruefe(stellung.frage()).unwrap())),
    )
}

fn antwort(m: &'static Modell, name: &str) -> (&'static Modell, Loesung<'static, 'static>) {
    let (stellung, gf) = geprueft(m, name);
    let los = Ort::neu(gf, stellung.belegung()).unwrap().loese().unwrap();
    (stellung.modell(m), los)
}

/// `d ln z / d ln x` aus dem Einfluss.
fn exponent(m: &Modell, los: &Loesung<'_, '_>, gesucht: &str, bekannt: &str) -> f64 {
    let (z, x) = (
        m.groesse_id(gesucht).unwrap(),
        m.groesse_id(bekannt).unwrap(),
    );
    let e = los.einfluss(z, x).unwrap();
    let (wz, wx) = (los.wert(z).unwrap(), los.wert(x).unwrap());
    match e.form() {
        Wirkform::Exponent => e.wert(),
        Wirkform::RelativJeEinheit => e.wert() * wx,
        Wirkform::EinheitenJeRelativ => e.wert() / wz,
        Wirkform::Steigung => e.wert() * wx / wz,
    }
}

/// Gespeicherte Fragen: ohne `span` stationär, mit `span` über die Zeit, die Grenze auch
/// als Formel. Der Einfluss läuft in beiden Fällen: stationär `s ∝ F/c`, über die Zeit
/// `s_max ∝ F` (lineares System aus der Ruhe).
#[test]
fn gespeicherte_fragen_und_einfluss() {
    let m = mit_fragen();
    assert!(
        m.frage("Ruhe")
            .unwrap()
            .stellung()
            .unwrap()
            .spanne()
            .is_none()
    );
    let (an, los) = antwort(m, "Ruhe");
    assert!((wert(an, &los, "k.b.s") - 500.0).abs() < 1e-6);
    assert!((exponent(an, &los, "k.b.s", "k.c") + 1.0).abs() < 1e-6);
    assert!((exponent(an, &los, "k.b.s", "pull.F") - 1.0).abs() < 1e-6);

    for name in ["Sprung", "Formel"] {
        let (an, los) = antwort(m, name);
        let s = wert(an, &los, "s_max");
        assert!((s - 763.31).abs() < 0.01, "{name}: {s}");
    }
    let (an, los) = antwort(m, "Sprung");
    let e = exponent(an, &los, "s_max", "pull.F");
    assert!((e - 1.0).abs() < 1e-3, "{e}");
}

/// Die Unschärfe von F (±10 %) ergibt in beiden Fällen ±10 % am Weg. Der Weg ist linear
/// in F: Die Ecken des Kastens genügen (vier Rechnungen).
#[test]
fn unschaerfe_in_beiden_faellen() {
    let m = mit_fragen();
    for (frage, gesucht, mitte) in [("Ruhe", "k.b.s", 500.0), ("Sprung", "s_max", 763.31)] {
        let (stellung, gf) = geprueft(m, frage);
        let an = stellung.modell(m);
        let ergebnis = Unschaerfesuche::neu(gf, stellung.belegung(), 4)
            .unwrap()
            .loese();
        let band = ergebnis
            .band(an.groesse_id(gesucht).unwrap())
            .unwrap()
            .band()
            .unwrap();
        let (klein, gross) = (band.kleinster().wert(), band.groesster().wert());
        assert!(
            (klein - 0.9 * mitte).abs() < 0.01 * mitte,
            "{frage}: {klein}"
        );
        assert!(
            (gross - 1.1 * mitte).abs() < 0.01 * mitte,
            "{frage}: {gross}"
        );
    }
}

/// Das Beste in beiden Fällen: stationär die steifste Feder, über die Zeit der stärkste
/// Dämpfer (weniger Überschwingen).
#[test]
fn bestes_in_beiden_faellen() {
    let m = mit_fragen();
    // Die Suche über die Zeit rechnet viele Verläufe (im Debug-Lauf über 60 s): nur im
    // Release-Lauf, den die CI auch für jeden PR fährt (Job „Tests (release)“).
    let faelle: &[(&str, &str, f64)] = if cfg!(debug_assertions) {
        &[("Steifste", "k.c", 0.4)]
    } else {
        &[("Steifste", "k.c", 0.4), ("Ruhigste", "dd.d", 20.0)]
    };
    for &(frage, frei, soll) in faelle {
        let (stellung, gf) = geprueft(m, frage);
        let an = stellung.modell(m);
        let ergebnis = Mehrstart::neu(&stellung.bestes(gf).unwrap().unwrap())
            .unwrap()
            .loese()
            .unwrap();
        let Bestes::Gefunden(g) = &ergebnis.bestes else {
            panic!("{frage}: {:?}", ergebnis.bestes);
        };
        let id = an.groesse_id(frei).unwrap();
        let wert = g.ort.frei().iter().find(|(g, _)| *g == id).unwrap().1;
        assert!((wert - soll).abs() < 1e-3 * soll, "{frage}: {wert}");
    }
}

/// `span` gilt nur für eine geteilte Laufgröße.
#[test]
fn spanne_nur_fuer_geteilte_laufgroesse() {
    let g = gelesen(&format!(
        "{SCHWINGER}\nquestion Q\n    span m1.m = 0[s]..1[s]\n    find k.b.s\nend\n"
    ));
    assert!(
        g.fehler
            .iter()
            .any(|f| matches!(&f.ursache, LeseUrsache::Frage(FragenFehler::Spanne(_)))),
        "{:#?}",
        g.fehler
    );
}

/// Steht `Time` selbst in einer Formel, ruht der Block ohne Spanne: Was nur er bestimmt,
/// gibt es nur mit Zeitspanne.
#[test]
fn zeit_in_formel_braucht_spanne() {
    let m = modell(&format!(
        "{SCHWINGER}\nimport \"time.wn\": Time\nquantity w [1/s] \"w\"\nquantity u(Time) [N] .. \"u\"\nblock Antrieb: u = 100[N]*sin(w*Time)\n"
    ));
    let s = m.stationaer();
    assert!(s.ruht(s.block_id("Antrieb").unwrap()));
    assert!(s.nur_mit_spanne().contains(&s.groesse_id("u").unwrap()));
    let frage = Frage::aus_namen(s, &["w"], &["u"]).unwrap();
    assert!(Struktur::neu(s).pruefe(&frage).is_err());
}

/// Anfangswerte stehen bei `Time = 0`: Eine Spanne ohne 0 meldet der Kern wie jede Stelle
/// außerhalb.
#[test]
fn spanne_ohne_null() {
    let gelesen = modell(SCHWINGER);
    let m = gelesen.zeitlich();
    let spanne = Zeitspanne::lies(gelesen, "Time", "1[s]", "2[s]").unwrap();
    let namen: Vec<&str> = WERTE.iter().map(|(n, _)| *n).collect();
    let mut b = Belegung::neu();
    for (n, w) in WERTE {
        b.setze(m.groesse_id(n).unwrap(), w);
    }
    let frage = Frage::aus_namen(m, &namen, &["s_max"])
        .unwrap()
        .mit_spanne(&spanne, &mut b)
        .unwrap();
    let struktur = Struktur::neu(m);
    let gf = struktur.pruefe(&frage).unwrap();
    let fehler = Ort::neu(&gf, &b).unwrap().loese().unwrap_err();
    // „die Stelle 0 liegt nicht im Bereich 1..2“
    assert!(fehler.to_string().contains("1..2"), "{fehler}");
}
