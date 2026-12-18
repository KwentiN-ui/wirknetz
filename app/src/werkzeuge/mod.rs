//! Werkzeuge: Blöcke, deren Inhalt nicht als Formel, sondern in einem eigenen Werkzeug
//! bearbeitet wird (die Skizze `sketch` ist das erste; Konzept `konzept_dgl.md`, 4.5).
//!
//! **Anmeldung an EINER Stelle.** Jede [`Werkzeugart`] hat genau einen [`Eintrag`]
//! ([`eintrag`]): Name, Symbol, Bauteile für Arbeitsfläche und Leiste. Was ein Werkzeug im
//! Fenster behält (Kamera, Zeichenmodus …), ist ein Zweig von [`Sicht`]. Beide `match`
//! sind vollständig: Ein neues Werkzeug ist ein neuer Zweig in `protokoll::Werkzeugart`,
//! und der Compiler zeigt jede Stelle hier (und in `dienst`), die es noch braucht.
//!
//! **Rahmen.** Für alle Werkzeuge gemeinsam: Kopf mit Art, Name, Einheit, Beschreibung,
//! Bestimmtheit und Wertquelle, links die Werkzeuge der Datei, rechts Ergebnisse und
//! gebundene Größen, unten die Meldungen an Zeilen. Geladen wird in der Mitte über
//! `arbeit::use_rechnung_in` (höchstens eine Rechnung und eine wartende); das Ergebnis liegt
//! im [`Werkzeugzustand`] des Fensters und überlebt den Wechsel der Sprache.
//!
//! `fenster.rs` ruft nur [`felder`], wenn ein Werkzeug offen ist; Baum und Ebenenbild
//! öffnen eines mit [`oeffne`].

pub mod abgreifen;
pub mod achsen;
pub mod binden;
pub mod skizze;

use std::sync::Arc;

use dioxus::prelude::*;
use protokoll::{
    Befehl, DateiPfad, Ebenenwahl, Meldungsart, Ordnerstand, WerkzeugAnfrage, Werkzeugart,
    Werkzeugbefehl, Werkzeugstand, Wertquelle, ZiehAnfrage, ZiehAntwort,
};

use crate::arbeit::{Abfrage, Rechnung, use_rechnung_in_frisch};
use crate::feld::Eingabefeld;
use crate::fenster::{Felderinhalt, Fensterzustand};
use crate::format::mit_einheit;
use crate::projekt::OrdnerZeiger;

/// Ein Werkzeug in der Anmeldung.
#[derive(Clone, Copy)]
pub struct Eintrag {
    /// Welches Werkzeug (sein Wort im Text: [`Werkzeugart::wort`]).
    pub art: Werkzeugart,
    /// Sein Name („Skizze“).
    pub name: fn() -> &'static str,
    /// Sein Symbol (ein Zeichen) für Baum, Liste und Kopf.
    pub symbol: &'static str,
    /// Seine Arbeitsfläche (Bauteil, liest den [`Werkzeugzustand`] aus dem Kontext).
    pub flaeche: fn() -> Element,
    /// Seine Werkzeugleiste unter dem Kopf.
    pub leiste: fn() -> Element,
    /// Seine Tasten: welche Taste (ohne Strg) was auslöst.
    pub taste: fn(&Key, bool) -> Option<Taste>,
}

/// Eine Taste eines Werkzeugs, je Werkzeug (für die Tabelle in `tasten.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taste {
    /// Eine Taste der Skizze.
    Skizze(skizze::Taste),
}

/// Die Taste `taste` im offenen Werkzeug der Art `art` (ohne Strg; `umschalt` gedrückt).
#[must_use]
pub fn taste_fuer(art: Werkzeugart, taste: &Key, umschalt: bool) -> Option<Taste> {
    (eintrag(art).taste)(taste, umschalt)
}

/// Führt eine Taste des offenen Werkzeugs aus; `true`, wenn sie etwas getan hat.
#[must_use]
pub fn taste(fenster: Fensterzustand, t: Taste) -> bool {
    match t {
        Taste::Skizze(t) => skizze::taste(fenster, t),
    }
}

/// Der Eintrag eines Werkzeugs. Vollständig: Ein neues Werkzeug ist hier ein neuer Zweig.
#[must_use]
pub const fn eintrag(art: Werkzeugart) -> Eintrag {
    match art {
        Werkzeugart::Skizze => skizze::EINTRAG,
    }
}

/// Was ein offenes Werkzeug je Art im Fenster behält (über den Wechsel der Sprache).
#[derive(Debug, Clone, PartialEq)]
pub enum Sicht {
    /// Die Skizze.
    Skizze(skizze::Skizzensicht),
}

impl Sicht {
    /// Frisch für ein Werkzeug dieser Art.
    #[must_use]
    pub fn neu(art: Werkzeugart) -> Self {
        match art {
            Werkzeugart::Skizze => Self::Skizze(skizze::Skizzensicht::default()),
        }
    }

    /// Welches Werkzeug.
    #[must_use]
    pub const fn art(&self) -> Werkzeugart {
        match self {
            Self::Skizze(_) => Werkzeugart::Skizze,
        }
    }
}

/// Ein offenes Werkzeug.
#[derive(Debug, Clone, PartialEq)]
pub struct OffenesWerkzeug {
    /// Die Datei, zu der es gehört.
    pub datei: DateiPfad,
    /// Sein Name.
    pub name: String,
    /// Woher die Werte gebundener Größen kommen.
    pub werte: Wertquelle,
    /// Was es im Fenster behält.
    pub sicht: Sicht,
    /// Ein Wert, der gerade gesetzt oder gebunden wird (der Dialog ist offen).
    pub binden: Option<binden::Bindewunsch>,
    /// Ob das Formular „Verlauf abgreifen“ offen ist (nur Skizzen).
    pub abgreifen: bool,
    /// Eine Umbenennung, die noch läuft: der alte Name und der Zähler der Ablehnungen davor
    /// (wird sie abgelehnt, gilt der alte Name wieder).
    pub umbenannt: Option<(String, u64)>,
}

/// Das geladene Werkzeug.
#[derive(Debug, Clone)]
pub enum Ladung {
    /// Die Datei hat kein solches Werkzeug oder keinen fehlerfreien Stand.
    Fehlt,
    /// `dienst` meldet einen Fehler.
    Fehler(String),
    /// Der Stand.
    Da(Arc<Werkzeugstand>),
}

/// Der Zustand der Werkzeuge im Fenster (Feld `werkzeug` des [`Fensterzustand`]).
#[derive(Clone, Copy)]
pub struct Werkzeugzustand {
    /// Das offene Werkzeug; `None`: keins (Bauen zeigt die Ebene).
    pub offen: Signal<Option<OffenesWerkzeug>>,
    /// Der zuletzt geladene Stand (die Mitte lädt).
    pub stand: Rechnung<Option<Ladung>>,
    /// Wohin gerade gezogen wird (`None`: es wird nicht gezogen). Die Mitte löst live.
    pub zug: Signal<Option<ZiehAnfrage>>,
    /// Die Antworten auf das Ziehen (höchstens eine Rechnung und eine wartende).
    pub zugantwort: Rechnung<Option<ZiehAntwort>>,
    /// Die gezogene Lage, bis der neue Stand geladen ist.
    pub live: Signal<Option<ZiehAntwort>>,
}

impl Werkzeugzustand {
    /// Leer, für ein neues Fenster. Kein Hook: Die Signale gehören dem Aufrufer.
    #[must_use]
    pub fn neu() -> Self {
        Self {
            offen: Signal::new(None),
            stand: Rechnung::neu(),
            zug: Signal::new(None),
            zugantwort: Rechnung::neu(),
            live: Signal::new(None),
        }
    }

    /// Ob ein Werkzeug offen ist.
    #[must_use]
    pub fn ist_offen(self) -> bool {
        self.offen.read().is_some()
    }

    /// Die Art des offenen Werkzeugs, ohne die Ansicht daran zu binden (für Tasten).
    #[must_use]
    pub fn offene_art(self) -> Option<Werkzeugart> {
        self.offen.peek().as_ref().map(|o| o.sicht.art())
    }

    /// Die Wertquelle des offenen Werkzeugs.
    #[must_use]
    pub fn werte(self) -> Wertquelle {
        self.offen
            .peek()
            .as_ref()
            .map(|o| o.werte.clone())
            .unwrap_or_default()
    }

    /// Der geladene Stand des offenen Werkzeugs; `None`, solange er lädt oder ein anderes
    /// Werkzeug geladen ist.
    #[must_use]
    pub fn geladen(self) -> Option<Arc<Werkzeugstand>> {
        let offen = self.offen.read();
        let o = offen.as_ref()?;
        // Während einer Umbenennung gilt der Stand unter dem alten Namen weiter.
        let passt = |n: &String| *n == o.name || o.umbenannt.as_ref().is_some_and(|(a, _)| a == n);
        match &*self.stand.ergebnis.read() {
            Abfrage::Da(Some(Ladung::Da(s))) if passt(&s.kopf.name) => Some(Arc::clone(s)),
            _ => None,
        }
    }

    /// Ändert die Sicht des offenen Werkzeugs (nichts, wenn keins offen ist).
    pub fn sicht_aendern(self, f: impl FnOnce(&mut Sicht)) {
        let mut offen = self.offen;
        offen.with_mut(|o| {
            if let Some(o) = o {
                f(&mut o.sicht);
            }
        });
    }
}

/// Öffnet das Werkzeug `name` der offenen Datei (aus Baum und Ebenenbild).
pub fn oeffne(fenster: Fensterzustand, art: Werkzeugart, name: String) {
    let Some(datei) = fenster.projekt.read().offen().and_then(|o| o.datei.clone()) else {
        return;
    };
    let mut offen = fenster.werkzeug.offen;
    let schon = offen
        .peek()
        .as_ref()
        .is_some_and(|o| o.datei == datei && o.name == name);
    if !schon {
        offen.set(Some(OffenesWerkzeug {
            datei,
            name,
            werte: Wertquelle::Zeichnung,
            sicht: Sicht::neu(art),
            binden: None,
            abgreifen: false,
            umbenannt: None,
        }));
    }
}

/// Schickt einen Befehl an das offene Werkzeug (rückgängig wie jeder Befehl).
pub fn sende(fenster: Fensterzustand, befehl: Werkzeugbefehl, erledigt: &str) {
    let Some(o) = fenster.werkzeug.offen.peek().clone() else {
        return;
    };
    crate::aendern::fuehre(
        fenster,
        crate::aendern::Ziel {
            datei: o.datei,
            ebene: Ebenenwahl::Oberste,
        },
        Befehl::Werkzeug {
            werkzeug: o.name,
            befehl,
        },
        erledigt,
    );
}

/// Benennt das offene Werkzeug um, mit allen Verweisen; die Ansicht folgt dem neuen Namen
/// gleich und kehrt zum alten zurück, wenn `dienst` ablehnt.
pub fn benenne(fenster: Fensterzustand, neu: &str) {
    let neu = neu.trim().to_owned();
    let Some(o) = fenster.werkzeug.offen.peek().clone() else {
        return;
    };
    if neu.is_empty() || neu == o.name || o.umbenannt.is_some() {
        return;
    }
    if !binden::ist_name(&neu) {
        melde(
            fenster,
            t!(
                "Ein Name beginnt mit einem Buchstaben und hat nur Buchstaben, Ziffern und _.",
                "A name starts with a letter and has only letters, digits and _."
            ),
            true,
        );
        return;
    }
    let vorher = fenster.aendern.peek().abgelehnt;
    crate::aendern::fuehre(
        fenster,
        crate::aendern::Ziel {
            datei: o.datei,
            ebene: Ebenenwahl::Oberste,
        },
        Befehl::Umbenennen {
            element: format!("werkzeug:{}", o.name),
            neu: neu.clone(),
        },
        t!(
            "Umbenannt, auch überall, wo der Name vorkommt",
            "Renamed, also everywhere the name occurs"
        ),
    );
    let mut offen = fenster.werkzeug.offen;
    offen.with_mut(|w| {
        if let Some(w) = w {
            w.umbenannt = Some((std::mem::replace(&mut w.name, neu), vorher));
        }
    });
}

/// Schließt eine laufende Umbenennung ab: zurück zum alten Namen nach einer Ablehnung,
/// sonst gilt der neue, sobald kein Befehl mehr läuft.
fn umbenennung_pruefen(fenster: &Fensterzustand) {
    let (abgelehnt, laeuft) = {
        let a = fenster.aendern.read();
        (a.abgelehnt, a.laeuft)
    };
    let mut offen = fenster.werkzeug.offen;
    let Some((alt, vorher)) = offen.peek().as_ref().and_then(|o| o.umbenannt.clone()) else {
        return;
    };
    if abgelehnt != vorher {
        offen.with_mut(|w| {
            if let Some(w) = w {
                w.name = alt;
                w.umbenannt = None;
            }
        });
    } else if !laeuft {
        offen.with_mut(|w| {
            if let Some(w) = w {
                w.umbenannt = None;
            }
        });
    }
}

/// Sagt etwas zum Werkzeug (etwa, was für eine Bedingung zu wählen ist).
pub fn melde(fenster: Fensterzustand, text: impl Into<String>, fehler: bool) {
    let mut aendern = fenster.aendern;
    aendern.with_mut(|a| a.melde(text, fehler));
}

/// Schließt das offene Werkzeug: Bauen zeigt wieder die Ebene.
pub fn schliesse(fenster: Fensterzustand) {
    let mut offen = fenster.werkzeug.offen;
    offen.set(None);
}

/// Die Felder der Werkbank, solange ein Werkzeug offen ist. Ohne Hooks.
#[must_use]
pub fn felder() -> Felderinhalt {
    Felderinhalt {
        titel_links: t!("Werkzeuge", "Tools").to_owned(),
        links: rsx! { Werkzeugliste {} },
        mitte: rsx! { Werkzeugansicht {} },
        titel_rechts: t!("Ergebnisse", "Results").to_owned(),
        rechts: rsx! { Seitenfeld {} },
        titel_unten: t!("Meldungen", "Messages").to_owned(),
        unten: rsx! { Meldungen {} },
    }
}

/// Schlüssel zum Laden: Ordner, Anfrage, Stand des Ordners.
pub type Schluessel = (OrdnerZeiger, WerkzeugAnfrage, Ordnerstand);

/// Lädt ein Werkzeug (Arbeitsfaden; öffentlich für die Vertragstests).
#[must_use]
pub fn lade((ordner, anfrage, _): Schluessel) -> Ladung {
    match ordner.0.bestand().werkzeug(&anfrage) {
        Ok(Some(s)) => Ladung::Da(Arc::new(s)),
        Ok(None) => Ladung::Fehlt,
        Err(f) => Ladung::Fehler(f.to_string()),
    }
}

/// Schlüssel der Werkzeugliste: Ordner, Datei, Stand.
type Listenschluessel = (OrdnerZeiger, DateiPfad, Ordnerstand);

/// Die Werkzeuge einer Datei (Arbeitsfaden).
fn werkzeuge_von((ordner, datei, _): Listenschluessel) -> Result<Dateiinhalt, String> {
    ordner
        .0
        .bestand()
        .uebersicht(&protokoll::UebersichtAnfrage { datei, unter: None })
        .map(|u| Dateiinhalt {
            werkzeuge: u.werkzeuge,
            laufgroessen: u
                .groessen
                .iter()
                .filter(|g| matches!(g.lauf, protokoll::Laufrolle::Laufgroesse { .. }))
                .map(|g| g.name.to_string())
                .collect(),
            groessen: u
                .groessen
                .into_iter()
                .map(|g| g.name.to_string())
                .filter(|n| !n.contains('.'))
                .collect(),
        })
        .map_err(|f| f.to_string())
}

/// Was der Rahmen von der Datei braucht: ihre Werkzeuge und die Namen ihrer Größen (für
/// „neue Größe anlegen und binden“).
#[derive(Debug, Clone, PartialEq)]
struct Dateiinhalt {
    werkzeuge: Vec<protokoll::WerkzeugEintrag>,
    groessen: Vec<String>,
    /// Die Laufgrößen mit Spanne (Ziele für „Verlauf abgreifen“).
    laufgroessen: Vec<String>,
}

/// Der Inhalt der offenen Datei oder warum er fehlt; `None` ohne offene Datei.
type Listenstand = Option<Result<Dateiinhalt, String>>;

/// Die Werkzeuge der offenen Datei.
fn use_werkzeuge() -> Signal<Abfrage<Listenstand>> {
    let fenster = use_context::<Fensterzustand>();
    crate::arbeit::use_abfrage(
        move || {
            let projekt = fenster.projekt.read();
            let o = projekt.offen()?;
            Some((
                OrdnerZeiger(Arc::clone(&o.projekt.ordner)),
                o.datei.clone()?,
                (fenster.stand)(),
            ))
        },
        |k| k.map(werkzeuge_von),
    )
}

/// Die Mitte: Kopf, Leiste und Arbeitsfläche des offenen Werkzeugs. Lädt den Stand.
#[component]
fn Werkzeugansicht() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let z = fenster.werkzeug;
    let inhalt = use_werkzeuge();
    use_effect(move || umbenennung_pruefen(&fenster));
    use_rechnung_in_frisch(
        move || {
            let projekt = fenster.projekt.read();
            let o = projekt.offen()?;
            let w = z.offen.read();
            let w = w.as_ref()?;
            Some((
                OrdnerZeiger(Arc::clone(&o.projekt.ordner)),
                WerkzeugAnfrage {
                    datei: w.datei.clone(),
                    werkzeug: w.name.clone(),
                    werte: w.werte.clone(),
                },
                (fenster.stand)(),
            ))
        },
        |k| k.map(lade),
        z.stand,
    );
    // Ziehen: live lösen, ohne zu speichern.
    use_rechnung_in_frisch(
        move || {
            let zug = z.zug.read().clone()?;
            let projekt = fenster.projekt.read();
            Some((
                OrdnerZeiger(Arc::clone(&projekt.offen()?.projekt.ordner)),
                zug,
            ))
        },
        |k| k.and_then(|(o, a)| o.0.bestand().ziehe_werkzeug(&a).ok()),
        z.zugantwort,
    );
    use_effect(move || {
        let mut live = z.live;
        if let Abfrage::Da(Some(a)) = &*z.zugantwort.ergebnis.read()
            && a.lage.is_some()
            && z.zug.peek().is_some()
        {
            live.set(Some(a.clone()));
        }
    });
    // Ein neuer Stand oder eine Ablehnung beendet die gezogene Lage.
    use_effect(move || {
        let _ = z.stand.ergebnis.read();
        let _ = fenster.aendern.read().abgelehnt;
        let mut live = z.live;
        if z.zug.peek().is_none() && live.peek().is_some() {
            live.set(None);
        }
    });
    let Some(art) = z.offen.read().as_ref().map(|o| o.sicht.art()) else {
        return rsx! {};
    };
    let e = eintrag(art);
    let stand = z.geladen();
    let (groessen, laufgroessen) = match &*inhalt.read() {
        Abfrage::Da(Some(Ok(d))) => (d.groessen.clone(), d.laufgroessen.clone()),
        _ => (Vec::new(), Vec::new()),
    };
    let hinweis = match &*z.stand.ergebnis.read() {
        Abfrage::Da(Some(Ladung::Fehlt)) => Some(
            t!(
                "Dieses Werkzeug gibt es in der Datei nicht (mehr), oder die Datei hat noch keinen fehlerfreien Stand.",
                "This tool does not exist in the file (any more), or the file has no error-free state yet."
            )
            .to_owned(),
        ),
        Abfrage::Da(Some(Ladung::Fehler(f))) => Some(f.clone()),
        Abfrage::Ausgefallen => Some(t!("Laden ist ausgefallen.", "Loading failed.").to_owned()),
        Abfrage::Laeuft | Abfrage::Da(_) => None,
    };
    rsx! {
        div { class: "werkzeug-ansicht",
            Kopf { art }
            {(e.leiste)()}
            if let Some(h) = hinweis.filter(|_| stand.is_none()) {
                p { class: "meldung fehler", "{h}" }
            }
            div { class: "werkzeug-flaeche",
                if stand.is_some() {
                    {(e.flaeche)()}
                    div { class: "werkzeug-ueber",
                        binden::Bindedialog { groessen: groessen.clone() }
                        abgreifen::Abgreifdialog { groessen, laufgroessen }
                    }
                } else {
                    p { class: "leise", {t!("Lädt …", "Loading …")} }
                }
            }
        }
    }
}

/// Die Bestimmtheit als Plakette: überbestimmt, voll bestimmt oder `n` frei.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bestimmtheit {
    /// Eine Bedingung folgt schon aus den anderen oder widerspricht ihnen.
    Ueberbestimmt,
    /// Alle Freiheitsgrade sind festgelegt.
    Bestimmt,
    /// So viele Freiheitsgrade sind offen.
    Frei(usize),
}

impl Bestimmtheit {
    /// Aus dem Stand eines Werkzeugs.
    #[must_use]
    pub fn von(s: &Werkzeugstand) -> Self {
        match s.frei {
            _ if s.inhalt.ueberbestimmt() => Self::Ueberbestimmt,
            0 => Self::Bestimmt,
            n => Self::Frei(n),
        }
    }

    /// Text, CSS-Klasse und Erklärung.
    #[must_use]
    pub fn anzeige(self) -> (String, &'static str, &'static str) {
        match self {
            Self::Ueberbestimmt => (
                t!("überbestimmt", "over-constrained").to_owned(),
                "werkzeug-frei ueber",
                t!(
                    "Eine Bedingung folgt schon aus den anderen oder widerspricht ihnen; sie ist rot",
                    "A constraint already follows from the others or contradicts them; it is red"
                ),
            ),
            Self::Bestimmt => (
                t!("voll bestimmt", "fully constrained").to_owned(),
                "werkzeug-frei bestimmt",
                t!(
                    "Alle Freiheitsgrade sind durch Bedingungen festgelegt",
                    "All degrees of freedom are fixed by constraints"
                ),
            ),
            Self::Frei(n) => (
                t!(
                    format!("unterbestimmt: {n} frei"),
                    format!("under-constrained: {n} free")
                ),
                "werkzeug-frei offen",
                t!(
                    "So viele Freiheitsgrade sind noch offen; freie Elemente sind blau",
                    "This many degrees of freedom are still open; free elements are blue"
                ),
            ),
        }
    }
}

/// Die Wahl im Feld „Werte aus“ als Text (`frage:Name`, `punkt:Name`, leer).
#[must_use]
pub fn wahlwert(quelle: &Wertquelle) -> String {
    match quelle {
        Wertquelle::Zeichnung => String::new(),
        Wertquelle::Frage(f) => format!("frage:{f}"),
        Wertquelle::Punkt(p) => format!("punkt:{p}"),
    }
}

/// Die Wertquelle zu einer Wahl aus [`wahlwert`].
#[must_use]
pub fn aus_wahlwert(w: &str) -> Wertquelle {
    if let Some(f) = w.strip_prefix("frage:") {
        Wertquelle::Frage(f.to_owned())
    } else if let Some(p) = w.strip_prefix("punkt:") {
        Wertquelle::Punkt(p.to_owned())
    } else {
        Wertquelle::Zeichnung
    }
}

/// Der Kopf: Art, Name, Einheit, Beschreibung, Bestimmtheit, Wertquelle, Schließen.
#[component]
fn Kopf(art: Werkzeugart) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let z = fenster.werkzeug;
    let e = eintrag(art);
    let Some(o) = z.offen.read().clone() else {
        return rsx! {};
    };
    let stand = z.geladen();
    let gewaehlt = wahlwert(&o.werte);
    let (fragen, punkte) = stand
        .as_ref()
        .map(|s| (s.fragen.clone(), s.punkte.clone()))
        .unwrap_or_default();
    let bestimmt = stand.as_ref().map(|s| Bestimmtheit::von(s).anzeige());
    let einheit = stand.as_ref().and_then(|s| s.kopf.einheit.clone());
    let einheit_y = stand.as_ref().and_then(|s| s.kopf.einheit_y.clone());
    let beschreibung = stand.as_ref().and_then(|s| s.kopf.beschreibung.clone());
    let (zurueck, vor) = {
        let a = fenster.aendern.read();
        (a.geschichte.kann_zurueck(), a.geschichte.kann_vor())
    };
    rsx! {
        div { class: "werkzeug-kopf",
            span { class: "werkzeug-symbol", "{e.symbol}" }
            span { class: "werkzeug-art", "{(e.name)()}" }
            for n in std::iter::once(o.name.clone()) {
                Namensfeld { key: "{n}", name: n.clone() }
            }
            if let Some(u) = einheit {
                achsen::Achseneinheiten { x: u, y: einheit_y }
            }
            if let Some(b) = beschreibung {
                span { class: "werkzeug-beschreibung", "{b}" }
            }
            if let Some((text, klasse, titel)) = bestimmt {
                span { class: klasse, title: titel, "{text}" }
            }
            label {
                class: "werkzeug-werte",
                title: t!(
                    "Werte der gebundenen Größen: aus einer gespeicherten Frage, aus einem Punkt oder keine (dann zeigen die Maße, was gezeichnet ist)",
                    "Values of the bound quantities: from a saved question, from a point or none (then the dimensions show what is drawn)"
                ),
                {t!("Werte aus ", "Values from ")}
                select {
                    onchange: move |e| {
                        let neu = aus_wahlwert(&e.value());
                        let mut offen = z.offen;
                        offen.with_mut(|o| {
                            if let Some(o) = o {
                                o.werte = neu;
                            }
                        });
                    },
                    option { value: "", selected: gewaehlt.is_empty(), {t!("der Zeichnung", "the drawing")} }
                    if !fragen.is_empty() {
                        optgroup { label: t!("Fragen", "Questions"),
                            for f in fragen {
                                option {
                                    value: wahlwert(&Wertquelle::Frage(f.clone())),
                                    selected: wahlwert(&Wertquelle::Frage(f.clone())) == gewaehlt,
                                    {t!(format!("Frage „{f}“"), format!("question “{f}”"))}
                                }
                            }
                        }
                    }
                    if !punkte.is_empty() {
                        optgroup { label: t!("Punkte", "Points"),
                            for p in punkte {
                                option {
                                    value: wahlwert(&Wertquelle::Punkt(p.clone())),
                                    selected: wahlwert(&Wertquelle::Punkt(p.clone())) == gewaehlt,
                                    {t!(format!("Punkt „{p}“"), format!("point “{p}”"))}
                                }
                            }
                        }
                    }
                }
            }
            span { class: "werkzeug-luecke" }
            button {
                r#type: "button",
                class: "werkzeug-knopf",
                title: t!("Rückgängig (Strg+Z)", "Undo (Ctrl+Z)"),
                disabled: !zurueck,
                onclick: move |_| crate::aendern::rueckgaengig(fenster),
                "↶"
            }
            button {
                r#type: "button",
                class: "werkzeug-knopf",
                title: t!("Wiederholen (Strg+Y)", "Redo (Ctrl+Y)"),
                disabled: !vor,
                onclick: move |_| crate::aendern::wiederholen(fenster),
                "↷"
            }
            button {
                r#type: "button",
                class: "werkzeug-knopf",
                title: t!("Werkzeug schließen, zurück zur Ebene", "Close the tool, back to the level"),
                onclick: move |_| schliesse(fenster),
                "×"
            }
        }
    }
}

/// Der Name im Kopf, änderbar: Eingabe oder Verlassen des Felds benennt um, überall.
#[component]
fn Namensfeld(name: String) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut wert = use_signal(|| name.clone());
    // Neuer Name von außen (umbenannt, anderes Werkzeug): Das Feld zeigt ihn.
    use_effect(use_reactive!(|name| wert.set(name)));
    let breite = u32::try_from(name.chars().count().max(4)).unwrap_or(u32::MAX);
    rsx! {
        Eingabefeld {
            wert,
            class: "werkzeug-name mono",
            groesse: breite,
            titel: t!("Umbenennen: auch überall, wo der Name vorkommt", "Rename: also everywhere the name occurs"),
            onchange: move |()| benenne(fenster, &wert.peek()),
            onkeydown: move |e: KeyboardEvent| match e.key() {
                Key::Enter => {
                    e.prevent_default();
                    benenne(fenster, &wert.peek());
                    crate::tasten::fokus_zurueck();
                }
                Key::Escape => {
                    wert.set(name.clone());
                    crate::tasten::fokus_zurueck();
                }
                _ => {}
            },
        }
    }
}

/// Links: die Werkzeuge der offenen Datei; Klick öffnet, oben zurück zur Ebene.
#[component]
fn Werkzeugliste() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let liste = use_werkzeuge();
    let offen = fenster
        .werkzeug
        .offen
        .read()
        .as_ref()
        .map(|o| o.name.clone());
    rsx! {
        div { class: "werkzeug-liste",
            button {
                r#type: "button",
                class: "baum-eintrag",
                title: t!("Werkzeug schließen, zurück zur Ebene", "Close the tool, back to the level"),
                onclick: move |_| schliesse(fenster),
                {t!("← zurück zur Ebene", "← back to the level")}
            }
            match &*liste.read() {
                Abfrage::Da(Some(Ok(w))) => rsx! {
                    ul { class: "baum-liste",
                        for w in w.werkzeuge.iter().cloned() {
                            li { key: "{w.name}",
                                button {
                                    r#type: "button",
                                    class: if offen.as_ref() == Some(&w.name) { "baum-eintrag offen" } else { "baum-eintrag" },
                                    title: w.beschreibung.clone().unwrap_or_default(),
                                    onclick: {
                                        let w = w.clone();
                                        move |_| oeffne(fenster, w.art, w.name.clone())
                                    },
                                    "{eintrag(w.art).symbol} "
                                    span { class: "name", "{w.name}" }
                                    span { class: "baum-zusatz", "{(eintrag(w.art).name)()}" }
                                }
                            }
                        }
                    }
                },
                Abfrage::Da(Some(Err(f))) => rsx! { p { class: "meldung fehler", "{f}" } },
                Abfrage::Da(None) | Abfrage::Laeuft => rsx! {},
                Abfrage::Ausgefallen => rsx! { p { class: "meldung fehler", {t!("Laden ist ausgefallen.", "Loading failed.")} } },
            }
        }
    }
}

/// Rechts: Ergebnisse (Beschreibung vor Formelzeichen), gebundene Größen, Unerfüllbares.
#[component]
fn Seitenfeld() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let Some(s) = fenster.werkzeug.geladen() else {
        return rsx! {};
    };
    let ergebnisse =
        skizze::live_ergebnisse(fenster.werkzeug).unwrap_or_else(|| s.ergebnisse.clone());
    let n = s.kopf.name.clone();
    let wege = skizze::weglaengen(fenster.werkzeug);
    let punkt = skizze::gewaehlter_punkt(fenster.werkzeug);
    let einheit = s.kopf.einheit.clone().unwrap_or_default();
    // Bei zwei Einheiten gibt es keine Flächenmomente, nur Fläche, Schwerpunkt und Abtastung.
    let zwei = s.kopf.einheit_y.is_some();
    let hilfe = if zwei {
        t!(
            format!(
                "In Formeln: {n}.area(), {n}.centroid_x(), {n}.centroid_y(), {n}.top(x), {n}.bottom(x) … (Name der Funktion beim Überfahren einer Zeile)"
            ),
            format!(
                "In formulas: {n}.area(), {n}.centroid_x(), {n}.centroid_y(), {n}.top(x), {n}.bottom(x) … (function name when hovering a row)"
            )
        )
    } else {
        t!(
            format!(
                "In Formeln: {n}.area(), {n}.inertia_x() … (Name der Funktion beim Überfahren einer Zeile)"
            ),
            format!(
                "In formulas: {n}.area(), {n}.inertia_x() … (function name when hovering a row)"
            )
        )
    };
    let wert = |w: Option<f64>, einheit: &str| {
        w.map_or_else(|| "–".to_owned(), |w| mit_einheit(w, einheit, 4))
    };
    rsx! {
        div { class: "werkzeug-seite",
            if ergebnisse.is_empty() && wege.is_empty() {
                p { class: "leise",
                    {t!(
                        "Noch keine: Ergebnisse gibt es, sobald eine Kontur geschlossen ist.",
                        "None yet: results appear once a contour is closed."
                    )}
                }
            } else {
                table { class: "werkzeug-tabelle",
                    tbody {
                        for e in ergebnisse.iter() {
                            tr {
                                class: if e.nutzer.is_empty() { "" } else { "genutzt" },
                                title: if e.nutzer.is_empty() { format!("{}({n})", e.funktion) } else { t!(format!("{}({n}), genutzt in: {}", e.funktion, e.nutzer.join(", ")), format!("{}({n}), used in: {}", e.funktion, e.nutzer.join(", "))) },
                                td { class: "beschreibung", "{e.beschreibung}" }
                                td { class: "zeichen", "{e.zeichen}" }
                                td { class: "wert", "{wert(e.wert, &e.einheit)}" }
                            }
                        }
                    }
                }
                if !wege.is_empty() {
                    table { class: "werkzeug-tabelle",
                        tbody {
                            for (name, laenge) in wege.iter() {
                                tr { key: "{name}", title: "{n}.{name}.length()",
                                    td { class: "beschreibung", {t!("Länge des Wegs", "Length of path")} " {name}" }
                                    td { class: "zeichen", "L" }
                                    td { class: "wert", "{wert(Some(*laenge), &einheit)}" }
                                }
                            }
                        }
                    }
                    p { class: "leise klein",
                        {t!(
                            format!("In Formeln: {n}.{w}.length(), {n}.{w}.x_at(s), {n}.{w}.y_at(s), angle_at, curvature_at", w = wege.first().map(|w| w.0.as_str()).unwrap_or_default()),
                            format!("In formulas: {n}.{w}.length(), {n}.{w}.x_at(s), {n}.{w}.y_at(s), angle_at, curvature_at", w = wege.first().map(|w| w.0.as_str()).unwrap_or_default())
                        )}
                    }
                }
                p { class: "leise klein", "{hilfe}" }
                if !zwei {
                p { class: "leise klein",
                    {match &punkt {
                        Some(p) => t!(
                            format!("Um den gewählten Punkt {p}: {n}.inertia_x({p}), {n}.inertia_y({p}), {n}.inertia_xy({p}), {n}.centroid_x({p}) …"),
                            format!("About the selected point {p}: {n}.inertia_x({p}), {n}.inertia_y({p}), {n}.inertia_xy({p}), {n}.centroid_x({p}) …")
                        ),
                        None => t!(
                            format!("Um einen Punkt der Skizze: {n}.A.inertia_x() … (einen Punkt wählen)"),
                            format!("About a sketch point: {n}.A.inertia_x() … (select a point)")
                        ),
                    }}
                }
                }
            }
            if !s.bindungen.is_empty() {
                h4 { {t!("Gebunden an", "Bound to")} }
                table { class: "werkzeug-tabelle",
                    tbody {
                        for g in s.bindungen.iter() {
                            tr {
                                td { class: "beschreibung", "{g.beschreibung}" }
                                td { class: "zeichen", "{g.name}" }
                                td { class: "wert",
                                    {g.wert.map_or_else(|| t!("frei", "free").to_owned(), |w| mit_einheit(w, &g.einheit, 4))}
                                }
                            }
                        }
                    }
                }
            }
            if let Some(u) = s.unerfuellbar.clone() {
                p { class: "meldung fehler", "{u}" }
            }
        }
    }
}

/// Unten: die Meldungen des Kerns zu Zeilen des Werkzeugs.
#[component]
fn Meldungen() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let Some(s) = fenster.werkzeug.geladen() else {
        return rsx! {};
    };
    let hervor = skizze::gewaehlte_zeilen(fenster.werkzeug);
    if s.meldungen.is_empty() {
        return rsx! { p { class: "leise", {t!("Keine Meldungen.", "No messages.")} } };
    }
    rsx! {
        ul { class: "werkzeug-meldungen",
            for m in s.meldungen.iter() {
                li {
                    class: {
                        let art = match m.art {
                            Meldungsart::Hinweis => "hinweis",
                            Meldungsart::Eigen | Meldungsart::Folge => "fehler",
                        };
                        if m.zeile.is_some_and(|z| hervor.contains(&z)) { format!("{art} hervor") } else { art.to_owned() }
                    },
                    "{m.text}"
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Jedes Werkzeug ist angemeldet, und seine Sicht gehört zu ihm.
    #[test]
    fn jedes_werkzeug_ist_angemeldet() {
        for art in Werkzeugart::ALLE {
            assert_eq!(eintrag(art).art, art);
            assert_eq!(Sicht::neu(art).art(), art);
        }
    }

    #[test]
    fn wertquelle_hin_und_zurueck() {
        for q in [
            Wertquelle::Zeichnung,
            Wertquelle::Frage("Auslegung".to_owned()),
            Wertquelle::Punkt("P1".to_owned()),
        ] {
            assert_eq!(aus_wahlwert(&wahlwert(&q)), q);
        }
    }
}
