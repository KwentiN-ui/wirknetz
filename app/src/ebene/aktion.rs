//! Was Knöpfe und Tasten am gezeigten Ebenenbild tun: anlegen, löschen, zusammenfassen,
//! auflösen, neu anordnen. Jede Aktion wird ein Befehl über [`crate::aendern`]; das Bild,
//! auf dem sie wirkt, steht in [`super::Ebenenstand::gezeigt`].

use dioxus::prelude::*;
use protokoll::{
    Bausteinwahl, Befehl, Ebenenelement, Groessenangaben, Katalogaenderung, Laufrolle, Werkzeugart,
};

use super::Bildlage;
use super::bearbeiten::{freier_platz, mit_festhalten, ort};
use super::geometrie::{mitte, punkt};
use super::zeichnung::Geteilt;
use crate::aendern::{self, Ziel};
use crate::auswahl::{Auswahl, Gewaehlt};
use crate::fenster::Fensterzustand;
use crate::tasten::Kuerzel;
use crate::zeiger::{Lagepunkt, Schirmpunkt};

/// Ein offenes Formular am Bild.
#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    /// Neue Größe: Name, Einheit, Beschreibung, Art; vorbelegt aus einem Vorschlag.
    NeueGroesse(Vorbelegt),
    /// Ein Teil eines Bausteins einsetzen: Liste der Bausteine.
    NeuesTeil,
    /// Ein Block zwischen Verläufen braucht eine Formel.
    Formel {
        /// Die Größen, zwischen denen er steht.
        groessen: Vec<String>,
        /// Sein Ort.
        ort: (i32, i32),
    },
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

/// Wohin Befehle an dieses Bild gehen.
#[must_use]
pub fn ziel(b: &Bildlage) -> Ziel {
    Ziel {
        datei: b.kopf.datei.clone(),
        ebene: b.kopf.ebene.clone(),
    }
}

/// Das gezeigte Bild, wenn es zur offenen Ebene gehört.
fn gezeigt(fenster: &Fensterzustand) -> Option<Geteilt<Bildlage>> {
    let stand = fenster.ebene.peek();
    stand.gezeigt.clone().filter(|b| b.0.ort == stand.ort)
}

/// Die Mitte des Blickfelds in der Lage.
fn blickmitte(fenster: &Fensterzustand) -> Lagepunkt {
    let (w, h) = fenster.ebene.peek().flaeche;
    fenster.kamera.peek().zur_lage(Schirmpunkt {
        x: w / 2.0,
        y: h / 2.0,
    })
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
    if ebene.peek().dialog.is_some() {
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

/// Entfernt das Gewählte (mit seinen Lagezeilen).
#[must_use]
pub fn loeschen(fenster: Fensterzustand) -> bool {
    let Some(b) = gezeigt(&fenster) else {
        return false;
    };
    let namen: Vec<String> = fenster
        .auswahl
        .peek()
        .elemente()
        .iter()
        .filter_map(Gewaehlt::als_wahl)
        .collect();
    if namen.is_empty() {
        return false;
    }
    let text = if namen.len() == 1 {
        t!(
            "Entfernt (Strg+Z holt es zurück)",
            "Removed (Ctrl+Z brings it back)"
        )
    } else {
        t!(
            "Entfernt (Strg+Z holt alles zurück)",
            "Removed (Ctrl+Z brings everything back)"
        )
    };
    aendern::fuehre(fenster, ziel(&b.0), Befehl::Entfernen(namen), text);
    true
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

/// Ein Block aus den gewählten Größen; zwischen Verläufen fragt ein Formular die Formel.
#[must_use]
pub fn block_aus_wahl(fenster: Fensterzustand) -> bool {
    let Some(b) = gezeigt(&fenster) else {
        return false;
    };
    let lage = &b.0.lage;
    let groessen: Vec<(&protokoll::GroesseInfo, Lagepunkt)> = gewaehlte(&fenster, &b.0)
        .into_iter()
        .filter_map(|n| {
            let k = lage.knoten.get(n)?;
            match &k.element {
                Ebenenelement::Groesse(g) => Some((g, mitte(&k.kasten))),
                _ => None,
            }
        })
        .collect();
    if groessen.is_empty() {
        let mut a = fenster.aendern;
        a.with_mut(|a| {
            a.melde(
                t!(
                    "Für einen Block erst Größen wählen (Umschalt+Klick nimmt weitere dazu), oder eine Linie vom Anfasser einer Größe zu einer anderen ziehen.",
                    "For a block, first select quantities (Shift+click adds more), or drag a line from one quantity's handle to another."
                ),
                false,
            );
        });
        return true;
    }
    let n = f64::from(u32::try_from(groessen.len()).unwrap_or(u32::MAX));
    let (sx, sy) = groessen
        .iter()
        .fold((0.0, 0.0), |(x, y), (_, p)| (x + p.x, y + p.y));
    let m = freier_platz(lage, punkt(sx / n, sy / n), (80.0, 26.0), None);
    let o = ort(lage, m);
    let namen: Vec<String> = groessen.iter().map(|(g, _)| g.name.to_string()).collect();
    if groessen
        .iter()
        .any(|(g, _)| g.lauf != protokoll::Laufrolle::Keine)
    {
        return oeffne(
            fenster,
            Dialog::Formel {
                groessen: namen,
                ort: o,
            },
        );
    }
    aendern::fuehre(
        fenster,
        ziel(&b.0),
        mit_festhalten(
            lage,
            Befehl::BlockAnlegen {
                name: String::new(),
                groessen: namen,
                ort: Some(o),
            },
        ),
        t!(
            "Block angelegt: eine Abhängigkeit. Rechts lässt er sich benennen und heben.",
            "Block created: a dependency. On the right it can be named and raised."
        ),
    );
    true
}

/// Ein freier Ort nahe der Mitte des Blickfelds, für etwas Neues.
fn neuer_ort(fenster: &Fensterzustand, b: &Bildlage) -> (i32, i32) {
    let m = freier_platz(&b.lage, blickmitte(fenster), (70.0, 22.0), None);
    ort(&b.lage, m)
}

/// Legt eine Größe in der Mitte des Blickfelds an; `dann` folgt im selben Schritt.
pub fn groesse_anlegen(fenster: Fensterzustand, angaben: Groessenangaben, dann: Vec<Befehl>) {
    let Some(b) = gezeigt(&fenster) else {
        return;
    };
    let o = neuer_ort(&fenster, &b.0);
    let mut ebene = fenster.ebene;
    ebene.with_mut(|e| e.dialog = None);
    crate::tasten::fokus_zurueck();
    aendern::fuehre(
        fenster,
        ziel(&b.0),
        mit_festhalten(&b.0.lage, {
            let anlegen = Befehl::GroesseAnlegen {
                angaben,
                ort: Some(o),
            };
            if dann.is_empty() {
                anlegen
            } else {
                Befehl::Mehrere(std::iter::once(anlegen).chain(dann).collect())
            }
        }),
        t!("Größe angelegt", "Quantity created"),
    );
}

/// Setzt ein Teil des Bausteins `wahl` in der Mitte des Blickfelds ein.
pub fn teil_anlegen(fenster: Fensterzustand, wahl: &Bausteinwahl, gleichnamige: bool) {
    let Some(b) = gezeigt(&fenster) else {
        return;
    };
    let o = neuer_ort(&fenster, &b.0);
    let mut ebene = fenster.ebene;
    ebene.with_mut(|e| e.dialog = None);
    crate::tasten::fokus_zurueck();
    aendern::fuehre(
        fenster,
        ziel(&b.0),
        mit_festhalten(
            &b.0.lage,
            Befehl::TeilAnlegen {
                baustein: wahl.name.to_string(),
                name: String::new(),
                gleichnamige,
                datei: wahl.aus.clone(),
                ort: Some(o),
            },
        ),
        t!(
            "Teil eingesetzt: Plätze am Rand mit Größen verbinden; Doppelklick öffnet es",
            "Part inserted: connect the places at its edge to quantities; double-click opens it"
        ),
    );
}

/// Legt einen Block mit der Formel `formel` an `ort` an.
pub fn formelblock(fenster: Fensterzustand, formel: String, o: (i32, i32)) {
    let Some(b) = gezeigt(&fenster) else {
        return;
    };
    let mut ebene = fenster.ebene;
    ebene.with_mut(|e| e.dialog = None);
    crate::tasten::fokus_zurueck();
    aendern::fuehre(
        fenster,
        ziel(&b.0),
        mit_festhalten(
            &b.0.lage,
            Befehl::FormelblockAnlegen {
                name: String::new(),
                formel,
                ort: Some(o),
            },
        ),
        t!("Block mit Formel angelegt", "Block with formula created"),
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
            "Auswahl angelegt: rechts Name und Zeilen eintragen (Strg+Z holt es zurück)",
            "Choice created: enter name and rows on the right (Ctrl+Z brings it back)"
        )
    } else {
        t!(
            "Katalog angelegt: rechts die Zeilen eintragen (Strg+Z holt es zurück)",
            "Catalog created: enter the rows on the right (Ctrl+Z brings it back)"
        )
    };
    aendern::fuehre(
        fenster,
        ziel(&b.0),
        mit_festhalten(
            &b.0.lage,
            Befehl::Katalog(Katalogaenderung::Neu {
                name: String::new(),
                spalten,
            }),
        ),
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

/// Die Lage im Text verwerfen: `dienst` ordnet wieder selbst an.
pub fn neu_anordnen(fenster: Fensterzustand) {
    if let Some(b) = gezeigt(&fenster) {
        aendern::fuehre(
            fenster,
            ziel(&b.0),
            Befehl::NeuAnordnen,
            t!(
                "Neu angeordnet (Strg+Z holt die Lage zurück)",
                "Rearranged (Ctrl+Z brings the layout back)"
            ),
        );
    }
}

/// Aufräumen: Überschneidungen lösen und ferne Blöcke zu ihren Größen holen.
pub fn aufraeumen(fenster: Fensterzustand) {
    let Some(b) = gezeigt(&fenster) else {
        return;
    };
    let v = super::aufraeumen::versaetze(&b.0.lage, &b.0.nachbarn);
    if v.is_empty() {
        let mut aendern = fenster.aendern;
        aendern.with_mut(|a| {
            a.melde(
                t!(
                    "Nichts zu tun: nichts überdeckt sich, jeder Block liegt bei seinen Größen.",
                    "Nothing to do: nothing overlaps, every block lies near its quantities."
                ),
                false,
            );
        });
        return;
    }
    let n = v.len();
    aendern::fuehre(
        fenster,
        ziel(&b.0),
        Befehl::Lage(super::bearbeiten::orte_versetzt(&b.0.lage, &v)),
        t!(
            format!("Aufgeräumt: {n} Knoten gerückt (Strg+Z holt die Lage zurück)"),
            format!("Tidied up: {n} nodes moved (Ctrl+Z brings the layout back)")
        ),
    );
}
