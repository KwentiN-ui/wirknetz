//! Datenmodell (Kern v5, Teilmenge): Größen, Blöcke, Punkte und Datenreihen.
//!
//! Ein [`Modell`] entsteht nur über den [`ModellBauer`] (oder den Leser in
//! [`crate::lesen`], der ihn benutzt). Der Bauer prüft jeden Eintrag beim Anlegen.
//! Ein fertiges Modell hat daher nur gültige Kennungen, eindeutige Namen,
//! keine leeren Blöcke, geordnete Bereiche und Punkte nur mit angelegten Größen.
//! Datenreihen haben nur angelegte, verschiedene Spalten, Zeilen mit genau einem Wert
//! je Spalte und nur positive, endliche Werte und Unschärfen.

use std::borrow::Cow;
use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap};
use std::error::Error;
use std::fmt;
use std::sync::Arc;

use crate::ausdruck::Ausdruck;
use crate::einheit::{self, Einheit, EinheitFehler, Unstimmigkeit};
use crate::fall::{Bedingung, Faelle};
use crate::gruppe::{Gruppe, Gruppenzeile};
use crate::id::GruppenId;
use crate::id::{
    AuswahlId, BausteinId, Bausteinebene, BlockId, DatenreiheId, Ebene, GroesseId, Kennung, LaufId,
    Modellebene, TeilId, TypVec,
};
use crate::kennlinie::Kennlinie;
use crate::textstelle::{Datei, Element, Fundort, Fundorte, Punkteintrag, Punktpaar};
use crate::werkzeug::abtasten::Abtastart;

mod ableiten;
mod absenken;
mod anschluss;
mod bauhinweise;
mod beschreibung;
mod bildelemente;
mod knoten;
mod schreiben;
mod uebergabe;
pub(crate) mod zeit;
pub use anschluss::{Aussennutzung, Aussennutzungen, Nutzer};
pub use bauhinweise::{Freiheiten, Gleichungszahl, Teilbilanz};
pub use beschreibung::{Baustein, Beispielpunkt, Beispielwert};
pub(crate) use schreiben::{groesse_text, lauf_text};
pub use schreiben::{zahl, zahl_gekuerzt};
pub use uebergabe::{Anhang, Uebergabe, Uebergaben, Uebergeben};

/// Wertart einer Größe: ob sie nur positive Werte hat oder auch null und negative.
///
/// Eine Größe ist [`Wertart::Positiv`] genau dann, wenn ihr Bereich eine untere Grenze von
/// null oder darüber hat (`0..`, `2..5`); ohne Bereich, nach unten offen oder mit negativer
/// unterer Grenze ist sie [`Wertart::MitVorzeichen`]. Eine positive Größe erreicht die
/// Grenze null nie. Der Löser rechnet positive Größen in `ln x`, Größen mit Vorzeichen in
/// `x` bezogen auf die Maßbreite ihres Bereichs ([`Bereich::massbreite`], ohne Bereich 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Wertart {
    /// Nur Werte über null: Bereich ab null oder darüber.
    Positiv,
    /// Jedes Vorzeichen (der Normalfall ohne Bereich); der Bereich gibt den Maßstab.
    MitVorzeichen,
}

/// Bereich einer Größe mit endlichen Grenzen, von denen eine fehlen darf: `1..5`
/// ([`Bereich::neu`]), `0..` (nach oben offen, [`Bereich::ab`]) oder `..50` (nach unten
/// offen, [`Bereich::bis`]). Mindestens eine Grenze ist immer da.
///
/// Geschlossen gilt mit positiver unterer Grenze `untere <= obere`, sonst `untere < obere`.
/// Ab einer unteren Grenze von null ist die Wertart positiv (die Null selbst gehört dann
/// nicht dazu); ein nach unten offener Bereich hat immer die Wertart mit Vorzeichen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bereich {
    untere: Option<f64>,
    obere: Option<f64>,
}

impl Bereich {
    /// Prüft und legt einen geschlossenen Bereich an.
    ///
    /// # Errors
    /// [`ModellFehler::BereichVerkehrt`], wenn `untere > obere` oder, bei einer unteren
    /// Grenze von null oder darunter, `untere == obere` (der Bereich gäbe keinen Maßstab),
    /// [`ModellFehler::NichtEndlich`], wenn eine Grenze nicht endlich ist.
    pub fn neu(untere: f64, obere: f64) -> Result<Self, ModellFehler> {
        if !untere.is_finite() || !obere.is_finite() {
            return Err(ModellFehler::NichtEndlich);
        }
        if untere > obere || (untere <= 0.0 && untere >= obere) {
            return Err(ModellFehler::BereichVerkehrt { untere, obere });
        }
        Ok(Self {
            untere: Some(untere),
            obere: Some(obere),
        })
    }

    /// Bereich ohne Grenzen (`..`): mit Vorzeichen, Maßstab 1 in der Einheit der Größe.
    #[must_use]
    pub fn frei() -> Self {
        Self {
            untere: None,
            obere: None,
        }
    }

    /// Bereich ab `untere`, nach oben offen (`0..`).
    ///
    /// # Errors
    /// [`ModellFehler::NichtEndlich`], wenn die Grenze nicht endlich ist.
    pub fn ab(untere: f64) -> Result<Self, ModellFehler> {
        if !untere.is_finite() {
            return Err(ModellFehler::NichtEndlich);
        }
        Ok(Self {
            untere: Some(untere),
            obere: None,
        })
    }

    /// Bereich bis `obere`, nach unten offen (`..50`); immer mit Vorzeichen.
    ///
    /// # Errors
    /// [`ModellFehler::NichtEndlich`], wenn die Grenze nicht endlich ist.
    pub fn bis(obere: f64) -> Result<Self, ModellFehler> {
        if !obere.is_finite() {
            return Err(ModellFehler::NichtEndlich);
        }
        Ok(Self {
            untere: None,
            obere: Some(obere),
        })
    }

    /// Bereich aus zwei wahlweisen Grenzen; `None`, wenn beide fehlen.
    ///
    /// # Errors
    /// Wie [`Bereich::neu`], [`Bereich::ab`] und [`Bereich::bis`].
    #[must_use]
    pub fn aus_grenzen(
        untere: Option<f64>,
        obere: Option<f64>,
    ) -> Option<Result<Self, ModellFehler>> {
        match (untere, obere) {
            (Some(u), Some(o)) => Some(Self::neu(u, o)),
            (Some(u), None) => Some(Self::ab(u)),
            (None, Some(o)) => Some(Self::bis(o)),
            (None, None) => None,
        }
    }

    /// Wertart der Größen mit diesem Bereich.
    #[must_use]
    pub fn wertart(&self) -> Wertart {
        match self.untere {
            Some(u) if u >= 0.0 => Wertart::Positiv,
            _ => Wertart::MitVorzeichen,
        }
    }

    /// Untere Grenze; `None`, wenn der Bereich nach unten offen ist.
    #[must_use]
    pub fn untere(&self) -> Option<f64> {
        self.untere
    }

    /// Obere Grenze; `None`, wenn der Bereich nach oben offen ist.
    #[must_use]
    pub fn obere(&self) -> Option<f64> {
        self.obere
    }

    /// Untere Grenze, nach unten offen `-∞`. Nur zum Vergleichen und Begrenzen.
    #[must_use]
    pub fn untere_oder_unendlich(&self) -> f64 {
        self.untere.unwrap_or(f64::NEG_INFINITY)
    }

    /// Obere Grenze, nach oben offen `+∞`. Nur zum Vergleichen und Begrenzen.
    #[must_use]
    pub fn obere_oder_unendlich(&self) -> f64 {
        self.obere.unwrap_or(f64::INFINITY)
    }

    /// Beide Grenzen, eine offene Seite unendlich. Nur zum Vergleichen und Begrenzen.
    #[must_use]
    pub fn mit_unendlich(&self) -> (f64, f64) {
        (self.untere_oder_unendlich(), self.obere_oder_unendlich())
    }

    /// Beide Grenzen, wenn der Bereich geschlossen ist.
    #[must_use]
    pub fn geschlossen(&self) -> Option<(f64, f64)> {
        self.untere.zip(self.obere)
    }

    /// `true`, wenn beide Grenzen da sind.
    #[must_use]
    pub fn ist_geschlossen(&self) -> bool {
        self.geschlossen().is_some()
    }

    /// Breite `obere - untere` eines geschlossenen Bereichs; `None`, wenn eine Seite offen
    /// ist.
    #[must_use]
    pub fn breite(&self) -> Option<f64> {
        self.geschlossen().map(|(u, o)| o - u)
    }

    /// Maßstab einer Größe mit Vorzeichen, positiv: die Breite eines geschlossenen
    /// Bereichs, bei einer offenen Seite der Betrag der vorhandenen Grenze, mindestens 1 in
    /// der Einheit der Größe (`0..` und `..0` geben 1, `..50` gibt 50).
    #[must_use]
    pub fn massbreite(&self) -> f64 {
        match (self.untere, self.obere) {
            (Some(u), Some(o)) => o - u,
            (Some(g), None) | (None, Some(g)) => g.abs().max(1.0),
            (None, None) => 1.0,
        }
    }

    /// Wo der Löser ohne Wert startet. Geschlossen die Mitte im Maß der Wertart:
    /// geometrisches Mittel der Grenzen für positive Größen (ab null die halbe obere
    /// Grenze), arithmetisches für Größen mit Vorzeichen. Mit einer offenen Seite eine [`Bereich::massbreite`] von der vorhandenen
    /// Grenze in die offene Richtung: `0..` startet bei 1, `5..` bei 10, `..50` bei 0.
    #[must_use]
    pub fn mitte(&self) -> f64 {
        match (self.untere, self.obere) {
            (Some(u), Some(o)) => match self.wertart() {
                Wertart::Positiv if u > 0.0 => (u * o).sqrt(),
                Wertart::Positiv => 0.5 * o,
                Wertart::MitVorzeichen => 0.5 * (u + o),
            },
            (Some(u), None) => u + self.massbreite(),
            (None, Some(o)) => o - self.massbreite(),
            (None, None) => 0.0,
        }
    }

    /// Vorgabespanne einer Größe mit Vorzeichen um `x0` (Verlauf, Schieber): geschlossen der
    /// ganze Bereich. Eine offene Seite reicht so weit über `x0` hinaus, wie die vorhandene
    /// Grenze auf der anderen Seite entfernt ist, mindestens eine [`Bereich::massbreite`]:
    /// `0..` um 20 gibt `0..40`, um 0 gibt `0..1`.
    #[must_use]
    pub fn spanne_um(&self, x0: f64) -> (f64, f64) {
        let weit = |grenze: f64| (x0 - grenze).abs().max(self.massbreite());
        match (self.untere, self.obere) {
            (Some(u), Some(o)) => (u, o),
            (Some(u), None) => (u, x0.max(u) + weit(u)),
            (None, Some(o)) => (x0.min(o) - weit(o), o),
            (None, None) => (x0 - self.massbreite(), x0 + self.massbreite()),
        }
    }

    /// `true`, wenn der Wert im Bereich liegt (Grenzen eingeschlossen).
    #[must_use]
    pub fn enthaelt(&self, wert: f64) -> bool {
        (self.untere_oder_unendlich()..=self.obere_oder_unendlich()).contains(&wert)
    }

    /// Der Wert, auf den nächsten Rand gesetzt, wenn er außerhalb liegt.
    #[must_use]
    pub fn begrenze(&self, wert: f64) -> f64 {
        wert.clamp(self.untere_oder_unendlich(), self.obere_oder_unendlich())
    }

    /// `true`, wenn `innen` ganz in diesem Bereich liegt.
    #[must_use]
    pub fn umfasst(&self, innen: &Bereich) -> bool {
        self.untere_oder_unendlich() <= innen.untere_oder_unendlich()
            && innen.obere_oder_unendlich() <= self.obere_oder_unendlich()
    }

    /// Der Bereich als Text in `zahl`: `1..5`, `0..` oder `..50`.
    #[must_use]
    pub fn text(&self, zahl: impl Fn(f64) -> String) -> String {
        format!(
            "{}..{}",
            self.untere.map(&zahl).unwrap_or_default(),
            self.obere.map(&zahl).unwrap_or_default()
        )
    }
}

/// Welcher Rand eines Bereichs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Rand {
    /// Untere Grenze.
    Unten,
    /// Obere Grenze.
    Oben,
}

/// Toleranz, mit der ein Wert in einer [`Wertemenge`] liegt: absolut für ganze Zahlen,
/// relativ für eine Liste.
pub const TOLERANZ_MENGE: f64 = 1e-9;

/// Welche Werte eine Größe annimmt. Innerhalb der Menge rechnet der Kern stetig; die Menge
/// bestimmt, welche bekannten Werte erlaubt sind und welche Nachbarn eine Antwort nennt.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Wertemenge {
    /// Jeder Wert (im Bereich).
    #[default]
    Stetig,
    /// Ganze Zahlen im Bereich; eine Größe mit `Ganz` hat immer einen Bereich.
    Ganz,
    /// Die Werte einer Liste, streng steigend, nicht leer, alle im Bereich.
    Liste(Arc<[f64]>),
}

impl Wertemenge {
    /// `true` für [`Wertemenge::Stetig`].
    #[must_use]
    pub fn ist_stetig(&self) -> bool {
        matches!(self, Self::Stetig)
    }

    /// Der erlaubte Wert, auf dem `wert` liegt (mit [`TOLERANZ_MENGE`]), sonst `None`.
    /// Stetig: `wert` selbst, wenn er im Bereich liegt.
    #[must_use]
    pub fn trifft(&self, wert: f64, bereich: Option<Bereich>) -> Option<f64> {
        let (darunter, darueber) = self.nachbarn(wert, bereich);
        match (darunter, darueber) {
            (Some(a), Some(b)) if a.total_cmp(&b).is_eq() => Some(a),
            _ => None,
        }
    }

    /// Die erlaubten Werte um `wert`: der größte nicht darüber und der kleinste nicht
    /// darunter. Liegt `wert` auf einem erlaubten Wert, sind beide dieser Wert; am Rand der
    /// Menge fehlt einer. Stetig: `wert` selbst, wenn er im Bereich liegt.
    #[must_use]
    pub fn nachbarn(&self, wert: f64, bereich: Option<Bereich>) -> (Option<f64>, Option<f64>) {
        match self {
            Self::Stetig => {
                let drin = bereich.is_none_or(|b| b.enthaelt(wert)).then_some(wert);
                (drin, drin)
            }
            Self::Ganz => {
                let Some((unten, oben)) = bereich.and_then(ganze_grenzen) else {
                    return (None, None);
                };
                let gerundet = wert.round();
                let (a, b) = if (wert - gerundet).abs() <= TOLERANZ_MENGE {
                    (gerundet, gerundet)
                } else {
                    (wert.floor(), wert.ceil())
                };
                let a = a.min(oben);
                let b = b.max(unten);
                (
                    (a >= unten && a <= wert + TOLERANZ_MENGE).then_some(a),
                    (b <= oben && b >= wert - TOLERANZ_MENGE).then_some(b),
                )
            }
            Self::Liste(werte) => {
                let nah = |v: f64| (wert - v).abs() <= TOLERANZ_MENGE * v.abs();
                // Erster Wert, der nicht unter `wert` liegt.
                let i = werte.partition_point(|&v| v < wert && !nah(v));
                let darueber = werte.get(i).copied();
                if let Some(v) = darueber
                    && nah(v)
                {
                    return (Some(v), Some(v));
                }
                let darunter = i.checked_sub(1).and_then(|j| werte.get(j)).copied();
                (darunter, darueber)
            }
        }
    }

    /// Die nächsten erlaubten Werte echt unter und echt über `wert`, für einen Schritt in
    /// der Menge. Stetig: keine.
    #[must_use]
    pub fn schritte(&self, wert: f64, bereich: Option<Bereich>) -> (Option<f64>, Option<f64>) {
        match self {
            Self::Stetig => (None, None),
            Self::Ganz => {
                let Some((unten, oben)) = bereich.and_then(ganze_grenzen) else {
                    return (None, None);
                };
                let a = (wert - TOLERANZ_MENGE).ceil() - 1.0;
                let b = (wert + TOLERANZ_MENGE).floor() + 1.0;
                (
                    (a >= unten).then_some(a.min(oben)),
                    (b <= oben).then_some(b.max(unten)),
                )
            }
            Self::Liste(werte) => {
                let nah = |v: f64| (wert - v).abs() <= TOLERANZ_MENGE * v.abs();
                let unten = werte.iter().rev().find(|&&v| v < wert && !nah(v)).copied();
                let oben = werte.iter().find(|&&v| v > wert && !nah(v)).copied();
                (unten, oben)
            }
        }
    }

    /// Alle erlaubten Werte in `von..=upto`, aufsteigend; leer für stetig.
    #[must_use]
    pub fn werte_in(&self, bereich: Option<Bereich>, von: f64, bis: f64) -> Vec<f64> {
        let (von, bis) = (von.min(bis), von.max(bis));
        match self {
            Self::Stetig => Vec::new(),
            Self::Ganz => {
                let Some((unten, oben)) = bereich.and_then(ganze_grenzen) else {
                    return Vec::new();
                };
                let a = (von - TOLERANZ_MENGE).ceil().max(unten);
                let b = (bis + TOLERANZ_MENGE).floor().min(oben);
                let mut werte = Vec::new();
                let mut k = a;
                while k <= b {
                    werte.push(k);
                    k += 1.0;
                }
                werte
            }
            Self::Liste(werte) => werte
                .iter()
                .copied()
                .filter(|&v| {
                    v >= von - TOLERANZ_MENGE * v.abs() && v <= bis + TOLERANZ_MENGE * v.abs()
                })
                .collect(),
        }
    }
}

/// Kleinste und größte ganze Zahl im Bereich, `None`, wenn keine darin liegt. Eine offene
/// Seite ist unendlich.
fn ganze_grenzen(bereich: Bereich) -> Option<(f64, f64)> {
    let unten = (bereich.untere_oder_unendlich() - TOLERANZ_MENGE).ceil();
    let oben = (bereich.obere_oder_unendlich() + TOLERANZ_MENGE).floor();
    (unten <= oben).then_some((unten, oben))
}

/// Eine Größe des Modells.
#[derive(Debug, Clone, PartialEq)]
pub struct Groesse {
    name: String,
    einheit: String,
    /// Die gelesene Einheit; `None`, wenn der Text keine ist. Im Modell immer `Some`: Der
    /// [`ModellBauer`] nimmt keine Größe mit unlesbarer Einheit an.
    gelesen: Option<Einheit>,
    bereich: Option<Bereich>,
    wertemenge: Wertemenge,
    beschreibung: Option<crate::mehrsprachig::Beschreibung>,
    /// Ob der Baustein die Größe nach außen zeigt (`port` statt `quantity`).
    anschluss: bool,
    /// Startwert in der Einheit der Größe, wenn sie unbekannt ist und keinen Wert hat (die
    /// Zeichenlage eines Werkzeugs, [`crate::werkzeug`]).
    start: Option<f64>,
    /// Der Löser sucht für den Teil dieser Größe nur vom Startwert aus, ohne gestreute
    /// weitere Anläufe ([`crate::werkzeug::Werkzeug::ast_treu`]).
    ast_treu: bool,
    /// Die Größe ist die innere Unbekannte eines Werkzeugs ([`crate::werkzeug`]).
    innen: bool,
}

impl Groesse {
    /// Neue Größe mit Name und Einheit, ohne Bereich und Beschreibung.
    #[must_use]
    pub fn neu(name: impl Into<String>, einheit: impl Into<String>) -> Self {
        let einheit = einheit.into();
        Self {
            name: name.into(),
            gelesen: einheit::lies(&einheit).ok(),
            einheit,
            bereich: None,
            wertemenge: Wertemenge::Stetig,
            beschreibung: None,
            anschluss: false,
            start: None,
            ast_treu: false,
            innen: false,
        }
    }

    /// Setzt den Startwert (in der Einheit der Größe) für den Löser.
    #[must_use]
    pub(crate) fn mit_start(mut self, start: f64, ast_treu: bool) -> Self {
        self.start = Some(start).filter(|s| s.is_finite());
        self.ast_treu = ast_treu;
        self
    }

    /// Der Startwert für den Löser, wenn die Größe unbekannt ist und keinen Wert hat
    /// (die Zeichenlage eines Werkzeugs).
    #[must_use]
    pub fn start(&self) -> Option<f64> {
        self.start
    }

    /// Ob der Löser für den Teil dieser Größe nur vom Startwert aus sucht.
    #[must_use]
    pub fn ist_ast_treu(&self) -> bool {
        self.ast_treu
    }

    /// Ob die Größe die innere Unbekannte eines Werkzeugs ist ([`crate::werkzeug`]): Die
    /// Oberfläche zeigt sie im Werkzeug, nicht als eigenen Knoten der Ebene.
    #[must_use]
    pub fn ist_innen(&self) -> bool {
        self.innen
    }

    /// Macht die Größe zum Anschluss ihres Bausteins oder nimmt das zurück. Gilt nur in
    /// einem Baustein; an der Rechnung ändert es nichts.
    #[must_use]
    pub fn mit_anschluss(mut self, anschluss: bool) -> Self {
        self.anschluss = anschluss;
        self
    }

    /// Ob die Größe ein Anschluss ihres Bausteins ist: Der Baustein zeigt sie nach außen
    /// (`port` statt `quantity`). Auch die Größe im Teil trägt das Merkmal.
    #[must_use]
    pub fn ist_anschluss(&self) -> bool {
        self.anschluss
    }

    /// Setzt die Wertemenge. Geprüft wird sie beim Anlegen ([`ModellBauer::groesse`]).
    #[must_use]
    pub fn mit_wertemenge(mut self, wertemenge: Wertemenge) -> Self {
        self.wertemenge = wertemenge;
        self
    }

    /// Welche Werte die Größe annimmt.
    #[must_use]
    pub fn wertemenge(&self) -> &Wertemenge {
        &self.wertemenge
    }

    /// Setzt die Wertemenge auf einen schon geprüften Wert.
    pub(crate) fn setze_wertemenge(&mut self, wertemenge: Wertemenge) {
        self.wertemenge = wertemenge;
    }

    /// Setzt den Bereich.
    #[must_use]
    pub fn mit_bereich(mut self, bereich: Bereich) -> Self {
        self.bereich = Some(bereich);
        self
    }

    /// Setzt die Beschreibung.
    #[must_use]
    pub fn mit_beschreibung(
        mut self,
        beschreibung: impl Into<crate::mehrsprachig::Beschreibung>,
    ) -> Self {
        self.beschreibung = Some(beschreibung.into());
        self
    }

    /// Name, im Modell eindeutig. In einem Teil der volle Pfad, etwa `s1.z1`; Pfad und
    /// Name im Baustein einzeln gibt [`Modell::herkunft`].
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Dieselbe Größe unter anderem Namen (Verwendung in einem Teil).
    pub(crate) fn umbenannt(&self, name: String) -> Self {
        Self {
            name,
            ..self.clone()
        }
    }

    /// Setzt den Bereich auf einen schon geprüften Wert.
    pub(crate) fn setze_bereich(&mut self, bereich: Bereich) {
        self.bereich = Some(bereich);
    }

    /// Einheit als Text, wie sie dasteht.
    #[must_use]
    pub fn einheit(&self) -> &str {
        &self.einheit
    }

    /// Wie ein Wert dieser Größe in die Einheit von `goal` umgerechnet wird; `None`, wenn
    /// beide verschiedene Dimensionen haben. Ohne lesbare Einheit zählt der Text.
    #[must_use]
    pub fn umrechnung_nach(&self, ziel: &Groesse) -> Option<einheit::Umrechnung> {
        match (self.gelesen, ziel.gelesen) {
            (Some(a), Some(b)) => a.nach(&b),
            _ => (self.einheit == ziel.einheit).then_some(einheit::Umrechnung {
                faktor: 1.0,
                versatz: 0.0,
            }),
        }
    }

    /// Die gelesene Einheit: Dimension und Umrechnung in SI. Für eine Größe eines Modells
    /// immer `Some`.
    #[must_use]
    pub fn gelesene_einheit(&self) -> Option<Einheit> {
        self.gelesen
    }

    /// Bereich, falls angegeben.
    #[must_use]
    pub fn bereich(&self) -> Option<Bereich> {
        self.bereich
    }

    /// Wertart: positiv genau dann, wenn der Bereich eine untere Grenze von null oder
    /// darüber hat; ohne Bereich mit Vorzeichen.
    #[must_use]
    pub fn wertart(&self) -> Wertart {
        self.bereich.map_or(Wertart::MitVorzeichen, |b| b.wertart())
    }

    /// Beschreibung, falls angegeben.
    #[must_use]
    pub fn beschreibung(&self) -> Option<&str> {
        self.beschreibung
            .as_ref()
            .map(crate::mehrsprachig::Beschreibung::jetzt)
    }

    /// Die Beschreibung mit allen Sprachen, wie sie im Text steht.
    #[must_use]
    pub fn beschreibungen(&self) -> Option<&crate::mehrsprachig::Beschreibung> {
        self.beschreibung.as_ref()
    }
}

/// Ein Port eines Stärke-Blocks: Größe mit Exponent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StaerkePort<E: Ebene = Modellebene> {
    /// Die Größe.
    pub groesse: GroesseId<E>,
    /// Ihr Exponent in `Summe Exponent * d ln x = 0`.
    pub exponent: f64,
}

/// Wie genau ein Block einen Zusammenhang kennt, vom schwächsten zum stärksten Wissen.
/// Die Reihenfolge der Varianten ist die Ordnung: Eine Antwort ist nie genauer als ihr
/// schwächster Block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Wissensform {
    /// Die Größen hängen zusammen, mehr ist nicht bekannt (`depends`).
    Abhaengigkeit,
    /// Bekannt ist, welche Größen gleich- und welche gegenläufig wirken (`balance`).
    Richtung,
    /// Bekannt sind die Exponenten eines Potenzgesetzes um einen Bezugspunkt (`scaling`).
    Staerke,
    /// Der volle Verlauf: Gleichung, Ungleichung, Fallblock oder Kennlinie.
    Verlauf,
}

impl fmt::Display for Wissensform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Abhaengigkeit => t!("Abhängigkeit", "dependency"),
            Self::Richtung => t!("Richtung", "direction"),
            Self::Staerke => t!("Stärke", "scaling"),
            Self::Verlauf => t!("Verlauf", "full relation"),
        })
    }
}

/// Der Inhalt eines Blocks, genau eine Wissensform.
#[derive(Debug, Clone, PartialEq)]
pub enum Inhalt<E: Ebene = Modellebene> {
    /// Die Größen hängen zusammen, mehr ist nicht bekannt.
    Abhaengigkeit {
        /// Beteiligte Größen.
        ports: Vec<GroesseId<E>>,
    },
    /// Waage: Größen auf verschiedenen Seiten bewegen sich gleich, auf derselben gegenläufig.
    Richtung {
        /// Linke Seite.
        links: Vec<GroesseId<E>>,
        /// Rechte Seite.
        rechts: Vec<GroesseId<E>>,
    },
    /// Summe Exponent mal d ln x = 0.
    Staerke {
        /// Größen mit Exponent.
        ports: Vec<StaerkePort<E>>,
    },
    /// `links = rechts`.
    Gleichung {
        /// Linke Seite.
        links: Ausdruck<E>,
        /// Rechte Seite.
        rechts: Ausdruck<E>,
    },
    /// `links <= rechts`.
    Ungleichung {
        /// Linke Seite.
        links: Ausdruck<E>,
        /// Rechte Seite.
        rechts: Ausdruck<E>,
    },
    /// Fallblock: geordnete Fälle, es gilt der erste zutreffende (siehe [`crate::fall`]).
    Faelle(Faelle<E>),
    /// Kennlinie aus Stützpunkten (siehe [`crate::kennlinie`]).
    Kennlinie(Kennlinie<E>),
    /// Eine Spalte eines Katalogs: `quantity` ist der Wert der gewählten Zeile der Auswahl.
    /// Der Katalog als Ganzes steht in [`Modell::kataloge`].
    Katalogspalte {
        /// Die Auswahl des Katalogs.
        auswahl: AuswahlId<E>,
        /// Die Spaltengröße.
        groesse: GroesseId<E>,
        /// Ihr Wert je Zeile der Auswahl, in deren Reihenfolge.
        werte: Arc<[f64]>,
    },
}

impl<E: Ebene> Inhalt<E> {
    /// Die Wissensform des Inhalts.
    #[must_use]
    pub fn wissensform(&self) -> Wissensform {
        match self {
            Self::Abhaengigkeit { .. } => Wissensform::Abhaengigkeit,
            Self::Richtung { .. } => Wissensform::Richtung,
            Self::Staerke { .. } => Wissensform::Staerke,
            Self::Gleichung { .. }
            | Self::Ungleichung { .. }
            | Self::Faelle(_)
            | Self::Kennlinie(_)
            | Self::Katalogspalte { .. } => Wissensform::Verlauf,
        }
    }

    /// Die Auswahlen, von denen der Inhalt abhängt.
    #[must_use]
    pub fn auswahlen(&self) -> Vec<AuswahlId<E>> {
        match self {
            Self::Katalogspalte { auswahl, .. } => vec![*auswahl],
            Self::Faelle(faelle) => faelle.auswahlen(),
            Self::Abhaengigkeit { .. }
            | Self::Richtung { .. }
            | Self::Staerke { .. }
            | Self::Gleichung { .. }
            | Self::Ungleichung { .. }
            | Self::Kennlinie(_) => Vec::new(),
        }
    }

    /// Derselbe Inhalt mit anderen Kennungen; `None`, wenn `neu` eine Größe oder eine Wahl
    /// eine Auswahl nicht kennt.
    pub(crate) fn umbenannt<F: Ebene>(
        &self,
        neu: &impl Fn(GroesseId<E>) -> Option<GroesseId<F>>,
        wahl: &impl Fn(AuswahlId<E>) -> Option<AuswahlId<F>>,
    ) -> Option<Inhalt<F>> {
        let liste = |l: &[GroesseId<E>]| l.iter().map(|g| neu(*g)).collect::<Option<Vec<_>>>();
        Some(match self {
            Self::Abhaengigkeit { ports } => Inhalt::Abhaengigkeit {
                ports: liste(ports)?,
            },
            Self::Richtung { links, rechts } => Inhalt::Richtung {
                links: liste(links)?,
                rechts: liste(rechts)?,
            },
            Self::Staerke { ports } => Inhalt::Staerke {
                ports: ports
                    .iter()
                    .map(|p| {
                        Some(StaerkePort {
                            groesse: neu(p.groesse)?,
                            exponent: p.exponent,
                        })
                    })
                    .collect::<Option<Vec<_>>>()?,
            },
            Self::Gleichung { links, rechts } => Inhalt::Gleichung {
                links: links.umbenannt(neu)?,
                rechts: rechts.umbenannt(neu)?,
            },
            Self::Ungleichung { links, rechts } => Inhalt::Ungleichung {
                links: links.umbenannt(neu)?,
                rechts: rechts.umbenannt(neu)?,
            },
            Self::Faelle(faelle) => Inhalt::Faelle(faelle.umbenannt(neu, wahl)?),
            Self::Kennlinie(kennlinie) => Inhalt::Kennlinie(kennlinie.umbenannt(neu)?),
            Self::Katalogspalte {
                auswahl,
                groesse,
                werte,
            } => Inhalt::Katalogspalte {
                auswahl: wahl(*auswahl)?,
                groesse: neu(*groesse)?,
                werte: Arc::clone(werte),
            },
        })
    }

    /// Alle Größen des Inhalts in der Reihenfolge des Auftretens, mit Doppelten.
    fn alle_ports(&self) -> Vec<GroesseId<E>> {
        match self {
            Self::Abhaengigkeit { ports } => ports.clone(),
            Self::Richtung { links, rechts } => links.iter().chain(rechts).copied().collect(),
            Self::Staerke { ports } => ports.iter().map(|p| p.groesse).collect(),
            Self::Gleichung { links, rechts } | Self::Ungleichung { links, rechts } => {
                let mut menge = BTreeSet::new();
                links.sammle(&mut menge);
                rechts.sammle(&mut menge);
                menge.into_iter().collect()
            }
            Self::Faelle(faelle) => faelle.groessen(),
            Self::Kennlinie(kennlinie) => vec![kennlinie.y(), kennlinie.x()],
            Self::Katalogspalte { groesse, .. } => vec![*groesse],
        }
    }

    /// Die Ports des Inhalts, aufsteigend und ohne Doppelte.
    #[must_use]
    pub fn ports(&self) -> Vec<GroesseId<E>> {
        let mut ports = self.alle_ports();
        ports.sort_unstable();
        ports.dedup();
        ports
    }
}

/// Ein Block des Modells: ein Name und genau ein Inhalt. Die Ports folgen aus dem Inhalt.
#[derive(Debug, Clone, PartialEq)]
pub struct Block<E: Ebene = Modellebene> {
    name: String,
    inhalt: Inhalt<E>,
}

impl<E: Ebene> Block<E> {
    /// Name, im Modell eindeutig.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Inhalt des Blocks.
    #[must_use]
    pub fn inhalt(&self) -> &Inhalt<E> {
        &self.inhalt
    }

    /// Ports des Blocks, aufsteigend und ohne Doppelte.
    #[must_use]
    pub fn ports(&self) -> Vec<GroesseId<E>> {
        self.inhalt.ports()
    }

    /// Wissensform des Blocks.
    #[must_use]
    pub fn wissensform(&self) -> Wissensform {
        self.inhalt.wissensform()
    }
}

/// Ein benannter Satz von Werten für einige Größen.
#[derive(Debug, Clone, PartialEq)]
pub struct Punkt<E: Ebene = Modellebene> {
    name: String,
    werte: Vec<(GroesseId<E>, f64)>,
    wahlen: Vec<(AuswahlId<E>, usize)>,
}

impl<E: Ebene> Punkt<E> {
    /// Name, im Modell eindeutig.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Werte des Punkts in der Reihenfolge der Angabe, jede Größe höchstens einmal, alle endlich.
    #[must_use]
    pub fn werte(&self) -> &[(GroesseId<E>, f64)] {
        &self.werte
    }

    /// Wert einer Größe in diesem Punkt.
    #[must_use]
    pub fn wert(&self, groesse: GroesseId<E>) -> Option<f64> {
        self.werte
            .iter()
            .find(|(g, _)| *g == groesse)
            .map(|(_, w)| *w)
    }

    /// Gewählte Zeilen (nach Nummer in der Auswahl) in der Reihenfolge der Angabe, jede
    /// Auswahl höchstens einmal.
    #[must_use]
    pub fn wahlen(&self) -> &[(AuswahlId<E>, usize)] {
        &self.wahlen
    }

    /// Gewählte Zeile einer Auswahl in diesem Punkt.
    #[must_use]
    pub fn wahl(&self, auswahl: AuswahlId<E>) -> Option<usize> {
        self.wahlen
            .iter()
            .find(|(a, _)| *a == auswahl)
            .map(|(_, z)| *z)
    }
}

/// Eine Auswahl: eine Größe ohne Zahl, deren Wert einer ihrer Zeilennamen ist.
#[derive(Debug, Clone, PartialEq)]
pub struct Auswahl {
    name: String,
    zeilen: Arc<[String]>,
}

impl Auswahl {
    /// Name, im Modell eindeutig und verschieden von allen Größen; in einem Teil der Pfad.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Zeilennamen in der Reihenfolge der Angabe, eindeutig, mindestens einer.
    #[must_use]
    pub fn zeilen(&self) -> &[String] {
        &self.zeilen
    }

    /// Nummer einer Zeile nach ihrem Namen.
    #[must_use]
    pub fn zeile(&self, name: &str) -> Option<usize> {
        let name = gefaltet(name.trim());
        self.zeilen.iter().position(|z| *z == name)
    }

    /// Name einer Zeile nach ihrer Nummer.
    #[must_use]
    pub fn zeilenname(&self, zeile: usize) -> Option<&str> {
        self.zeilen.get(zeile).map(String::as_str)
    }
}

/// Eine gewählte Zeile einer Auswahl.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Zeilenwahl<E: Ebene = Modellebene> {
    /// Die Auswahl.
    pub auswahl: AuswahlId<E>,
    /// Nummer der gewählten Zeile, ab 0.
    pub zeile: usize,
}

/// Ein Katalog: eine Auswahl und je Spaltengröße ein Block
/// ([`Inhalt::Katalogspalte`]), der sie auf den Wert der gewählten Zeile setzt.
#[derive(Debug, Clone, PartialEq)]
pub struct Katalog<E: Ebene = Modellebene> {
    auswahl: AuswahlId<E>,
    spalten: Vec<(GroesseId<E>, BlockId<E>)>,
    /// Je Spalte die Einheit im Kopf (`Re [MPa]`), wie sie dasteht; `None` ohne.
    einheiten: Vec<Option<Arc<str>>>,
    /// Je Spalte die Streuung ihrer Zellen (`210±5`), eine je Zeile; leer ohne Streuung.
    streuungen: Vec<Vec<Option<Streuart>>>,
    /// Je Spalte, in welchen Zeilen die Zelle die Größe frei lässt (`-`, `12..40`,
    /// `from (1, 2)`) und mit welchen Grenzen; leer ohne freie Zelle.
    freigaben: Vec<Vec<Option<Freigabe>>>,
    /// Je Spalte mit freien Zellen die Nennwerte ihrer streuenden Zellen (die Zelle selbst
    /// ist dort ein Fall der Spalte, kein Wert); leer sonst.
    nennwerte: Vec<Vec<Option<f64>>>,
}

/// Was eine freie Zelle der Größe in dieser Zeile lässt: Grenzen oder eine Reihe zulässiger
/// Werte, in der Einheit der Spaltengröße. Leer (`-`) heißt: die Größe ist frei, wie ihr Kopf
/// es erklärt.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Freigabe {
    /// Untere Grenze, wenn die Zelle eine nennt.
    pub von: Option<f64>,
    /// Obere Grenze, wenn die Zelle eine nennt.
    pub bis: Option<f64>,
    /// Die zulässigen Werte einer Reihe `from (…)`; leer ohne Reihe.
    pub reihe: Vec<f64>,
}

impl Freigabe {
    /// Ob die Zelle nichts einschränkt (`-`).
    #[must_use]
    pub fn ist_leer(&self) -> bool {
        self.von.is_none() && self.bis.is_none() && self.reihe.is_empty()
    }

    /// Ob `wert` in den Grenzen und, mit Reihe, in ihr liegt.
    #[must_use]
    pub fn laesst(&self, wert: f64) -> bool {
        let eps = 1e-9 * wert.abs().max(1.0);
        self.von.is_none_or(|v| wert >= v - eps)
            && self.bis.is_none_or(|b| wert <= b + eps)
            && (self.reihe.is_empty() || self.reihe.iter().any(|r| (r - wert).abs() <= eps))
    }
}

/// Die Streuung einer Zelle einer Zahlspalte: `210±5` oder `210±2%`. Die Abweichung steht
/// in der Einheit der Spaltengröße.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Streuart {
    /// Eine feste Abweichung nach oben und unten.
    Absolut(f64),
    /// Eine Abweichung in Prozent vom Wert der Zelle.
    Prozent(f64),
}

impl Streuart {
    /// Die Abweichung zum Wert `wert` (immer nicht negativ).
    #[must_use]
    pub fn abweichung(self, wert: f64) -> f64 {
        match self {
            Self::Absolut(d) => d,
            Self::Prozent(p) => (wert * p / 100.0).abs(),
        }
    }
}

impl<E: Ebene> Katalog<E> {
    /// Der Nennwert einer streuenden Zelle in einer Spalte mit freien Zellen.
    #[must_use]
    pub fn nennwert(&self, spalte: usize, zeile: usize) -> Option<f64> {
        self.nennwerte.get(spalte)?.get(zeile).copied().flatten()
    }

    /// Die Streuung der Zelle der Spalte `spalte` in Zeile `zeile`; `None` ohne.
    #[must_use]
    pub fn streuung(&self, spalte: usize, zeile: usize) -> Option<Streuart> {
        self.streuungen.get(spalte)?.get(zeile).copied().flatten()
    }

    /// Was die freie Zelle der Spalte `spalte` in Zeile `zeile` der Größe lässt; `None`, wenn
    /// die Zelle die Größe setzt.
    #[must_use]
    pub fn freigabe(&self, spalte: usize, zeile: usize) -> Option<&Freigabe> {
        self.freigaben.get(spalte)?.get(zeile)?.as_ref()
    }

    /// Die Spanne `wert ± Abweichung` der Zelle in Zeile `zeile` der Spalte der Größe
    /// `groesse` bei dem Nennwert `wert`; `None` ohne Streuung.
    #[must_use]
    pub fn spanne(&self, groesse: GroesseId<E>, zeile: usize, wert: f64) -> Option<(f64, f64)> {
        let spalte = self.spalten.iter().position(|(g, _)| *g == groesse)?;
        let d = self.streuung(spalte, zeile)?.abweichung(wert);
        Some((wert - d, wert + d))
    }

    /// Die Auswahl des Katalogs; ihr Name ist der Name des Katalogs.
    #[must_use]
    pub fn auswahl(&self) -> AuswahlId<E> {
        self.auswahl
    }

    /// Je Spalte die Größe und ihr Block, in der Reihenfolge der Angabe.
    #[must_use]
    pub fn spalten(&self) -> &[(GroesseId<E>, BlockId<E>)] {
        &self.spalten
    }

    /// Die Einheit im Kopf der Spalte an Stelle `spalte` (`Re [MPa]`), wie sie dasteht;
    /// `None` ohne Einheit im Kopf: Dann stehen die blanken Zahlen in der Einheit der
    /// Größe. Die Werte der Spalte im Modell stehen immer in der Einheit der Größe.
    #[must_use]
    pub fn spalteneinheit(&self, spalte: usize) -> Option<&str> {
        self.einheiten.get(spalte).and_then(Option::as_deref)
    }
}

/// Wie eine Größe Spalte einer Variantentabelle ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zellenart {
    /// Alle Zellen sind Zahlen: Die gewählte Zeile legt die Größe fest.
    Zahl,
    /// Mindestens eine Zelle ist eine Formel: Die gewählte Zeile gibt eine Gleichung.
    Formel,
}

/// Name des Blocks einer Katalogspalte: `Katalog (spalte)`. Kein gültiger Größenname und
/// ohne Punkt, also nicht mit einem Pfad zu verwechseln.
#[must_use]
pub fn katalogspalte_name(katalog: &str, spalte: &str) -> String {
    format!("{katalog} ({spalte})")
}

/// Die Zellen einer Spalte einer Variantentabelle, eine je Zeile.
#[derive(Debug, Clone, PartialEq)]
pub enum Spalteninhalt {
    /// Nur Zahlen, in der Einheit der Spaltengröße.
    Werte(Vec<f64>),
    /// Formeln über Größen des Modells (eine Zahl ist auch eine Formel).
    Formeln(Vec<Ausdruck>),
    /// Formeln, Zahlen und freie Zellen: Eine Zeile ohne Formel (`None`) lässt die Größe frei;
    /// für sie gilt kein Fall, die Größe ist dort eine gewöhnliche Größe.
    MitLuecken(Vec<Option<Ausdruck>>),
}

impl Spalteninhalt {
    /// Die Zahl der Zellen.
    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            Self::Werte(w) => w.len(),
            Self::Formeln(f) => f.len(),
            Self::MitLuecken(f) => f.len(),
        }
    }

    /// Ob die Spalte keine Zelle hat.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Ein Skizzenplatz im Kopf einer Variantentabelle (`variants Form: sketch Profil "…"`): Die
/// Zelle jeder Zeile nennt eine Skizze, der Platz meint in Formeln die Skizze der gewählten
/// Zeile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skizzenplatz<E: Ebene = Modellebene> {
    auswahl: AuswahlId<E>,
    name: String,
    beschreibung: String,
    /// Die Stelle des Platzes im Kopf, ab 0, unter allen Spalten.
    stelle: usize,
    /// Je Zeile der Tabelle der Name der Skizze, wie er in der Zelle steht.
    skizzen: Vec<String>,
    /// Die Blöcke, die der Platz in Fälle je Zeile aufgelöst hat.
    bloecke: Vec<BlockId<E>>,
}

impl<E: Ebene> Skizzenplatz<E> {
    /// Die Tabelle, in deren Kopf der Platz steht.
    #[must_use]
    pub fn auswahl(&self) -> AuswahlId<E> {
        self.auswahl
    }

    /// Der Name des Platzes.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Die Beschreibung des Platzes, leer ohne.
    #[must_use]
    pub fn beschreibung(&self) -> &str {
        &self.beschreibung
    }

    /// Die Stelle des Platzes im Kopf, ab 0, unter allen Spalten.
    #[must_use]
    pub fn stelle(&self) -> usize {
        self.stelle
    }

    /// Je Zeile der Tabelle die Skizze.
    #[must_use]
    pub fn skizzen(&self) -> &[String] {
        &self.skizzen
    }

    /// Die Blöcke, die der Platz in Fälle je Zeile aufgelöst hat.
    #[must_use]
    pub fn bloecke(&self) -> &[BlockId<E>] {
        &self.bloecke
    }
}

/// Eine Tabelle als Spalte einer anderen: Die Zeile der äußeren Tabelle legt die Zeile der
/// inneren fest (`variants Ausführung: Form, Werkstoff` mit Zellen `Rohr, S355`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kette<E: Ebene = Modellebene> {
    aussen: AuswahlId<E>,
    innen: AuswahlId<E>,
    /// Die Stelle der Spalte im Kopf der äußeren Tabelle, ab 0, unter allen Spalten.
    stelle: usize,
    /// Je Zeile der äußeren Tabelle die Zeile der inneren.
    zeilen: Arc<[usize]>,
}

impl<E: Ebene> Kette<E> {
    /// Die äußere Tabelle, deren Zeile wählt.
    #[must_use]
    pub fn aussen(&self) -> AuswahlId<E> {
        self.aussen
    }

    /// Die innere Tabelle, die Spalte der äußeren ist.
    #[must_use]
    pub fn innen(&self) -> AuswahlId<E> {
        self.innen
    }

    /// Die Stelle der Spalte im Kopf der äußeren Tabelle, ab 0, unter allen ihren Spalten
    /// (Größen und Tabellen).
    #[must_use]
    pub fn stelle(&self) -> usize {
        self.stelle
    }

    /// Je Zeile der äußeren Tabelle die Nummer der Zeile der inneren.
    #[must_use]
    pub fn zeilen(&self) -> &[usize] {
        &self.zeilen
    }
}

/// Ein Wert einer Datenreihe, wahlweise mit eigener Unschärfe.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zelle {
    wert: f64,
    unschaerfe: Option<f64>,
}

impl Zelle {
    /// Zelle mit Wert und wahlweise eigener Unschärfe (absolute halbe Breite).
    /// Geprüft wird beim Anlegen der Zeile im [`ModellBauer`].
    #[must_use]
    pub fn neu(wert: f64, unschaerfe: Option<f64>) -> Self {
        Self { wert, unschaerfe }
    }

    /// Der Wert, positiv und endlich.
    #[must_use]
    pub fn wert(&self) -> f64 {
        self.wert
    }

    /// Die eigene Unschärfe der Zelle, ohne die der Spalte.
    #[must_use]
    pub fn eigene_unschaerfe(&self) -> Option<f64> {
        self.unschaerfe
    }
}

/// Eine Datenreihe: Spalten (Größen des Modells) und Zeilen mit je einem Wert pro Spalte.
#[derive(Debug, Clone, PartialEq)]
pub struct Datenreihe<E: Ebene = Modellebene> {
    name: String,
    spalten: Vec<GroesseId<E>>,
    unschaerfe: Vec<Option<f64>>,
    unschaerfe_gesetzt: bool,
    zellen: Vec<Zelle>,
}

impl<E: Ebene> Datenreihe<E> {
    /// Name, im Modell eindeutig.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Die Spalten, jede Größe höchstens einmal, mindestens eine.
    #[must_use]
    pub fn spalten(&self) -> &[GroesseId<E>] {
        &self.spalten
    }

    /// Unschärfe je Spalte (absolute halbe Breite), `None` ohne Angabe.
    #[must_use]
    pub fn spalten_unschaerfe(&self) -> &[Option<f64>] {
        &self.unschaerfe
    }

    /// Stelle der Spalte einer Größe.
    #[must_use]
    pub fn spalte(&self, groesse: GroesseId<E>) -> Option<usize> {
        self.spalten.iter().position(|g| *g == groesse)
    }

    /// Anzahl der Zeilen.
    #[must_use]
    pub fn zeilenzahl(&self) -> usize {
        self.zellen.len() / self.spalten.len().max(1)
    }

    /// Die Zeilen in der Reihenfolge der Angabe, jede mit genau einer Zelle je Spalte.
    #[must_use]
    pub fn zeilen(&self) -> impl ExactSizeIterator<Item = &[Zelle]> {
        self.zellen.chunks_exact(self.spalten.len().max(1))
    }

    /// Wirksame Unschärfe einer Zelle in der Spalte an Stelle `spalte`:
    /// ihre eigene, sonst die der Spalte.
    #[must_use]
    pub fn unschaerfe(&self, spalte: usize, zelle: &Zelle) -> Option<f64> {
        zelle
            .unschaerfe
            .or_else(|| self.unschaerfe.get(spalte).copied().flatten())
    }
}

/// Fehler beim Aufbau eines Modells.
#[derive(Debug, Clone, PartialEq)]
pub enum ModellFehler {
    /// Ein Name ist leer oder enthält unerlaubte Zeichen.
    UngueltigerName {
        /// Der Name.
        name: String,
    },
    /// Ein Name enthält ein kombinierendes Zeichen (U+0300 bis U+036F), etwa `u` mit
    /// nachgestelltem Trema statt `ü`.
    ZusammengesetztesZeichen {
        /// Der Name.
        name: String,
    },
    /// Der Name ist in Formeln eine Konstante (`pi`, `π`) und kann keine Größe benennen.
    ReservierterName {
        /// Der Name.
        name: String,
    },
    /// Eine Größe dieses Namens ist schon angelegt.
    DoppelteGroesse {
        /// Der Name.
        name: String,
    },
    /// Ein Block dieses Namens ist schon angelegt.
    DoppelterBlock {
        /// Der Name.
        name: String,
    },
    /// Ein Punkt dieses Namens ist schon angelegt.
    DoppelterPunkt {
        /// Der Name.
        name: String,
    },
    /// Eine Kennung gehört nicht zu diesem Modell.
    FremdeKennung {
        /// Die Kennung.
        groesse: GroesseId,
    },
    /// Ein Block hat keine Größe.
    LeererBlock {
        /// Name des Blocks.
        name: String,
    },
    /// Eine Größe steht in einem Block mehrfach in den Ports.
    DoppelterPort {
        /// Name des Blocks.
        block: String,
        /// Name der Größe.
        groesse: String,
    },
    /// Ein Bereich hat die untere Grenze über der oberen.
    BereichVerkehrt {
        /// Untere Grenze.
        untere: f64,
        /// Obere Grenze.
        obere: f64,
    },
    /// Eine Zahl ist nicht endlich.
    NichtEndlich,
    /// Ein Punkt nennt dieselbe Größe mehrfach.
    DoppelterPunktwert {
        /// Name des Punkts.
        punkt: String,
        /// Name der Größe.
        groesse: String,
    },
    /// Mehr Einträge, als eine Kennung fassen kann.
    ZuVieleEintraege,
    /// Ein Teil bringt eine geteilte Laufgröße mit, aber ihr Name ist hier schon eine andere
    /// Größe.
    LaufNameBelegt {
        /// Der Name.
        name: String,
        /// Die Datei, die die geteilte Laufgröße anbietet.
        datei: String,
    },
    /// Beim Einsetzen eines Teils ist die geteilte Laufgröße außen nicht angelegt (innerer
    /// Fehler des Lesers).
    LaufAussenFehlt {
        /// Die Laufgröße.
        name: String,
    },
    /// Eine Datenreihe dieses Namens ist schon angelegt.
    DoppelteDatenreihe {
        /// Der Name.
        name: String,
    },
    /// Eine Datenreihe hat keine Spalte.
    DatenreiheOhneSpalte {
        /// Name der Datenreihe.
        name: String,
    },
    /// Eine Datenreihe nennt eine Größe mehrfach als Spalte.
    DoppelteSpalte {
        /// Name der Datenreihe.
        reihe: String,
        /// Name der Größe.
        groesse: String,
    },
    /// Eine Kennung einer Datenreihe gehört nicht zu diesem Modell.
    FremdeDatenreihe {
        /// Die Kennung.
        reihe: DatenreiheId,
    },
    /// Eine Zeile oder Unschärfe-Angabe hat nicht so viele Werte, wie die Reihe Spalten hat.
    FalscheWertezahl {
        /// Name der Datenreihe.
        reihe: String,
        /// Zahl der Spalten.
        erwartet: usize,
        /// Zahl der Werte.
        gefunden: usize,
    },
    /// Ein Wert oder eine Unschärfe einer Datenreihe ist null oder negativ.
    DatenNichtPositiv {
        /// Name der Datenreihe.
        reihe: String,
        /// Der Wert.
        wert: f64,
    },
    /// Eine Datenreihe hat schon eine Unschärfe je Spalte.
    DoppelteUnschaerfe {
        /// Name der Datenreihe.
        reihe: String,
    },
    /// Ein Stärke-Block enthält eine Größe mit Vorzeichen; ein Potenzgesetz verbindet nur
    /// positive Größen.
    StaerkeMitVorzeichen {
        /// Name des Blocks.
        block: String,
        /// Name der Größe.
        groesse: String,
    },
    /// Eine Größe mit ganzen Zahlen hat keinen Bereich.
    GanzOhneBereich {
        /// Name der Größe.
        groesse: String,
    },
    /// Die Wertemenge einer Größe ist leer: eine leere Liste oder ein Bereich ohne ganze Zahl.
    MengeLeer {
        /// Name der Größe.
        groesse: String,
    },
    /// Die Liste einer Größe steigt nicht streng.
    ListeNichtSteigend {
        /// Name der Größe.
        groesse: String,
        /// Der Wert, der nicht über dem davor liegt.
        wert: f64,
        /// Der Wert davor.
        vorher: f64,
    },
    /// Ein Wert der Liste einer Größe liegt nicht in ihrem Bereich.
    ListeAusserhalbBereich {
        /// Name der Größe.
        groesse: String,
        /// Der Wert.
        wert: f64,
    },
    /// Eine Auswahl dieses Namens ist schon angelegt, oder eine Größe heißt so.
    DoppelteAuswahl {
        /// Der Name.
        name: String,
    },
    /// Eine Auswahl oder ein Katalog hat keine Zeile.
    AuswahlOhneZeile {
        /// Name der Auswahl.
        name: String,
    },
    /// Eine Auswahl oder ein Katalog nennt einen Zeilennamen mehrfach.
    DoppelteZeile {
        /// Name der Auswahl.
        auswahl: String,
        /// Der Zeilenname.
        zeile: String,
    },
    /// Ein Zeilenname ist kein gültiger Name ([`crate::zeilenname::ist_zeilenname`]): leer,
    /// mit Anführungszeichen, Zeilenumbruch oder kombinierendem Zeichen.
    UngueltigeZeile {
        /// Name der Auswahl.
        auswahl: String,
        /// Der Zeilenname.
        zeile: String,
    },
    /// Ein Katalog hat keine Spalte.
    KatalogOhneSpalte {
        /// Name des Katalogs.
        name: String,
    },
    /// Ein Katalog nennt eine Größe mehrfach als Spalte.
    DoppelteKatalogspalte {
        /// Name des Katalogs.
        katalog: String,
        /// Name der Größe.
        groesse: String,
    },
    /// Eine Zeile eines Katalogs hat nicht so viele Werte, wie der Katalog Spalten hat.
    KatalogzeileUnvollstaendig {
        /// Name des Katalogs.
        katalog: String,
        /// Der Zeilenname.
        zeile: String,
        /// Zahl der Spalten.
        erwartet: usize,
        /// Zahl der Werte.
        gefunden: usize,
    },
    /// Eine Kennung einer Auswahl gehört nicht zu diesem Modell.
    FremdeAuswahl {
        /// Die Kennung.
        auswahl: AuswahlId,
    },
    /// Ein Punkt wählt eine Zeile, die die Auswahl nicht hat, oder dieselbe Auswahl mehrfach.
    FalscheWahl {
        /// Name des Punkts.
        punkt: String,
        /// Name der Auswahl.
        auswahl: String,
    },
    /// Eine Größe soll Spalte einer Tabelle werden, ist aber schon Spalte einer anderen.
    GroesseSchonSpalte {
        /// Die Größe.
        groesse: String,
        /// Die Tabelle, deren Spalte sie schon ist.
        tabelle: String,
    },
    /// Eine Tabelle soll Spalte einer zweiten Tabelle werden, ist aber schon Spalte einer
    /// anderen.
    TabelleSchonSpalte {
        /// Die innere Tabelle.
        tabelle: String,
        /// Die Tabelle, deren Spalte sie schon ist.
        aussen: String,
    },
    /// Tabellen sind im Kreis Spalten voneinander.
    TabellenKreis {
        /// Eine Tabelle des Kreises.
        tabelle: String,
    },
    /// Ein Punkt wählt die Zeile einer Tabelle, die eine andere Tabelle festlegt.
    BestimmteTabelle {
        /// Die festgelegte Tabelle.
        tabelle: String,
        /// Die Tabelle, deren Zeile sie festlegt.
        durch: String,
    },
    /// Die Einheit einer Größe ist nicht lesbar.
    EinheitUnlesbar {
        /// Name der Größe.
        groesse: String,
        /// Was nicht stimmt.
        fehler: EinheitFehler,
    },
    /// Die Dimensionen einer Formel passen nicht zusammen.
    DimensionUnstimmig {
        /// Name des Blocks.
        block: String,
        /// Name des Falls in einem Fallblock.
        fall: Option<String>,
        /// Was nicht passt.
        unstimmigkeit: Box<Unstimmigkeit>,
    },
    /// Laufgrößen und Verläufe (`domain`, `quantity w(x)`, `der(w)` …) passen nicht.
    Feld(Box<crate::feld::FeldFehler>),
    /// Eine Skizze lässt sich nicht abtasten (`top(S, x)` …).
    Abtastung(Box<Abtastmeldung>),
}

/// Warum eine Abtastfunktion in einer Formel nicht geht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Abtastmeldung {
    /// Die Funktion mit Argumenten, wie sie dasteht.
    pub ausdruck: String,
    /// Was nicht geht.
    pub fehler: crate::werkzeug::abtasten::Abtastfehler,
}

impl ModellFehler {
    /// Eine Abtastfunktion `ausdruck` geht nicht, weil `fehler`.
    pub(crate) fn abtastung(
        ausdruck: &str,
        fehler: crate::werkzeug::abtasten::Abtastfehler,
    ) -> Self {
        Self::Abtastung(Box::new(Abtastmeldung {
            ausdruck: ausdruck.to_owned(),
            fehler,
        }))
    }
}

impl fmt::Display for ModellFehler {
    #[expect(
        clippy::too_many_lines,
        reason = "eine Meldung je Fall, in zwei Sprachen"
    )]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZusammengesetztesZeichen { name } => schreibe!(
                f,
                "\"{name}\" enthält ein kombinierendes Zeichen; bitte das fertige Zeichen verwenden (z. B. ü statt u mit Trema)",
                "\"{name}\" contains a combining character; please use the precomposed character (e.g. ü instead of u with diaeresis)"
            ),
            Self::UngueltigerName { name } => schreibe!(
                f,
                "\"{name}\" ist kein gültiger Name (Buchstaben, Ziffern, Unterstrich, beginnend mit Buchstabe)",
                "\"{name}\" is not a valid name (letters, digits, underscore, starting with a letter)"
            ),
            Self::ReservierterName { name } => schreibe!(
                f,
                "\"{name}\" ist in Formeln eine Konstante und kann keine Größe benennen; einen anderen Namen wählen, z. B. {name}_1",
                "\"{name}\" is a constant in formulas and cannot name a quantity; choose another name, e.g. {name}_1"
            ),
            Self::DoppelteGroesse { name } => schreibe!(
                f,
                "Größe \"{name}\" ist doppelt angelegt; eine der beiden Zeilen löschen oder umbenennen",
                "quantity \"{name}\" is defined twice; delete or rename one of the two lines"
            ),
            Self::DoppelterBlock { name } => schreibe!(
                f,
                "Block \"{name}\" ist doppelt angelegt; einen der beiden Blöcke umbenennen",
                "block \"{name}\" is defined twice; rename one of the two blocks"
            ),
            Self::DoppelterPunkt { name } => schreibe!(
                f,
                "Punkt \"{name}\" ist doppelt angelegt; einen der beiden Punkte umbenennen",
                "point \"{name}\" is defined twice; rename one of the two points"
            ),
            Self::FremdeKennung { groesse } => {
                schreibe!(
                    f,
                    "Kennung {groesse:?} gehört nicht zu diesem Modell",
                    "id {groesse:?} does not belong to this model"
                )
            }
            Self::LeererBlock { name } => schreibe!(
                f,
                "Block \"{name}\" hat keine Größe; seine Formel nennt mindestens eine, z. B. block {name}: a = 2*b",
                "block \"{name}\" has no quantity; its formula names at least one, e.g. block {name}: a = 2*b"
            ),
            Self::DoppelterPort { block, groesse } => {
                schreibe!(
                    f,
                    "Block \"{block}\" nennt Größe \"{groesse}\" mehrfach; jede Größe nur einmal nennen",
                    "block \"{block}\" names quantity \"{groesse}\" more than once; name each quantity only once"
                )
            }
            Self::BereichVerkehrt { untere, obere } => {
                schreibe!(
                    f,
                    "Bereich {untere}..{obere}: untere Grenze liegt über der oberen; die untere Grenze steht zuerst und ist die kleinere",
                    "range {untere}..{obere}: lower limit is above the upper one; the lower limit comes first and is the smaller one"
                )
            }
            Self::NichtEndlich => schreibe!(f, "Zahl ist nicht endlich", "number is not finite"),
            Self::DoppelterPunktwert { punkt, groesse } => {
                schreibe!(
                    f,
                    "Punkt \"{punkt}\" nennt Größe \"{groesse}\" mehrfach; jede Größe nur einmal nennen",
                    "point \"{punkt}\" names quantity \"{groesse}\" more than once; name each quantity only once"
                )
            }
            Self::LaufNameBelegt { name, datei } => schreibe!(
                f,
                "ein Teil bringt die geteilte Laufgröße \"{name}\" aus \"{datei}\" mit, aber \"{name}\" ist hier schon eine andere Größe; die eigene umbenennen oder die geteilte unter anderem Namen holen: import \"{datei}\": {name} as {name}2",
                "a part brings the shared domain \"{name}\" from \"{datei}\", but \"{name}\" is already another quantity here; rename yours or import the shared one under another name: import \"{datei}\": {name} as {name}2"
            ),
            Self::LaufAussenFehlt { name } => schreibe!(
                f,
                "innerer Fehler: die geteilte Laufgröße \"{name}\" fehlt beim Einsetzen des Teils",
                "internal error: the shared domain \"{name}\" is missing when inserting the part"
            ),
            Self::ZuVieleEintraege => schreibe!(
                f,
                "zu viele Einträge für eine Kennung",
                "too many entries for one id"
            ),
            Self::DoppelteDatenreihe { name } => {
                schreibe!(
                    f,
                    "Datenreihe \"{name}\" ist doppelt angelegt; eine der beiden umbenennen",
                    "data series \"{name}\" is defined twice; rename one of the two"
                )
            }
            Self::DatenreiheOhneSpalte { name } => {
                schreibe!(
                    f,
                    "Datenreihe \"{name}\" hat keine Spalte",
                    "data series \"{name}\" has no column"
                )
            }
            Self::DoppelteSpalte { reihe, groesse } => schreibe!(
                f,
                "Datenreihe \"{reihe}\" nennt Größe \"{groesse}\" mehrfach als Spalte",
                "data series \"{reihe}\" names quantity \"{groesse}\" more than once as a column"
            ),
            Self::FremdeDatenreihe { reihe } => {
                schreibe!(
                    f,
                    "Kennung {reihe:?} gehört nicht zu diesem Modell",
                    "id {reihe:?} does not belong to this model"
                )
            }
            Self::FalscheWertezahl {
                reihe,
                erwartet,
                gefunden,
            } => schreibe!(
                f,
                "Datenreihe \"{reihe}\" hat {erwartet} Spalten, angegeben sind {gefunden} Werte",
                "data series \"{reihe}\" has {erwartet} columns, {gefunden} values are given"
            ),
            Self::DatenNichtPositiv { reihe, wert } => schreibe!(
                f,
                "Datenreihe \"{reihe}\": {wert} ist nicht positiv, Werte und Unschärfen müssen über null liegen",
                "data series \"{reihe}\": {wert} is not positive, values and uncertainties must be above zero"
            ),
            Self::DoppelteUnschaerfe { reihe } => schreibe!(
                f,
                "Datenreihe \"{reihe}\" hat ihre Unschärfe je Spalte schon",
                "data series \"{reihe}\" already has its uncertainty per column"
            ),
            Self::StaerkeMitVorzeichen { block, groesse } => schreibe!(
                f,
                "Block \"{block}\": Größe \"{groesse}\" hat ein Vorzeichen, eine Stärke verbindet nur positive Größen; ihr einen Bereich ab null geben (`0..`)",
                "block \"{block}\": quantity \"{groesse}\" has a sign, a scaling only connects positive quantities; give it a range from zero (`0..`)"
            ),
            Self::GanzOhneBereich { .. }
            | Self::MengeLeer { .. }
            | Self::ListeNichtSteigend { .. }
            | Self::ListeAusserhalbBereich { .. }
            | Self::DoppelteAuswahl { .. }
            | Self::AuswahlOhneZeile { .. }
            | Self::DoppelteZeile { .. }
            | Self::UngueltigeZeile { .. }
            | Self::KatalogOhneSpalte { .. }
            | Self::DoppelteKatalogspalte { .. }
            | Self::KatalogzeileUnvollstaendig { .. }
            | Self::FremdeAuswahl { .. }
            | Self::FalscheWahl { .. }
            | Self::TabelleSchonSpalte { .. }
            | Self::GroesseSchonSpalte { .. }
            | Self::TabellenKreis { .. }
            | Self::BestimmteTabelle { .. }
            | Self::EinheitUnlesbar { .. }
            | Self::DimensionUnstimmig { .. } => self.schreibe_diskret(f),
            Self::Feld(fehler) => write!(f, "{fehler}"),
            Self::Abtastung(m) => write!(f, "{}: {}", m.ausdruck, m.fehler),
        }
    }
}

impl ModellFehler {
    /// Meldungen zu Wertemengen, Auswahlen und Katalogen.
    #[expect(
        clippy::too_many_lines,
        reason = "eine Meldung je Fall, in zwei Sprachen"
    )]
    fn schreibe_diskret(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ModellFehler::GanzOhneBereich { groesse } => schreibe!(
                f,
                "Größe \"{groesse}\" ist ganz und braucht einen Bereich, z. B. 1..8",
                "quantity \"{groesse}\" is integer and needs a range, e.g. 1..8"
            ),
            ModellFehler::MengeLeer { groesse } => {
                schreibe!(
                    f,
                    "Größe \"{groesse}\" hat keinen erlaubten Wert",
                    "quantity \"{groesse}\" has no allowed value"
                )
            }
            ModellFehler::ListeNichtSteigend {
                groesse,
                wert,
                vorher,
            } => schreibe!(
                f,
                "Größe \"{groesse}\": {wert} liegt nicht über {vorher} davor, die Liste muss streng steigen",
                "quantity \"{groesse}\": {wert} is not above {vorher} before it, the list must strictly increase"
            ),
            ModellFehler::ListeAusserhalbBereich { groesse, wert } => schreibe!(
                f,
                "Größe \"{groesse}\": {wert} liegt nicht in ihrem Bereich",
                "quantity \"{groesse}\": {wert} is not within its range"
            ),
            ModellFehler::DoppelteAuswahl { name } => schreibe!(
                f,
                "Variantentabelle \"{name}\" ist doppelt angelegt oder heißt wie eine Größe",
                "variant table \"{name}\" is defined twice or is named like a quantity"
            ),
            ModellFehler::AuswahlOhneZeile { name } => {
                schreibe!(f, "\"{name}\" hat keine Zeile", "\"{name}\" has no row")
            }
            ModellFehler::DoppelteZeile { auswahl, zeile } => {
                schreibe!(
                    f,
                    "\"{auswahl}\" nennt die Zeile \"{zeile}\" mehrfach",
                    "\"{auswahl}\" names the row \"{zeile}\" more than once"
                )
            }
            ModellFehler::UngueltigeZeile { auswahl, zeile } => schreibe!(
                f,
                "\"{auswahl}\": \"{zeile}\" ist kein gültiger Zeilenname ({})",
                "\"{auswahl}\": \"{zeile}\" is not a valid row name ({})",
                crate::zeilenname::regel()
            ),
            ModellFehler::KatalogOhneSpalte { name } => {
                schreibe!(
                    f,
                    "Variantentabelle \"{name}\" hat keine Spalte",
                    "variant table \"{name}\" has no column"
                )
            }
            ModellFehler::DoppelteKatalogspalte { katalog, groesse } => schreibe!(
                f,
                "Variantentabelle \"{katalog}\" nennt Größe \"{groesse}\" mehrfach als Spalte",
                "variant table \"{katalog}\" names quantity \"{groesse}\" more than once as a column"
            ),
            ModellFehler::KatalogzeileUnvollstaendig {
                katalog,
                zeile,
                erwartet,
                gefunden,
            } => schreibe!(
                f,
                "Variantentabelle \"{katalog}\", Zeile \"{zeile}\": {gefunden} Zellen, die Tabelle hat {erwartet} Spalten",
                "variant table \"{katalog}\", row \"{zeile}\": {gefunden} cells, the table has {erwartet} columns"
            ),
            ModellFehler::FremdeAuswahl { auswahl } => {
                schreibe!(
                    f,
                    "Kennung {auswahl:?} gehört nicht zu diesem Modell",
                    "id {auswahl:?} does not belong to this model"
                )
            }
            ModellFehler::FalscheWahl { punkt, auswahl } => schreibe!(
                f,
                "Punkt \"{punkt}\": Wahl für \"{auswahl}\" ist keine Zeile der Tabelle oder doppelt",
                "point \"{punkt}\": row for \"{auswahl}\" is not a row of the table or is duplicated"
            ),
            ModellFehler::TabelleSchonSpalte { tabelle, aussen } => schreibe!(
                f,
                "die Variantentabelle \"{tabelle}\" ist schon Spalte von \"{aussen}\"; eine Tabelle ist Spalte höchstens einer anderen",
                "the variant table \"{tabelle}\" is already a column of \"{aussen}\"; a table is a column of at most one other"
            ),
            ModellFehler::GroesseSchonSpalte { groesse, tabelle } => schreibe!(
                f,
                "die Größe \"{groesse}\" ist schon Spalte von \"{tabelle}\"; eine Größe ist Spalte höchstens einer Tabelle",
                "the quantity \"{groesse}\" is already a column of \"{tabelle}\"; a quantity is a column of at most one table"
            ),
            ModellFehler::TabellenKreis { tabelle } => schreibe!(
                f,
                "die Variantentabelle \"{tabelle}\" ist über ihre Spalten Spalte von sich selbst",
                "the variant table \"{tabelle}\" is, through its columns, a column of itself"
            ),
            ModellFehler::BestimmteTabelle { tabelle, durch } => schreibe!(
                f,
                "die Zeile von \"{tabelle}\" legt \"{durch}\" fest; dort eine Zeile wählen",
                "the row of \"{tabelle}\" is set by \"{durch}\"; choose a row there"
            ),
            ModellFehler::EinheitUnlesbar { groesse, fehler } => {
                schreibe!(
                    f,
                    "Größe \"{groesse}\": {fehler}",
                    "quantity \"{groesse}\": {fehler}"
                )
            }
            ModellFehler::DimensionUnstimmig {
                block,
                fall: Some(fall),
                unstimmigkeit,
            } => schreibe!(
                f,
                "Block \"{block}\", Fall \"{fall}\": {unstimmigkeit}",
                "block \"{block}\", case \"{fall}\": {unstimmigkeit}"
            ),
            ModellFehler::DimensionUnstimmig {
                block,
                fall: None,
                unstimmigkeit,
            } => schreibe!(
                f,
                "Block \"{block}\": {unstimmigkeit}",
                "block \"{block}\": {unstimmigkeit}"
            ),
            // Die übrigen schreibt `fmt` selbst.
            ModellFehler::UngueltigerName { .. }
            | ModellFehler::ZusammengesetztesZeichen { .. }
            | ModellFehler::ReservierterName { .. }
            | ModellFehler::DoppelteGroesse { .. }
            | ModellFehler::DoppelterBlock { .. }
            | ModellFehler::DoppelterPunkt { .. }
            | ModellFehler::FremdeKennung { .. }
            | ModellFehler::LeererBlock { .. }
            | ModellFehler::DoppelterPort { .. }
            | ModellFehler::BereichVerkehrt { .. }
            | ModellFehler::NichtEndlich
            | ModellFehler::DoppelterPunktwert { .. }
            | ModellFehler::ZuVieleEintraege
            | ModellFehler::LaufNameBelegt { .. }
            | ModellFehler::LaufAussenFehlt { .. }
            | ModellFehler::DoppelteDatenreihe { .. }
            | ModellFehler::DatenreiheOhneSpalte { .. }
            | ModellFehler::DoppelteSpalte { .. }
            | ModellFehler::FremdeDatenreihe { .. }
            | ModellFehler::FalscheWertezahl { .. }
            | ModellFehler::DatenNichtPositiv { .. }
            | ModellFehler::DoppelteUnschaerfe { .. }
            | ModellFehler::StaerkeMitVorzeichen { .. }
            | ModellFehler::Feld(_)
            | ModellFehler::Abtastung(_) => Ok(()),
        }
    }
}

impl Error for ModellFehler {}

pub use crate::ausdruck::{DOPPELGAENGER, KONSTANTEN, ist_groessenname};
use crate::ausdruck::{gefaltet, kombinierendes_zeichen};
use crate::zeilenname::ist_zeilenname;

/// Prüft den Namen eines Blocks, Punkts oder einer Datenreihe: nicht leer, ohne
/// kombinierende Zeichen. Leerzeichen und andere Zeichen sind erlaubt.
fn pruefe_name(name: &str) -> Result<(), ModellFehler> {
    if name.is_empty() {
        return Err(ModellFehler::UngueltigerName {
            name: name.to_owned(),
        });
    }
    if kombinierendes_zeichen(name).is_some() {
        return Err(ModellFehler::ZusammengesetztesZeichen {
            name: name.to_owned(),
        });
    }
    Ok(())
}

/// Prüft den Namen einer Größe, die keinem Teil angehört, und gibt ihn gefaltet zurück.
pub(crate) fn pruefe_groessenname(name: &str) -> Result<Cow<'_, str>, ModellFehler> {
    let name = gefaltet(name);
    if kombinierendes_zeichen(&name).is_some() {
        return Err(ModellFehler::ZusammengesetztesZeichen {
            name: name.into_owned(),
        });
    }
    if !ist_groessenname(&name) {
        return Err(ModellFehler::UngueltigerName {
            name: name.into_owned(),
        });
    }
    if KONSTANTEN.contains(&name.as_ref()) {
        return Err(ModellFehler::ReservierterName {
            name: name.into_owned(),
        });
    }
    Ok(name)
}

/// Prüft den Namen eines Blocks und gibt ihn gefaltet zurück.
pub(crate) fn pruefe_blockname(name: &str) -> Result<String, ModellFehler> {
    let name = gefaltet(name.trim()).into_owned();
    pruefe_name(&name)?;
    Ok(name)
}

/// Prüft den Inhalt eines Blocks: mindestens eine Größe, keine doppelt, endliche Exponenten.
/// Nur eine Abhängigkeit darf leer sein (`block B: depends`): ein frisch angelegter Block,
/// dessen Größen und Formel erst noch kommen; er sagt nichts.
/// `name_von` gibt den Namen einer Größe für die Meldung, `None` bei fremder Kennung.
pub(crate) fn pruefe_inhalt<'a>(
    block: &str,
    inhalt: &Inhalt,
    name_von: &dyn Fn(GroesseId) -> Option<&'a str>,
) -> Result<(), ModellFehler> {
    let alle = inhalt.alle_ports();
    if alle.is_empty() && !matches!(inhalt, Inhalt::Abhaengigkeit { .. }) {
        return Err(ModellFehler::LeererBlock {
            name: block.to_owned(),
        });
    }
    let mut gesehen = BTreeSet::new();
    for groesse in alle {
        let name = name_von(groesse).ok_or(ModellFehler::FremdeKennung { groesse })?;
        if !gesehen.insert(groesse) {
            return Err(ModellFehler::DoppelterPort {
                block: block.to_owned(),
                groesse: name.to_owned(),
            });
        }
    }
    if let Inhalt::Staerke { ports } = inhalt
        && ports.iter().any(|p| !p.exponent.is_finite())
    {
        return Err(ModellFehler::NichtEndlich);
    }
    Ok(())
}

/// Prüft, dass die Einheit einer Größe lesbar ist.
pub(crate) fn pruefe_einheit(groesse: &Groesse) -> Result<(), ModellFehler> {
    match einheit::lies(&groesse.einheit) {
        Ok(_) => Ok(()),
        Err(fehler) => Err(ModellFehler::EinheitUnlesbar {
            groesse: groesse.name.clone(),
            fehler,
        }),
    }
}

/// Prüft, dass ein Stärke-Block nur positive Größen verbindet. `groesse_von` gibt die
/// Größe zur Kennung; fremde Kennungen prüft [`pruefe_inhalt`].
pub(crate) fn pruefe_staerke<'a>(
    block: &str,
    inhalt: &Inhalt,
    groesse_von: &dyn Fn(GroesseId) -> Option<&'a Groesse>,
) -> Result<(), ModellFehler> {
    let Inhalt::Staerke { ports } = inhalt else {
        return Ok(());
    };
    for port in ports {
        if let Some(groesse) = groesse_von(port.groesse)
            && groesse.wertart() == Wertart::MitVorzeichen
        {
            return Err(ModellFehler::StaerkeMitVorzeichen {
                block: block.to_owned(),
                groesse: groesse.name().to_owned(),
            });
        }
    }
    Ok(())
}

/// Prüft die Wertemenge einer Größe; eine Liste ohne Bereich gibt ihm ihre Enden (außer
/// ab null).
pub(crate) fn pruefe_wertemenge(groesse: &mut Groesse) -> Result<(), ModellFehler> {
    let name = || groesse.name.clone();
    match &groesse.wertemenge {
        Wertemenge::Stetig => Ok(()),
        Wertemenge::Ganz => {
            let bereich = groesse
                .bereich
                .ok_or_else(|| ModellFehler::GanzOhneBereich { groesse: name() })?;
            if ganze_grenzen(bereich).is_none() {
                return Err(ModellFehler::MengeLeer { groesse: name() });
            }
            Ok(())
        }
        Wertemenge::Liste(werte) => {
            let (Some(&erster), Some(&letzter)) = (werte.first(), werte.last()) else {
                return Err(ModellFehler::MengeLeer { groesse: name() });
            };
            if werte.iter().any(|w| !w.is_finite()) {
                return Err(ModellFehler::NichtEndlich);
            }
            for paar in werte.windows(2) {
                if let [vorher, wert] = *paar
                    && wert <= vorher
                {
                    return Err(ModellFehler::ListeNichtSteigend {
                        groesse: name(),
                        wert,
                        vorher,
                    });
                }
            }
            match groesse.bereich {
                Some(bereich) => {
                    if let Some(&wert) = werte.iter().find(|w| !bereich.enthaelt(**w)) {
                        return Err(ModellFehler::ListeAusserhalbBereich {
                            groesse: name(),
                            wert,
                        });
                    }
                }
                // Eine Liste ab null bleibt frei: Als Bereich `0..` wäre die Null nicht dabei.
                None if erster == 0.0 => {}
                None => groesse.bereich = Some(Bereich::neu(erster, letzter)?),
            }
            Ok(())
        }
    }
}

/// `praefix.name` ohne den Umweg über `format!`.
fn pfadname(praefix: &str, name: &str) -> String {
    let mut pfad = String::with_capacity(praefix.len() + 1 + name.len());
    pfad.push_str(praefix);
    pfad.push('.');
    pfad.push_str(name);
    pfad
}

/// Ursprung eines Eintrags in einem Teil: das innerste Teil und der Name im Baustein.
/// Einträge direkt im Modell haben keinen.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Ursprung<E: Ebene = Modellebene> {
    teil: TeilId<E>,
    name: Arc<str>,
}

/// Woher eine Größe oder ein Block stammt: der Pfad der Teile von außen nach innen und der
/// Name im Baustein. Ohne Teil ist der Pfad leer und der Name der Name im Modell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Herkunft<'m, E: Ebene = Modellebene> {
    pfad: &'m [TeilId<E>],
    name: &'m str,
}

impl<'m, E: Ebene> Herkunft<'m, E> {
    /// Teile von außen nach innen; leer, wenn der Eintrag direkt im Modell steht.
    #[must_use]
    pub fn pfad(&self) -> &'m [TeilId<E>] {
        self.pfad
    }

    /// Das innerste Teil, `None` direkt im Modell.
    #[must_use]
    pub fn teil(&self) -> Option<TeilId<E>> {
        self.pfad.last().copied()
    }

    /// Name im Baustein (ohne Pfad).
    #[must_use]
    pub fn name(&self) -> &'m str {
        self.name
    }
}

/// Eine Verwendung eines Bausteins im Modell, ein Knoten im Baum der Teile.
#[derive(Debug, Clone, PartialEq)]
pub struct TeilKnoten<E: Ebene = Modellebene> {
    name: String,
    baustein: Arc<str>,
    baustein_id: BausteinId,
    pfad: Vec<TeilId<E>>,
    kinder: Vec<TeilId<E>>,
    groessen: Vec<GroesseId<E>>,
    bloecke: Vec<BlockId<E>>,
    gleichgesetzt: Vec<(Arc<str>, GroesseId<E>)>,
    gleichgesetzte_wahlen: Vec<(Arc<str>, AuswahlId<E>)>,
}

impl<E: Ebene> TeilKnoten<E> {
    /// Name des Teils in seinem Sichtbereich, etwa `s1`.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Name des Bausteins, den das Teil verwendet.
    #[must_use]
    pub fn baustein(&self) -> &str {
        &self.baustein
    }

    /// Kennung des Bausteins, den das Teil verwendet, in [`Modell::bausteine`] des
    /// gelesenen Modells (auch für ein Teil in der Beschreibung eines Bausteins).
    #[must_use]
    pub fn baustein_id(&self) -> BausteinId {
        self.baustein_id
    }

    /// Teile von außen nach innen bis einschließlich dieses.
    #[must_use]
    pub fn pfad(&self) -> &[TeilId<E>] {
        &self.pfad
    }

    /// Das umgebende Teil, `None` direkt im Modell.
    #[must_use]
    pub fn eltern(&self) -> Option<TeilId<E>> {
        self.pfad.iter().rev().nth(1).copied()
    }

    /// Teile in diesem Teil, in der Reihenfolge der Datei.
    #[must_use]
    pub fn kinder(&self) -> &[TeilId<E>] {
        &self.kinder
    }

    /// Größen, die das Teil selbst anlegt (ohne die seiner Kinder und ohne gleichgesetzte).
    #[must_use]
    pub fn groessen(&self) -> &[GroesseId<E>] {
        &self.groessen
    }

    /// Blöcke des Teils selbst (ohne die seiner Kinder).
    #[must_use]
    pub fn bloecke(&self) -> &[BlockId<E>] {
        &self.bloecke
    }

    /// Gleichgesetzte Größen: Name im Baustein und die Größe außerhalb, die sie ist.
    #[must_use]
    pub fn gleichgesetzt(&self) -> impl ExactSizeIterator<Item = (&str, GroesseId<E>)> + '_ {
        self.gleichgesetzt.iter().map(|(n, id)| (n.as_ref(), *id))
    }

    /// Gleichgesetzte Auswahlen: Name im Baustein und die Auswahl außerhalb.
    #[must_use]
    pub fn gleichgesetzte_wahlen(
        &self,
    ) -> impl ExactSizeIterator<Item = (&str, AuswahlId<E>)> + '_ {
        self.gleichgesetzte_wahlen
            .iter()
            .map(|(n, id)| (n.as_ref(), *id))
    }
}

/// Ein gelesener Baustein, bereit zum Einsetzen: sein Netz als kleines Modell mit eigenen
/// Kennungen und je Größe und Block das innerste Teil und der Name im Baustein, einmal
/// angelegt und von allen Teilen geteilt.
#[derive(Debug)]
pub(crate) struct Vorlage {
    id: BausteinId,
    name: Arc<str>,
    modell: Modell<Bausteinebene>,
    groessen: Vec<(Option<TeilId<Bausteinebene>>, Arc<str>)>,
    bloecke: Vec<(Option<TeilId<Bausteinebene>>, Arc<str>)>,
}

impl Vorlage {
    /// Vorlage aus dem gelesenen Netz des Bausteins `name` mit der Kennung `id`. `None`,
    /// wenn das Netz nicht als Beschreibung abgelegt werden kann (kommt nicht vor, siehe
    /// [`Modell::als_beschreibung`]).
    pub(crate) fn neu(id: BausteinId, name: &str, modell: Modell) -> Option<Self> {
        let modell = modell.als_beschreibung()?;
        let eintrag = |u: &Option<Ursprung<Bausteinebene>>, eigen: &str| match u {
            Some(u) => (Some(u.teil), Arc::clone(&u.name)),
            None => (None, Arc::from(eigen)),
        };
        let groessen = modell
            .groessen
            .iter()
            .zip(&modell.groesse_ursprung)
            .map(|((_, g), u)| eintrag(u, &g.name))
            .collect();
        let bloecke = modell
            .bloecke
            .iter()
            .zip(&modell.block_ursprung)
            .map(|((_, b), u)| eintrag(u, &b.name))
            .collect();
        Some(Self {
            id,
            name: Arc::from(name),
            modell,
            groessen,
            bloecke,
        })
    }

    /// Kennung des Bausteins.
    pub(crate) fn id(&self) -> BausteinId {
        self.id
    }

    /// Name des Bausteins.
    pub(crate) fn name(&self) -> &Arc<str> {
        &self.name
    }

    /// Das Netz des Bausteins.
    pub(crate) fn modell(&self) -> &Modell<Bausteinebene> {
        &self.modell
    }
}

/// Baut ein [`Modell`] Eintrag für Eintrag und prüft dabei jeden Eintrag.
#[derive(Debug, Default)]
pub struct ModellBauer {
    modell: Modell,
    /// Die gelesenen Skizzen mit ihren inneren Größen, zum Abtasten in Formeln.
    abtastbare: HashMap<String, Abtastskizze>,
}

/// Ein innerer Block einer Abtastfunktion mit Stelle (`top(S, a)`): Er hat keinen Fall
/// außerhalb der Skizze oder in einer Lücke zwischen Konturen.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Abtastblock {
    /// Die Funktion mit Argumenten, wie sie dasteht.
    pub(crate) ausdruck: String,
    /// Name der Skizze.
    pub(crate) skizze: String,
    /// Einheit der Skizze.
    pub(crate) einheit: String,
    /// Ausdehnung der Zeichnung auf der Laufachse.
    pub(crate) von: f64,
    pub(crate) bis: f64,
}

/// Eine Größe, die eine Skizze abtastet (`top(S, z)`, `revolve_area(S, z)`, `max_x(S)` …): für
/// die Oberfläche, die den Verlauf neben der Skizze zeigt ([`Modell::abtastungen`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Abtastung<E: Ebene = Modellebene> {
    /// Die innere Größe, die den Wert (oder den Verlauf) trägt; ihr Name ist die Formel.
    groesse: GroesseId<E>,
    /// Die Funktion (`top`, `cut_y`, `revolve_inertia` …).
    funktion: Abtastart,
    /// Name der Skizze.
    skizze: String,
    /// Die Laufgröße, wenn die Stelle eine ist (dann ist `groesse` ein Verlauf über ihr).
    lauf: Option<GroesseId<E>>,
    /// Der Bezugspunkt der Stelle (Name in der Skizze), wenn einer angegeben ist.
    bezugspunkt: Option<String>,
    /// Seine gezeichnete Lage auf der Laufachse in der Einheit der Skizze.
    bezug_lage: Option<f64>,
    /// Einheit der Zeichnung.
    einheit: String,
    /// Die Grenzen der Abschnitte (Netzpunkte) an der Zeichnung, aufsteigend, in der Einheit
    /// der Skizze, mit der Koordinate des Eckpunkts als Größe, wenn die Grenze ein Punkt ist
    /// (der Lösung entnehmbar; Scheitel von Kreisen haben keine).
    grenzen: Vec<(f64, Option<GroesseId<E>>)>,
    /// Namen der Punkte zu `grenzen` (gleiche Reihenfolge), wo die Grenze ein Punkt ist.
    grenznamen: Vec<Option<String>>,
    /// Eckpunkte, die in der Zeichnung auf einer Grenze lagen und darum in ihr aufgingen.
    zusammenfaelle: Vec<Zusammenfall<E>>,
    /// Bei `ray`: was nach dem Lösen zu prüfen ist.
    strahl: Option<Strahlpruefung<E>>,
    /// Bei den Wegfunktionen (`x_at(S.Weg, s)`): der Name des Wegs in der Skizze.
    weg: Option<String>,
    /// Bei den Wegfunktionen: was nach dem Lösen zu prüfen ist.
    wegpruefung: Option<Wegpruefung<E>>,
}

/// Ein Bogen eines Wegs für die Prüfung nach dem Lösen.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Wegbogen {
    /// Name des Mittelpunkts.
    pub(crate) name: String,
    /// Mittelpunkt, Anfang und Ende des Bogens.
    pub(crate) punkte: [crate::werkzeug::PunktNr; 3],
    /// Öffnungswinkel an der Zeichnung in `(0, 2π)`.
    pub(crate) gezeichnet: f64,
}

/// Was die Wegfunktionen nach dem Lösen prüfen lässt: ob jeder Bogen des Wegs noch so
/// geöffnet ist wie gezeichnet (nicht zwischen kleinem und großem Bogen gewechselt).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Wegpruefung<E: Ebene = Modellebene> {
    /// Die Koordinaten `[x, y]` aller Punkte der Skizze als innere Größen (nach Punktnummer).
    pub(crate) punkte: Vec<Option<[GroesseId<E>; 2]>>,
    /// Die Bögen des Wegs.
    pub(crate) boegen: Vec<Wegbogen>,
}

impl<E: Ebene> Wegpruefung<E> {
    pub(crate) fn auf<F: Ebene>(self) -> Wegpruefung<F> {
        Wegpruefung {
            punkte: self
                .punkte
                .into_iter()
                .map(|p| p.map(|[x, y]| [x.auf(), y.auf()]))
                .collect(),
            boegen: self.boegen,
        }
    }
}

/// Was `ray(S, P, phi)` nach dem Lösen prüfen lässt: ob die Grenzen der Abschnitte in der
/// gezeichneten Reihenfolge liegen und ob der Strahl in jedem Abschnitt eine Kante trifft
/// (der Punkt also noch in der Fläche liegt).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Strahlpruefung<E: Ebene = Modellebene> {
    /// Der Punkt, von dem die Strahlen ausgehen.
    pub(crate) zentrum: crate::werkzeug::PunktNr,
    /// Die Koordinaten `[x, y]` aller Punkte der Skizze als innere Größen (nach Punktnummer).
    pub(crate) punkte: Vec<Option<[GroesseId<E>; 2]>>,
    /// Die zuletzt getroffene Kante je Abschnitt.
    pub(crate) abschnitte: Vec<Option<crate::werkzeug::strahl::Treffer>>,
    /// Bezeichnung der Grenzen (Punktname oder Tangente) für Meldungen.
    pub(crate) namen: Vec<String>,
    /// Kreise und Bögen mit einer Tangente als Grenze: Name der Mitte, Mitte und Randpunkt.
    /// `P` muss außerhalb bleiben.
    pub(crate) kreise: Vec<(String, crate::werkzeug::PunktNr, crate::werkzeug::PunktNr)>,
}

impl<E: Ebene> Strahlpruefung<E> {
    pub(crate) fn auf<F: Ebene>(self) -> Strahlpruefung<F> {
        Strahlpruefung {
            zentrum: self.zentrum,
            punkte: self
                .punkte
                .into_iter()
                .map(|p| p.map(|[x, y]| [x.auf(), y.auf()]))
                .collect(),
            abschnitte: self.abschnitte,
            namen: self.namen,
            kreise: self.kreise,
        }
    }
}

/// Zwei Eckpunkte, die in der Zeichnung auf derselben Stelle der Laufachse lagen und für die
/// Abschnitte der Abtastung eine Grenze sind ([`Abtastung::zusammenfaelle`]). Die Rechnung
/// nimmt die Formel des ersten Punkts; liegen beide nach dem Lösen auseinander, fehlt ein
/// schmaler Abschnitt dazwischen.
#[derive(Debug, Clone, PartialEq)]
pub struct Zusammenfall<E: Ebene = Modellebene> {
    /// Name des Punkts, dessen Koordinate die Grenze setzt.
    erster: String,
    /// Name des Punkts, der in der Zeichnung auf ihr lag.
    zweiter: String,
    /// Koordinate des ersten Punkts auf der Laufachse.
    x_erster: GroesseId<E>,
    /// Koordinate des zweiten Punkts auf der Laufachse.
    x_zweiter: GroesseId<E>,
}

impl<E: Ebene> Zusammenfall<E> {
    /// Name des ersten Punkts.
    #[must_use]
    pub fn erster(&self) -> &str {
        &self.erster
    }
    /// Name des zweiten Punkts.
    #[must_use]
    pub fn zweiter(&self) -> &str {
        &self.zweiter
    }
    /// Die Koordinate des ersten Punkts auf der Laufachse.
    #[must_use]
    pub fn x_erster(&self) -> GroesseId<E> {
        self.x_erster
    }
    /// Die Koordinate des zweiten Punkts auf der Laufachse.
    #[must_use]
    pub fn x_zweiter(&self) -> GroesseId<E> {
        self.x_zweiter
    }
    fn auf<F: Ebene>(self) -> Zusammenfall<F> {
        Zusammenfall {
            erster: self.erster,
            zweiter: self.zweiter,
            x_erster: self.x_erster.auf(),
            x_zweiter: self.x_zweiter.auf(),
        }
    }
}

impl<E: Ebene> Abtastung<E> {
    /// Dieselbe Abtastung auf einer anderen Ebene; nur beim Ablegen einer Vorlage.
    pub(crate) fn auf<F: Ebene>(self) -> Abtastung<F> {
        Abtastung {
            groesse: self.groesse.auf(),
            funktion: self.funktion,
            skizze: self.skizze,
            lauf: self.lauf.map(GroesseId::auf),
            bezugspunkt: self.bezugspunkt,
            bezug_lage: self.bezug_lage,
            einheit: self.einheit,
            grenzen: self
                .grenzen
                .into_iter()
                .map(|(x, g)| (x, g.map(GroesseId::auf)))
                .collect(),
            strahl: self.strahl.map(Strahlpruefung::auf),
            weg: self.weg,
            wegpruefung: self.wegpruefung.map(Wegpruefung::auf),
            grenznamen: self.grenznamen,
            zusammenfaelle: self
                .zusammenfaelle
                .into_iter()
                .map(Zusammenfall::auf)
                .collect(),
        }
    }

    /// Die innere Größe mit dem abgetasteten Wert oder Verlauf.
    #[must_use]
    pub fn groesse(&self) -> GroesseId<E> {
        self.groesse
    }
    /// Die Funktion; ihre Laufachse ist [`Abtastart::laufachse`].
    #[must_use]
    pub fn funktion(&self) -> Abtastart {
        self.funktion
    }
    /// Name der Skizze.
    #[must_use]
    pub fn skizze(&self) -> &str {
        &self.skizze
    }
    /// Bei den Wegfunktionen (`length`, `x_at`, `y_at`, `angle_at`, `curvature_at`) der Name
    /// des Wegs in der Skizze; die Stelle ist dann die Bogenlänge, ihre Grenzen
    /// ([`Self::grenzen`]) sind die Bogenlängen der Wegpunkte an der Zeichnung.
    #[must_use]
    pub fn weg(&self) -> Option<&str> {
        self.weg.as_deref()
    }
    /// Die Bögen des Wegs mit Punktkoordinaten für die Prüfung nach dem Lösen.
    pub(crate) fn wegpruefung(&self) -> Option<&Wegpruefung<E>> {
        self.wegpruefung.as_ref()
    }
    /// Die Laufachse der Skizze, entlang der abgetastet wird.
    #[must_use]
    pub fn achse(&self) -> crate::werkzeug::abtasten::Skizzenachse {
        self.funktion.laufachse()
    }
    /// Die Laufgröße, wenn die Stelle eine ist.
    #[must_use]
    pub fn lauf(&self) -> Option<GroesseId<E>> {
        self.lauf
    }
    /// Der Bezugspunkt, wenn angegeben.
    #[must_use]
    pub fn bezugspunkt(&self) -> Option<&str> {
        self.bezugspunkt.as_deref()
    }
    /// Die gezeichnete Lage des Bezugspunkts auf der Laufachse, in der Einheit der Skizze.
    #[must_use]
    pub fn bezug_lage(&self) -> Option<f64> {
        self.bezug_lage
    }
    /// Einheit der Zeichnung.
    #[must_use]
    pub fn einheit(&self) -> &str {
        &self.einheit
    }
    /// Bei `ray`: die Prüfung nach dem Lösen.
    pub(crate) fn strahl(&self) -> Option<&Strahlpruefung<E>> {
        self.strahl.as_ref()
    }
    /// Die Abschnittsgrenzen: gezeichnete Stelle und, bei Eckpunkten, deren Koordinate als
    /// Größe.
    #[must_use]
    pub fn grenznamen(&self) -> &[Option<String>] {
        &self.grenznamen
    }
    /// Die Grenzen der Abschnitte (siehe `grenznamen` für die Punkte).
    #[must_use]
    pub fn grenzen(&self) -> &[(f64, Option<GroesseId<E>>)] {
        &self.grenzen
    }
    /// Eckpunkte, die in der Zeichnung auf einer Grenze lagen (Absatz: `B` und `C` bei gleichem
    /// `x`) und in ihr aufgingen. Nur mit Stelle (Verlauf); Scheitel von Kreisen sind keine.
    #[must_use]
    pub fn zusammenfaelle(&self) -> &[Zusammenfall<E>] {
        &self.zusammenfaelle
    }
}

/// Eine gelesene Skizze für die Abtastfunktionen (`top(S, x)`): ihre Geometrie und die
/// inneren Größen ihrer Punkte.
#[derive(Debug, Clone)]
pub(crate) struct Abtastskizze {
    /// Die Skizze.
    pub(crate) skizze: crate::werkzeug::Skizze,
    /// Die inneren Größen nach Endung (`B.x`).
    pub(crate) innen: HashMap<String, GroesseId>,
    /// Einheit der Skizze, bei zwei Einheiten die der x-Achse.
    pub(crate) einheit: String,
    /// Die Einheit der y-Achse bei zwei Einheiten.
    pub(crate) einheit_y: Option<String>,
}

impl Abtastskizze {
    /// Die Einheit der Achse, entlang der die Funktion abtastet.
    pub(crate) fn lauf_einheit(&self, art: crate::werkzeug::abtasten::Abtastart) -> &str {
        match &self.einheit_y {
            Some(y) if art.lauf() == crate::werkzeug::skizze::Achse::Y => y,
            _ => &self.einheit,
        }
    }

    /// Die Einheit des Ergebnisses einer Funktion in einer Skizze mit zwei Einheiten: die der
    /// Achse, in der das Ergebnis liegt.
    pub(crate) fn ergebnis_einheit(&self, art: crate::werkzeug::abtasten::Abtastart) -> &str {
        match &self.einheit_y {
            Some(y) if !art.ergebnis_in_x() => y,
            _ => &self.einheit,
        }
    }
}

impl ModellBauer {
    /// Leerer Bauer.
    #[must_use]
    pub fn neu() -> Self {
        Self::default()
    }

    /// Kennung einer schon angelegten Größe.
    #[must_use]
    pub fn groesse_id(&self, name: &str) -> Option<GroesseId> {
        self.modell.groesse_id(name)
    }

    /// Merkt eine Skizze zum Abtasten.
    pub(crate) fn abtastbar(&mut self, name: &str, skizze: Abtastskizze) {
        self.abtastbare.insert(gefaltet(name).into_owned(), skizze);
    }

    /// Legt eine Größe an.
    ///
    /// # Errors
    /// Ungültiger oder doppelter Name, zu viele Größen.
    pub fn groesse(&mut self, mut groesse: Groesse) -> Result<GroesseId, ModellFehler> {
        if let Cow::Owned(name) = pruefe_groessenname(&groesse.name)? {
            groesse.name = name;
        }
        pruefe_einheit(&groesse)?;
        pruefe_wertemenge(&mut groesse)?;
        self.groesse_anlegen(groesse, None)
    }

    /// Die Größe der geteilten Laufgröße `lauf` in diesem Modell: die schon angelegte mit
    /// derselben Herkunft, sonst eine neue unter dem Namen `name`.
    ///
    /// # Errors
    /// Ungültiger oder schon vergebener Name.
    pub(crate) fn geteilter_lauf(
        &mut self,
        lauf: &Arc<crate::feld::GeteilterLauf>,
        name: &str,
    ) -> Result<GroesseId, ModellFehler> {
        if let Some(id) = self.modell.laeufe.geteilt_von(lauf.herkunft()) {
            return Ok(id);
        }
        let id = self
            .groesse(lauf.groesse().umbenannt(name.to_owned()))
            .map_err(|f| match f {
                ModellFehler::DoppelteGroesse { name } => ModellFehler::LaufNameBelegt {
                    name,
                    datei: lauf.herkunft().datei().to_owned(),
                },
                andere => andere,
            })?;
        self.modell
            .laeufe
            .lauf_anlegen(crate::feld::Lauf::neu_geteilt(id, Arc::clone(lauf)))
            .ok_or(ModellFehler::ZuVieleEintraege)?;
        Ok(id)
    }

    /// Legt eine Größe an, deren Name schon geprüft ist (direkt im Modell) oder ein Pfad ist
    /// (in einem Teil).
    fn groesse_anlegen(
        &mut self,
        groesse: Groesse,
        ursprung: Option<Ursprung>,
    ) -> Result<GroesseId, ModellFehler> {
        let id = GroesseId::aus_nummer(self.modell.groessen.len())
            .ok_or(ModellFehler::ZuVieleEintraege)?;
        if !self.modell.auswahl_namen.is_empty()
            && self.modell.auswahl_namen.contains_key(&groesse.name)
        {
            return Err(ModellFehler::DoppelteGroesse { name: groesse.name });
        }
        match self.modell.groesse_namen.entry(groesse.name.clone()) {
            Entry::Occupied(_) => return Err(ModellFehler::DoppelteGroesse { name: groesse.name }),
            Entry::Vacant(platz) => platz.insert(id),
        };
        self.modell
            .groessen
            .anhaengen(groesse)
            .ok_or(ModellFehler::ZuVieleEintraege)?;
        if let Some(teil) = ursprung
            .as_ref()
            .and_then(|u| self.modell.teile.get_mut(u.teil))
        {
            teil.groessen.push(id);
        }
        self.modell.groesse_ursprung.push(ursprung);
        Ok(id)
    }

    /// Zweiter Name einer Größe: der Pfad einer gleichgesetzten Größe in einem Teil.
    pub(crate) fn alias(&mut self, name: String, id: GroesseId) -> Result<(), ModellFehler> {
        match self.modell.groesse_namen.entry(name) {
            Entry::Occupied(platz) => Err(ModellFehler::DoppelteGroesse {
                name: platz.key().clone(),
            }),
            Entry::Vacant(platz) => {
                platz.insert(id);
                Ok(())
            }
        }
    }

    /// Setzt den Bereich einer angelegten Größe auf einen schon geprüften Wert.
    pub(crate) fn setze_bereich(&mut self, id: GroesseId, bereich: Bereich) {
        if let Some(groesse) = self.modell.groessen.get_mut(id) {
            groesse.setze_bereich(bereich);
        }
    }

    /// Setzt die Wertemenge einer angelegten Größe auf einen schon geprüften Wert.
    pub(crate) fn setze_wertemenge(&mut self, id: GroesseId, wertemenge: Wertemenge) {
        if let Some(groesse) = self.modell.groessen.get_mut(id) {
            groesse.setze_wertemenge(wertemenge);
        }
    }

    /// Größe zur Kennung.
    pub(crate) fn groesse_von(&self, id: GroesseId) -> Option<&Groesse> {
        self.modell.groessen.get(id)
    }

    /// Legt ein Teil an, unter `eltern` oder direkt im Modell.
    pub(crate) fn teil(
        &mut self,
        name: String,
        (baustein, baustein_id): (Arc<str>, BausteinId),
        eltern: Option<TeilId>,
    ) -> Result<TeilId, ModellFehler> {
        let id =
            TeilId::aus_nummer(self.modell.teile.len()).ok_or(ModellFehler::ZuVieleEintraege)?;
        let mut pfad = match eltern.and_then(|e| self.modell.teile.get(e)) {
            Some(e) => Vec::with_capacity(e.pfad.len() + 1),
            None => Vec::with_capacity(1),
        };
        if let Some(e) = eltern.and_then(|e| self.modell.teile.get(e)) {
            pfad.extend_from_slice(&e.pfad);
        }
        pfad.push(id);
        self.modell
            .teile
            .anhaengen(TeilKnoten {
                name,
                baustein,
                baustein_id,
                pfad,
                kinder: Vec::new(),
                groessen: Vec::new(),
                bloecke: Vec::new(),
                gleichgesetzt: Vec::new(),
                gleichgesetzte_wahlen: Vec::new(),
            })
            .ok_or(ModellFehler::ZuVieleEintraege)?;
        if let Some(e) = eltern.and_then(|e| self.modell.teile.get_mut(e)) {
            e.kinder.push(id);
        }
        Ok(id)
    }

    /// Hält die Stellen der Übergaben des Teils fest: je Paar `innen = außen` der gefaltete
    /// Name innen und die Stelle des Paars im Text.
    pub(crate) fn uebergabestellen(
        &mut self,
        teil: TeilId,
        stellen: Vec<(Arc<str>, crate::textstelle::Stelle)>,
    ) {
        self.modell
            .fundorte
            .setze_uebergaben(teil.nummer(), stellen);
    }

    /// Hält fest, dass die Größe `innen` des Teils die Größe `id` außerhalb ist.
    pub(crate) fn gleichgesetzt(&mut self, teil: TeilId, innen: Arc<str>, id: GroesseId) {
        if let Some(t) = self.modell.teile.get_mut(teil) {
            t.gleichgesetzt.push((innen, id));
        }
    }

    /// Setzt eine Vorlage (das gelesene Netz eines Bausteins) in das schon angelegte Teil
    /// `part` ein. `gebunden` gibt je Größe der Vorlage (nach ihrer Nummer) die Größe
    /// außerhalb, mit der sie gleichgesetzt ist; die übrigen entstehen neu unter dem
    /// Pfadnamen `teil.name`. Blöcke werden nicht neu gelesen, nur umbenannt.
    /// Aufwand linear in der Größe der Vorlage.
    #[expect(
        clippy::too_many_lines,
        reason = "Teile, Größen, Auswahlen, Blöcke, Kataloge"
    )]
    pub(crate) fn setze_ein(
        &mut self,
        vorlage: &Vorlage,
        teil: TeilId,
        praefix: &str,
        gebunden: &[Option<GroesseId>],
        gebunden_wahl: &[Option<AuswahlId>],
    ) -> Result<usize, ModellFehler> {
        let netz = &vorlage.modell;
        // Teile der Vorlage, Eltern vor Kindern.
        let mut teile: Vec<TeilId> = Vec::with_capacity(netz.teile.len());
        for (_, innen) in netz.teile.iter() {
            let eltern = match innen.eltern() {
                Some(e) => teile.get(e.nummer()).copied(),
                None => Some(teil),
            };
            let id = self.teil(
                innen.name.clone(),
                (Arc::clone(&innen.baustein), innen.baustein_id),
                eltern,
            )?;
            teile.push(id);
        }
        // Stelle des einsetzenden Teils: Elemente der Vorlage nennen sie zusätzlich.
        let teil_stelle = self
            .modell
            .fundorte
            .von(Element::Teil(teil))
            .map(|f| f.name);
        let fundort = |element: Element<'_, Bausteinebene>| {
            let alt = netz.fundorte.von(element)?;
            Some(match teil_stelle {
                Some(stelle) => alt.durch(stelle),
                None => alt.clone(),
            })
        };
        for ((lokal, _), ziel) in netz.teile.iter().zip(&teile) {
            if let Some(f) = fundort(Element::Teil(lokal)) {
                self.modell.fundorte.setze(Element::Teil(*ziel), f);
            }
        }
        let ursprung = |(lokal, name): &(Option<TeilId<Bausteinebene>>, Arc<str>)| {
            Some(Ursprung {
                teil: lokal
                    .and_then(|t| teile.get(t.nummer()).copied())
                    .unwrap_or(teil),
                name: Arc::clone(name),
            })
        };
        // Größen: gleichgesetzte übernehmen, übrige neu anlegen.
        let mut neu: Vec<GroesseId> = Vec::with_capacity(netz.groessen.len());
        for ((lokal, groesse), herkunft) in netz.groessen.iter().zip(&vorlage.groessen) {
            if let Some(Some(aussen)) = gebunden.get(lokal.nummer()) {
                neu.push(*aussen);
                // Direkt im Baustein ist der Name im Baustein der Name der Größe.
                let innen = match herkunft {
                    (None, name) => Arc::clone(name),
                    (Some(_), _) => Arc::from(groesse.name.as_str()),
                };
                self.gleichgesetzt(teil, innen, *aussen);
                continue;
            }
            let name = pfadname(praefix, &groesse.name);
            let id = self.groesse_anlegen(groesse.umbenannt(name), ursprung(herkunft))?;
            if let Some(f) = fundort(Element::Groesse(lokal)) {
                self.modell.fundorte.setze(Element::Groesse(id), f);
            }
            neu.push(id);
        }
        // Zweite Namen: Pfade auf gleichgesetzte Größen, auch in inneren Teilen.
        for (name, lokal) in &netz.groesse_namen {
            let eigen = netz.groessen.get(*lokal).is_some_and(|g| &g.name == name)
                && gebunden.get(lokal.nummer()).is_none_or(Option::is_none);
            if let (false, Some(id)) = (eigen, neu.get(lokal.nummer())) {
                self.alias(pfadname(praefix, name), *id)?;
            }
        }
        // Laufgrößen und Verläufe des Bausteins: je Teil eigene.
        if !netz.laeufe.is_empty() {
            let laeufe = netz
                .laeufe
                .umbenannt(&|g: GroesseId<Bausteinebene>| neu.get(g.nummer()).copied())
                .ok_or(ModellFehler::ZuVieleEintraege)?;
            let mut neue_laeufe = Vec::new();
            for (alt, lauf) in laeufe.alle().iter() {
                // Eine geteilte ist schon die Laufgröße außen (`lies_teil` hat sie gebunden).
                let id = match (lauf.geteilt(), self.modell.laeufe.rolle(lauf.groesse())) {
                    (Some(_), Some(crate::feld::Feldrolle::Laufgroesse(aussen))) => aussen,
                    (Some(g), _) => {
                        return Err(ModellFehler::LaufAussenFehlt {
                            name: g.groesse().name().to_owned(),
                        });
                    }
                    (None, _) => self
                        .modell
                        .laeufe
                        .lauf_anlegen(lauf.clone())
                        .ok_or(ModellFehler::ZuVieleEintraege)?,
                };
                neue_laeufe.push((alt, id));
            }
            for (alt, id) in neue_laeufe {
                for feld in laeufe.felder(alt) {
                    self.modell.laeufe.feld_anlegen(feld, id);
                }
            }
        }
        let wahl = self.setze_auswahlen_ein(netz, praefix, gebunden_wahl, teil)?;
        for ((lokal, _), ziel) in netz.auswahlen.iter().zip(&wahl) {
            let eigen = gebunden_wahl
                .get(lokal.nummer())
                .is_none_or(Option::is_none);
            if let (true, Some(f)) = (eigen, fundort(Element::Auswahl(lokal))) {
                self.modell.fundorte.setze(Element::Auswahl(*ziel), f);
            }
        }
        for ((lokal_teil, innen), ziel) in netz.teile.iter().zip(&teile) {
            self.uebergabestellen(
                *ziel,
                netz.fundorte.uebergaben(lokal_teil.nummer()).to_vec(),
            );
            for (name, lokal) in &innen.gleichgesetzt {
                if let Some(id) = neu.get(lokal.nummer()) {
                    self.gleichgesetzt(*ziel, Arc::clone(name), *id);
                }
            }
        }
        // Blöcke: umbenennen. Die Vorlage hat sie geprüft; neu zu prüfen sind sie nur, wenn
        // zwei Größen der Vorlage mit derselben Größe gleichgesetzt sind und so zwei
        // Anschlüsse eines Blocks zusammenfallen können.
        let pruefen = gebunden.iter().flatten().nth(1).is_some() && {
            let mut aussen: Vec<GroesseId> = gebunden.iter().flatten().copied().collect();
            aussen.sort_unstable();
            aussen
                .windows(2)
                .any(|paar| matches!(paar, [a, b] if a == b))
        };
        let mut bloecke: Vec<BlockId> = Vec::with_capacity(netz.bloecke.len());
        for ((lokal, block), herkunft) in netz.bloecke.iter().zip(&vorlage.bloecke) {
            // `neu` und `wahl` haben einen Eintrag je Größe und Auswahl der Vorlage, der
            // Fehler tritt nicht auf.
            let inhalt = block
                .inhalt
                .umbenannt(&|g| neu.get(g.nummer()).copied(), &|a| {
                    wahl.get(a.nummer()).copied()
                })
                .ok_or_else(|| ModellFehler::LeererBlock {
                    name: block.name.clone(),
                })?;
            // Tabellen stehen in den Einheiten innen; eine gleichgesetzte Größe hat die von
            // außen.
            let umrechnung = |innen: GroesseId<Bausteinebene>, aussen: GroesseId| {
                let ohne = einheit::Umrechnung {
                    faktor: 1.0,
                    versatz: 0.0,
                };
                match (netz.groessen.get(innen), self.modell.groessen.get(aussen)) {
                    (Some(i), Some(a)) => i.umrechnung_nach(a).unwrap_or(ohne),
                    _ => ohne,
                }
            };
            let inhalt = match (inhalt, &block.inhalt) {
                (Inhalt::Kennlinie(k), Inhalt::Kennlinie(innen)) => Inhalt::Kennlinie(
                    k.umgerechnet(umrechnung(innen.x(), k.x()), umrechnung(innen.y(), k.y())),
                ),
                (
                    Inhalt::Katalogspalte {
                        auswahl,
                        groesse,
                        werte,
                    },
                    Inhalt::Katalogspalte { groesse: innen, .. },
                ) => {
                    let u = umrechnung(*innen, groesse);
                    Inhalt::Katalogspalte {
                        auswahl,
                        groesse,
                        werte: if u.ist_gleich() {
                            werte
                        } else {
                            werte.iter().map(|w| u.wert(*w)).collect()
                        },
                    }
                }
                (inhalt, _) => inhalt,
            };
            let name = pfadname(praefix, &block.name);
            let id = self.block_anlegen(name, inhalt, ursprung(herkunft), pruefen)?;
            if let Some(f) = fundort(Element::Block(lokal)) {
                self.modell.fundorte.setze(Element::Block(id), f);
            }
            bloecke.push(id);
        }
        for katalog in &netz.kataloge {
            let spalten = katalog
                .spalten
                .iter()
                .filter_map(|(g, b)| Some((*neu.get(g.nummer())?, *bloecke.get(b.nummer())?)))
                .collect();
            if let Some(&auswahl) = wahl.get(katalog.auswahl.nummer()) {
                self.modell.kataloge.push(Katalog {
                    auswahl,
                    spalten,
                    einheiten: katalog.einheiten.clone(),
                    streuungen: katalog.streuungen.clone(),
                    freigaben: katalog.freigaben.clone(),
                    nennwerte: katalog.nennwerte.clone(),
                });
            }
        }
        for kette in &netz.ketten {
            if let (Some(&aussen), Some(&innen)) = (
                wahl.get(kette.aussen.nummer()),
                wahl.get(kette.innen.nummer()),
            ) {
                self.modell.ketten.push(Kette {
                    aussen,
                    innen,
                    stelle: kette.stelle,
                    zeilen: kette.zeilen.clone(),
                });
            }
        }
        for platz in &netz.skizzenplaetze {
            if let Some(&auswahl) = wahl.get(platz.auswahl.nummer()) {
                self.modell.skizzenplaetze.push(Skizzenplatz {
                    auswahl,
                    name: pfadname(praefix, &platz.name),
                    beschreibung: platz.beschreibung.clone(),
                    stelle: platz.stelle,
                    skizzen: platz.skizzen.iter().map(|k| pfadname(praefix, k)).collect(),
                    bloecke: platz
                        .bloecke
                        .iter()
                        .filter_map(|b| bloecke.get(b.nummer()).copied())
                        .collect(),
                });
            }
        }
        // Anschlüsse mit Art und Knoten der Vorlage.
        self.uebernimm_buendel(
            netz,
            praefix,
            &|g| neu.get(g.nummer()).copied(),
            &|t| {
                t.and_then(|t| teile.get(t.nummer()).copied())
                    .unwrap_or(teil)
            },
            &|b| bloecke.get(b.nummer()).copied(),
        )
    }

    /// Auswahlen einer Vorlage: gebundene übernehmen, übrige unter dem Pfadnamen neu
    /// anlegen; dazu Pfade auf gebundene Auswahlen als zweite Namen. Gibt je Auswahl der
    /// Vorlage (nach Nummer) die Auswahl im Modell.
    fn setze_auswahlen_ein(
        &mut self,
        netz: &Modell<Bausteinebene>,
        praefix: &str,
        gebunden_wahl: &[Option<AuswahlId>],
        teil: TeilId,
    ) -> Result<Vec<AuswahlId>, ModellFehler> {
        let mut wahl: Vec<AuswahlId> = Vec::with_capacity(netz.auswahlen.len());
        for (lokal, auswahl) in netz.auswahlen.iter() {
            if let Some(Some(aussen)) = gebunden_wahl.get(lokal.nummer()) {
                wahl.push(*aussen);
                if let Some(t) = self.modell.teile.get_mut(teil) {
                    t.gleichgesetzte_wahlen
                        .push((Arc::from(auswahl.name.as_str()), *aussen));
                }
                continue;
            }
            wahl.push(self.auswahl_anlegen(Auswahl {
                name: pfadname(praefix, &auswahl.name),
                zeilen: Arc::clone(&auswahl.zeilen),
            })?);
        }
        for (name, lokal) in &netz.auswahl_namen {
            let eigen = netz.auswahlen.get(*lokal).is_some_and(|a| &a.name == name)
                && gebunden_wahl
                    .get(lokal.nummer())
                    .is_none_or(Option::is_none);
            if let (false, Some(id)) = (eigen, wahl.get(lokal.nummer())) {
                match self.modell.auswahl_namen.entry(pfadname(praefix, name)) {
                    Entry::Occupied(platz) => {
                        return Err(ModellFehler::DoppelteAuswahl {
                            name: platz.key().clone(),
                        });
                    }
                    Entry::Vacant(platz) => {
                        platz.insert(*id);
                    }
                }
            }
        }
        Ok(wahl)
    }

    fn pruefe_kennung(&self, groesse: GroesseId) -> Result<&Groesse, ModellFehler> {
        self.modell
            .groessen
            .get(groesse)
            .ok_or(ModellFehler::FremdeKennung { groesse })
    }

    /// Legt einen Block an.
    ///
    /// # Errors
    /// Leerer oder doppelter Name, fremde Kennungen, Block ohne Größe,
    /// Größe mehrfach in einer Liste, nicht endlicher Exponent.
    pub fn block(
        &mut self,
        name: impl Into<String>,
        inhalt: Inhalt,
    ) -> Result<BlockId, ModellFehler> {
        let name = pruefe_blockname(&name.into())?;
        self.block_geprueft(name, inhalt)
    }

    /// Wie [`Self::block`] mit schon geprüftem Namen: Zahlen aus Verläufen in Feldblöcken
    /// und laufende Integrale werden innere Größen (siehe `absenken`).
    fn block_geprueft(&mut self, name: String, inhalt: Inhalt) -> Result<BlockId, ModellFehler> {
        pruefe_inhalt(&name, &inhalt, &|g| {
            self.modell.groessen.get(g).map(Groesse::name)
        })?;
        let mut inhalt = self.senke(inhalt)?;
        if !self.modell.laeufe.is_empty() {
            let laeufe = &self.modell.laeufe;
            let groessen = &self.modell.groessen;
            crate::feld::blockart(&inhalt, &|g| laeufe.rolle(g), &|g| {
                groessen
                    .get(g)
                    .map_or_else(|| format!("{g:?}"), |gr| gr.name.clone())
            })
            .map_err(|fehler| {
                ModellFehler::Feld(Box::new(crate::feld::FeldFehler::Typ {
                    block: name.clone(),
                    fehler,
                }))
            })?;
        }
        self.pruefe_dimensionen(&name, &mut inhalt)?;
        self.block_anlegen(name, inhalt, None, false)
    }

    /// Prüft die Dimensionen der Formeln eines Blocks und setzt jede Zahl, die allein einer
    /// Größe allein gegenübersteht, in deren Einheit (siehe [`crate::einheit`]).
    fn pruefe_dimensionen(&self, block: &str, inhalt: &mut Inhalt) -> Result<(), ModellFehler> {
        let groessen = &self.modell.groessen;
        let einheit = |g: GroesseId| groessen.get(g).and_then(Groesse::gelesene_einheit);
        let name = |g: GroesseId| groessen.get(g).map(Groesse::name);
        let laeufe = &self.modell.laeufe;
        let lauf = |g: GroesseId| {
            let l = laeufe.rolle(g)?.lauf();
            laeufe.lauf(l).map(crate::feld::Lauf::groesse)
        };
        let pruefer = einheit::Pruefer {
            einheit: &einheit,
            name: &name,
            lauf: &lauf,
        };
        let fehler = |fall: Option<&str>, unstimmigkeit| ModellFehler::DimensionUnstimmig {
            block: block.to_owned(),
            fall: fall.map(ToOwned::to_owned),
            unstimmigkeit: Box::new(unstimmigkeit),
        };
        match inhalt {
            Inhalt::Gleichung { links, rechts } | Inhalt::Ungleichung { links, rechts } => {
                pruefer
                    .beziehung(links, rechts)
                    .map_err(|u| fehler(None, u))?;
            }
            Inhalt::Faelle(faelle) => {
                for (fall, links, rechts) in faelle.beziehungen_mut() {
                    pruefer
                        .beziehung(links, rechts)
                        .map_err(|u| fehler(Some(fall), u))?;
                }
            }
            // Tabellen stehen in den Einheiten ihrer Größen; die Wissensformen unter dem
            // Verlauf kennen keine Formel.
            Inhalt::Abhaengigkeit { .. }
            | Inhalt::Richtung { .. }
            | Inhalt::Staerke { .. }
            | Inhalt::Kennlinie(_)
            | Inhalt::Katalogspalte { .. } => {}
        }
        Ok(())
    }

    /// Legt einen Block an, dessen Name schon geprüft ist oder ein Pfad ist. Den Inhalt
    /// prüft er nur mit `pruefen`, sonst ist er schon geprüft.
    fn block_anlegen(
        &mut self,
        name: String,
        inhalt: Inhalt,
        ursprung: Option<Ursprung>,
        pruefen: bool,
    ) -> Result<BlockId, ModellFehler> {
        if pruefen {
            pruefe_inhalt(&name, &inhalt, &|g| {
                self.modell.groessen.get(g).map(Groesse::name)
            })?;
        }
        // Auch in Bausteinen: Ein Port kann an eine Größe mit Vorzeichen gebunden sein.
        pruefe_staerke(&name, &inhalt, &|g| self.modell.groessen.get(g))?;
        let id =
            BlockId::aus_nummer(self.modell.bloecke.len()).ok_or(ModellFehler::ZuVieleEintraege)?;
        if self.modell.gruppen_namen.contains_key(&name) {
            return Err(ModellFehler::DoppelterBlock { name });
        }
        match self.modell.block_namen.entry(name.clone()) {
            Entry::Occupied(_) => return Err(ModellFehler::DoppelterBlock { name }),
            Entry::Vacant(platz) => platz.insert(id),
        };
        self.modell
            .bloecke
            .anhaengen(Block { name, inhalt })
            .ok_or(ModellFehler::ZuVieleEintraege)?;
        if let Some(teil) = ursprung
            .as_ref()
            .and_then(|u| self.modell.teile.get_mut(u.teil))
        {
            teil.bloecke.push(id);
        }
        self.modell.block_ursprung.push(ursprung);
        Ok(id)
    }

    /// Legt die innere Größe eines Werkzeugs an: Ihr Name ist ein Pfad `Name.…` und wird
    /// nicht als einfacher Name geprüft.
    pub(crate) fn innengroesse(&mut self, mut groesse: Groesse) -> Result<GroesseId, ModellFehler> {
        groesse.innen = true;
        pruefe_einheit(&groesse)?;
        pruefe_wertemenge(&mut groesse)?;
        self.groesse_anlegen(groesse, None)
    }

    /// Legt einen Block eines Werkzeugs an: Sein Name `Name: …` wird nicht als einfacher
    /// Name geprüft, sein Inhalt und seine Dimensionen schon.
    pub(crate) fn innenblock(
        &mut self,
        name: String,
        inhalt: Inhalt,
    ) -> Result<BlockId, ModellFehler> {
        let mut inhalt = inhalt;
        pruefe_inhalt(&name, &inhalt, &|g| {
            self.modell.groessen.get(g).map(Groesse::name)
        })?;
        self.pruefe_dimensionen(&name, &mut inhalt)?;
        self.block_anlegen(name, inhalt, None, false)
    }

    /// Ob schon ein Werkzeug diesen (gefalteten) Namen trägt.
    pub(crate) fn hat_werkzeug(&self, name: &str) -> bool {
        self.modell.werkzeuge.iter().any(|w| w.kopf.name == name)
    }

    /// Vermerkt den Block einer Größe mit Formel (`quantity A [m^2] = Formel`) mit der
    /// Formel, wie sie dasteht.
    pub(crate) fn formelblock(&mut self, block: BlockId, groesse: GroesseId, formel: &str) {
        self.modell
            .formelbloecke
            .insert(block, (groesse, formel.to_owned()));
    }

    /// Legt eine Gruppe ohne Zeilen an. Ihr Name teilt den Namensraum der Blöcke.
    pub(crate) fn gruppe(&mut self, name: &str) -> Result<GruppenId, ModellFehler> {
        let name = pruefe_blockname(name)?;
        if self.modell.block_namen.contains_key(&name)
            || self.modell.gruppen_namen.contains_key(&name)
        {
            return Err(ModellFehler::DoppelterBlock { name });
        }
        let id = GruppenId::aus_nummer(self.modell.gruppen.len())
            .ok_or(ModellFehler::ZuVieleEintraege)?;
        self.modell
            .gruppen_namen
            .insert(name.clone(), self.modell.gruppen.len());
        self.modell.gruppen.push(Gruppe {
            name,
            zeilen: Vec::new(),
        });
        Ok(id)
    }

    /// Legt die Zeile einer Gruppe als Block `Gruppe: Zeile` an. `zeilenname` ist der Name
    /// der Zeile, wenn sie einen trägt, `anzeige` der Teil des Blocknamens hinter dem
    /// Doppelpunkt.
    pub(crate) fn gruppenblock(
        &mut self,
        gruppe: GruppenId,
        zeilenname: Option<String>,
        anzeige: &str,
        inhalt: Inhalt,
    ) -> Result<BlockId, ModellFehler> {
        let platz = gruppe.nummer();
        let Some(g) = self.modell.gruppen.get(platz) else {
            return Err(ModellFehler::ZuVieleEintraege);
        };
        let name = format!("{}: {}", g.name, gefaltet(anzeige.trim()));
        let kompakt = zeilenname.is_none().then(|| ohne_leerraum(&name));
        if let Some(kompakt) = &kompakt
            && self.modell.block_kompakt.contains_key(kompakt)
        {
            return Err(ModellFehler::DoppelterBlock { name });
        }
        let id = self.block_geprueft(name, inhalt)?;
        if let Some(kompakt) = kompakt {
            self.modell.block_kompakt.insert(kompakt, id);
        }
        if let Some(g) = self.modell.gruppen.get_mut(platz) {
            g.zeilen.push(Gruppenzeile {
                block: id,
                name: zeilenname,
            });
        }
        self.modell.gruppe_je_block.insert(id, platz);
        Ok(id)
    }

    /// Vermerkt ein abgesenktes Werkzeug.
    pub(crate) fn werkzeug(&mut self, eintrag: crate::werkzeug::Werkzeugeintrag) {
        let nr = self.modell.werkzeuge.len();
        for &g in &eintrag.groessen {
            self.modell.werkzeug_je_groesse.insert(g, nr);
        }
        for &b in &eintrag.bloecke {
            self.modell.werkzeug_je_block.insert(b, nr);
        }
        self.modell.werkzeuge.push(eintrag);
    }

    /// Kennung einer schon angelegten Auswahl.
    #[must_use]
    pub fn auswahl_id(&self, name: &str) -> Option<AuswahlId> {
        self.modell.auswahl_id(name)
    }

    /// Auswahl zur Kennung.
    #[must_use]
    pub fn auswahl_von(&self, id: AuswahlId) -> Option<&Auswahl> {
        self.modell.auswahlen.get(id)
    }

    /// Legt eine Auswahl mit ihren Zeilennamen an.
    ///
    /// # Errors
    /// Ungültiger Name, Name einer Größe oder Auswahl, keine Zeile, ungültiger oder
    /// doppelter Zeilenname.
    pub fn auswahl(&mut self, name: &str, zeilen: Vec<String>) -> Result<AuswahlId, ModellFehler> {
        let name = pruefe_groessenname(name)?.into_owned();
        let mut geprueft: Vec<String> = Vec::with_capacity(zeilen.len());
        for zeile in zeilen {
            let zeile = gefaltet(zeile.trim()).into_owned();
            if !ist_zeilenname(&zeile) {
                return Err(ModellFehler::UngueltigeZeile {
                    auswahl: name,
                    zeile,
                });
            }
            if geprueft.contains(&zeile) {
                return Err(ModellFehler::DoppelteZeile {
                    auswahl: name,
                    zeile,
                });
            }
            geprueft.push(zeile);
        }
        if geprueft.is_empty() {
            return Err(ModellFehler::AuswahlOhneZeile { name });
        }
        self.auswahl_anlegen(Auswahl {
            name,
            zeilen: geprueft.into(),
        })
    }

    /// Legt eine geprüfte Auswahl an.
    fn auswahl_anlegen(&mut self, auswahl: Auswahl) -> Result<AuswahlId, ModellFehler> {
        if self.modell.groesse_namen.contains_key(&auswahl.name)
            || self.modell.auswahl_namen.contains_key(&auswahl.name)
        {
            return Err(ModellFehler::DoppelteAuswahl { name: auswahl.name });
        }
        let name = auswahl.name.clone();
        let id = self
            .modell
            .auswahlen
            .anhaengen(auswahl)
            .ok_or(ModellFehler::ZuVieleEintraege)?;
        self.modell.auswahl_namen.insert(name, id);
        Ok(id)
    }

    /// Legt einen Katalog an: die Auswahl `name` mit den Zeilennamen und je Spalte einen
    /// Block `name (spalte)` ([`Inhalt::Katalogspalte`]). `zeilen` gibt je Zeile ihren
    /// Namen und einen Wert je Spalte in der Einheit der Spaltengröße.
    ///
    /// # Errors
    /// Wie [`ModellBauer::auswahl`], dazu keine Spalte, fremde oder doppelte Spalte,
    /// unvollständige Zeile, nicht endlicher Wert.
    pub fn katalog(
        &mut self,
        name: &str,
        spalten: &[GroesseId],
        zeilen: &[(String, Vec<f64>)],
    ) -> Result<AuswahlId, ModellFehler> {
        self.katalog_mit_einheiten(name, spalten, Vec::new(), zeilen)
    }

    /// Wie [`ModellBauer::katalog`], dazu je Spalte die Einheit im Kopf, wie sie dasteht
    /// (nur zum Schreiben; die Werte stehen schon in der Einheit der Größe). Fehlt der
    /// Eintrag einer Spalte, hat sie keine.
    ///
    /// # Errors
    /// Wie [`ModellBauer::katalog`].
    pub fn katalog_mit_einheiten(
        &mut self,
        name: &str,
        spalten: &[GroesseId],
        einheiten: Vec<Option<Arc<str>>>,
        zeilen: &[(String, Vec<f64>)],
    ) -> Result<AuswahlId, ModellFehler> {
        let katalog = pruefe_groessenname(name)?.into_owned();
        if spalten.is_empty() {
            return Err(ModellFehler::KatalogOhneSpalte { name: katalog });
        }
        if zeilen.is_empty() {
            return Err(ModellFehler::AuswahlOhneZeile { name: katalog });
        }
        for (zeile, werte) in zeilen {
            if werte.len() != spalten.len() {
                return Err(ModellFehler::KatalogzeileUnvollstaendig {
                    katalog,
                    zeile: zeile.clone(),
                    erwartet: spalten.len(),
                    gefunden: werte.len(),
                });
            }
        }
        self.pruefe_spalten(&katalog, spalten)?;
        let namen = zeilen.iter().map(|(z, _)| z.clone()).collect();
        let auswahl = self.auswahl(&katalog, namen)?;
        let inhalte = spalten
            .iter()
            .enumerate()
            .map(|(k, &g)| {
                let werte = zeilen
                    .iter()
                    .map(|(_, w)| w.get(k).copied().unwrap_or(f64::NAN))
                    .collect();
                (g, Spalteninhalt::Werte(werte))
            })
            .collect();
        self.spalten_zu_auswahl(auswahl, inhalte, einheiten)?;
        Ok(auswahl)
    }

    /// Prüft die Spalten einer Tabelle: Kennungen dieses Modells, keine doppelt.
    fn pruefe_spalten(&self, katalog: &str, spalten: &[GroesseId]) -> Result<(), ModellFehler> {
        let mut gesehen = BTreeSet::new();
        for &g in spalten {
            let eintrag = self.pruefe_kennung(g)?;
            if !gesehen.insert(g) {
                return Err(ModellFehler::DoppelteKatalogspalte {
                    katalog: katalog.to_owned(),
                    groesse: eintrag.name.clone(),
                });
            }
            // Eine Größe ist Spalte höchstens einer Tabelle.
            if let Some(andere) = self
                .modell
                .kataloge
                .iter()
                .find(|k| k.spalten.iter().any(|(s, _)| *s == g))
            {
                return Err(ModellFehler::GroesseSchonSpalte {
                    groesse: eintrag.name.clone(),
                    tabelle: self.modell.auswahlname_oder_kennung(andere.auswahl),
                });
            }
        }
        Ok(())
    }

    /// Gibt einer schon angelegten Auswahl ihre Spalten: Sie wird zur Variantentabelle mit
    /// Spalten. Eine Spalte aus Zahlen wird ein Block [`Inhalt::Katalogspalte`], eine
    /// Spalte mit Formeln ein Fallblock mit einem Fall `if Tabelle is Zeile: Spalte = Zelle`
    /// je Zeile; beide heißen `Tabelle (spalte)` ([`katalogspalte_name`]). Die Zahlen stehen
    /// in der Einheit der Spaltengröße, `einheiten` sind die Einheiten im Kopf, wie sie
    /// dastehen (nur zum Zurückschreiben).
    ///
    /// # Errors
    /// [`ModellFehler`] für eine fremde Kennung, keine oder eine doppelte Spalte, eine
    /// Spalte mit falscher Zellenzahl, einen Wert, der nicht endlich ist, eine Auswahl, die
    /// schon Spalten hat, oder einen Fallblock, der nicht passt (etwa Einheiten).
    pub fn spalten_zu_auswahl(
        &mut self,
        auswahl: AuswahlId,
        spalten: Vec<(GroesseId, Spalteninhalt)>,
        einheiten: Vec<Option<Arc<str>>>,
    ) -> Result<(), ModellFehler> {
        let eintrag = self
            .modell
            .auswahlen
            .get(auswahl)
            .ok_or(ModellFehler::FremdeAuswahl { auswahl })?;
        let katalog = eintrag.name.clone();
        let zeilen = eintrag.zeilen.clone();
        if spalten.is_empty() {
            return Err(ModellFehler::KatalogOhneSpalte { name: katalog });
        }
        if self.modell.kataloge.iter().any(|k| k.auswahl == auswahl) {
            return Err(ModellFehler::DoppelteAuswahl { name: katalog });
        }
        let ids: Vec<GroesseId> = spalten.iter().map(|(g, _)| *g).collect();
        self.pruefe_spalten(&katalog, &ids)?;
        for (_, inhalt) in &spalten {
            if inhalt.len() != zeilen.len() {
                return Err(ModellFehler::KatalogzeileUnvollstaendig {
                    katalog,
                    zeile: zeilen.get(inhalt.len()).cloned().unwrap_or_default(),
                    erwartet: zeilen.len(),
                    gefunden: inhalt.len(),
                });
            }
            if let Spalteninhalt::Werte(werte) = inhalt
                && werte.iter().any(|w| !w.is_finite())
            {
                return Err(ModellFehler::NichtEndlich);
            }
        }
        let mut eintraege = Vec::with_capacity(spalten.len());
        for (groesse, inhalt) in spalten {
            let spalte = self.pruefe_kennung(groesse)?.name.clone();
            let name = katalogspalte_name(&katalog, &spalte);
            let block = match inhalt {
                Spalteninhalt::Werte(werte) => self.block_anlegen(
                    name,
                    Inhalt::Katalogspalte {
                        auswahl,
                        groesse,
                        werte: werte.into(),
                    },
                    None,
                    false,
                )?,
                inhalt @ (Spalteninhalt::Formeln(_) | Spalteninhalt::MitLuecken(_)) => {
                    let mit_luecken = matches!(&inhalt, Spalteninhalt::MitLuecken(f)
                        if f.iter().any(Option::is_none));
                    let formeln: Vec<Option<Ausdruck>> = match inhalt {
                        Spalteninhalt::Formeln(f) => f.into_iter().map(Some).collect(),
                        Spalteninhalt::MitLuecken(f) => f,
                        Spalteninhalt::Werte(_) => Vec::new(),
                    };
                    let faelle = formeln
                        .into_iter()
                        .zip(zeilen.iter())
                        .enumerate()
                        .filter_map(|(zeile, (formel, zeilenname))| {
                            Some((zeile, formel?, zeilenname))
                        })
                        .map(|(zeile, formel, zeilenname)| {
                            crate::fall::Fall::neu(
                                format!(
                                    "if {katalog} is {}",
                                    crate::zeilenname::geschrieben(zeilenname)
                                ),
                                crate::fall::Bedingung::Wenn {
                                    vergleiche: Vec::new(),
                                    ist: vec![Zeilenwahl { auswahl, zeile }],
                                },
                                Ausdruck::Groesse(groesse),
                                formel,
                            )
                        })
                        .collect();
                    let faelle =
                        Faelle::neu(faelle).map_err(|_| ModellFehler::AuswahlOhneZeile {
                            name: katalog.clone(),
                        })?;
                    let faelle = if mit_luecken {
                        faelle.mit_luecken()
                    } else {
                        faelle
                    };
                    self.block_geprueft(name, Inhalt::Faelle(faelle))?
                }
            };
            eintraege.push((groesse, block));
        }
        let mut einheiten = einheiten;
        einheiten.resize(eintraege.len(), None);
        self.modell.kataloge.push(Katalog {
            auswahl,
            spalten: eintraege,
            einheiten,
            streuungen: Vec::new(),
            freigaben: Vec::new(),
            nennwerte: Vec::new(),
        });
        Ok(())
    }

    /// Setzt, was die freien Zellen der Spalte `groesse` der Tabelle `auswahl` der Größe
    /// lassen, eine Angabe je Zeile (`None`: die Zelle setzt die Größe).
    ///
    /// # Errors
    /// [`ModellFehler`] für eine fremde Auswahl oder Größe, eine falsche Zeilenzahl, eine
    /// Grenze, die nicht endlich ist, oder `von > bis`.
    pub fn katalog_freigaben(
        &mut self,
        auswahl: AuswahlId,
        groesse: GroesseId,
        freigaben: Vec<Option<Freigabe>>,
    ) -> Result<(), ModellFehler> {
        let nummer = self
            .modell
            .kataloge
            .iter()
            .position(|k| k.auswahl == auswahl)
            .ok_or(ModellFehler::FremdeAuswahl { auswahl })?;
        let zeilen = self
            .modell
            .auswahlen
            .get(auswahl)
            .map_or(0, |a| a.zeilen.len());
        let endlich = |f: &Freigabe| {
            f.von.is_none_or(f64::is_finite)
                && f.bis.is_none_or(f64::is_finite)
                && f.reihe.iter().all(|r| r.is_finite())
                && f.von.zip(f.bis).is_none_or(|(v, b)| v <= b)
        };
        if freigaben.len() != zeilen || !freigaben.iter().flatten().all(endlich) {
            return Err(ModellFehler::NichtEndlich);
        }
        let katalog = self
            .modell
            .kataloge
            .get_mut(nummer)
            .ok_or(ModellFehler::FremdeAuswahl { auswahl })?;
        let spalte = katalog
            .spalten
            .iter()
            .position(|(g, _)| *g == groesse)
            .ok_or(ModellFehler::FremdeKennung { groesse })?;
        katalog.freigaben.resize(katalog.spalten.len(), Vec::new());
        if let Some(platz) = katalog.freigaben.get_mut(spalte) {
            *platz = freigaben;
        }
        Ok(())
    }

    /// Setzt die Streuung der Zellen der Spalte `groesse` der Tabelle `auswahl`, eine
    /// Angabe je Zeile. Nur eine Spalte aus Zahlen kann streuen.
    ///
    /// # Errors
    /// [`ModellFehler`] für eine fremde Auswahl oder Größe, eine Spalte mit Formeln, eine
    /// falsche Zeilenzahl oder eine Abweichung, die nicht endlich und nicht negativ ist.
    pub fn katalog_streuung(
        &mut self,
        auswahl: AuswahlId,
        groesse: GroesseId,
        streuung: Vec<Option<Streuart>>,
    ) -> Result<(), ModellFehler> {
        let nummer = self
            .modell
            .kataloge
            .iter()
            .position(|k| k.auswahl == auswahl)
            .ok_or(ModellFehler::FremdeAuswahl { auswahl })?;
        let zeilen = self
            .modell
            .auswahlen
            .get(auswahl)
            .map_or(0, |a| a.zeilen.len());
        let ok = |a: &Option<Streuart>| match a {
            None => true,
            Some(Streuart::Absolut(d) | Streuart::Prozent(d)) => d.is_finite() && *d >= 0.0,
        };
        let eintrag = self
            .modell
            .kataloge
            .get(nummer)
            .ok_or(ModellFehler::FremdeAuswahl { auswahl })?;
        let spalte = eintrag
            .spalten
            .iter()
            .position(|(g, _)| *g == groesse)
            .ok_or(ModellFehler::FremdeKennung { groesse })?;
        // Zahlen stehen in einer Zahlspalte oder, mit freien Zellen in der Spalte, als Fall.
        let zahlen = eintrag.spalten.get(spalte).is_some_and(|(_, block)| {
            matches!(
                self.modell.block(*block).map(Block::inhalt),
                Some(Inhalt::Katalogspalte { .. } | Inhalt::Faelle(_))
            )
        });
        if !zahlen || streuung.len() != zeilen || !streuung.iter().all(ok) {
            return Err(ModellFehler::NichtEndlich);
        }
        let katalog = self
            .modell
            .kataloge
            .get_mut(nummer)
            .ok_or(ModellFehler::FremdeAuswahl { auswahl })?;
        katalog.streuungen.resize(katalog.spalten.len(), Vec::new());
        if let Some(platz) = katalog.streuungen.get_mut(spalte) {
            *platz = streuung;
        }
        Ok(())
    }

    /// Setzt die Nennwerte der streuenden Zellen einer Spalte mit freien Zellen (eine je Zeile,
    /// in der Einheit der Spaltengröße); sie brauchen `Katalog::nennwert`.
    pub(crate) fn katalog_nennwerte(
        &mut self,
        auswahl: AuswahlId,
        groesse: GroesseId,
        nennwerte: Vec<Option<f64>>,
    ) -> Result<(), ModellFehler> {
        let katalog = self
            .modell
            .kataloge
            .iter_mut()
            .find(|k| k.auswahl == auswahl)
            .ok_or(ModellFehler::FremdeAuswahl { auswahl })?;
        let spalte = katalog
            .spalten
            .iter()
            .position(|(g, _)| *g == groesse)
            .ok_or(ModellFehler::FremdeKennung { groesse })?;
        katalog.nennwerte.resize(katalog.spalten.len(), Vec::new());
        if let Some(platz) = katalog.nennwerte.get_mut(spalte) {
            *platz = nennwerte;
        }
        Ok(())
    }

    /// Die Skizzenplätze, die bisher gelesen sind.
    pub(crate) fn plaetze(&self) -> &[Skizzenplatz] {
        &self.modell.skizzenplaetze
    }

    /// Legt einen Skizzenplatz im Kopf der Tabelle `auswahl` an: `skizzen` nennt je Zeile die
    /// Skizze.
    pub fn skizzenplatz(
        &mut self,
        auswahl: AuswahlId,
        name: &str,
        beschreibung: &str,
        stelle: usize,
        skizzen: Vec<String>,
    ) {
        self.modell.skizzenplaetze.push(Skizzenplatz {
            auswahl,
            name: name.to_owned(),
            beschreibung: beschreibung.to_owned(),
            stelle,
            skizzen,
            bloecke: Vec::new(),
        });
    }

    /// Merkt, dass der Block `block` für den Skizzenplatz `platz` in Fälle je Zeile
    /// aufgelöst ist.
    pub fn platzblock(&mut self, auswahl: AuswahlId, block: BlockId) {
        for p in self
            .modell
            .skizzenplaetze
            .iter_mut()
            .filter(|p| p.auswahl == auswahl)
        {
            if !p.bloecke.contains(&block) {
                p.bloecke.push(block);
            }
        }
    }

    /// Macht die Tabelle `innen` zur Spalte der Tabelle `aussen` an der Stelle `stelle`
    /// ihres Kopfs: `zeilen` nennt je Zeile von `aussen` die Zeile von `innen`.
    ///
    /// # Errors
    /// [`ModellFehler`] für eine fremde Kennung, eine Tabelle als ihre eigene Spalte, eine
    /// Tabelle, die schon Spalte einer anderen ist, einen Kreis, eine falsche Zahl von
    /// Zellen oder eine Zeilennummer außerhalb der inneren Tabelle.
    pub fn kette(
        &mut self,
        aussen: AuswahlId,
        innen: AuswahlId,
        stelle: usize,
        zeilen: Vec<usize>,
    ) -> Result<(), ModellFehler> {
        let name = |a: AuswahlId| self.modell.auswahl(a).map(|a| a.name.clone());
        let aussen_name = name(aussen).ok_or(ModellFehler::FremdeAuswahl { auswahl: aussen })?;
        let innen_name = name(innen).ok_or(ModellFehler::FremdeAuswahl { auswahl: innen })?;
        if let Some(schon) = self.modell.bestimmt_durch(innen) {
            return Err(ModellFehler::TabelleSchonSpalte {
                tabelle: innen_name,
                aussen: name(schon).unwrap_or_default(),
            });
        }
        // Kreis: Die äußere Tabelle hängt schon (über Stufen) an der inneren.
        if aussen == innen || self.modell.wurzel(aussen) == innen {
            return Err(ModellFehler::TabellenKreis {
                tabelle: innen_name,
            });
        }
        let aussen_zeilen = self.modell.auswahl(aussen).map_or(0, |a| a.zeilen.len());
        let innen_zeilen = self.modell.auswahl(innen).map_or(0, |a| a.zeilen.len());
        if zeilen.len() != aussen_zeilen {
            return Err(ModellFehler::KatalogzeileUnvollstaendig {
                katalog: aussen_name,
                zeile: String::new(),
                erwartet: aussen_zeilen,
                gefunden: zeilen.len(),
            });
        }
        if zeilen.iter().any(|&z| z >= innen_zeilen) {
            return Err(ModellFehler::FremdeAuswahl { auswahl: innen });
        }
        self.modell.ketten.push(Kette {
            aussen,
            innen,
            stelle,
            zeilen: zeilen.into(),
        });
        Ok(())
    }

    /// Legt einen Punkt an.
    ///
    /// # Errors
    /// Leerer oder doppelter Name, fremde Kennungen, Größe mehrfach, nicht endlicher Wert.
    pub fn punkt(
        &mut self,
        name: impl Into<String>,
        werte: Vec<(GroesseId, f64)>,
    ) -> Result<(), ModellFehler> {
        self.punkt_mit_wahlen(name, werte, Vec::new())
    }

    /// Legt einen Punkt mit Werten und gewählten Zeilen (nach Nummer) an.
    ///
    /// # Errors
    /// Wie [`ModellBauer::punkt`], dazu fremde Auswahl, Zeile außerhalb der Auswahl oder
    /// Auswahl mehrfach.
    pub fn punkt_mit_wahlen(
        &mut self,
        name: impl Into<String>,
        werte: Vec<(GroesseId, f64)>,
        wahlen: Vec<(AuswahlId, usize)>,
    ) -> Result<(), ModellFehler> {
        let name = gefaltet(name.into().trim()).into_owned();
        pruefe_name(&name)?;
        if self.modell.punkte.iter().any(|p| p.name == name) {
            return Err(ModellFehler::DoppelterPunkt { name });
        }
        let mut gesehen = BTreeSet::new();
        for (groesse, wert) in &werte {
            let eintrag = self.pruefe_kennung(*groesse)?;
            if !gesehen.insert(*groesse) {
                return Err(ModellFehler::DoppelterPunktwert {
                    punkt: name,
                    groesse: eintrag.name.clone(),
                });
            }
            if !wert.is_finite() {
                return Err(ModellFehler::NichtEndlich);
            }
            if self.modell.laeufe.rolle(*groesse).is_some() {
                return Err(ModellFehler::Feld(Box::new(
                    crate::feld::FeldFehler::Punktwert {
                        punkt: name,
                        groesse: eintrag.name.clone(),
                    },
                )));
            }
        }
        let mut gewaehlt = BTreeSet::new();
        for &(auswahl, zeile) in &wahlen {
            let eintrag = self
                .modell
                .auswahlen
                .get(auswahl)
                .ok_or(ModellFehler::FremdeAuswahl { auswahl })?;
            if !gewaehlt.insert(auswahl) || zeile >= eintrag.zeilen.len() {
                return Err(ModellFehler::FalscheWahl {
                    punkt: name,
                    auswahl: eintrag.name.clone(),
                });
            }
            if let Some(aussen) = self.modell.bestimmt_durch(auswahl) {
                return Err(ModellFehler::BestimmteTabelle {
                    tabelle: eintrag.name.clone(),
                    durch: self.modell.auswahlname_oder_kennung(aussen),
                });
            }
        }
        self.modell.punkte.push(Punkt {
            name,
            werte,
            wahlen,
        });
        Ok(())
    }

    /// Legt eine leere Datenreihe mit ihren Spalten an.
    ///
    /// # Errors
    /// Leerer oder doppelter Name, keine Spalte, fremde Kennung, Spalte doppelt.
    pub fn datenreihe(
        &mut self,
        name: impl Into<String>,
        spalten: Vec<GroesseId>,
    ) -> Result<DatenreiheId, ModellFehler> {
        let name = gefaltet(name.into().trim()).into_owned();
        pruefe_name(&name)?;
        if self.modell.datenreihe_namen.contains_key(&name) {
            return Err(ModellFehler::DoppelteDatenreihe { name });
        }
        if spalten.is_empty() {
            return Err(ModellFehler::DatenreiheOhneSpalte { name });
        }
        let mut gesehen = BTreeSet::new();
        for groesse in &spalten {
            let eintrag = self.pruefe_kennung(*groesse)?;
            if !gesehen.insert(*groesse) {
                return Err(ModellFehler::DoppelteSpalte {
                    reihe: name,
                    groesse: eintrag.name.clone(),
                });
            }
        }
        let id = self
            .modell
            .datenreihen
            .anhaengen(Datenreihe {
                name: name.clone(),
                unschaerfe: vec![None; spalten.len()],
                unschaerfe_gesetzt: false,
                spalten,
                zellen: Vec::new(),
            })
            .ok_or(ModellFehler::ZuVieleEintraege)?;
        self.modell.datenreihe_namen.insert(name, id);
        Ok(id)
    }

    /// Kennung einer schon angelegten Datenreihe.
    #[must_use]
    pub fn datenreihe_id(&self, name: &str) -> Option<DatenreiheId> {
        self.modell.datenreihe_id(name)
    }

    /// Setzt die Unschärfe je Spalte (absolute halbe Breite, `None` ohne Angabe), einmal je Reihe.
    ///
    /// # Errors
    /// Fremde Kennung, schon gesetzt, falsche Zahl der Werte, Wert nicht positiv oder nicht endlich.
    pub fn datenreihe_unschaerfe(
        &mut self,
        reihe: DatenreiheId,
        unschaerfe: Vec<Option<f64>>,
    ) -> Result<(), ModellFehler> {
        let eintrag = self
            .modell
            .datenreihen
            .get_mut(reihe)
            .ok_or(ModellFehler::FremdeDatenreihe { reihe })?;
        if eintrag.unschaerfe_gesetzt {
            return Err(ModellFehler::DoppelteUnschaerfe {
                reihe: eintrag.name.clone(),
            });
        }
        pruefe_daten(
            &eintrag.name,
            eintrag.spalten.len(),
            unschaerfe.iter().flatten().map(|u| (*u, Wertart::Positiv)),
            unschaerfe.len(),
        )?;
        eintrag.unschaerfe = unschaerfe;
        eintrag.unschaerfe_gesetzt = true;
        Ok(())
    }

    /// Hängt eine Zeile an eine Datenreihe an.
    ///
    /// # Errors
    /// Fremde Kennung, falsche Zahl der Werte, Wert oder Unschärfe nicht positiv oder nicht endlich.
    pub fn datenreihe_zeile(
        &mut self,
        reihe: DatenreiheId,
        zeile: Vec<Zelle>,
    ) -> Result<(), ModellFehler> {
        let groessen = &self.modell.groessen;
        let eintrag = self
            .modell
            .datenreihen
            .get_mut(reihe)
            .ok_or(ModellFehler::FremdeDatenreihe { reihe })?;
        // Werte in der Wertart ihrer Spalte, Unschärfen immer positiv.
        let zahlen = zeile.iter().zip(&eintrag.spalten).flat_map(|(z, g)| {
            let wertart = groessen
                .get(*g)
                .map_or(Wertart::MitVorzeichen, Groesse::wertart);
            std::iter::once((z.wert, wertart)).chain(z.unschaerfe.map(|u| (u, Wertart::Positiv)))
        });
        pruefe_daten(&eintrag.name, eintrag.spalten.len(), zahlen, zeile.len())?;
        eintrag.zellen.extend(zeile);
        Ok(())
    }

    /// Zahl der angelegten Punkte.
    pub(crate) fn punktzahl(&self) -> usize {
        self.modell.punkte.len()
    }

    /// Spalten des Katalogs mit dieser Auswahl.
    pub(crate) fn katalog_spalten(&self, auswahl: AuswahlId) -> Option<&[(GroesseId, BlockId)]> {
        self.modell
            .kataloge
            .iter()
            .find(|k| k.auswahl == auswahl)
            .map(|k| k.spalten.as_slice())
    }

    /// Legt die Herkunft eines Elements im Text ab.
    pub(crate) fn fundort(&mut self, element: Element<'_>, fundort: Fundort) {
        self.modell.fundorte.setze(element, fundort);
    }

    /// Legt die Stellen der Paare des Punkts an diesem Platz ab.
    pub(crate) fn punktpaare(&mut self, punkt: usize, paare: Vec<Punktpaar>) {
        self.modell.fundorte.setze_punktpaare(punkt, paare);
    }

    /// Legt die Stellen eines Katalogs im Text ab.
    pub(crate) fn katalogstellen(
        &mut self,
        auswahl: AuswahlId,
        stellen: crate::textstelle::Katalogstellen,
    ) {
        self.modell
            .fundorte
            .setze_katalog(auswahl.nummer(), stellen);
    }

    /// Das fertige Modell. Alle Prüfungen sind beim Anlegen geschehen.
    #[must_use]
    pub fn fertig(mut self) -> Modell {
        self.ableiten_algebraisch();
        self.modell.formeln_in_si();
        self.modell.feldsystem = crate::feld::Feldsystem::neu(
            &self.modell.laeufe,
            &self.modell.groessen,
            &self.modell.bloecke,
        );
        self.modell.zeit = zeit::Zeitmodelle::baue(&self.modell).map(Arc::new);
        self.modell
    }

    /// Macht die schon angelegte Größe `groesse` zur Laufgröße mit dem Bereich
    /// `von..bis` (`domain x [m] 0..L`). Die Grenzen sind Formeln über gewöhnliche Größen in
    /// der Einheit der Laufgröße.
    ///
    /// # Errors
    /// Fremde Kennung, Größe schon Laufgröße oder Verlauf, Grenze ist ein Verlauf oder
    /// passt nicht zur Einheit.
    pub fn lauf(
        &mut self,
        groesse: GroesseId,
        mut von: Ausdruck,
        mut bis: Ausdruck,
    ) -> Result<LaufId, ModellFehler> {
        let lauf_name = self.pruefe_kennung(groesse)?.name.clone();
        self.abtasten_in(&mut von)?;
        self.abtasten_in(&mut bis)?;
        let laeufe = &self.modell.laeufe;
        let groessen = &self.modell.groessen;
        let name_im_text = |g: GroesseId| groessen.get(g).map(|g| g.name.as_str());
        let texte = [
            von.schreibe(&name_im_text).to_string(),
            bis.schreibe(&name_im_text).to_string(),
        ];
        let mit_verlauf = |grenze: &Ausdruck| {
            grenze
                .groessen()
                .iter()
                .any(|g| *g == groesse || laeufe.rolle(*g).is_some())
        };
        if mit_verlauf(&von) || mit_verlauf(&bis) {
            return Err(ModellFehler::Feld(Box::new(
                crate::feld::FeldFehler::GrenzeLaeuft { lauf: lauf_name },
            )));
        }
        // `0..2[m]`: Die Einheit hinter der oberen Grenze gilt für eine bloße Zahl unten.
        if let (Ausdruck::Zahl(z), Ausdruck::ZahlMitEinheit { einheit: e, .. }) = (&von, &bis)
            && let Ok(gelesen) = einheit::lies(e)
        {
            von = Ausdruck::ZahlMitEinheit {
                zahl: *z,
                einheit: Arc::clone(e),
                si: gelesen.in_si(*z),
            };
        }
        let einheit_von = |g: GroesseId| groessen.get(g).and_then(Groesse::gelesene_einheit);
        let name_von = |g: GroesseId| groessen.get(g).map(Groesse::name);
        let ohne_lauf = |_: GroesseId| None;
        let pruefer = einheit::Pruefer {
            einheit: &einheit_von,
            name: &name_von,
            lauf: &ohne_lauf,
        };
        for grenze in [&mut von, &mut bis] {
            let mut x = Ausdruck::Groesse(groesse);
            pruefer.beziehung(&mut x, grenze).map_err(|u| {
                ModellFehler::Feld(Box::new(crate::feld::FeldFehler::GrenzeEinheit {
                    lauf: lauf_name.clone(),
                    unstimmigkeit: Box::new(u),
                }))
            })?;
        }
        self.modell
            .laeufe
            .lauf_anlegen(crate::feld::Lauf::eigen(
                groesse,
                crate::feld::Laufspanne::neu(von, bis, texte),
            ))
            .ok_or(ModellFehler::DoppelteGroesse { name: lauf_name })
    }

    /// Macht die schon angelegte Größe `feld` zum Verlauf über der Laufgröße `lauf`
    /// (`quantity w(x)`).
    ///
    /// # Errors
    /// Fremde Kennung, `lauf` ist keine Laufgröße, `feld` ist schon Laufgröße oder Verlauf
    /// oder ein Anschluss.
    pub fn feld(&mut self, feld: GroesseId, lauf: GroesseId) -> Result<(), ModellFehler> {
        let g = self.pruefe_kennung(feld)?;
        let feld_name = g.name.clone();
        let anschluss = g.anschluss;
        let lauf_name = self.pruefe_kennung(lauf)?.name.clone();
        let Some(crate::feld::Feldrolle::Laufgroesse(l)) = self.modell.laeufe.rolle(lauf) else {
            return Err(ModellFehler::Feld(Box::new(
                crate::feld::FeldFehler::KeineLaufgroesse {
                    feld: feld_name,
                    name: lauf_name,
                },
            )));
        };
        // Nur ein Verlauf über einer geteilten Laufgröße verlässt sein Teil.
        let geteilt = self
            .modell
            .laeufe
            .lauf(l)
            .is_some_and(|x| x.geteilt().is_some());
        if anschluss && !geteilt {
            return Err(ModellFehler::Feld(Box::new(
                crate::feld::FeldFehler::FeldAlsAnschluss {
                    feld: feld_name,
                    lauf: lauf_name,
                },
            )));
        }
        if self.modell.laeufe.feld_anlegen(feld, l) {
            Ok(())
        } else {
            Err(ModellFehler::DoppelteGroesse { name: feld_name })
        }
    }

    /// Eine schon angelegte Laufgröße.
    #[must_use]
    pub(crate) fn lauf_von(&self, lauf: crate::id::LaufId) -> Option<&crate::feld::Lauf> {
        self.modell.laeufe.lauf(lauf)
    }

    /// Rolle einer schon angelegten Größe für Verläufe.
    #[must_use]
    pub fn feldrolle(&self, groesse: GroesseId) -> Option<crate::feld::Feldrolle> {
        self.modell.laeufe.rolle(groesse)
    }
}

/// Prüft Zahl und Werte einer Zeile oder Unschärfe-Angabe einer Datenreihe. Jeder Wert
/// kommt mit der Wertart, in der er liegen muss: positiv oder beliebig endlich.
fn pruefe_daten(
    reihe: &str,
    erwartet: usize,
    zahlen: impl Iterator<Item = (f64, Wertart)>,
    gefunden: usize,
) -> Result<(), ModellFehler> {
    if gefunden != erwartet {
        return Err(ModellFehler::FalscheWertezahl {
            reihe: reihe.to_owned(),
            erwartet,
            gefunden,
        });
    }
    for (wert, wertart) in zahlen {
        if !wert.is_finite() {
            return Err(ModellFehler::NichtEndlich);
        }
        if wert <= 0.0 && wertart == Wertart::Positiv {
            return Err(ModellFehler::DatenNichtPositiv {
                reihe: reihe.to_owned(),
                wert,
            });
        }
    }
    Ok(())
}

/// Ein geprüftes Modell. Entsteht nur über [`ModellBauer`] oder den Leser.
#[derive(Debug, Default, Clone)]
pub struct Modell<E: Ebene = Modellebene> {
    groessen: TypVec<GroesseId<E>, Groesse>,
    bloecke: TypVec<BlockId<E>, Block<E>>,
    punkte: Vec<Punkt<E>>,
    datenreihen: TypVec<DatenreiheId, Datenreihe<E>>,
    groesse_namen: HashMap<String, GroesseId<E>>,
    block_namen: HashMap<String, BlockId<E>>,
    /// Die Blöcke der Gruppenzeilen ohne Zeilennamen unter ihrem Namen ohne jeden Leerraum:
    /// Ein Name steht für sie so, wie er geschrieben ist oder nach dem Formatieren
    /// ([`Modell::block_id`]).
    block_kompakt: HashMap<String, BlockId<E>>,
    datenreihe_namen: HashMap<String, DatenreiheId>,
    /// Je Größe ihr Ursprung in einem Teil, in der Reihenfolge der Kennungen.
    groesse_ursprung: Vec<Option<Ursprung<E>>>,
    /// Je Block sein Ursprung in einem Teil, in der Reihenfolge der Kennungen.
    block_ursprung: Vec<Option<Ursprung<E>>>,
    teile: TypVec<TeilId<E>, TeilKnoten<E>>,
    auswahlen: TypVec<AuswahlId<E>, Auswahl>,
    auswahl_namen: HashMap<String, AuswahlId<E>>,
    kataloge: Vec<Katalog<E>>,
    /// Tabellen als Spalten anderer Tabellen.
    ketten: Vec<Kette<E>>,
    /// Skizzenplätze im Kopf von Tabellen.
    skizzenplaetze: Vec<Skizzenplatz<E>>,
    fundorte: Fundorte,
    /// Die gespeicherten Fragen der gelesenen Datei; leer in der Beschreibung eines
    /// Bausteins.
    fragen: Vec<crate::frage::GespeicherteFrage>,
    /// Die gelesenen Bausteine; leer in der Beschreibung eines Bausteins.
    bausteine: TypVec<BausteinId, Baustein>,
    /// Laufgrößen und Verläufe (`domain`, `quantity w(x)`).
    laeufe: crate::feld::Laeufe<E>,
    /// Die Feldsysteme der Laufgrößen; gebaut von [`ModellBauer::fertig`], leer in der
    /// Beschreibung eines Bausteins.
    feldsystem: crate::feld::Feldsystem,
    /// Stationäres und zeitliches Modell zu den geteilten Laufgrößen ohne Spanne (K9 A3),
    /// einmal gebaut von [`ModellBauer::fertig`]; `None` ohne solche Laufgrößen und in den
    /// beiden abgeleiteten Modellen selbst.
    zeit: Option<Arc<zeit::Zeitmodelle>>,
    /// Nur im stationären Modell: die Blöcke, die ohne Spanne ruhen (Stellenwerte,
    /// Kennwerte, Integrale über die geteilte Laufgröße).
    ruhend: std::collections::HashSet<BlockId<E>>,
    /// Nur im stationären Modell: Größen, die nur ruhende Blöcke bestimmen.
    nur_mit_spanne: Vec<GroesseId<E>>,
    /// Nur im stationären Modell: die Anfangswerte (`a.s(0) = s_0`), siehe
    /// [`Modell::anfangswerte`].
    anfangswerte: Vec<zeit::Anfangswert<E>>,
    /// Nur im stationären Modell: ob ein Block eine Ableitung über eine geteilte Laufgröße
    /// nennt (ein Speicher: Masse, Kondensator …), die stationär 0 ist.
    speicher: bool,
    /// Die Werkzeuge dieser Ebene ([`crate::werkzeug`]), auch in der Beschreibung eines
    /// Bausteins.
    werkzeuge: Vec<crate::werkzeug::Werkzeugeintrag<E>>,
    /// Zu jeder inneren Größe eines Werkzeugs dessen Platz in `werkzeuge`.
    werkzeug_je_groesse: HashMap<GroesseId<E>, usize>,
    /// Zu jedem Block eines Werkzeugs dessen Platz in `werkzeuge`.
    werkzeug_je_block: HashMap<BlockId<E>, usize>,
    /// Innere Blöcke abgesenkter Kennzahlen und laufender Integrale (`absenken`).
    abgesenkt: std::collections::HashSet<BlockId<E>>,
    /// Innere Blöcke abgesenkter Abtastfunktionen mit dem, was die Meldung außerhalb der
    /// Skizze braucht.
    abtastbloecke: HashMap<BlockId<E>, Abtastblock>,
    /// Alle Größen, die eine Skizze abtasten, in der Reihenfolge des Lesens.
    abtastungen: Vec<Abtastung<E>>,
    /// Verläufe mit Fällen, deren Ableitung abgesenkt wurde (`ableiten`): Dort darf der
    /// Verlauf selbst nicht springen.
    formelableitungen: Vec<ableiten::FormelAbleitung>,
    /// Die Blöcke mit mehreren Zeilen ([`crate::gruppe`]) in der Reihenfolge des Texts.
    gruppen: Vec<Gruppe<E>>,
    /// Zu jedem Block einer Gruppe deren Platz in `gruppen`.
    gruppe_je_block: HashMap<BlockId<E>, usize>,
    /// Die gefalteten Namen der Gruppen mit ihrem Platz in `gruppen`.
    gruppen_namen: HashMap<String, usize>,
    /// Die Blöcke der Kurzform `quantity A [m^2] = Formel` mit ihrer Größe und der Formel,
    /// wie sie im Text steht.
    formelbloecke: HashMap<BlockId<E>, (GroesseId<E>, String)>,
    /// Die Anschlüsse mit Art dieser Ebene: eigene (`port a: Flange`) und die aller Teile,
    /// in der Reihenfolge des Anlegens ([`crate::anschlussart`]).
    buendel: Vec<crate::anschlussart::Buendel<E>>,
    /// Je Pfadname eines Bündels sein Platz in `buendel`.
    buendel_namen: HashMap<String, usize>,
    /// Die inneren Blöcke "Flusssumme null" mit ihrem Knoten.
    knoten: HashMap<BlockId<E>, crate::anschlussart::Knoten>,
    /// Die gelesenen Anschlussarten; leer in der Beschreibung eines Bausteins.
    anschlussarten: Vec<Arc<crate::anschlussart::Anschlussart>>,
    /// Verbindungen zweier Bündel dieser Ebene (Plätze in `buendel`), bis die Knoten
    /// abgesenkt sind; nur beim Bauen.
    verbindungen: Vec<(usize, usize)>,
}

impl Modell {
    /// Das Modell für eine Frage ohne `span`: Verläufe über geteilten Laufgrößen ohne
    /// Spanne sind einfache Größen, ihre Ableitungen 0, Blöcke mit Stellen- und Kennwerten
    /// ruhen ([`Modell::ruht`]). Ohne solche Laufgrößen das Modell selbst.
    #[must_use]
    pub fn stationaer(&self) -> &Self {
        self.zeit
            .as_deref()
            .map_or(self, zeit::Zeitmodelle::stationaer)
    }

    /// Das Modell für eine Frage mit `span`: Jede geteilte Laufgröße ohne Spanne läuft
    /// von `Time.start` bis `Time.end`, zwei Größen, die die Frage belegt
    /// ([`crate::Zeitspanne`]). Ohne solche Laufgrößen das Modell selbst.
    #[must_use]
    pub fn zeitlich(&self) -> &Self {
        self.zeit
            .as_deref()
            .map_or(self, zeit::Zeitmodelle::zeitlich)
    }

    /// Ob das Modell geteilte Laufgrößen ohne Spanne hat, also stationär oder mit `span`
    /// gefragt wird.
    #[must_use]
    pub fn hat_zeitmodelle(&self) -> bool {
        self.zeit.is_some()
    }

    /// Setzt jede Größe in jeder Formel in SI um, mit der Einheit, die sie jetzt hat. Nach
    /// dem Einsetzen der Teile hat eine gleichgesetzte Größe die Einheit von außen.
    fn formeln_in_si(&mut self) {
        let groessen = &self.groessen;
        let einheit = |g: GroesseId| groessen.get(g).and_then(Groesse::gelesene_einheit);
        let rollen = self.laeufe.clone();
        let lauf = |g: GroesseId| {
            let l = rollen.rolle(g)?.lauf();
            rollen.lauf(l).map(crate::feld::Lauf::groesse)
        };
        for l in self.laeufe.laeufe_mut() {
            for grenze in l.grenzen_mut() {
                einheit::in_si(grenze, &einheit, &lauf);
            }
        }
        for block in self.bloecke.werte_mut() {
            match &mut block.inhalt {
                Inhalt::Gleichung { links, rechts } | Inhalt::Ungleichung { links, rechts } => {
                    einheit::in_si(links, &einheit, &lauf);
                    einheit::in_si(rechts, &einheit, &lauf);
                }
                Inhalt::Faelle(faelle) => {
                    for (_, links, rechts) in faelle.beziehungen_mut() {
                        einheit::in_si(links, &einheit, &lauf);
                        einheit::in_si(rechts, &einheit, &lauf);
                    }
                }
                Inhalt::Abhaengigkeit { .. }
                | Inhalt::Richtung { .. }
                | Inhalt::Staerke { .. }
                | Inhalt::Kennlinie(_)
                | Inhalt::Katalogspalte { .. } => {}
            }
        }
    }

    /// Die Paare `name = wert` des Punkts an diesem Platz in [`Modell::punkte`], in der
    /// Reihenfolge seiner Zeile, je mit der Größe oder Auswahl und den Stellen von Paar,
    /// Name und Wert im Text: Von einer Zelle im Gitter der Punkte führt das in den Text.
    /// Leer für einen Punkt, der nicht aus einem Text stammt. Die Paare ändert
    /// [`crate::quelltext::Quelltext::setze_punktwerte`].
    #[must_use]
    pub fn punktpaare(&self, punkt: usize) -> &[Punktpaar] {
        self.fundorte.punktpaare(punkt)
    }

    /// Die gespeicherten Fragen der gelesenen Datei ([`crate::frage`]) in der Reihenfolge
    /// des Texts, ohne die mit einem Lesefehler. Leer für ein Modell, das nicht aus einem
    /// Text stammt.
    #[must_use]
    pub fn fragen(&self) -> &[crate::frage::GespeicherteFrage] {
        &self.fragen
    }

    /// Die Werkzeuge dieser Ebene in der Reihenfolge des Texts ([`crate::werkzeug`]).
    #[must_use]
    pub fn werkzeuge(&self) -> &[crate::werkzeug::Werkzeugeintrag] {
        &self.werkzeuge
    }

    /// Das Werkzeug mit diesem Namen.
    #[must_use]
    pub fn werkzeug(&self, name: &str) -> Option<&crate::werkzeug::Werkzeugeintrag> {
        let name = gefaltet(name.trim());
        self.werkzeuge.iter().find(|w| w.kopf.name == name)
    }

    /// Je Zeile einer Tabelle die Größen der Ebene, die eine Frage mit dieser Zeile
    /// zusätzlich kennen muss: die Größen in den Formeln der Zeile, durch Werkzeuge
    /// (Skizzen) hindurch bis zu den Größen der Ebene aufgelöst, ohne die, die jede Zeile
    /// braucht. Aufsteigend ohne Doppelte; für `kragarm_formen.wn` etwa Rechteck: `b`, `h`,
    /// Kreis: `d`. Größen in Teilen zählen nicht. Leer für eine fremde Kennung.
    #[must_use]
    pub fn zeilen_eingaben(&self, tabelle: AuswahlId) -> Vec<Vec<GroesseId>> {
        let je_zeile: Vec<BTreeSet<GroesseId>> = self
            .zeilengroessen(tabelle)
            .into_iter()
            .map(|start| self.eingaben_von(start))
            .collect();
        let alle: BTreeSet<GroesseId> = je_zeile.first().map_or_else(BTreeSet::new, |erste| {
            erste
                .iter()
                .copied()
                .filter(|g| je_zeile.iter().all(|z| z.contains(g)))
                .collect()
        });
        // Eine einzige Zeile braucht nichts „zusätzlich“ gegenüber anderen.
        let alle = if je_zeile.len() > 1 {
            alle
        } else {
            BTreeSet::new()
        };
        je_zeile
            .into_iter()
            .map(|z| z.difference(&alle).copied().collect())
            .collect()
    }

    /// Die Größen der Ebene, von denen diese Größen abhängen: eine Größe der Ebene selbst,
    /// eine Größe eines Werkzeugs über die Gleichungen des Werkzeugs.
    pub(crate) fn eingaben_von(&self, start: Vec<GroesseId>) -> BTreeSet<GroesseId> {
        let mut eingaben = BTreeSet::new();
        let mut gesehen: BTreeSet<GroesseId> = BTreeSet::new();
        let mut offen = start;
        let mut werkzeuge_gesehen: BTreeSet<usize> = BTreeSet::new();
        while let Some(g) = offen.pop() {
            if !gesehen.insert(g) {
                continue;
            }
            match self.werkzeug_je_groesse.get(&g) {
                Some(&nr) => {
                    if !werkzeuge_gesehen.insert(nr) {
                        continue;
                    }
                    let Some(werkzeug) = self.werkzeuge.get(nr) else {
                        continue;
                    };
                    for block in &werkzeug.bloecke {
                        if let Some(b) = self.block(*block) {
                            offen.extend(b.inhalt().ports());
                        }
                    }
                }
                None => {
                    if self.herkunft(g).is_some_and(|h| h.pfad().is_empty()) {
                        eingaben.insert(g);
                    }
                }
            }
        }
        eingaben
    }

    /// Das Werkzeug, zu dem eine Größe gehört (als innere Größe oder Ergebnis).
    #[must_use]
    pub fn werkzeug_von_groesse(
        &self,
        groesse: GroesseId,
    ) -> Option<&crate::werkzeug::Werkzeugeintrag> {
        let nr = self.werkzeug_je_groesse.get(&groesse)?;
        self.werkzeuge.get(*nr)
    }

    /// Das Werkzeug, zu dem ein Block gehört.
    #[must_use]
    pub fn werkzeug_von_block(&self, block: BlockId) -> Option<&crate::werkzeug::Werkzeugeintrag> {
        let nr = self.werkzeug_je_block.get(&block)?;
        self.werkzeuge.get(*nr)
    }

    /// Ob der Block eine Gleichung eines Werkzeugs ist ([`crate::werkzeug`]): Die
    /// Oberfläche zeigt ihn im Werkzeug, nicht als eigenen Knoten der Ebene.
    #[must_use]
    pub fn ist_innenblock(&self, block: BlockId) -> bool {
        self.werkzeug_je_block.contains_key(&block)
            || self.abgesenkt.contains(&block)
            || self.knoten.contains_key(&block)
    }

    /// Die gelesenen Anschlussarten aller Dateien des Modells, in der Reihenfolge des
    /// Lesens ([`crate::anschlussart`]).
    #[must_use]
    pub fn anschlussarten(&self) -> &[Arc<crate::anschlussart::Anschlussart>] {
        &self.anschlussarten
    }

    pub(crate) fn setze_anschlussarten(
        &mut self,
        arten: Vec<Arc<crate::anschlussart::Anschlussart>>,
    ) {
        self.anschlussarten = arten;
    }

    /// Die gespeicherte Frage mit diesem Namen.
    #[must_use]
    pub fn frage(&self, name: &str) -> Option<&crate::frage::GespeicherteFrage> {
        let name = gefaltet(name.trim());
        self.fragen.iter().find(|f| gefaltet(f.name()) == name)
    }

    pub(crate) fn setze_fragen(&mut self, fragen: Vec<crate::frage::GespeicherteFrage>) {
        self.fragen = fragen;
    }

    /// Die Hinweise zu Katalogwerten außerhalb des Bereichs oder der Wertemenge ihrer
    /// Größe, je an der Stelle der Zelle: Die Spalte ist eine Unbekannte in ihrem Bereich,
    /// eine Frage mit dieser Zeile ist deshalb nicht rechenbar.
    pub(crate) fn hinweise_an_katalogwerten(&self) -> Vec<crate::bild::Hinweis> {
        let mut hinweise = Vec::new();
        for katalog in &self.kataloge {
            let (Some(auswahl), Some(stellen)) = (
                self.auswahl(katalog.auswahl),
                self.katalogstellen(katalog.auswahl),
            ) else {
                continue;
            };
            for (k, &(id, block)) in katalog.spalten.iter().enumerate() {
                let (Some(groesse), Some(Inhalt::Katalogspalte { werte, .. })) =
                    (self.groesse(id), self.block(block).map(Block::inhalt))
                else {
                    continue;
                };
                for (z, &wert) in werte.iter().enumerate() {
                    if groesse
                        .wertemenge()
                        .trifft(wert, groesse.bereich())
                        .is_some()
                    {
                        continue;
                    }
                    let (Some(zeile), Some(&stelle)) = (
                        auswahl.zeilen().get(z),
                        stellen.zeilen.get(z).and_then(|s| s.werte.get(k)),
                    ) else {
                        continue;
                    };
                    hinweise.push(crate::bild::Hinweis {
                        stelle,
                        ursache: crate::bild::Hinweisursache::KatalogwertAusserhalb {
                            katalog: auswahl.name().to_owned(),
                            zeile: zeile.clone(),
                            groesse: groesse.name().to_owned(),
                            wert: zahl(wert),
                            bereich: groesse.bereich().map(|b| b.text(zahl)),
                        },
                    });
                }
            }
        }
        hinweise
    }

    /// Die Hinweise zu Punktwerten außerhalb des Bereichs oder der Wertemenge ihrer
    /// Größe und zu Werten von null oder darunter einer Größe mit Bereich ab null, je an der Stelle
    /// des Werts. Ein solcher Punkt ist kein Fehler: Er darf
    /// bewusst außerhalb liegen.
    pub(crate) fn hinweise_an_punktwerten(&self) -> Vec<crate::bild::Hinweis> {
        let mut hinweise = Vec::new();
        for (platz, punkt) in self.punkte.iter().enumerate() {
            for paar in self.punktpaare(platz) {
                let Punkteintrag::Wert(id) = paar.eintrag else {
                    continue;
                };
                let (Some(groesse), Some(wert)) = (self.groesse(id), punkt.wert(id)) else {
                    continue;
                };
                if groesse.wertart() == Wertart::Positiv
                    && wert <= 0.0
                    && groesse.bereich().and_then(|b| b.untere()) == Some(0.0)
                {
                    let name = self
                        .stelle(Element::Groesse(id))
                        .filter(|f| f.teile.is_empty() && f.name.datei == Datei::HAUPT)
                        .map(|f| f.name);
                    hinweise.push(crate::bild::Hinweis {
                        stelle: paar.wert,
                        ursache: crate::bild::Hinweisursache::PunktwertNichtPositiv {
                            punkt: punkt.name().to_owned(),
                            groesse: groesse.name().to_owned(),
                            wert: zahl(wert),
                            name,
                        },
                    });
                } else if groesse
                    .wertemenge()
                    .trifft(wert, groesse.bereich())
                    .is_none()
                {
                    hinweise.push(crate::bild::Hinweis {
                        stelle: paar.wert,
                        ursache: crate::bild::Hinweisursache::PunktwertAusserhalb {
                            punkt: punkt.name().to_owned(),
                            groesse: groesse.name().to_owned(),
                        },
                    });
                }
            }
        }
        hinweise
    }
}

/// Der Name gefaltet und ohne jeden Leerraum, für den Vergleich der Namen von Zeilen ohne
/// Zeilennamen.
fn ohne_leerraum(name: &str) -> String {
    gefaltet(name)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect()
}

impl<E: Ebene> Modell<E> {
    /// Die Anschlüsse mit Art dieser Ebene: eigene und die aller Teile, auch tiefer, in
    /// der Reihenfolge des Anlegens.
    #[must_use]
    pub fn buendel(&self) -> &[crate::anschlussart::Buendel<E>] {
        &self.buendel
    }

    /// Der Anschluss mit Art unter diesem Pfadnamen (`a`, `f1.b`).
    #[must_use]
    pub fn buendel_namens(&self, name: &str) -> Option<&crate::anschlussart::Buendel<E>> {
        let platz = *self.buendel_namen.get(gefaltet(name.trim()).as_ref())?;
        self.buendel.get(platz)
    }

    /// Der Anschluss mit Art, zu dem die Größe als Glied gehört, mit dem Platz des Glieds.
    #[must_use]
    pub fn buendel_von(
        &self,
        groesse: GroesseId<E>,
    ) -> Option<(&crate::anschlussart::Buendel<E>, usize)> {
        self.buendel.iter().find_map(|b| {
            b.glieder
                .iter()
                .position(|g| *g == groesse)
                .map(|platz| (b, platz))
        })
    }

    /// Der Knoten eines inneren Blocks "Flusssumme null".
    #[must_use]
    pub fn knoten_von(&self, block: BlockId<E>) -> Option<&crate::anschlussart::Knoten> {
        self.knoten.get(&block)
    }

    /// Die Größe, deren Formel dieser Block ist (Kurzform `quantity A [m^2] = Formel`):
    /// Er steht in ihrer Zeile, trägt ihren Namen und ist kein eigener Knoten der Ebene.
    #[must_use]
    pub fn groesse_der_formel(&self, block: BlockId<E>) -> Option<GroesseId<E>> {
        self.formelbloecke.get(&block).map(|(g, _)| *g)
    }

    /// Der Block der Formel einer Größe, wenn ihre Zeile eine trägt
    /// (`quantity A [m^2] = Formel`).
    #[must_use]
    pub fn formel_der_groesse(&self, groesse: GroesseId<E>) -> Option<BlockId<E>> {
        self.formelbloecke
            .iter()
            .find_map(|(b, (g, _))| (*g == groesse).then_some(*b))
    }

    /// Woher ein Element im Text stammt; `None` für ein Element, das nicht aus einem Text
    /// gelesen wurde (etwa über den [`ModellBauer`] angelegt).
    #[must_use]
    pub fn stelle(&self, element: Element<'_, E>) -> Option<&Fundort> {
        self.fundorte.von(element)
    }

    /// Die Stellen eines Katalogs im Text: je Spalte ihr Name im Kopf, je Zeile ihr Name
    /// und ihre Werte, in der Reihenfolge von [`Katalog::spalten`] und
    /// [`Auswahl::zeilen`]. Von einer Zelle im Gitter der Kataloge führt das in den Text.
    /// `None` für eine Auswahl ohne Spalten und für einen Katalog, der nicht aus der Zeile
    /// `variants` dieser Ebene gelesen wurde (etwa der eines Teils). Die Zellen ändert
    /// [`crate::quelltext::Quelltext::setze_katalogzelle`].
    #[must_use]
    pub fn katalogstellen(
        &self,
        auswahl: AuswahlId<E>,
    ) -> Option<&crate::textstelle::Katalogstellen> {
        self.fundorte.katalog(auswahl.nummer())
    }

    /// Die Pfade der Dateien, aus denen das Modell gelesen wurde, nach
    /// [`crate::textstelle::Datei::nummer`]: die gelesene Datei (leer), dann die über
    /// `import` genutzten. Leer, wenn das Modell nicht aus einem Text stammt.
    #[must_use]
    pub fn dateien(&self) -> &[String] {
        &self.fundorte.dateien
    }

    pub(crate) fn setze_dateien(&mut self, dateien: Vec<String>) {
        self.fundorte.dateien = dateien;
    }

    /// Alle Auswahlen.
    #[must_use]
    pub fn auswahlen(&self) -> &TypVec<AuswahlId<E>, Auswahl> {
        &self.auswahlen
    }

    /// Auswahl zur Kennung.
    #[must_use]
    pub fn auswahl(&self, id: AuswahlId<E>) -> Option<&Auswahl> {
        self.auswahlen.get(id)
    }

    /// Kennung einer Auswahl nach ihrem Namen (in einem Teil der Pfad, etwa `s1.Werkstoff`).
    #[must_use]
    pub fn auswahl_id(&self, name: &str) -> Option<AuswahlId<E>> {
        self.auswahl_namen
            .get(gefaltet(name.trim()).as_ref())
            .copied()
    }

    /// Alle Kataloge, in der Reihenfolge des Anlegens.
    #[must_use]
    pub fn kataloge(&self) -> &[Katalog<E>] {
        &self.kataloge
    }

    /// Die Tabellen, die Spalten anderer Tabellen sind.
    #[must_use]
    pub fn ketten(&self) -> &[Kette<E>] {
        &self.ketten
    }

    /// Die Skizzenplätze im Kopf der Tabellen.
    #[must_use]
    pub fn skizzenplaetze(&self) -> &[Skizzenplatz<E>] {
        &self.skizzenplaetze
    }

    /// Die Tabelle, deren Zeile die Zeile dieser Tabelle festlegt (sie ist dort Spalte);
    /// `None` für eine freie Tabelle.
    #[must_use]
    pub fn bestimmt_durch(&self, auswahl: AuswahlId<E>) -> Option<AuswahlId<E>> {
        self.ketten
            .iter()
            .find(|k| k.innen == auswahl)
            .map(|k| k.aussen)
    }

    /// Die freie Tabelle am Anfang der Kette, die diese Tabelle festlegt; sie selbst, wenn
    /// sie frei ist.
    #[must_use]
    pub fn wurzel(&self, auswahl: AuswahlId<E>) -> AuswahlId<E> {
        let mut a = auswahl;
        // Ketten sind ohne Kreis (beim Anlegen geprüft); die Grenze schützt trotzdem.
        for _ in 0..=self.ketten.len() {
            match self.bestimmt_durch(a) {
                Some(aussen) => a = aussen,
                None => break,
            }
        }
        a
    }

    /// Die Wahlen und alle, die aus ihnen über Ketten folgen: Wählt eine Tabelle eine
    /// Zeile, wählt sie damit die Zeilen ihrer Tabellenspalten, auch über mehrere Stufen.
    /// Eine gegebene Wahl einer festgelegten Tabelle weicht der abgeleiteten.
    #[must_use]
    pub fn mit_abgeleiteten(&self, wahlen: &[(AuswahlId<E>, usize)]) -> Vec<(AuswahlId<E>, usize)> {
        let mut alle: Vec<(AuswahlId<E>, usize)> = wahlen.to_vec();
        if self.ketten.is_empty() {
            return alle;
        }
        let mut offen: Vec<(AuswahlId<E>, usize)> = wahlen
            .iter()
            .copied()
            .filter(|(a, _)| self.bestimmt_durch(*a).is_none())
            .collect();
        while let Some((aussen, zeile)) = offen.pop() {
            for kette in self.ketten.iter().filter(|k| k.aussen == aussen) {
                let Some(&innen) = kette.zeilen.get(zeile) else {
                    continue;
                };
                match alle.iter_mut().find(|(a, _)| *a == kette.innen) {
                    Some(w) => w.1 = innen,
                    None => alle.push((kette.innen, innen)),
                }
                offen.push((kette.innen, innen));
            }
        }
        alle
    }

    /// Ob die Zelle der Spalte `groesse` in der Zeile `zeile` eine Konstante ist (eine Zahl
    /// oder ein Ausdruck ohne Größen); `None`, wenn die Größe keine Spalte ist.
    #[must_use]
    pub fn zelle_ist_konstant(&self, groesse: GroesseId<E>, zeile: usize) -> Option<bool> {
        let katalog = self
            .kataloge
            .iter()
            .find(|k| k.spalten.iter().any(|(g, _)| *g == groesse))?;
        let (_, block) = katalog.spalten.iter().find(|(g, _)| *g == groesse)?;
        match self.block(*block)?.inhalt() {
            Inhalt::Katalogspalte { .. } => Some(true),
            Inhalt::Faelle(faelle) => {
                let fall = faelle.faelle().iter().find(|f| {
                    f.bedingung()
                        .ist()
                        .iter()
                        .any(|w| w.auswahl == katalog.auswahl && w.zeile == zeile)
                })?;
                Some(fall.gleichungsgroessen().iter().all(|g| *g == groesse))
            }
            _ => None,
        }
    }

    /// Ob irgendeine Zelle der Spalte `groesse` die Größe frei lässt.
    #[must_use]
    pub fn spalte_hat_freie_zellen(&self, groesse: GroesseId<E>) -> bool {
        self.kataloge
            .iter()
            .find_map(|k| {
                let spalte = k.spalten.iter().position(|(g, _)| *g == groesse)?;
                Some(
                    k.freigaben
                        .get(spalte)
                        .is_some_and(|f| f.iter().any(Option::is_some)),
                )
            })
            .unwrap_or(false)
    }

    /// Die freie Zelle der Spalte `groesse` in Zeile `zeile`, wie sie im Text steht (`-`,
    /// `12..40`, `from (1, 2)`), in der Einheit des Kopfs; `None` für eine setzende Zelle.
    #[must_use]
    pub fn schreibe_zelle(&self, groesse: GroesseId<E>, zeile: usize) -> Option<String> {
        let katalog = self
            .kataloge
            .iter()
            .find(|k| k.spalten.iter().any(|(g, _)| *g == groesse))?;
        let spalte = katalog.spalten.iter().position(|(g, _)| *g == groesse)?;
        self.katalogzelle(katalog, spalte, zeile)
    }

    /// Was die Zelle der Spalte `groesse` in der Zeile `zeile` der Größe lässt, wenn sie sie
    /// frei lässt (`-`, Grenzen, Reihe); `None`, wenn die Zelle die Größe setzt oder die
    /// Größe keine Spalte ist.
    #[must_use]
    pub fn zelle_frei(&self, groesse: GroesseId<E>, zeile: usize) -> Option<&Freigabe> {
        let katalog = self
            .kataloge
            .iter()
            .find(|k| k.spalten.iter().any(|(g, _)| *g == groesse))?;
        let spalte = katalog.spalten.iter().position(|(g, _)| *g == groesse)?;
        katalog.freigabe(spalte, zeile)
    }

    /// Die Tabelle, deren Skizzenplatz die Formel der Größe in Fälle je Zeile aufgelöst hat
    /// (`quantity A = area(Profil)`): Die Größe ist dann wie eine Formelspalte der Tabelle.
    #[must_use]
    pub fn platz_tabelle(&self, groesse: GroesseId<E>) -> Option<AuswahlId<E>> {
        self.skizzenplaetze.iter().find_map(|p| {
            p.bloecke
                .iter()
                .filter_map(|b| match self.block(*b)?.inhalt() {
                    Inhalt::Faelle(f) => Some(f),
                    _ => None,
                })
                .any(|f| {
                    f.faelle()
                        .iter()
                        .any(|fall| fall.links().groessen() == [groesse])
                })
                .then_some(p.auswahl)
        })
    }

    /// Zu welcher Variantentabelle eine Größe als Spalte gehört, und ob die Spalte nur Zahlen
    /// hat oder mindestens eine Formel. `None` für eine Größe, die keine Spalte ist. Gilt auch
    /// für Größen in Teilen (`s1.E` gehört `s1.Werkstoff`). Eine Größe, deren Formel einen
    /// Skizzenplatz nennt, ist keine Spalte: der Tabelle gehört nur, was ihr Kopf erklärt.
    #[must_use]
    pub fn spalte_von(&self, groesse: GroesseId<E>) -> Option<(AuswahlId<E>, Zellenart)> {
        let katalog = self
            .kataloge
            .iter()
            .find(|k| k.spalten.iter().any(|(g, _)| *g == groesse))?;
        let (_, block) = katalog.spalten.iter().find(|(g, _)| *g == groesse)?;
        let art = match self.block(*block)?.inhalt() {
            Inhalt::Katalogspalte { .. } => Zellenart::Zahl,
            _ => Zellenart::Formel,
        };
        Some((katalog.auswahl, art))
    }

    /// Die Zeilen einer Zahlspalte, deren Zelle `wert` ist (in der Einheit der Größe, mit
    /// der Toleranz von Rundungsfehlern). Leer für eine Größe, die keine Zahlspalte ist.
    #[must_use]
    pub fn zeilen_mit_wert(&self, groesse: GroesseId<E>, wert: f64) -> Vec<usize> {
        let Some(katalog) = self
            .kataloge
            .iter()
            .find(|k| k.spalten.iter().any(|(g, _)| *g == groesse))
        else {
            return Vec::new();
        };
        let Some((_, block)) = katalog.spalten.iter().find(|(g, _)| *g == groesse) else {
            return Vec::new();
        };
        let Some(Inhalt::Katalogspalte { werte, .. }) = self.block(*block).map(Block::inhalt)
        else {
            return Vec::new();
        };
        werte
            .iter()
            .enumerate()
            .filter(|(_, w)| {
                (**w - wert).abs() <= 1e-9 * wert.abs().max(w.abs()).max(f64::MIN_POSITIVE)
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// Der Katalog, zu dem ein Block als Spalte gehört.
    #[must_use]
    pub fn katalog_von(&self, block: BlockId<E>) -> Option<&Katalog<E>> {
        match self.block(block)?.inhalt() {
            Inhalt::Katalogspalte { auswahl, .. } => self
                .kataloge
                .iter()
                .find(|k| k.auswahl == *auswahl && k.spalten.iter().any(|(_, b)| *b == block)),
            // Eine Spalte mit Formeln ist ein Fallblock der Tabelle.
            Inhalt::Faelle(_) => self
                .kataloge
                .iter()
                .find(|k| k.spalten.iter().any(|(_, b)| *b == block)),
            _ => None,
        }
    }

    /// Je Zeile einer Tabelle die Größen, die ihre Zellen lesen: die Größen in den
    /// Formeln der Zeile (ohne die Spaltengrößen selbst), aufsteigend ohne Doppelte. Leer je
    /// Zeile für eine Tabelle ohne Formeln; leer für eine fremde Kennung.
    #[must_use]
    pub fn zeilengroessen(&self, tabelle: AuswahlId<E>) -> Vec<Vec<GroesseId<E>>> {
        let Some(auswahl) = self.auswahl(tabelle) else {
            return Vec::new();
        };
        let mut je_zeile = vec![std::collections::BTreeSet::new(); auswahl.zeilen.len()];
        let bloecke = self
            .kataloge
            .iter()
            .filter(|k| k.auswahl == tabelle)
            .flat_map(|k| k.spalten.iter().map(|(_, b)| *b))
            .chain(
                self.skizzenplaetze
                    .iter()
                    .filter(|p| p.auswahl == tabelle)
                    .flat_map(|p| p.bloecke.iter().copied()),
            );
        for block in bloecke {
            let Some(Inhalt::Faelle(faelle)) = self.block(block).map(Block::inhalt) else {
                continue;
            };
            for fall in faelle.faelle() {
                let Bedingung::Wenn { ist, .. } = fall.bedingung() else {
                    continue;
                };
                for wahl in ist.iter().filter(|w| w.auswahl == tabelle) {
                    if let Some(menge) = je_zeile.get_mut(wahl.zeile) {
                        menge.extend(fall.rechts().groessen());
                    }
                }
            }
        }
        je_zeile
            .into_iter()
            .map(|m| m.into_iter().collect())
            .collect()
    }

    /// Je Spalte einer Tabelle (in der Reihenfolge von [`Katalog::spalten`]) die Größen, die
    /// die Formeln in den Zellen ihrer Spalte lesen, aufsteigend ohne Doppelte; ohne die
    /// Spaltengrößen selbst. Leer für eine fremde Kennung.
    #[must_use]
    pub fn spaltengroessen_gelesen(&self, tabelle: AuswahlId<E>) -> Vec<Vec<GroesseId<E>>> {
        let Some(katalog) = self.kataloge.iter().find(|k| k.auswahl == tabelle) else {
            return Vec::new();
        };
        let eigene: Vec<GroesseId<E>> = katalog.spalten.iter().map(|(g, _)| *g).collect();
        katalog
            .spalten
            .iter()
            .map(|(_, block)| {
                let mut menge = std::collections::BTreeSet::new();
                if let Some(Inhalt::Faelle(faelle)) = self.block(*block).map(Block::inhalt) {
                    for fall in faelle.faelle() {
                        let Bedingung::Wenn { ist, .. } = fall.bedingung() else {
                            continue;
                        };
                        if ist.iter().any(|w| w.auswahl == tabelle) {
                            menge.extend(fall.rechts().groessen());
                        }
                    }
                }
                menge.retain(|g| !eigene.contains(g));
                menge.into_iter().collect()
            })
            .collect()
    }

    /// Name einer Auswahl oder ihre Kennung, für Meldungen.
    pub(crate) fn auswahlname_oder_kennung(&self, id: AuswahlId<E>) -> String {
        self.auswahl(id)
            .map_or_else(|| format!("{id:?}"), |a| a.name.clone())
    }

    /// Alle Größen.
    #[must_use]
    pub fn groessen(&self) -> &TypVec<GroesseId<E>, Groesse> {
        &self.groessen
    }

    /// Laufgrößen und Verläufe (`domain`, `quantity w(x)`).
    #[must_use]
    pub fn laeufe(&self) -> &crate::feld::Laeufe<E> {
        &self.laeufe
    }

    /// Ob `name` eine geteilte Laufgröße dieses Netzes ist (`domain Time [s]`).
    #[must_use]
    pub fn ist_geteilte_laufgroesse(&self, name: &str) -> bool {
        self.groesse_id(name)
            .and_then(|g| self.laeufe.rolle(g))
            .and_then(|r| match r {
                crate::feld::Feldrolle::Laufgroesse(l) => self.laeufe.lauf(l),
                crate::feld::Feldrolle::Feld(_) => None,
            })
            .is_some_and(|l| l.geteilt().is_some())
    }

    /// Rolle einer Größe für Verläufe; `None` für eine gewöhnliche Größe.
    #[must_use]
    pub fn feldrolle(&self, groesse: GroesseId<E>) -> Option<crate::feld::Feldrolle<E>> {
        self.laeufe.rolle(groesse)
    }

    /// Ob der Block im stationären Modell ruht: Er liest Stellen- oder Kennwerte eines
    /// Verlaufs über einer Laufgröße ohne Spanne. Die Struktur lässt ihn aus.
    #[must_use]
    pub fn ruht(&self, block: BlockId<E>) -> bool {
        self.ruhend.contains(&block)
    }

    /// Im stationären Modell die Größen, die nur ruhende Blöcke bestimmen (`s_0`,
    /// `t_95`): Die Antwort zeigt sie als „nur mit Zeitspanne“. Sonst leer.
    #[must_use]
    pub fn nur_mit_spanne(&self) -> &[GroesseId<E>] {
        &self.nur_mit_spanne
    }

    /// Im stationären Modell die Anfangswerte: Größen aus [`Modell::nur_mit_spanne`], die
    /// ein Block der Form `w(0) = w_0` oder `der(w, n)(0) = w_0` bestimmt. Stationär ist
    /// `w_0` der Wert von `w` (Ordnung 0) oder 0 (Ableitung). Sonst leer.
    #[must_use]
    pub fn anfangswerte(&self) -> &[zeit::Anfangswert<E>] {
        &self.anfangswerte
    }

    /// Im stationären Modell: ob ein Block eine Ableitung über eine geteilte Laufgröße
    /// nennt, die stationär 0 ist (Speicher sind eingeschwungen). Sonst `false`.
    #[must_use]
    pub fn hat_speicher(&self) -> bool {
        self.speicher
    }

    /// Die Feldsysteme der Laufgrößen mit ihren freien Werten (leer in der Beschreibung
    /// eines Bausteins).
    #[must_use]
    pub fn feldsystem(&self) -> &crate::feld::Feldsystem {
        &self.feldsystem
    }

    /// Alle Blöcke.
    #[must_use]
    pub fn bloecke(&self) -> &TypVec<BlockId<E>, Block<E>> {
        &self.bloecke
    }

    /// Alle Punkte.
    #[must_use]
    pub fn punkte(&self) -> &[Punkt<E>] {
        &self.punkte
    }

    /// Größe zur Kennung, `None` bei fremder Kennung.
    #[must_use]
    pub fn groesse(&self, id: GroesseId<E>) -> Option<&Groesse> {
        self.groessen.get(id)
    }

    /// Alle Datenreihen.
    #[must_use]
    pub fn datenreihen(&self) -> &TypVec<DatenreiheId, Datenreihe<E>> {
        &self.datenreihen
    }

    /// Datenreihe zur Kennung, `None` bei fremder Kennung.
    #[must_use]
    pub fn datenreihe(&self, id: DatenreiheId) -> Option<&Datenreihe<E>> {
        self.datenreihen.get(id)
    }

    /// Kennung der Datenreihe mit diesem Namen.
    #[must_use]
    pub fn datenreihe_id(&self, name: &str) -> Option<DatenreiheId> {
        self.datenreihe_namen.get(gefaltet(name).as_ref()).copied()
    }

    /// Die Blöcke mit mehreren Zeilen dieser Ebene in der Reihenfolge des Texts
    /// ([`crate::gruppe`]); der Platz ist die Nummer der [`GruppenId`].
    #[must_use]
    pub fn gruppen(&self) -> &[Gruppe<E>] {
        &self.gruppen
    }

    /// Die Gruppe zur Kennung, `None` bei fremder Kennung.
    #[must_use]
    pub fn gruppe(&self, id: GruppenId<E>) -> Option<&Gruppe<E>> {
        self.gruppen.get(id.nummer())
    }

    /// Kennung der Gruppe mit diesem Namen.
    #[must_use]
    pub fn gruppe_id(&self, name: &str) -> Option<GruppenId<E>> {
        let platz = *self.gruppen_namen.get(gefaltet(name.trim()).as_ref())?;
        GruppenId::aus_nummer(platz)
    }

    /// Die Gruppe, zu deren Zeilen der Block gehört; `None` für einen einzeiligen Block.
    #[must_use]
    pub fn gruppe_von_block(&self, block: BlockId<E>) -> Option<GruppenId<E>> {
        GruppenId::aus_nummer(*self.gruppe_je_block.get(&block)?)
    }

    /// Block zur Kennung, `None` bei fremder Kennung.
    #[must_use]
    pub fn block(&self, id: BlockId<E>) -> Option<&Block<E>> {
        self.bloecke.get(id)
    }

    /// Kennung der Größe mit diesem Namen.
    #[must_use]
    pub fn groesse_id(&self, name: &str) -> Option<GroesseId<E>> {
        self.groesse_namen.get(gefaltet(name).as_ref()).copied()
    }

    /// Die Verläufe mit Fällen, deren Ableitung gebraucht wird.
    #[must_use]
    pub(crate) fn formelableitungen(&self) -> &[ableiten::FormelAbleitung] {
        &self.formelableitungen
    }

    /// Die Größen, die eine Skizze abtasten: welche Funktion, welche Skizze, über welcher
    /// Laufgröße, mit welchem Bezugspunkt und mit welchen Abschnittsgrenzen.
    #[must_use]
    pub fn abtastungen(&self) -> &[Abtastung<E>] {
        &self.abtastungen
    }

    /// Der Block, der eine Abtastfunktion mit Stelle absenkt (`top(S, a)`).
    pub(crate) fn abtastblock(&self, block: BlockId<E>) -> Option<&Abtastblock> {
        self.abtastbloecke.get(&block)
    }

    /// Kennung des Blocks mit diesem Namen.
    #[must_use]
    pub fn block_id(&self, name: &str) -> Option<BlockId<E>> {
        self.block_namen
            .get(gefaltet(name).as_ref())
            .or_else(|| self.block_kompakt.get(&ohne_leerraum(name)))
            .copied()
    }

    /// Name einer Größe für Meldungen; bei fremder Kennung deren Kurzform.
    pub(crate) fn name_oder_kennung(&self, id: GroesseId<E>) -> String {
        self.name(id)
            .map_or_else(|| format!("{id:?}"), ToOwned::to_owned)
    }

    /// Name eines Blocks für Meldungen; bei fremder Kennung dessen Kurzform.
    pub(crate) fn blockname_oder_kennung(&self, id: BlockId<E>) -> String {
        self.block(id)
            .map_or_else(|| format!("{id:?}"), |b| b.name().to_owned())
    }

    /// `true`, wenn die Größe zu diesem Modell gehört.
    pub(crate) fn kennt(&self, id: GroesseId<E>) -> bool {
        self.groessen.get(id).is_some()
    }

    /// Punkt mit diesem Namen.
    #[must_use]
    pub fn punkt(&self, name: &str) -> Option<&Punkt<E>> {
        let name = gefaltet(name);
        self.punkte.iter().find(|p| p.name == name)
    }

    /// Name einer Größe, `None` bei fremder Kennung.
    #[must_use]
    pub fn name(&self, id: GroesseId<E>) -> Option<&str> {
        self.groessen.get(id).map(Groesse::name)
    }

    /// Herkunft einer Größe: Pfad der Teile und Name im Baustein.
    #[must_use]
    pub fn herkunft(&self, id: GroesseId<E>) -> Option<Herkunft<'_, E>> {
        let groesse = self.groessen.get(id)?;
        Some(self.herkunft_aus(self.groesse_ursprung.get(id.nummer()), &groesse.name))
    }

    /// Herkunft eines Blocks: Pfad der Teile und Name im Baustein.
    #[must_use]
    pub fn block_herkunft(&self, id: BlockId<E>) -> Option<Herkunft<'_, E>> {
        let block = self.bloecke.get(id)?;
        Some(self.herkunft_aus(self.block_ursprung.get(id.nummer()), &block.name))
    }

    fn herkunft_aus<'m>(
        &'m self,
        ursprung: Option<&'m Option<Ursprung<E>>>,
        name: &'m str,
    ) -> Herkunft<'m, E> {
        match ursprung {
            Some(Some(u)) => Herkunft {
                pfad: self.teile.get(u.teil).map_or(&[], |t| &t.pfad),
                name: &u.name,
            },
            Some(None) | None => Herkunft { pfad: &[], name },
        }
    }

    /// Alle Teile, Eltern vor Kindern.
    #[must_use]
    pub fn teile(&self) -> &TypVec<TeilId<E>, TeilKnoten<E>> {
        &self.teile
    }

    /// Teil zur Kennung.
    #[must_use]
    pub fn teil(&self, id: TeilId<E>) -> Option<&TeilKnoten<E>> {
        self.teile.get(id)
    }

    /// Teile direkt im Modell, die Wurzeln des Baums der Teile.
    pub fn oberste_teile(&self) -> impl Iterator<Item = TeilId<E>> + '_ {
        self.teile
            .iter()
            .filter(|(_, t)| t.pfad.len() == 1)
            .map(|(id, _)| id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ausdruck::lies;

    fn bauer_mit(namen: &[&str]) -> (ModellBauer, Vec<GroesseId>) {
        let mut bauer = ModellBauer::neu();
        let ids = namen
            .iter()
            .map(|n| {
                let positiv = Groesse::neu(*n, "1").mit_bereich(Bereich::ab(0.0).unwrap());
                bauer.groesse(positiv).unwrap()
            })
            .collect();
        (bauer, ids)
    }

    #[test]
    fn baut_alle_fuenf_inhalte() {
        let (mut bauer, ids) = bauer_mit(&["a", "b", "c"]);
        let [a, b, c] = [ids[0], ids[1], ids[2]];
        let formel = |t: &str, bauer: &ModellBauer| lies(t, &|n| bauer.groesse_id(n)).unwrap();
        let links = formel("a*b", &bauer);
        let rechts = formel("c", &bauer);
        bauer
            .block("Abh", Inhalt::Abhaengigkeit { ports: vec![c, a] })
            .unwrap();
        bauer
            .block(
                "Waage",
                Inhalt::Richtung {
                    links: vec![a],
                    rechts: vec![b, c],
                },
            )
            .unwrap();
        bauer
            .block(
                "Stark",
                Inhalt::Staerke {
                    ports: vec![
                        StaerkePort {
                            groesse: a,
                            exponent: 1.0,
                        },
                        StaerkePort {
                            groesse: b,
                            exponent: -0.75,
                        },
                    ],
                },
            )
            .unwrap();
        bauer
            .block(
                "Gl",
                Inhalt::Gleichung {
                    links: links.clone(),
                    rechts: rechts.clone(),
                },
            )
            .unwrap();
        bauer
            .block("Ungl", Inhalt::Ungleichung { links, rechts })
            .unwrap();
        let modell = bauer.fertig();
        assert_eq!(modell.bloecke().len(), 5);
        let ports = |n: &str| modell.block(modell.block_id(n).unwrap()).unwrap().ports();
        assert_eq!(ports("Abh"), vec![a, c]);
        assert_eq!(ports("Waage"), vec![a, b, c]);
        assert_eq!(ports("Stark"), vec![a, b]);
        assert_eq!(ports("Gl"), vec![a, b, c]);
        assert_eq!(ports("Ungl"), vec![a, b, c]);
    }

    #[test]
    fn lehnt_fehlerhafte_eintraege_ab() {
        let (mut bauer, ids) = bauer_mit(&["a"]);
        assert!(matches!(
            bauer.groesse(Groesse::neu("a", "m")),
            Err(ModellFehler::DoppelteGroesse { .. })
        ));
        assert!(matches!(
            bauer.groesse(Groesse::neu("1x", "m")),
            Err(ModellFehler::UngueltigerName { .. })
        ));
        assert!(matches!(
            bauer.groesse(Groesse::neu("pi", "1")),
            Err(ModellFehler::ReservierterName { .. })
        ));
        // Eine leere Abhängigkeit ist ein frisch angelegter Block; leere Formen sonst nicht.
        assert!(
            bauer
                .block("leer", Inhalt::Abhaengigkeit { ports: vec![] })
                .is_ok()
        );
        assert!(matches!(
            bauer.block("leere_staerke", Inhalt::Staerke { ports: vec![] }),
            Err(ModellFehler::LeererBlock { .. })
        ));
        assert!(matches!(
            bauer.block(
                "doppelt",
                Inhalt::Abhaengigkeit {
                    ports: vec![ids[0], ids[0]]
                }
            ),
            Err(ModellFehler::DoppelterPort { .. })
        ));
        let fremd = {
            let (_, andere) = bauer_mit(&["x", "y"]);
            andere[1]
        };
        assert!(matches!(
            bauer.block("fremd", Inhalt::Abhaengigkeit { ports: vec![fremd] }),
            Err(ModellFehler::FremdeKennung { .. })
        ));
        assert!(matches!(
            Bereich::neu(2.0, 1.0),
            Err(ModellFehler::BereichVerkehrt { .. })
        ));
        assert!(matches!(
            bauer.punkt("p", vec![(ids[0], f64::NAN)]),
            Err(ModellFehler::NichtEndlich)
        ));
    }
}
