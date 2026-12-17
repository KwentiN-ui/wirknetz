//! Abnahme M20: Die Frage erklärt sich. Was einer gesuchten Größe fehlt (geprüfte
//! Vorschläge), was überzählig ist (nicht gebrauchte Bekannte, überbestimmte Stellen mit
//! beziffertem Widerspruch) und was ein Punkt festlegt (Eingang oder Folge).
#![expect(
    clippy::unwrap_used,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen"
)]

use wirknetz_kern::{
    Belegung, Blockkennung, Fehlend, Frage, GroesseId, Modell, Ort, Punktrolle, Struktur,
    StrukturFehler, Widerspruch, lies_modell,
};

const DRUCKFEDER: &str = include_str!("../../pruefung/modelle/druckfeder.wn");
const MESSGERAET: &str = include_str!("../../modelle/messgeraet.wn");
const KRAN_FRUEH: &str = include_str!("../../pruefung/modelle/kran_frueh.wn");
const KRAN_KATALOG: &str = include_str!("../../modelle/kran_katalog.wn");
const GETRIEBE_KETTE: &str = include_str!("../../modelle/getriebe_kette.wn");

fn fehlt(struktur: &Struktur<'_>, bekannt: &[&str], gesucht: &[&str]) -> Vec<Fehlend> {
    let frage = Frage::aus_namen(struktur.modell(), bekannt, gesucht).unwrap();
    // Ein anderer Fehler gibt eine leere Liste; die Tests prüfen ihre Länge.
    match struktur.pruefe(&frage).unwrap_err() {
        StrukturFehler::Unbestimmt { fehlt, .. } => fehlt,
        _ => Vec::new(),
    }
}

fn vorschlaege(fehlend: &Fehlend) -> Vec<Vec<&str>> {
    fehlend
        .vorschlaege()
        .iter()
        .map(|v| v.namen().iter().map(String::as_str).collect())
        .collect()
}

/// Jeder Vorschlag macht die Größe bestimmt, ohne etwas zu überbestimmen.
fn pruefe_vorschlaege(struktur: &Struktur<'_>, bekannt: &[&str], fehlend: &Fehlend) {
    let modell = struktur.modell();
    for vorschlag in fehlend.vorschlaege() {
        let mut alle: Vec<GroesseId> = bekannt
            .iter()
            .map(|n| modell.groesse_id(n).unwrap())
            .collect();
        alle.extend_from_slice(vorschlag.groessen());
        let frage = struktur
            .pruefe(&Frage::neu(alle, vec![fehlend.gesucht()]))
            .unwrap();
        assert!(struktur.ueberschuss(&frage).unwrap().stellen().is_empty());
    }
}

#[test]
fn druckfeder_nennt_den_nahen_und_den_weiten_weg() {
    let modell = lies_modell(DRUCKFEDER).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = Frage::aus_namen(&modell, &["F"], &["s"]).unwrap();
    let fehler = struktur.pruefe(&frage).unwrap_err();
    assert_eq!(
        fehler.to_string(),
        "unbestimmt: s; es fehlt 1 Gleichung oder bekannte Größe, z. B.: R; oder 4: d, D, n, G; oder 4: G, tau, L_c, m"
    );
    let fehlt = fehlt(&struktur, &["F"], &["s"]);
    assert_eq!(fehlt.len(), 1);
    assert_eq!(fehlt[0].gesucht(), modell.groesse_id("s").unwrap());
    assert_eq!(
        vorschlaege(&fehlt[0]),
        vec![
            vec!["R"],
            vec!["d", "D", "n", "G"],
            vec!["G", "tau", "L_c", "m"]
        ]
    );
    pruefe_vorschlaege(&struktur, &["F"], &fehlt[0]);
}

#[test]
fn satz_in_einzahl_und_mehrzahl() {
    let modell = lies_modell(DRUCKFEDER).unwrap();
    let struktur = Struktur::neu(&modell);
    // Der nahe Weg {d, D, F, k} fällt mit dem weiten zusammen: k folgt über w aus d und D
    // und wäre als Bekannte überbestimmt.
    let frage = Frage::aus_namen(&modell, &[], &["tau"]).unwrap();
    let fehler = struktur.pruefe(&frage).unwrap_err();
    assert_eq!(
        fehler.to_string(),
        "unbestimmt: tau; es fehlen 3 Gleichungen oder bekannte Größen, z. B.: F, d, D; oder 5: s, n, G, R, w; oder 5: s, G, R, w, L_c"
    );
    pruefe_vorschlaege(&struktur, &[], &fehlt(&struktur, &[], &["tau"])[0]);
    // Nur in einer Ungleichung: Nichts kann die Größe bestimmen.
    let frage = Frage::aus_namen(&modell, &[], &["tau_zul"]).unwrap();
    assert_eq!(
        struktur.pruefe(&frage).unwrap_err().to_string(),
        "unbestimmt: tau_zul; keine Gleichung legt die Größe fest"
    );
}

#[test]
fn auskunft_nur_fuer_die_unbestimmte_groesse() {
    // Messgerät: alpha folgt aus d und L, eps braucht den Rücken.
    let modell = lies_modell(MESSGERAET).unwrap();
    let struktur = Struktur::neu(&modell);
    let bekannt = ["S", "L", "b", "E", "d"];
    let fehlt_m = fehlt(&struktur, &bekannt, &["alpha", "eps"]);
    assert_eq!(fehlt_m.len(), 1);
    assert_eq!(fehlt_m[0].name(), "eps");
    assert_eq!(
        vorschlaege(&fehlt_m[0]),
        vec![vec!["h"], vec!["c"], vec!["W"]]
    );
    pruefe_vorschlaege(&struktur, &bekannt, &fehlt_m[0]);

    // Kran ohne Zahl der Räder: Die Trägermasse steht, die Gesamtmasse hängt an der Schleife.
    let modell = lies_modell(KRAN_FRUEH).unwrap();
    let struktur = Struktur::neu(&modell);
    let bekannt = [
        "Q", "L", "HK", "v_h", "H_max", "R_zul", "h", "b", "t_w", "t_f", "a", "sig_y", "D_R",
    ];
    let fehlt_k = fehlt(&struktur, &bekannt, &["m_T", "m_ges"]);
    assert_eq!(fehlt_k.len(), 1);
    assert_eq!(fehlt_k[0].name(), "m_ges");
    assert_eq!(
        vorschlaege(&fehlt_k[0]),
        vec![vec!["n_R"], vec!["m_KT"], vec!["R"]]
    );
    pruefe_vorschlaege(&struktur, &bekannt, &fehlt_k[0]);
}

/// Druckfeder mit Federrate und Geometrie zugleich bekannt, `s` gesucht; `R` wie angegeben.
fn widerspruch_bei(rate: f64) -> Widerspruch {
    let modell = lies_modell(DRUCKFEDER).unwrap();
    let struktur = Struktur::neu(&modell);
    let id = |n: &str| modell.groesse_id(n).unwrap();
    let frage = Frage::aus_namen(&modell, &["d", "D", "n", "G", "R", "F"], &["s"]).unwrap();
    let frage = struktur.pruefe(&frage).unwrap();

    let ueberschuss = struktur.ueberschuss(&frage).unwrap();
    let vier = [id("d"), id("D"), id("n"), id("G")];
    assert_eq!(ueberschuss.nicht_gebraucht(), vier);
    assert_eq!(ueberschuss.stellen().len(), 1);
    let stelle = ueberschuss.stellen().first().unwrap();
    assert_eq!(
        stelle.block(),
        Blockkennung::Modell(modell.block_id("Federrate").unwrap())
    );
    let mut fuenf = vec![id("d"), id("D"), id("n"), id("G"), id("R")];
    fuenf.sort_unstable();
    assert_eq!(stelle.bekannte(), fuenf);
    let mut gebraucht = vier.to_vec();
    gebraucht.sort_unstable();
    assert_eq!(stelle.nicht_gebraucht(), gebraucht);
    assert!(stelle.lauter_bekannte());

    let mut belegung = Belegung::aus_punkt(modell.punkt("Entwurf").unwrap());
    belegung.setze(id("R"), rate);
    // Die Antwort kommt trotzdem.
    let loesung = Ort::neu(&frage, &belegung).unwrap().loese().unwrap();
    assert!((loesung.wert(id("s")).unwrap() - 500.0 / rate).abs() < 1e-9);
    loesung.widerspruch(stelle, &belegung)
}

#[test]
fn ueberbestimmte_stelle_ist_hinweis_mit_beziffertem_widerspruch() {
    let genau = 81500.0 * 4.0_f64.powi(4) / (8.0 * 32.0_f64.powi(3) * 6.0);
    let Widerspruch::Widerspricht(a) = widerspruch_bei(20.0) else {
        panic!("Widerspruch erwartet");
    };
    assert!((a.links() - 20.0).abs() < 1e-12);
    assert!((a.rechts() - genau).abs() < 1e-9, "{}", a.rechts());
    assert!((a.rechts() - 13.265).abs() < 1e-3);
    assert!((a.relativ() - (20.0 - genau) / 20.0).abs() < 1e-12);

    // Gerundet eingegeben: ein kleiner Widerspruch, den die Oberfläche milde zeigen kann.
    let Widerspruch::Widerspricht(a) = widerspruch_bei(13.27) else {
        panic!("Widerspruch erwartet");
    };
    assert!((a.relativ() - 3.8e-4).abs() < 1e-5, "{}", a.relativ());

    assert!(matches!(widerspruch_bei(genau), Widerspruch::Stimmt(_)));
}

#[test]
fn stelle_ueber_gefolgerte_groessen_nennt_ihre_bekannten() {
    // d und D legen w fest, w legt k fest; das bekannte k ist damit doppelt bestimmt.
    let modell = lies_modell(DRUCKFEDER).unwrap();
    let struktur = Struktur::neu(&modell);
    let id = |n: &str| modell.groesse_id(n).unwrap();
    let frage = Frage::aus_namen(&modell, &["d", "D", "k", "F", "R"], &["s"]).unwrap();
    let frage = struktur.pruefe(&frage).unwrap();
    let ueberschuss = struktur.ueberschuss(&frage).unwrap();
    assert_eq!(ueberschuss.nicht_gebraucht(), [id("d"), id("D"), id("k")]);
    assert_eq!(ueberschuss.stellen().len(), 1);
    let stelle = &ueberschuss.stellen()[0];
    let mut drei = vec![id("d"), id("D"), id("k")];
    drei.sort_unstable();
    assert_eq!(stelle.bekannte(), drei);
    assert!(!stelle.lauter_bekannte());
    let mut belegung = Belegung::aus_punkt(modell.punkt("Entwurf").unwrap());
    belegung.setze(id("k"), 1.2);
    belegung.setze(id("R"), 13.0);
    let loesung = Ort::neu(&frage, &belegung).unwrap().loese().unwrap();
    assert_eq!(
        loesung.widerspruch(stelle, &belegung),
        Widerspruch::OhneZahl
    );

    // Eine Frage ohne Überschuss.
    let frage = Frage::aus_namen(&modell, &["F", "R"], &["s"]).unwrap();
    let frage = struktur.pruefe(&frage).unwrap();
    assert!(struktur.ueberschuss(&frage).unwrap().is_empty());
}

/// Die Eingänge jedes Punkts als bekannt und `m_ges` gesucht: bestimmt, nichts überbestimmt.
/// Der Kran besteht aus Waagen ohne Formel; welche Größen Eingang werden, sagt dort allein
/// die Reihenfolge des Punkts. Geprüft wird darum die Teilung, nicht die Namen.
fn kran_rollen(modell: &Modell) {
    let struktur = Struktur::neu(modell);
    let id = |n: &str| modell.groesse_id(n).unwrap();
    assert!(!modell.punkte().is_empty());
    for punkt in modell.punkte() {
        let rollen = struktur.rollen(punkt, &[id("m_ges")]).unwrap();
        assert_eq!(rollen.alle().len(), punkt.werte().len());
        assert_eq!(rollen.rolle(id("m_ges")), Some(Punktrolle::Folge));
        assert_eq!(rollen.rolle(id("Q")), Some(Punktrolle::Eingang));
        let frage = Frage::neu(rollen.eingaenge().collect(), vec![id("m_ges")]).mit_bezug(punkt);
        let frage = struktur.pruefe(&frage).unwrap();
        assert!(struktur.ueberschuss(&frage).unwrap().stellen().is_empty());
        // Ohne gesuchte Größe dieselbe Teilung: m_ges folgt ohnehin.
        assert_eq!(struktur.rollen(punkt, &[]).unwrap(), rollen);
    }
}

#[test]
fn punkt_des_krans_teilt_sich_in_eingang_und_folge() {
    let frueh = lies_modell(KRAN_FRUEH).unwrap();
    kran_rollen(&frueh);
    let katalog = lies_modell(KRAN_KATALOG).unwrap();
    kran_rollen(&katalog);
    // Die Spalten des Katalogs folgen aus der gewählten Zeile.
    let struktur = Struktur::neu(&katalog);
    let punkt = katalog.punkt("Beispielkran").unwrap();
    let rollen = struktur.rollen(punkt, &[]).unwrap();
    assert_eq!(rollen.rolle(katalog.groesse_id("sig_y").unwrap()), None);
    assert_eq!(
        rollen.eingaenge().count() + rollen.folgen().count(),
        punkt.werte().len()
    );
}

#[test]
fn gesuchte_groesse_im_punkt_ist_folge() {
    let modell = lies_modell(DRUCKFEDER).unwrap();
    let struktur = Struktur::neu(&modell);
    let id = |n: &str| modell.groesse_id(n).unwrap();
    let punkt = modell.punkt("Entwurf").unwrap();
    let alle = struktur.rollen(punkt, &[]).unwrap();
    assert_eq!(alle.folgen().count(), 0);
    let ohne_d = struktur.rollen(punkt, &[id("d")]).unwrap();
    assert_eq!(ohne_d.folgen().collect::<Vec<_>>(), vec![id("d")]);
}

#[test]
fn rollen_ueber_teile_hinweg() {
    // n2 steht außen und folgt aus Größen des Teils s1; s2.v folgt über n2 aus dem Teil s2.
    let text = format!(
        "{GETRIEBE_KETTE}\npoint Probe: s1.u = 2.857, n2 = 8.75[1/s], s1.d1 = 0.063[m], s2.v = 1.7[m/s], \
         s2.d1 = 0.06[m], s1.z1 = 21, s1.z2 = 60, s1.m = 0.003[m], s1.n = 25[1/s], s2.m = 0.004[m], s2.z1 = 15\n"
    );
    let modell = lies_modell(&text).unwrap();
    let struktur = Struktur::neu(&modell);
    let id = |n: &str| modell.groesse_id(n).unwrap();
    let rollen = struktur
        .rollen(modell.punkt("Probe").unwrap(), &[])
        .unwrap();
    let namen = |ids: Vec<GroesseId>| -> Vec<String> {
        ids.into_iter()
            .map(|g| modell.groesse(g).unwrap().name().to_owned())
            .collect()
    };
    assert_eq!(
        namen(rollen.eingaenge().collect()),
        ["s1.z1", "s1.z2", "s1.m", "s1.n", "s2.m", "s2.z1"]
    );
    assert_eq!(
        namen(rollen.folgen().collect()),
        ["s1.u", "n2", "s1.d1", "s2.v", "s2.d1"]
    );
    // Der Punkt des Modells nennt nur Eingänge.
    let punkt = modell.punkt("AP2_Stufe1").unwrap();
    let rollen = struktur.rollen(punkt, &[id("s1.sigH1")]).unwrap();
    assert_eq!(rollen.folgen().count(), 0);
}

/// Kette `x0 = k`, `x_i = 1.001 * x_(i-1)` ohne bekannte Größe: Die Auskunft bleibt linear
/// in dem, was die gesuchte Größe erreicht. Zeit mit
/// `cargo test --release --test erklaeren -- --nocapture`.
#[test]
fn auskunft_an_langer_kette() {
    use std::fmt::Write as _;
    let glieder = 100_000;
    let mut text = String::from("quantity k [1] 0..\nquantity x0 [1] 0..\nblock B0: x0 = k\n");
    for i in 1..=glieder {
        writeln!(
            text,
            "quantity x{i} [1]\nblock B{i}: x{i} = 1.001*x{}",
            i - 1
        )
        .unwrap();
    }
    let modell = lies_modell(&text).unwrap();
    let struktur = Struktur::neu(&modell);
    let letzte = format!("x{glieder}");
    let zeit = std::time::Instant::now();
    let fehlt = fehlt(&struktur, &[], &[&letzte]);
    println!(
        "{glieder} Glieder, unbestimmt: Auskunft in {:.2?}",
        zeit.elapsed()
    );
    assert_eq!(fehlt.len(), 1);
    let vorletzte = format!("x{}", glieder - 1);
    let davor = format!("x{}", glieder - 2);
    assert_eq!(
        vorschlaege(fehlt.first().unwrap()),
        vec![vec!["k"], vec![vorletzte.as_str()], vec![davor.as_str()]]
    );
}
