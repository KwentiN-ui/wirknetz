//! Weitere Lösungen (L1): Nach einer Lösung sucht der Kern je nichtlinearem Teil von einem
//! Raster aus nach anderen Lösungen. Die Aussage ist "mindestens"; gesagt wird nie "eindeutig".
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "Tests: Abbruch bei verletzter Annahme; Formelzeichen wie im Modell"
)]
use wirknetz_kern::{
    Auskunft, Belegung, Frage, Loesung, Modell, Ort, Struktur, Suchgrenze, lies_modell,
    loesungen_im_thread,
};

const RECHTECK: &str = "quantity x [m] 0.1..9.9\nquantity A [m^2] 0..\n\
quantity z [m] 0..\nblock Flaeche: A = x*(10[m] - x)\nblock Folge: z = 2*x + 1[m]\n";

fn auskunft(
    text: &str,
    bekannt: &[(&str, f64)],
    gesucht: &[&str],
    start: &[(&str, f64)],
    grenze: Suchgrenze,
) -> (Auskunft, Modell) {
    let modell = lies_modell(text).unwrap();
    let namen: Vec<&str> = bekannt.iter().map(|(n, _)| *n).collect();
    let struktur = Struktur::neu(&modell);
    let frage = struktur
        .pruefe(&Frage::aus_namen(&modell, &namen, gesucht).unwrap())
        .unwrap();
    let mut b = Belegung::neu();
    for (n, w) in bekannt.iter().chain(start) {
        b.setze(modell.groesse_id(n).unwrap(), *w);
    }
    let l: Loesung = Ort::neu(&frage, &b).unwrap().loese().unwrap();
    let a = l.weitere_loesungen(grenze, &mut || false).unwrap();
    (a, modell)
}

fn kurz(
    text: &str,
    bekannt: &[(&str, f64)],
    gesucht: &[&str],
    start: &[(&str, f64)],
) -> (Auskunft, Modell) {
    auskunft(text, bekannt, gesucht, start, Suchgrenze::default())
}

#[test]
fn quadratische_beziehung_hat_eine_nebenloesung() {
    let (a, m) = kurz(RECHTECK, &[("A", 16.0)], &["x", "z"], &[]);
    let x = m.groesse_id("x").unwrap();
    let z = m.groesse_id("z").unwrap();
    assert_eq!(a.teile.len(), 1, "{a:?}");
    let n = &a.teile[0].nebenloesungen;
    assert_eq!(n.len(), 1, "{a:?}");
    assert!((n[0].belegung[0].1 - 8.0).abs() < 1e-6);
    // Der zweite Teil ist von der Nebenlösung aus gerechnet.
    assert!(n[0].vollstaendig.is_ok());
    let wert = |g| n[0].gesucht.iter().find(|(h, _)| *h == g).unwrap().1;
    assert!((wert(x) - 8.0).abs() < 1e-6);
    assert!((wert(z) - 17.0).abs() < 1e-6);
    assert!(a.ohne_bereich.is_empty() && !a.begrenzt && !a.abgebrochen);
}

#[test]
fn mit_startpunkt_bei_sieben_ist_die_nebenloesung_die_kleine() {
    let (a, _) = kurz(RECHTECK, &[("A", 16.0)], &["x"], &[("x", 7.0)]);
    let n = &a.teile[0].nebenloesungen;
    assert_eq!(n.len(), 1, "{a:?}");
    assert!((n[0].belegung[0].1 - 2.0).abs() < 1e-6, "{a:?}");
}

#[test]
fn am_umkehrpunkt_gibt_es_keine_nebenloesung() {
    let (a, _) = kurz(RECHTECK, &[("A", 25.0)], &["x"], &[]);
    assert!(a.teile.is_empty(), "{a:?}");
}

#[test]
fn fallblock_nennt_den_anderen_fall() {
    let text = "quantity x [1] 0.1..10\nquantity y [1] 0..\n\
cases B:\n  if x < 5: y = x\n  else: y = 10 - x\n";
    let (a, _) = kurz(text, &[("y", 3.0)], &["x"], &[("x", 3.0)]);
    assert_eq!(a.teile.len(), 1, "{a:?}");
    let n = &a.teile[0].nebenloesungen;
    assert_eq!(n.len(), 1, "{a:?}");
    assert_eq!(n[0].faelle.len(), 1);
    assert_eq!(n[0].faelle[0].fall, 1);
    assert!((n[0].belegung[0].1 - 7.0).abs() < 1e-6);
}

#[test]
fn lineares_modell_kostet_keinen_zusaetzlichen_lauf() {
    let text = "quantity x [1] 0..\nquantity y [1] 0..\nblock P: y = 2*x + 1\n";
    let modell = lies_modell(text).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = struktur
        .pruefe(&Frage::aus_namen(&modell, &["y"], &["x"]).unwrap())
        .unwrap();
    let mut b = Belegung::neu();
    b.setze(modell.groesse_id("y").unwrap(), 5.0);
    let l = Ort::neu(&frage, &b).unwrap().loese().unwrap();
    let vorher = loesungen_im_thread();
    let a = l
        .weitere_loesungen(Suchgrenze::default(), &mut || false)
        .unwrap();
    assert_eq!(loesungen_im_thread(), vorher);
    assert_eq!(a, Auskunft::default());
}

#[test]
fn unbekannte_ohne_bereich_steht_in_der_liste() {
    let text = "quantity x [1]\nquantity y [1]\nblock P: y = x*x - 4*x\n";
    let (a, m) = kurz(text, &[("y", -3.0)], &["x"], &[("x", 1.0)]);
    let x = m.groesse_id("x").unwrap();
    assert_eq!(a.ohne_bereich, [x]);
    assert_eq!(a.teile.len(), 1, "{a:?}");
    assert!((a.teile[0].nebenloesungen[0].belegung[0].1 - 3.0).abs() < 1e-6);
}

#[test]
fn obergrenze_und_abbruch_werden_gemeldet() {
    let (a, _) = auskunft(
        RECHTECK,
        &[("A", 16.0)],
        &["x"],
        &[],
        Suchgrenze { laeufe: 1 },
    );
    assert!(a.begrenzt && a.laeufe == 1, "{a:?}");
    let modell = lies_modell(RECHTECK).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = struktur
        .pruefe(&Frage::aus_namen(&modell, &["A"], &["x"]).unwrap())
        .unwrap();
    let mut b = Belegung::neu();
    b.setze(modell.groesse_id("A").unwrap(), 16.0);
    let l = Ort::neu(&frage, &b).unwrap().loese().unwrap();
    let a = l
        .weitere_loesungen(Suchgrenze::default(), &mut || true)
        .unwrap();
    assert!(a.abgebrochen && a.laeufe == 0, "{a:?}");
}

/// Die gespeicherten Fragen der Modelle: je Frage Zahl der Nebenlösungen und Dauer. Läuft mit
/// `cargo test --release -p wirknetz-kern --test weitere_loesungen messung -- --ignored --nocapture`.
#[test]
#[ignore = "Messung für den PR-Text"]
fn messung_aller_gespeicherten_fragen() {
    use std::time::Instant;
    let wurzel = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for ordner in ["modelle", "pruefung/modelle"] {
        let mut dateien: Vec<_> = std::fs::read_dir(wurzel.join(ordner))
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "wn"))
            .collect();
        dateien.sort();
        for datei in dateien {
            let Ok(text) = std::fs::read_to_string(&datei) else {
                continue;
            };
            let Ok(modell) = lies_modell(&text) else {
                continue;
            };
            let struktur = Struktur::neu(&modell);
            for f in modell.fragen() {
                let Some(stellung) = f.stellung() else {
                    continue;
                };
                let Ok(frage) = struktur.pruefe(stellung.frage()) else {
                    continue;
                };
                let Ok(ort) = Ort::neu(&frage, stellung.belegung()) else {
                    continue;
                };
                let Ok(l) = ort.loese() else {
                    println!("{ordner}/{} / {}: nicht lösbar", datei.display(), f.name());
                    continue;
                };
                let t = Instant::now();
                let a = l
                    .weitere_loesungen(Suchgrenze::default(), &mut || false)
                    .unwrap();
                let neben: usize = a.teile.iter().map(|t| t.nebenloesungen.len()).sum();
                println!(
                    "{} / {}: {neben} Nebenlösungen in {} Teilen, {} Läufe, {:?}{}{}",
                    datei.file_name().unwrap().to_string_lossy(),
                    f.name(),
                    a.teile.len(),
                    a.laeufe,
                    t.elapsed(),
                    if a.begrenzt { ", begrenzt" } else { "" },
                    if a.ohne_bereich.is_empty() {
                        String::new()
                    } else {
                        format!(", {} ohne Bereich", a.ohne_bereich.len())
                    },
                );
            }
        }
    }
}

#[test]
fn wellennachweis_ausrundung_hat_keine_nebenloesung_fuer_r() {
    let text = include_str!("../../modelle/wellennachweis.wn");
    let modell = lies_modell(text).unwrap();
    let f = modell
        .fragen()
        .iter()
        .find(|f| f.name() == "Ausrundung")
        .unwrap();
    let s = f.stellung().unwrap();
    let frage = Struktur::neu(&modell).pruefe(s.frage()).unwrap();
    let l = Ort::neu(&frage, s.belegung()).unwrap().loese().unwrap();
    let a = l
        .weitere_loesungen(Suchgrenze::default(), &mut || false)
        .unwrap();
    let r = modell.groesse_id("r").unwrap();
    assert!(
        a.teile
            .iter()
            .all(|t| t.nebenloesungen.is_empty() || !t.unbekannte.contains(&r)),
        "{a:?}"
    );
}

#[test]
fn gespiegelte_skizze_ist_keine_weitere_loesung() {
    let text = include_str!("../../modelle/rechteckrohr.wn");
    let modell = lies_modell(text).unwrap();
    let f = modell
        .fragen()
        .iter()
        .find(|f| f.name() == "Durchbiegung")
        .unwrap();
    let s = f.stellung().unwrap();
    let frage = Struktur::neu(&modell).pruefe(s.frage()).unwrap();
    let l = Ort::neu(&frage, s.belegung()).unwrap().loese().unwrap();
    let a = l
        .weitere_loesungen(Suchgrenze::default(), &mut || false)
        .unwrap();
    assert!(a.teile.is_empty(), "{a:?}");
}

fn fehler(text: &str, bekannt: &[(&str, f64)], gesucht: &[&str]) -> wirknetz_kern::RechenFehler {
    let modell = lies_modell(text).unwrap();
    let namen: Vec<&str> = bekannt.iter().map(|(n, _)| *n).collect();
    let struktur = Struktur::neu(&modell);
    let frage = struktur
        .pruefe(&Frage::aus_namen(&modell, &namen, gesucht).unwrap())
        .unwrap();
    let mut b = Belegung::neu();
    for (n, w) in bekannt {
        b.setze(modell.groesse_id(n).unwrap(), *w);
    }
    Ort::neu(&frage, &b)
        .unwrap()
        .loese_erklaert()
        .err()
        .unwrap()
}

#[test]
fn meldung_nennt_das_erreichbare() {
    use wirknetz_kern::RechenFehler;
    let RechenFehler::KeineLoesung {
        erreichbar: Some(e),
        ..
    } = fehler(RECHTECK, &[("A", 25.1)], &["x"])
    else {
        panic!("Erreichbares erwartet");
    };
    assert_eq!(e.groesse, "A");
    assert!((e.erreichbar - 25.0).abs() < 0.01, "{e:?}");
    assert!((e.bei[0].1 - 5.0).abs() < 0.2, "{e:?}");
    let text = e.to_string();
    assert!(
        text.contains("A = 25.1[m^2] ist nicht erreichbar"),
        "{text}"
    );
    assert!(text.contains("bis etwa 25"), "{text}");
    assert!(text.contains("(bei x = "), "{text}");
}

#[test]
fn meldung_ohne_hilfreiche_ruecknahme_bleibt_wie_heute() {
    use wirknetz_kern::RechenFehler;
    let f = fehler(
        "quantity x [1] 0..\nquantity y [1] 0..\nblock P: x*x + y = -1\n",
        &[("y", 1.0)],
        &["x"],
    );
    // y = 1 ist nicht lösbar, aber nahe y = 0.9 genauso wenig: Rücknahme von y hilft nicht,
    // denn die rechte Seite -1 bleibt negativ.
    assert!(
        matches!(
            f,
            RechenFehler::KeineLoesung {
                erreichbar: None,
                ..
            }
        ),
        "{f}"
    );
}
