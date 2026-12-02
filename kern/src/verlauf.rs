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

use std::error::Error;
use std::fmt;

use crate::antwort::{AbstandErsterOrdnung, Antwort};
use crate::id::GroesseId;
use crate::modell::Rand;
use crate::rechnen::{Belegung, Loesung, Ort, RechenFehler};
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
/// Die Kurzform trägt, solange sie höchstens um diesen Anteil vom Verlauf abweicht,
/// gemessen am Verlauf: `|kurz / verlauf - 1| <= ABWEICHUNG_KURZFORM`.
pub const ABWEICHUNG_KURZFORM: f64 = 0.05;
/// Bisektion endet, wenn die Klammer in `ln f` schmaler ist.
const BISEKTION_BREITE: f64 = 1e-7;
/// Höchstzahl der Bisektionsschritte je Grenze.
const BISEKTION_SCHRITTE: usize = 60;
/// Ein Schritt passt zum Ast, wenn jedes Ziel der Frage in `ln z` höchstens so weit von der
/// Vorhersage aus Wert und Exponent an beiden Enden abweicht (Trapezregel).
pub const ABWEICHUNG_VORHERSAGE: f64 = 0.05;
/// Kleinste Schrittweite in `ln f` beim Halbieren eines Schritts, der nicht zum Ast passt.
pub const KLEINSTER_SCHRITT: f64 = 1e-4;
/// Höchstzahl der Lösungen für einen Schritt zum nächsten Punkt, Zwischenpunkte
/// eingeschlossen. Begrenzt den Aufwand einer stark gekrümmten Kurve.
const HOECHSTE_ZWISCHENSCHRITTE: usize = 200;
/// Abstand in `ln` (also relativ), bis zu dem eine Größe am Ende einer Seite als am Rand
/// ihres Bereichs gilt. Die kleinsten Schritte ([`KLEINSTER_SCHRITT`] in `ln f`) kommen
/// nahe an den Rand, treffen ihn aber nicht genau.
pub const NAEHE_RAND: f64 = 1e-2;

/// Was der Verlauf zeigen soll: über welcher bekannten Größe, in welchem Faktorbereich um
/// den Ort, mit wie vielen Punkten.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Verlaufsfrage {
    ueber: GroesseId,
    unten: f64,
    oben: f64,
    punkte: u32,
}

impl Verlaufsfrage {
    /// Verlauf über `ueber` mit den Vorgaben: Faktoren 0.1 bis 10, 41 Punkte.
    #[must_use]
    pub fn neu(ueber: GroesseId) -> Self {
        Self {
            ueber,
            unten: FAKTOR_UNTEN_VORGABE,
            oben: FAKTOR_OBEN_VORGABE,
            punkte: PUNKTE_VORGABE,
        }
    }

    /// Dieselbe Frage mit diesen Faktoren um den Ort (`unten <= 1 <= oben`).
    #[must_use]
    pub fn mit_faktoren(mut self, unten: f64, oben: f64) -> Self {
        self.unten = unten;
        self.oben = oben;
        self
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
    exponent: f64,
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

    /// Ihr örtlicher Exponent über der Größe des Verlaufs an diesem Punkt.
    #[must_use]
    pub fn exponent(&self) -> f64 {
        self.exponent
    }
}

/// Ein gelöster Punkt des Verlaufs.
#[derive(Debug, Clone, PartialEq)]
pub struct Verlaufspunkt {
    faktor: f64,
    x: f64,
    werte: Vec<Punktwert>,
    auslastungen: Vec<Option<f64>>,
}

impl Verlaufspunkt {
    /// Faktor gegenüber dem Ort.
    #[must_use]
    pub fn faktor(&self) -> f64 {
        self.faktor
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

    /// Auslastung jedes Nachweises, in der Reihenfolge der Frage; `None`, wo eine Seite
    /// nicht auswertbar oder nicht positiv ist.
    #[must_use]
    pub fn auslastungen(&self) -> &[Option<f64>] {
        &self.auslastungen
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
        /// Faktor des Punkts, der nicht lösbar war.
        faktor: f64,
        /// Faktor des letzten gelösten Punkts dieser Seite (1 für den Ort). Ein
        /// Zwischenpunkt der Schrittsuche jenseits des letzten Rasterpunkts steht als
        /// letzter Punkt im Verlauf.
        erreicht: f64,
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
        /// Faktor des Punkts, den der Ast nicht mehr erreicht.
        faktor: f64,
        /// Faktor des letzten Punkts auf dem Ast (1 für den Ort). Ein Zwischenpunkt der
        /// Schrittsuche jenseits des letzten Rasterpunkts steht als letzter Punkt im
        /// Verlauf, damit die Kurve bis an das Ende des Astes reicht.
        erreicht: f64,
        /// Unbekannte am Rand ihres Bereichs, siehe [`AmRand`]. Leer heißt: Kein Bereich
        /// ist beteiligt, der Ast endet von selbst (etwa an einer Falte).
        am_rand: Vec<AmRand>,
    },
}

/// Eine unbekannte Größe am Rand ihres Bereichs, wo eine Seite endet: Am letzten
/// erreichten Punkt liegt sie höchstens [`NAEHE_RAND`] (in `ln`) neben dem Rand, oder der
/// gescheiterte Schritt hat sie an den Rand gedrückt.
///
/// Eine leere Liste kann auch heißen: Eine Größe läuft steil auf null zu und ist am letzten
/// erreichten Punkt noch weit von ihrem Rand entfernt (in `ln` fällt sie dort sehr steil).
/// Dahinter steht dann die Grenze „nur positive Werte“, nicht ihr Bereich.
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

/// Ein Schritt, der sein Ziel nicht erreicht: der Grund und der letzte passende
/// Zwischenpunkt, falls einer über den Start hinaus kam.
struct Abbruch {
    grund: Fehlschlag,
    zwischen: Option<Stand>,
}

impl From<RechenFehler> for Fehlschlag {
    fn from(fehler: RechenFehler) -> Self {
        Self::Rechnen(fehler)
    }
}

/// Eine Grenze der Tragweite der Kurzform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tragweitengrenze {
    /// Bei diesem Faktor erreicht die Abweichung [`ABWEICHUNG_KURZFORM`].
    Bei(f64),
    /// Bis zum Rand des Verlaufs bleibt die Abweichung darunter.
    BisRandDesVerlaufs,
}

/// Wie weit die Kurzform `z0 * (x/x0)^exponent` einer gesuchten Größe trägt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tragweite {
    gesucht: GroesseId,
    exponent: f64,
    unten: Tragweitengrenze,
    oben: Tragweitengrenze,
}

impl Tragweite {
    /// Die gesuchte Größe.
    #[must_use]
    pub fn gesucht(&self) -> GroesseId {
        self.gesucht
    }

    /// Exponent am Ort, der die Kurzform bildet.
    #[must_use]
    pub fn exponent(&self) -> f64 {
        self.exponent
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

/// Wo die Auslastung eines Nachweises auf einer Seite zum ersten Mal 1 kreuzt, vom Ort aus
/// nach außen gesehen. Spätere Kreuzungen (bei nicht monotoner Auslastung) werden nicht
/// genannt; die Punkte des Verlaufs zeigen sie.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kreuzung {
    /// Erste Kreuzung vom Ort aus bei diesem Faktor.
    Bei(f64),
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
    /// nennt; `None`, wenn der Nachweis am Ort keine Reichweite hat.
    #[must_use]
    pub fn erste_ordnung(&self) -> Option<AbstandErsterOrdnung> {
        self.erste_ordnung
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
}

impl Verlauf {
    /// Die bekannte Größe des Verlaufs.
    #[must_use]
    pub fn ueber(&self) -> GroesseId {
        self.ueber
    }

    /// Gelöste Punkte, aufsteigend im Faktor.
    #[must_use]
    pub fn punkte(&self) -> &[Verlaufspunkt] {
        &self.punkte
    }

    /// Der Punkt am Ort (Faktor 1).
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
    /// Die Punktzahl ist 0 oder größer als [`PUNKTE_HOECHSTENS`].
    Punktzahl {
        /// Die verlangte Zahl.
        punkte: u32,
    },
    /// Eine Größe der Frage hat ein Vorzeichen; Verläufe mit solchen Größen folgen.
    VorzeichenNochNicht {
        /// Name der Größe.
        name: String,
    },
    /// Der Ort selbst ist nicht lösbar.
    Ort(RechenFehler),
    /// Eine innere Annahme ist verletzt (Fehler im Kern, nicht im Modell).
    Intern,
}

impl fmt::Display for VerlaufFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NichtBekannt { name } => write!(
                f,
                "Größe \"{name}\" ist in der Frage nicht bekannt, ein Verlauf braucht eine bekannte Größe"
            ),
            Self::KeinEinfluss { name } => write!(
                f,
                "Größe \"{name}\" wirkt in dieser Frage nicht, ihr Verlauf wäre waagerecht"
            ),
            Self::FaktorenUngueltig { unten, oben } => write!(
                f,
                "Faktoren {unten} bis {oben} ungültig: beide positiv, unten höchstens 1, oben mindestens 1"
            ),
            Self::Punktzahl { punkte } => {
                write!(f, "{punkte} Punkte: erlaubt sind 1 bis {PUNKTE_HOECHSTENS}")
            }
            Self::VorzeichenNochNicht { name } => write!(
                f,
                "Größe \"{name}\" hat ein Vorzeichen; Verläufe mit solchen Größen unterstützt der Kern noch nicht"
            ),
            Self::Ort(fehler) => write!(f, "am Ort nicht lösbar: {fehler}"),
            Self::Intern => write!(f, "innerer Fehler des Verlaufs"),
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
            | Self::Punktzahl { .. }
            | Self::VorzeichenNochNicht { .. }
            | Self::Intern => None,
        }
    }
}

/// Ein gelöster Punkt mit seiner Belegung als Start für Nachbarn.
#[derive(Clone)]
struct Stand {
    punkt: Verlaufspunkt,
    belegung: Belegung,
    /// Je Ziel der Frage `ln z` und der Exponent über x, für die Prüfung des nächsten
    /// Schritts.
    ziele: Vec<(f64, f64)>,
}

impl Stand {
    /// `true`, wenn `neu` zum Ast dieses Stands passt: Jedes Ziel liegt in `ln z` höchstens
    /// [`ABWEICHUNG_VORHERSAGE`] neben der Vorhersage mit dem mittleren Exponenten beider
    /// Enden. Auf einem stetigen Ast wird die Abweichung beim Halbieren kleiner (dritte
    /// Ordnung in der Schrittweite), ein Sprung auf einen anderen Ast bleibt.
    fn passt(&self, neu: &Self) -> bool {
        let schritt = neu.punkt.faktor.ln() - self.punkt.faktor.ln();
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

/// Eine Seite des Verlaufs: gelöste Punkte vom Ort aus nach außen, ohne den Ort.
struct Seite {
    staende: Vec<Stand>,
    ende: Ende,
}

/// Rechnet Punkte der Frage bei verschiedenen Werten von x.
struct Rechner<'f, 'm> {
    frage: &'f GepruefteFrage<'m>,
    ueber: GroesseId,
    x0: f64,
}

impl Rechner<'_, '_> {
    /// Löst einen Punkt vom Start des Nachbarn aus. Er gilt nur als gelöst, wenn jeder
    /// Teil von diesem Start aus konvergiert, ohne weiteren Anlauf; sonst läge die Lösung
    /// womöglich auf einem anderen Ast.
    fn loese(&self, faktor: f64, start: &Belegung) -> Result<Stand, Fehlschlag> {
        let mut belegung = start.clone();
        let x = self.x0 * faktor;
        belegung.setze(self.ueber, x);
        let loesung = Ort::neu(self.frage, &belegung)?.loese()?;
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
                let z = loesung.wert(g).ok_or(RechenFehler::Intern)?;
                let e = loesung
                    .exponent(g, self.ueber)
                    .ok_or(RechenFehler::Intern)?;
                Ok((z.ln(), e))
            })
            .collect::<Result<_, RechenFehler>>()?;
        Ok(Stand {
            punkt: self.punkt(faktor, x, loesung)?,
            belegung: loesung.belegung(),
            ziele,
        })
    }

    /// Geht von `von` zum Faktor `ziel` auf demselben Ast. Passt ein Schritt nicht zum Ast
    /// (siehe [`Stand::passt`]), braucht er einen Anlauf oder scheitert er, wird er
    /// halbiert und vom letzten passenden Zwischenpunkt aus weitergegangen, bis
    /// [`KLEINSTER_SCHRITT`] unterschritten ist. Zwischenpunkte dienen nur der Prüfung.
    fn schreite(&self, von: &Stand, ziel: f64) -> Result<Stand, Box<Abbruch>> {
        let ln_ziel = ziel.ln();
        let mut aktuell = von.clone();
        let mut schritt = ln_ziel - von.punkt.faktor.ln();
        let mut letzter = Fehlschlag::Ast(Belegung::neu());
        for _ in 0..HOECHSTE_ZWISCHENSCHRITTE {
            let ln_aktuell = aktuell.punkt.faktor.ln();
            let rest = ln_ziel - ln_aktuell;
            let am_ziel = schritt.abs() >= rest.abs();
            let faktor = if am_ziel {
                ziel
            } else {
                (ln_aktuell + schritt).exp()
            };
            match self.loese(faktor, &aktuell.belegung) {
                Ok(neu) if aktuell.passt(&neu) => {
                    if am_ziel {
                        return Ok(neu);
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
        let weiter = (aktuell.punkt.faktor.ln() - von.punkt.faktor.ln()).abs() > 0.0;
        Err(Box::new(Abbruch {
            grund: letzter,
            zwischen: weiter.then_some(aktuell),
        }))
    }

    fn punkt(
        &self,
        faktor: f64,
        x: f64,
        loesung: &Loesung<'_, '_>,
    ) -> Result<Verlaufspunkt, RechenFehler> {
        let frage = self.frage;
        let werte = frage
            .gesucht()
            .iter()
            .map(|&g| {
                Ok(Punktwert {
                    gesucht: g,
                    wert: loesung.wert(g).ok_or(RechenFehler::Intern)?,
                    exponent: loesung
                        .exponent(g, self.ueber)
                        .ok_or(RechenFehler::Intern)?,
                })
            })
            .collect::<Result<_, RechenFehler>>()?;
        let auslastungen = frage
            .nachweise()
            .iter()
            .map(|&b| auslastung(frage, b, loesung))
            .collect();
        Ok(Verlaufspunkt {
            faktor,
            x,
            werte,
            auslastungen,
        })
    }

    /// Löst eine Seite Punkt für Punkt, Start jeweils aus dem Nachbarn.
    fn seite(&self, ort: &Stand, faktoren: &[f64], beschnitten: bool) -> Seite {
        let mut staende: Vec<Stand> = Vec::with_capacity(faktoren.len());
        for &faktor in faktoren {
            let von = staende.last().unwrap_or(ort);
            match self.schreite(von, faktor) {
                Ok(stand) => staende.push(stand),
                Err(abbruch) => {
                    let Abbruch {
                        grund: fehlschlag,
                        zwischen,
                    } = *abbruch;
                    staende.extend(zwischen);
                    let letzter = staende.last().unwrap_or(ort);
                    let erreicht = letzter.punkt.faktor;
                    let mut am_rand = self.am_rand(&letzter.belegung);
                    let mut dazu = |neu: Vec<AmRand>| {
                        for r in neu {
                            if !am_rand.contains(&r) {
                                am_rand.push(r);
                            }
                        }
                    };
                    let ende = match fehlschlag {
                        Fehlschlag::Anlauf(verworfen) | Fehlschlag::Ast(verworfen) => {
                            dazu(self.am_rand(&verworfen));
                            Ende::AstEndet {
                                faktor,
                                erreicht,
                                am_rand,
                            }
                        }
                        Fehlschlag::Rechnen(fehler) => {
                            dazu(self.vom_fehler(&fehler));
                            Ende::NichtLoesbar {
                                faktor,
                                erreicht,
                                fehler,
                                am_rand,
                            }
                        }
                    };
                    return Seite { staende, ende };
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
        }
    }

    /// Unbekannte der Frage, die in `belegung` höchstens [`NAEHE_RAND`] neben einem Rand
    /// ihres Bereichs liegen.
    fn am_rand(&self, belegung: &Belegung) -> Vec<AmRand> {
        let modell = self.frage.modell();
        self.frage
            .unbekannte()
            .filter_map(|groesse| {
                let bereich = modell.groesse(groesse)?.bereich()?;
                let ln_wert = belegung.wert(groesse)?.ln();
                let rand = if (ln_wert - bereich.untere().ln()).abs() <= NAEHE_RAND {
                    Rand::Unten
                } else if (bereich.obere().ln() - ln_wert).abs() <= NAEHE_RAND {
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
        let modell = self.frage.modell();
        am_rand
            .iter()
            .filter_map(|(name, rand)| {
                Some(AmRand {
                    groesse: modell.groesse_id(name)?,
                    rand: *rand,
                })
            })
            .collect()
    }

    /// Bisektion in `ln f` zwischen einem Stand, an dem `innen` gilt, und einem Faktor
    /// außen, an dem es nicht gilt. Liefert den Faktor der Grenze. Jeder Zwischenpunkt geht
    /// über [`Rechner::schreite`] vom inneren Stand aus; einer, der nicht auf demselben Ast
    /// erreichbar ist, zählt als außen.
    fn bisektion(&self, innen: &Stand, aussen: f64, gilt: &dyn Fn(&Verlaufspunkt) -> bool) -> f64 {
        let mut a = innen.punkt.faktor.ln();
        let mut b = aussen.ln();
        let mut start = innen.clone();
        for _ in 0..BISEKTION_SCHRITTE {
            if (b - a).abs() < BISEKTION_BREITE {
                break;
            }
            let mitte = 0.5 * (a + b);
            match self.schreite(&start, mitte.exp()) {
                Ok(stand) if gilt(&stand.punkt) => {
                    a = mitte;
                    start = stand;
                }
                Ok(_) | Err(_) => b = mitte,
            }
        }
        (0.5 * (a + b)).exp()
    }
}

/// Auslastung `links / rechts` eines Nachweises in einer Lösung.
fn auslastung(
    frage: &GepruefteFrage<'_>,
    block: Blockkennung,
    loesung: &Loesung<'_, '_>,
) -> Option<f64> {
    let Some(Seiten::Ungleichung(links, rechts)) = frage.seiten(block) else {
        return None;
    };
    let wert = |g: GroesseId| loesung.wert(g);
    let (l, r) = (links.wert(&wert)?, rechts.wert(&wert)?);
    (l.is_finite() && r.is_finite() && l > 0.0 && r > 0.0).then_some(l / r)
}

/// Faktoren einer Seite: `anzahl` gleich verteilte Schritte in `ln f` bis `ln_rand`.
fn faktoren(ln_rand: f64, anzahl: u32) -> Vec<f64> {
    (1..=anzahl)
        .map(|j| (ln_rand * f64::from(j) / f64::from(anzahl)).exp())
        .collect()
}

/// Teilt die Punkte außer dem Ort nach der Länge der Seiten in `ln f` auf.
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

/// Bildet den Verlauf einer geprüften Frage über einer bekannten Größe.
///
/// Die Belegung ist der Ort, wie für [`Ort::neu`]. Die Faktoren werden auf den Bereich
/// der Größe beschnitten, falls sie einen hat.
///
/// # Errors
/// [`VerlaufFehler`], wenn die Größe nicht bekannt ist oder nicht wirkt, die Faktoren oder
/// die Punktzahl ungültig sind oder der Ort selbst nicht lösbar ist.
pub fn verlauf(
    frage: &GepruefteFrage<'_>,
    belegung: &Belegung,
    auftrag: &Verlaufsfrage,
) -> Result<Verlauf, VerlaufFehler> {
    let modell = frage.modell();
    let ueber = auftrag.ueber;
    let name = || {
        modell
            .name(ueber)
            .map_or_else(|| format!("{ueber:?}"), ToOwned::to_owned)
    };
    if !frage.bekannt().contains(&ueber) {
        return Err(VerlaufFehler::NichtBekannt { name: name() });
    }
    if !frage.bekannt_im_ausschnitt().contains(&ueber) {
        return Err(VerlaufFehler::KeinEinfluss { name: name() });
    }
    if let Some(g) = frage
        .groessen_im_ausschnitt()
        .chain(frage.nachweise().iter().flat_map(|&b| frage.ports(b)))
        .find(|&g| {
            modell.groesse(g).map(crate::modell::Groesse::wertart)
                == Some(crate::modell::Wertart::MitVorzeichen)
        })
    {
        return Err(VerlaufFehler::VorzeichenNochNicht {
            name: modell.name_oder_kennung(g),
        });
    }
    let (unten, oben) = (auftrag.unten, auftrag.oben);
    if !(unten.is_finite() && oben.is_finite() && unten > 0.0 && unten <= 1.0 && oben >= 1.0) {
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
    let x0 = loesung.wert(ueber).ok_or(VerlaufFehler::Intern)?;
    let rechner = Rechner { frage, ueber, x0 };
    let ort = rechner
        .stand(1.0, x0, &loesung)
        .map_err(VerlaufFehler::Ort)?;

    // Beschnitt auf den Bereich der Größe.
    let bereich = modell
        .groesse(ueber)
        .and_then(crate::modell::Groesse::bereich);
    let mut ln_unten = unten.ln();
    let mut ln_oben = oben.ln();
    let mut beschnitten_unten = false;
    let mut beschnitten_oben = false;
    if let Some(b) = bereich {
        let grenze_unten = (b.untere() / x0).ln();
        let grenze_oben = (b.obere() / x0).ln();
        if grenze_unten > ln_unten {
            ln_unten = grenze_unten.min(0.0);
            beschnitten_unten = true;
        }
        if grenze_oben < ln_oben {
            ln_oben = grenze_oben.max(0.0);
            beschnitten_oben = true;
        }
    }
    let (anzahl_unten, anzahl_oben) = aufteilung(auftrag.punkte - 1, -ln_unten, ln_oben);
    let unten_seite = rechner.seite(&ort, &faktoren(ln_unten, anzahl_unten), beschnitten_unten);
    let oben_seite = rechner.seite(&ort, &faktoren(ln_oben, anzahl_oben), beschnitten_oben);

    let tragweiten = tragweiten(&rechner, &ort, &unten_seite, &oben_seite)?;
    let antwort = Antwort::aus(&loesung).map_err(|_| VerlaufFehler::Intern)?;
    let uebergaenge = uebergaenge(&rechner, &ort, &unten_seite, &oben_seite, &antwort);

    let ort_index = unten_seite.staende.len();
    let mut punkte: Vec<Verlaufspunkt> = unten_seite
        .staende
        .into_iter()
        .rev()
        .map(|s| s.punkt)
        .collect();
    punkte.push(ort.punkt);
    punkte.extend(oben_seite.staende.into_iter().map(|s| s.punkt));
    Ok(Verlauf {
        ueber,
        ort: ort_index,
        punkte,
        unten: unten_seite.ende,
        oben: oben_seite.ende,
        tragweiten,
        uebergaenge,
    })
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
            return Some(rechner.bisektion(innen, stand.punkt.faktor, gilt));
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
    let frage = rechner.frage;
    frage
        .gesucht()
        .iter()
        .enumerate()
        .map(|(i, &g)| {
            let start = ort.punkt.werte.get(i).ok_or(VerlaufFehler::Intern)?;
            let (z0, exponent) = (start.wert, start.exponent);
            let traegt = move |p: &Verlaufspunkt| {
                p.werte.get(i).is_some_and(|w| {
                    let kurz = z0 * p.faktor.powf(exponent);
                    (kurz / w.wert - 1.0).abs() <= ABWEICHUNG_KURZFORM
                })
            };
            let grenze = |seite: &Seite| match grenze_auf(rechner, ort, seite, &traegt) {
                Some(f) => Tragweitengrenze::Bei(f),
                None => Tragweitengrenze::BisRandDesVerlaufs,
            };
            Ok(Tragweite {
                gesucht: g,
                exponent,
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
) -> Vec<Uebergang> {
    let (frage, ueber) = (rechner.frage, rechner.ueber);
    frage
        .nachweise()
        .iter()
        .enumerate()
        .map(|(i, &block)| {
            let eta0 = ort.punkt.auslastungen.get(i).copied().flatten();
            let kreuzung = |seite: &Seite| {
                let Some(eta0) = eta0 else {
                    return Kreuzung::KeinUebergangImVerlauf;
                };
                let darunter = eta0 <= 1.0;
                let gleiche_seite = move |p: &Verlaufspunkt| {
                    p.auslastungen
                        .get(i)
                        .copied()
                        .flatten()
                        .is_some_and(|eta| (eta <= 1.0) == darunter)
                };
                match grenze_auf(rechner, ort, seite, &gleiche_seite) {
                    Some(f) => Kreuzung::Bei(f),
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
