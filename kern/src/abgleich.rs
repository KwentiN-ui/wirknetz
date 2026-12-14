//! Abgleich: freie Größen so einstellen, dass das Modell eine Datenreihe trifft.
//!
//! Eine [`Abgleichsfrage`] nennt eine Datenreihe, je Spalte ihre [`Rolle`], feste bekannte
//! Größen mit Wert und freie Größen mit Startwert. Daraus entsteht genau eine [`Frage`]:
//! bekannt sind feste, freie und eingestellte Größen, gesucht die gemessenen. Sie wird
//! einmal geprüft und je Zeile der Reihe gelöst, jede Zeile vom Ergebnis ihrer vorigen
//! Auswertung aus.
//!
//! Verfahren: Levenberg-Marquardt in `ln` der freien Größen. Der Rest je Zeile und
//! gemessener Spalte ist `(ln Modell - ln Messung) / s` mit der relativen Unschärfe
//! `s = Unschärfe / Messung`. Hat keine gemessene Zelle eine Unschärfe, ist `s = 1` und die
//! Streuung wird aus den Resten geschätzt. Die Jacobi-Matrix sind die Exponenten der
//! [`crate::Loesung`], es gibt keine Differenzenquotienten. Der Schritt wird in der
//! Eigenbasis von `JᵀJ` gerechnet; Richtungen, die die Daten nicht festlegen, bekommen
//! keinen Schritt und bleiben am Start stehen. Bereiche freier Größen binden.
//!
//! Die Unschärfe eingestellter Spalten wird in diesem Stand nicht verwendet.
//!
//! Das Ergebnis [`Abgleich`] ist ein Vorschlag mit seinen Freiheiten: je freier Größe der
//! [`Halt`], die Eigenrichtungen von `JᵀJ` als [`Freiheit`]en und je Messwert der
//! [`Vergleich`] mit dem Modell. Es enthält nur Kennungen und Zahlen.

use crate::innen::Innen;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::error::Error;
use std::fmt;

use crate::id::{DatenreiheId, GroesseId};
use crate::modell::{Bereich, Datenreihe, Groesse, Modell, Rand, Wertart, Wissensform};
use crate::rechnen::{Belegung, Ort, RechenFehler};
use crate::struktur::{Frage, GepruefteFrage, Seiten, Struktur, StrukturFehler, Teil};
use crate::zusatz::Blockname;

/// Unter dieser Standardabweichung in `ln` hält eine freie Größe [`Halt::Fest`].
pub const GRENZE_FEST: f64 = 0.3;
/// Ab diesem Betrag ihres Anteils an einer unbestimmten Richtung ist eine freie Größe
/// [`Halt::Unbestimmt`].
pub const ANTEIL_UNBESTIMMT: f64 = 0.1;
/// Eine Eigenrichtung mit einem Eigenwert unter diesem Anteil am größten ist
/// [`Festlegung::Unbestimmt`].
pub const SCHWELLE_UNBESTIMMT: f64 = 1e-8;
/// Höchstzahl der angenommenen Schritte.
pub const HOECHSTE_SCHRITTE: usize = 200;
/// Höchstzahl der Auswertungen der ganzen Reihe.
pub const HOECHSTE_AUSWERTUNGEN: usize = 1000;
/// Der Abgleich endet, wenn ein angenommener Schritt die Summe der Restquadrate relativ um
/// weniger als diesen Anteil senkt.
pub const TOLERANZ_KOSTEN: f64 = 1e-12;
/// Der Abgleich endet, wenn kein Schritt eine freie Größe um mehr als diesen Betrag in `ln`
/// bewegt.
pub const TOLERANZ_SCHRITT: f64 = 1e-10;
/// Der Abgleich endet, wenn die Dämpfung diesen Anteil an der größten Diagonale von `JᵀJ`
/// übersteigt.
pub const HOECHSTE_DAEMPFUNG: f64 = 1e12;
/// Untere Grenze der Dämpfung als Anteil an der größten Diagonale von `JᵀJ`.
const UNTERSTE_DAEMPFUNG: f64 = 1e-15;
/// Eigenrichtungen mit einem Eigenwert bis zu diesem Anteil am größten sind im Schritt
/// numerisch null und bekommen keinen Schritt.
const SCHWELLE_RAUSCHEN: f64 = 1e-14;
/// Anfangsdämpfung als Anteil an der größten Diagonale von `JᵀJ`.
const ANFANG_DAEMPFUNG: f64 = 1e-3;
/// Abstand in `ln`, bis zu dem eine Größe als am Rand ihres Bereichs gilt.
const RAND_TOLERANZ: f64 = 1e-9;
/// Höchstzahl der Durchläufe des Jacobi-Verfahrens.
const JACOBI_DURCHLAEUFE: usize = 100;

/// Rolle einer Spalte der Datenreihe im Abgleich.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Rolle {
    /// Wird je Zeile als bekannte Größe gesetzt.
    Eingestellt,
    /// Wird mit dem Modell verglichen; gesuchte Größe der Frage.
    Gemessen,
}

/// Woher ein vorgegebener Wert einer Größe im Abgleich kommt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Vorgabe {
    /// Fester Wert.
    Fest,
    /// Startwert einer freien Größe.
    Frei,
}

impl fmt::Display for Vorgabe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fest => schreibe!(f, "fester Wert", "fixed value"),
            Self::Frei => schreibe!(f, "Startwert", "start value"),
        }
    }
}

/// Eingaben eines Abgleichs.
#[derive(Debug, Clone, PartialEq)]
pub struct Abgleichsfrage {
    reihe: DatenreiheId,
    rollen: Vec<(GroesseId, Rolle)>,
    fest: Vec<(GroesseId, f64)>,
    frei: Vec<(GroesseId, f64)>,
}

impl Abgleichsfrage {
    /// Abgleich aus Kennungen: Rolle je Spalte, feste Größen mit Wert, freie mit Startwert.
    /// Geprüft wird in [`gleiche_ab`].
    #[must_use]
    pub fn neu(
        reihe: DatenreiheId,
        rollen: Vec<(GroesseId, Rolle)>,
        fest: Vec<(GroesseId, f64)>,
        frei: Vec<(GroesseId, f64)>,
    ) -> Self {
        Self {
            reihe,
            rollen,
            fest,
            frei,
        }
    }

    /// Abgleich aus Namen.
    ///
    /// # Errors
    /// [`AbgleichFehler::UnbekannteDatenreihe`] oder [`AbgleichFehler::UnbekannteGroesse`].
    pub fn aus_namen(
        modell: &Modell,
        reihe: &str,
        rollen: &[(&str, Rolle)],
        fest: &[(&str, f64)],
        frei: &[(&str, f64)],
    ) -> Result<Self, AbgleichFehler> {
        let id = |name: &str| {
            modell
                .groesse_id(name)
                .ok_or_else(|| AbgleichFehler::UnbekannteGroesse {
                    name: name.to_owned(),
                })
        };
        let werte = |liste: &[(&str, f64)]| {
            liste
                .iter()
                .map(|&(n, w)| Ok((id(n)?, w)))
                .collect::<Result<Vec<_>, AbgleichFehler>>()
        };
        Ok(Self {
            reihe: modell.datenreihe_id(reihe).ok_or_else(|| {
                AbgleichFehler::UnbekannteDatenreihe {
                    name: reihe.to_owned(),
                }
            })?,
            rollen: rollen
                .iter()
                .map(|&(n, r)| Ok((id(n)?, r)))
                .collect::<Result<_, AbgleichFehler>>()?,
            fest: werte(fest)?,
            frei: werte(frei)?,
        })
    }

    /// Die Datenreihe.
    #[must_use]
    pub fn reihe(&self) -> DatenreiheId {
        self.reihe
    }

    /// Rolle je Spalte.
    #[must_use]
    pub fn rollen(&self) -> &[(GroesseId, Rolle)] {
        &self.rollen
    }

    /// Feste Größen mit Wert.
    #[must_use]
    pub fn fest(&self) -> &[(GroesseId, f64)] {
        &self.fest
    }

    /// Freie Größen mit Startwert.
    #[must_use]
    pub fn frei(&self) -> &[(GroesseId, f64)] {
        &self.frei
    }
}

/// Fehler eines Abgleichs.
#[derive(Debug, Clone, PartialEq)]
pub enum AbgleichFehler {
    /// Keine Datenreihe dieses Namens.
    UnbekannteDatenreihe {
        /// Der Name.
        name: String,
    },
    /// Die Kennung der Datenreihe gehört nicht zum Modell.
    FremdeDatenreihe,
    /// Keine Größe dieses Namens.
    UnbekannteGroesse {
        /// Der Name.
        name: String,
    },
    /// Eine Rolle ist für eine Größe angegeben, die keine Spalte der Reihe ist.
    KeineSpalte {
        /// Name der Größe.
        name: String,
    },
    /// Eine Spalte hat keine Rolle.
    OhneRolle {
        /// Name der Spalte.
        name: String,
    },
    /// Eine Größe ist mehrfach angegeben (als Rolle, fest oder frei).
    MehrfachAngegeben {
        /// Name der Größe.
        name: String,
    },
    /// Eine Spalte ist zugleich frei oder fest.
    SpalteFreiOderFest {
        /// Name der Spalte.
        name: String,
    },
    /// Keine Spalte ist gemessen.
    KeineGemesseneSpalte,
    /// Keine Größe ist frei.
    KeineFreieGroesse,
    /// Eine Größe mit Vorzeichen ist frei, eingestellt oder gemessen. Das unterstützt der
    /// Abgleich noch nicht; fest oder bekannt im Ausschnitt ist sie erlaubt.
    VorzeichenNochNicht {
        /// Name der Größe.
        name: String,
    },
    /// Ein fester Wert oder Startwert ist nicht endlich, oder er ist für eine positive Größe
    /// nicht positiv.
    UngueltigerWert {
        /// Name der Größe.
        name: String,
        /// Fester Wert oder Startwert.
        vorgabe: Vorgabe,
        /// Der Wert.
        wert: f64,
    },
    /// Keine eingestellte Spalte wirkt auf eine gemessene, die Reihe hat aber mehrere Zeilen:
    /// Das Modell gäbe für jede Zeile denselben Wert.
    KeineEingestellteWirkt {
        /// Namen der eingestellten Spalten.
        spalten: Vec<String>,
        /// Feste Größen im Ausschnitt, an denen der Weg von den Spalten zu den gemessenen
        /// endet; leer, wenn die Struktur keine solche zeigt.
        abgeschnitten_durch: Vec<String>,
    },
    /// Weniger Messwerte als freie Größen.
    ZuWenigMesswerte {
        /// Zahl der Messwerte (Zeilen mal gemessene Spalten).
        messwerte: usize,
        /// Zahl der freien Größen.
        freie: usize,
    },
    /// Nur manche gemessene Zellen haben eine Unschärfe.
    TeilweiseUnschaerfe {
        /// Zellen mit Unschärfe.
        mit: usize,
        /// Zellen ohne Unschärfe.
        ohne: usize,
    },
    /// Fallblöcke, Stufentabellen und Kennlinien im Ausschnitt unterstützt der Abgleich
    /// noch nicht.
    FallblockNochNicht {
        /// Namen der Fallblöcke und Kennlinien.
        bloecke: Vec<Blockname>,
    },
    /// Blöcke unterhalb der Wissensform Verlauf (Stärke, Waage, Abhängigkeit) im
    /// Ausschnitt unterstützt der Abgleich noch nicht.
    WissensformNochNicht {
        /// Namen dieser Blöcke.
        bloecke: Vec<Blockname>,
    },
    /// Diskrete Größen im Ausschnitt (Auswahlen, Größen mit Wertemenge) unterstützt der
    /// Abgleich noch nicht.
    DiskretNochNicht {
        /// Namen der Auswahlen und Größen, in dieser Reihenfolge.
        namen: Vec<String>,
    },
    /// Die Frage des Abgleichs ist strukturell nicht stellbar.
    Struktur(StrukturFehler),
    /// Eine Zeile lässt sich am Start nicht rechnen.
    Rechnen {
        /// Zeile der Reihe, ab 1 gezählt.
        zeile: usize,
        /// Der Fehler des Lösers.
        fehler: RechenFehler,
    },
    /// Ein Fehler im Rechenkern, der nicht vorkommen sollte.
    Intern(crate::innen::Innen),
}

impl AbgleichFehler {
    /// Ein innerer Fehler an der Stelle des Aufrufs.
    #[must_use]
    #[track_caller]
    pub fn intern() -> Self {
        Self::Intern(Innen::hier())
    }
}

impl fmt::Display for AbgleichFehler {
    #[expect(
        clippy::too_many_lines,
        reason = "eine Meldung je Fall, in zwei Sprachen"
    )]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnbekannteDatenreihe { name } => {
                schreibe!(
                    f,
                    "Datenreihe \"{name}\" ist nicht angelegt",
                    "data series \"{name}\" is not defined"
                )
            }
            Self::FremdeDatenreihe => schreibe!(
                f,
                "Datenreihe gehört nicht zu diesem Modell",
                "data series does not belong to this model"
            ),
            Self::UnbekannteGroesse { name } => schreibe!(
                f,
                "Größe \"{name}\" ist nicht angelegt",
                "quantity \"{name}\" is not defined"
            ),
            Self::KeineSpalte { name } => {
                schreibe!(
                    f,
                    "\"{name}\" ist keine Spalte der Datenreihe",
                    "\"{name}\" is not a column of the data series"
                )
            }
            Self::OhneRolle { name } => schreibe!(
                f,
                "Spalte \"{name}\" braucht eine Rolle: eingestellt oder gemessen",
                "column \"{name}\" needs a role: set or measured"
            ),
            Self::MehrfachAngegeben { name } => {
                schreibe!(
                    f,
                    "Größe \"{name}\" ist mehrfach angegeben",
                    "quantity \"{name}\" is given more than once"
                )
            }
            Self::SpalteFreiOderFest { name } => schreibe!(
                f,
                "Spalte \"{name}\" kommt aus der Datenreihe und kann nicht zugleich frei oder fest sein",
                "column \"{name}\" comes from the data series and cannot also be free or fixed"
            ),
            Self::KeineGemesseneSpalte => {
                schreibe!(f, "keine Spalte ist gemessen", "no column is measured")
            }
            Self::KeineFreieGroesse => {
                schreibe!(
                    f,
                    "keine Größe ist frei, es gibt nichts abzugleichen",
                    "no quantity is free, there is nothing to fit"
                )
            }
            Self::FallblockNochNicht { bloecke } => schreibe!(
                f,
                "Fallblöcke und Kennlinien im Ausschnitt unterstützt der Abgleich noch nicht: {}",
                "the fit does not support case blocks and curves in the excerpt yet: {}",
                bloecke
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::WissensformNochNicht { bloecke } => schreibe!(
                f,
                "Stärke, Waage und Abhängigkeit im Ausschnitt unterstützt der Abgleich noch nicht: {}",
                "the fit does not support scaling, balance and dependency in the excerpt yet: {}",
                bloecke
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::DiskretNochNicht { namen } => schreibe!(
                f,
                "Auswahlen und Größen mit Wertemenge (ganz, aus) unterstützt der Abgleich noch nicht: {}",
                "the fit does not support choices and quantities with a value set (integer, from) yet: {}",
                namen.join(", ")
            ),
            Self::VorzeichenNochNicht { name } => schreibe!(
                f,
                "Größe \"{name}\" hat ein Vorzeichen; frei, eingestellt oder gemessen unterstützt der Abgleich solche Größen noch nicht, fest vorgegeben schon",
                "quantity \"{name}\" has a sign; the fit does not support such quantities as free, set or measured yet, only as fixed"
            ),
            Self::UngueltigerWert {
                name,
                vorgabe,
                wert,
            } => schreibe!(
                f,
                "{vorgabe} von \"{name}\" ist {wert}, er muss positiv und endlich sein",
                "{vorgabe} of \"{name}\" is {wert}, it must be positive and finite"
            ),
            Self::KeineEingestellteWirkt {
                spalten,
                abgeschnitten_durch,
            } => {
                schreibe!(
                    f,
                    "eingestellte Spalten {} wirken auf keine gemessene Spalte, das Modell gibt für jede Zeile denselben Wert",
                    "set columns {} act on no measured column, the model gives the same value for every row",
                    liste(spalten)
                )?;
                if !abgeschnitten_durch.is_empty() {
                    schreibe!(
                        f,
                        "; den Weg schneidet {} ab, diese Größen nicht fest vorgeben",
                        "; {} cut off the path, do not fix these quantities",
                        liste(abgeschnitten_durch)
                    )?;
                }
                Ok(())
            }
            Self::ZuWenigMesswerte { messwerte, freie } => schreibe!(
                f,
                "{messwerte} Messwerte reichen nicht für {freie} freie Größen",
                "{messwerte} measured values are not enough for {freie} free quantities"
            ),
            Self::TeilweiseUnschaerfe { mit, ohne } => schreibe!(
                f,
                "{mit} gemessene Werte haben eine Unschärfe, {ohne} nicht; entweder alle oder keiner",
                "{mit} measured values have an uncertainty, {ohne} do not; either all or none"
            ),
            Self::Struktur(fehler) => write!(f, "{fehler}"),
            Self::Rechnen { zeile, fehler } => schreibe!(
                f,
                "Zeile {zeile} der Reihe: {fehler}",
                "row {zeile} of the series: {fehler}"
            ),
            Self::Intern(stelle) => schreibe!(
                f,
                "interner Fehler im Abgleich: eine Annahme im Programm hielt nicht (an {stelle}). Das liegt an wirknetz, nicht am Modell; bitte mit dem Modell melden",
                "internal error in the fit: an assumption in the program did not hold (at {stelle}). This is a bug in wirknetz, not in the model; please report it with the model"
            ),
        }
    }
}

/// Namen in Anführungszeichen, durch Komma getrennt.
fn liste(namen: &[String]) -> String {
    namen
        .iter()
        .map(|n| format!("\"{n}\""))
        .collect::<Vec<_>>()
        .join(", ")
}

impl Error for AbgleichFehler {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Struktur(fehler) => Some(fehler),
            Self::Rechnen { fehler, .. } => Some(fehler),
            Self::UnbekannteDatenreihe { .. }
            | Self::FremdeDatenreihe
            | Self::UnbekannteGroesse { .. }
            | Self::KeineSpalte { .. }
            | Self::OhneRolle { .. }
            | Self::MehrfachAngegeben { .. }
            | Self::SpalteFreiOderFest { .. }
            | Self::KeineGemesseneSpalte
            | Self::KeineFreieGroesse
            | Self::VorzeichenNochNicht { .. }
            | Self::FallblockNochNicht { .. }
            | Self::WissensformNochNicht { .. }
            | Self::DiskretNochNicht { .. }
            | Self::UngueltigerWert { .. }
            | Self::KeineEingestellteWirkt { .. }
            | Self::ZuWenigMesswerte { .. }
            | Self::TeilweiseUnschaerfe { .. }
            | Self::Intern(_) => None,
        }
    }
}

/// Wie fest die Daten eine freie Größe halten.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Halt {
    /// Standardabweichung in `ln` unter [`GRENZE_FEST`].
    Fest {
        /// Standardabweichung in `ln`.
        sigma_ln: f64,
    },
    /// Standardabweichung in `ln` von [`GRENZE_FEST`] oder mehr.
    Schwach {
        /// Standardabweichung in `ln`.
        sigma_ln: f64,
    },
    /// Die Größe hat Anteil (Betrag über [`ANTEIL_UNBESTIMMT`]) an einer Richtung, die die
    /// Daten nicht festlegen.
    Unbestimmt,
    /// Die Daten legen die Größe fest, aber ihre Streuung ist nicht schätzbar: Es gibt keine
    /// Unschärfen und nicht mehr Messwerte als bestimmte Richtungen. Das Modell trifft die
    /// Messung dann exakt, das sagt nichts über die Genauigkeit.
    OhneStreuung,
    /// Der Abgleich endet am Rand ihres Bereichs.
    AmRand {
        /// Welcher Rand.
        rand: Rand,
    },
}

/// Ergebnis für eine freie Größe.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FreierWert {
    groesse: GroesseId,
    start: f64,
    wert: f64,
    halt: Halt,
}

impl FreierWert {
    /// Die freie Größe.
    #[must_use]
    pub fn groesse(&self) -> GroesseId {
        self.groesse
    }

    /// Der angegebene Startwert.
    #[must_use]
    pub fn start(&self) -> f64 {
        self.start
    }

    /// Der abgeglichene Wert.
    #[must_use]
    pub fn wert(&self) -> f64 {
        self.wert
    }

    /// Wie fest die Daten den Wert halten.
    #[must_use]
    pub fn halt(&self) -> Halt {
        self.halt
    }
}

/// Ob die Daten eine Eigenrichtung festlegen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Festlegung {
    /// Die Richtung ist festgelegt.
    Bestimmt {
        /// Standardabweichung in `ln` entlang der Richtung.
        sigma_ln: f64,
    },
    /// Eigenwert unter [`SCHWELLE_UNBESTIMMT`] mal dem größten: die Daten legen diese
    /// Kombination nicht fest. Sie ist am Start geblieben.
    Unbestimmt,
    /// Die Richtung ist festgelegt, ihre Streuung aber nicht schätzbar (keine Unschärfen und
    /// nicht mehr Messwerte als bestimmte Richtungen), siehe [`Halt::OhneStreuung`].
    OhneStreuung,
}

/// Eine Eigenrichtung von `JᵀJ`: eine Kombination der freien Größen in `ln`.
#[derive(Debug, Clone, PartialEq)]
pub struct Freiheit {
    anteile: Vec<(GroesseId, f64)>,
    festlegung: Festlegung,
}

impl Freiheit {
    /// Anteile der freien Größen, ein Einheitsvektor in `ln`, in der Reihenfolge der freien
    /// Größen. Der betragsgrößte Anteil ist positiv.
    #[must_use]
    pub fn anteile(&self) -> &[(GroesseId, f64)] {
        &self.anteile
    }

    /// Ob die Daten die Richtung festlegen.
    #[must_use]
    pub fn festlegung(&self) -> Festlegung {
        self.festlegung
    }
}

/// Lage eines Modellwerts zur Unschärfe seiner Messung.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stand {
    /// `|Modell - Messung|` ist höchstens die Unschärfe.
    Innerhalb,
    /// `|Modell - Messung|` ist größer als die Unschärfe.
    Ausserhalb,
    /// Die Messung hat keine Unschärfe.
    OhneUnschaerfe,
}

/// Vergleich eines Messwerts mit dem Modell am Abgleich.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vergleich {
    zeile: usize,
    groesse: GroesseId,
    messung: f64,
    modell: f64,
    stand: Stand,
}

impl Vergleich {
    /// Stelle der Zeile in der Reihe, ab 0.
    #[must_use]
    pub fn zeile(&self) -> usize {
        self.zeile
    }

    /// Die gemessene Größe.
    #[must_use]
    pub fn groesse(&self) -> GroesseId {
        self.groesse
    }

    /// Der Messwert.
    #[must_use]
    pub fn messung(&self) -> f64 {
        self.messung
    }

    /// Der Wert des Modells.
    #[must_use]
    pub fn modell(&self) -> f64 {
        self.modell
    }

    /// Relative Abweichung `Modell / Messung - 1`.
    #[must_use]
    pub fn abweichung(&self) -> f64 {
        self.modell / self.messung - 1.0
    }

    /// Lage zur Unschärfe der Messung.
    #[must_use]
    pub fn stand(&self) -> Stand {
        self.stand
    }
}

/// Eine Größe, deren Bereich einen Schritt des Abgleichs verhindert hat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Begrenzung {
    groesse: GroesseId,
    rand: Rand,
}

impl Begrenzung {
    /// Die Größe, eine Unbekannte der Frage.
    #[must_use]
    pub fn groesse(&self) -> GroesseId {
        self.groesse
    }

    /// Der Rand, an dem der Löser stand.
    #[must_use]
    pub fn rand(&self) -> Rand {
        self.rand
    }
}

/// Ergebnis eines Abgleichs. Ein Vorschlag: die Werte mit ihrem Halt und den Freiheiten.
#[derive(Debug, Clone, PartialEq)]
pub struct Abgleich {
    freie: Vec<FreierWert>,
    freiheiten: Vec<Freiheit>,
    vergleiche: Vec<Vergleich>,
    rms_ln: f64,
    summe_normiert: f64,
    auswertungen: usize,
    gewichtet: bool,
    begrenzt_durch: Vec<Begrenzung>,
    wirkungslos: Vec<GroesseId>,
    belegung: Belegung,
}

impl Abgleich {
    /// Je freier Größe Start, Wert und Halt, in der Reihenfolge der Angabe.
    #[must_use]
    pub fn freie(&self) -> &[FreierWert] {
        &self.freie
    }

    /// Ergebnis einer freien Größe.
    #[must_use]
    pub fn frei(&self, groesse: GroesseId) -> Option<&FreierWert> {
        self.freie.iter().find(|f| f.groesse == groesse)
    }

    /// Eigenrichtungen von `JᵀJ`, nach Eigenwert absteigend (am festesten zuerst).
    #[must_use]
    pub fn freiheiten(&self) -> &[Freiheit] {
        &self.freiheiten
    }

    /// Je Zeile und gemessener Spalte der Vergleich, zeilenweise.
    #[must_use]
    pub fn vergleiche(&self) -> &[Vergleich] {
        &self.vergleiche
    }

    /// Wurzel des mittleren quadratischen Rests in `ln`, ohne Gewichte.
    #[must_use]
    pub fn rms_ln(&self) -> f64 {
        self.rms_ln
    }

    /// Summe der normierten Restquadrate. Ohne Unschärfen ist sie die Summe der
    /// Restquadrate in `ln`.
    #[must_use]
    pub fn summe_normiert(&self) -> f64 {
        self.summe_normiert
    }

    /// Zahl der Auswertungen der ganzen Reihe.
    #[must_use]
    pub fn auswertungen(&self) -> usize {
        self.auswertungen
    }

    /// `true`, wenn die Messungen Unschärfen haben; sonst ist die Streuung aus den Resten
    /// geschätzt.
    #[must_use]
    pub fn gewichtet(&self) -> bool {
        self.gewichtet
    }

    /// Größen außerhalb der freien, deren Bereich den Abgleich aufgehalten hat: Ein Schritt
    /// wurde verworfen, weil eine Zeile nicht lösbar war und der Löser dabei am Rand ihres
    /// Bereichs stand. Leer, wenn kein Bereich einer solchen Größe gebremst hat. Ist sie nicht
    /// leer, liegt das beste Ergebnis womöglich jenseits dieses Rands.
    #[must_use]
    pub fn begrenzt_durch(&self) -> &[Begrenzung] {
        &self.begrenzt_durch
    }

    /// Eingestellte Spalten, die auf keine gemessene Spalte wirken (nicht im Ausschnitt der
    /// Frage), in der Reihenfolge der Reihe. Ihre Werte gehen in den Abgleich nicht ein.
    #[must_use]
    pub fn wirkungslose_spalten(&self) -> &[GroesseId] {
        &self.wirkungslos
    }

    /// Feste und freie Größen mit ihren Werten am Abgleich. Mit Werten für die eingestellten
    /// Größen ergänzt, stellt sie eine gewöhnliche Frage.
    #[must_use]
    pub fn belegung(&self) -> &Belegung {
        &self.belegung
    }
}

/// Zahl als `f64` für Mittelwerte.
#[expect(
    clippy::cast_precision_loss,
    reason = "Zählungen von Messwerten bleiben weit unter 2^53"
)]
fn als_zahl(n: usize) -> f64 {
    n as f64
}

/// Geprüfte Eingaben: Spalten nach Rolle, die Messungen und die Frage.
struct Aufbau<'r> {
    reihe: &'r Datenreihe,
    eingestellt: Vec<(usize, GroesseId)>,
    gemessen: Vec<(usize, GroesseId)>,
    /// Je Zeile und gemessener Spalte die Messung, zeilenweise.
    messungen: Vec<Messung>,
    gewichtet: bool,
    /// Bereiche der freien Größen.
    bereiche: Vec<Option<Bereich>>,
}

impl Aufbau<'_> {
    /// Wert der freien Größe an Stelle `j` zu `theta`, im Bereich (`exp(ln x)` kann um eine
    /// Rundung über den Rand fallen).
    fn wert(&self, j: usize, theta: f64) -> f64 {
        let wert = theta.exp();
        match self.bereiche.get(j).copied().flatten() {
            Some(b) => b.begrenze(wert),
            None => wert,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Messung {
    zeile: usize,
    groesse: GroesseId,
    ln_wert: f64,
    s: f64,
    wert: f64,
    unschaerfe: Option<f64>,
}

/// Größen mit Vorzeichen sind weder frei noch Spalte; feste Werte und Startwerte sind
/// endlich, für positive Größen positiv.
fn pruefe_vorgaben(modell: &Modell, frage: &Abgleichsfrage) -> Result<(), AbgleichFehler> {
    let name = |g: GroesseId| modell.name_oder_kennung(g);
    let wertart = |g: GroesseId| {
        modell
            .groesse(g)
            .map_or(Wertart::MitVorzeichen, Groesse::wertart)
    };
    if let Some(g) = frage
        .frei
        .iter()
        .map(|(g, _)| *g)
        .chain(frage.rollen.iter().map(|(g, _)| *g))
        .find(|g| wertart(*g) == Wertart::MitVorzeichen)
    {
        return Err(AbgleichFehler::VorzeichenNochNicht { name: name(g) });
    }
    let vorgaben = frage
        .fest
        .iter()
        .map(|w| (w, Vorgabe::Fest))
        .chain(frage.frei.iter().map(|w| (w, Vorgabe::Frei)));
    for (&(g, wert), vorgabe) in vorgaben {
        let erlaubt = match wertart(g) {
            Wertart::Positiv => wert > 0.0,
            Wertart::MitVorzeichen => true,
        };
        if !(wert.is_finite() && erlaubt) {
            return Err(AbgleichFehler::UngueltigerWert {
                name: name(g),
                vorgabe,
                wert,
            });
        }
    }
    Ok(())
}

fn baue_auf<'m>(modell: &'m Modell, frage: &Abgleichsfrage) -> Result<Aufbau<'m>, AbgleichFehler> {
    let name = |g: GroesseId| modell.name_oder_kennung(g);
    let reihe = modell
        .datenreihe(frage.reihe)
        .ok_or(AbgleichFehler::FremdeDatenreihe)?;
    if let Some((g, _)) = frage
        .fest
        .iter()
        .chain(&frage.frei)
        .find(|(g, _)| reihe.spalte(*g).is_some())
    {
        return Err(AbgleichFehler::SpalteFreiOderFest { name: name(*g) });
    }
    let mut gesehen = HashSet::new();
    let alle = frage
        .rollen
        .iter()
        .map(|(g, _)| *g)
        .chain(frage.fest.iter().map(|(g, _)| *g))
        .chain(frage.frei.iter().map(|(g, _)| *g));
    for g in alle {
        if !gesehen.insert(g) {
            return Err(AbgleichFehler::MehrfachAngegeben { name: name(g) });
        }
    }
    pruefe_vorgaben(modell, frage)?;
    let rollen: HashMap<GroesseId, Rolle> = frage.rollen.iter().copied().collect();
    if let Some((g, _)) = frage
        .rollen
        .iter()
        .find(|(g, _)| reihe.spalte(*g).is_none())
    {
        return Err(AbgleichFehler::KeineSpalte { name: name(*g) });
    }
    let mut eingestellt = Vec::new();
    let mut gemessen = Vec::new();
    for (stelle, &g) in reihe.spalten().iter().enumerate() {
        match rollen.get(&g) {
            Some(Rolle::Eingestellt) => eingestellt.push((stelle, g)),
            Some(Rolle::Gemessen) => gemessen.push((stelle, g)),
            None => return Err(AbgleichFehler::OhneRolle { name: name(g) }),
        }
    }
    if gemessen.is_empty() {
        return Err(AbgleichFehler::KeineGemesseneSpalte);
    }
    if frage.frei.is_empty() {
        return Err(AbgleichFehler::KeineFreieGroesse);
    }
    let messwerte = reihe.zeilenzahl() * gemessen.len();
    if messwerte < frage.frei.len() {
        return Err(AbgleichFehler::ZuWenigMesswerte {
            messwerte,
            freie: frage.frei.len(),
        });
    }
    let mut messungen = Vec::with_capacity(messwerte);
    for (nummer, zeile) in reihe.zeilen().enumerate() {
        for &(stelle, groesse) in &gemessen {
            let zelle = zeile.get(stelle).ok_or(AbgleichFehler::intern())?;
            let unschaerfe = reihe.unschaerfe(stelle, zelle);
            messungen.push(Messung {
                zeile: nummer,
                groesse,
                ln_wert: zelle.wert().ln(),
                s: unschaerfe.map_or(1.0, |u| u / zelle.wert()),
                wert: zelle.wert(),
                unschaerfe,
            });
        }
    }
    let mit = messungen.iter().filter(|m| m.unschaerfe.is_some()).count();
    let ohne = messungen.len() - mit;
    if mit > 0 && ohne > 0 {
        return Err(AbgleichFehler::TeilweiseUnschaerfe { mit, ohne });
    }
    Ok(Aufbau {
        reihe,
        eingestellt,
        gemessen,
        messungen,
        gewichtet: mit > 0,
        bereiche: frage
            .frei
            .iter()
            .map(|(g, _)| modell.groesse(*g).and_then(Groesse::bereich))
            .collect(),
    })
}

/// Grenzen der freien Größen in `ln`; eine offene Seite ist unendlich.
fn grenzen(bereiche: &[Option<Bereich>]) -> Vec<Option<(f64, f64)>> {
    bereiche
        .iter()
        .map(|b| {
            b.map(|b| {
                (
                    b.untere_oder_unendlich().ln(),
                    b.obere_oder_unendlich().ln(),
                )
            })
        })
        .collect()
}

/// Ergebnis einer Auswertung der ganzen Reihe an einem Punkt `theta` (ln der freien Größen).
struct Auswertung {
    /// Normierte Reste, je Messung.
    reste: Vec<f64>,
    /// Jacobi-Matrix der normierten Reste, zeilenweise, je Messung `p` Einträge.
    jacobi: Vec<f64>,
    /// Modellwerte je Messung.
    modell: Vec<f64>,
    /// Summe der normierten Restquadrate.
    kosten: f64,
    /// Lösung je Zeile als Start der nächsten Auswertung.
    starts: Vec<Belegung>,
}

/// Rechnet jede Zeile der Reihe am Punkt `theta`.
struct Rechner<'a, 'm> {
    frage: &'a GepruefteFrage<'m>,
    aufbau: &'a Aufbau<'a>,
    fest: &'a [(GroesseId, f64)],
    frei: Vec<GroesseId>,
}

impl Rechner<'_, '_> {
    /// Merkt sich aus einem Fehler einer Zeile die Größen, deren Bereich den Löser
    /// begrenzt hat.
    fn sammle_begrenzung(&self, fehler: &AbgleichFehler, begrenzt: &mut Vec<Begrenzung>) {
        let AbgleichFehler::Rechnen { fehler, .. } = fehler else {
            return;
        };
        let mut fehler = fehler;
        while let RechenFehler::KeineLoesung { erster, .. } = fehler {
            fehler = erster;
        }
        let RechenFehler::KeineKonvergenz { am_rand, .. } = fehler else {
            return;
        };
        let modell = self.frage.modell();
        for (name, rand) in am_rand {
            if let Some(groesse) = modell.groesse_id(name) {
                let neu = Begrenzung {
                    groesse,
                    rand: *rand,
                };
                if !begrenzt.contains(&neu) {
                    begrenzt.push(neu);
                }
            }
        }
    }

    fn auswerten(&self, theta: &[f64], starts: &[Belegung]) -> Result<Auswertung, AbgleichFehler> {
        let p = self.frei.len();
        let zeilen = self.aufbau.reihe.zeilenzahl();
        let anzahl = self.aufbau.messungen.len();
        let mut aus = Auswertung {
            reste: Vec::with_capacity(anzahl),
            jacobi: Vec::with_capacity(anzahl * p),
            modell: Vec::with_capacity(anzahl),
            kosten: 0.0,
            starts: Vec::with_capacity(zeilen),
        };
        let mut messungen = self.aufbau.messungen.iter();
        for (nummer, zeile) in self.aufbau.reihe.zeilen().enumerate() {
            let fehler = |fehler| AbgleichFehler::Rechnen {
                zeile: nummer + 1,
                fehler,
            };
            // Start: die Lösung dieser Zeile aus der vorigen Auswertung, in der ersten die
            // der vorigen Zeile.
            let mut belegung = starts
                .get(nummer)
                .or_else(|| aus.starts.last())
                .cloned()
                .unwrap_or_default();
            for &(g, w) in self.fest {
                belegung.setze(g, w);
            }
            for (j, (&g, &t)) in self.frei.iter().zip(theta).enumerate() {
                belegung.setze(g, self.aufbau.wert(j, t));
            }
            for &(stelle, g) in &self.aufbau.eingestellt {
                let zelle = zeile.get(stelle).ok_or(AbgleichFehler::intern())?;
                belegung.setze(g, zelle.wert());
            }
            let loesung = Ort::neu(self.frage, &belegung)
                .and_then(Ort::loese)
                .map_err(fehler)?;
            for &(_, g) in &self.aufbau.gemessen {
                let messung = messungen.next().ok_or(AbgleichFehler::intern())?;
                let wert = loesung.wert(g).ok_or(AbgleichFehler::intern())?;
                let rest = (wert.ln() - messung.ln_wert) / messung.s;
                aus.kosten += rest * rest;
                aus.reste.push(rest);
                aus.modell.push(wert);
                for &f in &self.frei {
                    aus.jacobi
                        .push(loesung.exponent(g, f).unwrap_or(0.0) / messung.s);
                }
            }
            aus.starts.push(loesung.belegung());
        }
        Ok(aus)
    }
}

/// Symmetrische Matrix, zeilenweise.
#[derive(Debug, Clone)]
struct Matrix {
    n: usize,
    werte: Vec<f64>,
}

impl Matrix {
    fn null(n: usize) -> Self {
        Self {
            n,
            werte: vec![0.0; n * n],
        }
    }

    fn get(&self, i: usize, j: usize) -> f64 {
        self.werte.get(i * self.n + j).copied().unwrap_or(0.0)
    }

    fn set(&mut self, i: usize, j: usize, wert: f64) {
        if let Some(stelle) = self.werte.get_mut(i * self.n + j) {
            *stelle = wert;
        }
    }
}

/// `JᵀJ` und `Jᵀr` für die Spalten `spalten` der Jacobi-Matrix.
fn normalgleichung(aus: &Auswertung, p: usize, spalten: &[usize]) -> (Matrix, Vec<f64>) {
    let k = spalten.len();
    let mut a = Matrix::null(k);
    let mut g = vec![0.0; k];
    for (zeile, rest) in aus.jacobi.chunks_exact(p.max(1)).zip(&aus.reste) {
        let auszug: Vec<f64> = spalten
            .iter()
            .map(|&j| zeile.get(j).copied().unwrap_or(0.0))
            .collect();
        for (i, wi) in auszug.iter().enumerate() {
            if let Some(gi) = g.get_mut(i) {
                *gi += wi * rest;
            }
            for (j, wj) in auszug.iter().enumerate().skip(i) {
                let neu = a.get(i, j) + wi * wj;
                a.set(i, j, neu);
                a.set(j, i, neu);
            }
        }
    }
    (a, g)
}

/// Eigenzerlegung einer symmetrischen Matrix mit dem zyklischen Jacobi-Verfahren.
/// Gibt die Eigenwerte und die Eigenvektoren als Spalten der zweiten Matrix.
fn eigen(mut a: Matrix) -> (Vec<f64>, Matrix) {
    let n = a.n;
    let mut v = Matrix::null(n);
    for i in 0..n {
        v.set(i, i, 1.0);
    }
    for _ in 0..JACOBI_DURCHLAEUFE {
        let mut neben = 0.0;
        let mut diagonale = 0.0;
        for i in 0..n {
            diagonale += a.get(i, i) * a.get(i, i);
            for j in (i + 1)..n {
                neben += a.get(i, j) * a.get(i, j);
            }
        }
        if neben <= f64::EPSILON * f64::EPSILON * diagonale || neben == 0.0 {
            break;
        }
        for p in 0..n {
            for q in (p + 1)..n {
                drehe(&mut a, &mut v, p, q);
            }
        }
    }
    let werte = (0..n).map(|i| a.get(i, i)).collect();
    (werte, v)
}

/// Eine Jacobi-Drehung, die `a[p][q]` zu null macht.
#[expect(
    clippy::many_single_char_names,
    reason = "Bezeichnungen wie in der Literatur zum Jacobi-Verfahren"
)]
fn drehe(a: &mut Matrix, v: &mut Matrix, p: usize, q: usize) {
    let apq = a.get(p, q);
    if apq == 0.0 {
        return;
    }
    let theta = (a.get(q, q) - a.get(p, p)) / (2.0 * apq);
    let t = theta.signum() / (theta.abs() + theta.hypot(1.0));
    let c = 1.0 / t.hypot(1.0);
    let s = t * c;
    let n = a.n;
    for k in 0..n {
        let (akp, akq) = (a.get(k, p), a.get(k, q));
        a.set(k, p, c * akp - s * akq);
        a.set(k, q, s * akp + c * akq);
    }
    for k in 0..n {
        let (apk, aqk) = (a.get(p, k), a.get(q, k));
        a.set(p, k, c * apk - s * aqk);
        a.set(q, k, s * apk + c * aqk);
    }
    for k in 0..n {
        let (vkp, vkq) = (v.get(k, p), v.get(k, q));
        v.set(k, p, c * vkp - s * vkq);
        v.set(k, q, s * vkp + c * vkq);
    }
}

/// `true`, wenn `theta` am Rand liegt und der Abstieg `-g` nach außen zeigt.
fn gebunden(theta: f64, grenze: Option<(f64, f64)>, gradient: f64) -> bool {
    match grenze {
        Some((unten, oben)) => {
            (theta <= unten + RAND_TOLERANZ && gradient > 0.0)
                || (theta >= oben - RAND_TOLERANZ && gradient < 0.0)
        }
        None => false,
    }
}

/// Gedämpfter Schritt `-(A_ff + mu)^-1 h` in der Eigenbasis von `A_ff`. Richtungen mit
/// einem Eigenwert unter [`SCHWELLE_RAUSCHEN`] mal dem größten sind numerisch null (eine
/// exakt unbestimmte Kombination) und bekommen keinen Schritt.
fn gedaempft(matrix: Matrix, h: &[f64], daempfung: f64) -> Vec<f64> {
    let (werte, v) = eigen(matrix);
    let groesster = werte.iter().copied().fold(0.0, f64::max);
    let k = werte.len();
    let mut d = vec![0.0; k];
    for (i, &lambda) in werte.iter().enumerate() {
        if lambda <= SCHWELLE_RAUSCHEN * groesster {
            continue;
        }
        let projektion: f64 = (0..k)
            .map(|j| v.get(j, i) * h.get(j).copied().unwrap_or(0.0))
            .sum();
        let faktor = -projektion / (lambda + daempfung);
        for (j, dj) in d.iter_mut().enumerate() {
            *dj += faktor * v.get(j, i);
        }
    }
    d
}

/// Neuer Punkt nach einem gedämpften Schritt mit Schranken: Überschreitet eine Größe ihren
/// Bereich, wird sie auf den Rand gesetzt und der Schritt der übrigen mit diesem Wert neu
/// gerechnet (lineares Modell `A`, `g` am alten Punkt).
fn begrenzter_schritt(
    a: &Matrix,
    g: &[f64],
    theta: &[f64],
    grenzen: &[Option<(f64, f64)>],
    beweglich: &[usize],
    daempfung: f64,
) -> Vec<f64> {
    let mut neu = theta.to_vec();
    let mut frei = beweglich.to_vec();
    let mut am_rand: Vec<usize> = Vec::new();
    loop {
        let delta =
            |j: usize| neu.get(j).copied().unwrap_or(0.0) - theta.get(j).copied().unwrap_or(0.0);
        let mut teil = Matrix::null(frei.len());
        let mut h = Vec::with_capacity(frei.len());
        for (r, &i) in frei.iter().enumerate() {
            for (c, &j) in frei.iter().enumerate() {
                teil.set(r, c, a.get(i, j));
            }
            let gekoppelt: f64 = am_rand.iter().map(|&j| a.get(i, j) * delta(j)).sum();
            h.push(g.get(i).copied().unwrap_or(0.0) + gekoppelt);
        }
        let d = gedaempft(teil, &h, daempfung);
        let mut neu_am_rand = Vec::new();
        for (&j, dj) in frei.iter().zip(&d) {
            let start = theta.get(j).copied().unwrap_or(0.0);
            let ziel = start + dj;
            let (begrenzt, ueber_rand) = match grenzen.get(j).copied().flatten() {
                Some((unten, _)) if ziel < unten => (unten, true),
                Some((_, oben)) if ziel > oben => (oben, true),
                Some(_) | None => (ziel, false),
            };
            if let Some(t) = neu.get_mut(j) {
                *t = begrenzt;
            }
            if ueber_rand {
                neu_am_rand.push(j);
            }
        }
        if neu_am_rand.is_empty() {
            return neu;
        }
        frei.retain(|j| !neu_am_rand.contains(j));
        am_rand.extend(neu_am_rand);
        for &j in &frei {
            if let (Some(t), Some(s)) = (neu.get_mut(j), theta.get(j)) {
                *t = *s;
            }
        }
        if frei.is_empty() {
            return neu;
        }
    }
}

/// Zustand des Verfahrens.
struct Verlauf {
    theta: Vec<f64>,
    aktuell: Auswertung,
    auswertungen: usize,
    /// Größen, deren Bereich einen Schritt verhindert hat, ohne Doppelte.
    begrenzt: Vec<Begrenzung>,
}

/// Levenberg-Marquardt mit Bereichen als Schranken.
fn minimiere(
    rechner: &Rechner<'_, '_>,
    grenzen: &[Option<(f64, f64)>],
    mut verlauf: Verlauf,
) -> Verlauf {
    let anzahl_frei = grenzen.len();
    let alle: Vec<usize> = (0..anzahl_frei).collect();
    let mut daempfung: Option<f64> = None;
    for _ in 0..HOECHSTE_SCHRITTE {
        let (matrix, gradient) = normalgleichung(&verlauf.aktuell, anzahl_frei, &alle);
        let beweglich: Vec<usize> = (0..anzahl_frei)
            .filter(|&j| {
                !gebunden(
                    verlauf.theta.get(j).copied().unwrap_or(0.0),
                    grenzen.get(j).copied().flatten(),
                    gradient.get(j).copied().unwrap_or(0.0),
                )
            })
            .collect();
        if beweglich.is_empty() {
            break;
        }
        let groesster = (0..anzahl_frei)
            .map(|j| matrix.get(j, j))
            .fold(0.0, f64::max);
        if groesster <= 0.0 {
            break;
        }
        let mut mu = daempfung.unwrap_or(ANFANG_DAEMPFUNG * groesster);
        let mut angenommen = None;
        while mu <= HOECHSTE_DAEMPFUNG * groesster && verlauf.auswertungen < HOECHSTE_AUSWERTUNGEN {
            let neu =
                begrenzter_schritt(&matrix, &gradient, &verlauf.theta, grenzen, &beweglich, mu);
            let bewegung = neu
                .iter()
                .zip(&verlauf.theta)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0, f64::max);
            if bewegung < TOLERANZ_SCHRITT {
                break;
            }
            verlauf.auswertungen += 1;
            match rechner.auswerten(&neu, &verlauf.aktuell.starts) {
                Ok(aus) if aus.kosten < verlauf.aktuell.kosten => {
                    angenommen = Some((neu, aus));
                    mu = (mu / 3.0).max(UNTERSTE_DAEMPFUNG * groesster);
                    break;
                }
                Ok(_) => mu *= 4.0,
                Err(fehler) => {
                    rechner.sammle_begrenzung(&fehler, &mut verlauf.begrenzt);
                    mu *= 4.0;
                }
            }
        }
        daempfung = Some(mu);
        let Some((theta, aus)) = angenommen else {
            break;
        };
        let senkung =
            (verlauf.aktuell.kosten - aus.kosten) / verlauf.aktuell.kosten.max(f64::MIN_POSITIVE);
        verlauf.theta = theta;
        verlauf.aktuell = aus;
        if senkung < TOLERANZ_KOSTEN {
            break;
        }
    }
    verlauf
}

/// Gleicht die freien Größen an die Datenreihe an.
///
/// # Errors
/// Die eigenen Varianten von [`AbgleichFehler`] für unpassende Eingaben,
/// [`AbgleichFehler::Struktur`] unverändert aus der Prüfung der Frage,
/// [`AbgleichFehler::Rechnen`], wenn eine Zeile am Start nicht lösbar ist.
pub fn gleiche_ab(
    struktur: &Struktur<'_>,
    frage: &Abgleichsfrage,
) -> Result<Abgleich, AbgleichFehler> {
    let modell = struktur.modell();
    let aufbau = baue_auf(modell, frage)?;
    let bekannt = frage
        .fest
        .iter()
        .chain(&frage.frei)
        .map(|(g, _)| *g)
        .chain(aufbau.eingestellt.iter().map(|(_, g)| *g))
        .collect();
    let gesucht = aufbau.gemessen.iter().map(|(_, g)| *g).collect();
    let gepruefte = struktur
        .pruefe(&Frage::neu(bekannt, gesucht))
        .map_err(AbgleichFehler::Struktur)?;
    let fallbloecke: Vec<Blockname> = gepruefte
        .teile()
        .iter()
        .flat_map(Teil::bloecke)
        .filter(|&b| {
            matches!(
                gepruefte.seiten(b),
                Some(Seiten::Faelle(_) | Seiten::Kennlinie(_))
            )
        })
        .map(|b| gepruefte.blockname(b))
        .collect();
    if !fallbloecke.is_empty() {
        return Err(AbgleichFehler::FallblockNochNicht {
            bloecke: fallbloecke,
        });
    }
    let schwache: Vec<Blockname> = gepruefte
        .teile()
        .iter()
        .flat_map(Teil::bloecke)
        .filter(|&b| {
            gepruefte
                .wissensform(b)
                .is_some_and(|f| f < Wissensform::Verlauf)
        })
        .map(|b| gepruefte.blockname(b))
        .collect();
    if !schwache.is_empty() {
        return Err(AbgleichFehler::WissensformNochNicht { bloecke: schwache });
    }
    let modell = gepruefte.modell();
    let diskret: Vec<String> = gepruefte
        .auswahlen_im_ausschnitt()
        .into_iter()
        .map(|a| modell.auswahlname_oder_kennung(a))
        .chain(
            gepruefte
                .groessen_im_ausschnitt()
                .filter(|&g| {
                    modell
                        .groesse(g)
                        .is_some_and(|g| !g.wertemenge().ist_stetig())
                })
                .map(|g| modell.name_oder_kennung(g)),
        )
        .collect();
    if !diskret.is_empty() {
        return Err(AbgleichFehler::DiskretNochNicht { namen: diskret });
    }
    let wirkungslos = wirkungslose_spalten(struktur, frage, &aufbau, &gepruefte)?;
    let grenzen = grenzen(&aufbau.bereiche);
    let theta: Vec<f64> = frage
        .frei
        .iter()
        .zip(&grenzen)
        .map(|(&(_, start), grenze)| match grenze {
            Some((unten, oben)) => start.ln().clamp(*unten, *oben),
            None => start.ln(),
        })
        .collect();
    let rechner = Rechner {
        frage: &gepruefte,
        aufbau: &aufbau,
        fest: &frage.fest,
        frei: frage.frei.iter().map(|(g, _)| *g).collect(),
    };
    let aktuell = rechner.auswerten(&theta, &[])?;
    let verlauf = minimiere(
        &rechner,
        &grenzen,
        Verlauf {
            theta,
            aktuell,
            auswertungen: 1,
            begrenzt: Vec::new(),
        },
    );
    Ok(ergebnis(frage, &aufbau, &grenzen, &verlauf, &wirkungslos))
}

/// Eingestellte Spalten außerhalb des Ausschnitts. Wirkt keine und hat die Reihe mehrere
/// Zeilen, ist das [`AbgleichFehler::KeineEingestellteWirkt`]. Nur Struktur, nichts je Zeile.
fn wirkungslose_spalten(
    struktur: &Struktur<'_>,
    frage: &Abgleichsfrage,
    aufbau: &Aufbau<'_>,
    gepruefte: &GepruefteFrage<'_>,
) -> Result<Vec<GroesseId>, AbgleichFehler> {
    let im_ausschnitt: HashSet<GroesseId> = gepruefte.groessen_im_ausschnitt().collect();
    let wirkungslos: Vec<GroesseId> = aufbau
        .eingestellt
        .iter()
        .map(|(_, g)| *g)
        .filter(|g| !im_ausschnitt.contains(g))
        .collect();
    if wirkungslos.is_empty()
        || wirkungslos.len() < aufbau.eingestellt.len()
        || aufbau.reihe.zeilenzahl() <= 1
    {
        return Ok(wirkungslos);
    }
    let modell = struktur.modell();
    Err(AbgleichFehler::KeineEingestellteWirkt {
        spalten: wirkungslos
            .iter()
            .map(|g| modell.name_oder_kennung(*g))
            .collect(),
        abgeschnitten_durch: abschneidende(struktur, frage, &wirkungslos, &im_ausschnitt)
            .into_iter()
            .map(|g| modell.name_oder_kennung(g))
            .collect(),
    })
}

/// Feste Größen im Ausschnitt, die von den Spalten aus über Blöcke und Größen außerhalb des
/// Ausschnitts erreicht werden: Wären sie nicht fest, liefe die Wirkung der Spalten über sie
/// in den Ausschnitt. Aufsteigend nach Kennung. Läuft nur im Fehlerfall und kann dann über
/// das ganze Modell außerhalb des Ausschnitts gehen; im Erfolgsfall kostet sie nichts.
fn abschneidende(
    struktur: &Struktur<'_>,
    frage: &Abgleichsfrage,
    spalten: &[GroesseId],
    im_ausschnitt: &HashSet<GroesseId>,
) -> Vec<GroesseId> {
    let fest: HashSet<GroesseId> = frage.fest.iter().map(|(g, _)| *g).collect();
    let bekannt: HashSet<GroesseId> = frage
        .fest
        .iter()
        .chain(&frage.frei)
        .map(|(g, _)| *g)
        .chain(frage.rollen.iter().map(|(g, _)| *g))
        .collect();
    let mut besucht: HashSet<GroesseId> = spalten.iter().copied().collect();
    let mut offen: Vec<GroesseId> = spalten.to_vec();
    let mut gefunden = BTreeSet::new();
    while let Some(groesse) = offen.pop() {
        for &block in struktur.bloecke_von(groesse) {
            for &nachbar in struktur.groessen_von(block) {
                if fest.contains(&nachbar) && im_ausschnitt.contains(&nachbar) {
                    gefunden.insert(nachbar);
                } else if !bekannt.contains(&nachbar)
                    && !im_ausschnitt.contains(&nachbar)
                    && besucht.insert(nachbar)
                {
                    offen.push(nachbar);
                }
            }
        }
    }
    gefunden.into_iter().collect()
}

/// Eigenzerlegung von `JᵀJ` am Ende des Verfahrens mit der Streuung.
struct Zerlegung {
    werte: Vec<f64>,
    vektoren: Matrix,
    bestimmt: Vec<bool>,
    /// Varianz eines normierten Rests; `None`, wenn sie ohne Unschärfen nicht schätzbar ist
    /// (so viele Messwerte wie bestimmte Richtungen).
    streuung: Option<f64>,
}

impl Zerlegung {
    fn neu(aus: &Auswertung, anzahl_frei: usize, gewichtet: bool) -> Self {
        let (matrix, _) = normalgleichung(aus, anzahl_frei, &(0..anzahl_frei).collect::<Vec<_>>());
        let (werte, vektoren) = eigen(matrix);
        let groesster = werte.iter().copied().fold(0.0, f64::max);
        let bestimmt: Vec<bool> = werte
            .iter()
            .map(|&l| groesster > 0.0 && l >= SCHWELLE_UNBESTIMMT * groesster)
            .collect();
        let rang = bestimmt.iter().filter(|b| **b).count();
        let freiheitsgrade = aus.reste.len().saturating_sub(rang);
        let streuung = if gewichtet {
            Some(1.0)
        } else if freiheitsgrade == 0 {
            None
        } else {
            Some(aus.kosten / als_zahl(freiheitsgrade))
        };
        Self {
            werte,
            vektoren,
            bestimmt,
            streuung,
        }
    }

    /// Halt der freien Größe an Stelle `j`.
    fn halt(&self, j: usize, theta: f64, grenze: Option<(f64, f64)>) -> Halt {
        let am_rand = grenze.and_then(|(unten, oben)| {
            if theta <= unten + RAND_TOLERANZ {
                Some(Rand::Unten)
            } else if theta >= oben - RAND_TOLERANZ {
                Some(Rand::Oben)
            } else {
                None
            }
        });
        let unbestimmt = self
            .bestimmt
            .iter()
            .enumerate()
            .any(|(i, b)| !b && self.vektoren.get(j, i).abs() > ANTEIL_UNBESTIMMT);
        let varianz: f64 = self
            .werte
            .iter()
            .zip(&self.bestimmt)
            .enumerate()
            .filter(|(_, (_, b))| **b)
            .map(|(i, (l, _))| self.vektoren.get(j, i).powi(2) / l)
            .sum();
        let sigma_ln = self.streuung.map(|s| (s * varianz).sqrt());
        match (am_rand, unbestimmt, sigma_ln) {
            (Some(rand), _, _) => Halt::AmRand { rand },
            (None, true, _) => Halt::Unbestimmt,
            (None, false, None) => Halt::OhneStreuung,
            (None, false, Some(sigma_ln)) if sigma_ln < GRENZE_FEST => Halt::Fest { sigma_ln },
            (None, false, Some(sigma_ln)) => Halt::Schwach { sigma_ln },
        }
    }

    /// Die Eigenrichtungen, nach Eigenwert absteigend.
    fn freiheiten(&self, frei: &[(GroesseId, f64)]) -> Vec<Freiheit> {
        let mut reihenfolge: Vec<usize> = (0..self.werte.len()).collect();
        reihenfolge.sort_by(|&i, &j| {
            let wi = self.werte.get(i).copied().unwrap_or(0.0);
            let wj = self.werte.get(j).copied().unwrap_or(0.0);
            wj.total_cmp(&wi)
        });
        reihenfolge
            .into_iter()
            .map(|i| {
                let mut anteile: Vec<(GroesseId, f64)> = frei
                    .iter()
                    .enumerate()
                    .map(|(j, (g, _))| (*g, self.vektoren.get(j, i)))
                    .collect();
                let groesster_anteil = anteile
                    .iter()
                    .map(|(_, w)| *w)
                    .fold(0.0, |a: f64, w| if w.abs() > a.abs() { w } else { a });
                if groesster_anteil < 0.0 {
                    for (_, w) in &mut anteile {
                        *w = -*w;
                    }
                }
                let lambda = self.werte.get(i).copied().unwrap_or(0.0);
                let festlegung = match (
                    self.bestimmt.get(i).copied().unwrap_or(false),
                    self.streuung,
                ) {
                    (false, _) => Festlegung::Unbestimmt,
                    (true, None) => Festlegung::OhneStreuung,
                    (true, Some(s)) => Festlegung::Bestimmt {
                        sigma_ln: (s / lambda).sqrt(),
                    },
                };
                Freiheit {
                    anteile,
                    festlegung,
                }
            })
            .collect()
    }
}

/// Halt, Freiheiten und Vergleiche am Ende des Verfahrens.
fn ergebnis(
    frage: &Abgleichsfrage,
    aufbau: &Aufbau<'_>,
    grenzen: &[Option<(f64, f64)>],
    verlauf: &Verlauf,
    wirkungslos: &[GroesseId],
) -> Abgleich {
    let aus = &verlauf.aktuell;
    let zerlegung = Zerlegung::neu(aus, frage.frei.len(), aufbau.gewichtet);
    let freie = frage
        .frei
        .iter()
        .zip(&verlauf.theta)
        .zip(grenzen)
        .enumerate()
        .map(|(j, ((&(groesse, start), &theta), grenze))| FreierWert {
            groesse,
            start,
            wert: aufbau.wert(j, theta),
            halt: zerlegung.halt(j, theta, *grenze),
        })
        .collect();

    let mut quadrate_ln = 0.0;
    let vergleiche = aufbau
        .messungen
        .iter()
        .zip(&aus.modell)
        .map(|(messung, &modell)| {
            quadrate_ln += (modell.ln() - messung.ln_wert).powi(2);
            let stand = match messung.unschaerfe {
                Some(u) if (modell - messung.wert).abs() <= u => Stand::Innerhalb,
                Some(_) => Stand::Ausserhalb,
                None => Stand::OhneUnschaerfe,
            };
            Vergleich {
                zeile: messung.zeile,
                groesse: messung.groesse,
                messung: messung.wert,
                modell,
                stand,
            }
        })
        .collect();

    let mut belegung = Belegung::neu();
    for &(g, w) in &frage.fest {
        belegung.setze(g, w);
    }
    for (j, (&(g, _), &t)) in frage.frei.iter().zip(&verlauf.theta).enumerate() {
        belegung.setze(g, aufbau.wert(j, t));
    }
    Abgleich {
        freie,
        freiheiten: zerlegung.freiheiten(&frage.frei),
        vergleiche,
        rms_ln: (quadrate_ln / als_zahl(aus.reste.len().max(1))).sqrt(),
        summe_normiert: aus.kosten,
        auswertungen: verlauf.auswertungen,
        gewichtet: aufbau.gewichtet,
        begrenzt_durch: verlauf.begrenzt.clone(),
        wirkungslos: wirkungslos.to_vec(),
        belegung,
    }
}
