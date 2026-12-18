//! Was Knöpfe und Tasten am gezeigten Ebenenbild tun: anlegen, löschen, zusammenfassen,
//! auflösen. Jede Aktion wird ein Befehl über [`crate::aendern`]; das Bild,
//! auf dem sie wirkt, steht in [`super::Ebenenstand::gezeigt`].

use dioxus::prelude::*;
use protokoll::{
    Bausteinwahl, Befehl, Ebenenelement, Elementwahl, Groessenangaben, Katalogaenderung, Laufrolle,
    Platzauswahl, Werkzeugart,
};

use super::zeichnung::Geteilt;
use super::{Bildlage, bearbeiten};
use crate::aendern::{self, Ziel};
use crate::auswahl::{Auswahl, Gewaehlt};
use crate::fenster::Fensterzustand;
use crate::tasten::Kuerzel;

/// Ein offenes Formular am Bild.
#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    /// Neue Größe: Name, Einheit, Beschreibung, Art; vorbelegt aus einem Vorschlag.
    NeueGroesse(Vorbelegt),
    /// Ein Teil eines Bausteins einsetzen: Liste der Bausteine.
    NeuesTeil,
}

/// Was das Formular einer neuen Größe mitbringt, wenn ein Vorschlag es öffnet („Größe x
/// anlegen“): das Zeichen und die Befehle, die nach dem Anlegen folgen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Vorbelegt {
    /// Das Zeichen.
    pub name: String,
    /// Die Einheit, wo der Vorschlag sie eindeutig kennt (etwa die der Laufgröße für eine
    /// ihrer Grenzen).
    pub einheit: String,
    /// Die Beschreibung, wo der Vorschlag eine kennt.
    pub beschreibung: String,
    /// Befehle danach (im selben Schritt, ein Rückgängig nimmt alles zurück).
    pub dann: Vec<Befehl>,
    /// Eine Laufgröße (Zeit t, Ort x …) mit Grenzen statt einer Zahl.
    pub laufgroesse: bool,
}

/// Ein Vorschlag „Größe x anlegen“ (zuerst `GroesseAnlegen` einer gewöhnlichen Größe): das
/// Formular, vorbelegt mit dem, was der Dienst schon weiß (Einheit, Beschreibung). Solche
/// Vorschläge öffnen das Formular, statt eine Größe mit unvollständigen Angaben anzulegen.
#[must_use]
pub fn anlegen_vorschlag(befehl: &Befehl) -> Option<Vorbelegt> {
    let Befehl::Mehrere(v) = befehl else {
        return None;
    };
    let (Befehl::GroesseAnlegen { angaben, .. }, rest) = v.split_first()? else {
        return None;
    };
    (angaben.lauf == Laufrolle::Keine).then(|| Vorbelegt {
        name: angaben.name.clone(),
        einheit: angaben.einheit.clone(),
        beschreibung: angaben.beschreibung.clone(),
        dann: rest.to_vec(),
        laufgroesse: false,
    })
}

/// Das Menü der rechten Maustaste am Bild: wo es steht (Bildpunkte in der Fläche) und
/// worauf geklickt wurde.
#[derive(Debug, Clone, PartialEq)]
pub struct Kontextmenue {
    /// Links, in Bildpunkten der Fläche.
    pub x: f64,
    /// Oben.
    pub y: f64,
    /// Das Element oder die Linie unter dem Zeiger; `None` auf freiem Grund.
    pub was: Option<Gewaehlt>,
}

/// Die Knoten der Auswahl als Elementnamen für einen Befehl (Knoten ohne Namen im Text, etwa
/// ein Zusatzblock, entfallen).
fn knotenwahlen(b: &Bildlage, nummern: impl IntoIterator<Item = usize>) -> Vec<Elementwahl> {
    nummern
        .into_iter()
        .filter_map(|n| b.namen.get(n)?.als_wahl())
        .collect()
}

/// Die Plätze der verschobenen Knoten (Nummer, Mitte x, Mitte y; Raster) an den Dienst:
/// ein Rückgängig-Schritt für alle.
pub fn platz_setzen(fenster: Fensterzustand, b: &Bildlage, plaetze: &[(usize, i64, i64)]) {
    let liste: Vec<(Elementwahl, i32, i32)> = plaetze
        .iter()
        .filter_map(|(n, x, y)| {
            Some((
                b.namen.get(*n)?.als_wahl()?,
                i32::try_from(*x).ok()?,
                i32::try_from(*y).ok()?,
            ))
        })
        .collect();
    if liste.is_empty() {
        return;
    }
    aendern::fuehre(
        fenster,
        ziel(b),
        Befehl::PlatzSetzen(liste),
        t!(
            "Platz gesetzt: steht als @ in der Zeile (Strg+Z nimmt es zurück)",
            "Place set: it is written as @ on the line (Ctrl+Z undoes it)"
        ),
    );
}

/// Um 90° im Uhrzeigersinn drehen (Strg+R): die gewählten Knoten.
#[must_use]
pub fn drehen(fenster: Fensterzustand) -> bool {
    mit_wahl(&fenster, |w| (Befehl::Drehen(w), t!("Gedreht", "Rotated")))
}

/// Spiegeln (links und rechts tauschen): die gewählten Knoten.
#[must_use]
pub fn spiegeln(fenster: Fensterzustand) -> bool {
    mit_wahl(&fenster, |w| {
        (Befehl::Spiegeln(w), t!("Gespiegelt", "Mirrored"))
    })
}

/// Plätze der gewählten Knoten festhalten.
#[must_use]
pub fn festhalten(fenster: Fensterzustand) -> bool {
    mit_wahl(&fenster, |w| {
        (
            Befehl::PlatzFesthalten(Platzauswahl::Elemente(w)),
            t!("Platz festgehalten", "Place pinned"),
        )
    })
}

/// Plätze und Drehungen der gewählten Knoten freigeben.
#[must_use]
pub fn freigeben(fenster: Fensterzustand) -> bool {
    mit_wahl(&fenster, |w| {
        (
            Befehl::PlatzFreigeben(Platzauswahl::Elemente(w)),
            t!("Platz freigegeben", "Place released"),
        )
    })
}

/// Platz und Drehung des Knotens `n` freigeben (Klick auf seine Nadel).
pub fn knoten_freigeben(fenster: Fensterzustand, b: &Bildlage, n: usize) {
    let wahlen = knotenwahlen(b, [n]);
    if wahlen.is_empty() {
        return;
    }
    aendern::fuehre(
        fenster,
        ziel(b),
        Befehl::PlatzFreigeben(Platzauswahl::Elemente(wahlen)),
        t!("Platz freigegeben", "Place released"),
    );
}

/// Alle Knoten der Ebene festhalten.
#[must_use]
pub fn alle_festhalten(fenster: Fensterzustand) -> bool {
    ganze_ebene(
        &fenster,
        Befehl::PlatzFesthalten(Platzauswahl::GanzeEbene),
        t!("Alle Plätze festgehalten", "All places pinned"),
    )
}

/// „Automatisch ausrichten“ (Taste A): mit Auswahl gibt es deren Plätze frei, ohne Auswahl
/// die der ganzen Ebene. `false`, wenn nichts fest ist.
#[must_use]
pub fn ausrichten(fenster: Fensterzustand) -> bool {
    let Some(b) = gezeigt(&fenster) else {
        return false;
    };
    if !fest_vorhanden(&b.0) {
        return false;
    }
    let nummern = gewaehlte(&fenster, &b.0);
    let wahlen = knotenwahlen(&b.0, nummern);
    let auswahl = if wahlen.is_empty() {
        Platzauswahl::GanzeEbene
    } else {
        Platzauswahl::Elemente(wahlen)
    };
    aendern::fuehre(
        fenster,
        ziel(&b.0),
        Befehl::PlatzFreigeben(auswahl),
        t!(
            "Automatisch ausgerichtet (Strg+Z nimmt es zurück)",
            "Aligned automatically (Ctrl+Z undoes it)"
        ),
    );
    true
}

/// Die gewählten Knoten um `(dx, dy)` Rasterschritte schieben (Pfeiltasten). `false` ohne
/// gewählte Knoten.
#[must_use]
pub fn schieben(fenster: Fensterzustand, dx: i32, dy: i32) -> bool {
    let Some(b) = gezeigt(&fenster) else {
        return false;
    };
    let nummern = gewaehlte(&fenster, &b.0);
    if nummern.is_empty() {
        return false;
    }
    let plaetze: Vec<(usize, i64, i64)> = bearbeiten::neue_plaetze(
        &b.0.lage,
        &nummern,
        (
            f64::from(dx) * bearbeiten::RASTER,
            f64::from(dy) * bearbeiten::RASTER,
        ),
    );
    platz_setzen(fenster, &b.0, &plaetze);
    true
}

/// Ob in der Ebene ein Platz oder eine Drehung im Text steht (sonst hat „Automatisch
/// ausrichten“ nichts zu tun).
#[must_use]
pub fn fest_vorhanden(b: &Bildlage) -> bool {
    b.lage.knoten.iter().any(|k| k.platz_fest || k.drehung_fest)
}

/// Ob unter den gewählten Knoten feste und lose sind: `(feste, lose)`.
#[must_use]
pub fn fest_und_lose(b: &Bildlage, auswahl: &Auswahl) -> (bool, bool) {
    let mut r = (false, false);
    for n in b.gewaehlte(auswahl) {
        if let Some(k) = b.lage.knoten.get(n) {
            if k.platz_fest || k.drehung_fest {
                r.0 = true;
            }
            if !k.platz_fest || !k.drehung_fest {
                r.1 = true;
            }
        }
    }
    r
}

fn mit_wahl(
    fenster: &Fensterzustand,
    f: impl FnOnce(Vec<Elementwahl>) -> (Befehl, &'static str),
) -> bool {
    let Some(b) = gezeigt(fenster) else {
        return false;
    };
    let wahlen = knotenwahlen(&b.0, gewaehlte(fenster, &b.0));
    if wahlen.is_empty() {
        return false;
    }
    let (befehl, text) = f(wahlen);
    aendern::fuehre(*fenster, ziel(&b.0), befehl, text);
    true
}

fn ganze_ebene(fenster: &Fensterzustand, befehl: Befehl, text: &'static str) -> bool {
    let Some(b) = gezeigt(fenster) else {
        return false;
    };
    aendern::fuehre(*fenster, ziel(&b.0), befehl, text);
    true
}

/// Wohin Befehle an dieses Bild gehen.
#[must_use]
pub fn ziel(b: &Bildlage) -> Ziel {
    Ziel {
        datei: b.kopf.datei.clone(),
        ebene: b.kopf.ebene.clone(),
    }
}

/// Das gezeigte Bild, wenn es zur offenen Ebene gehört.
pub(super) fn gezeigt(fenster: &Fensterzustand) -> Option<Geteilt<Bildlage>> {
    let stand = fenster.ebene.peek();
    stand.gezeigt.clone().filter(|b| b.0.ort == stand.ort)
}

/// Die gewählten Knoten des Bilds.
fn gewaehlte(fenster: &Fensterzustand, b: &Bildlage) -> Vec<usize> {
    b.gewaehlte(&fenster.auswahl.peek()).into_iter().collect()
}

/// Führt ein Kürzel aus, das dem Ebenenbild gehört. `false`, wenn es hier nichts tut.
#[must_use]
pub fn taste(fenster: Fensterzustand, k: Kuerzel) -> bool {
    match k {
        Kuerzel::Loeschen => loeschen(fenster),
        Kuerzel::NeueGroesse => oeffne(fenster, Dialog::NeueGroesse(Vorbelegt::default())),
        Kuerzel::NeuesTeil => oeffne(fenster, Dialog::NeuesTeil),
        Kuerzel::NeuerBlock => block_aus_wahl(fenster),
        Kuerzel::ZuBaustein => zu_baustein(fenster),
        Kuerzel::Drehen => drehen(fenster),
        Kuerzel::Ausrichten => ausrichten(fenster),
        Kuerzel::Schieben(dx, dy) => schieben(fenster, i32::from(dx), i32::from(dy)),
        Kuerzel::Abbrechen => abbrechen(fenster),
        Kuerzel::DateiWaehlen
        | Kuerzel::Finden
        | Kuerzel::Rueckgaengig
        | Kuerzel::Wiederholen
        | Kuerzel::Werkzeug(_) => false,
    }
}

/// Öffnet ein Formular am Bild.
#[must_use]
pub fn oeffne(fenster: Fensterzustand, d: Dialog) -> bool {
    if gezeigt(&fenster).is_none() {
        return false;
    }
    let mut ebene = fenster.ebene;
    ebene.with_mut(|e| e.dialog = Some(d));
    true
}

/// Esc: Formular oder Vorschau schließen, sonst die Auswahl aufheben.
#[must_use]
pub fn abbrechen(fenster: Fensterzustand) -> bool {
    let Fensterzustand {
        mut ebene,
        mut aendern,
        mut auswahl,
        ..
    } = fenster;
    if ebene.peek().menue.is_some() {
        ebene.with_mut(|e| e.menue = None);
    } else if ebene.peek().dialog.is_some() {
        ebene.with_mut(|e| e.dialog = None);
        crate::tasten::fokus_zurueck();
    } else if aendern.peek().vorschau.is_some() {
        aendern.with_mut(|a| a.vorschau = None);
    } else if !auswahl.peek().ist_leer() {
        auswahl.set(Auswahl::default());
    } else {
        return false;
    }
    true
}

/// Der Befehl, der alles Gewählte entfernt: gewählte Linien werden gelöst (zuerst, damit
/// ein Element danach frei ist), Elemente entfernt. `Err` mit dem Satz, warum nichts geht,
/// wenn nur Linien gewählt sind, die aus einer Formel folgen; `Ok(None)`, wenn nichts
/// gewählt ist.
///
/// # Errors
/// Wenn keine der gewählten Linien sich lösen lässt und nichts anderes gewählt ist.
pub fn loeschbefehl(
    auswahl: &Auswahl,
    bild: &Bildlage,
) -> Result<Option<(Befehl, &'static str)>, &'static str> {
    let (zeilenbefehle, ganze, zeilen) = super::gruppenaktion::zeilen_loeschen(auswahl, bild);
    let mut befehle = Vec::new();
    let mut texte = Vec::new();
    let mut grund = None;
    for g in auswahl.elemente() {
        if let Gewaehlt::Kante(k) = g {
            match super::kante::loesen(k) {
                Ok((b, t)) => {
                    befehle.push(b);
                    texte.push(t);
                }
                Err(e) => grund = grund.or(Some(e)),
            }
        }
    }
    let mut namen: Vec<String> = auswahl
        .elemente()
        .iter()
        .filter(|g| !zeilen.contains(g))
        .filter_map(Gewaehlt::als_wahl)
        .collect();
    for g in ganze.iter().filter_map(Gewaehlt::als_wahl) {
        if !namen.contains(&g) {
            namen.push(g);
        }
    }
    // Einzelne Zeilen zuerst: Danach stehen die übrigen Blöcke noch an ihrem Platz.
    let n = namen.len() + befehle.len() + zeilenbefehle.len();
    befehle.extend(zeilenbefehle);
    if !namen.is_empty() {
        befehle.push(Befehl::Entfernen(namen));
    }
    let text = match (n, texte.as_slice()) {
        (0, _) => return grund.map_or(Ok(None), Err),
        (1, [t]) => t,
        (1, _) => t!(
            "Entfernt (Strg+Z holt es zurück)",
            "Removed (Ctrl+Z brings it back)"
        ),
        _ => t!(
            "Entfernt (Strg+Z holt alles zurück)",
            "Removed (Ctrl+Z brings everything back)"
        ),
    };
    let befehl = if befehle.len() == 1 {
        befehle.remove(0)
    } else {
        Befehl::Mehrere(befehle)
    };
    Ok(Some((befehl, text)))
}

/// Entfernt das Gewählte (mit seinen Lagezeilen) und löst gewählte Linien.
#[must_use]
pub fn loeschen(fenster: Fensterzustand) -> bool {
    let Some(b) = gezeigt(&fenster) else {
        return false;
    };
    let befehl = loeschbefehl(&fenster.auswahl.peek(), &b.0);
    match befehl {
        Ok(Some((befehl, text))) => aendern::fuehre(fenster, ziel(&b.0), befehl, text),
        Ok(None) => return false,
        Err(grund) => {
            let mut a = fenster.aendern;
            a.with_mut(|a| a.melde(grund, false));
        }
    }
    true
}

/// Die gewählten Größen, für „Zu Parametersatz machen“.
#[must_use]
pub fn gewaehlte_groessen(fenster: &Fensterzustand) -> Vec<String> {
    fenster
        .auswahl
        .peek()
        .elemente()
        .iter()
        .filter_map(|g| match g {
            Gewaehlt::Groesse(n) => Some(n.to_string()),
            _ => None,
        })
        .collect()
}

/// Macht die gewählten Größen zu einem Parametersatz: eine Variantentabelle mit ihnen als
/// Spalten und den Werten des gezeigten Punkts als erster Zeile; der Punkt wählt sie dann.
/// Danach zeigt der Reiter Varianten die neue Tabelle.
pub fn zu_parametersatz(fenster: Fensterzustand) {
    let Some(b) = gezeigt(&fenster) else {
        return;
    };
    let groessen = gewaehlte_groessen(&fenster);
    if groessen.is_empty() {
        let mut a = fenster.aendern;
        a.with_mut(|a| {
            a.melde(
                t!(
                    "Erst die Größen wählen, die zusammen einen Satz bilden (Umschalt+Klick wählt dazu).",
                    "First select the quantities that form a set together (Shift+click adds)."
                ),
                false,
            );
        });
        return;
    }
    let punkt = fenster.ebene.peek().punkt.as_ref().map(ToString::to_string);
    // Mit Vorschau: Sie sagt vorher, wie viele Zeilen entstehen und wie viele Punkte wählen.
    aendern::pruefe(
        fenster,
        ziel(&b.0),
        Befehl::Katalog(Katalogaenderung::Parametersatz {
            name: String::new(),
            groessen,
            punkt,
        }),
        t!(
            "Parametersatz angelegt: Der Punkt wählt jetzt seine Zeile (Strg+Z holt es zurück)",
            "Parameter set created: the point now picks its row (Ctrl+Z brings it back)"
        ),
    );
}

/// Macht das Gewählte zu einem Baustein, nach einer Vorschau.
#[must_use]
pub fn zu_baustein(fenster: Fensterzustand) -> bool {
    let Some(b) = gezeigt(&fenster) else {
        return false;
    };
    let elemente: Vec<String> = fenster
        .auswahl
        .peek()
        .elemente()
        .iter()
        .filter(|g| !matches!(g, Gewaehlt::Baustein(_) | Gewaehlt::Werkzeug(_)))
        .filter_map(Gewaehlt::als_wahl)
        .collect();
    if elemente.is_empty() {
        let mut a = fenster.aendern;
        a.with_mut(|a| {
            a.melde(
                t!(
                    "Erst wählen, was zum Baustein werden soll (Umschalt+Ziehen wählt mit einem Rahmen).",
                    "First select what should become a component (Shift+drag selects with a frame)."
                ),
                false,
            );
        });
        return true;
    }
    aendern::pruefe(
        fenster,
        ziel(&b.0),
        Befehl::Zusammenfassen {
            elemente,
            baustein: String::new(),
            teil: String::new(),
        },
        t!(
            "Zu Baustein gemacht: an Stelle der Auswahl steht ein Teil; Doppelklick öffnet seinen Baustein (Strg+Z holt alles zurück)",
            "Made into a component: a part stands in place of the selection; double-click opens its component (Ctrl+Z brings everything back)"
        ),
    );
    true
}

/// Löst ein Teil auf, nach einer Vorschau: sein Inhalt kommt auf die Ebene.
pub fn aufloesen(fenster: Fensterzustand, teil: String) {
    if let Some(b) = gezeigt(&fenster) {
        aendern::pruefe(
            fenster,
            ziel(&b.0),
            Befehl::Aufloesen { teil },
            t!(
                "Aufgelöst (Strg+Z holt das Teil zurück)",
                "Dissolved (Ctrl+Z brings the part back)"
            ),
        );
    }
}

/// „+ Block“ (B): legt sofort einen Block an und wählt ihn; Name, Formel, Art und alles
/// Weitere kommen in den Eigenschaften. Ohne gewählte Größen ist er leer, der Name steht
/// markiert im Fokus. Mit gewählten Größen hängt er an ihnen (eine Abhängigkeit); sind
/// Verläufe darunter, öffnet er gleich seine Formel, denn zwischen Verläufen gibt es keine
/// Abhängigkeit ohne Formel.
#[must_use]
pub fn block_aus_wahl(fenster: Fensterzustand) -> bool {
    let Some(b) = gezeigt(&fenster) else {
        return false;
    };
    let lage = &b.0.lage;
    let groessen: Vec<&protokoll::GroesseInfo> = gewaehlte(&fenster, &b.0)
        .into_iter()
        .filter_map(|n| {
            let k = lage.knoten.get(n)?;
            match &k.element {
                Ebenenelement::Groesse(g) => Some(g),
                _ => None,
            }
        })
        .collect();
    let namen: Vec<String> = groessen.iter().map(|g| g.name.to_string()).collect();
    if groessen
        .iter()
        .any(|g| g.lauf != protokoll::Laufrolle::Keine)
    {
        block_mit_formel(fenster, &namen);
        return true;
    }
    crate::bauen::block::name_fokus_setzen();
    let text = if namen.is_empty() {
        t!(
            "Block angelegt: rechts Name und Formel eintragen; Größen per Linie anhängen (Strg+Z nimmt ihn zurück)",
            "Block created: enter name and formula on the right; attach quantities by a line (Ctrl+Z takes it back)"
        )
    } else {
        t!(
            "Block angelegt: eine Abhängigkeit. Rechts benennen, heben oder eine Formel schreiben.",
            "Block created: a dependency. On the right, name it, raise it or write a formula."
        )
    };
    aendern::fuehre(
        fenster,
        ziel(&b.0),
        Befehl::BlockAnlegen {
            name: String::new(),
            groessen: namen,
        },
        text,
    );
    true
}

/// Ein Block zwischen Verläufen (gewählt oder per Linie verbunden): legt einen leeren Block an
/// und öffnet rechts seine Formel mit Fokus, vorbelegt aus den Größen (zwei: `a = der(b)`).
pub fn block_mit_formel(fenster: Fensterzustand, groessen: &[String]) {
    let Some(b) = gezeigt(&fenster) else {
        return;
    };
    let vorlage = match groessen {
        [a, b] => format!("{a} = der({b})"),
        [a, ..] => format!("{a} = "),
        [] => String::new(),
    };
    crate::bauen::block::formel_fokus_setzen(vorlage);
    aendern::fuehre(
        fenster,
        ziel(&b.0),
        Befehl::BlockAnlegen {
            name: String::new(),
            groessen: Vec::new(),
        },
        t!(
            "Block angelegt: zwischen Verläufen rechts die Formel eintragen (Strg+Z nimmt ihn zurück)",
            "Block created: between fields, enter the formula on the right (Ctrl+Z takes it back)"
        ),
    );
}

/// Legt eine Größe an; `dann` folgt im selben Schritt. Das Formular schließt erst nach dem
/// Speichern.
pub fn groesse_anlegen(fenster: Fensterzustand, angaben: Groessenangaben, dann: Vec<Befehl>) {
    let Some(b) = gezeigt(&fenster) else {
        return;
    };
    let anlegen = Befehl::GroesseAnlegen { angaben };
    // Das Formular bleibt offen, bis der Befehl gespeichert ist: bei einer Ablehnung steht
    // die Meldung im Formular und die Eingabe bleibt erhalten.
    aendern::fuehre_dann(
        fenster,
        ziel(&b.0),
        if dann.is_empty() {
            anlegen
        } else {
            Befehl::Mehrere(std::iter::once(anlegen).chain(dann).collect())
        },
        t!("Größe angelegt", "Quantity created"),
        move || {
            let mut ebene = fenster.ebene;
            ebene.with_mut(|e| {
                if matches!(e.dialog, Some(Dialog::NeueGroesse(_))) {
                    e.dialog = None;
                }
            });
            crate::tasten::fokus_zurueck();
        },
    );
}

/// Setzt ein Teil des Bausteins `wahl` ein. Die Werte eines Beispielpunkts des Bausteins
/// kommen nicht ungefragt in die Punkte des Modells (Quentin 2026-12-15).
pub fn teil_anlegen(
    fenster: Fensterzustand,
    wahl: &Bausteinwahl,
    gleichnamige: bool,
    platz: Option<(i32, i32)>,
) {
    if wahl.ist_anschlussart() {
        anschluss_anlegen(fenster, wahl.name.als_str(), wahl.aus.clone(), "");
        return;
    }
    let Some(b) = gezeigt(&fenster) else {
        return;
    };
    let mut ebene = fenster.ebene;
    ebene.with_mut(|e| e.dialog = None);
    crate::tasten::fokus_zurueck();
    aendern::fuehre(
        fenster,
        ziel(&b.0),
        Befehl::TeilAnlegen {
            baustein: wahl.name.to_string(),
            name: String::new(),
            gleichnamige,
            datei: wahl.aus.clone(),
            beispiel_in: None,
            platz,
        },
        t!(
            "Teil eingesetzt: Plätze am Rand mit Größen verbinden; Doppelklick öffnet es",
            "Part inserted: connect the places at its edge to quantities; double-click opens it"
        ),
    );
}

/// Einen Anschluss der Art `art` (aus `datei`, `None`: die Datei der Ebene) in den Baustein
/// der Ebene setzen; `name` leer: der Dienst wählt `a`, `b`, …
pub fn anschluss_anlegen(
    fenster: Fensterzustand,
    art: &str,
    datei: Option<protokoll::DateiPfad>,
    name: &str,
) {
    let Some(b) = gezeigt(&fenster) else {
        return;
    };
    let mut ebene = fenster.ebene;
    ebene.with_mut(|e| e.dialog = None);
    crate::tasten::fokus_zurueck();
    aendern::fuehre(
        fenster,
        ziel(&b.0),
        Befehl::AnschlussAnlegen {
            art: art.to_owned(),
            name: name.trim().to_owned(),
            datei,
        },
        t!("Anschluss eingesetzt", "Connector inserted"),
    );
}

/// Neuer Katalog aus den gewählten Größen (ohne gewählte: eine Auswahl).
pub fn katalog_anlegen(fenster: Fensterzustand) {
    let Some(b) = gezeigt(&fenster) else {
        return;
    };
    let spalten: Vec<String> = fenster
        .auswahl
        .peek()
        .elemente()
        .iter()
        .filter_map(|g| match g {
            Gewaehlt::Groesse(n) => Some(n.to_string()),
            _ => None,
        })
        .collect();
    let text = if spalten.is_empty() {
        t!(
            "Variantentabelle angelegt: im Reiter Varianten bearbeiten (Strg+Z holt es zurück)",
            "Variant table created: edit it in the Variants tab (Ctrl+Z brings it back)"
        )
    } else {
        t!(
            "Variantentabelle angelegt: im Reiter Varianten die Zeilen eintragen (Strg+Z holt es zurück)",
            "Variant table created: enter the rows in the Variants tab (Ctrl+Z brings it back)"
        )
    };
    aendern::fuehre(
        fenster,
        ziel(&b.0),
        Befehl::Katalog(Katalogaenderung::Neu {
            name: String::new(),
            spalten,
        }),
        text,
    );
}

/// Neue Skizze am Ende der Datei.
pub fn skizze_anlegen(fenster: Fensterzustand) {
    let Some(b) = gezeigt(&fenster) else {
        return;
    };
    aendern::fuehre(
        fenster,
        ziel(&b.0),
        Befehl::WerkzeugAnlegen {
            art: Werkzeugart::Skizze,
            name: t!("Skizze", "Sketch").to_owned(),
        },
        t!("Skizze angelegt", "Sketch created"),
    );
}
