//! Verlauf: die gesuchten Größen über einer bekannten Größe, Punkt für Punkt gelöst.
//!
//! Ein Ergebnis ist Kurve plus Kurzform. Die Antwort ([`crate::Antwort`]) gibt die Kurzform,
//! den örtlichen Exponenten. Der Verlauf gibt die Kurve dazu und sagt, wie weit die
//! Kurzform trägt und wo ein Nachweis wirklich kippt.
//!
//! Vom Ort aus wird nach beiden Seiten gelöst, jeder Punkt startet aus der Lösung seines
//! Nachbarn. Ein Punkt gilt nur als gelöst, wenn er vom Nachbarn aus ohne weiteren Anlauf
//! konvergiert und zur Vorhersage aus Wert und Exponent beider Enden passt; sonst wird der
//! Schritt halbiert. Erreicht auch der kleinste Schritt den Punkt nicht auf demselben Ast,
//! endet die Seite mit [`Ende::AstEndet`] oder [`Ende::NichtLoesbar`], statt auf einen
//! anderen Lösungsast zu springen. Beide nennen die Unbekannten, die dort am Rand ihres
//! Bereichs liegen ([`AmRand`]); ist die Liste leer, endet der Ast von selbst. Der Ort
//! selbst darf Anläufe brauchen. Grenzen zwischen
//! zwei Punkten (Tragweite, Übergang) werden durch Bisektion mit echtem Lösen bestimmt,
//! nicht durch Interpolation. Aufwand: Punktzahl plus Bisektionsschritte mal Aufwand
//! einer Frage; nichts wächst mit dem Modell.
//!
//! **Achse.** Über eine positive Größe läuft der Verlauf in Faktoren um den Ort, gerechnet
//! in `t = ln f`. Über eine Größe mit Vorzeichen läuft er linear in Werten von `von` bis
//! `upto`, gerechnet in `t = (x - x0) / b` mit der Breite `b` ihres Bereichs. Stellen auf der
//! Achse (Punkte, Enden, Grenzen) sind eine [`Stelle`]: Faktor oder Wert.
//! Gesuchte Größen mit Vorzeichen werden in der Vorhersageprüfung auf ihre Bereichsbreite
//! bezogen, positive weiter in `ln z`.
//!
//! **Fallwechsel.** Wechselt ein Fallblock zwischen zwei Punkten den Fall, sucht der Verlauf
//! die Stelle durch Bisektion und meldet einen [`Fallwechsel`]. Die Punkte direkt davor und
//! danach stehen im Verlauf, ein Sprung einer gesuchten Größe also mit beiden Werten. Über
//! den Wechsel hinweg gilt die Vorhersageprüfung nicht, danach wieder. Jeder Punkt trägt
//! seine Fälle ([`Verlaufspunkt::faelle`]). Gibt es jenseits des Wechsels keine Lösung,
//! endet die Seite wie sonst, der Fehler des Lösers nennt dann den Fallblock. Segmente
//! einer Kennlinie wechseln ohne Ereignis; außerhalb ihrer Stellen endet die Seite mit
//! [`RechenFehler::AusserhalbKennlinie`].
//!
//! **Diskrete Größen (Meilenstein 14).** Über eine Größe mit Menge ([`crate::Wertemenge`])
//! hat der Verlauf Punkte genau an den erlaubten Werten in der Spanne, ohne Zwischenpunkte,
//! Vorhersageprüfung, Bisektion und Tragweite. Gibt es mehr Werte als Punkte, werden sie je
//! Seite gleichmäßig ausgedünnt, der äußerste bleibt. Ein Nachweis kippt
//! [`Kreuzung::Zwischen`] zwei Werten; ein Fallwechsel steht in der Mitte (in `t`) zwischen
//! seinen beiden Punkten. Über eine Auswahl gibt [`wahlverlauf`] einen Punkt je Zeile.

use crate::innen::Innen;
use std::error::Error;
use std::fmt;

use crate::antwort::{AbstandErsterOrdnung, Antwort, Einfluss};
use crate::fall::Fallwahl;
use crate::id::{AuswahlId, GroesseId};
use crate::modell::{Groesse, Rand, TOLERANZ_MENGE, Wertart};
use crate::rechnen::{Belegung, Loesung, Mass, Ort, RechenFehler, Vorlage};
use crate::struktur::{GepruefteFrage, Seiten};
use crate::zusatz::Blockkennung;

/// Vorgabe für den unteren Faktor um den Ort.
pub const FAKTOR_UNTEN_VORGABE: f64 = 0.1;
/// Vorgabe für den oberen Faktor um den Ort.
pub const FAKTOR_OBEN_VORGABE: f64 = 10.0;
/// Vorgabe für die Zahl der Punkte, den Ort eingeschlossen.
pub const PUNKTE_VORGABE: u32 = 41;
/// Höchstzahl der Punkte.
pub const PUNKTE_HOECHSTENS: u32 = 201;
/// Die Kurzform trägt, solange sie höchstens um diesen Anteil vom Verlauf abweicht:
/// gemessen am Verlauf, `|kurz / verlauf - 1| <= ABWEICHUNG_KURZFORM`; für eine gesuchte
/// Größe mit Vorzeichen gemessen an der Spanne ihrer Kurve,
/// `|kurz - verlauf| <= ABWEICHUNG_KURZFORM * (max - min)`.
pub const ABWEICHUNG_KURZFORM: f64 = 0.05;
/// Bisektion endet, wenn die Klammer in `t` schmaler ist.
const BISEKTION_BREITE: f64 = 1e-7;
/// Höchstzahl der Bisektionsschritte je Grenze.
const BISEKTION_SCHRITTE: usize = 60;
/// Ein Schritt passt zum Ast, wenn jedes Ziel der Frage in `ln z` (mit Vorzeichen: in
/// Bereichsbreiten) höchstens so weit von der Vorhersage aus Wert und Einfluss an beiden
/// Enden abweicht (Trapezregel).
pub const ABWEICHUNG_VORHERSAGE: f64 = 0.05;
/// Kleinste Schrittweite in `t` beim Halbieren eines Schritts, der nicht zum Ast passt.
pub const KLEINSTER_SCHRITT: f64 = 1e-4;
/// Höchstzahl der Lösungen für einen Schritt zum nächsten Punkt, Zwischenpunkte
/// eingeschlossen. Begrenzt den Aufwand einer stark gekrümmten Kurve.
const HOECHSTE_ZWISCHENSCHRITTE: usize = 200;
/// Abstand in `ln` (also relativ), mit Vorzeichen in Bereichsbreiten, bis zu dem eine Größe
/// am Ende einer Seite als am Rand ihres Bereichs gilt. Die kleinsten Schritte
/// ([`KLEINSTER_SCHRITT`] in `t`) kommen nahe an den Rand, treffen ihn aber nicht genau.
pub const NAEHE_RAND: f64 = 1e-2;

/// Wie weit der Verlauf reicht, nach der Wertart der Größe des Verlaufs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spanne {
    /// Für eine positive Größe Faktoren [`FAKTOR_UNTEN_VORGABE`] bis
    /// [`FAKTOR_OBEN_VORGABE`], für eine Größe mit Vorzeichen ihr ganzer Bereich.
    Vorgabe,
    /// Faktoren um den Ort (`unten <= 1 <= oben`), nur für positive Größen.
    Faktoren {
        /// Unterer Faktor.
        unten: f64,
        /// Oberer Faktor.
        oben: f64,
    },
    /// Werte im Bereich, die den Ort umschließen (`von <= x0 <= upto`), nur für Größen mit
    /// Vorzeichen.
    Werte {
        /// Unterer Wert.
        von: f64,
        /// Oberer Wert.
        bis: f64,
    },
}

/// Was der Verlauf zeigen soll: über welcher bekannten Größe, wie weit, mit wie vielen
/// Punkten.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Verlaufsfrage {
    ueber: GroesseId,
    spanne: Spanne,
    punkte: u32,
}

impl Verlaufsfrage {
    /// Verlauf über `over` mit den Vorgaben: [`Spanne::Vorgabe`], 41 Punkte.
    #[must_use]
    pub fn neu(ueber: GroesseId) -> Self {
        Self {
            ueber,
            spanne: Spanne::Vorgabe,
            punkte: PUNKTE_VORGABE,
        }
    }

    /// Dieselbe Frage mit diesen Faktoren um den Ort (`unten <= 1 <= oben`), für eine
    /// positive Größe.
    #[must_use]
    pub fn mit_faktoren(mut self, unten: f64, oben: f64) -> Self {
        self.spanne = Spanne::Faktoren { unten, oben };
        self
    }

    /// Dieselbe Frage von Wert `von` bis Wert `upto`, für eine Größe mit Vorzeichen.
    #[must_use]
    pub fn mit_werten(mut self, von: f64, bis: f64) -> Self {
        self.spanne = Spanne::Werte { von, bis };
        self
    }

    /// Wie weit der Verlauf reicht.
    #[must_use]
    pub fn spanne(&self) -> Spanne {
        self.spanne
    }

    /// Dieselbe Frage mit dieser Punktzahl (1 bis [`PUNKTE_HOECHSTENS`], der Ort zählt mit).
    #[must_use]
    pub fn mit_punkten(mut self, punkte: u32) -> Self {
        self.punkte = punkte;
        self
    }

    /// Die bekannte Größe, über der der Verlauf läuft.
    #[must_use]
    pub fn ueber(&self) -> GroesseId {
        self.ueber
    }
}

/// Wert einer gesuchten Größe an einem Punkt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Punktwert {
    gesucht: GroesseId,
    wert: f64,
    einfluss: Einfluss,
}

impl Punktwert {
    /// Die gesuchte Größe.
    #[must_use]
    pub fn gesucht(&self) -> GroesseId {
        self.gesucht
    }

    /// Ihr Wert an diesem Punkt.
    #[must_use]
    pub fn wert(&self) -> f64 {
        self.wert
    }

    /// Ihr örtlicher Einfluss über der Größe des Verlaufs an diesem Punkt.
    #[must_use]
    pub fn einfluss(&self) -> Einfluss {
        self.einfluss
    }
}

/// Eine Stelle auf der Achse eines Verlaufs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stelle {
    /// Faktor gegenüber dem Ort, im Verlauf über eine positive Größe.
    Faktor(f64),
    /// Wert der Größe des Verlaufs, im Verlauf über eine Größe mit Vorzeichen.
    Wert(f64),
}

impl Stelle {
    /// Der Faktor, wenn die Stelle einer ist.
    #[must_use]
    pub fn faktor(self) -> Option<f64> {
        match self {
            Self::Faktor(f) => Some(f),
            Self::Wert(_) => None,
        }
    }

    /// Der Wert, wenn die Stelle einer ist.
    #[must_use]
    pub fn wert(self) -> Option<f64> {
        match self {
            Self::Faktor(_) => None,
            Self::Wert(x) => Some(x),
        }
    }

    /// Die Zahl im Maß ihrer Achse, für die Rechnung innerhalb des Verlaufs.
    fn zahl(self) -> f64 {
        match self {
            Self::Faktor(z) | Self::Wert(z) => z,
        }
    }
}

/// Bewertung eines Nachweises an einem Punkt des Verlaufs, nach den Wertarten seiner Ports
/// wie in der Antwort.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Nachweiswert {
    /// Auslastung `links / rechts`.
    Auslastung(f64),
    /// Abstand `rechts - links` eines Nachweises mit einer Größe mit Vorzeichen.
    Abstand(f64),
    /// Eine Seite ist nicht auswertbar, oder für die Auslastung nicht positiv.
    NichtBewertbar,
}

impl Nachweiswert {
    /// Ob der Nachweis erfüllt ist; `None`, wenn er nicht bewertbar ist.
    #[must_use]
    pub fn erfuellt(self) -> Option<bool> {
        match self {
            Self::Auslastung(eta) => Some(eta <= 1.0),
            Self::Abstand(abstand) => Some(abstand >= 0.0),
            Self::NichtBewertbar => None,
        }
    }
}

/// Ein gelöster Punkt des Verlaufs.
#[derive(Debug, Clone, PartialEq)]
pub struct Verlaufspunkt {
    stelle: Stelle,
    x: f64,
    werte: Vec<Punktwert>,
    nachweise: Vec<Nachweiswert>,
    faelle: Vec<Fallwahl>,
}

impl Verlaufspunkt {
    /// Stelle auf der Achse.
    #[must_use]
    pub fn stelle(&self) -> Stelle {
        self.stelle
    }

    /// Wert der Größe des Verlaufs.
    #[must_use]
    pub fn x(&self) -> f64 {
        self.x
    }

    /// Werte der gesuchten Größen, in der Reihenfolge der Frage.
    #[must_use]
    pub fn werte(&self) -> &[Punktwert] {
        &self.werte
    }

    /// Wert einer bestimmten gesuchten Größe.
    #[must_use]
    pub fn wert(&self, gesucht: GroesseId) -> Option<&Punktwert> {
        self.werte.iter().find(|w| w.gesucht == gesucht)
    }

    /// Bewertung jedes Nachweises, in der Reihenfolge der Frage.
    #[must_use]
    pub fn nachweise(&self) -> &[Nachweiswert] {
        &self.nachweise
    }

    /// Aktiver Fall jedes Fallblocks der Frage an diesem Punkt.
    #[must_use]
    pub fn faelle(&self) -> &[Fallwahl] {
        &self.faelle
    }

    /// Aktiver Fall eines Fallblocks an diesem Punkt.
    #[must_use]
    pub fn fall(&self, block: impl Into<Blockkennung>) -> Option<usize> {
        let block = block.into();
        self.faelle
            .iter()
            .find(|w| w.block == block)
            .map(|w| w.fall)
    }

    /// Ob Nachweis `i` erfüllt ist; `None`, wenn er nicht bewertbar ist.
    fn erfuellt(&self, i: usize) -> Option<bool> {
        self.nachweise
            .get(i)
            .copied()
            .and_then(Nachweiswert::erfuellt)
    }

    /// Stelle als Zahl im Maß der Achse.
    fn zahl(&self) -> f64 {
        self.stelle.zahl()
    }
}

/// Die Achse eines Verlaufs mit ihrem Rechenmaß `t`.
#[derive(Debug, Clone, Copy)]
enum Achse {
    /// Stelle `f`, `t = ln f`, `x = x0 * f`.
    Faktoren { x0: f64 },
    /// Stelle `x`, `t = (x - x0) / breite`.
    Werte { x0: f64, breite: f64 },
}

impl Achse {
    fn t(self, stelle: f64) -> f64 {
        match self {
            Self::Faktoren { .. } => stelle.ln(),
            Self::Werte { x0, breite } => (stelle - x0) / breite,
        }
    }

    fn stelle(self, t: f64) -> f64 {
        match self {
            Self::Faktoren { .. } => t.exp(),
            Self::Werte { x0, breite } => x0 + t * breite,
        }
    }

    fn x(self, stelle: f64) -> f64 {
        match self {
            Self::Faktoren { x0 } => x0 * stelle,
            Self::Werte { .. } => stelle,
        }
    }

    /// Stelle des Orts.
    fn ort(self) -> f64 {
        match self {
            Self::Faktoren { .. } => 1.0,
            Self::Werte { x0, .. } => x0,
        }
    }

    /// Eine Zahl im Maß der Achse als Stelle.
    fn als_stelle(self, zahl: f64) -> Stelle {
        match self {
            Self::Faktoren { .. } => Stelle::Faktor(zahl),
            Self::Werte { .. } => Stelle::Wert(zahl),
        }
    }
}

/// Wie eine Seite des Verlaufs endet.
#[derive(Debug, Clone, PartialEq)]
pub enum Ende {
    /// Alle verlangten Punkte sind gelöst.
    Vollstaendig,
    /// Der Bereich der Größe des Verlaufs hat die Seite beschnitten; bis zu ihm ist gelöst.
    BereichVonX,
    /// Ein Punkt war nicht lösbar; die Seite endet davor.
    NichtLoesbar {
        /// Stelle des Punkts, der nicht lösbar war.
        stelle: Stelle,
        /// Stelle des letzten gelösten Punkts dieser Seite (die des Orts, wenn keiner). Ein
        /// Zwischenpunkt der Schrittsuche jenseits des letzten Rasterpunkts steht als
        /// letzter Punkt im Verlauf.
        erreicht: Stelle,
        /// Fehler des Lösers, der seinerseits Bereiche nennt.
        fehler: RechenFehler,
        /// Unbekannte am Rand ihres Bereichs, siehe [`AmRand`]. Leer heißt: Kein Bereich
        /// ist beteiligt, der Löser findet hier keine Lösung.
        am_rand: Vec<AmRand>,
    },
    /// Der Lösungsast, auf dem der Verlauf läuft, endet vor diesem Punkt (etwa an einer
    /// Falte): Auch mit halbierten Schritten bis [`KLEINSTER_SCHRITT`] findet der Löser vom
    /// Nachbarn aus nur eine Lösung, die nicht zur Vorhersage passt
    /// ([`ABWEICHUNG_VORHERSAGE`]) oder einen weiteren Anlauf braucht. Der Verlauf springt
    /// nicht auf den anderen Ast.
    AstEndet {
        /// Stelle des Punkts, den der Ast nicht mehr erreicht.
        stelle: Stelle,
        /// Stelle des letzten Punkts auf dem Ast (die des Orts, wenn keiner). Ein Zwischenpunkt der
        /// Schrittsuche jenseits des letzten Rasterpunkts steht als letzter Punkt im
        /// Verlauf, damit die Kurve bis an das Ende des Astes reicht.
        erreicht: Stelle,
        /// Unbekannte am Rand ihres Bereichs, siehe [`AmRand`]. Leer heißt: Kein Bereich
        /// ist beteiligt, der Ast endet von selbst (etwa an einer Falte).
        am_rand: Vec<AmRand>,
    },
}

/// Eine unbekannte Größe am Rand ihres Bereichs, wo eine Seite endet: Am letzten
/// erreichten Punkt liegt sie höchstens [`NAEHE_RAND`] (in `ln`, mit Vorzeichen in
/// Bereichsbreiten) neben dem Rand, der gescheiterte Schritt hat sie an den Rand gedrückt,
/// oder ihr Weg, gerade in `x` fortgesetzt, liefe bis zum nicht erreichten Punkt über den
/// Rand. Letzteres fängt eine positive Größe (`0..`), die steil auf null zuläuft.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AmRand {
    groesse: GroesseId,
    rand: Rand,
}

impl AmRand {
    /// Die Größe.
    #[must_use]
    pub fn groesse(&self) -> GroesseId {
        self.groesse
    }

    /// Welcher Rand.
    #[must_use]
    pub fn rand(&self) -> Rand {
        self.rand
    }
}

/// Warum ein Punkt des Verlaufs nicht als gelöst gilt.
enum Fehlschlag {
    /// Nur ein weiterer Anlauf fand eine Lösung, also womöglich auf einem anderen Ast.
    /// Dabei die verworfene Lösung.
    Anlauf(Belegung),
    /// Die Lösung passt nicht zur Vorhersage aus dem Nachbarn, auch nicht mit kleinsten
    /// Schritten: Der Löser ist auf einen anderen Ast gesprungen. Dabei die verworfene
    /// Lösung.
    Ast(Belegung),
    /// Auch mit Anläufen keine Lösung.
    Rechnen(RechenFehler),
}

/// Ein Schritt, der sein Ziel nicht erreicht: der Grund, die Punkte an Fallwechseln bis
/// dahin und der letzte passende Zwischenpunkt, falls einer über den letzten dieser Punkte
/// (oder den Start) hinaus kam.
struct Abbruch {
    grund: Fehlschlag,
    unterwegs: Unterwegs,
    zwischen: Option<Stand>,
}

/// Was ein Schritt unterwegs an Fallwechseln findet: die Punkte davor und danach, in der
/// Reihenfolge des Wegs, und die Wechsel.
#[derive(Default)]
struct Unterwegs {
    staende: Vec<Stand>,
    wechsel: Vec<Fallwechsel>,
}

/// Ein Schritt, der sein Ziel erreicht.
struct Schritt {
    stand: Stand,
    unterwegs: Unterwegs,
}

/// Ergebnis der Suche eines Fallwechsels: Punkt davor, Punkt danach und die Wechsel; oder
/// der Punkt davor und der Grund, warum danach kein Punkt lösbar ist.
type Fallgrenze = Result<(Stand, Stand, Vec<Fallwechsel>), Box<(Stand, Fehlschlag)>>;

/// Wie ein Schritt einen Fallwechsel behandelt.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ImWechsel {
    /// Stelle suchen, Punkte davor und danach festhalten und weitergehen.
    Folgen,
    /// Der Schritt scheitert; für die Suche der Stelle selbst.
    Scheitern,
}

impl From<RechenFehler> for Fehlschlag {
    fn from(fehler: RechenFehler) -> Self {
        Self::Rechnen(fehler)
    }
}

/// Eine Grenze der Tragweite der Kurzform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tragweitengrenze {
    /// An dieser Stelle erreicht die Abweichung [`ABWEICHUNG_KURZFORM`].
    Bei(Stelle),
    /// Bis zum Rand des Verlaufs bleibt die Abweichung darunter.
    BisRandDesVerlaufs,
}

/// Wie weit die Kurzform einer gesuchten Größe trägt: für eine positive `z0 * f^exponent`
/// über Faktoren und `z0 * exp(e * (x - x0))` über Werte, für eine mit Vorzeichen die
/// Gerade durch den Ort mit der Steigung des Einflusses im Maß der Achse (`ln f` oder `x`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tragweite {
    gesucht: GroesseId,
    einfluss: Einfluss,
    unten: Tragweitengrenze,
    oben: Tragweitengrenze,
}

impl Tragweite {
    /// Die gesuchte Größe.
    #[must_use]
    pub fn gesucht(&self) -> GroesseId {
        self.gesucht
    }

    /// Einfluss am Ort, der die Kurzform bildet.
    #[must_use]
    pub fn einfluss(&self) -> Einfluss {
        self.einfluss
    }

    /// Grenze unterhalb des Orts.
    #[must_use]
    pub fn unten(&self) -> Tragweitengrenze {
        self.unten
    }

    /// Grenze oberhalb des Orts.
    #[must_use]
    pub fn oben(&self) -> Tragweitengrenze {
        self.oben
    }
}

/// Wo ein Nachweis auf einer Seite zum ersten Mal die Grenze kreuzt (Auslastung 1, Abstand
/// null), vom Ort aus nach außen gesehen. Spätere Kreuzungen werden nicht genannt; die
/// Punkte des Verlaufs zeigen sie.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kreuzung {
    /// Erste Kreuzung vom Ort aus an dieser Stelle.
    Bei(Stelle),
    /// Im Verlauf über eine Größe mit Menge: Die erste Kreuzung vom Ort aus liegt zwischen
    /// zwei erlaubten Werten. Dazwischen hat die Größe keinen Wert, also keine Stelle.
    Zwischen {
        /// Der letzte Wert auf der Seite des Orts.
        innen: Stelle,
        /// Der erste Wert jenseits der Grenze.
        aussen: Stelle,
    },
    /// Im Verlauf dieser Seite kreuzt sie nicht, bis zu ihrem Ende.
    KeinUebergangImVerlauf,
}

/// Der wahre Übergang eines Nachweises (je Seite die erste Kreuzung vom Ort aus), daneben
/// die erste Näherung aus der Antwort.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Uebergang {
    block: Blockkennung,
    unten: Kreuzung,
    oben: Kreuzung,
    erste_ordnung: Option<AbstandErsterOrdnung>,
}

impl Uebergang {
    /// Der Nachweis.
    #[must_use]
    pub fn block(&self) -> Blockkennung {
        self.block
    }

    /// Erste Kreuzung unterhalb des Orts.
    #[must_use]
    pub fn unten(&self) -> Kreuzung {
        self.unten
    }

    /// Erste Kreuzung oberhalb des Orts.
    #[must_use]
    pub fn oben(&self) -> Kreuzung {
        self.oben
    }

    /// Der Abstand erster Ordnung über die Größe des Verlaufs, wie ihn die Antwort am Ort
    /// nennt; `None`, wenn der Nachweis am Ort nicht bewertbar ist.
    #[must_use]
    pub fn erste_ordnung(&self) -> Option<AbstandErsterOrdnung> {
        self.erste_ordnung
    }
}

/// Ein Fallblock wechselt an dieser Stelle den Fall. `von` gilt unterhalb der Stelle,
/// `nach` oberhalb, unabhängig von der Seite des Orts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fallwechsel {
    stelle: Stelle,
    block: Blockkennung,
    von: usize,
    nach: usize,
    unten: usize,
    oben: usize,
}

impl Fallwechsel {
    /// Stelle des Wechsels: die Mitte der letzten Klammer der Bisektion, deren Breite in
    /// `t` unter 1e-7 liegt. Die wahre Grenze liegt also höchstens 5e-8 in `t` daneben
    /// (über Faktoren relativ, über Werte in Bereichsbreiten). Die beiden Enden der Klammer
    /// sind die Punkte [`Fallwechsel::punkt_unten`] und [`Fallwechsel::punkt_oben`]. Im
    /// Verlauf über eine Größe mit Menge gibt es keine Bisektion: Die Stelle ist die Mitte
    /// (in `t`) zwischen den beiden erlaubten Werten.
    #[must_use]
    pub fn stelle(&self) -> Stelle {
        self.stelle
    }

    /// Index in [`Verlauf::punkte`] des Punkts direkt unterhalb der Stelle, im Fall `von`.
    #[must_use]
    pub fn punkt_unten(&self) -> usize {
        self.unten
    }

    /// Index in [`Verlauf::punkte`] des Punkts direkt oberhalb der Stelle, im Fall `nach`;
    /// stets `punkt_unten() + 1`.
    #[must_use]
    pub fn punkt_oben(&self) -> usize {
        self.oben
    }

    /// Der Fallblock.
    #[must_use]
    pub fn block(&self) -> Blockkennung {
        self.block
    }

    /// Nummer des Falls unterhalb der Stelle.
    #[must_use]
    pub fn von(&self) -> usize {
        self.von
    }

    /// Nummer des Falls oberhalb der Stelle.
    #[must_use]
    pub fn nach(&self) -> usize {
        self.nach
    }
}

/// Der Verlauf einer geprüften Frage über einer bekannten Größe.
#[derive(Debug, Clone, PartialEq)]
pub struct Verlauf {
    ueber: GroesseId,
    ort: usize,
    punkte: Vec<Verlaufspunkt>,
    unten: Ende,
    oben: Ende,
    tragweiten: Vec<Tragweite>,
    uebergaenge: Vec<Uebergang>,
    fallwechsel: Vec<Fallwechsel>,
}

impl Verlauf {
    /// Die bekannte Größe des Verlaufs.
    #[must_use]
    pub fn ueber(&self) -> GroesseId {
        self.ueber
    }

    /// Gelöste Punkte, aufsteigend in der Stelle.
    #[must_use]
    pub fn punkte(&self) -> &[Verlaufspunkt] {
        &self.punkte
    }

    /// Der Punkt am Ort.
    #[must_use]
    pub fn ort(&self) -> Option<&Verlaufspunkt> {
        self.punkte.get(self.ort)
    }

    /// Stelle des Orts in [`Verlauf::punkte`].
    #[must_use]
    pub fn ort_index(&self) -> usize {
        self.ort
    }

    /// Wie die Seite unterhalb des Orts endet.
    #[must_use]
    pub fn ende_unten(&self) -> &Ende {
        &self.unten
    }

    /// Wie die Seite oberhalb des Orts endet.
    #[must_use]
    pub fn ende_oben(&self) -> &Ende {
        &self.oben
    }

    /// Tragweite der Kurzform je gesuchter Größe, in der Reihenfolge der Frage.
    #[must_use]
    pub fn tragweiten(&self) -> &[Tragweite] {
        &self.tragweiten
    }

    /// Tragweite einer bestimmten gesuchten Größe.
    #[must_use]
    pub fn tragweite(&self, gesucht: GroesseId) -> Option<&Tragweite> {
        self.tragweiten.iter().find(|t| t.gesucht == gesucht)
    }

    /// Übergang je Nachweis, in der Reihenfolge der Frage.
    #[must_use]
    pub fn uebergaenge(&self) -> &[Uebergang] {
        &self.uebergaenge
    }

    /// Übergang eines bestimmten Nachweises.
    #[must_use]
    pub fn uebergang(&self, block: impl Into<Blockkennung>) -> Option<&Uebergang> {
        let block = block.into();
        self.uebergaenge.iter().find(|u| u.block == block)
    }

    /// Fallwechsel beider Seiten, aufsteigend in der Stelle.
    #[must_use]
    pub fn fallwechsel(&self) -> &[Fallwechsel] {
        &self.fallwechsel
    }
}

/// Fehler beim Bilden eines Verlaufs.
#[derive(Debug, Clone, PartialEq)]
pub enum VerlaufFehler {
    /// Die Größe ist in der Frage nicht bekannt.
    NichtBekannt {
        /// Name der Größe.
        name: String,
    },
    /// Die Größe ist bekannt, kommt aber im Ausschnitt nicht vor: Sie hat keinen Einfluss,
    /// ein Verlauf zeigte nur Waagerechte.
    KeinEinfluss {
        /// Name der Größe.
        name: String,
    },
    /// Die Faktoren sind nicht endlich und positiv oder umschließen den Ort nicht.
    FaktorenUngueltig {
        /// Unterer Faktor.
        unten: f64,
        /// Oberer Faktor.
        oben: f64,
    },
    /// Die Werte sind nicht endlich, liegen nicht im Bereich oder umschließen den Ort nicht.
    WerteUngueltig {
        /// Unterer Wert.
        von: f64,
        /// Oberer Wert.
        bis: f64,
        /// Wert am Ort.
        ort: f64,
    },
    /// Die Spanne passt nicht zur Wertart: Faktoren für eine Größe mit Vorzeichen oder
    /// Werte für eine positive.
    SpanneUnpassend {
        /// Name der Größe.
        name: String,
        /// Ihre Wertart.
        wertart: Wertart,
    },
    /// Die Punktzahl ist 0 oder größer als [`PUNKTE_HOECHSTENS`].
    Punktzahl {
        /// Die verlangte Zahl.
        punkte: u32,
    },
    /// Der Ort löst nicht auf dem verlangten Ast einer Nebenlösung (anderer Wert oder nur
    /// mit weiterem Anlauf).
    NichtAufDemAst,
    /// Der Ort selbst ist nicht lösbar.
    Ort(RechenFehler),
    /// Der Aufrufer hat die Rechnung abgebrochen ([`wahlverlauf_mit`]).
    Abgebrochen,
    /// Eine innere Annahme ist verletzt (Fehler im Kern, nicht im Modell).
    Intern(crate::innen::Innen),
}

impl VerlaufFehler {
    /// Ein innerer Fehler an der Stelle des Aufrufs.
    #[must_use]
    #[track_caller]
    pub fn intern() -> Self {
        Self::Intern(Innen::hier())
    }
}

impl fmt::Display for VerlaufFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NichtBekannt { name } => schreibe!(
                f,
                "Größe \"{name}\" ist in der Frage nicht bekannt, ein Verlauf braucht eine bekannte Größe",
                "quantity \"{name}\" is not known in the question, a plot needs a known quantity"
            ),
            Self::KeinEinfluss { name } => schreibe!(
                f,
                "Größe \"{name}\" wirkt in dieser Frage nicht, ihr Verlauf wäre waagerecht",
                "quantity \"{name}\" has no effect in this question, its plot would be flat"
            ),
            Self::FaktorenUngueltig { unten, oben } => schreibe!(
                f,
                "Faktoren {unten} bis {oben} ungültig: beide positiv, unten höchstens 1, oben mindestens 1",
                "factors {unten} to {oben} invalid: both positive, lower at most 1, upper at least 1"
            ),
            Self::Punktzahl { punkte } => {
                schreibe!(
                    f,
                    "{punkte} Punkte: erlaubt sind 1 bis {PUNKTE_HOECHSTENS}",
                    "{punkte} points: allowed are 1 to {PUNKTE_HOECHSTENS}"
                )
            }
            Self::WerteUngueltig { von, bis, ort } => schreibe!(
                f,
                "Werte {von} bis {bis} ungültig: endlich, im Bereich der Größe und um den Wert {ort} am Ort",
                "values {von} to {bis} invalid: finite, within the range of the quantity and around the value {ort} at the location"
            ),
            Self::SpanneUnpassend { name, wertart } => match wertart {
                Wertart::Positiv => schreibe!(
                    f,
                    "Größe \"{name}\" ist positiv: ihr Verlauf braucht eine Spanne in Faktoren um den Wert",
                    "quantity \"{name}\" is positive: its plot needs a span in factors around the value"
                ),
                Wertart::MitVorzeichen => schreibe!(
                    f,
                    "Größe \"{name}\" hat ein Vorzeichen: ihr Verlauf braucht eine Spanne in Werten, keine Faktoren",
                    "quantity \"{name}\" has a sign: its plot needs a span in values, not factors"
                ),
            },
            Self::Ort(fehler) => schreibe!(
                f,
                "am Ort nicht lösbar: {fehler}",
                "not solvable at the location: {fehler}"
            ),
            Self::Abgebrochen => schreibe!(f, "abgebrochen", "cancelled"),
            Self::NichtAufDemAst => schreibe!(
                f,
                "Der Ort löst nicht auf dem Ast der anderen Lösung (anderer Wert oder nur mit weiterem Anlauf); dieser Ast wird nicht gezeigt",
                "the point does not solve on the branch of the other solution (different value or only with another attempt); this branch is not shown"
            ),
            Self::Intern(stelle) => schreibe!(
                f,
                "innerer Fehler des Verlaufs: eine Annahme im Programm hielt nicht (an {stelle}). Das liegt an wirknetz, nicht am Modell; bitte mit dem Modell melden",
                "internal error of the plot: an assumption in the program did not hold (at {stelle}). This is a bug in wirknetz, not in the model; please report it with the model"
            ),
        }
    }
}

impl Error for VerlaufFehler {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Ort(fehler) => Some(fehler),
            Self::NichtBekannt { .. }
            | Self::KeinEinfluss { .. }
            | Self::FaktorenUngueltig { .. }
            | Self::WerteUngueltig { .. }
            | Self::SpanneUnpassend { .. }
            | Self::Punktzahl { .. }
            | Self::NichtAufDemAst
            | Self::Abgebrochen
            | Self::Intern(_) => None,
        }
    }
}

/// Ein gelöster Punkt mit seiner Belegung als Start für Nachbarn.
#[derive(Clone)]
struct Stand {
    punkt: Verlaufspunkt,
    /// Stelle im Rechenmaß der Achse.
    t: f64,
    belegung: Belegung,
    /// Gelöste Gitter der Verläufe als warmer Start des Nachbarn (nur mit Verläufen).
    vorlage: Option<Vorlage>,
    /// Je Ziel der Frage `u(z)` (`ln z` oder `z / Bereichsbreite`) und seine Ableitung nach
    /// `t`, für die Prüfung des nächsten Schritts.
    ziele: Vec<(f64, f64)>,
}

impl Stand {
    /// `true`, wenn `neu` zum Ast dieses Stands passt: Jedes Ziel liegt in `u(z)` höchstens
    /// [`ABWEICHUNG_VORHERSAGE`] neben der Vorhersage mit der mittleren Ableitung beider
    /// Enden. Auf einem stetigen Ast wird die Abweichung beim Halbieren kleiner (dritte
    /// Ordnung in der Schrittweite), ein Sprung auf einen anderen Ast bleibt.
    fn passt(&self, neu: &Self) -> bool {
        let schritt = neu.t - self.t;
        self.ziele.len() == neu.ziele.len()
            && self
                .ziele
                .iter()
                .zip(&neu.ziele)
                .all(|(&(alt, ea), &(jetzt, en))| {
                    (jetzt - alt - 0.5 * (ea + en) * schritt).abs() <= ABWEICHUNG_VORHERSAGE
                })
    }
}

/// Eine Seite des Verlaufs: gelöste Punkte vom Ort aus nach außen, ohne den Ort, und die
/// Fallwechsel in dieser Reihenfolge.
struct Seite {
    staende: Vec<Stand>,
    ende: Ende,
    wechsel: Vec<Fallwechsel>,
}

/// Rechnet Punkte der Frage bei verschiedenen Werten von x.
struct Rechner<'f, 'm> {
    frage: &'f GepruefteFrage<'m>,
    ueber: GroesseId,
    achse: Achse,
}

impl Rechner<'_, '_> {
    /// Löst einen Punkt vom Start des Nachbarn aus. Er gilt nur als gelöst, wenn jeder
    /// Teil von diesem Start aus konvergiert, ohne weiteren Anlauf; sonst läge die Lösung
    /// womöglich auf einem anderen Ast.
    fn loese(&self, faktor: f64, start: &Stand) -> Result<Stand, Fehlschlag> {
        let mut belegung = start.belegung.clone();
        let x = self.achse.x(faktor);
        belegung.setze(self.ueber, x);
        let mut ort = Ort::neu(self.frage, &belegung)?;
        // Verläufe starten warm aus dem Gitter des Nachbarn: kalt bräuchte der Feldlöser
        // oft einen Anlauf, und der Punkt gälte als womöglich auf einem anderen Ast.
        if let Some(vorlage) = &start.vorlage {
            ort = ort.mit_vorlage(vorlage);
        }
        let loesung = ort.loese()?;
        if loesung.anlaeufe() > 0 {
            return Err(Fehlschlag::Anlauf(loesung.belegung()));
        }
        Ok(self.stand(faktor, x, &loesung)?)
    }

    fn stand(&self, faktor: f64, x: f64, loesung: &Loesung<'_, '_>) -> Result<Stand, RechenFehler> {
        let ziele = self
            .frage
            .ziele()
            .iter()
            .map(|&g| {
                let z = loesung.wert(g).ok_or(RechenFehler::intern())?;
                let mass = loesung.mass(g).ok_or(RechenFehler::intern())?;
                // Das Rechenmaß der Achse ist das `u` von x, die Wirkung also d u(z) / dt.
                let e = loesung
                    .wirkung_roh(g, self.ueber)
                    .ok_or(RechenFehler::intern())?;
                Ok((mass.u(z), e))
            })
            .collect::<Result<_, RechenFehler>>()?;
        Ok(Stand {
            t: self.achse.t(faktor),
            punkt: self.punkt(faktor, x, loesung)?,
            belegung: loesung.belegung(),
            vorlage: (!self.frage.bedarf().is_empty()).then(|| loesung.vorlage()),
            ziele,
        })
    }

    /// Geht von `von` zum Faktor `goal` auf demselben Ast. Passt ein Schritt nicht zum Ast
    /// (siehe [`Stand::passt`]), braucht er einen Anlauf oder scheitert er, wird er
    /// halbiert und vom letzten passenden Zwischenpunkt aus weitergegangen, bis
    /// [`KLEINSTER_SCHRITT`] unterschritten ist. Zwischenpunkte dienen nur der Prüfung.
    ///
    /// Landet ein Schritt in einem anderen Fall, gilt die Vorhersageprüfung für ihn nicht:
    /// Mit [`ImWechsel::Folgen`] sucht [`Rechner::fallgrenze`] die Stelle, und der Weg geht
    /// vom Punkt danach weiter; mit [`ImWechsel::Scheitern`] endet der Schritt dort.
    fn schreite(
        &self,
        von: &Stand,
        ziel: f64,
        im_wechsel: ImWechsel,
    ) -> Result<Schritt, Box<Abbruch>> {
        let t_ziel = self.achse.t(ziel);
        let mut aktuell = von.clone();
        let mut schritt = t_ziel - von.t;
        let mut letzter = Fehlschlag::Ast(Belegung::neu());
        let mut unterwegs = Unterwegs::default();
        // Stelle des letzten Punkts, der schon im Verlauf steht.
        let mut gezeigt = von.t;
        for _ in 0..HOECHSTE_ZWISCHENSCHRITTE {
            let rest = t_ziel - aktuell.t;
            let am_ziel = schritt.abs() >= rest.abs();
            let faktor = if am_ziel {
                ziel
            } else {
                self.achse.stelle(aktuell.t + schritt)
            };
            match self.loese(faktor, &aktuell) {
                Ok(neu) if neu.punkt.faelle != aktuell.punkt.faelle => match im_wechsel {
                    ImWechsel::Scheitern => {
                        letzter = Fehlschlag::Ast(neu.belegung);
                        break;
                    }
                    ImWechsel::Folgen => match self.fallgrenze(&aktuell, &neu) {
                        Ok((davor, danach, wechsel)) => {
                            if (davor.t - gezeigt).abs() > 0.0 {
                                unterwegs.staende.push(davor);
                            }
                            gezeigt = danach.t;
                            aktuell = danach.clone();
                            unterwegs.staende.push(danach);
                            unterwegs.wechsel.extend(wechsel);
                            schritt = t_ziel - aktuell.t;
                            continue;
                        }
                        Err(gescheitert) => {
                            let (davor, grund) = *gescheitert;
                            aktuell = davor;
                            letzter = grund;
                            break;
                        }
                    },
                },
                Ok(neu) if aktuell.passt(&neu) => {
                    if am_ziel {
                        return Ok(Schritt {
                            stand: neu,
                            unterwegs,
                        });
                    }
                    // Passender Zwischenpunkt: von dort mit doppelter Weite weiter.
                    aktuell = neu;
                    schritt *= 2.0;
                    continue;
                }
                Ok(neu) => letzter = Fehlschlag::Ast(neu.belegung),
                Err(f) => letzter = f,
            }
            schritt = 0.5 * if am_ziel { rest } else { schritt };
            if schritt.abs() < KLEINSTER_SCHRITT {
                break;
            }
        }
        let weiter = (aktuell.t - gezeigt).abs() > 0.0;
        Err(Box::new(Abbruch {
            grund: letzter,
            unterwegs,
            zwischen: weiter.then_some(aktuell),
        }))
    }

    /// Sucht zwischen `innen` und `aussen` (in verschiedenen Fällen) die Stelle des
    /// Fallwechsels durch Bisektion in `t` bis [`BISEKTION_BREITE`]. Die Punkte davor
    /// gehen über [`Rechner::schreite`] im Fall von `innen`; der Punkt danach wird vom
    /// Punkt davor aus gelöst, ohne Vorhersageprüfung. Liefert beide Punkte und je
    /// gewechseltem Fallblock einen [`Fallwechsel`]; ist der Punkt danach nicht lösbar,
    /// den Punkt davor und den Grund.
    fn fallgrenze(&self, innen: &Stand, aussen: &Stand) -> Fallgrenze {
        let mut davor = innen.clone();
        let mut b = aussen.t;
        for _ in 0..BISEKTION_SCHRITTE {
            if (b - davor.t).abs() < BISEKTION_BREITE {
                break;
            }
            let mitte = 0.5 * (davor.t + b);
            match self.schreite(&davor, self.achse.stelle(mitte), ImWechsel::Scheitern) {
                Ok(schritt) => davor = schritt.stand,
                Err(_) => b = mitte,
            }
        }
        let danach = match self.loese(self.achse.stelle(b), &davor) {
            Ok(danach) => danach,
            Err(grund) => return Err(Box::new((davor, grund))),
        };
        let stelle = self
            .achse
            .als_stelle(self.achse.stelle(0.5 * (davor.t + b)));
        let aufwaerts = b > davor.t;
        let wechsel: Vec<Fallwechsel> = danach
            .punkt
            .faelle
            .iter()
            .filter_map(|n| {
                let alt = davor.punkt.fall(n.block)?;
                (alt != n.fall).then(|| {
                    let (von, nach) = if aufwaerts {
                        (alt, n.fall)
                    } else {
                        (n.fall, alt)
                    };
                    Fallwechsel {
                        stelle,
                        block: n.block,
                        von,
                        nach,
                        // Gesetzt, wenn die Punkte des Verlaufs stehen.
                        unten: 0,
                        oben: 0,
                    }
                })
            })
            .collect();
        if wechsel.is_empty() {
            // Am Ende der Suche doch derselbe Fall: kein Wechsel, sondern ein Ast, der
            // vom Nachbarn aus nicht erreichbar ist.
            return Err(Box::new((davor, Fehlschlag::Ast(danach.belegung))));
        }
        Ok((davor, danach, wechsel))
    }

    fn punkt(
        &self,
        faktor: f64,
        x: f64,
        loesung: &Loesung<'_, '_>,
    ) -> Result<Verlaufspunkt, RechenFehler> {
        let frage = self.frage;
        let werte = frage
            .gesucht_einzeln()
            .iter()
            .map(|&g| {
                Ok(Punktwert {
                    gesucht: g,
                    wert: loesung.wert(g).ok_or(RechenFehler::intern())?,
                    einfluss: loesung
                        .einfluss(g, self.ueber)
                        .ok_or(RechenFehler::intern())?,
                })
            })
            .collect::<Result<_, RechenFehler>>()?;
        let nachweise = frage
            .nachweise()
            .iter()
            .map(|&b| nachweiswert(frage, b, loesung))
            .collect();
        Ok(Verlaufspunkt {
            stelle: self.achse.als_stelle(faktor),
            x,
            werte,
            nachweise,
            faelle: loesung.faelle().to_vec(),
        })
    }

    /// Löst eine Seite Punkt für Punkt, Start jeweils aus dem Nachbarn.
    fn seite(&self, ort: &Stand, faktoren: &[f64], beschnitten: bool) -> Seite {
        let mut staende: Vec<Stand> = Vec::with_capacity(faktoren.len());
        let mut wechsel = Vec::new();
        for &faktor in faktoren {
            let von = staende.last().unwrap_or(ort);
            match self.schreite(von, faktor, ImWechsel::Folgen) {
                Ok(Schritt { stand, unterwegs }) => {
                    staende.extend(unterwegs.staende);
                    wechsel.extend(unterwegs.wechsel);
                    staende.push(stand);
                }
                Err(abbruch) => {
                    let Abbruch {
                        grund: fehlschlag,
                        unterwegs,
                        zwischen,
                    } = *abbruch;
                    staende.extend(unterwegs.staende);
                    wechsel.extend(unterwegs.wechsel);
                    staende.extend(zwischen);
                    let letzter = staende.last().unwrap_or(ort);
                    let erreicht = self.achse.als_stelle(letzter.punkt.zahl());
                    let vorletzter = match staende.len() {
                        0 => None,
                        1 => Some(ort),
                        n => staende.get(n - 2),
                    };
                    let mut am_rand = self.am_rand(&letzter.belegung);
                    let mut dazu = |neu: Vec<AmRand>| {
                        for r in neu {
                            if !am_rand.contains(&r) {
                                am_rand.push(r);
                            }
                        }
                    };
                    dazu(self.ueber_rand(vorletzter, letzter, self.achse.t(faktor)));
                    let ende = match fehlschlag {
                        Fehlschlag::Anlauf(verworfen) | Fehlschlag::Ast(verworfen) => {
                            dazu(self.am_rand(&verworfen));
                            Ende::AstEndet {
                                stelle: self.achse.als_stelle(faktor),
                                erreicht,
                                am_rand,
                            }
                        }
                        Fehlschlag::Rechnen(fehler) => {
                            dazu(self.vom_fehler(&fehler));
                            Ende::NichtLoesbar {
                                stelle: self.achse.als_stelle(faktor),
                                erreicht,
                                fehler,
                                am_rand,
                            }
                        }
                    };
                    return Seite {
                        staende,
                        ende,
                        wechsel,
                    };
                }
            }
        }
        Seite {
            staende,
            ende: if beschnitten {
                Ende::BereichVonX
            } else {
                Ende::Vollstaendig
            },
            wechsel,
        }
    }

    /// Unbekannte der Frage, die in `belegung` höchstens [`NAEHE_RAND`] neben einem Rand
    /// ihres Bereichs liegen.
    fn am_rand(&self, belegung: &Belegung) -> Vec<AmRand> {
        self.frage
            .unbekannte()
            .filter_map(|groesse| {
                let g = self.frage.groesse(groesse)?;
                let bereich = g.bereich()?;
                let mass = Mass::von(Some(g));
                let u = mass.u(belegung.wert(groesse)?);
                let nahe = |grenze: Option<f64>| {
                    grenze.is_some_and(|grenze| (u - mass.u(grenze)).abs() <= NAEHE_RAND)
                };
                let rand = if nahe(bereich.untere()) {
                    Rand::Unten
                } else if nahe(bereich.obere()) {
                    Rand::Oben
                } else {
                    return None;
                };
                Some(AmRand { groesse, rand })
            })
            .collect()
    }

    /// Unbekannte, die auf dem Weg zum nicht erreichten Punkt bei `ziel_t` über einen Rand
    /// ihres Bereichs liefen: Gerade in `x` durch die letzten beiden Stände fortgesetzt (ohne
    /// zweiten Stand für Ziele mit ihrer Ableitung), liegt die Größe dort auf oder jenseits
    /// des Rands. So erscheint auch eine positive Größe (`0..`), die steil auf null zuläuft
    /// und in `ln` noch weit von ihrem Rand ist, in der Liste.
    fn ueber_rand(&self, vorletzter: Option<&Stand>, letzter: &Stand, ziel_t: f64) -> Vec<AmRand> {
        let schritt = ziel_t - letzter.t;
        self.frage
            .unbekannte()
            .filter_map(|groesse| {
                let g = self.frage.groesse(groesse)?;
                let bereich = g.bereich()?;
                let z = letzter.belegung.wert(groesse)?;
                let steigung = match vorletzter {
                    Some(v) if (letzter.t - v.t).abs() > 0.0 => {
                        (z - v.belegung.wert(groesse)?) / (letzter.t - v.t)
                    }
                    _ => {
                        let i = self.frage.ziele().iter().position(|&z| z == groesse)?;
                        let (_, e) = *letzter.ziele.get(i)?;
                        match Mass::von(Some(g)) {
                            Mass::Log => z * e,
                            Mass::Linear { breite } => e * breite,
                        }
                    }
                };
                let dort = z + steigung * schritt;
                let rand = if bereich.untere().is_some_and(|u| dort <= u) {
                    Rand::Unten
                } else if bereich.obere().is_some_and(|o| dort >= o) {
                    Rand::Oben
                } else {
                    return None;
                };
                Some(AmRand { groesse, rand })
            })
            .collect()
    }

    /// Unbekannte, die der gescheiterte Schritt des Lösers an den Rand gedrückt hat.
    fn vom_fehler(&self, fehler: &RechenFehler) -> Vec<AmRand> {
        let mut fehler = fehler;
        while let RechenFehler::KeineLoesung { erster, .. } = fehler {
            fehler = erster;
        }
        let RechenFehler::KeineKonvergenz { am_rand, .. } = fehler else {
            return Vec::new();
        };
        am_rand
            .iter()
            .filter_map(|(name, rand)| {
                Some(AmRand {
                    groesse: self.frage.groesse_id(name)?,
                    rand: *rand,
                })
            })
            .collect()
    }

    /// Bisektion in `t` zwischen einem Stand, an dem `innen` gilt, und einem Faktor
    /// außen, an dem es nicht gilt. Liefert den Faktor der Grenze. Jeder Zwischenpunkt geht
    /// über [`Rechner::schreite`] vom inneren Stand aus; einer, der nicht auf demselben Ast
    /// erreichbar ist, zählt als außen.
    fn bisektion(&self, innen: &Stand, aussen: f64, gilt: &dyn Fn(&Verlaufspunkt) -> bool) -> f64 {
        let mut a = innen.t;
        let mut b = self.achse.t(aussen);
        let mut start = innen.clone();
        for _ in 0..BISEKTION_SCHRITTE {
            if (b - a).abs() < BISEKTION_BREITE {
                break;
            }
            let mitte = 0.5 * (a + b);
            match self.schreite(&start, self.achse.stelle(mitte), ImWechsel::Folgen) {
                Ok(Schritt { stand, .. }) if gilt(&stand.punkt) => {
                    a = mitte;
                    start = stand;
                }
                Ok(_) | Err(_) => b = mitte,
            }
        }
        self.achse.stelle(0.5 * (a + b))
    }
}

/// Auslastung `links / rechts` oder Abstand `rechts - links` eines Nachweises.
pub(crate) fn nachweiswert(
    frage: &GepruefteFrage<'_>,
    block: Blockkennung,
    loesung: &Loesung<'_, '_>,
) -> Nachweiswert {
    nachweis_mit_verletzung(frage, block, loesung).0
}

/// Wie [`nachweiswert`], dazu die Verletzung ohne Einheit (positiv heißt verletzt): `ln` der
/// Auslastung, beim Abstand `(links - rechts) / max(|links|, |rechts|)`. Vergleichbar über
/// Nachweise und Orte hinweg (Rangliste der Varianten). `None`, wenn nicht bewertbar.
pub(crate) fn nachweis_mit_verletzung(
    frage: &GepruefteFrage<'_>,
    block: Blockkennung,
    loesung: &Loesung<'_, '_>,
) -> (Nachweiswert, Option<f64>) {
    let Some(Seiten::Ungleichung(links, rechts)) = frage.seiten(block) else {
        return (Nachweiswert::NichtBewertbar, None);
    };
    // Gleiche Regel wie die Antwort: Auslastung, wenn beide Seiten positiv gebaut sind.
    let Some(mit_abstand) = crate::antwort::seiten_mit_abstand(loesung, links, rechts) else {
        return (Nachweiswert::NichtBewertbar, None);
    };
    let seiten = || {
        // Über Verläufe: Kennzahlen oder die ungünstigste Stelle.
        let (l, r) = if let Some(seiten) = loesung.seiten_im_verlauf(links, rechts, !mit_abstand) {
            seiten.map(|(l, r, _)| (l, r))?
        } else {
            let wert = |g: GroesseId| loesung.wert(g);
            (links.wert(&wert)?, rechts.wert(&wert)?)
        };
        (l.is_finite() && r.is_finite()).then_some((l, r))
    };
    let wert = if mit_abstand {
        seiten().map(|(l, r)| {
            let groesse = l.abs().max(r.abs());
            let verletzung = if groesse > 0.0 {
                (l - r) / groesse
            } else {
                0.0
            };
            (Nachweiswert::Abstand(r - l), Some(verletzung))
        })
    } else {
        seiten()
            .filter(|&(l, r)| l > 0.0 && r > 0.0)
            .map(|(l, r)| (Nachweiswert::Auslastung(l / r), Some((l / r).ln())))
    };
    wert.unwrap_or((Nachweiswert::NichtBewertbar, None))
}

/// Stellen einer Seite: `anzahl` gleich verteilte Schritte in `t` bis `t_rand`.
fn stellen(achse: Achse, t_rand: f64, anzahl: u32) -> Vec<f64> {
    (1..=anzahl)
        .map(|j| achse.stelle(t_rand * f64::from(j) / f64::from(anzahl)))
        .collect()
}

/// Teilt die Punkte außer dem Ort nach der Länge der Seiten in `t` auf.
fn aufteilung(rest: u32, laenge_unten: f64, laenge_oben: f64) -> (u32, u32) {
    let summe = laenge_unten + laenge_oben;
    if rest == 0 || summe <= 0.0 {
        return (0, 0);
    }
    let soll = laenge_unten / summe;
    let mut beste = 0;
    let mut abstand = f64::INFINITY;
    for m in 0..=rest {
        let a = (f64::from(m) / f64::from(rest) - soll).abs();
        if a < abstand {
            abstand = a;
            beste = m;
        }
    }
    // Eine Seite mit Länge bekommt mindestens einen Punkt, wenn es genug gibt.
    if rest >= 2 {
        if laenge_unten > 0.0 && beste == 0 {
            beste = 1;
        }
        if laenge_oben > 0.0 && beste == rest {
            beste = rest - 1;
        }
    }
    (beste, rest - beste)
}

/// Wie weit der Verlauf in `t` nach unten und oben reicht und ob der Bereich von x
/// beschnitten hat.
struct Weite {
    achse: Achse,
    t_unten: f64,
    t_oben: f64,
    beschnitten_unten: bool,
    beschnitten_oben: bool,
}

/// Achse und Weite aus der Spanne der Frage, dem Wert am Ort und dem Bereich von x.
fn weite(
    auftrag: &Verlaufsfrage,
    groesse: Option<&Groesse>,
    name: &dyn Fn() -> String,
    x0: f64,
) -> Result<Weite, VerlaufFehler> {
    let wertart = groesse.map_or(Wertart::MitVorzeichen, Groesse::wertart);
    let bereich = groesse.and_then(Groesse::bereich);
    let unpassend = || VerlaufFehler::SpanneUnpassend {
        name: name(),
        wertart,
    };
    match (wertart, auftrag.spanne) {
        (Wertart::Positiv, Spanne::Vorgabe | Spanne::Faktoren { .. } | Spanne::Werte { .. }) => {
            let (unten, oben) = match auftrag.spanne {
                Spanne::Faktoren { unten, oben } => (unten, oben),
                // Eine Spanne in Werten (lineare Achse) über eine positive Größe: Der Kern
                // rechnet dennoch in Faktoren um den Ort; die Werte werden umgerechnet,
                // ein Wert bis null oder darunter reicht so weit nach unten wie möglich.
                Spanne::Werte { von, bis } => {
                    if !(von.is_finite() && bis.is_finite() && bis > 0.0 && x0 > 0.0) {
                        return Err(VerlaufFehler::WerteUngueltig { von, bis, ort: x0 });
                    }
                    ((von / x0).clamp(1e-3, 1.0), (bis / x0).max(1.0))
                }
                Spanne::Vorgabe => (FAKTOR_UNTEN_VORGABE, FAKTOR_OBEN_VORGABE),
            };
            let achse = Achse::Faktoren { x0 };
            let mut weite = Weite {
                achse,
                t_unten: unten.ln(),
                t_oben: oben.ln(),
                beschnitten_unten: false,
                beschnitten_oben: false,
            };
            // Beschnitt auf den Bereich der Größe.
            if let Some(b) = bereich {
                // Eine offene Seite ist unendlich und beschneidet nicht.
                let grenze_unten = achse.t(b.untere_oder_unendlich() / x0);
                let grenze_oben = achse.t(b.obere_oder_unendlich() / x0);
                if grenze_unten > weite.t_unten {
                    weite.t_unten = grenze_unten.min(0.0);
                    weite.beschnitten_unten = true;
                }
                if grenze_oben < weite.t_oben {
                    weite.t_oben = grenze_oben.max(0.0);
                    weite.beschnitten_oben = true;
                }
            }
            Ok(weite)
        }
        (Wertart::MitVorzeichen, Spanne::Vorgabe | Spanne::Werte { .. }) => {
            // Ohne Bereich frei: Maßbreite 1 in der Einheit der Größe.
            let b = bereich.unwrap_or(crate::modell::Bereich::frei());
            let (von, bis) = match auftrag.spanne {
                Spanne::Werte { von, bis } => (von, bis),
                Spanne::Vorgabe | Spanne::Faktoren { .. } => b.spanne_um(x0),
            };
            if !(b.enthaelt(von) && b.enthaelt(bis) && von <= x0 && x0 <= bis) {
                return Err(VerlaufFehler::WerteUngueltig { von, bis, ort: x0 });
            }
            let achse = Achse::Werte {
                x0,
                breite: b.massbreite(),
            };
            Ok(Weite {
                achse,
                t_unten: achse.t(von),
                t_oben: achse.t(bis),
                beschnitten_unten: false,
                beschnitten_oben: false,
            })
        }
        (Wertart::MitVorzeichen, Spanne::Faktoren { .. }) => Err(unpassend()),
    }
}

/// Bildet den Verlauf einer geprüften Frage über einer bekannten Größe.
///
/// Die Belegung ist der Ort, wie für [`Ort::neu`]. Über eine positive Größe werden die
/// Faktoren auf ihren Bereich beschnitten, falls sie einen hat; über eine Größe mit
/// Vorzeichen müssen die Werte in ihrem Bereich liegen.
///
/// # Errors
/// [`VerlaufFehler`], wenn die Größe nicht bekannt ist oder nicht wirkt, die Spanne nicht
/// zu ihrer Wertart passt, Faktoren, Werte oder Punktzahl ungültig sind oder der Ort selbst
/// nicht lösbar ist.
pub fn verlauf(
    frage: &GepruefteFrage<'_>,
    belegung: &Belegung,
    auftrag: &Verlaufsfrage,
) -> Result<Verlauf, VerlaufFehler> {
    verlauf_mit_erwartung(frage, belegung, auftrag, &[])
}

/// Der Verlauf auf dem Ast einer Nebenlösung ([`crate::Nebenloesung`]): `belegung` trägt
/// deren Werte als Start; der Ort muss sie ohne weiteren Anlauf treffen, sonst gibt es
/// [`VerlaufFehler::NichtAufDemAst`]. Der Rechner bleibt dann wie sonst auf diesem Ast.
///
/// # Errors
/// Wie [`verlauf`], dazu [`VerlaufFehler::NichtAufDemAst`].
pub fn verlauf_auf_ast(
    frage: &GepruefteFrage<'_>,
    belegung: &Belegung,
    auftrag: &Verlaufsfrage,
    erwartet: &[(GroesseId, f64)],
) -> Result<Verlauf, VerlaufFehler> {
    verlauf_mit_erwartung(frage, belegung, auftrag, erwartet)
}

/// Wie [`verlauf_auf_ast`] (mit leerer `erwartet` wie [`verlauf`]), aber schrittweise: Erst
/// wenige Punkte grob, dann neue Punkte dort, wo sich die gesuchten Größen am stärksten
/// krümmen, auf mehreren Fäden zugleich. Nach jeder Runde (erst mit dem groben Verlauf)
/// ruft sie `melde` mit dem Verlauf bis dahin auf; `false` bricht ab
/// ([`VerlaufFehler::Abgebrochen`]; der letzte gemeldete Verlauf ist dann das Ergebnis).
///
/// Die Punktzahl des Auftrags ist die Höchstzahl: Ist der Verlauf glatt, endet die
/// Verfeinerung früher ([`GENAUIGKEIT_VERLAUF`]). Diskrete Größen rechnen wie sonst und
/// melden nur das Ergebnis.
///
/// # Errors
/// Wie [`verlauf_auf_ast`]; dazu [`VerlaufFehler::Abgebrochen`].
pub fn verlauf_schrittweise(
    frage: &GepruefteFrage<'_>,
    belegung: &Belegung,
    auftrag: &Verlaufsfrage,
    erwartet: &[(GroesseId, f64)],
    melde: &mut dyn FnMut(&Verlauf) -> bool,
) -> Result<Verlauf, VerlaufFehler> {
    verlauf_mit(frage, belegung, auftrag, erwartet, Some(melde))
}

fn verlauf_mit_erwartung(
    frage: &GepruefteFrage<'_>,
    belegung: &Belegung,
    auftrag: &Verlaufsfrage,
    erwartet: &[(GroesseId, f64)],
) -> Result<Verlauf, VerlaufFehler> {
    verlauf_mit(frage, belegung, auftrag, erwartet, None)
}

fn verlauf_mit(
    frage: &GepruefteFrage<'_>,
    belegung: &Belegung,
    auftrag: &Verlaufsfrage,
    erwartet: &[(GroesseId, f64)],
    melde: Option<&mut dyn FnMut(&Verlauf) -> bool>,
) -> Result<Verlauf, VerlaufFehler> {
    let ueber = auftrag.ueber;
    let name = || frage.name_oder_kennung(ueber);
    if !frage.bekannt().contains(&ueber) {
        return Err(VerlaufFehler::NichtBekannt { name: name() });
    }
    if !frage.bekannt_im_ausschnitt().contains(&ueber) {
        return Err(VerlaufFehler::KeinEinfluss { name: name() });
    }
    if let Spanne::Faktoren { unten, oben } = auftrag.spanne
        && !(unten.is_finite() && oben.is_finite() && unten > 0.0 && unten <= 1.0 && oben >= 1.0)
    {
        return Err(VerlaufFehler::FaktorenUngueltig { unten, oben });
    }
    if auftrag.punkte == 0 || auftrag.punkte > PUNKTE_HOECHSTENS {
        return Err(VerlaufFehler::Punktzahl {
            punkte: auftrag.punkte,
        });
    }

    let loesung = Ort::neu(frage, belegung)
        .and_then(Ort::loese)
        .map_err(VerlaufFehler::Ort)?;
    if !erwartet.is_empty() {
        let trifft = erwartet.iter().all(|&(g, soll)| {
            loesung
                .wert(g)
                .is_some_and(|ist| (ist - soll).abs() <= 1e-6 * soll.abs().max(ist.abs()) + 1e-12)
        });
        let anlauf = loesung.starts().iter().any(|s| {
            matches!(
                s,
                crate::rechnen::Start::Anlauf(_) | crate::rechnen::Start::OhneStartwerte
            )
        });
        if !trifft || anlauf {
            return Err(VerlaufFehler::NichtAufDemAst);
        }
    }
    let x0 = loesung.wert(ueber).ok_or(VerlaufFehler::intern())?;
    let weite = weite(auftrag, frage.groesse(ueber), &name, x0)?;
    let achse = weite.achse;
    let rechner = Rechner {
        frage,
        ueber,
        achse,
    };
    let ort = rechner
        .stand(achse.ort(), x0, &loesung)
        .map_err(VerlaufFehler::Ort)?;
    if let Some(groesse) = frage.groesse(ueber)
        && !groesse.wertemenge().ist_stetig()
    {
        let antwort = Antwort::aus(&loesung).map_err(|_| VerlaufFehler::intern())?;
        let verlauf = diskreter_verlauf(&rechner, &ort, &weite, groesse, auftrag.punkte, &antwort)?;
        if let Some(melde) = melde
            && !melde(&verlauf)
        {
            return Err(VerlaufFehler::Abgebrochen);
        }
        return Ok(verlauf);
    }

    if let Some(melde) = melde {
        return schrittweise(&rechner, &ort, &weite, auftrag.punkte, &loesung, melde);
    }

    let (anzahl_unten, anzahl_oben) = aufteilung(auftrag.punkte - 1, -weite.t_unten, weite.t_oben);
    let unten_seite = rechner.seite(
        &ort,
        &stellen(achse, weite.t_unten, anzahl_unten),
        weite.beschnitten_unten,
    );
    let oben_seite = rechner.seite(
        &ort,
        &stellen(achse, weite.t_oben, anzahl_oben),
        weite.beschnitten_oben,
    );

    let tragweiten = tragweiten(&rechner, &ort, &unten_seite, &oben_seite)?;
    let antwort = Antwort::aus(&loesung).map_err(|_| VerlaufFehler::intern())?;
    let uebergaenge = uebergaenge(&rechner, &ort, &unten_seite, &oben_seite, &antwort, false);
    zusammen(
        ueber,
        &ort,
        &unten_seite,
        &oben_seite,
        tragweiten,
        uebergaenge,
    )
}

/// Setzt den Verlauf aus Ort, beiden Seiten, Tragweiten und Übergängen zusammen.
fn zusammen(
    ueber: GroesseId,
    ort: &Stand,
    unten_seite: &Seite,
    oben_seite: &Seite,
    tragweiten: Vec<Tragweite>,
    uebergaenge: Vec<Uebergang>,
) -> Result<Verlauf, VerlaufFehler> {
    let mut fallwechsel: Vec<Fallwechsel> = unten_seite.wechsel.iter().rev().copied().collect();
    fallwechsel.extend(oben_seite.wechsel.iter().copied());
    let ort_index = unten_seite.staende.len();
    let mut punkte: Vec<Verlaufspunkt> = unten_seite
        .staende
        .iter()
        .rev()
        .map(|s| s.punkt.clone())
        .collect();
    punkte.push(ort.punkt.clone());
    punkte.extend(oben_seite.staende.iter().map(|s| s.punkt.clone()));
    for w in &mut fallwechsel {
        let stelle = w.stelle.zahl();
        w.oben = punkte.partition_point(|p| p.zahl() < stelle);
        w.unten = w.oben.checked_sub(1).ok_or(VerlaufFehler::intern())?;
    }
    Ok(Verlauf {
        ueber,
        ort: ort_index,
        punkte,
        unten: unten_seite.ende.clone(),
        oben: oben_seite.ende.clone(),
        tragweiten,
        uebergaenge,
        fallwechsel,
    })
}

/// Zahl der Punkte (Ort eingeschlossen) des groben ersten Verlaufs der schrittweisen
/// Rechnung.
const PUNKTE_GROB: u32 = 9;
/// Die schrittweise Rechnung hört auf, einen Abschnitt zu teilen, wenn die Kurve der Ziele
/// darin höchstens so weit (gemessen an ihrer Spanne) von der Hermite-Kurve durch beide
/// Enden abweicht.
pub const GENAUIGKEIT_VERLAUF: f64 = 1e-3;
/// Kein Abschnitt ist länger als dieser Anteil des Verlaufs, solange Punkte übrig sind.
const ABSCHNITTE_HOECHSTENS: f64 = 24.0;
/// Höchstzahl der Fäden, die zugleich Punkte lösen.
const FAEDEN_HOECHSTENS: usize = 8;

/// Löst `a` und `b` zugleich auf zwei Fäden.
fn zugleich<A: Send, B: Send>(
    a: impl FnOnce() -> A + Send,
    b: impl FnOnce() -> B + Send,
) -> (A, B) {
    let flagge = crate::abbruch::flagge();
    std::thread::scope(|s| {
        let h = s.spawn(|| crate::abbruch::mit_flagge(flagge.as_ref(), a));
        let rb = b();
        match h.join() {
            Ok(ra) => (ra, rb),
            Err(e) => std::panic::resume_unwind(e),
        }
    })
}

/// Ein Abschnitt einer Seite, der geteilt werden soll: seine Seite, der Index des äußeren
/// Endpunkts in `staende` und die Dringlichkeit (ab 1 wird geteilt).
struct Abschnitt {
    oben: bool,
    aussen: usize,
    dringlich: f64,
}

/// Was das Teilen eines Abschnitts ergibt: neue Punkte und Wechsel, oder nichts, wenn die
/// Mitte nicht auf dem Ast liegt.
struct Teilung {
    punkte: Vec<Stand>,
    wechsel: Vec<Fallwechsel>,
}

/// Wie weit die Ziele eines Abschnitts von der Hermite-Kurve durch beide Enden abweichen,
/// gemessen an `spannen` (je Ziel die Spanne seiner Werte).
fn kruemmung(a: &Stand, b: &Stand, spannen: &[f64]) -> f64 {
    let h = b.t - a.t;
    a.ziele
        .iter()
        .zip(&b.ziele)
        .zip(spannen)
        .filter(|(_, s)| **s > 0.0)
        .map(|(((ua, ea), (ub, eb)), s)| (ub - ua - 0.5 * (ea + eb) * h).abs() / s)
        .fold(0.0, f64::max)
}

fn abstand_zum_ort(s: &Stand, ort: &Stand) -> f64 {
    (s.t - ort.t).abs()
}

/// Die dringlichsten Abschnitte der beiden Seiten, höchstens `anzahl`, die geteilt werden
/// sollen (Dringlichkeit ab 1): zu lang oder von den Kurven der Ziele zu stark gekrümmt.
fn waehle_abschnitte(
    ort: &Stand,
    unten: &Seite,
    oben: &Seite,
    tot: &[(bool, u64)],
    hoechstens: u32,
    anzahl: usize,
) -> Vec<Abschnitt> {
    // Wie weit der Verlauf reicht und wie sich die Ziele über ihn bewegen.
    let reicht = abstand_zum_ort(unten.staende.last().unwrap_or(ort), ort)
        + abstand_zum_ort(oben.staende.last().unwrap_or(ort), ort);
    if reicht <= 0.0 {
        return Vec::new();
    }
    let kleinster = reicht / (4.0 * f64::from(hoechstens));
    let spannen: Vec<f64> = (0..ort.ziele.len())
        .map(|i| {
            let (klein, gross) = std::iter::once(ort)
                .chain(&unten.staende)
                .chain(&oben.staende)
                .filter_map(|s| s.ziele.get(i).map(|z| z.0))
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(k, g), u| {
                    (k.min(u), g.max(u))
                });
            gross - klein
        })
        .collect();
    let mut abschnitte: Vec<Abschnitt> = Vec::new();
    for (ist_oben, seite) in [(false, unten), (true, oben)] {
        let mut innen = ort;
        for (i, aussen) in seite.staende.iter().enumerate() {
            let h = (aussen.t - innen.t).abs();
            let schluessel = (ist_oben, innen.t.to_bits());
            if h >= kleinster && !tot.contains(&schluessel) {
                let dringlich = (h / reicht * ABSCHNITTE_HOECHSTENS)
                    .max(kruemmung(innen, aussen, &spannen) / GENAUIGKEIT_VERLAUF);
                if dringlich >= 1.0 {
                    abschnitte.push(Abschnitt {
                        oben: ist_oben,
                        aussen: i,
                        dringlich,
                    });
                }
            }
            innen = aussen;
        }
    }
    abschnitte.sort_by(|a, b| b.dringlich.total_cmp(&a.dringlich));
    abschnitte.truncate(anzahl);
    abschnitte
}

/// Löst die Mitten der Abschnitte, je einen auf einem Faden.
fn loese_teilungen(
    rechner: &Rechner<'_, '_>,
    ort: &Stand,
    unten: &Seite,
    oben: &Seite,
    abschnitte: &[Abschnitt],
) -> Vec<Option<Teilung>> {
    let flagge = crate::abbruch::flagge();
    std::thread::scope(|s| {
        let flagge = &flagge;
        let faeden: Vec<_> = abschnitte
            .iter()
            .map(|ab| {
                let seite = if ab.oben { oben } else { unten };
                let innen = ab
                    .aussen
                    .checked_sub(1)
                    .and_then(|i| seite.staende.get(i))
                    .unwrap_or(ort);
                let aussen = seite.staende.get(ab.aussen);
                s.spawn(move || {
                    crate::abbruch::mit_flagge(flagge.as_ref(), || teile(rechner, innen, aussen?))
                })
            })
            .collect();
        faeden
            .into_iter()
            .map(|f| match f.join() {
                Ok(t) => t,
                Err(e) => std::panic::resume_unwind(e),
            })
            .collect()
    })
}

/// Der Verlauf schrittweise: erst grob, dann wird dort geteilt, wo die Kurven sich am
/// stärksten krümmen (siehe [`verlauf_schrittweise`]).
fn schrittweise(
    rechner: &Rechner<'_, '_>,
    ort: &Stand,
    weite: &Weite,
    hoechstens: u32,
    loesung: &Loesung<'_, '_>,
    melde: &mut dyn FnMut(&Verlauf) -> bool,
) -> Result<Verlauf, VerlaufFehler> {
    let achse = weite.achse;
    let ueber = rechner.ueber;
    let grob = PUNKTE_GROB.min(hoechstens);
    let (anzahl_unten, anzahl_oben) = aufteilung(grob - 1, -weite.t_unten, weite.t_oben);
    let (mut unten, mut oben) = zugleich(
        || {
            rechner.seite(
                ort,
                &stellen(achse, weite.t_unten, anzahl_unten),
                weite.beschnitten_unten,
            )
        },
        || {
            rechner.seite(
                ort,
                &stellen(achse, weite.t_oben, anzahl_oben),
                weite.beschnitten_oben,
            )
        },
    );
    // Zwischenstände tragen weder Tragweiten noch Übergänge: Die brauchen weitere Lösungen
    // und kommen erst zum Schluss, über die feinen Punkte.
    let stand = |u: &Seite, o: &Seite| zusammen(ueber, ort, u, o, Vec::new(), Vec::new());
    if !melde(&stand(&unten, &oben)?) {
        return Err(VerlaufFehler::Abgebrochen);
    }

    let faeden = std::thread::available_parallelism()
        .map_or(1, std::num::NonZero::get)
        .clamp(1, FAEDEN_HOECHSTENS);
    // Abschnitte, deren Mitte nicht auf dem Ast lag: nicht noch einmal versuchen.
    let mut tot: Vec<(bool, u64)> = Vec::new();
    loop {
        let vorhanden = 1 + unten.staende.len() + oben.staende.len();
        let frei = (hoechstens as usize).saturating_sub(vorhanden);
        if frei == 0 {
            break;
        }
        let abschnitte = waehle_abschnitte(ort, &unten, &oben, &tot, hoechstens, faeden.min(frei));
        if abschnitte.is_empty() {
            break;
        }
        let teilungen = loese_teilungen(rechner, ort, &unten, &oben, &abschnitte);
        for (ab, teilung) in abschnitte.iter().zip(teilungen) {
            let seite = if ab.oben { &mut oben } else { &mut unten };
            let innen_t = ab
                .aussen
                .checked_sub(1)
                .and_then(|i| seite.staende.get(i))
                .map_or(ort.t, |s| s.t);
            match teilung {
                Some(t) => {
                    seite.staende.extend(t.punkte);
                    seite.wechsel.extend(t.wechsel);
                }
                None => tot.push((ab.oben, innen_t.to_bits())),
            }
        }
        for seite in [&mut unten, &mut oben] {
            seite
                .staende
                .sort_by(|a, b| abstand_zum_ort(a, ort).total_cmp(&abstand_zum_ort(b, ort)));
            seite.wechsel.sort_by(|a, b| {
                let k = |w: &Fallwechsel| (achse.t(w.stelle.zahl()) - ort.t).abs();
                k(a).total_cmp(&k(b))
            });
        }
        if !melde(&stand(&unten, &oben)?) {
            return Err(VerlaufFehler::Abgebrochen);
        }
    }
    let antwort = Antwort::aus(loesung).map_err(|_| VerlaufFehler::intern())?;
    let tragweiten = tragweiten(rechner, ort, &unten, &oben)?;
    let uebergaenge = uebergaenge(rechner, ort, &unten, &oben, &antwort, false);
    zusammen(ueber, ort, &unten, &oben, tragweiten, uebergaenge)
}

/// Löst die Mitte zwischen `innen` und `aussen` vom inneren Punkt aus (mit Fallwechseln auf
/// dem Weg). Liegt `aussen` in einem anderen Fall als die Mitte, wird auch der Weg dorthin
/// gesucht, damit kein Wechsel verloren geht.
fn teile(rechner: &Rechner<'_, '_>, innen: &Stand, aussen: &Stand) -> Option<Teilung> {
    let achse = rechner.achse;
    let mitte = achse.stelle(0.5 * (innen.t + aussen.t));
    let Schritt { stand, unterwegs } = rechner.schreite(innen, mitte, ImWechsel::Folgen).ok()?;
    let mut punkte = unterwegs.staende;
    let mut wechsel = unterwegs.wechsel;
    if stand.punkt.faelle != aussen.punkt.faelle {
        let weiter = rechner.schreite(&stand, achse.stelle(aussen.t), ImWechsel::Folgen);
        let unterwegs = match weiter {
            Ok(s) => s.unterwegs,
            Err(a) => a.unterwegs,
        };
        punkte.extend(unterwegs.staende);
        wechsel.extend(unterwegs.wechsel);
    }
    punkte.push(stand);
    Some(Teilung { punkte, wechsel })
}

/// Erste Grenze einer Eigenschaft auf einer Seite: Vom Ort nach außen gilt sie bis zu
/// einem Punkt, am nächsten nicht mehr; dazwischen per Bisektion. `None`, wenn sie bis zum
/// letzten gelösten Punkt gilt.
fn grenze_auf(
    rechner: &Rechner<'_, '_>,
    ort: &Stand,
    seite: &Seite,
    gilt: &dyn Fn(&Verlaufspunkt) -> bool,
) -> Option<f64> {
    let mut innen = ort;
    for stand in &seite.staende {
        if !gilt(&stand.punkt) {
            return Some(rechner.bisektion(innen, stand.punkt.zahl(), gilt));
        }
        innen = stand;
    }
    None
}

/// Tragweite der Kurzform je gesuchter Größe.
fn tragweiten(
    rechner: &Rechner<'_, '_>,
    ort: &Stand,
    unten_seite: &Seite,
    oben_seite: &Seite,
) -> Result<Vec<Tragweite>, VerlaufFehler> {
    let (frage, achse) = (rechner.frage, rechner.achse);
    let loesung_ort = &ort.ziele;
    let ziele = frage.ziele();
    frage
        .gesucht_einzeln()
        .iter()
        .enumerate()
        .map(|(i, &g)| {
            let start = ort.punkt.werte.get(i).ok_or(VerlaufFehler::intern())?;
            let (z0, einfluss) = (start.wert, start.einfluss);
            // Ableitung von u(z) nach t am Ort.
            let je_t = ziele
                .iter()
                .position(|&z| z == g)
                .and_then(|k| loesung_ort.get(k))
                .map(|&(_, e)| e)
                .ok_or(VerlaufFehler::intern())?;
            let mass = rechner
                .frage
                .groesse(g)
                .map(|groesse| Mass::von(Some(groesse)))
                .ok_or(VerlaufFehler::intern())?;
            let alle = std::iter::once(ort)
                .chain(&unten_seite.staende)
                .chain(&oben_seite.staende)
                .filter_map(|s| s.punkt.werte.get(i).map(|w| w.wert));
            let (kleinster, groesster) = alle.fold((z0, z0), |(a, b), w| (a.min(w), b.max(w)));
            let spanne = groesster - kleinster;
            // Die Kurzform trägt höchstens bis zum ersten Fallwechsel.
            let faelle_ort = &ort.punkt.faelle;
            let traegt = move |p: &Verlaufspunkt| {
                p.faelle == *faelle_ort
                    && p.werte.get(i).is_some_and(|w| match mass {
                        Mass::Log => {
                            let kurz = match achse {
                                Achse::Faktoren { .. } => z0 * p.zahl().powf(je_t),
                                Achse::Werte { .. } => z0 * (je_t * achse.t(p.zahl())).exp(),
                            };
                            (kurz / w.wert - 1.0).abs() <= ABWEICHUNG_KURZFORM
                        }
                        Mass::Linear { breite } => {
                            let kurz = z0 + je_t * breite * achse.t(p.zahl());
                            (kurz - w.wert).abs() <= ABWEICHUNG_KURZFORM * spanne
                        }
                    })
            };
            let grenze = |seite: &Seite| match grenze_auf(rechner, ort, seite, &traegt) {
                Some(f) => Tragweitengrenze::Bei(achse.als_stelle(f)),
                None => Tragweitengrenze::BisRandDesVerlaufs,
            };
            Ok(Tragweite {
                gesucht: g,
                einfluss,
                unten: grenze(unten_seite),
                oben: grenze(oben_seite),
            })
        })
        .collect()
}

/// Wahrer Übergang je Nachweis, daneben die erste Näherung der Antwort am Ort.
fn uebergaenge(
    rechner: &Rechner<'_, '_>,
    ort: &Stand,
    unten_seite: &Seite,
    oben_seite: &Seite,
    antwort: &Antwort,
    diskret: bool,
) -> Vec<Uebergang> {
    let (frage, ueber) = (rechner.frage, rechner.ueber);
    frage
        .nachweise()
        .iter()
        .enumerate()
        .map(|(i, &block)| {
            let erfuellt0 = ort.punkt.erfuellt(i);
            let kreuzung = |seite: &Seite| {
                let Some(erfuellt0) = erfuellt0 else {
                    return Kreuzung::KeinUebergangImVerlauf;
                };
                let gleiche_seite = move |p: &Verlaufspunkt| p.erfuellt(i) == Some(erfuellt0);
                if diskret {
                    return zwischen_werten(ort, seite, &gleiche_seite);
                }
                match grenze_auf(rechner, ort, seite, &gleiche_seite) {
                    Some(f) => Kreuzung::Bei(rechner.achse.als_stelle(f)),
                    None => Kreuzung::KeinUebergangImVerlauf,
                }
            };
            let erste_ordnung = antwort
                .nachweis(block)
                .and_then(|n| n.bewertung().ok())
                .and_then(|b| b.grenzabstaende().iter().find(|a| a.bekannt() == ueber))
                .map(crate::antwort::Grenzabstand::abstand);
            Uebergang {
                block,
                unten: kreuzung(unten_seite),
                oben: kreuzung(oben_seite),
                erste_ordnung,
            }
        })
        .collect()
}

/// Erste Kreuzung einer Seite über diskrete Werte: zwischen dem letzten Punkt, an dem
/// `gilt` noch zutrifft, und dem ersten, an dem nicht.
fn zwischen_werten(ort: &Stand, seite: &Seite, gilt: &dyn Fn(&Verlaufspunkt) -> bool) -> Kreuzung {
    let mut innen = ort;
    for stand in &seite.staende {
        if !gilt(&stand.punkt) {
            return Kreuzung::Zwischen {
                innen: innen.punkt.stelle,
                aussen: stand.punkt.stelle,
            };
        }
        innen = stand;
    }
    Kreuzung::KeinUebergangImVerlauf
}

/// Höchstens `anzahl` der Werte einer Seite (vom Ort nach außen), gleichmäßig nach ihrer
/// Reihenfolge verteilt; der äußerste bleibt.
fn ausgeduennt(werte: Vec<f64>, anzahl: usize) -> Vec<f64> {
    let laenge = werte.len();
    if anzahl >= laenge {
        return werte;
    }
    (1..=anzahl)
        .filter_map(|k| {
            werte
                .get((k * laenge).div_ceil(anzahl).checked_sub(1)?)
                .copied()
        })
        .collect()
}

/// Verlauf über eine Größe mit Menge: Punkte an den erlaubten Werten der Spanne.
fn diskreter_verlauf(
    rechner: &Rechner<'_, '_>,
    ort: &Stand,
    weite: &Weite,
    groesse: &Groesse,
    punkte: u32,
    antwort: &Antwort,
) -> Result<Verlauf, VerlaufFehler> {
    let achse = weite.achse;
    let x0 = ort.punkt.x;
    let erlaubt = groesse.wertemenge().werte_in(
        groesse.bereich(),
        achse.x(achse.stelle(weite.t_unten)),
        achse.x(achse.stelle(weite.t_oben)),
    );
    let toleranz = TOLERANZ_MENGE * x0.abs().max(1.0);
    let unten: Vec<f64> = erlaubt
        .iter()
        .rev()
        .copied()
        .filter(|&x| x < x0 - toleranz)
        .collect();
    let oben: Vec<f64> = erlaubt
        .iter()
        .copied()
        .filter(|&x| x > x0 + toleranz)
        .collect();
    let rest = punkte.saturating_sub(1);
    let (unten, oben) = if unten.len() + oben.len() <= usize::try_from(rest).unwrap_or(usize::MAX) {
        (unten, oben)
    } else {
        let laenge = |v: &[f64]| u32::try_from(v.len()).map_or(f64::MAX, f64::from);
        let (n_unten, n_oben) = aufteilung(rest, laenge(&unten), laenge(&oben));
        let zahl = |n: u32| usize::try_from(n).unwrap_or(usize::MAX);
        (
            ausgeduennt(unten, zahl(n_unten)),
            ausgeduennt(oben, zahl(n_oben)),
        )
    };
    let unten_seite = rechner.diskrete_seite(ort, &unten, weite.beschnitten_unten);
    let oben_seite = rechner.diskrete_seite(ort, &oben, weite.beschnitten_oben);
    let uebergaenge = uebergaenge(rechner, ort, &unten_seite, &oben_seite, antwort, true);
    zusammen(
        rechner.ueber,
        ort,
        &unten_seite,
        &oben_seite,
        Vec::new(),
        uebergaenge,
    )
}

impl Rechner<'_, '_> {
    /// Löst eine Seite über diskrete Werte (vom Ort nach außen), Start jeweils aus dem
    /// Nachbarn, ohne Vorhersageprüfung; weitere Anläufe sind erlaubt. Ein Fallwechsel
    /// zwischen zwei Punkten steht in der Mitte zwischen ihnen.
    fn diskrete_seite(&self, ort: &Stand, werte: &[f64], beschnitten: bool) -> Seite {
        let mut staende: Vec<Stand> = Vec::with_capacity(werte.len());
        let mut wechsel = Vec::new();
        for &x in werte {
            let von = staende.last().unwrap_or(ort);
            let stelle = match self.achse {
                Achse::Faktoren { x0 } => x / x0,
                Achse::Werte { .. } => x,
            };
            let mut belegung = von.belegung.clone();
            belegung.setze(self.ueber, x);
            let geloest = Ort::neu(self.frage, &belegung)
                .and_then(Ort::loese)
                .and_then(|l| self.stand(stelle, x, &l));
            let neu = match geloest {
                Ok(neu) => neu,
                Err(fehler) => {
                    let mut am_rand = self.am_rand(&von.belegung);
                    for r in self.vom_fehler(&fehler) {
                        if !am_rand.contains(&r) {
                            am_rand.push(r);
                        }
                    }
                    let ende = Ende::NichtLoesbar {
                        stelle: self.achse.als_stelle(stelle),
                        erreicht: von.punkt.stelle,
                        fehler,
                        am_rand,
                    };
                    return Seite {
                        staende,
                        ende,
                        wechsel,
                    };
                }
            };
            let mitte = self
                .achse
                .als_stelle(self.achse.stelle(0.5 * (von.t + neu.t)));
            let aufwaerts = neu.t > von.t;
            for n in &neu.punkt.faelle {
                if let Some(alt) = von.punkt.fall(n.block)
                    && alt != n.fall
                {
                    let (vorher, nachher) = if aufwaerts {
                        (alt, n.fall)
                    } else {
                        (n.fall, alt)
                    };
                    wechsel.push(Fallwechsel {
                        stelle: mitte,
                        block: n.block,
                        von: vorher,
                        nach: nachher,
                        // Gesetzt, wenn die Punkte des Verlaufs stehen.
                        unten: 0,
                        oben: 0,
                    });
                }
            }
            staende.push(neu);
        }
        Seite {
            staende,
            ende: if beschnitten {
                Ende::BereichVonX
            } else {
                Ende::Vollstaendig
            },
            wechsel,
        }
    }
}

/// Ein Punkt eines Verlaufs über eine Auswahl, gelöst: Werte der gesuchten Größen,
/// Nachweise und Fälle.
#[derive(Debug, Clone, PartialEq)]
pub struct Wahlstand {
    werte: Vec<(GroesseId, f64)>,
    nachweise: Vec<Nachweiswert>,
    faelle: Vec<Fallwahl>,
}

impl Wahlstand {
    /// Werte der gesuchten Größen, in der Reihenfolge der Frage.
    #[must_use]
    pub fn werte(&self) -> &[(GroesseId, f64)] {
        &self.werte
    }

    /// Wert einer bestimmten gesuchten Größe.
    #[must_use]
    pub fn wert(&self, gesucht: GroesseId) -> Option<f64> {
        self.werte
            .iter()
            .find(|(g, _)| *g == gesucht)
            .map(|&(_, w)| w)
    }

    /// Bewertung jedes Nachweises, in der Reihenfolge der Frage.
    #[must_use]
    pub fn nachweise(&self) -> &[Nachweiswert] {
        &self.nachweise
    }

    /// Aktiver Fall jedes Fallblocks der Frage.
    #[must_use]
    pub fn faelle(&self) -> &[Fallwahl] {
        &self.faelle
    }
}

/// Ein Punkt eines Verlaufs über eine Auswahl: eine Zeile und was die Frage mit ihr ergibt.
#[derive(Debug, Clone, PartialEq)]
pub struct Wahlpunkt {
    zeile: usize,
    ergebnis: Result<Wahlstand, RechenFehler>,
}

impl Wahlpunkt {
    /// Nummer der Zeile in der Auswahl.
    #[must_use]
    pub fn zeile(&self) -> usize {
        self.zeile
    }

    /// Die gelöste Frage mit dieser Zeile.
    ///
    /// # Errors
    /// Der Grund, wenn die Frage mit dieser Zeile nicht lösbar ist.
    pub fn ergebnis(&self) -> Result<&Wahlstand, &RechenFehler> {
        self.ergebnis.as_ref()
    }
}

/// Verlauf einer geprüften Frage über eine Auswahl: ein Punkt je Zeile in
/// Katalogreihenfolge.
#[derive(Debug, Clone, PartialEq)]
pub struct Wahlverlauf {
    auswahl: AuswahlId,
    ort: usize,
    punkte: Vec<Wahlpunkt>,
}

impl Wahlverlauf {
    /// Die Auswahl des Verlaufs.
    #[must_use]
    pub fn auswahl(&self) -> AuswahlId {
        self.auswahl
    }

    /// Ein Punkt je Zeile der Auswahl, in Katalogreihenfolge.
    #[must_use]
    pub fn punkte(&self) -> &[Wahlpunkt] {
        &self.punkte
    }

    /// Index des Orts in [`Wahlverlauf::punkte`]: die gewählte Zeile.
    #[must_use]
    pub fn ort_index(&self) -> usize {
        self.ort
    }
}

/// Bildet den Verlauf einer geprüften Frage über eine Auswahl: je Zeile die Frage, gelöst
/// von der Lösung am Ort aus. Die Belegung ist der Ort, wie für [`Ort::neu`]. Aufwand: eine
/// Lösung je Zeile.
///
/// # Errors
/// [`VerlaufFehler::KeinEinfluss`], wenn die Auswahl im Ausschnitt nicht vorkommt;
/// [`VerlaufFehler::Ort`], wenn der Ort nicht lösbar ist (auch, wenn die Belegung die
/// Auswahl nicht wählt).
pub fn wahlverlauf(
    frage: &GepruefteFrage<'_>,
    belegung: &Belegung,
    auswahl: AuswahlId,
) -> Result<Wahlverlauf, VerlaufFehler> {
    wahlverlauf_mit(frage, belegung, auswahl, &mut |_, _| true)
}

/// Wie [`wahlverlauf`], vor jeder Zeile mit `weiter(fertig, alle)`: Fortschritt für lange
/// Kataloge; `false` bricht ab.
///
/// # Errors
/// Wie [`wahlverlauf`]; [`VerlaufFehler::Abgebrochen`], wenn `weiter` `false` gab.
pub fn wahlverlauf_mit(
    frage: &GepruefteFrage<'_>,
    belegung: &Belegung,
    auswahl: AuswahlId,
    weiter: &mut dyn FnMut(usize, usize) -> bool,
) -> Result<Wahlverlauf, VerlaufFehler> {
    let modell = frage.modell();
    let a = modell.auswahl(auswahl).ok_or(VerlaufFehler::intern())?;
    if !frage.auswahlen_im_ausschnitt().contains(&auswahl) {
        return Err(VerlaufFehler::KeinEinfluss {
            name: a.name().to_owned(),
        });
    }
    // Wählt die Belegung anders als die Frage fest, gilt die Frage für ihre Wahlen.
    let frage = &*frage
        .fuer_wahlen(belegung.wahlen())
        .map_err(|(a, z, grund)| {
            VerlaufFehler::Ort(crate::wahl::zeile_unbestimmt(frage, a, z, grund))
        })?;
    let loesung = Ort::neu(frage, belegung)
        .and_then(Ort::loese)
        .map_err(VerlaufFehler::Ort)?;
    let ort = loesung.ort().wahl(auswahl).ok_or(VerlaufFehler::intern())?;
    // Der Sonderfall der Variantensuche mit einer Achse: alle Zeilen, vom Ort aus.
    let achse = crate::varianten::DiskreteAchse::tabelle(modell, auswahl, None)
        .map_err(|_| VerlaufFehler::intern())?;
    let mut suche = crate::varianten::Variantensuche::neu(
        frage,
        &loesung.belegung(),
        vec![achse],
        crate::varianten::Variantenauftrag::Bereich,
    )
    .map_err(|_| VerlaufFehler::intern())?;
    let alle = suche.kombinationen();
    while !suche.ist_fertig() {
        if !weiter(suche.fertig(), alle) {
            return Err(VerlaufFehler::Abgebrochen);
        }
        suche.schritt();
    }
    let liste = suche.ergebnis();
    let punkte = liste
        .varianten()
        .iter()
        .map(|v| {
            let Some(&crate::varianten::Achswert::Zeile(zeile)) = v.wahl().first() else {
                return Err(VerlaufFehler::intern());
            };
            let ergebnis = match v.ergebnis() {
                Ok(stand) => Ok(Wahlstand {
                    werte: stand.werte().to_vec(),
                    nachweise: stand.nachweise().iter().map(|n| n.wert).collect(),
                    faelle: stand.faelle().to_vec(),
                }),
                Err(crate::varianten::Variantengrund::Struktur(grund)) => Err(
                    crate::wahl::zeile_unbestimmt(frage, auswahl, zeile, grund.clone()),
                ),
                Err(crate::varianten::Variantengrund::Rechnen(f)) => Err(f.clone()),
                Err(
                    crate::varianten::Variantengrund::Suche(_)
                    | crate::varianten::Variantengrund::Ueberbestimmt { .. },
                ) => Err(RechenFehler::intern()),
            };
            Ok(Wahlpunkt { zeile, ergebnis })
        })
        .collect::<Result<Vec<_>, VerlaufFehler>>()?;
    weiter(alle, alle);
    Ok(Wahlverlauf {
        auswahl,
        ort,
        punkte,
    })
}
