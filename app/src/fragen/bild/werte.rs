//! Was die Frage an den Knoten der offenen Ebene zeigt: reine Funktionen von der Antwort
//! des Diensts (Werte je Verwendung) zu den [`Knotenwerte`]n des Ebenenbilds.

use std::collections::HashSet;

use protokoll::{
    BlockName, Blockkennung, Ebenenbild, Ebenenelement, Ebenenlage, Ebenenwahl, Elementwert,
    GroesseName, Rolle, Symbolbild, Symbolform, Symboltextstueck, TeilPfad, Teilanschluss,
    Teilnachweise, Verwendungswerte, Zustand,
};

use crate::auswahl::Gewaehlt;
use crate::ebene::zeichnung::werttext;
use crate::ebene::{
    Ampel, Fragemarken, Innengroesse, Innenrolle, Knotenwert, Knotenwerte, Teilfrage, gewaehlt_von,
};
use crate::format;

/// Ab dieser Auslastung ist ein erfüllter Nachweis knapp.
pub const KNAPP: f64 = 0.9;

/// Die Marken eines Vorschlags von „Bestes“, mit vollen Namen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Marken {
    /// Die festen Größen der Frage (`fixed`).
    pub konstant: HashSet<GroesseName>,
    /// Die optimierten Größen und die, die der Vorschlag verändert.
    pub variiert: HashSet<GroesseName>,
    /// Die Zielgröße der Suche nach dem Besten.
    pub ziel: HashSet<GroesseName>,
    /// Die Nachweise, die ihn begrenzen.
    pub bindend: HashSet<Blockkennung>,
    /// Die Rolle jeder Größe der Frage, damit die Spalten einer Variantentabelle ihre Marke
    /// an der eigenen Zeile tragen.
    pub rollen: std::collections::HashMap<GroesseName, Rolle>,
}

/// Der volle Name von `name` am Ort `ort` (in einem Teil mit dem Pfad davor).
#[must_use]
pub fn voll(ort: Option<&TeilPfad>, name: &str) -> String {
    match ort.map(TeilPfad::als_str) {
        Some(o) if !o.is_empty() => format!("{o}{}{name}", protokoll::PFAD_TRENNER),
        _ => name.to_owned(),
    }
}

/// Die Werte der Verwendung, die die Ebene am Ort `ort` zeigt.
#[must_use]
pub fn werte_hier<'a>(
    bild: &'a Ebenenbild,
    ort: Option<&TeilPfad>,
) -> Option<&'a Verwendungswerte> {
    let Some(Ok(liste)) = &bild.werte else {
        return None;
    };
    let pfad = match (&bild.kopf.ebene, ort) {
        (Ebenenwahl::Oberste, _) => "",
        (Ebenenwahl::Baustein(_), Some(o)) => o.als_str(),
        (Ebenenwahl::Baustein(_), None) => return None,
    };
    liste.iter().find(|v| v.pfad.als_str() == pfad)
}

/// Ampel eines Nachweises.
#[must_use]
pub fn ampel(zustand: Option<Zustand>, auslastung: Option<f64>) -> Option<Ampel> {
    match (zustand?, auslastung) {
        (Zustand::Verletzt, _) => Some(Ampel::Verletzt),
        (Zustand::Erfuellt, Some(a)) if a >= KNAPP => Some(Ampel::Knapp),
        (Zustand::Erfuellt, _) => Some(Ampel::Gut),
    }
}

/// Ein bekannter Wert wie die Antwort ihn zeigt (Dezimalzeichen der Sprache, vier
/// Stellen); Text mit eigener Einheit oder Formel bleibt, wie er steht.
fn bekannt_text(wert: &str, einheit: &str) -> String {
    match protokoll::dezimalpunkt(wert).trim().parse::<f64>() {
        Ok(x) => format::mit_einheit(x, einheit, 4),
        Err(_) => wert.to_owned(),
    }
}

/// Wert und Rolle einer Größe.
fn groesse(w: Option<&Elementwert>, einheit: &str) -> Knotenwert {
    let mit = |x: f64| format::mit_einheit(x, einheit, 4);
    match w {
        Some(Elementwert::Bekannt { wert }) => Knotenwert {
            text: bekannt_text(wert, einheit),
            rolle: Some(Rolle::Bekannt(wert.clone())),
            titel: Some(
                t!(
                    "Bekannt: ihr Wert steht in der Frage",
                    "Known: its value is in the question"
                )
                .to_owned(),
            ),
            ..Knotenwert::default()
        },
        Some(Elementwert::Gesucht { wert }) => Knotenwert {
            text: wert.map(mit).unwrap_or_default(),
            rolle: Some(Rolle::Gesucht),
            titel: Some(
                t!(
                    "Gesucht: die Antwort nennt ihren Wert",
                    "Sought: the answer gives its value"
                )
                .to_owned(),
            ),
            ..Knotenwert::default()
        },
        Some(Elementwert::Zwischen { wert }) => Knotenwert {
            text: mit(*wert),
            titel: Some(
                t!(
                    "Mitgerechnet: liegt auf dem Weg zur Antwort und bekommt dabei einen Wert",
                    "Computed along: lies on the way to the answer and gets a value there"
                )
                .to_owned(),
            ),
            marken: Fragemarken {
                mitgerechnet: true,
                ..Fragemarken::default()
            },
            ..Knotenwert::default()
        },
        Some(Elementwert::ImAusschnitt) => Knotenwert {
            titel: Some(
                t!(
                    "Mitgerechnet: liegt auf dem Weg zur Antwort",
                    "Computed along: lies on the way to the answer"
                )
                .to_owned(),
            ),
            marken: Fragemarken {
                mitgerechnet: true,
                ..Fragemarken::default()
            },
            ..Knotenwert::default()
        },
        Some(Elementwert::Nachweis { .. }) | None => Knotenwert {
            titel: Some(
                t!(
                    "Nicht in der Frage: anklicken, dann oben als gesucht oder bekannt aufnehmen",
                    "Not in the question: click it, then add it above as sought or known"
                )
                .to_owned(),
            ),
            marken: Fragemarken {
                nicht: true,
                ..Fragemarken::default()
            },
            ..Knotenwert::default()
        },
    }
}

/// Zustand und Auslastung eines Nachweises.
fn nachweis(zustand: Option<Zustand>, auslastung: Option<f64>) -> Knotenwert {
    let wort = match zustand {
        Some(Zustand::Erfuellt) => t!("erfüllt", "holds"),
        Some(Zustand::Verletzt) => t!("nicht erfüllt", "fails"),
        None => t!("nicht bewertet", "not assessed"),
    };
    Knotenwert {
        text: auslastung.map_or_else(|| wort.to_owned(), format::prozent),
        ampel: ampel(zustand, auslastung),
        titel: Some(t!(
            format!("Nachweis der Frage: {wort}"),
            format!("Check of the question: {wort}")
        )),
        ..Knotenwert::default()
    }
}

/// Die Nachweise der Frage in einem Teil, zusammengefasst.
fn teil(n: &Teilnachweise) -> Knotenwert {
    let ampel = if n.verletzt > 0 {
        Some(Ampel::Verletzt)
    } else {
        n.hoechste
            .map(|a| if a >= KNAPP { Ampel::Knapp } else { Ampel::Gut })
    };
    let text = match n.hoechste {
        Some(a) => format::prozent(a),
        None if n.verletzt > 0 => t!("verletzt", "fails").to_owned(),
        None => String::new(),
    };
    let titel = if n.massgebend.is_empty() {
        t!(
            format!("{} Nachweise der Frage im Teil", n.anzahl),
            format!("{} checks of the question in the part", n.anzahl)
        )
    } else {
        t!(
            format!(
                "{} Nachweise der Frage im Teil, maßgebend {}",
                n.anzahl, n.massgebend
            ),
            format!(
                "{} checks of the question in the part, governing {}",
                n.anzahl, n.massgebend
            )
        )
    };
    Knotenwert {
        text,
        ampel,
        titel: Some(titel),
        ..Knotenwert::default()
    }
}

/// Was die Frage am Teil `teil` zeigt: die Werte der Größen, die sein Symbol nennt, und die
/// Größen darin, die die Frage als bekannt oder gesucht nennt. Übergebene Anschlüsse fehlen:
/// Sie sind Größen der Ebene und zeigen ihre Rolle dort.
fn teilfrage(
    teil: &str,
    anschluesse: &[Teilanschluss],
    symbol: Option<&Symbolbild>,
    hier: &Verwendungswerte,
    ort: Option<&TeilPfad>,
    marken: &Marken,
) -> Teilfrage {
    let vorne = format!("{teil}{}", protokoll::PFAD_TRENNER);
    let im_symbol: HashSet<&str> = symbol
        .iter()
        .flat_map(|s| &s.formen)
        .flat_map(|f| match f {
            Symbolform::Text { stuecke, .. } => stuecke.as_slice(),
            _ => &[],
        })
        .filter_map(|s| match s {
            Symboltextstueck::Groesse(g) => Some(g.as_str()),
            _ => None,
        })
        .collect();
    let mut aus = Teilfrage::default();
    for (n, w, einheit) in &hier.in_teilen {
        let Some(innen) = n.als_str().strip_prefix(vorne.as_str()) else {
            continue;
        };
        let text = werttext(w, einheit);
        if im_symbol.contains(innen)
            && let Some(t) = &text
        {
            aus.symbolwerte.insert(innen.to_owned(), t.clone());
        }
        if anschluesse
            .iter()
            .any(|a| a.name == innen && a.aussen.is_some())
        {
            continue;
        }
        let rolle = match w {
            Elementwert::Bekannt { .. }
                if marken
                    .konstant
                    .contains(&GroesseName::neu(voll(ort, n.als_str()))) =>
            {
                Innenrolle::Konstant
            }
            Elementwert::Bekannt { .. } => Innenrolle::Bekannt,
            Elementwert::Gesucht { .. } => Innenrolle::Gesucht,
            _ => continue,
        };
        aus.rollen.push(Innengroesse {
            name: n.clone(),
            innen: innen.to_owned(),
            rolle,
            wert: text.unwrap_or_default(),
            betont: false,
            kurve: None,
        });
    }
    aus.rollen
        .sort_by(|a, b| (a.rolle, &a.innen).cmp(&(b.rolle, &b.innen)));
    aus
}

/// Die Werte je Knoten der Lage: Größen mit Rolle und Wert (auch die nicht einbezogenen,
/// mit Marke), Nachweise mit Ampel, Teile mit ihren Nachweisen; dazu die Marken des
/// Vorschlags.
#[must_use]
pub fn knotenwerte(
    lage: &Ebenenlage,
    hier: Option<&Verwendungswerte>,
    ort: Option<&TeilPfad>,
    marken: &Marken,
) -> Knotenwerte {
    let wert = |i: usize| {
        hier.and_then(|h| {
            h.werte
                .iter()
                .find(|(nr, _)| nr.stelle() == i)
                .map(|(_, w)| w)
        })
    };
    let mut aus = Knotenwerte::new();
    for (i, k) in lage.knoten.iter().enumerate() {
        let w = wert(i);
        let kw = match &k.element {
            Ebenenelement::Groesse(g) => {
                let mut kw = groesse(w, &g.einheit);
                let n = GroesseName::neu(voll(ort, g.name.als_str()));
                kw.marken.variiert = marken.variiert.contains(&n);
                kw.marken.ziel = marken.ziel.contains(&n);
                kw.marken.konstant =
                    matches!(kw.rolle, Some(Rolle::Bekannt(_))) && marken.konstant.contains(&n);
                Some(kw)
            }
            Ebenenelement::Block(b) if b.ist_gruppe() => hier.and_then(|h| {
                let zeilen: Vec<_> = h
                    .zeilenwerte
                    .iter()
                    .filter(|(nr, _, _)| nr.stelle() == i)
                    .filter_map(|(_, z, w)| match w {
                        Elementwert::Nachweis {
                            zustand,
                            auslastung,
                        } => {
                            let kw = nachweis(*zustand, *auslastung);
                            Some((*z, kw.ampel, kw.text))
                        }
                        _ => None,
                    })
                    .collect();
                (!zeilen.is_empty()).then(|| Knotenwert {
                    zeilen,
                    ..Knotenwert::default()
                })
            }),
            Ebenenelement::Block(b) => match w {
                Some(Elementwert::Nachweis {
                    zustand,
                    auslastung,
                }) => {
                    let mut kw = nachweis(*zustand, *auslastung);
                    let n = BlockName::neu(voll(ort, b.name.name().als_str()));
                    let kennung = match &b.name {
                        Blockkennung::Modell(_) => Blockkennung::Modell(n),
                        Blockkennung::Zusatz(_) => Blockkennung::Zusatz(n),
                    };
                    kw.marken.bindend = marken.bindend.contains(&kennung);
                    Some(kw)
                }
                _ => None,
            },
            Ebenenelement::Teil {
                name,
                anschluesse,
                symbol,
                ..
            } => hier.map(|h| {
                let kw = h
                    .nachweise_in_teilen
                    .iter()
                    .find(|(t, _)| t == name)
                    .map(|(_, n)| teil(n))
                    .unwrap_or_default();
                Knotenwert {
                    teil: Some(teilfrage(
                        name.als_str(),
                        anschluesse,
                        symbol.as_ref(),
                        h,
                        ort,
                        marken,
                    )),
                    ..kw
                }
            }),
            // Eine Skizze, die an einem Skizzenplatz steht und keine gewählte Zeile wählt.
            Ebenenelement::Werkzeug(w) if w.abgeblendet => Some(Knotenwert {
                marken: Fragemarken {
                    nicht: true,
                    ..Fragemarken::default()
                },
                ..Knotenwert::default()
            }),
            // Die Spalten einer Variantentabelle, die die Frage nennt: Rollenmarke an der Zeile.
            Ebenenelement::Auswahl(a) => spaltenrollen(a, ort, marken),
            Ebenenelement::Werkzeug(_) => None,
        };
        if let Some(kw) = kw {
            aus.insert(gewaehlt_von(&k.element), kw);
        }
    }
    aus
}

/// Die Rollen der Spalten einer Variantentabelle in der Frage, je an der Zeile der Spalte.
fn spaltenrollen(
    a: &protokoll::AuswahlInfo,
    ort: Option<&TeilPfad>,
    marken: &Marken,
) -> Option<Knotenwert> {
    let wahl = Some((
        a.am_punkt.clone(),
        a.weitere
            .iter()
            .map(|w| w.am_punkt.clone())
            .collect::<Vec<_>>(),
    ))
    .filter(|(z, w)| z.is_some() || w.iter().any(Option::is_some));
    let spalten: Vec<(usize, Rolle)> = a
        .katalog
        .iter()
        .flat_map(|t| t.spalten.iter().enumerate())
        .filter_map(|(c, g)| {
            let n = GroesseName::neu(voll(ort, g.als_str()));
            marken.rollen.get(&n).map(|r| (c, r.clone()))
        })
        .collect();
    (!spalten.is_empty() || wahl.is_some()).then(|| Knotenwert {
        spalten,
        wahl,
        ..Knotenwert::default()
    })
}

/// Eine Rollenzahl der Leiste: Ein Klick hebt ihre Knoten hervor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rollengruppe {
    /// Gesuchte Größen.
    Gesucht,
    /// Bekannte Größen.
    Bekannt,
    /// Feste Größen.
    Konstant,
    /// Nachweise der Frage.
    Nachweise,
    /// Mitgerechnete Größen.
    Mitgerechnet,
    /// Größen außerhalb der Frage.
    Nicht,
    /// Vom Vorschlag veränderte Größen.
    Variiert,
    /// Bindende Nachweise.
    Bindend,
}

impl Rollengruppe {
    /// Ob der Knoten `g` mit `w` zu dieser Gruppe gehört (dieselbe Regel wie [`zaehle`]).
    #[must_use]
    pub fn trifft(self, g: &Gewaehlt, w: &Knotenwert) -> bool {
        if let Some(t) = &w.teil
            && t.rollen.iter().any(|r| self.trifft_innen(r.rolle))
        {
            return true;
        }
        match self {
            Self::Gesucht => matches!(w.rolle, Some(Rolle::Gesucht)),
            Self::Bekannt => matches!(w.rolle, Some(Rolle::Bekannt(_))) && !w.marken.konstant,
            Self::Konstant => w.marken.konstant,
            Self::Nachweise => w.rolle.is_none() && matches!(g, Gewaehlt::Block(_)),
            Self::Mitgerechnet => w.marken.mitgerechnet,
            Self::Nicht => w.marken.nicht,
            Self::Variiert => w.marken.variiert,
            Self::Bindend => w.marken.bindend,
        }
    }
}

impl Rollengruppe {
    /// Ob eine Größe in einem Teil mit dieser Rolle zu der Gruppe gehört.
    #[must_use]
    pub const fn trifft_innen(self, r: Innenrolle) -> bool {
        matches!(
            (self, r),
            (Self::Gesucht, Innenrolle::Gesucht)
                | (Self::Bekannt, Innenrolle::Bekannt)
                | (Self::Konstant, Innenrolle::Konstant)
        )
    }
}

/// Was aus der Antwort beim Überfahren im Bild hervortritt (volle Namen).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hervor {
    /// Eine Größe (gesucht oder bekannt).
    Groesse(GroesseName),
    /// Ein Block, etwa ein Nachweis.
    Block(BlockName),
}

impl Hervor {
    /// Ob der Knoten `g` der Ebene an `ort` dieses Element ist.
    #[must_use]
    pub fn trifft(&self, g: &Gewaehlt, ort: Option<&TeilPfad>) -> bool {
        match (self, g) {
            (Self::Groesse(n), Gewaehlt::Groesse(k)) => n.als_str() == voll(ort, k.als_str()),
            (Self::Block(n), Gewaehlt::Block(k)) => n.als_str() == voll(ort, k.name().als_str()),
            _ => false,
        }
    }
}

/// Setzt die Marke `betont`: Überfahren in der Antwort (`hervor`) geht vor der Rollenzahl
/// (`gruppe`). Ohne beides ist nichts betont.
pub fn betone(
    werte: &mut Knotenwerte,
    gruppe: Option<Rollengruppe>,
    hervor: Option<&Hervor>,
    ort: Option<&TeilPfad>,
) {
    for (g, w) in werte.iter_mut() {
        if let Some(t) = &mut w.teil {
            for r in &mut t.rollen {
                r.betont = match (hervor, gruppe) {
                    (Some(Hervor::Groesse(n)), _) => n.als_str() == voll(ort, r.name.als_str()),
                    (Some(Hervor::Block(_)), _) | (None, None) => false,
                    (None, Some(gr)) => gr.trifft_innen(r.rolle),
                };
            }
        }
        let innen = w
            .teil
            .as_ref()
            .is_some_and(|t| t.rollen.iter().any(|r| r.betont));
        w.marken.betont = innen
            || match (hervor, gruppe) {
                (Some(h), _) => h.trifft(g, ort),
                (None, Some(r)) => r.trifft(g, w),
                (None, None) => false,
            };
    }
}

/// Wie viele Knoten welche Rolle haben, für die Leiste über dem Bild.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Zahlen {
    /// Gesuchte Größen.
    pub gesucht: usize,
    /// Bekannte Größen (ohne feste).
    pub bekannt: usize,
    /// Feste Größen.
    pub konstant: usize,
    /// Nachweise der Frage.
    pub nachweise: usize,
    /// Mitgerechnete Größen.
    pub mitgerechnet: usize,
    /// Größen außerhalb der Frage.
    pub nicht: usize,
    /// Vom Vorschlag veränderte Größen.
    pub variiert: usize,
    /// Bindende Nachweise.
    pub bindend: usize,
}

/// Zählt die Rollen in `werte`.
#[must_use]
pub fn zaehle(werte: &Knotenwerte) -> Zahlen {
    let mut z = Zahlen::default();
    for (g, w) in werte {
        match (&w.rolle, g) {
            (Some(Rolle::Gesucht), _) => z.gesucht += 1,
            (Some(Rolle::Bekannt(_)), _) if w.marken.konstant => z.konstant += 1,
            (Some(Rolle::Bekannt(_)), _) => z.bekannt += 1,
            // Ein Block mit mehreren Zeilen zählt seine Ungleichungen, nicht sich selbst.
            (_, Gewaehlt::Block(_)) if !w.zeilen.is_empty() => z.nachweise += w.zeilen.len(),
            (_, Gewaehlt::Block(_)) => z.nachweise += 1,
            _ => {}
        }
        for r in w.teil.iter().flat_map(|t| &t.rollen) {
            match r.rolle {
                Innenrolle::Gesucht => z.gesucht += 1,
                Innenrolle::Bekannt => z.bekannt += 1,
                Innenrolle::Konstant => z.konstant += 1,
            }
        }
        z.mitgerechnet += usize::from(w.marken.mitgerechnet);
        z.nicht += usize::from(w.marken.nicht);
        z.variiert += usize::from(w.marken.variiert);
        z.bindend += usize::from(w.marken.bindend);
    }
    z
}

/// Bei einer Frage mit Spanne: Verläufe über der Zeit zeigen am Knoten und am Platz im Teil
/// eine kleine Kurve statt der Zahl (aus den Verläufen der Antwort).
pub fn kurven(werte: &mut Knotenwerte, antwort: &protokoll::Antwort, ort: Option<&TeilPfad>) {
    use crate::ebene::zeichnung::{KURVE_B, KURVE_H};
    let kurve = |name: &str| -> Option<String> {
        let voll = GroesseName::neu(voll(ort, name));
        antwort.laeufe.iter().find_map(|b| {
            let k = b.kurve(&voll)?;
            crate::fragen::lauf::spur(&b.x, &k.werte, KURVE_B, KURVE_H)
        })
    };
    for (g, kw) in werte.iter_mut() {
        if let Gewaehlt::Groesse(n) = g {
            kw.kurve = kurve(n.als_str());
        }
        if let Some(t) = &mut kw.teil {
            for r in &mut t.rollen {
                r.kurve = kurve(r.name.als_str());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bekannte_werte_gerundet_wie_in_der_antwort() {
        let t = bekannt_text("0.3490658503988659", "");
        assert!(t.starts_with('0') && t.ends_with("3491"), "{t}");
        assert!(bekannt_text("1200", "MPa").ends_with("MPa"));
        // Mit eigener Einheit bleibt der Text.
        assert_eq!(bekannt_text("20 cm", "m"), "20 cm");
    }

    fn knoten(rolle: Option<Rolle>, nicht: bool) -> Knotenwert {
        let mut w = Knotenwert {
            rolle,
            ..Knotenwert::default()
        };
        w.marken.nicht = nicht;
        w
    }

    #[test]
    fn rollenzahl_und_ueberfahren_heben_hervor() {
        let s = Gewaehlt::Groesse(GroesseName::neu("S"));
        let m = Gewaehlt::Groesse(GroesseName::neu("m"));
        let n = Gewaehlt::Block(Blockkennung::Modell(BlockName::neu("Spannung")));
        let mut werte = Knotenwerte::new();
        werte.insert(s.clone(), knoten(Some(Rolle::Gesucht), false));
        werte.insert(m.clone(), knoten(None, true));
        werte.insert(n.clone(), knoten(None, false));
        betone(&mut werte, Some(Rollengruppe::Nicht), None, None);
        assert!(werte[&m].marken.betont && !werte[&s].marken.betont);
        betone(&mut werte, Some(Rollengruppe::Nachweise), None, None);
        assert!(werte[&n].marken.betont && !werte[&m].marken.betont);
        // Überfahren geht vor; in einem Teil zählt der volle Name.
        let h = Hervor::Groesse(GroesseName::neu("T.S"));
        let ort = TeilPfad::neu("T");
        betone(
            &mut werte,
            Some(Rollengruppe::Nachweise),
            Some(&h),
            Some(&ort),
        );
        assert!(werte[&s].marken.betont && !werte[&n].marken.betont);
        betone(&mut werte, None, None, None);
        assert!(werte.values().all(|w| !w.marken.betont));
    }

    #[test]
    fn ampel_nach_auslastung() {
        assert_eq!(ampel(Some(Zustand::Erfuellt), Some(0.5)), Some(Ampel::Gut));
        assert_eq!(
            ampel(Some(Zustand::Erfuellt), Some(0.95)),
            Some(Ampel::Knapp)
        );
        assert_eq!(
            ampel(Some(Zustand::Verletzt), Some(1.2)),
            Some(Ampel::Verletzt)
        );
        assert_eq!(ampel(None, Some(0.5)), None);
    }

    #[test]
    fn rollen_und_marken_der_groessen() {
        let b = groesse(
            Some(&Elementwert::Bekannt {
                wert: "0.02".into(),
            }),
            "m",
        );
        assert_eq!(b.rolle, Some(Rolle::Bekannt("0.02".into())));
        assert!(b.text.contains("mm"), "{}", b.text);
        let g = groesse(Some(&Elementwert::Gesucht { wert: Some(1.5) }), "kg");
        assert_eq!(g.rolle, Some(Rolle::Gesucht));
        assert!(
            groesse(Some(&Elementwert::Zwischen { wert: 3.0 }), "N")
                .marken
                .mitgerechnet
        );
        assert!(groesse(None, "N").marken.nicht);
    }

    #[test]
    fn rollen_der_groessen_in_einem_teil() {
        let hier = Verwendungswerte {
            pfad: TeilPfad::neu(""),
            werte: Vec::new(),
            zeilenwerte: Vec::new(),
            in_teilen: vec![
                (
                    GroesseName::neu("r1.R"),
                    Elementwert::Bekannt {
                        wert: "1000".into(),
                    },
                    "Ohm".into(),
                ),
                (
                    GroesseName::neu("r1.P"),
                    Elementwert::Gesucht { wert: Some(0.008) },
                    "W".into(),
                ),
                (
                    GroesseName::neu("r1.T"),
                    Elementwert::Bekannt { wert: "20".into() },
                    String::new(),
                ),
                (
                    GroesseName::neu("r2.R"),
                    Elementwert::Bekannt { wert: "5".into() },
                    "Ohm".into(),
                ),
                (
                    GroesseName::neu("r1.v"),
                    Elementwert::Zwischen { wert: 1.0 },
                    "V".into(),
                ),
            ],
            nachweise_in_teilen: Vec::new(),
        };
        let marken = Marken {
            konstant: [GroesseName::neu("r1.T")].into_iter().collect(),
            ..Marken::default()
        };
        let t = teilfrage("r1", &[], None, &hier, None, &marken);
        let rollen: Vec<_> = t
            .rollen
            .iter()
            .map(|r| (r.innen.as_str(), r.rolle))
            .collect();
        // Gesuchte zuerst; mitgerechnete und die anderer Teile fehlen.
        assert_eq!(
            rollen,
            [
                ("P", Innenrolle::Gesucht),
                ("R", Innenrolle::Bekannt),
                ("T", Innenrolle::Konstant)
            ]
        );
        assert_eq!(t.rollen[0].name.als_str(), "r1.P");
        // Ohne Symbol keine Werte für Texte des Symbols.
        assert!(t.symbolwerte.is_empty());
        // Die Leiste zählt die Größen im Teil mit.
        let mut werte = Knotenwerte::new();
        let teil = Gewaehlt::Teil(protokoll::TeilName::neu("r1"));
        werte.insert(
            teil.clone(),
            Knotenwert {
                teil: Some(t),
                ..Knotenwert::default()
            },
        );
        let z = zaehle(&werte);
        assert_eq!((z.gesucht, z.bekannt, z.konstant), (1, 1, 1));
        // Überfahren in der Antwort hebt das Teil und die Zeile hervor.
        let h = Hervor::Groesse(GroesseName::neu("r1.R"));
        betone(&mut werte, None, Some(&h), None);
        let w = &werte[&teil];
        assert!(w.marken.betont);
        assert!(
            w.teil
                .as_ref()
                .is_some_and(|t| t.rollen[1].betont && !t.rollen[0].betont)
        );
    }

    #[test]
    fn voller_name_am_ort() {
        assert_eq!(voll(None, "b"), "b");
        let o = TeilPfad::neu("s1.lager");
        assert_eq!(
            voll(Some(&o), "b"),
            format!("s1.lager{}b", protokoll::PFAD_TRENNER)
        );
    }
}
