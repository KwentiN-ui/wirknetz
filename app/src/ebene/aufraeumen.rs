//! Aufräumen: Überschneidungen lösen und ferne Blöcke zu ihren Größen holen; die übrige
//! Lage bleibt. Reine Funktion auf Kästen und Nachbarn.

use protokoll::{Ebenenelement, Ebenenlage};

use super::geometrie::mitte;

/// Luft zwischen zwei Knoten.
const LUFT: f64 = 14.0;
/// Weiter weg vom Schwerpunkt seiner Größen rückt ein Block zu ihm.
const BLOCK_FERN: f64 = 220.0;

/// Die Versätze der Knoten, die sich bewegen (Nummer, Weg).
#[must_use]
pub fn versaetze(lage: &Ebenenlage, nachbarn: &[Vec<usize>]) -> Vec<(usize, (f64, f64))> {
    let start: Vec<(f64, f64)> = lage
        .knoten
        .iter()
        .map(|k| {
            let m = mitte(&k.kasten);
            (m.x, m.y)
        })
        .collect();
    let masse: Vec<(f64, f64)> = lage
        .knoten
        .iter()
        .map(|k| (k.kasten.breite, k.kasten.hoehe))
        .collect();
    let mut mitten = start.clone();
    // Ein Block weit weg von seinen Größen rückt zu ihrem Schwerpunkt.
    for (i, k) in lage.knoten.iter().enumerate() {
        if !matches!(k.element, Ebenenelement::Block(_)) {
            continue;
        }
        let um: Vec<(f64, f64)> = nachbarn
            .get(i)
            .into_iter()
            .flatten()
            .filter_map(|n| start.get(*n).copied())
            .collect();
        if um.len() < 2 {
            continue;
        }
        let n = crate::format::anzahl_f64(um.len());
        let schwer = (
            um.iter().map(|p| p.0).sum::<f64>() / n,
            um.iter().map(|p| p.1).sum::<f64>() / n,
        );
        if let Some(p) = mitten.get_mut(i)
            && (p.0 - schwer.0).hypot(p.1 - schwer.1) > BLOCK_FERN
        {
            *p = schwer;
        }
    }
    for _ in 0..200 {
        let mut bewegt = false;
        for i in 0..mitten.len() {
            for j in (i + 1)..mitten.len() {
                let (Some(&a), Some(&c), Some(&ma), Some(&mc)) =
                    (mitten.get(i), mitten.get(j), masse.get(i), masse.get(j))
                else {
                    continue;
                };
                let ux = f64::midpoint(ma.0, mc.0) + LUFT - (a.0 - c.0).abs();
                let uy = f64::midpoint(ma.1, mc.1) + LUFT - (a.1 - c.1).abs();
                if ux <= 0.0 || uy <= 0.0 {
                    continue;
                }
                bewegt = true;
                // Die kürzere Überdeckung lösen; bei gleicher Lage rückt der frühere zurück.
                let (dx, dy) = if ux < uy {
                    let s = if a.0 <= c.0 { -1.0 } else { 1.0 };
                    (s * ux / 2.0, 0.0)
                } else {
                    let s = if a.1 <= c.1 { -1.0 } else { 1.0 };
                    (0.0, s * uy / 2.0)
                };
                if let Some(p) = mitten.get_mut(i) {
                    p.0 += dx;
                    p.1 += dy;
                }
                if let Some(p) = mitten.get_mut(j) {
                    p.0 -= dx;
                    p.1 -= dy;
                }
            }
        }
        if !bewegt {
            break;
        }
    }
    mitten
        .iter()
        .zip(&start)
        .enumerate()
        .filter_map(|(i, (neu, alt))| {
            let (dx, dy) = (neu.0 - alt.0, neu.1 - alt.1);
            (dx.hypot(dy) > 0.5).then_some((i, (dx, dy)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use protokoll::{DateiPfad, EbenenAnfrage, Ebeneninhalt, Ebenenwahl};

    #[test]
    fn ueberdeckte_ruecken_auseinander() {
        // Zwei Knoten am selben Ort: Aufräumen trennt sie, danach ist nichts mehr zu tun.
        let text = "quantity a [m] \"A\"\nquantity b [m] \"B\"\nquantity c [m] \"C\"\nblock f: b = 2 * a\n";
        let datei = DateiPfad::neu("t.wn").unwrap();
        let bestand =
            dienst::Bestand::aus_dateien([(datei.clone(), dienst::Quelle::Text(text.into()))]);
        let anfrage = EbenenAnfrage {
            datei,
            ebene: Ebenenwahl::Oberste,
            fenster: None,
            frage: None,
            um: None,
            punkt: None,
        };
        let Ebeneninhalt::Lage(mut l) = bestand.ebene_ganz(&anfrage).unwrap().inhalt else {
            panic!("keine Lage");
        };
        let nachbarn = vec![Vec::new(); l.knoten.len()];
        assert!(versaetze(&l, &nachbarn).is_empty());
        // Zwei Knoten auf denselben Platz legen.
        let erster = l.knoten[0].kasten;
        l.knoten[1].kasten = erster;
        let v = versaetze(&l, &nachbarn);
        assert_eq!(v.len(), 2, "{v:?}");
        for (i, (dx, dy)) in v {
            let k = &mut l.knoten[i].kasten;
            k.x += dx;
            k.y += dy;
        }
        assert!(versaetze(&l, &nachbarn).is_empty());
    }
}
