//! Antwort auf die Frageart "Verhalten" in fester Gestalt: Ergebnis, Waage, Stützen,
//! Reichweite.
//!
//! Eine [`Antwort`] entsteht aus einer [`Loesung`] und enthält nur Kennungen und Zahlen.
//! Darstellung und Texte für Menschen sind Sache von Dienst und App.
//!
//! - **Ergebnis**: je Paar aus gesuchter Größe `z` und bekannter Größe `x`, die auf `z` wirkt,
//!   der [`Einfluss`] und seine [`Richtung`]. Seine [`Wirkform`] folgt aus den Wertarten:
//!   zwischen positiven Größen der Exponent `d ln z / d ln x`, sonst eine der drei Formen
//!   mit Vorzeichen.
//! - **Waage**: derselbe Einfluss, exakt zerlegt nach den Blöcken, in denen `x` steht.
//! - **Stützen**: je gesuchter Größe die bekannten Größen, nach Betrag des bezogenen
//!   Einflusses.
//! - **Nachweise**: je Ungleichung `links <= rechts` ohne Größe mit Vorzeichen die
//!   [`Reichweite`] mit der Auslastung `links / rechts`, sonst der [`Spielraum`] mit dem
//!   Abstand `rechts - links`; je wirkender bekannter Größe der Abstand zur Grenze in erster
//!   Näherung.
//!
//! - **Fälle**: je Fallblock des Ausschnitts der aktive Fall und jeder geprüfte Vergleich
//!   (aller Fälle bis einschließlich des aktiven), bewertet wie ein Nachweis. Wirkung, Waage
//!   und Stützen gelten im aktiven Fall; eine bekannte Größe, die nur über eine Bedingung
//!   wirkt, steht daher in keiner Wirkung, aber in den Grenzabständen der Vergleiche.
//! - **Segmente**: je Kennlinie des Ausschnitts das aktive Segment mit seinen beiden
//!   Stützpunkten. Ein Segment ist kein Fall; Wirkungen gelten mit seiner Steigung.
//!
//! Aufgeführt werden nur bekannte Größen, die strukturell wirken. So bleibt die Antwort
//! dünn, auch wenn viele Nachweise viele eigene bekannte Größen haben.

use crate::innen::Innen;
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};
use std::error::Error;
use std::fmt;

use crate::ausdruck::Ausdruck;
use crate::id::{GroesseId, ZusatzId};
use crate::modell::{Bereich, Groesse, Wertart, Wissensform, Zeilenwahl};
use crate::rechnen::{Loesung, Mass};
use crate::struktur::Seiten;
use crate::wahl::{self, Nachbarn};
use crate::zusatz::{Blockkennung, Blockname};

/// Ab diesem Betrag des bezogenen Einflusses ([`Einfluss::bezogen`]) hat eine Größe einen
/// Einfluss; darunter gilt [`Richtung::KeinEinfluss`].
///
/// Der bezogene Einfluss ist dimensionslos: Änderung je relativer Änderung für positive
/// Größen, je Bereichsbreite für Größen mit Vorzeichen, für den Abstand eines Nachweises
/// je Größenordnung seiner Seiten. Zwischen positiven Größen ist er der Exponent. So gilt
/// dieselbe Schwelle für alle Formen: Sie liegt weit über dem Rundungsrauschen des Lösers
/// (Toleranz 1e-13 je Zeile) und weit unter jeder Wirkung, die ein Mensch bemerkt.
///
/// Bekannte Grenze: Für Größen mit Vorzeichen hängt der bezogene Einfluss von der
/// angegebenen Bereichsbreite ab. Ein sehr weit gefasster Bereich drückt eine echte Wirkung
/// unter die Schwelle (Bereich ±1e9 bei Steigung 1 gibt 5e-10).
pub const SCHWELLE_EINFLUSS: f64 = 1e-9;

/// Richtung, in die eine Größe einer anderen folgt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Richtung {
    /// Wächst `x`, wächst `z` (Exponent über der Schwelle).
    Steigt,
    /// Wächst `x`, fällt `z` (Exponent unter minus der Schwelle).
    Faellt,
    /// Betrag des Exponenten unter [`SCHWELLE_EINFLUSS`].
    KeinEinfluss,
}

impl Richtung {
    /// Richtung eines Exponenten oder eines bezogenen Einflusses.
    #[must_use]
    pub fn aus_exponent(exponent: f64) -> Self {
        if exponent > SCHWELLE_EINFLUSS {
            Self::Steigt
        } else if exponent < -SCHWELLE_EINFLUSS {
            Self::Faellt
        } else {
            Self::KeinEinfluss
        }
    }
}

/// Form der Wirkung einer Größe `x` auf eine Größe `z`, nach ihren Wertarten.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Wirkform {
    /// `z` und `x` positiv: Exponent `d ln z / d ln x` (Prozent je Prozent).
    Exponent,
    /// `z` positiv, `x` mit Vorzeichen: relative Änderung von `z` je Einheit von `x`,
    /// `d ln z / dx`.
    RelativJeEinheit,
    /// `z` mit Vorzeichen, `x` positiv: Änderung von `z` in seinen Einheiten je relativer
    /// Änderung von `x`, `dz / d ln x`.
    EinheitenJeRelativ,
    /// `z` und `x` mit Vorzeichen: Steigung `dz / dx`.
    Steigung,
}

impl Wirkform {
    /// Form der Wirkung von `x` auf `z`.
    #[must_use]
    pub fn aus(z: Wertart, x: Wertart) -> Self {
        match (z, x) {
            (Wertart::Positiv, Wertart::Positiv) => Self::Exponent,
            (Wertart::Positiv, Wertart::MitVorzeichen) => Self::RelativJeEinheit,
            (Wertart::MitVorzeichen, Wertart::Positiv) => Self::EinheitenJeRelativ,
            (Wertart::MitVorzeichen, Wertart::MitVorzeichen) => Self::Steigung,
        }
    }
}

/// Lokaler Einfluss einer Größe auf eine andere: Wert in seiner [`Wirkform`] und Richtung.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Einfluss {
    form: Wirkform,
    wert: f64,
    bezogen: f64,
    richtung: Richtung,
}

impl Einfluss {
    /// Einfluss aus Form, Wert und bezogenem Wert; die Richtung folgt aus dem bezogenen.
    fn neu(form: Wirkform, wert: f64, bezogen: f64) -> Self {
        Self {
            form,
            wert,
            bezogen,
            richtung: Richtung::aus_exponent(bezogen),
        }
    }

    /// Aus der Wirkung `du_z / du_x` im Maß des Lösers.
    pub(crate) fn aus_roh(roh: f64, z: Mass, x: Mass) -> Self {
        Self::neu(
            Wirkform::aus(z.wertart(), x.wertart()),
            umrechnung(z, x) * roh,
            roh,
        )
    }

    /// Form des Werts.
    #[must_use]
    pub fn form(&self) -> Wirkform {
        self.form
    }

    /// Wert am Ort in seiner [`Wirkform`]; zwischen positiven Größen `d ln z / d ln x`.
    #[must_use]
    pub fn wert(&self) -> f64 {
        self.wert
    }

    /// Dimensionsloser Wert: Änderung von `z` je Änderung von `x`, beide relativ (positive
    /// Größen) oder in Bereichsbreiten (Größen mit Vorzeichen); für den Abstand eines
    /// Nachweises bezogen auf die Größenordnung seiner Seiten. Zwischen positiven Größen
    /// gleich [`Einfluss::wert`]. Er bestimmt die Richtung und ordnet die Stützen.
    ///
    /// Für Größen mit Vorzeichen hängt er von der angegebenen Bereichsbreite ab: Ein weiter
    /// gefasster Bereich macht ihn kleiner, bis unter [`SCHWELLE_EINFLUSS`], und die
    /// Reihenfolge der Stützen hängt dann von den Bereichen ab.
    #[must_use]
    pub fn bezogen(&self) -> f64 {
        self.bezogen
    }

    /// Richtung des Einflusses.
    #[must_use]
    pub fn richtung(&self) -> Richtung {
        self.richtung
    }
}

/// Faktor von `du_z / du_x` zur Wirkung in ihrer Form: `einheit(z) / einheit(x)`.
fn umrechnung(z: Mass, x: Mass) -> f64 {
    z.einheit() / x.einheit()
}

/// Beitrag eines Blocks zum Einfluss (ein Wirkpfad der Waage), in dessen Form.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beitrag {
    block: Blockkennung,
    wert: f64,
}

impl Beitrag {
    /// Der Block, in dem die bekannte Größe steht: ein Block des Modells oder ein
    /// Zusatzblock der Frage.
    #[must_use]
    pub fn block(&self) -> Blockkennung {
        self.block
    }

    /// Sein Anteil am Einfluss, in dessen [`Wirkform`]. Rückkopplungen über andere Blöcke
    /// sind enthalten.
    #[must_use]
    pub fn wert(&self) -> f64 {
        self.wert
    }
}

/// Wirkung einer bekannten Größe auf eine gesuchte: Einfluss und Waage.
#[derive(Debug, Clone, PartialEq)]
pub struct Wirkung {
    bekannt: GroesseId,
    einfluss: Einfluss,
    waage: Vec<Beitrag>,
}

impl Wirkung {
    /// Die bekannte Größe.
    #[must_use]
    pub fn bekannt(&self) -> GroesseId {
        self.bekannt
    }

    /// Einfluss der bekannten auf die gesuchte Größe.
    #[must_use]
    pub fn einfluss(&self) -> Einfluss {
        self.einfluss
    }

    /// Beiträge der Blöcke, von denen die gesuchte Größe abhängt und in denen die bekannte
    /// Größe steht, nach Betrag absteigend, in der Form des Einflusses. Ihre Summe ist der
    /// Einfluss.
    #[must_use]
    pub fn waage(&self) -> &[Beitrag] {
        &self.waage
    }
}

/// Wie genau ein Wert gilt: die schwächste Wissensform der Blöcke, von denen er abhängt.
/// Eine Antwort ist nie genauer als ihr schwächster Block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kennzeichnung {
    form: Wissensform,
    bloecke: Vec<Blockkennung>,
}

impl Kennzeichnung {
    /// Die schwächste Wissensform auf dem Weg. In einer gelösten Frage
    /// [`Wissensform::Staerke`] oder [`Wissensform::Verlauf`]; bei Stärke ist der Wert eine
    /// Näherung um den Bezug der Frage ([`Antwort::bezug`]).
    #[must_use]
    pub fn form(&self) -> Wissensform {
        self.form
    }

    /// Die Blöcke dieser Form auf dem Weg, in Lösungsreihenfolge; leer bei
    /// [`Wissensform::Verlauf`].
    #[must_use]
    pub fn bloecke(&self) -> &[Blockkennung] {
        &self.bloecke
    }

    /// `true`, wenn der Wert eine Näherung um den Bezug ist.
    #[must_use]
    pub fn ist_naeherung(&self) -> bool {
        self.form < Wissensform::Verlauf
    }
}

/// Ergebnis für eine gesuchte Größe.
#[derive(Debug, Clone, PartialEq)]
pub struct Ergebnis {
    gesucht: GroesseId,
    wert: f64,
    wirkungen: Vec<Wirkung>,
    kennzeichnung: Kennzeichnung,
    nachbarn: Option<Nachbarn>,
}

impl Ergebnis {
    /// Die gesuchte Größe.
    #[must_use]
    pub fn gesucht(&self) -> GroesseId {
        self.gesucht
    }

    /// Ihr Wert am Ort.
    #[must_use]
    pub fn wert(&self) -> f64 {
        self.wert
    }

    /// Wirkung jeder bekannten Größe, die strukturell auf die gesuchte wirkt, in der
    /// Reihenfolge des Ausschnitts. Ein Einfluss mit [`Richtung::KeinEinfluss`] ist hier eine
    /// numerische Null; bekannte Größen ohne Weg zur gesuchten fehlen.
    #[must_use]
    pub fn wirkungen(&self) -> &[Wirkung] {
        &self.wirkungen
    }

    /// Wirkung einer bestimmten bekannten Größe.
    #[must_use]
    pub fn wirkung(&self, bekannt: GroesseId) -> Option<&Wirkung> {
        self.wirkungen.iter().find(|w| w.bekannt == bekannt)
    }

    /// Wie genau der Wert gilt.
    #[must_use]
    pub fn kennzeichnung(&self) -> &Kennzeichnung {
        &self.kennzeichnung
    }

    /// Für eine Größe mit Wertemenge: die erlaubten Werte um den stetig gelösten Wert.
    /// Gerundet wird nicht. `None` für eine stetige Größe.
    #[must_use]
    pub fn nachbarn(&self) -> Option<Nachbarn> {
        self.nachbarn
    }
}

/// Unschärfe einer Stütze: das Band der gesuchten Größe (oder eines Nachweises), wenn nur
/// diese unsichere bekannte Größe ihren Bereich durchläuft und alle anderen an ihrem Wert
/// bleiben. Aus [`crate::unschaerfe`]; die Antwort selbst rechnet sie nicht.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Unschaerfe {
    kleinster: (f64, f64),
    groesster: (f64, f64),
}

impl Unschaerfe {
    /// Aus dem kleinsten und dem größten Wert, je mit dem Wert der unsicheren Größe dort.
    pub(crate) fn neu(kleinster: (f64, f64), groesster: (f64, f64)) -> Self {
        Self {
            kleinster,
            groesster,
        }
    }

    /// Der kleinste Wert des Ziels.
    #[must_use]
    pub fn kleinster(&self) -> f64 {
        self.kleinster.0
    }

    /// Der größte Wert des Ziels.
    #[must_use]
    pub fn groesster(&self) -> f64 {
        self.groesster.0
    }

    /// Der Wert der unsicheren Größe, an dem das Ziel am kleinsten ist.
    #[must_use]
    pub fn bei_kleinstem(&self) -> f64 {
        self.kleinster.1
    }

    /// Der Wert der unsicheren Größe, an dem das Ziel am größten ist.
    #[must_use]
    pub fn bei_groesstem(&self) -> f64 {
        self.groesster.1
    }

    /// Breite des Bands `größter - kleinster`.
    #[must_use]
    pub fn breite(&self) -> f64 {
        self.groesster.0 - self.kleinster.0
    }
}

/// Eine bekannte Größe, auf die sich eine gesuchte stützt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stuetze {
    bekannt: GroesseId,
    einfluss: Einfluss,
    unschaerfe: Option<Unschaerfe>,
}

impl Stuetze {
    /// Die bekannte Größe.
    #[must_use]
    pub fn bekannt(&self) -> GroesseId {
        self.bekannt
    }

    /// Einfluss dieser Größe auf die gesuchte.
    #[must_use]
    pub fn einfluss(&self) -> Einfluss {
        self.einfluss
    }

    /// Der Anteil der bekannten Größe an der Unschärfe der gesuchten; `None`, solange
    /// [`Antwort::mit_unschaerfe`] ihn nicht eingetragen hat, und für jede Größe, die
    /// nicht unsicher mit Bereich ist.
    #[must_use]
    pub fn unschaerfe(&self) -> Option<Unschaerfe> {
        self.unschaerfe
    }
}

/// Stützen einer gesuchten Größe.
#[derive(Debug, Clone, PartialEq)]
pub struct Stuetzen {
    gesucht: GroesseId,
    liste: Vec<Stuetze>,
    wahlen: Vec<Zeilenwahl>,
}

impl Stuetzen {
    /// Die gesuchte Größe.
    #[must_use]
    pub fn gesucht(&self) -> GroesseId {
        self.gesucht
    }

    /// Die wirkenden bekannten Größen nach Betrag des bezogenen Einflusses
    /// ([`Einfluss::bezogen`]) absteigend; bei gleichem Betrag in der Reihenfolge des
    /// Ausschnitts.
    #[must_use]
    pub fn liste(&self) -> &[Stuetze] {
        &self.liste
    }

    /// Die Auswahlen, auf die sich die gesuchte Größe stützt, mit ihrer Wahl, aufsteigend
    /// nach Auswahl. Eine Auswahl hat keinen Einfluss als Zahl; was eine andere Zeile
    /// ändert, steht in [`crate::Wirkungen`].
    #[must_use]
    pub fn wahlen(&self) -> &[Zeilenwahl] {
        &self.wahlen
    }
}

/// Zustand eines Nachweises am Ort.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Zustand {
    /// `links <= rechts` (Abstand mindestens null).
    Erfuellt,
    /// `links > rechts` (Abstand negativ).
    Verletzt,
}

/// Kleinster Faktor, den [`AbstandErsterOrdnung::Faktor`] noch nennt; darunter
/// [`AbstandErsterOrdnung::Fern`].
pub const FAKTOR_NAH_MIN: f64 = 0.1;
/// Größter Faktor, den [`AbstandErsterOrdnung::Faktor`] noch nennt; darüber
/// [`AbstandErsterOrdnung::Fern`].
pub const FAKTOR_NAH_MAX: f64 = 10.0;

/// Abstand zur Grenze über eine bekannte Größe, in erster Näherung: Das Maß des Nachweises
/// (`ln` der Auslastung oder der Abstand) wird mit dem Einfluss am Ort fortgeschrieben, bis
/// es die Grenze erreicht (`eta = 1` oder Abstand null). Die Form folgt der Wertart der
/// bekannten Größe: ein Faktor für positive, ein Wert für Größen mit Vorzeichen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AbstandErsterOrdnung {
    /// Faktor, mit dem die positive bekannte Größe zu multiplizieren ist, zwischen
    /// [`FAKTOR_NAH_MIN`] und [`FAKTOR_NAH_MAX`]; mit Auslastung `f = eta^(-1/exponent)`.
    /// Gültig, solange der Einfluss auf dem Weg dorthin etwa gleich bleibt.
    Faktor(f64),
    /// Wert, den die bekannte Größe mit Vorzeichen an der Grenze hätte, innerhalb ihres
    /// Bereichs. Gültig, solange der Einfluss auf dem Weg dorthin etwa gleich bleibt.
    Wert(f64),
    /// Der Faktor läge außerhalb von [`FAKTOR_NAH_MIN`] bis [`FAKTOR_NAH_MAX`], der Wert
    /// außerhalb des Bereichs; so weit trägt die erste Näherung nicht.
    Fern,
    /// Der Einfluss ist [`Richtung::KeinEinfluss`]: Die Größe verschiebt das Maß des
    /// Nachweises am Ort nicht.
    KeinEinfluss,
}

impl AbstandErsterOrdnung {
    /// Aus dem Maß des Nachweises (`ln eta` oder Abstand mit umgekehrtem Vorzeichen, so
    /// dass die Grenze bei null liegt und positive Werte verletzt sind), seiner Ableitung
    /// nach `u` der bekannten Größe und dem Maß der Größe.
    fn aus(ueberschuss: f64, je_u: f64, richtung: Richtung, x: f64, bereich: Bereichslage) -> Self {
        match richtung {
            Richtung::KeinEinfluss => Self::KeinEinfluss,
            Richtung::Steigt | Richtung::Faellt => {
                let du = -ueberschuss / je_u;
                match bereich.mass {
                    Mass::Log => {
                        let faktor = du.exp();
                        if faktor.is_finite() && (FAKTOR_NAH_MIN..=FAKTOR_NAH_MAX).contains(&faktor)
                        {
                            Self::Faktor(faktor)
                        } else {
                            Self::Fern
                        }
                    }
                    Mass::Linear { breite } => {
                        let wert = x + du * breite;
                        if wert.is_finite() && bereich.bereich.is_some_and(|b| b.enthaelt(wert)) {
                            Self::Wert(wert)
                        } else {
                            Self::Fern
                        }
                    }
                }
            }
        }
    }
}

/// Maß und Bereich einer bekannten Größe, für den Abstand zur Grenze.
#[derive(Debug, Clone, Copy)]
struct Bereichslage {
    mass: Mass,
    bereich: Option<Bereich>,
}

/// Grenzabstand über eine bekannte Größe, die über die Ports des Nachweises auf sein Maß
/// (Auslastung oder Abstand) wirkt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grenzabstand {
    bekannt: GroesseId,
    einfluss: Einfluss,
    abstand: AbstandErsterOrdnung,
}

impl Grenzabstand {
    /// Die bekannte Größe.
    #[must_use]
    pub fn bekannt(&self) -> GroesseId {
        self.bekannt
    }

    /// Einfluss dieser Größe auf das Maß des Nachweises: auf die Auslastung (positiv) oder
    /// auf den Abstand (mit Vorzeichen, in den Einheiten der Ungleichung).
    #[must_use]
    pub fn einfluss(&self) -> Einfluss {
        self.einfluss
    }

    /// Abstand zur Grenze in erster Näherung.
    #[must_use]
    pub fn abstand(&self) -> AbstandErsterOrdnung {
        self.abstand
    }
}

/// Reichweite eines Nachweises `links <= rechts` am Ort.
#[derive(Debug, Clone, PartialEq)]
pub struct Reichweite {
    links: f64,
    rechts: f64,
    auslastung: f64,
    zustand: Zustand,
    abstaende: Vec<Grenzabstand>,
}

impl Reichweite {
    /// Wert der linken Seite.
    #[must_use]
    pub fn links(&self) -> f64 {
        self.links
    }

    /// Wert der rechten Seite.
    #[must_use]
    pub fn rechts(&self) -> f64 {
        self.rechts
    }

    /// Auslastung `eta = links / rechts`.
    #[must_use]
    pub fn auslastung(&self) -> f64 {
        self.auslastung
    }

    /// Erfüllt oder verletzt.
    #[must_use]
    pub fn zustand(&self) -> Zustand {
        self.zustand
    }

    /// Grenzabstand je bekannter Größe, die über die Ports auf die Auslastung wirkt, in der
    /// Reihenfolge des Ausschnitts. Andere bekannte Größen fehlen.
    #[must_use]
    pub fn abstaende(&self) -> &[Grenzabstand] {
        &self.abstaende
    }

    /// Grenzabstand über eine bestimmte bekannte Größe; `None`, wenn sie nicht über die
    /// Ports wirkt.
    #[must_use]
    pub fn abstand(&self, bekannt: GroesseId) -> Option<&Grenzabstand> {
        self.abstaende.iter().find(|a| a.bekannt == bekannt)
    }
}

/// Spielraum eines Nachweises `links <= rechts` mit einer Größe mit Vorzeichen: Statt einer
/// Auslastung, die bei Seiten nahe null oder mit Vorzeichenwechsel nichts sagt, der Abstand
/// `rechts - links` in den Einheiten der Ungleichung.
#[derive(Debug, Clone, PartialEq)]
pub struct Spielraum {
    links: f64,
    rechts: f64,
    zustand: Zustand,
    abstaende: Vec<Grenzabstand>,
}

impl Spielraum {
    /// Wert der linken Seite (beansprucht).
    #[must_use]
    pub fn links(&self) -> f64 {
        self.links
    }

    /// Wert der rechten Seite (zulässig).
    #[must_use]
    pub fn rechts(&self) -> f64 {
        self.rechts
    }

    /// Abstand `rechts - links`: zulässige minus beanspruchte Seite, erfüllt ab null.
    #[must_use]
    pub fn abstand(&self) -> f64 {
        self.rechts - self.links
    }

    /// Erfüllt oder verletzt.
    #[must_use]
    pub fn zustand(&self) -> Zustand {
        self.zustand
    }

    /// Grenzabstand je bekannter Größe, die über die Ports auf den Abstand wirkt, in der
    /// Reihenfolge des Ausschnitts. Andere bekannte Größen fehlen.
    #[must_use]
    pub fn grenzabstaende(&self) -> &[Grenzabstand] {
        &self.abstaende
    }

    /// Grenzabstand über eine bestimmte bekannte Größe; `None`, wenn sie nicht über die
    /// Ports wirkt.
    #[must_use]
    pub fn grenzabstand(&self, bekannt: GroesseId) -> Option<&Grenzabstand> {
        self.abstaende.iter().find(|a| a.bekannt == bekannt)
    }
}

/// Bewertung eines Nachweises am Ort, nach den Wertarten seiner Größen.
#[derive(Debug, Clone, PartialEq)]
pub enum Bewertung {
    /// Keine Größe des Nachweises hat ein Vorzeichen: Auslastung.
    Auslastung(Reichweite),
    /// Mindestens eine Größe hat ein Vorzeichen: Abstand.
    Abstand(Spielraum),
}

impl Bewertung {
    /// Erfüllt oder verletzt.
    #[must_use]
    pub fn zustand(&self) -> Zustand {
        match self {
            Self::Auslastung(r) => r.zustand,
            Self::Abstand(s) => s.zustand,
        }
    }

    /// Die Reichweite, wenn der Nachweis eine Auslastung hat.
    #[must_use]
    pub fn auslastung(&self) -> Option<&Reichweite> {
        match self {
            Self::Auslastung(r) => Some(r),
            Self::Abstand(_) => None,
        }
    }

    /// Der Spielraum, wenn der Nachweis einen Abstand hat.
    #[must_use]
    pub fn abstand(&self) -> Option<&Spielraum> {
        match self {
            Self::Auslastung(_) => None,
            Self::Abstand(s) => Some(s),
        }
    }

    /// Grenzabstände je wirkender bekannter Größe.
    #[must_use]
    pub fn grenzabstaende(&self) -> &[Grenzabstand] {
        match self {
            Self::Auslastung(r) => &r.abstaende,
            Self::Abstand(s) => &s.abstaende,
        }
    }
}

/// Ein geprüfter Vergleich der Bedingung eines Falls, bewertet wie ein Nachweis: erfüllt
/// heißt, der Vergleich trifft zu. `a > b` wird als `b < a` bewertet, `a >= b` als `b <= a`.
#[derive(Debug, Clone, PartialEq)]
pub struct Fallpruefung {
    fall: usize,
    vergleich: usize,
    bewertung: Result<Bewertung, NachweisFehler>,
}

impl Fallpruefung {
    /// Nummer des Falls im Fallblock, ab 0.
    #[must_use]
    pub fn fall(&self) -> usize {
        self.fall
    }

    /// Nummer des Vergleichs in der Bedingung des Falls, ab 0.
    #[must_use]
    pub fn vergleich(&self) -> usize {
        self.vergleich
    }

    /// Bewertung am Ort.
    ///
    /// # Errors
    /// [`NachweisFehler`], wenn der Vergleich am Ort nicht auswertbar ist.
    pub fn bewertung(&self) -> Result<&Bewertung, &NachweisFehler> {
        self.bewertung.as_ref()
    }
}

/// Eine geprüfte Wahl `Auswahl is Zeile` der Bedingung eines Falls. Sie trifft zu oder
/// nicht; einen Abstand hat sie nicht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wahlpruefung {
    fall: usize,
    wahl: Zeilenwahl,
    trifft_zu: bool,
}

impl Wahlpruefung {
    /// Nummer des Falls im Fallblock, ab 0.
    #[must_use]
    pub fn fall(&self) -> usize {
        self.fall
    }

    /// Die geprüfte Wahl: Auswahl und Zeile der Bedingung.
    #[must_use]
    pub fn wahl(&self) -> Zeilenwahl {
        self.wahl
    }

    /// Ob die Auswahl am Ort diese Zeile hat.
    #[must_use]
    pub fn trifft_zu(&self) -> bool {
        self.trifft_zu
    }
}

/// Stand eines Fallblocks am Ort: der aktive Fall und die geprüften Vergleiche und Wahlen.
#[derive(Debug, Clone, PartialEq)]
pub struct Fallstand {
    block: Blockkennung,
    aktiv: usize,
    pruefungen: Vec<Fallpruefung>,
    wahlpruefungen: Vec<Wahlpruefung>,
}

impl Fallstand {
    /// Der Fallblock.
    #[must_use]
    pub fn block(&self) -> Blockkennung {
        self.block
    }

    /// Nummer des aktiven Falls, ab 0.
    #[must_use]
    pub fn aktiv(&self) -> usize {
        self.aktiv
    }

    /// Jeder Vergleich der Fälle bis einschließlich des aktiven, in der Reihenfolge des
    /// Blocks. Bei den Fällen vor dem aktiven ist mindestens ein Vergleich verletzt oder
    /// eine Wahl trifft nicht zu, beim aktiven sind alle erfüllt. Die Vergleiche eines Falls,
    /// dessen Wahl nicht zutrifft, fehlen: Sie entscheiden nichts.
    #[must_use]
    pub fn pruefungen(&self) -> &[Fallpruefung] {
        &self.pruefungen
    }

    /// Jede Wahl `Auswahl is Zeile` der Fälle bis einschließlich des aktiven, in der
    /// Reihenfolge des Blocks.
    #[must_use]
    pub fn wahlpruefungen(&self) -> &[Wahlpruefung] {
        &self.wahlpruefungen
    }
}

/// Stand einer Kennlinie am Ort: das aktive Segment mit seinen beiden Stützpunkten.
/// Segmentwechsel sind keine Fälle; die Antwort nennt sie nur.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segmentstand {
    block: Blockkennung,
    segment: usize,
    von: (f64, f64),
    bis: (f64, f64),
}

impl Segmentstand {
    /// Die Kennlinie.
    #[must_use]
    pub fn block(&self) -> Blockkennung {
        self.block
    }

    /// Nummer des aktiven Segments, ab 0.
    #[must_use]
    pub fn segment(&self) -> usize {
        self.segment
    }

    /// Unterer Stützpunkt `(x, y)` des Segments.
    #[must_use]
    pub fn von(&self) -> (f64, f64) {
        self.von
    }

    /// Oberer Stützpunkt `(x, y)` des Segments.
    #[must_use]
    pub fn bis(&self) -> (f64, f64) {
        self.bis
    }
}

/// Ein Nachweis der Frage mit seiner Bewertung oder dem Grund, warum sie fehlt.
#[derive(Debug, Clone, PartialEq)]
pub struct Nachweis {
    block: Blockkennung,
    bewertung: Result<Bewertung, NachweisFehler>,
    stelle: Option<f64>,
}

impl Nachweis {
    /// Die Ungleichung: ein Block des Modells oder ein Zusatzblock der Frage.
    #[must_use]
    pub fn block(&self) -> Blockkennung {
        self.block
    }

    /// Bewertung am Ort: Auslastung oder Abstand. Ein Fehler betrifft nur diesen Nachweis.
    ///
    /// # Errors
    /// [`NachweisFehler`], wenn der Nachweis am Ort nicht auswertbar ist.
    pub fn bewertung(&self) -> Result<&Bewertung, &NachweisFehler> {
        self.bewertung.as_ref()
    }

    /// Bei einem Nachweis für alle Stellen eines Verlaufs (`abs(M)/W <= sig_zul`): die
    /// ungünstigste Stelle in der Einheit der Laufgröße, an der die Bewertung gilt.
    #[must_use]
    pub fn stelle(&self) -> Option<f64> {
        self.stelle
    }
}

/// Grund, warum ein einzelner Nachweis keine Reichweite hat.
#[derive(Debug, Clone, PartialEq)]
pub enum NachweisFehler {
    /// Eine Seite ist am Ort nicht auswertbar oder nicht endlich.
    NichtAuswertbar {
        /// Name des Blocks.
        block: Blockname,
    },
    /// Eine Seite ist nicht positiv; die Auslastung ist dann kein Verhältnis.
    SeiteNichtPositiv {
        /// Name des Blocks.
        block: Blockname,
        /// Wert der linken Seite.
        links: f64,
        /// Wert der rechten Seite.
        rechts: f64,
    },
}

impl fmt::Display for NachweisFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NichtAuswertbar { block } => {
                schreibe!(
                    f,
                    "Nachweis {block} ist am Ort nicht auswertbar",
                    "check {block} cannot be evaluated at the location"
                )
            }
            Self::SeiteNichtPositiv {
                block,
                links,
                rechts,
            } => schreibe!(
                f,
                "Nachweis {block}: beide Seiten müssen positiv sein, links {links}, rechts {rechts}",
                "check {block}: both sides must be positive, left {links}, right {rechts}"
            ),
        }
    }
}

impl Error for NachweisFehler {}

/// Fehler beim Bilden einer Antwort.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AntwortFehler {
    /// Eine innere Annahme ist verletzt (Fehler im Kern, nicht im Modell).
    Intern(crate::innen::Innen),
}

impl AntwortFehler {
    /// Ein innerer Fehler an der Stelle des Aufrufs.
    #[must_use]
    #[track_caller]
    pub fn intern() -> Self {
        Self::Intern(Innen::hier())
    }
}

impl fmt::Display for AntwortFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Intern(stelle) => schreibe!(
                f,
                "innerer Fehler beim Bilden der Antwort: eine Annahme im Programm hielt nicht (an {stelle}). Das liegt an wirknetz, nicht am Modell; bitte mit dem Modell melden",
                "internal error while forming the answer: an assumption in the program did not hold (at {stelle}). This is a bug in wirknetz, not in the model; please report it with the model"
            ),
        }
    }
}

impl Error for AntwortFehler {}

/// Antwort auf die Frageart "Verhalten".
#[derive(Debug, Clone, PartialEq)]
pub struct Antwort {
    ergebnisse: Vec<Ergebnis>,
    stuetzen: Vec<Stuetzen>,
    nachweise: Vec<Nachweis>,
    faelle: Vec<Fallstand>,
    segmente: Vec<Segmentstand>,
    ungenutzt: Vec<ZusatzId>,
    bezug: Option<String>,
    verlaeufe: Vec<crate::rechnen::Feldkurve>,
    einfluss_grund: Option<crate::rechnen::Einflussgrund>,
    knappe_extreme: Vec<crate::rechnen::Knappesextrem>,
    abtasthinweise: Vec<Abtasthinweis>,
}

/// Hinweis zu einer Skizze, die an einer Stelle abgetastet wird: Zwei Punkte, die in der
/// Zeichnung auf derselben Stelle lagen und darum eine gemeinsame Abschnittsgrenze bilden,
/// liegen nach dem Lösen auseinander. Zwischen ihnen fehlt dann ein schmaler Abschnitt;
/// mit einer senkrechten (bei `cut_x` waagerechten) Bedingung zwischen beiden bleibt es
/// bei einer Grenze.
#[derive(Debug, Clone, PartialEq)]
pub struct Abtasthinweis {
    skizze: String,
    erster: String,
    zweiter: String,
    bedingung: &'static str,
    abstand: f64,
    einheit: String,
    vorhanden: bool,
}

impl Abtasthinweis {
    /// Name der Skizze.
    #[must_use]
    pub fn skizze(&self) -> &str {
        &self.skizze
    }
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
    /// Die Bedingung, die beide Punkte zusammenhält: `vertical` oder `horizontal`.
    #[must_use]
    pub fn bedingung(&self) -> &str {
        self.bedingung
    }
    /// Die Skizze enthält die Bedingung schon (dann hilft ein Anlegen nicht).
    #[must_use]
    pub fn vorhanden(&self) -> bool {
        self.vorhanden
    }
    /// Abstand beider Punkte entlang der Laufachse, in der Einheit der Skizze.
    #[must_use]
    pub fn abstand(&self) -> f64 {
        self.abstand
    }
}

impl fmt::Display for Abtasthinweis {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        schreibe!(
            f,
            "In der Skizze {0} lagen die Punkte {1} und {2} übereinander und gelten darum als eine Grenze der Abschnitte; \
             jetzt liegen sie {3} {4} auseinander, und der Abschnitt dazwischen fehlt. \
             Mit `{5} {1} {2}` bleiben sie zusammen; ein Maß, das beide auseinanderzieht, muss dann entfallen oder gesucht werden.",
            "In sketch {0} the points {1} and {2} lay on top of each other and therefore count as one section boundary; \
             now they are {3} {4} apart and the section between them is missing. \
             `{5} {1} {2}` keeps them together; a dimension that pulls them apart must then be dropped or made the unknown.",
            self.skizze,
            self.erster,
            self.zweiter,
            gerundet(self.abstand),
            self.einheit,
            self.bedingung,
        )
    }
}

/// Drei gültige Stellen ohne Nullen am Ende (`10`, `0.25`, `0.000412`).
fn gerundet(wert: f64) -> String {
    if wert == 0.0 || !wert.is_finite() {
        return "0".to_owned();
    }
    // Stellen hinter dem Komma, damit drei gültige Stellen bleiben.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "Größenordnung eines endlichen Werts, klein und begrenzt"
    )]
    let nach_komma = (2.0 - wert.abs().log10().floor()).clamp(0.0, 15.0) as usize;
    let text = format!("{wert:.nach_komma$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// Ob die Skizze schon `vertical A B` (bei `cut_x` `horizontal`) für die beiden Punkte hat.
fn hat_bedingung(
    modell: &crate::Modell,
    skizze: &str,
    achse: crate::werkzeug::abtasten::Skizzenachse,
    erster: &str,
    zweiter: &str,
) -> bool {
    use crate::werkzeug::Werkzeugblock;
    use crate::werkzeug::abtasten::Skizzenachse;
    use crate::werkzeug::bedingung::{Bedingungsart, Bezug};
    let Some(Werkzeugblock::Skizze(skizzenwerk)) = modell.werkzeug(skizze).map(|w| &w.block) else {
        return false;
    };
    let (Some(nr_erster), Some(nr_zweiter)) =
        (skizzenwerk.punkt_nr(erster), skizzenwerk.punkt_nr(zweiter))
    else {
        return false;
    };
    let art = match achse {
        Skizzenachse::X => Bedingungsart::Senkrecht,
        Skizzenachse::Y | Skizzenachse::Winkel | Skizzenachse::Weg => Bedingungsart::Waagerecht,
    };
    skizzenwerk.bedingungen().iter().any(|bedingung| {
        bedingung.art == art
            && match bedingung.bezuege.as_slice() {
                [Bezug::Punkt(p), Bezug::Punkt(q)] | [Bezug::Gerade(p, q)] => {
                    (*p == nr_erster && *q == nr_zweiter) || (*p == nr_zweiter && *q == nr_erster)
                }
                _ => false,
            }
    })
}

fn abtasthinweise(loesung: &Loesung<'_, '_>) -> Vec<Abtasthinweis> {
    let modell = loesung.ort().frage().modell();
    let mut liste = Vec::new();
    for abtastung in modell.abtastungen() {
        let grenzen = abtastung.grenzen();
        let (Some(erste), Some(letzte)) = (grenzen.first(), grenzen.last()) else {
            continue;
        };
        let schwelle = 1e-6 * (letzte.0 - erste.0).abs();
        for z in abtastung.zusammenfaelle() {
            let (Some(a), Some(b)) = (loesung.wert(z.x_erster()), loesung.wert(z.x_zweiter()))
            else {
                continue;
            };
            let abstand = (a - b).abs();
            if abstand > schwelle {
                liste.push(Abtasthinweis {
                    skizze: abtastung.skizze().to_owned(),
                    erster: z.erster().to_owned(),
                    zweiter: z.zweiter().to_owned(),
                    bedingung: match abtastung.achse() {
                        crate::werkzeug::abtasten::Skizzenachse::X => "vertical",
                        crate::werkzeug::abtasten::Skizzenachse::Y
                        | crate::werkzeug::abtasten::Skizzenachse::Winkel
                        | crate::werkzeug::abtasten::Skizzenachse::Weg => "horizontal",
                    },
                    abstand,
                    einheit: abtastung.einheit().to_owned(),
                    vorhanden: hat_bedingung(
                        modell,
                        abtastung.skizze(),
                        abtastung.achse(),
                        z.erster(),
                        z.zweiter(),
                    ),
                });
            }
        }
    }
    liste.dedup();
    liste
}

impl Antwort {
    /// Bildet die Antwort aus einer Lösung. Aufgeführt werden nur bekannte Größen, die
    /// strukturell wirken: über einen Block, von dem die gesuchte Größe abhängt, oder über
    /// einen Port des Nachweises. Aufwand je gesuchter Größe: ihre wirkenden bekannten
    /// Größen mal deren Blöcke; je Nachweis: seine Ports mal deren wirkende bekannte Größen.
    ///
    /// # Errors
    /// [`AntwortFehler::intern()`], wenn die Lösung nicht zu ihrer Frage passt.
    #[expect(clippy::too_many_lines, reason = "ein Abschnitt je Teil der Antwort")]
    pub fn aus(loesung: &Loesung<'_, '_>) -> Result<Self, AntwortFehler> {
        let frage = loesung.ort().frage();
        let mut ergebnisse = Vec::with_capacity(frage.gesucht().len());
        let mut stuetzen = Vec::with_capacity(frage.gesucht().len());
        let mut verlaeufe = Vec::new();
        for &gesucht in frage.gesucht() {
            // Ein gesuchter Verlauf ist eine Kurve, keine Zahl.
            if frage.modell().feldrolle(gesucht).is_some() {
                verlaeufe.push(loesung.verlauf(gesucht).ok_or(AntwortFehler::intern())?);
                continue;
            }
            let wirkend = loesung.wirkungen(gesucht).ok_or(AntwortFehler::intern())?;
            let mut wirkungen = Vec::with_capacity(wirkend.len());
            let mass_z = loesung.mass(gesucht).ok_or(AntwortFehler::intern())?;
            for (x, roh) in wirkend {
                let mass_x = loesung.mass(x).ok_or(AntwortFehler::intern())?;
                let einfluss = Einfluss::aus_roh(roh, mass_z, mass_x);
                let faktor = umrechnung(mass_z, mass_x);
                let mut waage: Vec<Beitrag> = loesung
                    .zerlegung(gesucht, x)
                    .ok_or(AntwortFehler::intern())?
                    .into_iter()
                    .map(|(block, wert)| Beitrag {
                        block,
                        wert: faktor * wert,
                    })
                    .collect();
                waage.sort_by(|a, b| nach_betrag(a.wert, b.wert));
                wirkungen.push(Wirkung {
                    bekannt: x,
                    einfluss,
                    waage,
                });
            }
            let mut liste: Vec<Stuetze> = wirkungen
                .iter()
                .map(|w| Stuetze {
                    bekannt: w.bekannt,
                    einfluss: w.einfluss,
                    unschaerfe: None,
                })
                .collect();
            liste.sort_by(|a, b| nach_betrag(a.einfluss.bezogen, b.einfluss.bezogen));
            stuetzen.push(Stuetzen {
                gesucht,
                liste,
                wahlen: wahl::wahlen_von(loesung, gesucht),
            });
            let (form, bloecke) = frage
                .schwaechste_form(gesucht)
                .ok_or(AntwortFehler::intern())?;
            let wert = loesung.wert(gesucht).ok_or(AntwortFehler::intern())?;
            ergebnisse.push(Ergebnis {
                gesucht,
                wert,
                wirkungen,
                kennzeichnung: Kennzeichnung { form, bloecke },
                nachbarn: wahl::nachbarn(frage, gesucht, wert),
            });
        }
        let nachweise = frage
            .nachweise()
            .iter()
            .map(|&block| {
                let (bewertung, stelle) = match bewerte_mit_stelle(loesung, block)? {
                    Ok((b, s)) => (Ok(b), s),
                    Err(f) => (Err(f), None),
                };
                Ok(Nachweis {
                    block,
                    bewertung,
                    stelle,
                })
            })
            .collect::<Result<_, AntwortFehler>>()?;
        let faelle = loesung
            .faelle()
            .iter()
            .map(|wahl| fallstand(loesung, wahl.block, wahl.fall))
            .collect::<Result<_, AntwortFehler>>()?;
        let segmente = loesung
            .segmente()
            .iter()
            .map(|wahl| {
                let Some(Seiten::Kennlinie(kennlinie)) = frage.seiten(wahl.block) else {
                    return Err(AntwortFehler::intern());
                };
                let (von, bis) = kennlinie
                    .enden(wahl.segment)
                    .ok_or(AntwortFehler::intern())?;
                Ok(Segmentstand {
                    block: wahl.block,
                    segment: wahl.segment,
                    von,
                    bis,
                })
            })
            .collect::<Result<_, AntwortFehler>>()?;
        Ok(Self {
            verlaeufe,
            einfluss_grund: loesung.einfluss_grund().cloned(),
            knappe_extreme: loesung.knappe_extreme().to_vec(),
            abtasthinweise: abtasthinweise(loesung),
            stuetzen,
            nachweise,
            faelle,
            segmente,
            ungenutzt: frage.ungenutzte_zusatzbloecke().to_vec(),
            bezug: ergebnisse
                .iter()
                .any(|e| e.kennzeichnung.ist_naeherung())
                .then(|| frage.bezug().map(|p| p.name().to_owned()))
                .flatten(),
            ergebnisse,
        })
    }

    /// Trägt die Anteile der unsicheren Größen aus [`crate::unschaerfe`] in die Stützen
    /// ein ([`Stuetze::unschaerfe`]). Rechnet nichts.
    #[must_use]
    pub fn mit_unschaerfe(mut self, unschaerfe: &crate::unschaerfe::Unschaerfeantwort) -> Self {
        for stuetzen in &mut self.stuetzen {
            let ziel = crate::kasten::Kastenziel::Groesse(stuetzen.gesucht);
            for stuetze in &mut stuetzen.liste {
                stuetze.unschaerfe = unschaerfe.anteil(ziel, stuetze.bekannt);
            }
        }
        self
    }

    /// Der Punkt, um den die Werte genähert sind: der Bezug der Frage, wenn ein Ergebnis auf
    /// einem Stärke-Block steht ([`Kennzeichnung::ist_naeherung`]); sonst `None`.
    #[must_use]
    pub fn bezug(&self) -> Option<&str> {
        self.bezug.as_deref()
    }

    /// Ergebnis je gesuchter Größe, in der Reihenfolge der Frage.
    #[must_use]
    pub fn ergebnisse(&self) -> &[Ergebnis] {
        &self.ergebnisse
    }

    /// Ergebnis einer bestimmten gesuchten Größe.
    #[must_use]
    pub fn ergebnis(&self, gesucht: GroesseId) -> Option<&Ergebnis> {
        self.ergebnisse.iter().find(|e| e.gesucht == gesucht)
    }

    /// Stützen je gesuchter Größe, in der Reihenfolge der Frage.
    #[must_use]
    pub fn stuetzen(&self) -> &[Stuetzen] {
        &self.stuetzen
    }

    /// Stützen einer bestimmten gesuchten Größe.
    #[must_use]
    pub fn stuetzen_von(&self, gesucht: GroesseId) -> Option<&Stuetzen> {
        self.stuetzen.iter().find(|s| s.gesucht == gesucht)
    }

    /// Gesuchte Verläufe als Kurven, in der Reihenfolge der Frage. Sie stehen nicht unter
    /// [`Antwort::ergebnisse`].
    #[must_use]
    pub fn verlaeufe(&self) -> &[crate::rechnen::Feldkurve] {
        &self.verlaeufe
    }

    /// `true`, wenn Einflüsse und Grenzabstände fehlen (nur bei Fragen mit Verläufen, Grund
    /// in [`Antwort::einfluss_grund`]): Die Listen sind dann leer, nicht null.
    #[must_use]
    pub fn einfluss_offen(&self) -> bool {
        self.einfluss_grund.is_some()
    }

    /// Warum Einflüsse fehlen; `None`, wenn sie da sind.
    #[must_use]
    pub fn einfluss_grund(&self) -> Option<&crate::rechnen::Einflussgrund> {
        self.einfluss_grund.as_ref()
    }

    /// Extreme über Verläufen mit einem fast gleich hohen zweiten Buckel: Ihr Einfluss gilt
    /// nur einseitig ([`crate::Knappesextrem`]).
    #[must_use]
    pub fn knappe_extreme(&self) -> &[crate::rechnen::Knappesextrem] {
        &self.knappe_extreme
    }

    /// Hinweise zu abgetasteten Skizzen, deren Eckpunkte auseinandergelaufen sind
    /// ([`Abtasthinweis`]).
    #[must_use]
    pub fn abtasthinweise(&self) -> &[Abtasthinweis] {
        &self.abtasthinweise
    }

    /// Nachweise in der Reihenfolge der Frage.
    #[must_use]
    pub fn nachweise(&self) -> &[Nachweis] {
        &self.nachweise
    }

    /// Ein bestimmter Nachweis.
    #[must_use]
    pub fn nachweis(&self, block: impl Into<Blockkennung>) -> Option<&Nachweis> {
        let block = block.into();
        self.nachweise.iter().find(|n| n.block == block)
    }

    /// Stand jedes Fallblocks des Ausschnitts, in Lösungsreihenfolge.
    #[must_use]
    pub fn faelle(&self) -> &[Fallstand] {
        &self.faelle
    }

    /// Stand eines bestimmten Fallblocks.
    #[must_use]
    pub fn fallstand(&self, block: impl Into<Blockkennung>) -> Option<&Fallstand> {
        let block = block.into();
        self.faelle.iter().find(|f| f.block == block)
    }

    /// Aktives Segment jeder Kennlinie des Ausschnitts, in Lösungsreihenfolge.
    #[must_use]
    pub fn segmente(&self) -> &[Segmentstand] {
        &self.segmente
    }

    /// Aktives Segment einer bestimmten Kennlinie.
    #[must_use]
    pub fn segmentstand(&self, block: impl Into<Blockkennung>) -> Option<&Segmentstand> {
        let block = block.into();
        self.segmente.iter().find(|s| s.block == block)
    }

    /// Zusatzblöcke der Frage, die nicht in die Antwort eingehen: Ungleichungen, die nicht
    /// als Nachweis genannt sind, und Gleichungen außerhalb des Ausschnitts.
    #[must_use]
    pub fn ungenutzte_zusatzbloecke(&self) -> &[ZusatzId] {
        &self.ungenutzt
    }
}

/// Stand eines Fallblocks: jeder Vergleich der Fälle bis einschließlich des aktiven.
fn fallstand(
    loesung: &Loesung<'_, '_>,
    block: Blockkennung,
    aktiv: usize,
) -> Result<Fallstand, AntwortFehler> {
    let frage = loesung.ort().frage();
    let Some(Seiten::Faelle(faelle)) = frage.seiten(block) else {
        return Err(AntwortFehler::intern());
    };
    let name = || frage.blockname(block);
    let mut pruefungen = Vec::new();
    let mut wahlpruefungen = Vec::new();
    for (fall, eintrag) in faelle.faelle().iter().enumerate().take(aktiv + 1) {
        let mut wahl_trifft = true;
        for &wahl in eintrag.bedingung().ist() {
            let trifft_zu = loesung
                .ort()
                .wahl(wahl.auswahl)
                .ok_or(AntwortFehler::intern())?
                == wahl.zeile;
            wahl_trifft &= trifft_zu;
            wahlpruefungen.push(Wahlpruefung {
                fall,
                wahl,
                trifft_zu,
            });
        }
        if !wahl_trifft {
            continue;
        }
        for (vergleich, v) in eintrag.bedingung().vergleiche().iter().enumerate() {
            let (links, rechts, streng) = v.als_nachweis();
            pruefungen.push(Fallpruefung {
                fall,
                vergleich,
                bewertung: bewerte_seiten(loesung, links, rechts, streng, &name)?,
            });
        }
    }
    Ok(Fallstand {
        block,
        aktiv,
        pruefungen,
        wahlpruefungen,
    })
}

/// Absteigend nach Betrag; gleiche Beträge behalten ihre Reihenfolge (stabile Sortierung).
fn nach_betrag(a: f64, b: f64) -> Ordering {
    b.abs().total_cmp(&a.abs())
}

/// Grenzabstand je wirkender bekannter Größe aus der Ableitung `je_u` des Maßes nach ihrem
/// `u`, in der Reihenfolge des Ausschnitts.
fn grenzabstaende(
    loesung: &Loesung<'_, '_>,
    summen: HashMap<GroesseId, f64>,
    ueberschuss: f64,
    skala: f64,
    mit_abstand: bool,
) -> Result<Vec<Grenzabstand>, AntwortFehler> {
    let frage = loesung.ort().frage();
    let mut abstaende = summen
        .into_iter()
        .map(|(x, je_u)| {
            let lage = Bereichslage {
                mass: loesung.mass(x).ok_or(AntwortFehler::intern())?,
                bereich: frage.groesse(x).and_then(Groesse::bereich),
            };
            let wert_x = loesung.wert(x).ok_or(AntwortFehler::intern())?;
            // Einfluss auf das Maß in der Form der Wertarten: Die Auslastung ist positiv,
            // der Abstand hat ein Vorzeichen und die Einheit der Ungleichung.
            let z = if mit_abstand {
                Wertart::MitVorzeichen
            } else {
                Wertart::Positiv
            };
            // `ueberschuss` wächst, wo das Maß des Nachweises wächst; die Wirkung auf den
            // Abstand ist die umgekehrte.
            let auf_mass = if mit_abstand { -je_u } else { je_u };
            let einfluss = Einfluss::neu(
                Wirkform::aus(z, lage.mass.wertart()),
                auf_mass / lage.mass.einheit(),
                auf_mass / skala,
            );
            let rang = loesung.rang(x).ok_or(AntwortFehler::intern())?;
            Ok((
                rang,
                Grenzabstand {
                    bekannt: x,
                    einfluss,
                    abstand: AbstandErsterOrdnung::aus(
                        ueberschuss,
                        je_u,
                        einfluss.richtung,
                        wert_x,
                        lage,
                    ),
                },
            ))
        })
        .collect::<Result<Vec<_>, AntwortFehler>>()?;
    abstaende.sort_unstable_by_key(|(rang, _)| *rang);
    Ok(abstaende.into_iter().map(|(_, a)| a).collect())
}

/// Bewertung eines Nachweises. Der äußere Fehler ist ein innerer Fehler, der innere
/// betrifft nur diesen Nachweis.
pub(crate) fn bewerte(
    loesung: &Loesung<'_, '_>,
    block: Blockkennung,
) -> Result<Result<Bewertung, NachweisFehler>, AntwortFehler> {
    Ok(bewerte_mit_stelle(loesung, block)?.map(|(b, _)| b))
}

/// Wie [`bewerte`], dazu die ungünstigste Stelle eines Nachweises für alle Stellen.
fn bewerte_mit_stelle(
    loesung: &Loesung<'_, '_>,
    block: Blockkennung,
) -> Result<Result<(Bewertung, Option<f64>), NachweisFehler>, AntwortFehler> {
    let frage = loesung.ort().frage();
    let Some(Seiten::Ungleichung(links, rechts)) = frage.seiten(block) else {
        return Err(AntwortFehler::intern());
    };
    bewerte_seiten_mit_stelle(loesung, links, rechts, false, &|| frage.blockname(block))
}

/// Maß eines Nachweises am Ort: die Seiten, sein Überschuss (`ln(links/rechts)` oder
/// `links - rechts`, positiv heißt verletzt) und dessen Ableitung nach `u` jeder bekannten
/// Größe, die auf ihn wirkt.
#[derive(Debug, Clone)]
pub(crate) struct Nachweismass {
    /// Wert der linken Seite.
    pub(crate) links: f64,
    /// Wert der rechten Seite.
    pub(crate) rechts: f64,
    /// `true`, wenn eine Größe des Nachweises ein Vorzeichen hat: Überschuss `links - rechts`.
    pub(crate) mit_abstand: bool,
    /// `ln(links/rechts)` oder `links - rechts`.
    pub(crate) ueberschuss: f64,
    /// Größenordnung der Seiten beim Abstand, sonst 1.
    pub(crate) skala: f64,
    /// Ableitung des Überschusses nach `u` je bekannter Größe.
    pub(crate) je_bekannt: HashMap<GroesseId, f64>,
    /// Bei einem Nachweis für alle Stellen eines Verlaufs: die ungünstigste Stelle in der
    /// Einheit der Laufgröße.
    pub(crate) stelle: Option<f64>,
}

/// Maß eines Nachweises der Frage am Ort. Der äußere Fehler ist ein innerer Fehler, der
/// innere betrifft nur diesen Nachweis.
pub(crate) fn nachweismass(
    loesung: &Loesung<'_, '_>,
    block: Blockkennung,
) -> Result<Result<Nachweismass, NachweisFehler>, AntwortFehler> {
    let frage = loesung.ort().frage();
    let Some(Seiten::Ungleichung(links, rechts)) = frage.seiten(block) else {
        return Err(AntwortFehler::intern());
    };
    miss_seiten(loesung, links, rechts, &|| frage.blockname(block))
}

/// Ob ein Nachweis `links <= rechts` als Abstand bewertet wird, sonst als Auslastung:
/// Auslastung, wenn beide Seiten nach ihrer Bauart positiv sind ([`Ausdruck::ist_positiv`]
/// über die positiven Größen). `None`, wenn eine Größe kein Maß am Ort hat.
pub(crate) fn seiten_mit_abstand(
    loesung: &Loesung<'_, '_>,
    links: &Ausdruck,
    rechts: &Ausdruck,
) -> Option<bool> {
    let modell = loesung.ort().frage().modell();
    let mut menge = BTreeSet::new();
    links.sammle(&mut menge);
    rechts.sammle(&mut menge);
    let ports: Vec<GroesseId> = menge.into_iter().collect();
    let mut masse = Vec::with_capacity(ports.len());
    for &p in &ports {
        masse.push(match (modell.feldrolle(p), loesung.mass(p)) {
            (Some(_), _) => Mass::von(modell.groesse(p)),
            (None, Some(m)) => m,
            (None, None) => return None,
        });
    }
    Some(abstand_aus(links, rechts, &ports, &masse))
}

/// Gemeinsame Regel für [`seiten_mit_abstand`] und das Maß eines Nachweises: Abstand, wenn
/// eine Seite nicht nach ihrer Bauart positiv ist. `ports` und `masse` gehören paarweise
/// zusammen.
fn abstand_aus(links: &Ausdruck, rechts: &Ausdruck, ports: &[GroesseId], masse: &[Mass]) -> bool {
    let positiv = |g: GroesseId| {
        ports
            .iter()
            .position(|p| *p == g)
            .and_then(|i| masse.get(i))
            .is_some_and(|m| *m == Mass::Log)
    };
    !(links.ist_positiv(&positiv) && rechts.ist_positiv(&positiv))
}

/// Maß von `links <= rechts` am Ort. `name` nennt den Block in Fehlern.
#[expect(
    clippy::too_many_lines,
    reason = "gewöhnliche Seiten und Seiten über Verläufe"
)]
fn miss_seiten(
    loesung: &Loesung<'_, '_>,
    links: &Ausdruck,
    rechts: &Ausdruck,
    name: &dyn Fn() -> Blockname,
) -> Result<Result<Nachweismass, NachweisFehler>, AntwortFehler> {
    let nicht_auswertbar = || Ok(Err(NachweisFehler::NichtAuswertbar { block: name() }));
    let wert = |g: GroesseId| loesung.wert(g);
    let modell = loesung.ort().frage().modell();
    let ports = {
        let mut menge = BTreeSet::new();
        links.sammle(&mut menge);
        rechts.sammle(&mut menge);
        menge.into_iter().collect::<Vec<GroesseId>>()
    };
    let mut masse = Vec::with_capacity(ports.len());
    for &p in &ports {
        masse.push(match (modell.feldrolle(p), loesung.mass(p)) {
            (Some(_), _) => Mass::von(modell.groesse(p)),
            (None, Some(m)) => m,
            (None, None) => return nicht_auswertbar(),
        });
    }
    // Gleiche Regel wie `seiten_mit_abstand`.
    let mit_abstand = abstand_aus(links, rechts, &ports, &masse);
    // Über Verläufe: Kennzahlen oder die ungünstigste Stelle.
    if let Some(seiten) = loesung.seiten_im_verlauf(links, rechts, !mit_abstand) {
        let Some((l, r, stelle)) = seiten.filter(|(l, r, _)| l.is_finite() && r.is_finite()) else {
            return nicht_auswertbar();
        };
        if !mit_abstand && (l <= 0.0 || r <= 0.0) {
            return Ok(Err(NachweisFehler::SeiteNichtPositiv {
                block: name(),
                links: l,
                rechts: r,
            }));
        }
        let (ueberschuss, skala) = if mit_abstand {
            let groesste = l.abs().max(r.abs());
            (l - r, if groesste > 0.0 { groesste } else { 1.0 })
        } else {
            ((l / r).ln(), 1.0)
        };
        // Ableitungen über die Vorwärtsrechnung der Verläufe; fehlen sie, keine
        // Grenzabstände (nie eine falsche Zahl).
        let je_bekannt = loesung
            .seiten_einfluss_im_verlauf(links, rechts, !mit_abstand)
            .map(|liste| {
                liste
                    .into_iter()
                    .map(|(x, dl, dr)| {
                        let d = if mit_abstand {
                            dl - dr
                        } else {
                            dl / l - dr / r
                        };
                        (x, d)
                    })
                    .filter(|(_, d)| d.is_finite())
                    .collect()
            })
            .unwrap_or_default();
        return Ok(Ok(Nachweismass {
            links: l,
            rechts: r,
            mit_abstand,
            ueberschuss,
            skala,
            je_bekannt,
            stelle,
        }));
    }
    let (Some(l), Some(r)) = (links.wert(&wert), rechts.wert(&wert)) else {
        return nicht_auswertbar();
    };
    if !(l.is_finite() && r.is_finite()) {
        return nicht_auswertbar();
    }
    if !mit_abstand && (l <= 0.0 || r <= 0.0) {
        return Ok(Err(NachweisFehler::SeiteNichtPositiv {
            block: name(),
            links: l,
            rechts: r,
        }));
    }
    // Maß des Nachweises, so dass die Grenze bei null liegt und positive Werte verletzt
    // sind: `ln eta` oder `links - rechts`. Für den Abstand bezogen auf die Größenordnung
    // der Seiten.
    let (ueberschuss, skala) = if mit_abstand {
        let groesste = l.abs().max(r.abs());
        (l - r, if groesste > 0.0 { groesste } else { 1.0 })
    } else {
        ((l / r).ln(), 1.0)
    };

    // Ableitung des Maßes nach `u` jedes Ports.
    let mut je_port: Vec<(GroesseId, f64)> = Vec::with_capacity(ports.len());
    for (&p, mass) in ports.iter().zip(&masse) {
        let x = loesung.wert(p).ok_or(AntwortFehler::intern())?;
        let (Some(dl), Some(dr)) = (
            links.ableitung(p).wert(&wert),
            rechts.ableitung(p).wert(&wert),
        ) else {
            return nicht_auswertbar();
        };
        let d_dx = if mit_abstand {
            dl - dr
        } else {
            dl / l - dr / r
        };
        let d = d_dx * mass.dx_du(x);
        if !d.is_finite() {
            return nicht_auswertbar();
        }
        je_port.push((p, d));
    }
    // Verkettung: unbekannte Ports (Ziele) über ihre Wirkungen, bekannte direkt.
    let mut summen: HashMap<GroesseId, f64> = HashMap::new();
    for &(p, d) in &je_port {
        match loesung.wirkungen(p) {
            Some(wirkend) => {
                for (x, e) in wirkend {
                    *summen.entry(x).or_insert(0.0) += d * e;
                }
            }
            None => *summen.entry(p).or_insert(0.0) += d,
        }
    }
    Ok(Ok(Nachweismass {
        links: l,
        rechts: r,
        mit_abstand,
        ueberschuss,
        skala,
        je_bekannt: summen,
        stelle: None,
    }))
}

/// Bewertung von `links <= rechts` (mit `streng`: `links < rechts`) am Ort. `name` nennt den
/// Block in Fehlern.
fn bewerte_seiten(
    loesung: &Loesung<'_, '_>,
    links: &Ausdruck,
    rechts: &Ausdruck,
    streng: bool,
    name: &dyn Fn() -> Blockname,
) -> Result<Result<Bewertung, NachweisFehler>, AntwortFehler> {
    Ok(bewerte_seiten_mit_stelle(loesung, links, rechts, streng, name)?.map(|(b, _)| b))
}

/// Wie [`bewerte_seiten`], dazu bei einem Nachweis für alle Stellen eines Verlaufs die
/// ungünstigste Stelle.
fn bewerte_seiten_mit_stelle(
    loesung: &Loesung<'_, '_>,
    links: &Ausdruck,
    rechts: &Ausdruck,
    streng: bool,
    name: &dyn Fn() -> Blockname,
) -> Result<Result<(Bewertung, Option<f64>), NachweisFehler>, AntwortFehler> {
    let Nachweismass {
        links: l,
        rechts: r,
        mit_abstand,
        ueberschuss,
        skala,
        je_bekannt: summen,
        stelle,
    } = match miss_seiten(loesung, links, rechts, name)? {
        Ok(mass) => mass,
        Err(fehler) => return Ok(Err(fehler)),
    };
    let abstaende = grenzabstaende(loesung, summen, ueberschuss, skala, mit_abstand)?;
    let erfuellt = if streng { l < r } else { l <= r };
    let zustand = if erfuellt {
        Zustand::Erfuellt
    } else {
        Zustand::Verletzt
    };
    let bewertung = if mit_abstand {
        Bewertung::Abstand(Spielraum {
            links: l,
            rechts: r,
            zustand,
            abstaende,
        })
    } else {
        Bewertung::Auslastung(Reichweite {
            links: l,
            rechts: r,
            auslastung: l / r,
            zustand,
            abstaende,
        })
    };
    Ok(Ok((bewertung, stelle)))
}

#[cfg(test)]
mod abtasthinweis_tests {
    use super::gerundet;

    #[test]
    fn drei_gueltige_stellen() {
        assert_eq!(gerundet(9.999_999_999_999_979), "10");
        assert_eq!(gerundet(0.000_412_34), "0.000412");
        assert_eq!(gerundet(123.456), "123");
        assert_eq!(gerundet(0.25), "0.25");
    }
}
