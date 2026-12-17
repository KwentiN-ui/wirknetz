//! Extrem über einem Kasten: Wie weit bewegt sich ein Ergebnis, wenn bekannte Größen je
//! eine Spanne durchlaufen?
//!
//! Der gemeinsame Baustein von Unschärfe ([`crate::unschaerfe`]) und der Frage über einen
//! Bereich ([`crate::bereichsfrage`]). Eine [`Kastensuche`] rechnet für jedes Ziel der Frage
//! (jede gesuchte Größe, jeden Nachweis) den kleinsten und den größten Wert über dem
//! Kasten, je mit der Stelle:
//!
//! 1. den Arbeitspunkt, dann die Ecken, die der Einfluss am Arbeitspunkt nahelegt,
//! 2. bis [`GRENZE_ECKENGROESSEN`] stetige Kastengrößen alle Ecken,
//! 3. ein Raster von Starts im Inneren (das Raster von [`crate::Mehrstart`]),
//! 4. je Ziel und Richtung eine örtliche Verbesserung von der besten Stelle aus
//!    (Tasten entlang der Achsen mit halbiertem Schritt; braucht keine Ableitung und
//!    übersteht Fallwechsel und Stufentabellen).
//!
//! Diskrete Kastengrößen (ganze Zahlen, Listen) werden ganz durchgegangen. Das Ergebnis
//! sagt, wie es zustande kam ([`Kastenguete`]), ob eine Stelle nicht rechenbar war und ob
//! die Obergrenze der Rechnungen die Suche beendet hat. Der Kern behauptet nie ein
//! globales Extrem über einem Kasten mit Innerem: [`Kastenguete::Gesucht`] heißt gesucht.

use std::error::Error;
use std::fmt;

use crate::antwort::nachweismass;
use crate::bestes::mehrstart::einheitsraster;
use crate::id::GroesseId;
use crate::modell::{Groesse, Wertemenge};
use crate::rechnen::{Belegung, Loesung, Ort, RechenFehler, Start, Vorlage};
use crate::struktur::{GepruefteFrage, Seiten, Teil};
use crate::verlauf::{Nachweiswert, nachweiswert};
use crate::zusatz::Blockkennung;

/// Bis zu so vielen stetigen Kastengrößen werden alle Ecken gerechnet.
pub const GRENZE_ECKENGROESSEN: usize = 6;
/// Höchstzahl der Kombinationen diskreter Kastengrößen.
pub const GRENZE_KOMBINATIONEN: usize = 64;
/// Vorgabe für die Obergrenze der Rechnungen einer Suche.
pub const GRENZE_RECHNUNGEN: u64 = 20_000;
/// Höchstzahl der Rasterpunkte über alle Kombinationen.
const GRENZE_RASTER: usize = 256;
/// Erster Schritt der örtlichen Verbesserung, als Teil der Spanne.
const ERSTER_SCHRITT: f64 = 0.125;
/// Kleinster Schritt der örtlichen Verbesserung, als Teil der Spanne.
const FEINSTER_SCHRITT: f64 = 1.0 / 2048.0;
/// So viele Rechnungen höchstens je Aufruf von [`Kastensuche::schritt`].
const RECHNUNGEN_JE_SCHRITT: usize = 32;

/// Eine bekannte Größe mit der Spanne, die sie im Kasten durchläuft.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Kastengroesse {
    groesse: GroesseId,
    von: f64,
    bis: f64,
}

impl Kastengroesse {
    /// Legt eine Kastengröße an.
    ///
    /// # Errors
    /// [`KastenFehler::SpanneVerkehrt`], wenn eine Grenze nicht endlich ist oder
    /// `von > upto`.
    pub fn neu(groesse: GroesseId, von: f64, bis: f64) -> Result<Self, KastenFehler> {
        if von.is_finite() && bis.is_finite() && von <= bis {
            Ok(Self { groesse, von, bis })
        } else {
            Err(KastenFehler::SpanneVerkehrt { groesse, von, bis })
        }
    }

    /// Die Größe.
    #[must_use]
    pub fn groesse(&self) -> GroesseId {
        self.groesse
    }

    /// Untere Grenze der Spanne.
    #[must_use]
    pub fn von(&self) -> f64 {
        self.von
    }

    /// Obere Grenze der Spanne.
    #[must_use]
    pub fn bis(&self) -> f64 {
        self.bis
    }

    /// Dieselbe Größe mit einer Spanne, die auch `wert` enthält.
    #[must_use]
    pub(crate) fn erweitert_um(self, wert: f64) -> Self {
        if wert.is_finite() {
            Self {
                von: self.von.min(wert),
                bis: self.bis.max(wert),
                ..self
            }
        } else {
            self
        }
    }
}

/// Warum ein Kasten nicht durchsucht wird.
#[derive(Debug, Clone, PartialEq)]
pub enum KastenFehler {
    /// Eine Grenze ist nicht endlich oder `von > upto`.
    SpanneVerkehrt {
        /// Die Größe.
        groesse: GroesseId,
        /// Untere Grenze.
        von: f64,
        /// Obere Grenze.
        bis: f64,
    },
    /// Die Größe ist in der Frage nicht bekannt.
    NichtBekannt {
        /// Name der Größe.
        name: String,
    },
    /// Die Größe steht zweimal im Kasten.
    Doppelt {
        /// Name der Größe.
        name: String,
    },
    /// Die Spanne einer diskreten Größe enthält keinen ihrer Werte.
    KeinWert {
        /// Name der Größe.
        name: String,
    },
    /// Die diskreten Größen des Kastens haben zusammen mehr als
    /// [`GRENZE_KOMBINATIONEN`] Kombinationen.
    ZuVieleKombinationen {
        /// Zahl der Kombinationen (gesättigt).
        anzahl: usize,
    },
}

impl fmt::Display for KastenFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SpanneVerkehrt { von, bis, .. } => {
                schreibe!(
                    f,
                    "die Spanne {von}..{bis} ist verkehrt oder nicht endlich",
                    "the span {von}..{bis} is reversed or not finite"
                )
            }
            Self::NichtBekannt { name } => {
                schreibe!(
                    f,
                    "{name} ist in der Frage nicht bekannt und kann keine Spanne durchlaufen",
                    "{name} is not known in the question and cannot run through a span"
                )
            }
            Self::Doppelt { name } => schreibe!(
                f,
                "{name} steht zweimal im Kasten",
                "{name} appears twice in the box"
            ),
            Self::KeinWert { name } => {
                schreibe!(
                    f,
                    "die Spanne von {name} enthält keinen erlaubten Wert",
                    "the span of {name} contains no allowed value"
                )
            }
            Self::ZuVieleKombinationen { anzahl } => schreibe!(
                f,
                "die diskreten Größen haben {anzahl} Kombinationen, mehr als \
                 {GRENZE_KOMBINATIONEN}; engere Spannen oder weniger diskrete Größen wählen",
                "the discrete quantities have {anzahl} combinations, more than \
                 {GRENZE_KOMBINATIONEN}; choose narrower spans or fewer discrete quantities"
            ),
        }
    }
}

impl Error for KastenFehler {}

/// Wessen Extrem gesucht wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kastenziel {
    /// Eine gesuchte Größe.
    Groesse(GroesseId),
    /// Ein Nachweis der Frage: seine Auslastung `links / rechts`, mit einer Größe mit
    /// Vorzeichen sein Abstand `rechts - links` ([`Zielband::mass`]).
    Nachweis(Blockkennung),
}

/// Was der Wert eines Ziels bedeutet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Zielmass {
    /// Der Wert der gesuchten Größe.
    Wert,
    /// Auslastung `links / rechts`: größer ist schlechter, über 1 verletzt.
    Auslastung,
    /// Abstand `rechts - links`: kleiner ist schlechter, unter 0 verletzt.
    Abstand,
}

/// Eine Stelle im Kasten: der Wert jeder Kastengröße, in der Reihenfolge des Kastens.
#[derive(Debug, Clone, PartialEq)]
pub struct Kastenstelle {
    werte: Vec<(GroesseId, f64)>,
    wirkend: Vec<GroesseId>,
    /// Die Kastengrößen, die Katalogspalten sind.
    spalten: Vec<GroesseId>,
}

impl Kastenstelle {
    /// Die Werte der Kastengrößen. An der Stelle eines Extrems steht eine Größe, die auf
    /// dieses Ziel nicht wirkt, mit ihrem Wert am Arbeitspunkt.
    #[must_use]
    pub fn werte(&self) -> &[(GroesseId, f64)] {
        &self.werte
    }

    /// Die Kastengrößen, die auf das Ziel wirken, zu dessen Extrem die Stelle gehört, in
    /// der Reihenfolge des Kastens: Nur ihre Werte machen die Stelle aus (für den Satz
    /// "kippt, wenn ..."). An der Stelle einer nicht rechenbaren Rechnung alle.
    #[must_use]
    pub fn wirkende(&self) -> &[GroesseId] {
        &self.wirkend
    }

    /// Ob die Kastengröße auf das Ziel wirkt, zu dessen Extrem die Stelle gehört.
    #[must_use]
    pub fn wirkt(&self, groesse: GroesseId) -> bool {
        self.wirkend.contains(&groesse)
    }

    /// Ob die Kastengröße eine Katalogspalte ist: Ihr Wert an der Stelle weicht vom Wert
    /// der gewählten Zeile ab und lässt sich nicht als gewöhnliche Frage stellen (kein
    /// Sprung "dorthin"); nur [`Kastenstelle::in_belegung`] rechnet dort.
    #[must_use]
    pub fn ist_katalogwert(&self, groesse: GroesseId) -> bool {
        self.spalten.contains(&groesse)
    }

    /// Der Wert einer Kastengröße.
    #[must_use]
    pub fn wert(&self, groesse: GroesseId) -> Option<f64> {
        self.werte
            .iter()
            .find(|(g, _)| *g == groesse)
            .map(|(_, w)| *w)
    }

    /// Die Belegung `basis` mit den Werten dieser Stelle. Eine Kastengröße, die eine
    /// Katalogspalte ist, weicht darin vom Wert der gewählten Zeile ab
    /// ([`Belegung::setze_katalogwert`]).
    #[must_use]
    pub fn in_belegung(&self, basis: &Belegung) -> Belegung {
        let mut belegung = basis.clone();
        for &(g, w) in &self.werte {
            if self.spalten.contains(&g) {
                belegung.setze_katalogwert(g, w);
            } else {
                belegung.setze(g, w);
            }
        }
        belegung
    }
}

/// Wie ein Extrem zustande kam.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kastenguete {
    /// Alle Ecken des Kastens und alle Werte der diskreten Größen sind gerechnet, das
    /// Extrem liegt an einer davon, und die Suche im Inneren hat nichts darüber hinaus
    /// gefunden.
    AlleEcken,
    /// Das Extrem stammt aus der Suche: Es liegt im Inneren des Kastens (oder auf einer
    /// Kante), oder es sind nicht alle Ecken gerechnet. Ein Wert weiter draußen ist nicht
    /// ausgeschlossen.
    Gesucht {
        /// So viele Rasterpunkte im Inneren hat die Suche gerechnet.
        starts: usize,
    },
}

/// Ein Ende des Bands eines Ziels.
#[derive(Debug, Clone, PartialEq)]
pub struct Kastenextrem {
    wert: f64,
    stelle: Kastenstelle,
    guete: Kastenguete,
}

impl Kastenextrem {
    /// Der Wert des Ziels.
    #[must_use]
    pub fn wert(&self) -> f64 {
        self.wert
    }

    /// Die Stelle im Kasten.
    #[must_use]
    pub fn stelle(&self) -> &Kastenstelle {
        &self.stelle
    }

    /// Wie das Extrem zustande kam.
    #[must_use]
    pub fn guete(&self) -> Kastenguete {
        self.guete
    }
}

/// Kleinster und größter Wert eines Ziels über dem Kasten.
#[derive(Debug, Clone, PartialEq)]
pub struct Band {
    kleinster: Kastenextrem,
    groesster: Kastenextrem,
}

impl Band {
    /// Der kleinste Wert mit seiner Stelle.
    #[must_use]
    pub fn kleinster(&self) -> &Kastenextrem {
        &self.kleinster
    }

    /// Der größte Wert mit seiner Stelle.
    #[must_use]
    pub fn groesster(&self) -> &Kastenextrem {
        &self.groesster
    }

    /// Breite `größter - kleinster`.
    #[must_use]
    pub fn breite(&self) -> f64 {
        self.groesster.wert - self.kleinster.wert
    }
}

/// Das Band eines Ziels.
#[derive(Debug, Clone, PartialEq)]
pub struct Zielband {
    ziel: Kastenziel,
    mass: Zielmass,
    am_wert: Option<f64>,
    band: Option<Band>,
}

impl Zielband {
    /// Das Ziel.
    #[must_use]
    pub fn ziel(&self) -> Kastenziel {
        self.ziel
    }

    /// Was die Werte bedeuten.
    #[must_use]
    pub fn mass(&self) -> Zielmass {
        self.mass
    }

    /// Der Wert am Arbeitspunkt (an den Werten der Frage); `None`, wenn er dort nicht
    /// rechenbar ist.
    #[must_use]
    pub fn am_wert(&self) -> Option<f64> {
        self.am_wert
    }

    /// Das Band; `None`, wenn das Ziel an keiner gerechneten Stelle einen Wert hat.
    #[must_use]
    pub fn band(&self) -> Option<&Band> {
        self.band.as_ref()
    }

    /// Für einen Nachweis das schlechteste Ende des Bands (größte Auslastung oder
    /// kleinster Abstand); `None` für eine gesuchte Größe oder ohne Band.
    #[must_use]
    pub fn schlechtestes(&self) -> Option<&Kastenextrem> {
        let band = self.band.as_ref()?;
        match self.mass {
            Zielmass::Wert => None,
            Zielmass::Auslastung => Some(&band.groesster),
            Zielmass::Abstand => Some(&band.kleinster),
        }
    }

    /// Für einen Nachweis das beste Ende des Bands; `None` für eine gesuchte Größe oder
    /// ohne Band.
    #[must_use]
    pub fn bestes(&self) -> Option<&Kastenextrem> {
        let band = self.band.as_ref()?;
        match self.mass {
            Zielmass::Wert => None,
            Zielmass::Auslastung => Some(&band.kleinster),
            Zielmass::Abstand => Some(&band.groesster),
        }
    }
}

/// Ob ein Wert eines Nachweises ihn erfüllt; `None` für eine gesuchte Größe.
#[must_use]
pub fn erfuellt(mass: Zielmass, wert: f64) -> Option<bool> {
    match mass {
        Zielmass::Wert => None,
        Zielmass::Auslastung => Some(wert <= 1.0),
        Zielmass::Abstand => Some(wert >= 0.0),
    }
}

/// Das Ergebnis einer Suche über einem Kasten.
#[derive(Debug, Clone, PartialEq)]
pub struct Kastenergebnis {
    ziele: Vec<Zielband>,
    groessen: Vec<Kastengroesse>,
    ohne_wirkung: Vec<GroesseId>,
    nicht_rechenbar: Option<(Kastenstelle, RechenFehler)>,
    anderer_ast: Option<(Kastenstelle, usize)>,
    abgebrochen: bool,
    rechnungen: u64,
}

impl Kastenergebnis {
    /// Die Bänder: erst die gesuchten Größen, dann die Nachweise, je in der Reihenfolge
    /// der Frage.
    #[must_use]
    pub fn ziele(&self) -> &[Zielband] {
        &self.ziele
    }

    /// Das Band eines Ziels.
    #[must_use]
    pub fn ziel(&self, ziel: Kastenziel) -> Option<&Zielband> {
        self.ziele.iter().find(|z| z.ziel == ziel)
    }

    /// Das Band einer gesuchten Größe.
    #[must_use]
    pub fn groesse(&self, gesucht: GroesseId) -> Option<&Zielband> {
        self.ziel(Kastenziel::Groesse(gesucht))
    }

    /// Das Band eines Nachweises.
    #[must_use]
    pub fn nachweis(&self, block: impl Into<Blockkennung>) -> Option<&Zielband> {
        self.ziel(Kastenziel::Nachweis(block.into()))
    }

    /// Die Größen, die den Kasten aufspannen, mit ihren Spannen.
    #[must_use]
    pub fn kasten(&self) -> &[Kastengroesse] {
        &self.groessen
    }

    /// Kastengrößen, die nicht im Ausschnitt der Frage liegen: Sie wirken auf kein Ziel
    /// und laufen nicht mit.
    #[must_use]
    pub fn ohne_wirkung(&self) -> &[GroesseId] {
        &self.ohne_wirkung
    }

    /// Die erste Stelle im Kasten, an der die Frage nicht rechenbar war, mit dem Grund.
    /// Die Bänder gelten dann nur für den rechenbaren Teil des Kastens.
    #[must_use]
    pub fn nicht_rechenbar(&self) -> Option<&(Kastenstelle, RechenFehler)> {
        self.nicht_rechenbar.as_ref()
    }

    /// Die erste Stelle im Kasten, deren Lösung nicht mehr auf dem Ast des Arbeitspunkts
    /// liegt (sie löste nur mit weiterem Anlauf), und wie viele es waren. Solche Stellen
    /// zählen nicht ins Band: Es gilt nur für den Teil des Kastens, den dieser Ast erreicht.
    #[must_use]
    pub fn anderer_ast(&self) -> Option<&(Kastenstelle, usize)> {
        self.anderer_ast.as_ref()
    }

    /// `true`, wenn die Obergrenze der Rechnungen oder [`Kastensuche::abbrechen`] die
    /// Suche beendet hat: Die Bänder sind das bisher Beste.
    #[must_use]
    pub fn abgebrochen(&self) -> bool {
        self.abgebrochen
    }

    /// So oft wurde die Frage gerechnet.
    #[must_use]
    pub fn rechnungen(&self) -> u64 {
        self.rechnungen
    }
}

/// Stand einer Suche nach [`Kastensuche::schritt`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kastenstand {
    /// Die Suche läuft.
    Laeuft {
        /// Rechnungen bisher.
        gerechnet: u64,
        /// Geschätzte Rechnungen insgesamt, mindestens `gerechnet`.
        geplant: u64,
    },
    /// Die Suche ist fertig; [`Kastensuche::ergebnis`] gibt das Ergebnis.
    Fertig,
}

/// Eine Achse des Kastens.
#[derive(Debug, Clone)]
enum Achse {
    /// Stetig von..bis.
    Stetig { von: f64, bis: f64 },
    /// Die Werte einer diskreten Größe in der Spanne (oder der eine Wert einer Spanne
    /// ohne Breite).
    Werte(Vec<f64>),
}

/// Ein Punkt im Kasten: Lage auf jeder stetigen Achse in `[0, 1]` und die Kombination
/// der diskreten Achsen.
#[derive(Debug, Clone, PartialEq)]
struct Punkt {
    t: Vec<f64>,
    kombination: usize,
}

/// Bestes Ende eines Ziels in einer Richtung.
#[derive(Debug, Clone)]
struct Bestwert {
    wert: f64,
    punkt: Punkt,
}

/// Der Stand der örtlichen Verbesserung: Ziel, Richtung (`true` für das größte), Schritt.
#[derive(Debug, Clone, Copy)]
struct Tasten {
    ziel: usize,
    groesstes: bool,
    schritt: f64,
}

#[derive(Debug, Clone)]
enum Phase {
    /// Punkte der Liste ab dieser Nummer.
    Liste(usize),
    Verbesserung(Tasten),
    Fertig,
}

/// Die Suche nach den Extremen über einem Kasten, in Schritten.
#[derive(Debug, Clone)]
pub struct Kastensuche<'f, 'm> {
    frage: &'f GepruefteFrage<'m>,
    arbeitspunkt: Belegung,
    /// Warmer Start für Fragen mit Verläufen: die Lösung am Arbeitspunkt.
    vorlage: Option<Vorlage>,
    groessen: Vec<Kastengroesse>,
    /// Je Kastengröße des Ausschnitts ihre Achse.
    achsen: Vec<(GroesseId, Achse)>,
    /// Die Kastengrößen, die Katalogspalten sind, mit dem Wert der gewählten Zeile.
    spalten: Vec<(GroesseId, f64)>,
    ohne_wirkung: Vec<GroesseId>,
    kombinationen: usize,
    ziele: Vec<(Kastenziel, Zielmass)>,
    am_wert: Vec<Option<f64>>,
    /// Je Ziel und Achse, ob die Kastengröße auf das Ziel wirkt; `None`, solange noch
    /// keine Stelle rechenbar war oder wenn es sich für das Ziel nicht sagen lässt.
    wirkt: Option<Vec<Option<Vec<bool>>>>,
    kleinste: Vec<Option<Bestwert>>,
    groesste: Vec<Option<Bestwert>>,
    liste: Vec<Punkt>,
    /// So viele Punkte am Anfang der Liste sind Ecken; danach das Raster.
    ecken: usize,
    alle_ecken: bool,
    phase: Phase,
    grenze: u64,
    rechnungen: u64,
    starts: usize,
    ecken_fertig: bool,
    nicht_rechenbar: Option<(Kastenstelle, RechenFehler)>,
    /// Die Lösung am Arbeitspunkt als Start jeder Stelle: Jeder Ort startet von dort, nicht
    /// kalt, und bleibt so auf dem Ast des Arbeitspunkts.
    warm: Option<Belegung>,
    /// Erste Stelle, die nur mit weiterem Anlauf löste (anderer Ast), und ihre Zahl.
    anderer_ast: Option<(Kastenstelle, usize)>,
    abgebrochen: bool,
}

impl<'f, 'm> Kastensuche<'f, 'm> {
    /// Bereitet die Suche vor und rechnet den Arbeitspunkt (`belegung`, wie für
    /// [`Ort::neu`]). Die Ziele sind alle gesuchten Größen und alle Nachweise der Frage.
    /// `grenze` ist die Obergrenze der Rechnungen ([`GRENZE_RECHNUNGEN`] als Vorgabe).
    ///
    /// Der Arbeitspunkt zählt zum Band, wenn er im Kasten liegt.
    ///
    /// # Errors
    /// [`KastenFehler`], wenn eine Kastengröße nicht bekannt oder doppelt ist oder die
    /// diskreten Größen zu viele Kombinationen haben.
    pub fn neu(
        frage: &'f GepruefteFrage<'m>,
        belegung: &Belegung,
        kasten: &[Kastengroesse],
        grenze: u64,
    ) -> Result<Self, KastenFehler> {
        let name = |g: GroesseId| frage.name_oder_kennung(g);
        let mut achsen = Vec::new();
        let mut ohne_wirkung = Vec::new();
        let mut spalten = Vec::new();
        let mut kombinationen = 1_usize;
        for (k, kg) in kasten.iter().enumerate() {
            let g = kg.groesse;
            let spalte = spaltenwert(frage, belegung, g);
            if spalte.is_none() && !frage.bekannt().contains(&g) {
                return Err(KastenFehler::NichtBekannt { name: name(g) });
            }
            if kasten.iter().take(k).any(|a| a.groesse == g) {
                return Err(KastenFehler::Doppelt { name: name(g) });
            }
            if let Some(wert) = spalte {
                spalten.push((g, wert));
            } else if !frage.bekannt_im_ausschnitt().contains(&g) {
                ohne_wirkung.push(g);
                continue;
            }
            let achse = achse(frage.groesse(g), *kg)
                .ok_or_else(|| KastenFehler::KeinWert { name: name(g) })?;
            if let Achse::Werte(werte) = &achse {
                kombinationen = kombinationen.saturating_mul(werte.len());
            }
            achsen.push((g, achse));
        }
        if kombinationen > GRENZE_KOMBINATIONEN {
            return Err(KastenFehler::ZuVieleKombinationen {
                anzahl: kombinationen,
            });
        }
        let mut ziele: Vec<(Kastenziel, Zielmass)> = frage
            .gesucht()
            .iter()
            .map(|&g| (Kastenziel::Groesse(g), Zielmass::Wert))
            .collect();
        ziele.extend(
            frage
                .nachweise()
                .iter()
                .map(|&b| (Kastenziel::Nachweis(b), Zielmass::Auslastung)),
        );
        let n = ziele.len();
        let mut suche = Self {
            frage,
            arbeitspunkt: belegung.clone(),
            vorlage: None,
            groessen: kasten.to_vec(),
            achsen,
            spalten,
            ohne_wirkung,
            kombinationen,
            ziele,
            am_wert: vec![None; n],
            wirkt: None,
            kleinste: vec![None; n],
            groesste: vec![None; n],
            liste: Vec::new(),
            ecken: 0,
            alle_ecken: false,
            phase: Phase::Liste(0),
            grenze,
            rechnungen: 0,
            starts: 0,
            ecken_fertig: false,
            nicht_rechenbar: None,
            warm: None,
            anderer_ast: None,
            abgebrochen: false,
        };
        let nahegelegt = suche.rechne_arbeitspunkt();
        suche.plane(nahegelegt);
        Ok(suche)
    }

    /// Der Wert einer Kastengröße am Arbeitspunkt: für eine Katalogspalte der Wert der
    /// gewählten Zeile.
    fn am_ort(&self, groesse: GroesseId) -> Option<f64> {
        self.spalten
            .iter()
            .find(|(g, _)| *g == groesse)
            .map(|(_, w)| *w)
            .or_else(|| self.arbeitspunkt.wert(groesse))
    }

    /// Zahl der stetigen Achsen.
    fn stetige(&self) -> usize {
        self.achsen
            .iter()
            .filter(|(_, a)| matches!(a, Achse::Stetig { .. }))
            .count()
    }

    /// Die Werte der Kastengrößen an einem Punkt.
    fn stelle(&self, punkt: &Punkt) -> Kastenstelle {
        let mut t = punkt.t.iter();
        let mut rest = punkt.kombination;
        let werte = self
            .achsen
            .iter()
            .filter_map(|(g, achse)| {
                let wert = match achse {
                    Achse::Stetig { von, bis } => {
                        let t = *t.next()?;
                        if t >= 1.0 {
                            *bis
                        } else {
                            von + t * (bis - von)
                        }
                    }
                    Achse::Werte(werte) => {
                        let k = rest % werte.len().max(1);
                        rest /= werte.len().max(1);
                        *werte.get(k)?
                    }
                };
                Some((*g, wert))
            })
            .collect();
        Kastenstelle {
            werte,
            wirkend: self.achsen.iter().map(|(g, _)| *g).collect(),
            spalten: self.spalten.iter().map(|(g, _)| *g).collect(),
        }
    }

    /// Die Stelle eines Extrems des Ziels `goal`: Größen ohne Wirkung auf das Ziel stehen
    /// mit ihrem Wert am Arbeitspunkt, und die Stelle nennt die wirkenden.
    fn stelle_fuer(&self, ziel: usize, punkt: &Punkt) -> Kastenstelle {
        let mut stelle = self.stelle(punkt);
        let Some(wirkt) = self
            .wirkt
            .as_ref()
            .and_then(|w| w.get(ziel))
            .and_then(Option::as_ref)
        else {
            return stelle;
        };
        stelle.wirkend.clear();
        for ((g, wert), wirkt) in stelle.werte.iter_mut().zip(wirkt) {
            if *wirkt {
                stelle.wirkend.push(*g);
            } else if let Some(am_ort) = self.am_ort(*g) {
                *wert = am_ort;
            }
        }
        stelle
    }

    /// Ob der Punkt für das Ziel an einer Ecke liegt: Jede stetige Größe, die auf das
    /// Ziel wirkt, steht an einem Ende ihrer Spanne.
    fn ist_ecke_fuer(&self, ziel: usize, punkt: &Punkt) -> bool {
        let wirkt = self
            .wirkt
            .as_ref()
            .and_then(|w| w.get(ziel))
            .and_then(Option::as_ref);
        let stetig = self
            .achsen
            .iter()
            .enumerate()
            .filter(|(_, (_, a))| matches!(a, Achse::Stetig { .. }))
            .map(|(k, _)| k);
        stetig.zip(&punkt.t).all(|(k, t)| {
            wirkt.is_some_and(|w| w.get(k) == Some(&false))
                || t.total_cmp(&0.0).is_eq()
                || t.total_cmp(&1.0).is_eq()
        })
    }

    /// Je Ziel und Achse, ob die Kastengröße strukturell auf das Ziel wirkt, aus einer
    /// Lösung der Frage.
    fn merke_wirkungen(&mut self, loesung: &crate::rechnen::Loesung<'_, '_>) {
        if self.wirkt.is_some() {
            return;
        }
        let wirkt = self
            .ziele
            .iter()
            .map(|(ziel, _)| {
                let wirkende: Vec<GroesseId> = match *ziel {
                    Kastenziel::Groesse(z) => {
                        loesung.wirkungen(z)?.into_iter().map(|(g, _)| g).collect()
                    }
                    Kastenziel::Nachweis(block) => nachweismass(loesung, block)
                        .ok()?
                        .ok()?
                        .je_bekannt
                        .into_keys()
                        .collect(),
                };
                Some(
                    self.achsen
                        .iter()
                        .map(|(g, _)| {
                            wirkende.contains(g) || self.spalten.iter().any(|(s, _)| s == g)
                        })
                        .collect(),
                )
            })
            .collect();
        self.wirkt = Some(wirkt);
    }

    /// Löst die Frage an der Belegung, bei Verläufen warm aus der Lösung am Arbeitspunkt
    /// und ohne Einfluss, sobald die Wirkungen bekannt sind.
    fn loese_an(&self, belegung: &Belegung) -> Result<Loesung<'f, 'm>, RechenFehler> {
        let mut ort = Ort::neu(self.frage, belegung)?;
        // Gradienten braucht nur der Arbeitspunkt (Wirkungen, Steigungen).
        if self.wirkt.is_some() {
            ort = ort.ohne_einfluss();
        }
        match &self.vorlage {
            Some(vorlage) => ort.mit_vorlage(vorlage).loese(),
            None => ort.loese(),
        }
    }

    /// Rechnet den Arbeitspunkt; er zählt zum Band, wenn er im Kasten liegt. Gibt je Ziel
    /// und stetiger Achse zurück, ob das Ziel dort mit der Größe steigt.
    fn rechne_arbeitspunkt(&mut self) -> Vec<Vec<bool>> {
        self.rechnungen += 1;
        let frage = self.frage;
        let Ok(loesung) = Ort::neu(frage, &self.arbeitspunkt).and_then(Ort::loese) else {
            return Vec::new();
        };
        if loesung.hat_verlaeufe() {
            self.vorlage = Some(loesung.vorlage());
        }
        // Jede Stelle startet bei der Lösung des Arbeitspunkts: Was die Frage vorgibt, bleibt,
        // die gelösten Werte der übrigen Größen sind der Start.
        let mut warm = self.arbeitspunkt.clone();
        for (g, w) in loesung.belegung().iter() {
            if warm.wert(g).is_none() {
                warm.setze(g, w);
            }
        }
        self.warm = Some(warm);
        let stetig: Vec<GroesseId> = self
            .achsen
            .iter()
            .filter(|(_, a)| matches!(a, Achse::Stetig { .. }))
            .map(|(g, _)| *g)
            .collect();
        self.merke_wirkungen(&loesung);
        let mut steigt = Vec::with_capacity(self.ziele.len());
        let mut werte = Vec::with_capacity(self.ziele.len());
        for (ziel, mass) in &mut self.ziele {
            let (wert, richtung): (Option<f64>, Vec<bool>) = match *ziel {
                Kastenziel::Groesse(z) => (
                    loesung.wert(z).filter(|w| w.is_finite()),
                    stetig
                        .iter()
                        .map(|&x| loesung.wirkung_roh(z, x).is_none_or(|w| w >= 0.0))
                        .collect(),
                ),
                Kastenziel::Nachweis(block) => {
                    let nw = nachweiswert(frage, block, &loesung);
                    let (wert, um) = match nw {
                        Nachweiswert::Auslastung(eta) => (Some(eta), false),
                        Nachweiswert::Abstand(abstand) => {
                            *mass = Zielmass::Abstand;
                            (Some(abstand), true)
                        }
                        Nachweiswert::NichtBewertbar => (None, false),
                    };
                    let je_bekannt = nachweismass(&loesung, block)
                        .ok()
                        .and_then(Result::ok)
                        .map(|m| m.je_bekannt);
                    (
                        wert,
                        stetig
                            .iter()
                            .map(|x| {
                                let w = je_bekannt
                                    .as_ref()
                                    .and_then(|j| j.get(x))
                                    .copied()
                                    .unwrap_or(0.0);
                                (w >= 0.0) != um
                            })
                            .collect(),
                    )
                }
            };
            werte.push(wert);
            steigt.push(richtung);
        }
        self.am_wert.clone_from(&werte);
        self.pruefe_spalten(&werte);
        if let Some(punkt) = self.punkt_des_arbeitspunkts() {
            self.nimm(&punkt, &werte);
        }
        steigt
    }

    /// Ob eine Katalogspalte im Kasten auf ein Ziel wirkt, zeigt eine Rechnung mit ihrem
    /// Wert an einem Ende der Spanne: Die Wirkungen der Lösung kennen nur bekannte Größen.
    /// Scheitert die Rechnung, gilt die Spalte weiter als wirkend.
    fn pruefe_spalten(&mut self, am_wert: &[Option<f64>]) {
        let frage = self.frage;
        for (g, am_ort) in self.spalten.clone() {
            let Some(k) = self.achsen.iter().position(|(a, _)| *a == g) else {
                continue;
            };
            let Some(kg) = self.groessen.iter().find(|kg| kg.groesse == g) else {
                continue;
            };
            let probe = if kg.bis.total_cmp(&am_ort).is_eq() {
                kg.von
            } else {
                kg.bis
            };
            let mut belegung = self.arbeitspunkt.clone();
            belegung.setze_katalogwert(g, probe);
            self.rechnungen += 1;
            let Ok(loesung) = self.loese_an(&belegung) else {
                continue;
            };
            let Some(wirkt) = self.wirkt.as_mut() else {
                continue;
            };
            for (((ziel, _), vorher), wirkt) in self.ziele.iter().zip(am_wert).zip(wirkt) {
                let nachher = match *ziel {
                    Kastenziel::Groesse(z) => loesung.wert(z).filter(|w| w.is_finite()),
                    Kastenziel::Nachweis(block) => match nachweiswert(frage, block, &loesung) {
                        Nachweiswert::Auslastung(w) | Nachweiswert::Abstand(w) => Some(w),
                        Nachweiswert::NichtBewertbar => None,
                    },
                };
                let (Some(vorher), Some(nachher), Some(wirkt)) = (
                    vorher,
                    nachher,
                    wirkt.as_mut().and_then(|w: &mut Vec<bool>| w.get_mut(k)),
                ) else {
                    continue;
                };
                let skala = vorher.abs().max(nachher.abs());
                *wirkt = (nachher - vorher).abs() > 1e-12 * skala;
            }
        }
    }

    /// Der Arbeitspunkt als Punkt im Kasten, wenn er darin liegt.
    fn punkt_des_arbeitspunkts(&self) -> Option<Punkt> {
        let mut t = Vec::new();
        let mut kombination = 0;
        let mut stufe = 1;
        for (g, achse) in &self.achsen {
            let wert = self.am_ort(*g)?;
            match achse {
                Achse::Stetig { von, bis } => {
                    if !(*von..=*bis).contains(&wert) {
                        return None;
                    }
                    t.push((wert - von) / (bis - von));
                }
                Achse::Werte(werte) => {
                    let k = werte.iter().position(|w| w.total_cmp(&wert).is_eq())?;
                    kombination += k * stufe;
                    stufe *= werte.len();
                }
            }
        }
        Some(Punkt { t, kombination })
    }

    /// Stellt die Liste der Punkte auf: nahegelegte Ecken, alle Ecken, Raster.
    fn plane(&mut self, nahegelegt: Vec<Vec<bool>>) {
        let d = self.stetige();
        let mut ecken: Vec<Vec<f64>> = Vec::new();
        let mut nimm = |ecke: Vec<f64>| {
            if !ecken.contains(&ecke) {
                ecken.push(ecke);
            }
        };
        for steigt in nahegelegt {
            let oben: Vec<f64> = steigt.iter().map(|&s| f64::from(u8::from(s))).collect();
            let unten: Vec<f64> = steigt.iter().map(|&s| f64::from(u8::from(!s))).collect();
            nimm(oben);
            nimm(unten);
        }
        self.alle_ecken = d <= GRENZE_ECKENGROESSEN;
        if self.alle_ecken {
            for bits in 0..(1_usize << d) {
                nimm(
                    (0..d)
                        .map(|i| f64::from(u8::from(bits >> i & 1 == 1)))
                        .collect(),
                );
            }
        }
        let raster = if d == 0 {
            Vec::new()
        } else {
            let alle = einheitsraster(d);
            let je = (GRENZE_RASTER / self.kombinationen).max(4);
            let weite = alle.len().div_ceil(je).max(1);
            alle.into_iter().step_by(weite).collect()
        };
        let mit_kombinationen = |punkte: Vec<Vec<f64>>, kombinationen: usize| {
            punkte
                .into_iter()
                .flat_map(move |t| {
                    (0..kombinationen).map(move |kombination| Punkt {
                        t: t.clone(),
                        kombination,
                    })
                })
                .collect::<Vec<_>>()
        };
        self.liste = mit_kombinationen(ecken, self.kombinationen);
        self.ecken = self.liste.len();
        self.liste
            .extend(mit_kombinationen(raster, self.kombinationen));
    }

    /// Rechnet die Frage an einem Punkt und nimmt die Werte in die Bänder. `false`, wenn
    /// die Obergrenze erreicht ist und nicht gerechnet wurde.
    fn rechne(&mut self, punkt: &Punkt) -> bool {
        if self.rechnungen >= self.grenze {
            self.abgebrochen = true;
            self.phase = Phase::Fertig;
            return false;
        }
        self.rechnungen += 1;
        let stelle = self.stelle(punkt);
        let belegung = stelle.in_belegung(self.warm.as_ref().unwrap_or(&self.arbeitspunkt));
        let frage = self.frage;
        match self.loese_an(&belegung) {
            Ok(loesung) if self.warm.is_some() && ausser_ast(&loesung) => {
                // Von der Lösung des Arbeitspunkts aus ohne Anlauf nicht erreichbar: Die
                // Lösung liegt womöglich auf einem anderen Ast und zählt nicht mit.
                match &mut self.anderer_ast {
                    Some((_, n)) => *n += 1,
                    None => self.anderer_ast = Some((stelle, 1)),
                }
            }
            Ok(loesung) => {
                self.merke_wirkungen(&loesung);
                let werte: Vec<Option<f64>> = self
                    .ziele
                    .iter()
                    .map(|(ziel, _)| match *ziel {
                        Kastenziel::Groesse(g) => loesung.wert(g).filter(|w| w.is_finite()),
                        Kastenziel::Nachweis(block) => match nachweiswert(frage, block, &loesung) {
                            Nachweiswert::Auslastung(w) | Nachweiswert::Abstand(w) => Some(w),
                            Nachweiswert::NichtBewertbar => None,
                        },
                    })
                    .collect();
                self.nimm(punkt, &werte);
            }
            Err(fehler) => {
                if self.nicht_rechenbar.is_none() {
                    self.nicht_rechenbar = Some((stelle, fehler));
                }
            }
        }
        true
    }

    /// Nimmt die Werte eines Punkts in die Bänder; bei Gleichstand bleibt der frühere.
    fn nimm(&mut self, punkt: &Punkt, werte: &[Option<f64>]) {
        let paare = self.kleinste.iter_mut().zip(self.groesste.iter_mut());
        for ((kleinster, groesster), wert) in paare.zip(werte) {
            let Some(wert) = *wert else { continue };
            if kleinster.as_ref().is_none_or(|b| wert < b.wert) {
                *kleinster = Some(Bestwert {
                    wert,
                    punkt: punkt.clone(),
                });
            }
            if groesster.as_ref().is_none_or(|b| wert > b.wert) {
                *groesster = Some(Bestwert {
                    wert,
                    punkt: punkt.clone(),
                });
            }
        }
    }

    /// Das bisher beste Ende eines Ziels.
    fn bester(&self, ziel: usize, groesstes: bool) -> Option<&Bestwert> {
        let liste = if groesstes {
            &self.groesste
        } else {
            &self.kleinste
        };
        liste.get(ziel).and_then(Option::as_ref)
    }

    /// Die nächste Aufgabe der Verbesserung nach `(ziel, max)`.
    fn naechste_aufgabe(&self, nach: Option<(usize, bool)>) -> Phase {
        let (ziel, groesstes) = match nach {
            None => (0, false),
            Some((ziel, false)) => (ziel, true),
            Some((ziel, true)) => (ziel + 1, false),
        };
        if ziel >= self.ziele.len() || self.stetige() == 0 {
            Phase::Fertig
        } else {
            Phase::Verbesserung(Tasten {
                ziel,
                groesstes,
                schritt: ERSTER_SCHRITT,
            })
        }
    }

    /// Eine Runde Tasten: von der besten Stelle je Achse einen Schritt nach beiden Seiten.
    fn taste(&mut self, tasten: Tasten) {
        let Some(mitte) = self.bester(tasten.ziel, tasten.groesstes).cloned() else {
            self.phase = self.naechste_aufgabe(Some((tasten.ziel, tasten.groesstes)));
            return;
        };
        for achse in 0..mitte.punkt.t.len() {
            for richtung in [-1.0, 1.0] {
                let mut punkt = mitte.punkt.clone();
                let Some(t) = punkt.t.get_mut(achse) else {
                    continue;
                };
                let neu = (*t + richtung * tasten.schritt).clamp(0.0, 1.0);
                if neu.total_cmp(t).is_eq() {
                    continue;
                }
                *t = neu;
                if !self.rechne(&punkt) {
                    return;
                }
            }
        }
        let besser = self
            .bester(tasten.ziel, tasten.groesstes)
            .is_some_and(|b| b.wert.total_cmp(&mitte.wert).is_ne());
        let schritt = if besser {
            tasten.schritt
        } else {
            tasten.schritt / 2.0
        };
        self.phase = if schritt < FEINSTER_SCHRITT {
            self.naechste_aufgabe(Some((tasten.ziel, tasten.groesstes)))
        } else {
            Phase::Verbesserung(Tasten { schritt, ..tasten })
        };
    }

    /// `true`, wenn die Suche zu Ende ist.
    #[must_use]
    pub fn ist_fertig(&self) -> bool {
        matches!(self.phase, Phase::Fertig)
    }

    /// Setzt die Obergrenze der Rechnungen neu.
    pub(crate) fn begrenze(&mut self, grenze: u64) {
        self.grenze = grenze;
    }

    /// Geschätzte Rechnungen insgesamt.
    pub(crate) fn geplant(&self) -> u64 {
        let d = self.stetige();
        // Etwa zwölf Runden je Aufgabe, zwei Rechnungen je Achse und Runde.
        let verbesserung = self.ziele.len() * 2 * 12 * 2 * d;
        let geplant = u64::try_from(1 + self.liste.len() + verbesserung).unwrap_or(u64::MAX);
        geplant.min(self.grenze).max(self.rechnungen)
    }

    /// Rechnet ein Stück weiter (höchstens einige Dutzend Rechnungen).
    pub fn schritt(&mut self) -> Kastenstand {
        match self.phase.clone() {
            Phase::Liste(ab) => {
                let bis = (ab + RECHNUNGEN_JE_SCHRITT).min(self.liste.len());
                for k in ab..bis {
                    let Some(punkt) = self.liste.get(k).cloned() else {
                        break;
                    };
                    if !self.rechne(&punkt) {
                        return Kastenstand::Fertig;
                    }
                    if k + 1 >= self.ecken {
                        self.ecken_fertig = true;
                    }
                    if k >= self.ecken {
                        self.starts += 1;
                    }
                }
                if self.ecken == 0 {
                    self.ecken_fertig = true;
                }
                self.phase = if bis >= self.liste.len() {
                    self.naechste_aufgabe(None)
                } else {
                    Phase::Liste(bis)
                };
            }
            Phase::Verbesserung(tasten) => self.taste(tasten),
            Phase::Fertig => {}
        }
        match self.phase {
            Phase::Fertig => Kastenstand::Fertig,
            Phase::Liste(_) | Phase::Verbesserung(_) => Kastenstand::Laeuft {
                gerechnet: self.rechnungen,
                geplant: self.geplant(),
            },
        }
    }

    /// Rechnet bis zum Ende oder bis zur Obergrenze.
    #[must_use]
    pub fn loese(mut self) -> Kastenergebnis {
        while self.schritt() != Kastenstand::Fertig {}
        self.ergebnis()
    }

    /// Beendet die Suche vorzeitig: das bisher Beste, als abgebrochen gekennzeichnet.
    #[must_use]
    pub fn abbrechen(mut self) -> Kastenergebnis {
        if !matches!(self.phase, Phase::Fertig) {
            self.abgebrochen = true;
        }
        self.ergebnis()
    }

    /// Rechnungen bisher.
    #[must_use]
    pub fn rechnungen(&self) -> u64 {
        self.rechnungen
    }

    /// Das Ergebnis nach dem bisherigen Stand; vor [`Kastenstand::Fertig`] das bisher
    /// Beste.
    #[must_use]
    pub fn ergebnis(&self) -> Kastenergebnis {
        let extrem = |ziel: usize, b: &Bestwert| Kastenextrem {
            wert: b.wert,
            stelle: self.stelle_fuer(ziel, &b.punkt),
            guete: if self.alle_ecken && self.ecken_fertig && self.ist_ecke_fuer(ziel, &b.punkt) {
                Kastenguete::AlleEcken
            } else {
                Kastenguete::Gesucht {
                    starts: self.starts,
                }
            },
        };
        let ziele = self
            .ziele
            .iter()
            .enumerate()
            .map(|(k, &(ziel, mass))| Zielband {
                ziel,
                mass,
                am_wert: self.am_wert.get(k).copied().flatten(),
                band: self.bester(k, false).zip(self.bester(k, true)).map(
                    |(kleinster, groesster)| Band {
                        kleinster: extrem(k, kleinster),
                        groesster: extrem(k, groesster),
                    },
                ),
            })
            .collect();
        Kastenergebnis {
            ziele,
            groessen: self.groessen.clone(),
            ohne_wirkung: self.ohne_wirkung.clone(),
            nicht_rechenbar: self.nicht_rechenbar.clone(),
            anderer_ast: self.anderer_ast.clone(),
            abgebrochen: self.abgebrochen || !matches!(self.phase, Phase::Fertig),
            rechnungen: self.rechnungen,
        }
    }
}

/// Der Wert der gewählten Zeile, wenn `quantity` im Ausschnitt der Frage aus einer
/// Katalogspalte kommt: Dann ist sie keine bekannte Größe, kann aber im Kasten um diesen
/// Wert laufen. `None` für jede andere Größe und ohne Wahl in der Belegung.
pub(crate) fn spaltenwert(
    frage: &GepruefteFrage<'_>,
    belegung: &Belegung,
    groesse: GroesseId,
) -> Option<f64> {
    frage
        .teile()
        .iter()
        .flat_map(Teil::bloecke)
        .find_map(|block| match frage.seiten(block)? {
            Seiten::Katalogspalte {
                auswahl,
                groesse: g,
                werte,
            } if g == groesse => werte.get(belegung.wahl(auswahl)?).copied(),
            _ => None,
        })
        // Eine Spalte mit freien Zellen: der Nennwert der streuenden Zelle der gewählten Zeile.
        .or_else(|| {
            frage.modell().kataloge().iter().find_map(|k| {
                let spalte = k.spalten().iter().position(|(g, _)| *g == groesse)?;
                k.nennwert(spalte, belegung.wahl(k.auswahl())?)
            })
        })
}

/// Die Achse einer Kastengröße; `None`, wenn ihre Spanne keinen erlaubten Wert enthält.
fn achse(groesse: Option<&Groesse>, kg: Kastengroesse) -> Option<Achse> {
    let (von, bis) = (kg.von, kg.bis);
    let werte = match groesse.map(Groesse::wertemenge) {
        Some(Wertemenge::Ganz) => {
            let mut werte = Vec::new();
            let mut w = von.ceil();
            while w <= bis && werte.len() <= GRENZE_KOMBINATIONEN {
                werte.push(w);
                w += 1.0;
            }
            werte
        }
        Some(Wertemenge::Liste(liste)) => liste
            .iter()
            .copied()
            .filter(|w| (von..=bis).contains(w))
            .collect(),
        Some(Wertemenge::Stetig) | None => {
            if von < bis {
                return Some(Achse::Stetig { von, bis });
            }
            vec![von]
        }
    };
    (!werte.is_empty()).then_some(Achse::Werte(werte))
}

/// Ob eine Lösung nur mit weiterem Anlauf oder ohne die Startwerte zustande kam.
fn ausser_ast(loesung: &Loesung<'_, '_>) -> bool {
    loesung
        .starts()
        .iter()
        .any(|s| matches!(s, Start::Anlauf(_) | Start::OhneStartwerte))
}

/// Die Extreme aller Ziele der Frage über dem Kasten, mit [`GRENZE_RECHNUNGEN`].
///
/// # Errors
/// [`KastenFehler`] wie [`Kastensuche::neu`].
pub fn extreme_im_kasten(
    frage: &GepruefteFrage<'_>,
    belegung: &Belegung,
    kasten: &[Kastengroesse],
) -> Result<Kastenergebnis, KastenFehler> {
    Ok(Kastensuche::neu(frage, belegung, kasten, GRENZE_RECHNUNGEN)?.loese())
}
