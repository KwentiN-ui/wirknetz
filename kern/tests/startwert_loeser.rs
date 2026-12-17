//! Ein Startwert für eine Unbekannte macht die Lösung nie schlechter findbar als kein Startwert.
//! Befund: `wellennachweis.wn`, Frage `Ausrundung` (16 gekoppelte Unbekannte): `r` mit einem
//! Startwert zwischen 0,18 und 0,6 mm, selbst an der Lösung, fand keine Lösung.
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "Tests: Abbruch bei verletzter Annahme; Formelzeichen wie im Modell"
)]
use wirknetz_kern::{Ort, Start, Struktur, lies_modell};

const NACHWEIS: &str = include_str!("../../modelle/wellennachweis.wn");

/// Löst `Ausrundung` für `S_D = sicherheit`, `r` mit dem Startwert `r_mm`; gibt `r` in mm zurück.
fn loese(sicherheit: u32, r_mm: Option<f64>) -> Result<(f64, Vec<Start>), String> {
    let text = NACHWEIS.replace("S_D = 4", &format!("S_D = {sicherheit}"));
    let m = lies_modell(&text).unwrap();
    let f = m
        .fragen()
        .iter()
        .find(|f| f.name() == "Ausrundung")
        .unwrap();
    let s = f.stellung().unwrap();
    let g = Struktur::neu(&m).pruefe(s.frage()).unwrap();
    let r = m.groesse_id("r").unwrap();
    let mut b = s.belegung().clone();
    if let Some(v) = r_mm {
        b.setze(r, v);
    }
    let l = Ort::neu(&g, &b)
        .and_then(Ort::loese)
        .map_err(|e| e.to_string())?;
    Ok((l.wert(r).unwrap(), l.starts().to_vec()))
}

#[test]
fn startwert_an_und_neben_der_loesung_findet_dieselbe_loesung() {
    for sicherheit in [4, 5, 6] {
        let (soll, _) = loese(sicherheit, None).unwrap();
        for start in [0.12, 0.15, 0.18, soll, 0.2, 0.3, 0.6, 0.8, 1.0, 3.0, 15.0] {
            let (ist, _) = loese(sicherheit, Some(start))
                .unwrap_or_else(|e| panic!("S_D = {sicherheit}, Startwert {start}: {e}"));
            assert!(
                (ist / soll - 1.0).abs() < 1e-9,
                "S_D = {sicherheit}, Startwert {start}: {ist} statt {soll}"
            );
        }
    }
}

#[test]
fn rueckfall_ohne_startwerte_wird_gemeldet() {
    let (_, starts) = loese(4, Some(0.6)).unwrap();
    assert!(starts.contains(&Start::OhneStartwerte), "{starts:?}");
    let (_, starts) = loese(4, None).unwrap();
    assert!(!starts.contains(&Start::OhneStartwerte), "{starts:?}");
}
