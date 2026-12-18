//! Werkzeugblöcke (GUI Scheibe 8): Werkzeug öffnen, Befehle am Text, Ziehen.
//!
//! Der Rahmen ist für alle Werkzeuge gleich: Kopf, Zeilen des Abschnitts, Ergebnisse mit
//! Werten, Meldungen an Zeilen, gebundene Größen, Freiheitsgrade, Lösen nahe der
//! Zeichnung. Was ein Werkzeug darüber hinaus zeigt, baut je ein Zweig von
//! [`inhalt`] (Skizze: [`skizzenbild`]). Gerechnet wird nur mit dem Kern: Die Lage löst
//! [`Werkzeugeintrag::ziehe`], die Ergebnisse sind die Formeln seiner Blöcke.

use std::collections::{HashMap, HashSet};

use protokoll::{
    Bestimmtheit, DateiFehler, DateiPfad, Masswert, Skizzenbedingung, Skizzenbefehl, Skizzenbezug,
    Skizzenbild, Skizzenelement, Skizzenform, Skizzenkontur, Skizzenpunkt, WerkzeugAnfrage,
    WerkzeugEintrag, Werkzeugbefehl, Werkzeugbindung, Werkzeugeigen, Werkzeugergebnis,
    Werkzeuggriff, Werkzeuginhalt, Werkzeugkopf, Werkzeuglage, Werkzeugmeldung, Werkzeugstand,
    Wertquelle, ZiehAnfrage, ZiehAntwort,
};
use wirknetz_kern::Ort;
use wirknetz_kern::ausdruck::Ausdruck;
use wirknetz_kern::id::GroesseId;
use wirknetz_kern::modell::{Inhalt, Modell};
use wirknetz_kern::quelltext::{Aenderungsfehler, Elementart, Quelltext};
use wirknetz_kern::rechnen::Belegung;
use wirknetz_kern::werkzeug::{Bezug, Form, PunktNr, Skizze, Werkzeugblock, Werkzeugeintrag};

use crate::bestand::{Bestand, Datei, Geladen};

/// Die Art des Kerns als Art des Protokolls.
fn art(a: wirknetz_kern::werkzeug::Werkzeugart) -> protokoll::Werkzeugart {
    match a {
        wirknetz_kern::werkzeug::Werkzeugart::Skizze => protokoll::Werkzeugart::Skizze,
    }
}

/// Die Werkzeuge der obersten Ebene eines Modells, für Baum und Übersicht.
pub(crate) fn eintraege(modell: &Modell) -> Vec<WerkzeugEintrag> {
    modell
        .werkzeuge()
        .iter()
        .map(|w| WerkzeugEintrag {
            art: art(w.kopf.art),
            name: w.kopf.name.clone(),
            beschreibung: w.kopf.beschreibung.as_ref().map(|b| b.jetzt().to_owned()),
        })
        .collect()
}

/// Ob eine Zeile des Texts leer oder nur Kommentar ist.
fn ist_leer(zeile: &str) -> bool {
    let z = zeile.trim();
    z.is_empty() || z.starts_with('#')
}

/// Zeile des Kopfs (ab 1) und je Zeile des Abschnitts ihre Zeile in der Datei.
fn abschnittszeilen(text: &str, werkzeug: &str) -> Option<(usize, Vec<usize>)> {
    let q = Quelltext::lies(text);
    let platz = q.finde(Elementart::Werkzeug, werkzeug, None)?;
    let vorher: usize = q
        .stuecke()
        .get(..platz.nummer())?
        .iter()
        .map(|s| s.text().matches('\n').count())
        .sum();
    let stueck = q.stueck(platz)?.text();
    let mut zeilen = stueck.lines().enumerate();
    // Vor dem Kopf dürfen Kommentare stehen, die zum Stück gehören.
    let kopf = zeilen.by_ref().find(|(_, z)| !ist_leer(z))?.0;
    let innen = zeilen
        .take_while(|(_, z)| z.trim() != "end")
        .filter(|(_, z)| !ist_leer(z))
        .map(|(i, _)| vorher + i + 1)
        .collect();
    Some((vorher + kopf + 1, innen))
}

/// Erste und letzte Zeile (ab 1) des Abschnitts eines Werkzeugs, vom Kopf bis `end`.
pub(crate) fn abschnitt_von_bis(text: &str, werkzeug: &str) -> Option<(usize, usize)> {
    let (kopf, zeilen) = abschnittszeilen(text, werkzeug)?;
    let letzte = zeilen.last().copied().unwrap_or(kopf);
    // `end` steht hinter der letzten Zeile des Inhalts.
    let ende = text
        .lines()
        .enumerate()
        .skip(letzte)
        .find(|(_, z)| z.trim() == "end")
        .map_or(letzte, |(i, _)| i + 1);
    Some((kopf, ende))
}

/// Der Knoten eines Werkzeugs im Bild der Ebene: Kopf und Umriss der Zeichnung.
pub(crate) fn knoteninfo(modell: &Modell, eintrag: &Werkzeugeintrag) -> protokoll::WerkzeugInfo {
    let umriss = match &eintrag.block {
        Werkzeugblock::Skizze(s) => skizzenumriss(s, &startwerte(modell, eintrag)),
    };
    protokoll::WerkzeugInfo {
        art: art(eintrag.kopf.art),
        name: eintrag.kopf.name.clone(),
        beschreibung: eintrag
            .kopf
            .beschreibung
            .as_ref()
            .map(|b| b.jetzt().to_owned()),
        umriss,
        abgeblendet: false,
    }
}

/// Die Elemente einer Skizze als Linienzüge im Feld −1..1 (y nach unten), Bögen und
/// Kreise in Stücken, ohne Hilfslinien.
fn skizzenumriss(s: &Skizze, x: &[f64]) -> Vec<Vec<[f64; 2]>> {
    let zuege = skizzenzuege(s, &punktlagen(s, x));
    normiert(zuege)
}

/// Die Elemente einer Skizze als Linienzüge in den Koordinaten der Lagen `l`, Bögen und
/// Kreise in Stücken, ohne Hilfslinien.
#[expect(
    clippy::many_single_char_names,
    reason = "Punkte und Koordinaten heißen wie in der Zeichnung"
)]
pub(crate) fn skizzenzuege(s: &Skizze, l: &[[f64; 2]]) -> Vec<Vec<[f64; 2]>> {
    let p = |n: PunktNr| l.get(n.nummer()).copied();
    let bogen = |m: [f64; 2], a: [f64; 2], w1: f64| -> Vec<[f64; 2]> {
        let r = (a[0] - m[0]).hypot(a[1] - m[1]);
        let w0 = (a[1] - m[1]).atan2(a[0] - m[0]);
        let stuecke = 24_u32;
        (0..=stuecke)
            .map(|k| {
                let w = w0 + w1 * f64::from(k) / f64::from(stuecke);
                [m[0] + r * w.cos(), m[1] + r * w.sin()]
            })
            .collect()
    };
    let zuege: Vec<Vec<[f64; 2]>> = s
        .elemente()
        .iter()
        .filter(|e| !e.konstruktion)
        .filter_map(|e| match e.form {
            Form::Linie { anfang, ende } => Some(vec![p(anfang)?, p(ende)?]),
            Form::Kreis { mitte, rand } => Some(bogen(p(mitte)?, p(rand)?, std::f64::consts::TAU)),
            Form::Bogen {
                mitte,
                anfang,
                ende,
            } => {
                let (m, a, b) = (p(mitte)?, p(anfang)?, p(ende)?);
                let w = ((b[1] - m[1]).atan2(b[0] - m[0]) - (a[1] - m[1]).atan2(a[0] - m[0]))
                    .rem_euclid(std::f64::consts::TAU);
                Some(bogen(m, a, w))
            }
        })
        .collect();
    zuege
}

/// Linienzüge ins Feld −1..1 (y nach unten, Seitenverhältnis erhalten).
fn normiert(zuege: Vec<Vec<[f64; 2]>>) -> Vec<Vec<[f64; 2]>> {
    let alle = zuege.iter().flatten();
    let (mut y0, mut y1, mut z0, mut z1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for q in alle {
        y0 = y0.min(q[0]);
        y1 = y1.max(q[0]);
        z0 = z0.min(q[1]);
        z1 = z1.max(q[1]);
    }
    let gross = (y1 - y0).max(z1 - z0);
    if !gross.is_finite() || gross <= 0.0 {
        return Vec::new();
    }
    let (my, mz) = (f64::midpoint(y0, y1), f64::midpoint(z0, z1));
    zuege
        .into_iter()
        .map(|z| {
            z.into_iter()
                .map(|q| [2.0 * (q[0] - my) / gross, -2.0 * (q[1] - mz) / gross])
                .collect()
        })
        .collect()
}

/// Was ein Ergebnis ist, in der Sprache der Anfrage, und sein kurzes Zeichen.
fn ergebnisname(funktion: &str) -> (String, &'static str) {
    let (text, zeichen) = match funktion {
        "area" => (t!("Fläche", "Area"), "A"),
        "perimeter" => (t!("Umfang", "Perimeter"), "U"),
        "centroid_x" => (t!("Schwerpunkt x", "Centroid x"), "x_S"),
        "centroid_y" => (t!("Schwerpunkt y", "Centroid y"), "y_S"),
        "inertia_x" => (t!("Flächenmoment um x", "Second moment about x"), "I_x"),
        "inertia_y" => (t!("Flächenmoment um y", "Second moment about y"), "I_y"),
        "inertia_xy" => (t!("Deviationsmoment", "Product of inertia"), "I_xy"),
        "inertia_1" => (t!("größtes Hauptmoment", "Major principal moment"), "I_1"),
        "inertia_2" => (t!("kleinstes Hauptmoment", "Minor principal moment"), "I_2"),
        "section_modulus_x" => (
            t!("Widerstandsmoment um x", "Section modulus about x"),
            "W_x",
        ),
        "section_modulus_y" => (
            t!("Widerstandsmoment um y", "Section modulus about y"),
            "W_y",
        ),
        _ => return (funktion.to_owned(), ""),
    };
    (text.to_owned(), zeichen)
}

/// Der Anteil jedes Werkzeugs an Größen und Gleichungen der obersten Ebene.
pub(crate) fn anteile(modell: &Modell) -> Vec<protokoll::Werkzeuganteil> {
    modell
        .werkzeuge()
        .iter()
        .map(|w| {
            let gehoert =
                |e: Option<&Werkzeugeintrag>| e.is_some_and(|e| e.kopf.name == w.kopf.name);
            protokoll::Werkzeuganteil {
                art: art(w.kopf.art),
                name: w.kopf.name.clone(),
                groessen: modell
                    .groessen()
                    .iter()
                    .filter(|(g, _)| gehoert(modell.werkzeug_von_groesse(*g)))
                    .count(),
                gleichungen: modell
                    .bloecke()
                    .iter()
                    .filter(|(b, _)| gehoert(modell.werkzeug_von_block(*b)))
                    .count(),
            }
        })
        .collect()
}

/// Werte der inneren Größen nahe der Zeichnung, die alle Bedingungen mit den Werten der
/// Belegung erfüllen; die Größen des Modells ohne Wert, die dabei mitgelöst werden, stehen
/// danach in der Belegung. Sonst die Zeichnung selbst und `false`.
fn geloest(
    modell: &Modell,
    eintrag: &Werkzeugeintrag,
    belegung: &mut Belegung,
) -> (Vec<f64>, bool) {
    let start = startwerte(modell, eintrag);
    match eintrag.ziehe(modell, belegung, &start, &[]) {
        Some(x) => {
            for &(g, w) in &x.frei {
                belegung.setze(g, w);
            }
            (x.innen, true)
        }
        None => (start, false),
    }
}

/// Die Werte der inneren Größen, wie sie gezeichnet sind.
fn startwerte(modell: &Modell, eintrag: &Werkzeugeintrag) -> Vec<f64> {
    eintrag
        .groessen
        .iter()
        .map(|&g| {
            modell
                .groesse(g)
                .and_then(wirknetz_kern::modell::Groesse::start)
                .unwrap_or(0.0)
        })
        .collect()
}

/// Der Wert einer Größe: innen aus `x`, sonst aus der Belegung.
fn wertgeber<'a>(
    eintrag: &'a Werkzeugeintrag,
    x: &'a [f64],
    belegung: &'a Belegung,
) -> impl Fn(GroesseId) -> Option<f64> + 'a {
    move |g| {
        eintrag
            .groessen
            .iter()
            .position(|&h| h == g)
            .and_then(|i| x.get(i).copied())
            .or_else(|| belegung.wert(g))
    }
}

/// Ein Ergebnis: Funktion, innere Größe und Formel in SI mit Faktor und Versatz seiner
/// Einheit.
type Ergebnisformel<'m> = (&'static str, GroesseId, Option<(&'m Ausdruck, f64, f64)>);

/// Die Ergebnisse mit ihren Werten. Ergebnisse dürfen andere nutzen (Schwerpunkt aus der
/// Fläche): ausgewertet wird, bis nichts Neues mehr dazukommt.
fn ergebnisse(
    modell: &Modell,
    eintrag: &Werkzeugeintrag,
    wert: &dyn Fn(GroesseId) -> Option<f64>,
) -> Vec<Werkzeugergebnis> {
    // Jede Gleichung steht in SI: links die Größe (umgerechnet), rechts die Formel.
    let formeln: Vec<Ergebnisformel<'_>> = eintrag
        .kopf
        .art
        .ergebnisse()
        .iter()
        .filter_map(|f| {
            let g = modell.groesse_id(&eintrag.kopf.innen(f))?;
            let formel = eintrag.bloecke.iter().find_map(|&b| {
                let Inhalt::Gleichung { links, rechts } = modell.block(b)?.inhalt() else {
                    return None;
                };
                match links {
                    Ausdruck::Groesse(h) if *h == g => Some((rechts, 1.0, 0.0)),
                    Ausdruck::Umgerechnet {
                        innen,
                        faktor,
                        versatz,
                    } if **innen == Ausdruck::Groesse(g) => Some((rechts, *faktor, *versatz)),
                    _ => None,
                }
            });
            Some((*f, g, formel))
        })
        .collect();
    let mut werte: HashMap<GroesseId, f64> = HashMap::new();
    for _ in 0..=formeln.len() {
        let mut neu = false;
        for (_, g, formel) in &formeln {
            if werte.contains_key(g) {
                continue;
            }
            let v = formel.and_then(|(f, faktor, versatz)| {
                let si = f.wert(&|h: GroesseId| {
                    if formeln.iter().any(|(_, k, _)| *k == h) {
                        werte.get(&h).copied()
                    } else {
                        wert(h)
                    }
                })?;
                Some((si - versatz) / faktor)
            });
            if let Some(v) = v.filter(|v| v.is_finite()) {
                werte.insert(*g, v);
                neu = true;
            }
        }
        if !neu {
            break;
        }
    }
    // Rundungsrauschen (ein Deviationsmoment von 1e-10 neben 4e5) als Null.
    let gross = |einheit: &str| {
        formeln
            .iter()
            .filter(|(_, g, _)| modell.groesse(*g).is_some_and(|x| x.einheit() == einheit))
            .filter_map(|(_, g, _)| werte.get(g))
            .fold(0.0_f64, |m, v| m.max(v.abs()))
    };
    formeln
        .iter()
        .filter_map(|(funktion, g, _)| {
            let groesse = modell.groesse(*g)?;
            let nutzer = modell
                .bloecke()
                .iter()
                .filter(|(b, _)| !modell.ist_innenblock(*b))
                .filter(|(_, block)| match block.inhalt() {
                    Inhalt::Gleichung { links, rechts } => {
                        links.groessen().contains(g) || rechts.groessen().contains(g)
                    }
                    _ => false,
                })
                .map(|(_, block)| block.name().to_owned())
                .collect();
            let (beschreibung, zeichen) = ergebnisname(funktion);
            Some(Werkzeugergebnis {
                funktion: (*funktion).to_owned(),
                beschreibung,
                zeichen: zeichen.to_owned(),
                wert: werte.get(g).map(|&v| {
                    if v.abs() < 1e-12 * gross(groesse.einheit()) {
                        0.0
                    } else {
                        v
                    }
                }),
                einheit: groesse.einheit().to_owned(),
                nutzer,
            })
        })
        .collect()
}

/// Die Modellgrößen, die die Zeilen des Werkzeugs nennen.
fn bindungen(
    modell: &Modell,
    eintrag: &Werkzeugeintrag,
    belegung: &Belegung,
) -> Vec<Werkzeugbindung> {
    let mut gesehen = HashSet::new();
    let mut liste = Vec::new();
    for (&b, zeile) in eintrag.bloecke.iter().zip(&eintrag.blockzeilen) {
        if zeile.is_none() {
            continue;
        }
        let Some(Inhalt::Gleichung { links, rechts }) =
            modell.block(b).map(wirknetz_kern::Block::inhalt)
        else {
            continue;
        };
        for g in links.groessen().into_iter().chain(rechts.groessen()) {
            let Some(groesse) = modell.groesse(g) else {
                continue;
            };
            if groesse.ist_innen() || !gesehen.insert(g) {
                continue;
            }
            liste.push(Werkzeugbindung {
                name: groesse.name().to_owned(),
                einheit: groesse.einheit().to_owned(),
                beschreibung: groesse.beschreibung().unwrap_or_default().to_owned(),
                wert: belegung.wert(g),
            });
        }
    }
    liste
}

/// Die Werte der Wertquelle: für eine Frage ihre gelöste Antwort (bekannte und gesuchte
/// Größen), für einen Punkt seine Werte. Lässt sich die Frage nicht lösen, bleiben ihre
/// bekannten Werte, und der dritte Wert sagt, warum.
fn belegung(geladen: &Geladen, quelle: &Wertquelle) -> (Belegung, Wertquelle, Option<String>) {
    let name = match quelle {
        Wertquelle::Zeichnung => return (Belegung::neu(), Wertquelle::Zeichnung, None),
        Wertquelle::Punkt(name) => {
            return match geladen.modell().punkt(name) {
                Some(p) => (Belegung::aus_punkt(p), quelle.clone(), None),
                None => (Belegung::neu(), Wertquelle::Zeichnung, None),
            };
        }
        Wertquelle::Frage(name) => name,
    };
    let Some(stellung) = geladen.modell().frage(name).and_then(|f| f.stellung()) else {
        return (Belegung::neu(), Wertquelle::Zeichnung, None);
    };
    let mut belegung = stellung.belegung().clone();
    let geloest = geladen
        .struktur()
        .pruefe(stellung.frage())
        .map_err(|f| f.to_string())
        .and_then(|geprueft| {
            Ort::neu(&geprueft, &belegung)
                .and_then(Ort::loese)
                .map(|l| l.belegung())
                .map_err(|f| f.to_string())
        });
    match geloest {
        Ok(werte) => {
            for (g, w) in werte.iter() {
                belegung.setze(g, w);
            }
            (belegung, quelle.clone(), None)
        }
        Err(grund) => (
            belegung,
            quelle.clone(),
            Some(format!(
                "{} {grund}",
                t!(
                    "Die Frage lässt sich nicht lösen; gezeigt sind nur ihre bekannten Werte.",
                    "The question cannot be solved; only its known values are shown."
                )
            )),
        ),
    }
}

/// Nur die bekannten Werte der Wertquelle (ohne zu lösen).
fn bekannte(geladen: &Geladen, quelle: &Wertquelle) -> Belegung {
    match quelle {
        Wertquelle::Frage(name) => geladen
            .modell()
            .frage(name)
            .and_then(|f| f.stellung())
            .map_or_else(Belegung::neu, |s| s.belegung().clone()),
        Wertquelle::Punkt(name) => geladen
            .modell()
            .punkt(name)
            .map_or_else(Belegung::neu, Belegung::aus_punkt),
        Wertquelle::Zeichnung => Belegung::neu(),
    }
}

/// Die Formel hinter `=` einer Bedingung mit ihrem Wert.
/// Der Wert ist in den Einheiten der genannten Größen (die Formel ist noch nicht in SI
/// umgerechnet).
fn masswert(modell: &Modell, text: &str, belegung: &Belegung) -> Masswert {
    let finde = |n: &str| modell.groesse_id(n);
    let wert = wirknetz_kern::ausdruck::lies::<wirknetz_kern::id::Modellebene, _>(text, &finde)
        .ok()
        .and_then(|a| a.wert(&|g| belegung.wert(g)))
        .filter(|v| v.is_finite());
    Masswert {
        text: text.to_owned(),
        wert,
    }
}

/// Der Inhalt je Werkzeug.
fn inhalt(
    modell: &Modell,
    eintrag: &Werkzeugeintrag,
    x: &[f64],
    belegung: &Belegung,
    text: &str,
    zeilen: &[usize],
    ergebnisse: &[Werkzeugergebnis],
) -> Werkzeuginhalt {
    match &eintrag.block {
        Werkzeugblock::Skizze(s) => Werkzeuginhalt::Skizze(skizzenbild(
            modell, eintrag, s, x, belegung, text, zeilen, ergebnisse,
        )),
    }
}

/// Die Lagen der Punkte aus den Werten der inneren Größen.
pub(crate) fn punktlagen(skizze: &Skizze, x: &[f64]) -> Vec<[f64; 2]> {
    (0..skizze.punkte().len())
        .map(|k| {
            [
                x.get(2 * k).copied().unwrap_or(0.0),
                x.get(2 * k + 1).copied().unwrap_or(0.0),
            ]
        })
        .collect()
}

fn form(f: Form) -> Skizzenform {
    match f {
        Form::Linie { anfang, ende } => Skizzenform::Linie {
            anfang: anfang.nummer(),
            ende: ende.nummer(),
        },
        Form::Bogen {
            mitte,
            anfang,
            ende,
        } => Skizzenform::Bogen {
            mitte: mitte.nummer(),
            anfang: anfang.nummer(),
            ende: ende.nummer(),
        },
        Form::Kreis { mitte, rand } => Skizzenform::Kreis {
            mitte: mitte.nummer(),
            rand: rand.nummer(),
        },
    }
}

fn bezug(b: Bezug) -> Skizzenbezug {
    match b {
        Bezug::Punkt(p) => Skizzenbezug::Punkt(p.nummer()),
        Bezug::Gerade(a, b) => Skizzenbezug::Gerade(a.nummer(), b.nummer()),
        Bezug::Rund { mitte, rand } => Skizzenbezug::Rund {
            mitte: mitte.nummer(),
            rand: rand.nummer(),
        },
    }
}

/// Der Wert eines Ergebnisses aus der Liste.
fn ergebnis(liste: &[Werkzeugergebnis], funktion: &str) -> Option<f64> {
    liste
        .iter()
        .find(|e| e.funktion == funktion)
        .and_then(|e| e.wert)
}

/// Die Skizze mit gelösten Lagen, Farben, Konturen, Schwerpunkt und Hauptachse.
#[expect(clippy::too_many_arguments, reason = "alles, was das Bild braucht")]
#[expect(clippy::too_many_lines, reason = "ein Abschnitt je Teil des Bilds")]
fn skizzenbild(
    modell: &Modell,
    eintrag: &Werkzeugeintrag,
    skizze: &Skizze,
    x: &[f64],
    belegung: &Belegung,
    text: &str,
    zeilen: &[usize],
    ergebnisse: &[Werkzeugergebnis],
) -> Skizzenbild {
    let freiheit = eintrag.freiheit(modell);
    let freie_punkte = skizze.freie_punkte(eintrag, &freiheit);
    let freie_elemente = skizze.freie_elemente(&freie_punkte);
    let ueber = skizze.ueberbestimmte(eintrag, &freiheit);
    let lagen = punktlagen(skizze, x);
    let punkte = skizze
        .punkte()
        .iter()
        .enumerate()
        .map(|(i, p)| Skizzenpunkt {
            name: p.name.clone(),
            lage: lagen.get(i).copied().unwrap_or(p.lage),
            zeile: p.zeile,
            frei: freie_punkte.contains(&PunktNr::aus(i)),
        })
        .collect();
    let elemente = skizze
        .elemente()
        .iter()
        .enumerate()
        .map(|(i, e)| Skizzenelement {
            form: form(e.form),
            konstruktion: e.konstruktion,
            zeile: e.zeile,
            bestimmt: if freie_elemente.contains(&i) {
                Bestimmtheit::Frei
            } else {
                Bestimmtheit::Bestimmt
            },
        })
        .collect();
    let textzeilen: Vec<&str> = text.lines().collect();
    let bedingungen = skizze
        .bedingungen()
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let zeile = zeilen
                .get(b.zeile)
                .and_then(|z| textzeilen.get(z.saturating_sub(1)))
                .map(|z| z.split('#').next().unwrap_or_default().trim())
                .unwrap_or_default();
            let werte = b
                .werte
                .iter()
                .map(|o| {
                    masswert(
                        modell,
                        zeile.get(o.von..o.bis).unwrap_or_default(),
                        belegung,
                    )
                })
                .collect();
            Skizzenbedingung {
                wort: b.art.wort().to_owned(),
                bezuege: b.bezuege.iter().copied().map(bezug).collect(),
                werte,
                zeile: b.zeile,
                ueberbestimmt: ueber.contains(&i),
            }
        })
        .collect();
    let konturen = skizze
        .konturen()
        .iter()
        .map(|k| Skizzenkontur {
            kanten: k
                .kanten
                .iter()
                .filter_map(|&(f, richtung)| {
                    let i = skizze.elemente().iter().position(|e| e.form == f)?;
                    Some((i, richtung < 0.0))
                })
                .collect(),
            loch: k.ist_loch(),
        })
        .collect();
    let schwerpunkt = ergebnis(ergebnisse, "centroid_x").zip(ergebnis(ergebnisse, "centroid_y"));
    let hauptachse = match (
        ergebnis(ergebnisse, "inertia_x"),
        ergebnis(ergebnisse, "inertia_y"),
        ergebnis(ergebnisse, "inertia_xy"),
    ) {
        // Eigenrichtung von [[I_y, I_xy], [I_xy, I_x]] (Momente zweiten Grades von x, y).
        (Some(iy), Some(iz), Some(iyz)) => Some(0.5 * (2.0 * iyz).atan2(iz - iy)),
        _ => None,
    };
    let wert = wertgeber(eintrag, x, belegung);
    let umgeklappt = eintrag
        .block
        .pruefe_loesung(eintrag, &wert)
        .err()
        .map(|k| k.to_string());
    Skizzenbild {
        punkte,
        elemente,
        bedingungen,
        konturen,
        schwerpunkt: schwerpunkt.map(|(y, z)| [y, z]),
        hauptachse,
        umgeklappt,
        abtastungen: abtastungen(modell, eintrag, skizze, x, belegung),
        wege: wege(skizze, &lagen),
        offen: !skizze.offene_ketten().is_empty(),
        anmerkungen: skizze
            .anmerkungen()
            .iter()
            .map(|a| protokoll::Skizzenanmerkung {
                punkt: a.punkt.nummer(),
                text: a.text.clone(),
                anker: a.anker.wort().to_owned(),
                zeile: a.zeile,
            })
            .collect(),
    }
}

/// Die benannten Wege (`path`) mit ihrer gezeichneten Länge.
fn wege(skizze: &Skizze, lagen: &[[f64; 2]]) -> Vec<protokoll::Skizzenweg> {
    skizze
        .wege()
        .iter()
        .map(|w| protokoll::Skizzenweg {
            name: w.name.clone(),
            zeile: w.zeile,
            punkte: w.punkte.iter().map(|p| p.nummer()).collect(),
            stuecke: w
                .stuecke
                .iter()
                .filter_map(|st| {
                    let i = skizze.elemente().iter().position(|e| e.form == st.form)?;
                    Some((i, st.vorwaerts))
                })
                .collect(),
            laenge: skizze.weg_laenge(&w.name, lagen).unwrap_or(0.0),
        })
        .collect()
}

/// Eine Abtastung entlang eines Wegs (je Weg und Laufgröße eine, mit allen Funktionen).
fn weg_abtastung(
    aus: &mut Vec<protokoll::Skizzenabtastung>,
    lauf: &str,
    weg: &str,
    funktion: &str,
) {
    use protokoll::{Skizzenabtastung, Skizzenachse};
    if let Some(e) = aus
        .iter_mut()
        .find(|e| e.achse == Skizzenachse::Weg && e.weg.as_deref() == Some(weg) && e.lauf == lauf)
    {
        if !e.funktionen.iter().any(|f| f == funktion) {
            e.funktionen.push(funktion.to_owned());
        }
    } else {
        aus.push(Skizzenabtastung {
            lauf: lauf.to_owned(),
            achse: Skizzenachse::Weg,
            bezug: None,
            nullpunkt: None,
            spanne: None,
            funktionen: vec![funktion.to_owned()],
            weg: Some(weg.to_owned()),
        });
    }
}

/// Die Laufgrößen, über denen Größen des Modells diese Skizze abtasten, mit ihrer Spanne in
/// Koordinaten der Skizze.
fn abtastungen(
    modell: &Modell,
    eintrag: &Werkzeugeintrag,
    skizze: &Skizze,
    x: &[f64],
    belegung: &Belegung,
) -> Vec<protokoll::Skizzenabtastung> {
    use protokoll::{Skizzenabtastung, Skizzenachse};
    use wirknetz_kern::Skizzenachse as Achse;
    let lagen = punktlagen(skizze, x);
    let einheit = eintrag
        .kopf
        .einheit
        .as_deref()
        .and_then(|e| wirknetz_kern::einheit::lies(e).ok());
    // Entlang `y` zählt die zweite Einheit (nur Skizzen mit zwei Einheiten haben eine).
    let einheit_y = eintrag
        .kopf
        .einheit_y
        .as_deref()
        .and_then(|e| wirknetz_kern::einheit::lies(e).ok());
    let mut aus: Vec<Skizzenabtastung> = Vec::new();
    for a in modell.abtastungen() {
        if a.skizze() != eintrag.kopf.name {
            continue;
        }
        let Some(lauf) = a.lauf().and_then(|g| modell.groesse(g).map(|k| (g, k))) else {
            continue;
        };
        let achse = match a.achse() {
            Achse::X => Skizzenachse::X,
            Achse::Y => Skizzenachse::Y,
            Achse::Winkel => Skizzenachse::Winkel,
            Achse::Weg => {
                // Ein Weg trägt Marken der Bogenlänge; das Lineal gibt es dort nicht.
                if let Some(weg) = a.weg() {
                    weg_abtastung(&mut aus, lauf.1.name(), weg, a.funktion().name());
                }
                continue;
            }
        };
        let bezug = a.bezugspunkt().map(str::to_owned);
        // Der Bezugspunkt in der Achse der Zeichnung.
        let versatz = match &bezug {
            None => Some(0.0),
            Some(n) => skizze
                .punkte()
                .iter()
                .position(|p| &p.name == n)
                .and_then(|i| lagen.get(i))
                .map(|l| match achse {
                    Skizzenachse::X => l[0],
                    Skizzenachse::Y => l[1],
                    // Der Winkel zählt um den Punkt: Der Punkt selbst ist der Mittelpunkt.
                    Skizzenachse::Winkel | Skizzenachse::Weg => 0.0,
                }),
        };
        // Die Grenzen der Laufgröße (SI) in die Einheit der Skizze.
        let spanne = modell
            .laeufe()
            .rolle(lauf.0)
            .and_then(|r| modell.laeufe().lauf(r.lauf()))
            .and_then(|l| l.spanne())
            .and_then(|s| {
                let si = |e: &wirknetz_kern::Ausdruck| {
                    e.wert(&|g| belegung.wert(g)).filter(|v| v.is_finite())
                };
                // Ein Winkel bleibt im Bogenmaß.
                let um = |v: f64| match achse {
                    Skizzenachse::Winkel => v,
                    Skizzenachse::Y => einheit_y
                        .as_ref()
                        .or(einheit.as_ref())
                        .map_or(v, |e| e.aus_si(v)),
                    Skizzenachse::X | Skizzenachse::Weg => {
                        einheit.as_ref().map_or(v, |e| e.aus_si(v))
                    }
                };
                Some((si(s.von())?, si(s.bis())?)).map(|(v, b)| (um(v), um(b)))
            })
            .zip(versatz)
            .map(|((v, b), o)| match achse {
                Skizzenachse::Winkel => (v, b),
                _ => (o + v, o + b),
            });
        let nullpunkt = match achse {
            Skizzenachse::Winkel => None,
            _ => versatz,
        };
        let funktion = a.funktion().name().to_owned();
        if let Some(e) = aus
            .iter_mut()
            .find(|e| e.lauf == lauf.1.name() && e.achse == achse && e.bezug == bezug)
        {
            if !e.funktionen.contains(&funktion) {
                e.funktionen.push(funktion);
            }
        } else {
            aus.push(Skizzenabtastung {
                lauf: lauf.1.name().to_owned(),
                achse,
                bezug,
                nullpunkt,
                spanne,
                funktionen: vec![funktion],
                weg: None,
            });
        }
    }
    aus
}

impl Bestand {
    fn werkzeugdatei(&self, pfad: &DateiPfad) -> Result<&Datei, DateiFehler> {
        self.dateien
            .get(pfad)
            .map(AsRef::as_ref)
            .ok_or_else(|| DateiFehler::Unbekannt {
                datei: pfad.clone(),
            })
    }

    /// Öffnet ein Werkzeug: Inhalt, gelöst mit den Werten der Wertquelle, Ergebnisse,
    /// Meldungen, Bindungen. `None`, wenn die Datei kein gutes Modell oder kein solches
    /// Werkzeug hat.
    ///
    /// # Errors
    /// Unbekannte Datei.
    pub fn werkzeug(
        &self,
        anfrage: &WerkzeugAnfrage,
    ) -> Result<Option<Werkzeugstand>, DateiFehler> {
        let datei = self.werkzeugdatei(&anfrage.datei)?;
        let (Some(geladen), Some(text)) = (datei.geladen.as_ref(), datei.text()) else {
            return Ok(None);
        };
        let modell = geladen.modell();
        let Some(eintrag) = modell.werkzeug(&anfrage.werkzeug) else {
            return Ok(None);
        };
        let Some((kopfzeile, zeilen)) = abschnittszeilen(text, &eintrag.kopf.name) else {
            return Ok(None);
        };
        let (mut belegung, werte, frage_fehler) = belegung(geladen, &anfrage.werte);
        let (x, erfuellt) = geloest(modell, eintrag, &mut belegung);
        let wert = wertgeber(eintrag, &x, &belegung);
        let ergebnisse = ergebnisse(modell, eintrag, &wert);
        let inhalt = inhalt(modell, eintrag, &x, &belegung, text, &zeilen, &ergebnisse);
        let meldungen = datei
            .meldungen
            .jetzt()
            .iter()
            .filter(|m| m.datei == anfrage.datei)
            .filter_map(|m| {
                let zeile = if m.stelle.zeile == kopfzeile {
                    None
                } else {
                    Some(zeilen.iter().position(|&z| z == m.stelle.zeile)?)
                };
                Some(Werkzeugmeldung {
                    zeile,
                    art: m.art,
                    text: m.satz.clone(),
                })
            })
            .collect();
        Ok(Some(Werkzeugstand {
            kopf: Werkzeugkopf {
                art: art(eintrag.kopf.art),
                name: eintrag.kopf.name.clone(),
                einheit: eintrag.kopf.einheit.clone(),
                einheit_y: eintrag.kopf.einheit_y.clone(),
                beschreibung: eintrag.kopf.beschreibung.as_ref().map(|b| b.jetzt().to_owned()),
                zeile: kopfzeile,
                zeilen,
            },
            inhalt,
            ergebnisse,
            meldungen,
            // Ohne Wertquelle gibt es keine Werte; was die Zeichnung für freie Größen misst,
            // ist nur der Startwert des Lösers.
            bindungen: if anfrage.werte == Wertquelle::Zeichnung {
                bindungen(modell, eintrag, &Belegung::neu())
            } else {
                bindungen(modell, eintrag, &belegung)
            },
            frei: eintrag.freiheit(modell).frei,
            fragen: modell.fragen().iter().map(|f| f.name().to_owned()).collect(),
            punkte: modell.punkte().iter().map(|p| p.name().to_owned()).collect(),
            werte,
            unerfuellbar: frage_fehler.or_else(|| {
                (!erfuellt).then(|| {
                    t!(
                        "Mit diesen Werten lässt sich die Zeichnung nicht erfüllen; gezeigt ist sie, wie sie im Text steht.",
                        "These values cannot be met by the drawing; it is shown as written in the text."
                    )
                    .to_owned()
                })
            }),
        }))
    }

    /// Zieht am Griff eines Werkzeugs und löst live, ohne zu speichern.
    ///
    /// # Errors
    /// Unbekannte Datei.
    pub fn ziehe_werkzeug(&self, anfrage: &ZiehAnfrage) -> Result<ZiehAntwort, DateiFehler> {
        let leer = ZiehAntwort {
            lage: None,
            ergebnisse: Vec::new(),
        };
        let datei = self.werkzeugdatei(&anfrage.datei)?;
        let Some(geladen) = datei.geladen.as_ref() else {
            return Ok(leer);
        };
        let modell = geladen.modell();
        let Some(eintrag) = modell.werkzeug(&anfrage.werkzeug) else {
            return Ok(leer);
        };
        // Start ist der gelöste Stand; gezogen wird mit den bekannten Werten allein, so
        // folgen gesuchte Größen (etwa t) dem Zug.
        let (mut geloeste, _, _) = belegung(geladen, &anfrage.werte);
        let (start, _) = geloest(modell, eintrag, &mut geloeste);
        let mut belegung = bekannte(geladen, &anfrage.werte);
        let x = match (&eintrag.block, &anfrage.griff) {
            (Werkzeugblock::Skizze(s), Werkzeuggriff::Skizzenpunkt(name)) => {
                let Some(k) = s.punkt_nr(name).map(PunktNr::nummer) else {
                    return Ok(leer);
                };
                let gezogen = [(2 * k, anfrage.ziel[0]), (2 * k + 1, anfrage.ziel[1])];
                eintrag.ziehe(modell, &belegung, &start, &gezogen)
            }
        };
        let Some(x) = x else {
            return Ok(leer);
        };
        for &(g, w) in &x.frei {
            belegung.setze(g, w);
        }
        let x = x.innen;
        let wert = wertgeber(eintrag, &x, &belegung);
        let ergebnisse = ergebnisse(modell, eintrag, &wert);
        let lage = match &eintrag.block {
            Werkzeugblock::Skizze(s) => Werkzeuglage::Skizze(punktlagen(s, &x)),
        };
        Ok(ZiehAntwort {
            lage: Some(lage),
            ergebnisse,
        })
    }
}

/// Führt einen Werkzeugbefehl am Quelltext aus.
///
/// # Errors
/// Was der Kern ablehnt.
pub(crate) fn fuehre_aus(
    q: &mut Quelltext,
    werkzeug: &str,
    befehl: &Werkzeugbefehl,
) -> Result<(), Aenderungsfehler> {
    match befehl {
        Werkzeugbefehl::ZeilenEinfuegen(zeilen) => {
            for z in zeilen {
                q.fuege_werkzeugzeile_ein(werkzeug, z)?;
            }
        }
        Werkzeugbefehl::Entfernen(zeilen) => {
            let mut alle = mitzuentfernen(q, werkzeug, zeilen);
            alle.sort_unstable();
            alle.dedup();
            for z in alle.into_iter().rev() {
                q.entferne_werkzeugzeile(werkzeug, z)?;
            }
        }
        Werkzeugbefehl::ZeilenErsetzen(ersatz) => {
            let mut alt: Vec<usize> = ersatz.iter().map(|(z, _)| *z).collect();
            alt.sort_unstable();
            alt.dedup();
            for z in alt.into_iter().rev() {
                q.entferne_werkzeugzeile(werkzeug, z)?;
            }
            for (_, neu) in ersatz {
                q.fuege_werkzeugzeile_ein(werkzeug, neu)?;
            }
        }
        Werkzeugbefehl::WertSetzen { zeile, wert } => {
            q.setze_bedingungswert(werkzeug, *zeile, wert)?;
        }
        Werkzeugbefehl::Eigen(Werkzeugeigen::Skizze(Skizzenbefehl::Lagen(lagen))) => {
            let lagen: Vec<(&str, f64, f64)> =
                lagen.iter().map(|(n, y, z)| (n.as_str(), *y, *z)).collect();
            q.setze_skizzenpunkte(werkzeug, &lagen)?;
        }
        Werkzeugbefehl::Eigen(Werkzeugeigen::Skizze(Skizzenbefehl::Einheiten { x, y })) => {
            q.setze_werkzeugeinheiten(werkzeug, x, y.as_deref())?;
        }
    }
    Ok(())
}

/// Die Zeilen, die mit `zeilen` gehen: Was einen entfernten Punkt nennt, eine Bedingung an
/// einer entfernten Linie und Punkte, die danach kein Element mehr nutzt.
fn mitzuentfernen(q: &Quelltext, werkzeug: &str, zeilen: &[usize]) -> Vec<usize> {
    let mut alle = zeilen.to_vec();
    let Some(modell) = q.modell().modell else {
        return alle;
    };
    let Some(eintrag) = modell.werkzeug(werkzeug) else {
        return alle;
    };
    match &eintrag.block {
        Werkzeugblock::Skizze(s) => {
            let weg_elemente: Vec<Form> = s
                .elemente()
                .iter()
                .filter(|e| zeilen.contains(&e.zeile))
                .map(|e| e.form)
                .collect();
            let mut weg_punkte: Vec<PunktNr> = (0..s.punkte().len())
                .map(PunktNr::aus)
                .filter(|&p| s.punkt(p).is_some_and(|p| zeilen.contains(&p.zeile)))
                .collect();
            // Punkte, die nur entfernte Elemente nutzten.
            for f in &weg_elemente {
                for p in f.punkte() {
                    let sonst = s
                        .elemente()
                        .iter()
                        .filter(|e| !zeilen.contains(&e.zeile))
                        .any(|e| e.form.punkte().contains(&p));
                    if !sonst && !weg_punkte.contains(&p) {
                        weg_punkte.push(p);
                    }
                }
            }
            // Ein Weg, dessen Punkt oder Element geht, geht mit.
            alle.extend(
                s.wege()
                    .iter()
                    .filter(|w| {
                        w.punkte.iter().any(|p| weg_punkte.contains(p))
                            || w.stuecke.iter().any(|st| weg_elemente.contains(&st.form))
                    })
                    .map(|w| w.zeile),
            );
            alle.extend(
                weg_punkte
                    .iter()
                    .filter_map(|&p| s.punkt(p).map(|p| p.zeile)),
            );
            // Eine Anmerkung an einem entfernten Punkt geht mit.
            alle.extend(
                s.anmerkungen()
                    .iter()
                    .filter(|a| weg_punkte.contains(&a.punkt))
                    .map(|a| a.zeile),
            );
            alle.extend(
                s.elemente()
                    .iter()
                    .filter(|e| e.form.punkte().iter().any(|p| weg_punkte.contains(p)))
                    .map(|e| e.zeile),
            );
            let linie_weg = |a: PunktNr, b: PunktNr| {
                weg_elemente.iter().any(|f| {
                    matches!(*f, Form::Linie { anfang, ende }
                        if (anfang, ende) == (a, b) || (anfang, ende) == (b, a))
                })
            };
            alle.extend(
                s.bedingungen()
                    .iter()
                    .filter(|b| {
                        b.bezuege.iter().any(|&z| match z {
                            Bezug::Gerade(a, e) => linie_weg(a, e),
                            Bezug::Punkt(_) | Bezug::Rund { .. } => false,
                        }) || b
                            .bezuege
                            .iter()
                            .flat_map(|z| z.punkte())
                            .any(|p| weg_punkte.contains(&p))
                    })
                    .map(|b| b.zeile),
            );
        }
    }
    alle
}

/// Legt ein leeres Werkzeug am Ende des Texts an; gibt den Namen zurück.
///
/// # Errors
/// Was der Kern ablehnt.
pub(crate) fn lege_an(
    q: &mut Quelltext,
    art: protokoll::Werkzeugart,
    wunsch: &str,
) -> Result<String, Aenderungsfehler> {
    let wunsch = if wunsch.trim().is_empty() {
        match art {
            protokoll::Werkzeugart::Skizze => "Skizze",
        }
    } else {
        wunsch.trim()
    };
    let name = q
        .freier_name(None, Elementart::Werkzeug, wunsch)
        .unwrap_or_else(|| wunsch.to_owned());
    let kopf = match art {
        protokoll::Werkzeugart::Skizze => format!("{} {name} [mm]\nend\n", art.wort()),
    };
    q.fuege_ein(wirknetz_kern::quelltext::Einfuegeort::Dateiende, &kopf)?;
    Ok(name)
}
