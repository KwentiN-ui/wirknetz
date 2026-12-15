//! Linien des Ebenenbilds als wählbare Elemente: welche Linie unter dem Zeiger liegt, wie
//! sie in der Auswahl heißt, was sie bedeutet und welcher Befehl sie aus dem Text nimmt.
//! Reine Funktionen, ohne Fenster.

use protokoll::{Befehl, BlockForm, Ebenenelement, Ebenenlage, Katalogaenderung, Verbindungsart};

use super::geometrie::Linie;
use crate::auswahl::{Gewaehlt, Kante, Kantenart};
use crate::zeiger::Lagepunkt;

/// Halbe Breite, in Bildpunkten des Bildschirms, in der eine Linie getroffen ist.
const GREIFWEITE: f64 = 5.0;

/// Die Art einer Verbindung als Art einer Kante.
#[must_use]
pub fn kantenart(art: &Verbindungsart) -> Kantenart {
    match art {
        Verbindungsart::Port => Kantenart::Port,
        Verbindungsart::Wahl => Kantenart::Wahl,
        Verbindungsart::Spalte => Kantenart::Spalte,
        Verbindungsart::Uebergabe { innen } => Kantenart::Uebergabe(innen.clone()),
        Verbindungsart::Teilgroesse { innen } => Kantenart::Teilgroesse(innen.clone()),
    }
}

/// Die Kante der Verbindung `nr` der Lage; `namen` sind die Namen der Knoten in der
/// Auswahl.
#[must_use]
pub fn kante(lage: &Ebenenlage, namen: &[Gewaehlt], nr: usize) -> Option<Kante> {
    let v = lage.verbindungen.get(nr)?;
    let leiter = matches!(
        lage.knoten(v.a).map(|k| &k.element),
        Some(Ebenenelement::Block(b))
            if matches!(b.form, BlockForm::Abhaengigkeit | BlockForm::Waage | BlockForm::Staerke)
    );
    let (ka, kb) = (lage.knoten(v.a)?, lage.knoten(v.b)?);
    let (_, platz) = protokoll::platzenden(
        (&ka.element, &ka.plaetze),
        (&kb.element, &kb.plaetze),
        &v.art,
    );
    let b_platz = match (&kb.element, platz) {
        (Ebenenelement::Teil { anschluesse, .. }, Some(p)) => kb
            .plaetze
            .iter()
            .position(|q| q == &p)
            .and_then(|i| anschluesse.get(i))
            .map(|a| a.name.clone()),
        _ => None,
    };
    Some(Kante {
        a: Box::new(namen.get(v.a.stelle())?.clone()),
        b: Box::new(namen.get(v.b.stelle())?.clone()),
        art: kantenart(&v.art),
        b_platz,
        leiter,
    })
}

/// Abstand von `p` zur Strecke `a`–`b`.
fn abstand_zur_strecke(p: Lagepunkt, a: Lagepunkt, b: Lagepunkt) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l2 = dx.mul_add(dx, dy * dy);
    let t = if l2 > 0.0 {
        ((p.x - a.x).mul_add(dx, (p.y - a.y) * dy) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.x - t.mul_add(dx, a.x)).hypot(p.y - t.mul_add(dy, a.y))
}

/// Die Linie (Nummer ihrer Verbindung) nahe am Lagepunkt `p` beim Maßstab `massstab`
/// (Bildschirm je Lage); die nächste, wenn mehrere. `sichtbar` sagt, welche Knoten
/// gezeichnet sind: Linien zu ausgeblendeten trifft man nicht.
#[must_use]
pub fn kante_bei(
    linien: &[Linie],
    p: Lagepunkt,
    massstab: f64,
    sichtbar: impl Fn(usize) -> bool,
) -> Option<usize> {
    let weite = GREIFWEITE / massstab.max(0.01);
    linien
        .iter()
        .filter(|l| sichtbar(l.a) && sichtbar(l.b))
        .filter(|l| super::geometrie::enthaelt(&l.umfang, p, weite))
        .filter_map(|l| {
            let d = l
                .punkte
                .iter()
                .zip(l.punkte.iter().skip(1))
                .map(|(a, b)| abstand_zur_strecke(p, *a, *b))
                .fold(f64::INFINITY, f64::min);
            (d <= weite).then_some((l.nr, d))
        })
        .min_by(|x, y| x.1.total_cmp(&y.1))
        .map(|(nr, _)| nr)
}

/// Name eines Endes für Sätze (ohne Art).
fn name(g: &Gewaehlt) -> String {
    match g {
        Gewaehlt::Groesse(n) => n.to_string(),
        Gewaehlt::Block(b) => b.name().to_string(),
        Gewaehlt::Auswahl(a) => a.to_string(),
        Gewaehlt::Werkzeug(w) => w.clone(),
        Gewaehlt::Teil(t) => t.to_string(),
        Gewaehlt::Baustein(b) => b.to_string(),
        Gewaehlt::Kante(_) => String::new(),
    }
}

/// Die beiden Enden als kurzer Text, etwa `force.a — spring.b` oder `Hooke — c`. Bei einer
/// Übergabe nennt die rechte Seite, was übergeben ist, wie es im Text steht, wenn das
/// Ende ein Teil ist nur sein Name.
#[must_use]
pub fn titel(k: &Kante) -> String {
    let (a, mut b) = (name(&k.a), name(&k.b));
    if let Some(p) = &k.b_platz {
        b = format!("{b}.{p}");
    }
    match &k.art {
        Kantenart::Uebergabe(innen) => format!("{a}.{innen} — {b}"),
        Kantenart::Teilgroesse(innen) => format!("{a} — {b}.{innen}"),
        Kantenart::Port | Kantenart::Wahl | Kantenart::Spalte => format!("{a} — {b}"),
    }
}

/// Was die Linie bedeutet, als Satz.
#[must_use]
pub fn bedeutung(k: &Kante) -> String {
    let (a, b) = (name(&k.a), name(&k.b));
    match (&k.art, k.a.as_ref()) {
        (Kantenart::Uebergabe(innen), _) => {
            let b = k.b_platz.as_ref().map_or(b.clone(), |p| format!("{b}.{p}"));
            t!(
                format!("Der Platz {innen} des Teils {a} hängt an {b}."),
                format!("Place {innen} of part {a} is attached to {b}.")
            )
        }
        (Kantenart::Teilgroesse(innen), _) => t!(
            format!("Der Block {a} verwendet {innen} aus dem Teil {b}."),
            format!("Block {a} uses {innen} from part {b}.")
        ),
        (Kantenart::Wahl, _) => t!(
            format!("{a} fragt die Variantentabelle {b} ab."),
            format!("{a} asks the variant table {b}.")
        ),
        (Kantenart::Spalte, _) => t!(
            format!("{b} ist eine Spalte der Variantentabelle {a}."),
            format!("{b} is a column of variant table {a}.")
        ),
        (Kantenart::Port, Gewaehlt::Werkzeug(_)) => t!(
            format!("Ein Maß von {a} nennt {b}."),
            format!("A dimension of {a} names {b}.")
        ),
        (Kantenart::Port, Gewaehlt::Groesse(_)) => t!(
            format!("Die Formel oder die Grenzen von {a} nennen {b}."),
            format!("The formula or the bounds of {a} name {b}.")
        ),
        (Kantenart::Port, _) => t!(
            format!("Der Block {a} verwendet {b}."),
            format!("Block {a} uses {b}.")
        ),
    }
}

/// Der Befehl, der die Linie aus dem Text nimmt, mit der Rückmeldung; sonst, warum das
/// so nicht geht und wo man es ändert.
///
/// # Errors
/// Wenn die Linie aus einer Formel, einem Maß oder einer Fallunterscheidung folgt: Dann
/// sagt der Satz, wo man sie ändert.
pub fn loesen(k: &Kante) -> Result<(Befehl, &'static str), &'static str> {
    let fertig = t!(
        "Verbindung gelöst (Strg+Z holt sie zurück)",
        "Connection removed (Ctrl+Z brings it back)"
    );
    match (&k.art, k.a.as_ref(), k.b.as_ref()) {
        (Kantenart::Uebergabe(innen), Gewaehlt::Teil(teil), _) => Ok((
            Befehl::Trennen {
                teil: teil.to_string(),
                innen: innen.clone(),
            },
            fertig,
        )),
        (Kantenart::Port, Gewaehlt::Block(block), Gewaehlt::Groesse(g)) if k.leiter => Ok((
            Befehl::Verbinden {
                block: block.name().to_string(),
                groesse: g.to_string(),
                loesen: true,
            },
            fertig,
        )),
        (Kantenart::Teilgroesse(innen), Gewaehlt::Block(block), Gewaehlt::Teil(teil))
            if k.leiter =>
        {
            Ok((
                Befehl::Verbinden {
                    block: block.name().to_string(),
                    groesse: format!("{teil}{}{innen}", protokoll::PFAD_TRENNER),
                    loesen: true,
                },
                fertig,
            ))
        }
        (Kantenart::Spalte, Gewaehlt::Auswahl(katalog), Gewaehlt::Groesse(g)) => Ok((
            Befehl::Katalog(Katalogaenderung::SpalteEntfernen {
                katalog: katalog.to_string(),
                groesse: g.to_string(),
            }),
            t!(
                "Spalte aus dem Katalog genommen (Strg+Z holt sie zurück)",
                "Column removed from the catalog (Ctrl+Z brings it back)"
            ),
        )),
        (Kantenart::Wahl, _, _) => Err(t!(
            "Diese Linie folgt aus den Fällen des Blocks: In den Eigenschaften des Blocks die Fälle ändern.",
            "This line follows from the block's cases: change the cases in the block's properties."
        )),
        (_, Gewaehlt::Werkzeug(_), _) | (_, _, Gewaehlt::Werkzeug(_)) => Err(t!(
            "Diese Linie folgt aus der Skizze: Das Maß in der Skizze oder die Formel des Blocks ändern.",
            "This line follows from the sketch: change the dimension in the sketch or the block's formula."
        )),
        (_, Gewaehlt::Groesse(_), _) => Err(t!(
            "Diese Linie folgt aus der Formel oder den Grenzen der Größe: Sie in den Eigenschaften der Größe ändern.",
            "This line follows from the quantity's formula or bounds: change them in the quantity's properties."
        )),
        _ => Err(t!(
            "Diese Linie folgt aus der Formel des Blocks: In den Eigenschaften des Blocks die Formel ändern.",
            "This line follows from the block's formula: change the formula in the block's properties."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ebene::geometrie::{linien, punkt};
    use protokoll::{DateiPfad, EbenenAnfrage, Ebeneninhalt, Ebenenwahl};

    fn lage(text: &str) -> Ebenenlage {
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
            eingeklappt: Vec::new(),
        };
        match bestand.ebene_ganz(&anfrage).unwrap().inhalt {
            Ebeneninhalt::Lage(l) => l,
            anders => panic!("keine Lage: {anders:?}"),
        }
    }

    fn namen(l: &Ebenenlage) -> Vec<Gewaehlt> {
        l.knoten
            .iter()
            .map(|k| super::super::gewaehlt_von(&k.element))
            .collect()
    }

    struct Speicher;

    impl dienst::Ablage for Speicher {
        fn schreibe(&self, _: &DateiPfad, _: &str) -> std::io::Result<()> {
            Ok(())
        }
        fn lege_an(&self, _: &DateiPfad, _: &str) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Wendet den Befehl der Kante an und gibt den neuen Text.
    fn geloest(text: &str, k: &Kante) -> String {
        let (befehl, _) = loesen(k).expect("lösbar");
        let datei = DateiPfad::neu("t.wn").unwrap();
        let ord = dienst::Ordner::neu(
            [(datei.clone(), dienst::Quelle::Text(text.into()))],
            Box::new(Speicher),
        );
        let e = ord
            .befehl(&protokoll::BefehlAnfrage {
                datei: datei.clone(),
                ebene: Ebenenwahl::Oberste,
                stand: ord.stand(),
                befehl,
                nur_vorschau: false,
            })
            .unwrap();
        assert!(
            matches!(e, protokoll::Befehlsergebnis::Gespeichert { .. }),
            "{e:?}"
        );
        ord.bestand()
            .text(&protokoll::TextAnfrage { datei })
            .unwrap()
            .text
    }

    const FEDERN: &str = "connector Flange
    quantity s [mm] ..
    flow     F [N]
end
component Spring
    port a: Flange
    port b: Flange
    quantity c [N/mm]
    block Balance: a.F + b.F = 0
    block Hooke:   b.F = c*(b.s - a.s)
end
component Force
    port a: Flange
    quantity F [N] ..
    block Load: a.F = -F
end
part spring: Spring
part force:  Force (a = spring.b)
";

    #[test]
    fn linie_zwischen_teilen_wird_getroffen_und_geloest() {
        let lg = lage(FEDERN);
        let ls = linien(&lg);
        let linie = ls
            .iter()
            .find(|x| matches!(lg.verbindungen[x.nr].art, Verbindungsart::Uebergabe { .. }))
            .expect("Linie zwischen den Teilen");
        let kt = kante(&lg, &namen(&lg), linie.nr).unwrap();
        assert_eq!(titel(&kt), "force.a — spring.b");
        // Mitten auf dem ersten Stück getroffen, weit daneben nicht.
        let (von, bis) = (linie.punkte[0], linie.punkte[1]);
        let mitte = punkt(f64::midpoint(von.x, bis.x), f64::midpoint(von.y, bis.y));
        assert_eq!(kante_bei(&ls, mitte, 1.0, |_| true), Some(linie.nr));
        assert_eq!(
            kante_bei(&ls, punkt(mitte.x, mitte.y + 50.0), 1.0, |_| true),
            None
        );
        assert_eq!(kante_bei(&ls, mitte, 1.0, |_| false), None);
        let neu = geloest(FEDERN, &kt);
        assert!(neu.contains("part force:  Force\n"), "{neu}");
    }

    #[test]
    fn block_loest_groesse_aber_formel_sagt_wo() {
        let text = "quantity a [m] 0..\nquantity b [m] 0..\nquantity c [m] 0..\nblock f: depends a, b, c\nblock g: c = 2 * a\n";
        let l = lage(text);
        let n = namen(&l);
        let finde = |a: &str, b: &str| {
            (0..l.verbindungen.len())
                .filter_map(|i| kante(&l, &n, i))
                .find(|k| name(&k.a) == a && name(&k.b) == b)
                .unwrap()
        };
        let neu = geloest(text, &finde("f", "b"));
        assert!(neu.contains("block f: depends a, c"), "{neu}");
        assert!(loesen(&finde("g", "a")).is_err());
    }
}
