//! Rechnen am Ort: Werte lösen und lokale Exponenten bestimmen.
//!
//! Ablauf: Eine [`GepruefteFrage`] und eine [`Belegung`] (bekannte Werte und Startwerte)
//! ergeben einen [`Ort`]. Der Ort garantiert einen endlichen, positiven Wert für jede
//! Größe seines Ausschnitts. [`Ort::loese`] löst die Teile der Frage nacheinander und
//! bestimmt die Exponenten; das Ergebnis ist eine [`Loesung`].
//!
//! **Skalierung.** Positive Größen werden in `u = ln x` geführt, Größen mit Vorzeichen
//! ([`Wertart::MitVorzeichen`]) in `u = x / b` mit der Breite `b` ihres Bereichs. Eine
//! Zeile `links = rechts` nur über positive Größen mit gleichem Vorzeichen beider Seiten
//! wird als `ln(links/rechts) = 0` gerechnet, sonst wird durch die Größenordnung der Seiten
//! geteilt. So arbeiten Größen von 1e-9 bis 1e11 gemeinsam, und die Jacobi-Matrix enthält
//! zwischen positiven Größen direkt die lokalen Exponenten.
//!
//! **Ohne Wert.** `ln`, `sqrt` und nicht ganzzahlige Potenzen negativer Werte, `ln(0)` und
//! Teilen durch null haben keinen Wert. Im Löser verkürzt das den Schritt; scheitert ein
//! Start daran, nennt [`RechenFehler::NichtAuswertbar`] die Blöcke und die Werte ihrer
//! Größen.
//!
//! **Newton je Teil.** Exakte Jacobi-Matrix aus den symbolischen Ableitungen, Schritt
//! durch Halbieren gedämpft, bis der Rest kleiner wird.
//!
//! **Wirkungen** `d u(gesucht) / d u(bekannt)`: je gesuchter Größe eine adjungierte
//! Lösung rückwärts über die Teile (`J_u^T λ = e_gesucht`, dann `-λ^T J_bekannt`). Zwischen
//! positiven Größen ist das der Exponent; die Antwort rechnet die übrigen Formen daraus.
//! Es entsteht nie eine volle Inverse; gelöst werden nur die kleinen Blöcke der Teile.
//!
//! Formeln werden für die innere Schleife in Programme in umgekehrter polnischer
//! Notation übersetzt, die über eine dichte Belegung des Ausschnitts rechnen.

use crate::innen::Innen;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::error::Error;
use std::fmt;

use crate::antwort::{Einfluss, Wirkform};
use crate::ausdruck::{Ausdruck, Extrem, Funktion};
use crate::fall::{Bedingung, Faelle, Fallwahl, Vergleichsart};
use crate::feld::Teilnetz;
use crate::id::{AuswahlId, GroesseId, LaufId};
use crate::kennlinie::{Kennlinie, Segmentwahl};
use crate::modell::{Bereich, Groesse, Punkt, Rand, StaerkePort, Wertart};
use crate::struktur::{GepruefteFrage, Seiten, Teil, UeberbestimmteStelle};
use crate::zusatz::{Blockkennung, Blockname};

mod feldloeser;
mod treppe;
mod umkehr;
#[cfg(test)]
mod vergleich_formeln;
mod weitere;

pub use feldloeser::{
    Einflussgrund, Feldkurve, KNAPPER_BUCKEL, Kennort, Knappesextrem, Nachweisableitung,
    Verlaufsableitung,
};
use treppe::Treppe;
pub use umkehr::Erreichbar;
pub use weitere::{
    Auskunft, Fallnennung, GRENZE_NEBENLOESUNGEN, Nebenloesung, Suchgrenze, TeilNebenloesungen,
    Unvollstaendig,
};

/// Höchstzahl der Newton-Schritte je Teil.
const HOECHSTE_SCHRITTE: usize = 200;
/// Höchstzahl der Halbierungen eines Schritts.
const HOECHSTE_HALBIERUNGEN: usize = 60;
/// Ein Teil gilt als gelöst, wenn jede skalierte Zeile kleiner ist.
const TOLERANZ: f64 = 1e-13;
/// Ein Schritt in `u` wird auf diese Länge begrenzt (Faktor e^3 je Schritt in `ln x`, drei
/// Bereichsbreiten für Größen mit Vorzeichen, die der Bereich ohnehin enger hält). Bei einer
/// Größe mit Vorzeichen ohne Bereich oder mit offener Seite (`..50`) zählt der Schritt bezogen auf
/// `max(1, |u|)`: Sie wächst je Schritt höchstens etwa auf das Vierfache, wie eine positive
/// Größe in `ln x` ([`Ort::schrittmass`]).
const HOECHSTER_SCHRITT: f64 = 3.0;
/// Höchstzahl weiterer Anläufe für einen Teil, der vom ersten Start aus scheitert.
pub const HOECHSTE_ANLAEUFE: u32 = 16;
/// Ein Schritt geht höchstens diesen Anteil des Wegs bis zum Rand eines Bereichs.
const ANTEIL_BIS_RAND: f64 = 0.9;
/// Weitere Anläufe ohne Bereich streuen stufenweise weiter um den ersten Start: je
/// [`ANLAEUFE_JE_STUFE`] Anläufe ±3, ±6, ±12 und ±24 Dekaden (in `ln x`).
const STREUUNG_OHNE_BEREICH: [f64; 4] = [
    3.0 * std::f64::consts::LN_10,
    6.0 * std::f64::consts::LN_10,
    12.0 * std::f64::consts::LN_10,
    24.0 * std::f64::consts::LN_10,
];
/// Anläufe je Stufe der Streuung ohne Bereich.
const ANLAEUFE_JE_STUFE: u32 = HOECHSTE_ANLAEUFE / 4;
/// Basen der Halton-Folge für die weiteren Anläufe, je Unbekannte eines Teils reihum.
const HALTON_BASEN: [u32; 12] = [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37];

/// Woher der Startwert eines Teils kommt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Start {
    /// Alle Unbekannten des Teils hatten einen Wert in der Belegung.
    Belegung,
    /// Mindestens eine Unbekannte startete in der Mitte ihres Bereichs (geometrisches
    /// Mittel für positive Größen, arithmetisches für Größen mit Vorzeichen), keine bei 1.
    Bereichsmitte,
    /// Mindestens eine Unbekannte ohne Wert und ohne Bereich startete bei 1.
    Eins,
    /// Der erste Start scheiterte; gelöst hat der n-te weitere Anlauf (ab 1).
    Anlauf(u32),
    /// Der erste Start scheiterte; gelöst hat der Anlauf, der die Startwerte aus der Belegung
    /// durch den Start ohne Wert ersetzt (Bereichsmitte oder 1), als hätte die Belegung keinen
    /// Wert für diese Unbekannten.
    OhneStartwerte,
}

/// Werte für einige Größen, etwa aus einem Punkt oder einer früheren Lösung.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Belegung {
    werte: HashMap<GroesseId, f64>,
    wahlen: HashMap<AuswahlId, usize>,
    /// Werte von Katalogspalten, die von der gewählten Zeile abweichen.
    katalogwerte: Vec<(GroesseId, f64)>,
}

impl Belegung {
    /// Leere Belegung.
    #[must_use]
    pub fn neu() -> Self {
        Self::default()
    }

    /// Belegung mit den Werten eines Punkts.
    #[must_use]
    pub fn aus_punkt(punkt: &Punkt) -> Self {
        Self {
            werte: punkt.werte().iter().copied().collect(),
            wahlen: punkt.wahlen().iter().copied().collect(),
            katalogwerte: Vec::new(),
        }
    }

    /// Wählt eine Zeile (nach Nummer) einer Auswahl oder ersetzt die Wahl.
    pub fn waehle(&mut self, auswahl: AuswahlId, zeile: usize) {
        self.wahlen.insert(auswahl, zeile);
    }

    /// Gewählte Zeile einer Auswahl.
    #[must_use]
    pub fn wahl(&self, auswahl: AuswahlId) -> Option<usize> {
        self.wahlen.get(&auswahl).copied()
    }

    /// Alle Wahlen, ohne feste Reihenfolge.
    pub fn wahlen(&self) -> impl Iterator<Item = (AuswahlId, usize)> + '_ {
        self.wahlen.iter().map(|(a, z)| (*a, *z))
    }

    /// Lässt die Größe einer Katalogspalte vom Wert der gewählten Zeile abweichen: Die
    /// Spalte liefert `wert`, solange die Belegung gilt. Für eine unsichere Spalte, die im
    /// Kasten um den Zeilenwert läuft ([`crate::kasten::Kastenstelle::in_belegung`]). Ohne
    /// Wirkung für eine Größe, die keine Katalogspalte ist.
    pub fn setze_katalogwert(&mut self, groesse: GroesseId, wert: f64) {
        match self.katalogwerte.iter_mut().find(|(g, _)| *g == groesse) {
            Some((_, alt)) => *alt = wert,
            None => self.katalogwerte.push((groesse, wert)),
        }
    }

    /// Der abweichende Wert einer Katalogspalte, falls gesetzt.
    #[must_use]
    pub fn katalogwert(&self, groesse: GroesseId) -> Option<f64> {
        self.katalogwerte
            .iter()
            .find(|(g, _)| *g == groesse)
            .map(|(_, w)| *w)
    }

    /// Setzt oder ersetzt einen Wert.
    pub fn setze(&mut self, groesse: GroesseId, wert: f64) {
        self.werte.insert(groesse, wert);
    }

    /// Wert einer Größe.
    #[must_use]
    pub fn wert(&self, groesse: GroesseId) -> Option<f64> {
        self.werte.get(&groesse).copied()
    }

    /// Nimmt den Wert einer Größe heraus, etwa damit eine optimierte Größe nur aus dem Raster
    /// startet.
    pub fn entferne(&mut self, groesse: GroesseId) -> Option<f64> {
        self.werte.remove(&groesse)
    }

    /// Alle Werte, ohne feste Reihenfolge.
    pub fn iter(&self) -> impl Iterator<Item = (GroesseId, f64)> + '_ {
        self.werte.iter().map(|(g, w)| (*g, *w))
    }
}

/// Fehler beim Rechnen am Ort.
#[derive(Debug, Clone, PartialEq)]
pub enum RechenFehler {
    /// Eine bekannte Größe des Ausschnitts hat keinen Wert.
    FehlenderWert {
        /// Name der Größe.
        name: String,
    },
    /// Ein Wert ist nicht endlich.
    NichtEndlich {
        /// Name der Größe.
        name: String,
    },
    /// Ein Wert einer positiven Größe ist null oder negativ.
    NichtPositiv {
        /// Name der Größe.
        name: String,
        /// Der Wert.
        wert: f64,
    },
    /// Eine bekannte Größe liegt außerhalb ihres Bereichs.
    AusserhalbBereich {
        /// Name der Größe.
        name: String,
        /// Der Wert.
        wert: f64,
        /// Der Bereich der Größe.
        bereich: Bereich,
    },
    /// Ein Teil scheitert vom ersten Start aus und bei allen weiteren Anläufen.
    KeineLoesung {
        /// Namen der Blöcke des Teils, Zusatzblöcke als solche gekennzeichnet.
        bloecke: Vec<Blockname>,
        /// Zahl der weiteren Anläufe nach dem ersten Start.
        anlaeufe: u32,
        /// Unbekannte des Teils ohne Bereich oder mit offener Seite (`0..`). Für sie hilft
        /// ein geschlossener Bereich oder ein Startwert.
        ohne_bereich: Vec<String>,
        /// Fehler des ersten Starts.
        erster: Box<RechenFehler>,
        /// Alle Anläufe scheiterten an einer singulären Jacobi-Matrix. Dann helfen weder
        /// Bereich noch Startwert: Die Gleichungen des Teils widersprechen sich oder hängen
        /// voneinander ab. `ohne_bereich` ist dann leer.
        immer_singulaer: bool,
        /// Bis wohin ein bekannter Wert lösbar ist; nur von [`Ort::loese_erklaert`] gefüllt.
        erreichbar: Option<Box<Erreichbar>>,
    },
    /// Ein Block des Ausschnitts ist keine Gleichung.
    KeineGleichung {
        /// Name des Blocks.
        block: Blockname,
    },
    /// Formeln eines Teils haben am Startwert keinen Wert (etwa Wurzel oder `ln` einer
    /// negativen Zahl, Teilen durch null) oder keine endliche Ableitung.
    NichtAuswertbar {
        /// Namen der Blöcke ohne Wert, Zusatzblöcke als solche gekennzeichnet.
        bloecke: Vec<Blockname>,
        /// Die Größen dieser Blöcke mit ihrem Wert an der Stelle.
        werte: Vec<(String, f64)>,
    },
    /// Die Jacobi-Matrix eines Teils ist singulär.
    Singulaer {
        /// Namen der Blöcke des Teils, Zusatzblöcke als solche gekennzeichnet.
        bloecke: Vec<Blockname>,
    },
    /// Newton findet für einen Teil keine Lösung.
    KeineKonvergenz {
        /// Namen der Blöcke des Teils, Zusatzblöcke als solche gekennzeichnet.
        bloecke: Vec<Blockname>,
        /// Größter verbliebener skalierter Rest.
        rest: f64,
        /// Unbekannte, deren Bereich den letzten Schritt begrenzt hat, mit dem Rand, auf
        /// den der Schritt zeigte. Nicht leer heißt: Die Lösung liegt womöglich außerhalb.
        am_rand: Vec<(String, Rand)>,
    },
    /// Der Löser springt bis zuletzt zwischen zwei Fällen eines Fallblocks und findet in
    /// keinem eine Lösung: Im einen Fall liegt die Lösung im anderen und umgekehrt.
    Fallsprung {
        /// Name des Fallblocks.
        block: Blockname,
        /// Fall am letzten Stand.
        von: String,
        /// Fall, in den der nächste Schritt führte.
        nach: String,
    },
    /// In einem Fallblock trifft an der Stelle kein Fall zu (ohne `else` etwa oberhalb der
    /// letzten Grenze einer Stufentabelle), oder eine Bedingung hat keinen Wert. Der Block
    /// hat dort keine Gleichung, wie eine Formel ohne Wert; ein weiterer Anlauf kann helfen,
    /// wenn eine Größe der Bedingungen unbekannt ist.
    KeinFall {
        /// Name des Fallblocks.
        block: Blockname,
        /// Die Größen der Bedingungen mit ihrem Wert an der Stelle.
        werte: Vec<(String, f64)>,
        /// Ob der Block einen Fall `else` hat; dann hatte eine Bedingung keinen Wert.
        mit_sonst: bool,
    },
    /// Die Stelle einer Abtastfunktion (`top(S, a)`) liegt außerhalb der Skizze oder in einer
    /// Lücke zwischen ihren Konturen; ein weiterer Anlauf hilft nicht.
    AbtastungAusserhalb(Box<AbtastAusserhalb>),
    /// Zwei Eckpunkte einer abgetasteten Skizze haben nach dem Lösen die Reihenfolge
    /// getauscht: Die Abschnitte der Skizze gelten nur in der gezeichneten Reihenfolge.
    AbtastungVertauscht {
        /// Name der Skizze.
        skizze: String,
        /// Der Punkt, der gezeichnet links (bei `cut_x` unten) lag.
        links: String,
        /// Der Punkt, der gezeichnet rechts (oben) lag und jetzt davor liegt.
        rechts: String,
    },
    /// Ein Bogen eines Wegs wird nach dem Lösen anders durchlaufen als gezeichnet (kleiner
    /// statt großer Bogen): Die Skizze ist umgeklappt.
    AbtastungWeg {
        /// Name der Skizze.
        skizze: String,
        /// Name des Wegs.
        weg: String,
        /// Mittelpunkt des Bogens.
        bogen: String,
        /// Öffnungswinkel an der Zeichnung in Grad.
        gezeichnet: f64,
        /// Öffnungswinkel jetzt in Grad.
        jetzt: f64,
    },
    /// Die Rechnung scheiterte, vermutlich weil eine Laufgröße über die gezeichnete Skizze
    /// hinausreicht, die `top`/`bottom` über ihr abtasten.
    AbtastungVermutet(Box<AbtastVermutet>),
    /// `ray(S, P, phi)`: Nach dem Lösen stimmen die Abschnitte um `P` nicht mehr mit der
    /// Zeichnung überein.
    AbtastungStrahl {
        /// Name der Skizze.
        skizze: String,
        /// Der Punkt, von dem die Strahlen ausgehen.
        punkt: String,
        /// Was nicht mehr stimmt.
        grund: StrahlGrund,
    },
    /// `der(f)` eines Verlaufs mit Fällen, der an der Grenze zweier Fälle springt: Es gibt
    /// dort keine Ableitung.
    AbleitungSprung(Box<AbleitungsSprung>),
    /// Eine bekannte Größe liegt außerhalb einer Kennlinie, die nicht fortgesetzt wird:
    /// die Größe `x`, über der sie steht, außerhalb ihrer Stellen; oder, wenn ein Teil
    /// allein aus der Kennlinie `x` aus `y` bestimmt, die Größe `y` außerhalb ihrer Werte
    /// (kleinster bis größter Stützwert).
    AusserhalbKennlinie {
        /// Name der Kennlinie.
        block: Blockname,
        /// Name der bekannten Größe.
        groesse: String,
        /// Ihr Wert.
        wert: f64,
        /// Untere Grenze: erste Stelle oder kleinster Stützwert.
        von: f64,
        /// Obere Grenze: letzte Stelle oder größter Stützwert.
        bis: f64,
    },
    /// Ein Stärke-Block im Ausschnitt, aber die Frage hat keinen Bezug (siehe
    /// [`crate::Frage::mit_bezug`]) oder ihr Punkt belegt eine Größe des Blocks nicht.
    OhneBezug {
        /// Name des Stärke-Blocks.
        block: Blockname,
        /// Name des Punkts der Frage; `None` ohne Punkt.
        punkt: Option<String>,
        /// Größen des Blocks ohne Wert am Punkt, in der Reihenfolge des Blocks.
        fehlend: Vec<String>,
    },
    /// Eine bekannte Größe mit Wertemenge hat einen Wert außerhalb der Menge.
    NichtInMenge {
        /// Name der Größe.
        name: String,
        /// Der Wert.
        wert: f64,
        /// Der nächste erlaubte Wert darunter, falls es ihn gibt.
        darunter: Option<f64>,
        /// Der nächste erlaubte Wert darüber, falls es ihn gibt.
        darueber: Option<f64>,
    },
    /// Eine Auswahl, die der Ausschnitt braucht, hat keine Wahl.
    WahlFehlt {
        /// Name der Auswahl.
        auswahl: String,
    },
    /// Die gelöste Lage eines Werkzeugs (einer Skizze) hat nicht mehr die gezeichnete
    /// Fläche: Eine Kontur dreht ihren Umlaufsinn oder Kanten kreuzen sich. Kein Wert, die
    /// Stelle ist nicht rechenbar.
    Umgeklappt {
        /// Name des Werkzeugs.
        werkzeug: String,
        /// Was umklappt.
        klappung: crate::werkzeug::Klappung,
    },
    /// Ein Verlauf über einer Laufgröße lässt sich nicht rechnen.
    Verlauf(crate::feld::Verlaufsgrund),
    /// Mit einer anderen Zeile einer fest gewählten Auswahl ist die Frage nicht bestimmt,
    /// etwa weil eine Skizze, die nur diese Zeile braucht, Maße ohne Wert hat.
    ZeileUnbestimmt {
        /// Name der Auswahl.
        auswahl: String,
        /// Name der Zeile.
        zeile: String,
        /// Was der Frage mit dieser Zeile fehlt.
        grund: Box<crate::struktur::StrukturFehler>,
    },
    /// Eine innere Annahme ist verletzt (Fehler im Kern, nicht im Modell).
    Intern(crate::innen::Innen),
}

impl RechenFehler {
    /// Ein innerer Fehler an der Stelle des Aufrufs.
    #[must_use]
    #[track_caller]
    pub fn intern() -> Self {
        Self::Intern(Innen::hier())
    }
}

/// Meldung zu [`RechenFehler::KeineLoesung`].
fn schreibe_keine_loesung(
    f: &mut fmt::Formatter<'_>,
    bloecke: &[Blockname],
    anlaeufe: u32,
    ohne_bereich: &[String],
    erster: &RechenFehler,
    immer_singulaer: bool,
) -> fmt::Result {
    if immer_singulaer {
        return schreibe!(
            f,
            "keine Lösung: am ersten Start und in {anlaeufe} weiteren Anläufen singulär, die Gleichungen widersprechen sich oder hängen voneinander ab, in: {}",
            "no solution: singular at the first start and in {anlaeufe} further attempts, the equations contradict each other or depend on each other, in: {}",
            namen(bloecke)
        );
    }
    if ohne_bereich.is_empty() {
        schreibe!(f, "keine Lösung im Bereich", "no solution within the range")?;
    } else {
        schreibe!(f, "keine Lösung gefunden", "no solution found")?;
    }
    schreibe!(
        f,
        " nach dem ersten Start und {anlaeufe} weiteren Anläufen in: {} ({erster})",
        " after the first start and {anlaeufe} further attempts in: {} ({erster})",
        namen(bloecke)
    )?;
    if !ohne_bereich.is_empty() {
        schreibe!(
            f,
            "; ohne Bereich mit beiden Grenzen sind {}, ein solcher Bereich oder ein \
             Startwert dafür hilft",
            "; without a range with both limits they are {}, such a range or a start value \
             for it helps",
            ohne_bereich.join(", ")
        )?;
    }
    Ok(())
}

/// Meldung zu [`RechenFehler::NichtInMenge`].
fn schreibe_nicht_in_menge(
    f: &mut fmt::Formatter<'_>,
    name: &str,
    wert: f64,
    darunter: Option<f64>,
    darueber: Option<f64>,
) -> fmt::Result {
    schreibe!(
        f,
        "Wert {wert} von \"{name}\" ist kein erlaubter Wert",
        "value {wert} of \"{name}\" is not an allowed value"
    )?;
    match (darunter, darueber) {
        (Some(a), Some(b)) => schreibe!(
            f,
            ", die nächsten sind {a} und {b}",
            ", the nearest are {a} and {b}"
        ),
        (Some(a), None) | (None, Some(a)) => {
            schreibe!(f, ", der nächste ist {a}", ", the nearest is {a}")
        }
        (None, None) => Ok(()),
    }
}

/// Meldung zu [`RechenFehler::OhneBezug`].
fn schreibe_ohne_bezug(
    f: &mut fmt::Formatter<'_>,
    block: &Blockname,
    punkt: Option<&str>,
    fehlend: &[String],
) -> fmt::Result {
    schreibe!(
        f,
        "{block} ist eine Stärke und braucht einen Bezug, ",
        "{block} is a scaling and needs a reference, "
    )?;
    match punkt {
        None => schreibe!(
            f,
            "die Frage hat aber keinen Punkt",
            "but the question has no point"
        ),
        Some(punkt) => schreibe!(
            f,
            "der Punkt \"{punkt}\" belegt {} nicht",
            "the point \"{punkt}\" does not set {}",
            fehlend.join(", ")
        ),
    }
}

/// Inhalt von [`RechenFehler::AbtastungAusserhalb`].
#[derive(Debug, Clone, PartialEq)]
pub struct AbtastAusserhalb {
    /// Die Funktion mit Argumenten, wie sie dasteht.
    pub ausdruck: String,
    /// Name der Skizze.
    pub skizze: String,
    /// Einheit der Skizze.
    pub einheit: String,
    /// Gezeichnete Ausdehnung auf der Laufachse.
    pub von: f64,
    /// Gezeichnete Ausdehnung auf der Laufachse.
    pub bis: f64,
    /// Die Größen der Bedingungen mit ihrem Wert an der Stelle.
    pub werte: Vec<(String, f64)>,
}

/// Warum die Abschnitte von `ray` nach dem Lösen nicht mehr gelten
/// ([`RechenFehler::AbtastungStrahl`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StrahlGrund {
    /// Zwei Grenzen (Ecken oder Tangenten) sind in der Reihenfolge der Winkel um den Punkt
    /// vertauscht.
    Vertauscht {
        /// Die Grenze, die gezeichnet davor lag.
        davor: String,
        /// Die Grenze, die jetzt davor liegt.
        danach: String,
    },
    /// Der Strahl trifft in einem Abschnitt keine Kante mehr oder rückwärts: Der Punkt liegt
    /// nicht mehr in der Fläche.
    AusserhalbDerFlaeche,
    /// Der Punkt liegt jetzt im Kreis (oder Bogen), an den gezeichnet eine Tangente ging.
    ImKreis {
        /// Der Mittelpunkt des Kreises.
        mitte: String,
    },
}

/// Inhalt von [`RechenFehler::AbleitungSprung`]: ein Verlauf mit Fällen springt an einer
/// Grenze, von dem `der` gebraucht wird.
#[derive(Debug, Clone, PartialEq)]
pub struct AbleitungsSprung {
    /// Name des Verlaufs.
    pub verlauf: String,
    /// Die Stelle der Grenze mit der Einheit der Laufgröße.
    pub stelle: String,
    /// Der Wert davor mit der Einheit des Verlaufs.
    pub davor: String,
    /// Der Wert danach.
    pub danach: String,
}

/// Inhalt von [`RechenFehler::AbtastungVermutet`].
#[derive(Debug, Clone, PartialEq)]
pub struct AbtastVermutet {
    /// Der ursprüngliche Fehler der Rechnung.
    pub fehler: RechenFehler,
    /// Name der Laufgröße.
    pub lauf: String,
    /// Ihr Bereich in der Einheit der Skizze (am Zeichnungsstand, ab dem Bezugspunkt gezählt).
    pub lauf_von: f64,
    /// Das obere Ende davon.
    pub lauf_bis: f64,
    /// Name der Skizze.
    pub skizze: String,
    /// Gezeichnete Ausdehnung der Skizze auf der Laufachse, ab dem Bezugspunkt gezählt.
    pub von: f64,
    /// Das obere Ende davon.
    pub bis: f64,
    /// Einheit der Skizze.
    pub einheit: String,
}

/// Meldung zu [`RechenFehler::KeinFall`].
fn schreibe_kein_fall(
    f: &mut fmt::Formatter<'_>,
    block: &Blockname,
    werte: &[(String, f64)],
    mit_sonst: bool,
) -> fmt::Result {
    schreibe!(
        f,
        "in {block} trifft kein Fall zu",
        "no case applies in {block}"
    )?;
    schreibe_werte(f, werte)?;
    if mit_sonst {
        schreibe!(
            f,
            " (eine Bedingung hat keinen Wert)",
            " (a condition has no value)"
        )?;
    }
    Ok(())
}

/// ` bei a = 1, b = 2`, nichts ohne Werte.
fn schreibe_werte(f: &mut fmt::Formatter<'_>, werte: &[(String, f64)]) -> fmt::Result {
    if werte.is_empty() {
        return Ok(());
    }
    let werte: Vec<String> = werte
        .iter()
        .map(|(n, w)| {
            let w = crate::modell::zahl_gekuerzt(*w, 6).unwrap_or_else(|| w.to_string());
            format!("{n} = {w}")
        })
        .collect();
    schreibe!(f, " bei {}", " at {}", werte.join(", "))
}

/// `; am Rand des Bereichs: a unten, b oben`, nichts ohne Größen am Rand.
fn schreibe_am_rand(f: &mut fmt::Formatter<'_>, am_rand: &[(String, Rand)]) -> fmt::Result {
    if am_rand.is_empty() {
        return Ok(());
    }
    let namen: Vec<String> = am_rand
        .iter()
        .map(|(name, rand)| match rand {
            Rand::Unten => formatiere!("{name} unten", "{name} at the bottom"),
            Rand::Oben => formatiere!("{name} oben", "{name} at the top"),
        })
        .collect();
    schreibe!(
        f,
        "; am Rand des Bereichs: {}",
        "; at the edge of the range: {}",
        namen.join(", ")
    )
}

/// Blocknamen für Meldungen, durch Komma getrennt.
fn namen(bloecke: &[Blockname]) -> String {
    bloecke
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

impl fmt::Display for RechenFehler {
    #[expect(
        clippy::too_many_lines,
        reason = "eine Meldung je Fall, in zwei Sprachen"
    )]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FehlenderWert { name } => schreibe!(
                f,
                "Größe \"{name}\" hat keinen Wert; in der Frage unter known angeben oder im Punkt setzen, z. B. {name} = 2[m]",
                "quantity \"{name}\" has no value; give it under known in the question or set it in the point, e.g. {name} = 2[m]"
            ),
            Self::NichtInMenge {
                name,
                wert,
                darunter,
                darueber,
            } => schreibe_nicht_in_menge(f, name, *wert, *darunter, *darueber),
            Self::WahlFehlt { auswahl } => schreibe!(
                f,
                "Variantentabelle \"{auswahl}\" hat keine gewählte Zeile, z. B. known {auswahl} = Zeilenname in der Frage",
                "variant table \"{auswahl}\" has no chosen row, e.g. known {auswahl} = row name in the question"
            ),
            Self::ZeileUnbestimmt {
                auswahl,
                zeile,
                grund,
            } => schreibe!(
                f,
                "mit {auswahl} = {zeile}: {grund}",
                "with {auswahl} = {zeile}: {grund}"
            ),
            Self::NichtEndlich { name } => schreibe!(
                f,
                "Wert von \"{name}\" ist nicht endlich",
                "value of \"{name}\" is not finite"
            ),
            Self::NichtPositiv { name, wert } => schreibe!(
                f,
                "Wert {wert} von \"{name}\" ist nicht positiv: Ein Bereich ab null (`0..`) macht \
                 eine Größe positiv, die Null selbst gehört nicht dazu. Für null und negative \
                 Werte den Bereich von \"{name}\" weglassen oder unter null beginnen lassen",
                "value {wert} of \"{name}\" is not positive: a range from zero (`0..`) makes a \
                 quantity positive, zero itself is not included. For zero and negative values \
                 leave out the range of \"{name}\" or let it start below zero"
            ),
            Self::AusserhalbBereich {
                name,
                wert,
                bereich,
            } => schreibe!(
                f,
                "Wert {wert} von \"{name}\" liegt außerhalb des Bereichs {}; den Wert ändern oder den Bereich in der quantity-Zeile weiter fassen",
                "value {wert} of \"{name}\" is outside the range {}; change the value or widen the range in the quantity line",
                bereich.text(|w| w.to_string())
            ),
            Self::KeineLoesung {
                bloecke,
                anlaeufe,
                ohne_bereich,
                erster,
                immer_singulaer,
                erreichbar,
            } => {
                if let Some(erreichbar) = erreichbar {
                    // Ist das Erreichbare bekannt, hilft weder ein Bereich noch ein Startwert.
                    let kurz = if bloecke.len() > 3 {
                        format!("{}, …", namen(bloecke.get(..3).unwrap_or(bloecke)))
                    } else {
                        namen(bloecke)
                    };
                    return write!(f, "{erreichbar} (in: {kurz})");
                }
                schreibe_keine_loesung(
                    f,
                    bloecke,
                    *anlaeufe,
                    ohne_bereich,
                    erster,
                    *immer_singulaer,
                )
            }
            Self::KeineGleichung { block } => schreibe!(
                f,
                "{block} ist keine Gleichung",
                "{block} is not an equation"
            ),
            Self::OhneBezug {
                block,
                punkt,
                fehlend,
            } => schreibe_ohne_bezug(f, block, punkt.as_deref(), fehlend),
            Self::NichtAuswertbar { bloecke, werte } => {
                schreibe!(
                    f,
                    "Formeln ohne Wert in: {}",
                    "formulas without a value in: {}",
                    namen(bloecke)
                )?;
                schreibe_werte(f, werte)?;
                schreibe!(
                    f,
                    " (z. B. Wurzel oder ln einer negativen Zahl, ln(0), Teilen durch null)",
                    " (e.g. root or ln of a negative number, ln(0), division by zero)"
                )
            }
            Self::Singulaer { bloecke } => {
                schreibe!(
                    f,
                    "Jacobi-Matrix singulär in: {}",
                    "Jacobian matrix singular in: {}",
                    namen(bloecke)
                )
            }
            Self::KeineKonvergenz {
                bloecke,
                rest,
                am_rand,
            } => {
                schreibe!(
                    f,
                    "keine Lösung gefunden (Rest {rest:.1e}) in: {}",
                    "no solution found (residual {rest:.1e}) in: {}",
                    namen(bloecke)
                )?;
                schreibe_am_rand(f, am_rand)
            }
            Self::Fallsprung { block, von, nach } => schreibe!(
                f,
                "keine Lösung in {block}: der Löser springt zwischen den Fällen \"{von}\" und \"{nach}\", die Lösung des einen liegt jeweils im anderen",
                "no solution in {block}: the solver jumps between the cases \"{von}\" and \"{nach}\", the solution of each lies in the other"
            ),
            Self::KeinFall {
                block,
                werte,
                mit_sonst,
            } => schreibe_kein_fall(f, block, werte, *mit_sonst),
            Self::AbtastungWeg {
                skizze,
                weg,
                bogen,
                gezeichnet,
                jetzt,
            } => schreibe!(
                f,
                "der Bogen um {bogen} im Weg {weg} der Skizze {skizze} wird jetzt mit {jetzt:.0}° durchlaufen (gezeichnet {gezeichnet:.0}°): die Skizze ist umgeklappt. Lage eines Punkts mit einer Bedingung festlegen oder die Skizze für diese Maße neu zeichnen",
                "the arc around {bogen} in the path {weg} of sketch {skizze} is now traversed with {jetzt:.0}° (drawn {gezeichnet:.0}°): the sketch has flipped. Fix the position of a point with a condition or redraw the sketch for these dimensions"
            ),
            Self::AbtastungVertauscht {
                skizze,
                links,
                rechts,
            } => schreibe!(
                f,
                "Punkt {rechts} liegt jetzt vor {links}; die Abschnitte der Skizze {skizze} gelten nur in der gezeichneten Reihenfolge (erst {links}, dann {rechts}). Das Maß, das beide vertauscht, enger fassen oder die Skizze für diese Lage neu zeichnen",
                "point {rechts} now lies before {links}; the sections of sketch {skizze} only hold in the drawn order ({links} first, then {rechts}). Limit the dimension that swaps them or redraw the sketch for this position"
            ),
            Self::AbtastungAusserhalb(a) => {
                let AbtastAusserhalb {
                    ausdruck,
                    skizze,
                    einheit,
                    von,
                    bis,
                    werte,
                } = &**a;
                schreibe!(
                    f,
                    "{ausdruck}: die Stelle liegt außerhalb der Skizze {skizze} (gezeichnet von {von} bis {bis} {einheit}) oder in einer Lücke zwischen ihren Konturen",
                    "{ausdruck}: the place lies outside sketch {skizze} (drawn from {von} to {bis} {einheit}) or in a gap between its contours"
                )?;
                schreibe_werte(f, werte)
            }
            Self::AbtastungStrahl {
                skizze,
                punkt,
                grund: StrahlGrund::Vertauscht { davor, danach },
            } => schreibe!(
                f,
                "{danach} liegt jetzt vor {davor} im Umlauf um den Punkt {punkt} der Skizze {skizze}; die Abschnitte von ray gelten nur in der gezeichneten Reihenfolge ({davor} zuerst). Das Maß, das beide vertauscht, enger fassen oder die Skizze für diese Lage neu zeichnen",
                "{danach} now comes before {davor} around the point {punkt} of sketch {skizze}; the sections of ray only hold in the drawn order ({davor} first). Limit the dimension that swaps them or redraw the sketch for this position"
            ),
            Self::AbtastungStrahl {
                skizze,
                punkt,
                grund: StrahlGrund::AusserhalbDerFlaeche,
            } => schreibe!(
                f,
                "Punkt {punkt} liegt nicht mehr in der Fläche der Skizze {skizze} (oder ein Strahl trifft keine Kontur); ray misst nur von innen. Das Maß, das ihn hinausschiebt, enger fassen",
                "point {punkt} no longer lies in the area of sketch {skizze} (or a ray hits no contour); ray measures from inside only. Limit the dimension that pushes it out"
            ),
            Self::AbtastungStrahl {
                skizze,
                punkt,
                grund: StrahlGrund::ImKreis { mitte },
            } => schreibe!(
                f,
                "Punkt {punkt} liegt jetzt im Kreis um {mitte} der Skizze {skizze}; gezeichnet lag er außerhalb, und die Tangenten von {punkt} an diesen Kreis gibt es nicht mehr. Das Maß, das ihn hineinschiebt, enger fassen oder die Skizze für diese Lage neu zeichnen",
                "point {punkt} now lies inside the circle about {mitte} of sketch {skizze}; as drawn it was outside, and the tangents from {punkt} to this circle no longer exist. Limit the dimension that pushes it in or redraw the sketch for this position"
            ),
            Self::AbleitungSprung(sprung) => {
                let AbleitungsSprung {
                    verlauf,
                    stelle,
                    davor,
                    danach,
                } = &**sprung;
                schreibe!(
                    f,
                    "{verlauf} springt bei {stelle} von {davor} auf {danach}; dort gibt es keine Ableitung (der). Der Verlauf muss an der Grenze der Fälle stetig sein, etwa durch eine Skizze, deren Kontur dort keinen Absatz hat",
                    "{verlauf} jumps at {stelle} from {davor} to {danach}; there is no derivative (der) there. The field must be continuous at the boundary of the cases, for example by a sketch whose contour has no step there"
                )
            }
            Self::AbtastungVermutet(a) => {
                let AbtastVermutet {
                    fehler,
                    lauf,
                    lauf_von,
                    lauf_bis,
                    skizze,
                    von,
                    bis,
                    einheit,
                } = &**a;
                write!(f, "{fehler}")?;
                schreibe!(
                    f,
                    " (vermutlich, weil {lauf} von {lauf_von} bis {lauf_bis} {einheit} reicht, die Skizze {skizze} aber nur gezeichnet von {von} bis {bis} {einheit})",
                    " (probably because {lauf} runs from {lauf_von} to {lauf_bis} {einheit}, but the sketch {skizze} is only drawn from {von} to {bis} {einheit})"
                )
            }
            Self::AusserhalbKennlinie {
                block,
                groesse,
                wert,
                von,
                bis,
            } => schreibe!(
                f,
                "{groesse} = {wert} liegt außerhalb der Kennlinie {block}, die von {von} bis {bis} reicht",
                "{groesse} = {wert} lies outside the curve {block}, which reaches from {von} to {bis}"
            ),
            Self::Verlauf(grund) => write!(f, "{grund}"),
            Self::Umgeklappt { werkzeug, klappung } => schreibe!(
                f,
                "Skizze {werkzeug} klappt um: {klappung}",
                "sketch {werkzeug} flips over: {klappung}"
            ),
            Self::Intern(stelle) => schreibe!(
                f,
                "innerer Fehler beim Rechnen: eine Annahme im Programm hielt nicht (an {stelle}). Das liegt an wirknetz, nicht am Modell; bitte mit dem Modell melden",
                "internal error while calculating: an assumption in the program did not hold (at {stelle}). This is a bug in wirknetz, not in the model; please report it with the model"
            ),
        }
    }
}

impl Error for RechenFehler {}

/// Maß, in dem der Löser eine Größe führt: `u = ln x` oder `u = x / breite`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Mass {
    /// Positive Größe, `u = ln x`.
    Log,
    /// Größe mit Vorzeichen, `u = x / breite` mit der Maßbreite ihres Bereichs
    /// ([`crate::Bereich::massbreite`]).
    Linear {
        /// Maßbreite des Bereichs, positiv.
        breite: f64,
    },
}

impl Mass {
    /// Maß einer Größe nach ihrer Wertart. Ohne Bereich hat sie ein Vorzeichen und die
    /// Maßbreite 1 in ihrer Einheit.
    pub(crate) fn von(groesse: Option<&Groesse>) -> Self {
        match groesse.and_then(Groesse::bereich) {
            Some(b) => match b.wertart() {
                Wertart::Positiv => Self::Log,
                Wertart::MitVorzeichen => Self::Linear {
                    breite: b.massbreite(),
                },
            },
            None => Self::Linear { breite: 1.0 },
        }
    }

    /// Die Grenzen eines Bereichs in `u`; eine offene Seite ist unendlich.
    pub(crate) fn grenzen(self, bereich: Bereich) -> (f64, f64) {
        let (unten, oben) = bereich.mit_unendlich();
        (self.u(unten), self.u(oben))
    }

    /// Die Wertart zu diesem Maß.
    pub(crate) fn wertart(self) -> Wertart {
        match self {
            Self::Log => Wertart::Positiv,
            Self::Linear { .. } => Wertart::MitVorzeichen,
        }
    }

    /// `u` zum Wert `x`.
    pub(crate) fn u(self, x: f64) -> f64 {
        match self {
            Self::Log => x.ln(),
            Self::Linear { breite } => x / breite,
        }
    }

    /// Wert `x` zu `u`.
    pub(crate) fn x(self, u: f64) -> f64 {
        match self {
            Self::Log => u.exp(),
            Self::Linear { breite } => u * breite,
        }
    }

    /// `dx / du` am Wert `x`.
    pub(crate) fn dx_du(self, x: f64) -> f64 {
        match self {
            Self::Log => x,
            Self::Linear { breite } => breite,
        }
    }

    /// Wert nach einem Schritt `du` von `x0` aus.
    fn schritt(self, x0: f64, du: f64) -> f64 {
        match self {
            Self::Log => x0 * du.exp(),
            Self::Linear { breite } => x0 + du * breite,
        }
    }

    /// Einheit der Wirkungsform: 1 für `ln x`, die Breite für `x / breite`. Eine Wirkung
    /// `du_z / du_x` wird mit `einheit(z) / einheit(x)` zur Wirkung in ihrer Form.
    pub(crate) fn einheit(self) -> f64 {
        match self {
            Self::Log => 1.0,
            Self::Linear { breite } => breite,
        }
    }
}

/// Ein Befehl eines Programms in umgekehrter polnischer Notation.
#[derive(Debug, Clone, Copy)]
enum Befehl {
    Zahl(f64),
    Wert(usize),
    Neg,
    Add,
    Sub,
    Mul,
    Div,
    Pot,
    Fkt(Funktion),
    Abs,
    Ext(Extrem),
    /// Nimmt `links, rechts, dann, else` und lässt `dann` stehen, wenn `links <= rechts`.
    Zweig,
}

/// Eine übersetzte Formel über die dichte Belegung des Ausschnitts.
#[derive(Debug, Clone)]
struct Programm {
    befehle: Vec<Befehl>,
}

impl Programm {
    fn aus(ausdruck: &Ausdruck, index: &HashMap<GroesseId, usize>) -> Result<Self, RechenFehler> {
        let mut befehle = Vec::new();
        Self::schreibe(ausdruck, index, &mut befehle)?;
        Ok(Self { befehle })
    }

    /// Betragsprogramm: Summe der Beträge aller Summanden, Produkte der Beträge.
    /// Es misst die Größenordnung einer Seite auch dann, wenn ihr Wert null ist
    /// oder sich große Summanden fast aufheben.
    fn betrag(
        ausdruck: &Ausdruck,
        index: &HashMap<GroesseId, usize>,
    ) -> Result<Self, RechenFehler> {
        let mut befehle = Vec::new();
        Self::schreibe_betrag(ausdruck, index, &mut befehle)?;
        Ok(Self { befehle })
    }

    fn schreibe_betrag(
        ausdruck: &Ausdruck,
        index: &HashMap<GroesseId, usize>,
        ziel: &mut Vec<Befehl>,
    ) -> Result<(), RechenFehler> {
        let zwei = |a: &Ausdruck, b: &Ausdruck, befehl, ziel: &mut Vec<Befehl>| {
            Self::schreibe_betrag(a, index, ziel)?;
            Self::schreibe_betrag(b, index, ziel)?;
            ziel.push(befehl);
            Ok(())
        };
        match ausdruck {
            Ausdruck::Zahl(x) => ziel.push(Befehl::Zahl(x.abs())),
            Ausdruck::ZahlMitEinheit { si, .. } => ziel.push(Befehl::Zahl(si.abs())),
            Ausdruck::Pi => ziel.push(Befehl::Zahl(std::f64::consts::PI)),
            Ausdruck::Groesse(_)
            | Ausdruck::Fkt(..)
            | Ausdruck::Extrem(..)
            | Ausdruck::Zweig { .. } => {
                Self::schreibe(ausdruck, index, ziel)?;
                ziel.push(Befehl::Abs);
            }
            Ausdruck::Neg(a) => Self::schreibe_betrag(a, index, ziel)?,
            Ausdruck::Feld(_) => {
                return Err(RechenFehler::Verlauf(
                    crate::feld::Verlaufsgrund::OhneLoeser,
                ));
            }
            Ausdruck::Umgerechnet {
                innen,
                faktor,
                versatz,
            } => {
                Self::schreibe_betrag(innen, index, ziel)?;
                Self::umrechnen(faktor.abs(), versatz.abs(), ziel);
            }
            Ausdruck::Add(a, b) | Ausdruck::Sub(a, b) => zwei(a, b, Befehl::Add, ziel)?,
            Ausdruck::Mul(a, b) => zwei(a, b, Befehl::Mul, ziel)?,
            Ausdruck::Div(a, b) => zwei(a, b, Befehl::Div, ziel)?,
            Ausdruck::Pot(a, b) => {
                // Basis als Betrag, Exponent mit seinem Wert.
                Self::schreibe_betrag(a, index, ziel)?;
                Self::schreibe(b, index, ziel)?;
                ziel.push(Befehl::Pot);
            }
        }
        Ok(())
    }

    /// `faktor * oben + versatz` für den Wert oben auf dem Stapel.
    fn umrechnen(faktor: f64, versatz: f64, ziel: &mut Vec<Befehl>) {
        if (faktor - 1.0).abs() > 4.0 * f64::EPSILON {
            ziel.push(Befehl::Zahl(faktor));
            ziel.push(Befehl::Mul);
        }
        if versatz != 0.0 {
            ziel.push(Befehl::Zahl(versatz));
            ziel.push(Befehl::Add);
        }
    }

    /// Rekursion über den Baum; seine Tiefe ist durch den Leser begrenzt.
    fn schreibe(
        ausdruck: &Ausdruck,
        index: &HashMap<GroesseId, usize>,
        ziel: &mut Vec<Befehl>,
    ) -> Result<(), RechenFehler> {
        let zwei = |a: &Ausdruck, b: &Ausdruck, befehl, ziel: &mut Vec<Befehl>| {
            Self::schreibe(a, index, ziel)?;
            Self::schreibe(b, index, ziel)?;
            ziel.push(befehl);
            Ok(())
        };
        match ausdruck {
            Ausdruck::Zahl(x) => ziel.push(Befehl::Zahl(*x)),
            Ausdruck::ZahlMitEinheit { si, .. } => ziel.push(Befehl::Zahl(*si)),
            Ausdruck::Pi => ziel.push(Befehl::Zahl(std::f64::consts::PI)),
            Ausdruck::Groesse(g) => {
                ziel.push(Befehl::Wert(*index.get(g).ok_or(RechenFehler::intern())?));
            }
            Ausdruck::Feld(_) => {
                return Err(RechenFehler::Verlauf(
                    crate::feld::Verlaufsgrund::OhneLoeser,
                ));
            }
            Ausdruck::Neg(a) => {
                Self::schreibe(a, index, ziel)?;
                ziel.push(Befehl::Neg);
            }
            Ausdruck::Umgerechnet {
                innen,
                faktor,
                versatz,
            } => {
                Self::schreibe(innen, index, ziel)?;
                Self::umrechnen(*faktor, *versatz, ziel);
            }
            Ausdruck::Add(a, b) => zwei(a, b, Befehl::Add, ziel)?,
            Ausdruck::Sub(a, b) => zwei(a, b, Befehl::Sub, ziel)?,
            Ausdruck::Mul(a, b) => zwei(a, b, Befehl::Mul, ziel)?,
            Ausdruck::Div(a, b) => zwei(a, b, Befehl::Div, ziel)?,
            Ausdruck::Pot(a, b) => zwei(a, b, Befehl::Pot, ziel)?,
            Ausdruck::Fkt(f, a) => {
                Self::schreibe(a, index, ziel)?;
                ziel.push(Befehl::Fkt(*f));
            }
            Ausdruck::Extrem(e, a, b) => zwei(a, b, Befehl::Ext(*e), ziel)?,
            Ausdruck::Zweig {
                links,
                rechts,
                dann,
                sonst,
            } => {
                for teil in [links, rechts, dann, sonst] {
                    Self::schreibe(teil, index, ziel)?;
                }
                ziel.push(Befehl::Zweig);
            }
        }
        Ok(())
    }

    /// Wert über die dichte Belegung; `stapel` wird wiederverwendet.
    fn wert(&self, werte: &[f64], stapel: &mut Vec<f64>) -> Option<f64> {
        stapel.clear();
        for befehl in &self.befehle {
            let neu = match *befehl {
                Befehl::Zahl(x) => x,
                Befehl::Wert(i) => *werte.get(i)?,
                Befehl::Neg => -stapel.pop()?,
                Befehl::Abs => stapel.pop()?.abs(),
                Befehl::Fkt(f) => f.wert(stapel.pop()?),
                Befehl::Zweig => {
                    let sonst = stapel.pop()?;
                    let dann = stapel.pop()?;
                    let rechts = stapel.pop()?;
                    let links = stapel.pop()?;
                    if links <= rechts { dann } else { sonst }
                }
                Befehl::Add
                | Befehl::Sub
                | Befehl::Mul
                | Befehl::Div
                | Befehl::Pot
                | Befehl::Ext(_) => {
                    let b = stapel.pop()?;
                    let a = stapel.pop()?;
                    match *befehl {
                        Befehl::Add => a + b,
                        Befehl::Sub => a - b,
                        Befehl::Mul => a * b,
                        Befehl::Div => a / b,
                        Befehl::Pot => a.powf(b),
                        Befehl::Ext(e) => e.wert(a, b),
                        Befehl::Zahl(_)
                        | Befehl::Wert(_)
                        | Befehl::Neg
                        | Befehl::Fkt(_)
                        | Befehl::Abs
                        | Befehl::Zweig => {
                            return None;
                        }
                    }
                }
            };
            stapel.push(neu);
        }
        let ergebnis = stapel.pop()?;
        stapel.is_empty().then_some(ergebnis)
    }
}

/// Ein Block des Ausschnitts, übersetzt: eine Gleichung oder ein Fallblock.
#[derive(Debug, Clone)]
enum Zeile {
    Gleichung(Gleichungszeile),
    Faelle(Fallzeile),
    Kennlinie(Kennlinienzeile),
}

/// Eine Kennlinie, übersetzt: im Segment `k` an der Stelle `x` gilt
/// `y = y_k + m_k (x - x_k)`. Außerhalb der Stellen hat die Zeile keinen Wert.
#[derive(Debug, Clone)]
struct Kennlinienzeile {
    kennlinie: Kennlinie,
    /// Dichter Index und Maß von `y` und `x`.
    y: (usize, Mass),
    x: (usize, Mass),
    /// Eine der beiden Größen hat ein Vorzeichen, siehe [`Gleichungszeile::vorzeichen`].
    vorzeichen: bool,
}

/// Werte einer Kennlinienzeile an einem Stand: `y`, `f(x)`, Beträge der Summanden beider
/// Seiten und die Steigung.
struct Kennlinienseiten {
    links: f64,
    rechts: f64,
    betrag_links: f64,
    betrag_rechts: f64,
    steigung: f64,
}

impl Kennlinienzeile {
    fn x_wert(&self, werte: &[f64]) -> Option<f64> {
        werte.get(self.x.0).copied()
    }

    /// Segment am Stand; `None` außerhalb der Stellen.
    fn segment(&self, werte: &[f64]) -> Option<usize> {
        self.kennlinie.segment(self.x_wert(werte)?)
    }

    fn seiten(&self, werte: &[f64]) -> Option<Kennlinienseiten> {
        let x = self.x_wert(werte)?;
        let y = *werte.get(self.y.0)?;
        let segment = self.kennlinie.segment(x)?;
        let ((x0, y0), _) = self.kennlinie.enden(segment)?;
        let steigung = self.kennlinie.steigung(segment)?;
        let anstieg = steigung * (x - x0);
        Some(Kennlinienseiten {
            links: y,
            rechts: y0 + anstieg,
            betrag_links: y.abs(),
            betrag_rechts: y0.abs() + anstieg.abs(),
            steigung,
        })
    }

    fn rest(&self, werte: &[f64]) -> Option<Rest> {
        let s = self.seiten(werte)?;
        Rest::aus(
            s.links,
            s.rechts,
            s.betrag_links,
            s.betrag_rechts,
            self.vorzeichen,
        )
    }

    fn fester_rest(&self, werte: &[f64], skala: f64) -> Option<f64> {
        let s = self.seiten(werte)?;
        let wert = (s.links - s.rechts) / skala;
        wert.is_finite().then_some(wert)
    }

    fn u_ableitungen(&self, werte: &[f64], rest: &Rest) -> Option<Vec<(usize, f64)>> {
        let s = self.seiten(werte)?;
        let (iy, my) = self.y;
        let (ix, mx) = self.x;
        Some(vec![
            (iy, rest.u_ableitung(my.dx_du(*werte.get(iy)?), 1.0, 0.0)?),
            (
                ix,
                rest.u_ableitung(mx.dx_du(*werte.get(ix)?), 0.0, s.steigung)?,
            ),
        ])
    }
}

/// Ein Fallblock, übersetzt. Der Fall wird an jedem Stand aus den Werten bestimmt.
#[derive(Debug, Clone)]
struct Fallzeile {
    faelle: Vec<Fallprogramm>,
    /// Alle Größen des Blocks (dichter Index), für Meldungen.
    groessen: Vec<usize>,
    /// Größen der Bedingungen (dichter Index), für die Meldung, dass kein Fall zutrifft.
    bedingung: Vec<usize>,
    /// Der letzte Fall ist `else`.
    mit_sonst: bool,
}

/// Ein Fall: ob seine Wahlen am Ort zutreffen, Vergleiche der Bedingung (leer für `else`)
/// und die Gleichung.
#[derive(Debug, Clone)]
struct Fallprogramm {
    wahl_trifft: bool,
    vergleiche: Vec<(Programm, Vergleichsart, Programm)>,
    /// Die Gleichung; `None`, wenn die Wahlen nicht zutreffen.
    zeile: Option<Gleichungszeile>,
}

impl Fallzeile {
    /// Nummer des ersten zutreffenden Falls; `None`, wenn keiner zutrifft oder eine
    /// Bedingung keinen Wert hat. Ein Vergleich mit `NaN` trifft nicht zu.
    fn aktiv(&self, werte: &[f64], stapel: &mut Vec<f64>) -> Option<usize> {
        'faelle: for (nummer, fall) in self.faelle.iter().enumerate() {
            if !fall.wahl_trifft {
                continue;
            }
            for (links, art, rechts) in &fall.vergleiche {
                let l = links.wert(werte, stapel)?;
                let r = rechts.wert(werte, stapel)?;
                if !art.gilt(l, r) {
                    continue 'faelle;
                }
            }
            return Some(nummer);
        }
        None
    }
}

thread_local! {
    static LOESUNGEN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Wie oft [`Ort::loese`] in diesem Thread aufgerufen wurde. Nur für Messungen und Tests,
/// etwa dass eine Antwort keine weitere Lösung auslöst; nicht Teil der Schnittstelle.
#[doc(hidden)]
#[must_use]
pub fn loesungen_im_thread() -> u64 {
    LOESUNGEN.with(std::cell::Cell::get)
}

/// Woraus eine Zeile an einem Stand rechnet.
enum Geltend<'z> {
    Gleichung(&'z Gleichungszeile),
    Kennlinie(&'z Kennlinienzeile),
}

impl Zeile {
    /// Was an diesem Stand gilt: die Gleichung selbst, die des aktiven Falls oder die
    /// Kennlinie. `None`, wenn kein Fall zutrifft; das wirkt wie eine Formel ohne Wert.
    fn geltend(&self, werte: &[f64], stapel: &mut Vec<f64>) -> Option<Geltend<'_>> {
        match self {
            Self::Gleichung(zeile) => Some(Geltend::Gleichung(zeile)),
            Self::Faelle(faelle) => faelle
                .faelle
                .get(faelle.aktiv(werte, stapel)?)
                .and_then(|f| f.zeile.as_ref())
                .map(Geltend::Gleichung),
            Self::Kennlinie(zeile) => Some(Geltend::Kennlinie(zeile)),
        }
    }

    fn rest(&self, werte: &[f64], stapel: &mut Vec<f64>) -> Option<Rest> {
        match self.geltend(werte, stapel)? {
            Geltend::Gleichung(zeile) => zeile.rest(werte, stapel),
            Geltend::Kennlinie(zeile) => zeile.rest(werte),
        }
    }

    fn fester_rest(&self, werte: &[f64], skala: f64, stapel: &mut Vec<f64>) -> Option<f64> {
        match self.geltend(werte, stapel)? {
            Geltend::Gleichung(zeile) => zeile.fester_rest(werte, skala, stapel),
            Geltend::Kennlinie(zeile) => zeile.fester_rest(werte, skala),
        }
    }

    fn u_ableitungen(
        &self,
        werte: &[f64],
        rest: &Rest,
        stapel: &mut Vec<f64>,
    ) -> Option<Vec<(usize, f64)>> {
        match self.geltend(werte, stapel)? {
            Geltend::Gleichung(zeile) => zeile.u_ableitungen(werte, rest, stapel),
            Geltend::Kennlinie(zeile) => zeile.u_ableitungen(werte, rest),
        }
    }

    /// Alle Größen der Zeile (dichter Index), für Meldungen.
    fn groessen(&self) -> Vec<usize> {
        match self {
            Self::Gleichung(zeile) => zeile.ableitungen.iter().map(|(i, ..)| *i).collect(),
            Self::Faelle(faelle) => faelle.groessen.clone(),
            Self::Kennlinie(zeile) => vec![zeile.y.0, zeile.x.0],
        }
    }

    /// Der aktive Fall eines Fallblocks; `None` für andere Zeilen oder wenn keiner zutrifft.
    fn fall(&self, werte: &[f64], stapel: &mut Vec<f64>) -> Option<usize> {
        match self {
            Self::Gleichung(_) | Self::Kennlinie(_) => None,
            Self::Faelle(faelle) => faelle.aktiv(werte, stapel),
        }
    }

    fn ist_fallblock(&self) -> bool {
        match self {
            Self::Gleichung(_) | Self::Kennlinie(_) => false,
            Self::Faelle(_) => true,
        }
    }
}

/// Beobachtet die Fälle der Fallblöcke eines Teils während Newton, um ein Springen
/// zwischen Fällen zu erkennen. Ohne Fallblock tut sie nichts.
struct Fallbeobachtung {
    mit_faellen: bool,
    /// Aktiver Fall je Zeile am letzten angenommenen Stand (`None` für Gleichungen).
    faelle: Vec<Option<usize>>,
    /// Fälle am ersten Versuch des laufenden Schritts.
    erster_versuch: Option<Vec<Option<usize>>>,
    /// Wechsel angenommener Schritte: (Zeile, von, nach).
    wechsel: Vec<(usize, usize, usize)>,
}

/// Aktiver Fall jeder Zeile (`None` für Gleichungen).
fn faelle_am_stand(zeilen: &[Zeile], werte: &[f64], stapel: &mut Vec<f64>) -> Vec<Option<usize>> {
    zeilen.iter().map(|z| z.fall(werte, stapel)).collect()
}

impl Fallbeobachtung {
    fn neu(zeilen: &[Zeile], werte: &[f64], stapel: &mut Vec<f64>) -> Self {
        let mit_faellen = zeilen.iter().any(Zeile::ist_fallblock);
        Self {
            mit_faellen,
            faelle: if mit_faellen {
                faelle_am_stand(zeilen, werte, stapel)
            } else {
                Vec::new()
            },
            erster_versuch: None,
            wechsel: Vec::new(),
        }
    }

    fn neuer_schritt(&mut self) {
        self.erster_versuch = None;
    }

    /// Merkt sich die Fälle am ersten Versuch eines Schritts.
    fn versuch(&mut self, zeilen: &[Zeile], werte: &[f64], stapel: &mut Vec<f64>) {
        if self.mit_faellen && self.erster_versuch.is_none() {
            self.erster_versuch = Some(faelle_am_stand(zeilen, werte, stapel));
        }
    }

    /// Zählt die Wechsel eines angenommenen Schritts.
    fn angenommen(&mut self, zeilen: &[Zeile], werte: &[f64], stapel: &mut Vec<f64>) {
        if !self.mit_faellen {
            return;
        }
        let jetzt = faelle_am_stand(zeilen, werte, stapel);
        for (z, (alt, neu)) in self.faelle.iter().zip(&jetzt).enumerate() {
            if let (Some(a), Some(n)) = (alt, neu)
                && a != n
            {
                self.wechsel.push((z, *a, *n));
            }
        }
        self.faelle = jetzt;
    }

    /// Ein Fallblock, dessen Fall am ersten Versuch des letzten Schritts ein anderer war.
    fn sprung_im_versuch(&self) -> Option<(usize, usize, usize)> {
        let versuch = self.erster_versuch.as_ref()?;
        self.faelle
            .iter()
            .zip(versuch)
            .enumerate()
            .find_map(|(z, paar)| match paar {
                (Some(von), Some(nach)) if von != nach => Some((z, *von, *nach)),
                _ => None,
            })
    }

    /// Ein Fallblock, der mehr als einmal den Fall wechselte, mit seinem letzten Wechsel.
    fn sprung_im_verlauf(&self) -> Option<(usize, usize, usize)> {
        let &(z, von, nach) = self.wechsel.last()?;
        (self.wechsel.iter().filter(|(w, ..)| *w == z).count() > 1).then_some((z, von, nach))
    }
}

/// Eine Gleichung des Ausschnitts, übersetzt.
#[derive(Debug, Clone)]
struct Gleichungszeile {
    links: Programm,
    rechts: Programm,
    /// Größenordnung der Seiten (Beträge der Summanden), siehe [`Programm::betrag`].
    betrag_links: Programm,
    betrag_rechts: Programm,
    /// Ableitungen von `links` und `rechts` nach jeder Größe der Zeile (dichter Index, Maß).
    ableitungen: Vec<(usize, Mass, Programm, Programm)>,
    /// Eine Größe der Zeile hat ein Vorzeichen: Die Zeile wird immer in der Form
    /// [`Form::Skaliert`] gerechnet, denn ihre Seiten dürfen null werden und das Vorzeichen
    /// wechseln, ohne dass die Form springt.
    vorzeichen: bool,
}

/// Form, in der eine Zeile an einer Belegung gerechnet wird.
#[derive(Debug, Clone, Copy)]
enum Form {
    /// Nur positive Größen, beide Seiten mit gleichem Vorzeichen: Rest `ln(links / rechts)`.
    /// Gut skaliert über viele Größenordnungen, für Produkte und Potenzen linear in `ln x`.
    Log { links: f64, rechts: f64 },
    /// Sonst: Rest `(links - rechts) / skala`, `skala` aus den Beträgen der Summanden
    /// beider Seiten. Sie sättigt nicht, wenn eine Seite null oder fast null ist.
    Skaliert { skala: f64 },
}

/// Rest einer Zeile an einer Belegung.
#[derive(Debug, Clone, Copy)]
struct Rest {
    wert: f64,
    form: Form,
    /// Zeilenskala am Punkt des Rests: `max(|links|, |rechts|, Beträge der Summanden)`.
    /// Sie wird innerhalb eines Newton-Schritts festgehalten, siehe [`Zeile::fester_rest`].
    skala: f64,
    /// `links - rechts` am Punkt des Rests.
    differenz: f64,
    /// Rundungsrauschen des Rests: unter diesem Betrag ist er nicht mehr sicher von null
    /// zu unterscheiden (etwa bei der Differenz großer Zahlen).
    rauschen: f64,
}

/// Kleinste Skala eines Rests; Werte darunter (Wurzel des kleinsten normalen `f64`, etwa
/// 1.5e-154) sind für den Rest null.
const KLEINSTE_SKALA: f64 = 1.491_668_146_240_041_3e-154;

impl Rest {
    /// Rest aus beiden Seiten `l`, `r` und den Beträgen ihrer Summanden `bl`, `br`; mit
    /// `vorzeichen` immer in der Form [`Form::Skaliert`].
    fn aus(l: f64, r: f64, bl: f64, br: f64, vorzeichen: bool) -> Option<Self> {
        let quotient = l / r;
        let groesste = bl.max(br).max(l.abs()).max(r.abs());
        // Unter KLEINSTE_SKALA gelten beide Seiten als null: Eine so kleine Skala ließe die
        // Ableitungen `dl / skala` unendlich werden, etwa wenn Newton `y = 0` bis auf
        // 1e-309 trifft, und die Zeile hieße dann fälschlich „ohne Wert“.
        let skala = if groesste >= KLEINSTE_SKALA {
            groesste
        } else {
            1.0
        };
        let differenz = l - r;
        let rest = if !vorzeichen && quotient > 0.0 && quotient.is_finite() {
            Self {
                wert: quotient.ln(),
                form: Form::Log {
                    links: l,
                    rechts: r,
                },
                skala,
                differenz,
                rauschen: f64::EPSILON * (bl / l.abs() + br / r.abs()),
            }
        } else {
            Self {
                wert: differenz / skala,
                form: Form::Skaliert { skala },
                skala,
                differenz,
                rauschen: f64::EPSILON * (bl + br) / skala,
            }
        };
        (rest.wert.is_finite() && rest.rauschen.is_finite()).then_some(rest)
    }

    /// Ableitung des Rests nach `u` einer Größe aus `dx/du` und den Ableitungen beider
    /// Seiten nach ihr.
    fn u_ableitung(&self, dx_du: f64, dl: f64, dr: f64) -> Option<f64> {
        let d = match self.form {
            Form::Log { links, rechts } => dx_du * (dl / links - dr / rechts),
            Form::Skaliert { skala } => dx_du * (dl - dr) / skala,
        };
        d.is_finite().then_some(d)
    }
}

impl Gleichungszeile {
    fn rest(&self, werte: &[f64], stapel: &mut Vec<f64>) -> Option<Rest> {
        let l = self.links.wert(werte, stapel)?;
        let r = self.rechts.wert(werte, stapel)?;
        let bl = self.betrag_links.wert(werte, stapel)?;
        let br = self.betrag_rechts.wert(werte, stapel)?;
        Rest::aus(l, r, bl, br, self.vorzeichen)
    }

    /// `links - rechts` an einem neuen Punkt, geteilt durch die festgehaltene Skala `skala`
    /// eines früheren Punkts. Damit vergleicht die Schrittweitenregel alten und neuen Rest
    /// mit demselben Maß; eine mitwandernde Skala ließe richtige Schritte wie Stillstand
    /// aussehen, solange ein Summand dominiert.
    fn fester_rest(&self, werte: &[f64], skala: f64, stapel: &mut Vec<f64>) -> Option<f64> {
        let l = self.links.wert(werte, stapel)?;
        let r = self.rechts.wert(werte, stapel)?;
        let wert = (l - r) / skala;
        wert.is_finite().then_some(wert)
    }

    /// Ableitungen des Rests nach `u` jeder Größe, in der Form von `rest`.
    fn u_ableitungen(
        &self,
        werte: &[f64],
        rest: &Rest,
        stapel: &mut Vec<f64>,
    ) -> Option<Vec<(usize, f64)>> {
        self.ableitungen
            .iter()
            .map(|(i, mass, dl, dr)| {
                let dx_du = mass.dx_du(*werte.get(*i)?);
                let dl = dl.wert(werte, stapel)?;
                let dr = dr.wert(werte, stapel)?;
                Some((*i, rest.u_ableitung(dx_du, dl, dr)?))
            })
            .collect()
    }
}

/// Gelöste Verläufe einer Lösung als Start für die nächste ([`Loesung::vorlage`],
/// [`Ort::mit_vorlage`]).
#[derive(Debug, Clone)]
pub struct Vorlage {
    gitter: std::sync::Arc<HashMap<Teilnetz, feldloeser::Gitterloesung>>,
    /// Werte aller Größen der Lösung.
    werte: std::sync::Arc<HashMap<GroesseId, f64>>,
}

/// Ein Ort: eine geprüfte Frage mit einem endlichen Wert für jede Größe ihres Ausschnitts
/// (bekannte Werte und Startwerte der Unbekannten), positiv für positive Größen.
#[derive(Debug, Clone)]
pub struct Ort<'f, 'm> {
    frage: &'f GepruefteFrage<'m>,
    groessen: Vec<GroesseId>,
    index: HashMap<GroesseId, usize>,
    werte: Vec<f64>,
    /// Maß jeder Größe.
    masse: Vec<Mass>,
    /// Bereich jeder Größe in `u`, falls angegeben.
    grenzen: Vec<Option<(f64, f64)>>,
    /// Herkunft des Startwerts jeder Größe (bekannte: `Belegung`).
    herkunft: Vec<Start>,
    /// Je Unbekannte mit Startwert aus der Belegung der Start ohne Wert (Mitte des Bereichs oder 1).
    ohne_start: Vec<Option<f64>>,
    /// Gewählte Zeile jeder Auswahl des Ausschnitts.
    wahlen: Vec<(AuswahlId, usize)>,
    /// Abweichende Werte von Katalogspalten ([`Belegung::setze_katalogwert`]).
    katalogwerte: Vec<(GroesseId, f64)>,
    /// Gelöste Gitter der Verläufe je Laufgröße.
    gitter: HashMap<Teilnetz, feldloeser::Gitterloesung>,
    /// Die übersetzten Verläufe der Frage, sobald gelöst wird.
    feld: Option<std::sync::Arc<feldloeser::Feldrechnung>>,
    /// Gelöste Gitter einer vorigen Lösung als Start ([`Ort::mit_vorlage`]).
    vorlage: Option<std::sync::Arc<HashMap<Teilnetz, feldloeser::Gitterloesung>>>,
    /// Ohne Einfluss der Verläufe lösen ([`Ort::ohne_einfluss`]).
    ohne_einfluss: bool,
}

impl<'f, 'm> Ort<'f, 'm> {
    /// Prüft die Belegung gegen den Ausschnitt der Frage.
    ///
    /// Bekannte Größen brauchen einen Wert in ihrem Bereich. Für Unbekannte ist die
    /// Belegung ein Startwert und darf fehlen; dann startet die Größe in der Mitte ihres
    /// Bereichs (siehe [`crate::Bereich::mitte`]), ohne Bereich bei 1. Ein Startwert außerhalb
    /// des Bereichs wird auf den nächsten Rand gesetzt. Null und negative Werte sind nur für
    /// Größen mit Vorzeichen erlaubt.
    ///
    /// # Errors
    /// [`RechenFehler::FehlenderWert`] für eine bekannte Größe ohne Wert,
    /// [`RechenFehler::AusserhalbBereich`] für eine bekannte Größe außerhalb ihres Bereichs,
    /// [`RechenFehler::NichtEndlich`] oder [`RechenFehler::NichtPositiv`] für einen
    /// unbrauchbaren Wert.
    #[expect(
        clippy::too_many_lines,
        reason = "Werte, Maße, Grenzen und Wahlen des Orts in einem Durchgang"
    )]
    pub fn neu(frage: &'f GepruefteFrage<'m>, belegung: &Belegung) -> Result<Self, RechenFehler> {
        let modell = frage;
        let anzahl_bekannt = frage.bekannt_im_ausschnitt().len();
        let groessen: Vec<GroesseId> = frage.groessen_im_ausschnitt().collect();
        let mut werte = Vec::with_capacity(groessen.len());
        let mut masse = Vec::with_capacity(groessen.len());
        let mut grenzen = Vec::with_capacity(groessen.len());
        let mut herkunft = Vec::with_capacity(groessen.len());
        let mut ohne_start = Vec::with_capacity(groessen.len());
        for (position, &g) in groessen.iter().enumerate() {
            let name = || modell.name_oder_kennung(g);
            let groesse = modell.groesse(g);
            let bereich = groesse.and_then(Groesse::bereich);
            // Freie Werte eines Verlaufs (Zustände am Anfang, Sprunghöhen) haben ein Vorzeichen.
            let mass = if modell.modell().feldsystem().freiheit(g).is_some() {
                Mass::Linear { breite: 1.0 }
            } else {
                Mass::von(groesse)
            };
            let pruefe = |wert: f64| {
                if !wert.is_finite() {
                    return Err(RechenFehler::NichtEndlich { name: name() });
                }
                if wert <= 0.0 && mass == Mass::Log {
                    return Err(RechenFehler::NichtPositiv { name: name(), wert });
                }
                Ok(wert)
            };
            let (wert, start) = if position < anzahl_bekannt {
                let wert = pruefe(
                    belegung
                        .wert(g)
                        .ok_or_else(|| RechenFehler::FehlenderWert { name: name() })?,
                )?;
                if let Some(b) = bereich
                    && !b.enthaelt(wert)
                {
                    return Err(RechenFehler::AusserhalbBereich {
                        name: name(),
                        wert,
                        bereich: b,
                    });
                }
                if let Some(menge) = groesse.map(Groesse::wertemenge)
                    && !menge.ist_stetig()
                    && menge.trifft(wert, bereich).is_none()
                {
                    let (darunter, darueber) = menge.nachbarn(wert, bereich);
                    return Err(RechenFehler::NichtInMenge {
                        name: name(),
                        wert,
                        darunter,
                        darueber,
                    });
                }
                ohne_start.push(None);
                (wert, Start::Belegung)
            } else {
                // Ohne Wert startet die innere Größe eines Werkzeugs in der Zeichenlage.
                let wert = belegung
                    .wert(g)
                    .or_else(|| groesse.and_then(Groesse::start));
                ohne_start.push(wert.map(|_| bereich.map_or(1.0, |b| b.mitte())));
                match (wert, bereich) {
                    (Some(wert), Some(b)) => (b.begrenze(pruefe(wert)?), Start::Belegung),
                    (Some(wert), None) => (pruefe(wert)?, Start::Belegung),
                    (None, Some(b)) => (b.mitte(), Start::Bereichsmitte),
                    (None, None) => (1.0, Start::Eins),
                }
            };
            werte.push(wert);
            masse.push(mass);
            grenzen.push(bereich.map(|b| mass.grenzen(b)));
            herkunft.push(start);
        }
        let index = groessen.iter().enumerate().map(|(i, g)| (*g, i)).collect();
        let wahlen = frage
            .auswahlen_im_ausschnitt()
            .into_iter()
            .map(|a| {
                belegung
                    .wahl(a)
                    .map(|z| (a, z))
                    .ok_or_else(|| RechenFehler::WahlFehlt {
                        auswahl: modell.modell().auswahlname_oder_kennung(a),
                    })
            })
            .collect::<Result<Vec<(AuswahlId, usize)>, _>>()?;
        let wahlen = modell.modell().mit_abgeleiteten(&wahlen); // samt Tabellenspalten
        // Schließt eine feste Wahl Fälle aus, ist die Frage nur für ihre Zeile gebaut.
        if wahlen.iter().any(|&(a, z)| !frage.gilt_mit_wahl(a, z)) {
            return Err(RechenFehler::intern());
        }
        Ok(Self {
            frage,
            groessen,
            index,
            werte,
            masse,
            grenzen,
            herkunft,
            ohne_start,
            wahlen,
            katalogwerte: belegung.katalogwerte.clone(),
            gitter: HashMap::new(),
            feld: None,
            vorlage: None,
            ohne_einfluss: false,
        })
    }

    /// Die Frage dieses Orts.
    #[must_use]
    pub fn frage(&self) -> &'f GepruefteFrage<'m> {
        self.frage
    }

    /// Wert einer Größe des Ausschnitts.
    #[must_use]
    pub fn wert(&self, groesse: GroesseId) -> Option<f64> {
        self.index
            .get(&groesse)
            .and_then(|i| self.werte.get(*i))
            .copied()
    }

    /// Alle Werte des Ausschnitts als Belegung, etwa als Startwerte einer weiteren Frage.
    /// Abweichende Katalogwerte ([`Belegung::setze_katalogwert`]) gehen nicht mit.
    #[must_use]
    pub fn belegung(&self) -> Belegung {
        Belegung {
            werte: self
                .groessen
                .iter()
                .copied()
                .zip(self.werte.iter().copied())
                .collect(),
            wahlen: self.wahlen.iter().copied().collect(),
            katalogwerte: Vec::new(),
        }
    }

    /// Gewählte Zeile einer Auswahl des Ausschnitts.
    #[must_use]
    pub fn wahl(&self, auswahl: AuswahlId) -> Option<usize> {
        self.wahlen
            .iter()
            .find(|(a, _)| *a == auswahl)
            .map(|(_, z)| *z)
    }

    /// Gewählte Zeile jeder Auswahl des Ausschnitts.
    #[must_use]
    pub fn wahlen(&self) -> &[(AuswahlId, usize)] {
        &self.wahlen
    }

    /// Prüft die gelöste Lage jedes Werkzeugs, dessen innere Größen im Ausschnitt liegen.
    fn pruefe_werkzeuge(&self) -> Result<(), RechenFehler> {
        let modell = self.frage.modell();
        for eintrag in modell.werkzeuge() {
            let wert = |g: GroesseId| self.index.get(&g).and_then(|&i| self.werte.get(i)).copied();
            if let Err(klappung) = eintrag.block.pruefe_loesung(eintrag, &wert) {
                return Err(RechenFehler::Umgeklappt {
                    werkzeug: eintrag.kopf.name.clone(),
                    klappung,
                });
            }
        }
        Ok(())
    }

    /// Für einen ast-treuen Teil (ein Werkzeug): Findet Newton keine Lösung, nennt der
    /// Fehler nur die Blöcke, die am letzten Stand verletzt bleiben, der größte Rest zuerst.
    /// Das ist die Bedingung, an der die Zeichnung scheitert.
    fn verletzt_bleibt(&self, teil: &Teil, zeilen: &[Zeile], fehler: RechenFehler) -> RechenFehler {
        let RechenFehler::KeineKonvergenz {
            bloecke,
            rest,
            am_rand,
        } = fehler
        else {
            return fehler;
        };
        let mut stapel = Vec::new();
        let mut verletzt: Vec<(f64, Blockname)> = teil
            .bloecke()
            .zip(zeilen)
            .filter_map(|(b, z)| {
                let r = z.rest(&self.werte, &mut stapel)?;
                let gross = r.wert.abs() >= (1e3 * TOLERANZ).max(64.0 * r.rauschen);
                gross.then(|| (r.wert.abs(), self.frage.blockname(b)))
            })
            .collect();
        verletzt.sort_by(|a, b| b.0.total_cmp(&a.0));
        let bloecke = if verletzt.is_empty() {
            bloecke
        } else {
            verletzt.into_iter().map(|(_, name)| name).collect()
        };
        // Der Bereich innerer Größen gibt nur den Maßstab; dass der Löser an ihn stößt, sagt
        // nichts über die Lösung.
        let modell = self.frage;
        let am_rand = am_rand
            .into_iter()
            .filter(|(name, _)| {
                !modell
                    .groesse_id(name)
                    .and_then(|g| modell.groesse(g))
                    .is_some_and(Groesse::ist_innen)
            })
            .collect();
        RechenFehler::KeineKonvergenz {
            bloecke,
            rest,
            am_rand,
        }
    }

    fn blocknamen(&self, teil: &Teil) -> Vec<Blockname> {
        teil.bloecke().map(|b| self.frage.blockname(b)).collect()
    }

    /// Übersetzt einen Fallblock; Fälle, die am Ort nie gelten, ohne ihre Gleichung.
    fn fallzeile(&self, block: Blockkennung, faelle: &Faelle) -> Result<Zeile, RechenFehler> {
        let frage = self.frage;
        let index = |g: &GroesseId| self.index.get(g).copied().ok_or(RechenFehler::intern());
        let programm = |a: &Ausdruck| Programm::aus(a, &self.index);
        let moeglich = frage.moegliche_faelle(block).map(|(_, nummern)| nummern);
        let faelle_programme = faelle
            .faelle()
            .iter()
            .enumerate()
            .map(|(nummer, fall)| {
                // Die Wahlen stehen am Ort fest; Ort::neu hat sie geprüft. Ein Fall,
                // den die festen Wahlen ausschließen (auch hinter einem, der sicher
                // gilt), gilt hier nie.
                let wahl_trifft = fall
                    .bedingung()
                    .wahl_trifft(&|a| self.wahl(a))
                    .ok_or(RechenFehler::intern())?
                    && moeglich.as_ref().is_none_or(|m| m.contains(&nummer));
                if !wahl_trifft {
                    // Seine Größen gehören bei fester Wahl nicht zur Frage.
                    return Ok(Fallprogramm {
                        wahl_trifft,
                        vergleiche: Vec::new(),
                        zeile: None,
                    });
                }
                Ok(Fallprogramm {
                    wahl_trifft,
                    vergleiche: fall
                        .bedingung()
                        .vergleiche()
                        .iter()
                        .map(|v| Ok((programm(&v.links)?, v.art, programm(&v.rechts)?)))
                        .collect::<Result<_, RechenFehler>>()?,
                    zeile: Some({
                        // Eine streuende Zahlzelle in einer Spalte mit freien Zellen läuft im
                        // Kasten um ihren Nennwert (wie eine Katalogspalte aus Zahlen).
                        // Die Größe steht links, in der Einheit der Gleichung (Umrechnung).
                        let abweichend = if matches!(
                            fall.rechts(),
                            Ausdruck::Zahl(_) | Ausdruck::ZahlMitEinheit { .. }
                        ) {
                            let (g, faktor, versatz) = match fall.links() {
                                Ausdruck::Groesse(g) => (Some(g), 1.0, 0.0),
                                Ausdruck::Umgerechnet {
                                    innen,
                                    faktor,
                                    versatz,
                                } => match &**innen {
                                    Ausdruck::Groesse(g) => (Some(g), *faktor, *versatz),
                                    _ => (None, 1.0, 0.0),
                                },
                                _ => (None, 1.0, 0.0),
                            };
                            g.and_then(|g| self.katalogwerte.iter().find(|(k, _)| k == g))
                                .map(|(_, w)| Ausdruck::Zahl(w * faktor + versatz))
                        } else {
                            None
                        };
                        self.gleichungszeile(
                            fall.links(),
                            abweichend.as_ref().unwrap_or(fall.rechts()),
                            fall.gleichungsgroessen(),
                        )?
                    }),
                })
            })
            .collect::<Result<_, RechenFehler>>()?;
        // Größen für Meldungen: die der Fälle, die hier gelten können.
        let im_ort = |g: &GroesseId| self.index.get(g).copied();
        let beschnitten = moeglich.is_some();
        let dichte = |groessen: Vec<GroesseId>| -> Result<Vec<usize>, RechenFehler> {
            if beschnitten {
                Ok(groessen.iter().filter_map(im_ort).collect())
            } else {
                groessen.iter().map(index).collect()
            }
        };
        Ok(Zeile::Faelle(Fallzeile {
            faelle: faelle_programme,
            groessen: dichte(faelle.groessen())?,
            bedingung: dichte(faelle.bedingungsgroessen())?,
            mit_sonst: faelle
                .faelle()
                .last()
                .is_some_and(|f| matches!(f.bedingung(), Bedingung::Sonst)),
        }))
    }

    fn zeile(&self, block: Blockkennung) -> Result<Zeile, RechenFehler> {
        let frage = self.frage;
        match frage.seiten(block).ok_or(RechenFehler::intern())? {
            Seiten::Gleichung(links, rechts) => Ok(Zeile::Gleichung(self.gleichungszeile(
                links,
                rechts,
                frage.ports(block),
            )?)),
            Seiten::Faelle(faelle) => self.fallzeile(block, faelle),
            Seiten::Kennlinie(kennlinie) => {
                let ort = |g: GroesseId| {
                    let i = *self.index.get(&g).ok_or(RechenFehler::intern())?;
                    Ok::<_, RechenFehler>((i, *self.masse.get(i).ok_or(RechenFehler::intern())?))
                };
                let (y, x) = (ort(kennlinie.y())?, ort(kennlinie.x())?);
                Ok(Zeile::Kennlinie(Kennlinienzeile {
                    kennlinie: kennlinie.clone(),
                    vorzeichen: matches!(y.1, Mass::Linear { .. })
                        || matches!(x.1, Mass::Linear { .. }),
                    y,
                    x,
                }))
            }
            Seiten::Staerke(ports) => {
                let bezug = bezugswerte(frage, block, ports)?;
                let (links, rechts) = staerke_gleichung(&bezug);
                Ok(Zeile::Gleichung(self.gleichungszeile(
                    &links,
                    &rechts,
                    frage.ports(block),
                )?))
            }
            Seiten::Katalogspalte {
                auswahl,
                groesse,
                werte,
            } => {
                let zeile = self.wahl(auswahl).ok_or(RechenFehler::intern())?;
                let wert = match self.katalogwerte.iter().find(|(g, _)| *g == groesse) {
                    Some((_, abweichend)) => *abweichend,
                    None => *werte.get(zeile).ok_or(RechenFehler::intern())?,
                };
                Ok(Zeile::Gleichung(self.gleichungszeile(
                    &Ausdruck::Groesse(groesse),
                    &Ausdruck::Zahl(wert),
                    vec![groesse],
                )?))
            }
            Seiten::Ungleichung(..) | Seiten::Keine => Err(RechenFehler::KeineGleichung {
                block: frage.blockname(block),
            }),
        }
    }

    /// Übersetzt `links = rechts` mit den Ableitungen nach `ports`.
    fn gleichungszeile(
        &self,
        links: &Ausdruck,
        rechts: &Ausdruck,
        ports: Vec<GroesseId>,
    ) -> Result<Gleichungszeile, RechenFehler> {
        let ableitungen = ports
            .into_iter()
            .map(|g| {
                let i = *self.index.get(&g).ok_or(RechenFehler::intern())?;
                Ok((
                    i,
                    *self.masse.get(i).ok_or(RechenFehler::intern())?,
                    Programm::aus(&links.ableitung(g), &self.index)?,
                    Programm::aus(&rechts.ableitung(g), &self.index)?,
                ))
            })
            .collect::<Result<Vec<_>, RechenFehler>>()?;
        let vorzeichen = ableitungen
            .iter()
            .any(|(_, mass, _, _)| matches!(mass, Mass::Linear { .. }));
        Ok(Gleichungszeile {
            vorzeichen,
            betrag_links: Programm::betrag(links, &self.index)?,
            betrag_rechts: Programm::betrag(rechts, &self.index)?,
            links: Programm::aus(links, &self.index)?,
            rechts: Programm::aus(rechts, &self.index)?,
            ableitungen,
        })
    }

    /// Löst ohne den Einfluss der Verläufe (Exponenten, Waage, Grenzabstände, Ableitungen
    /// der Verläufe), für Rechnungen, die nur Werte brauchen (Ecken eines Kastens,
    /// Nachrechnen weiterer Auslegungsfälle). Die Lösung sagt dann
    /// [`Einflussgrund::NichtVerlangt`]. Ohne Verläufe ändert es nichts.
    #[must_use]
    pub fn ohne_einfluss(mut self) -> Self {
        self.ohne_einfluss = true;
        self
    }

    /// Startet die Verläufe aus einer vorigen Lösung derselben Frage (live Ziehen): Netz,
    /// Kennstellen und Werte der Gitter. Passt die Vorlage nicht (andere Ordnung der
    /// Stellen) oder scheitert der warme Start, rechnet der Löser kalt wie ohne Vorlage.
    ///
    /// Unbekannte Größen starten an ihrem Wert in der Vorlage (im Bereich, bei Größen ohne
    /// Vorzeichen nur ein positiver Wert); das geht einer Belegung als Start vor.
    #[must_use]
    pub fn mit_vorlage(mut self, vorlage: &Vorlage) -> Self {
        self.vorlage = Some(std::sync::Arc::clone(&vorlage.gitter));
        let bekannt = self.frage.bekannt_im_ausschnitt().len();
        for (position, g) in self.groessen.iter().enumerate().skip(bekannt) {
            let Some(&wert) = vorlage.werte.get(g) else {
                continue;
            };
            let (Some(mass), Some(grenze), Some(ziel), Some(start)) = (
                self.masse.get(position),
                self.grenzen.get(position),
                self.werte.get_mut(position),
                self.herkunft.get_mut(position),
            ) else {
                continue;
            };
            if !wert.is_finite() || (*mass == Mass::Log && wert <= 0.0) {
                continue;
            }
            let u = mass.u(wert);
            if grenze.is_some_and(|(a, b)| u < a || u > b) {
                continue;
            }
            *ziel = wert;
            *start = Start::Belegung;
        }
        self
    }

    /// Löst alle Teile der Frage nacheinander und bestimmt die Exponenten.
    ///
    /// Jeder Schritt bleibt in den Bereichen der Unbekannten, eine Lösung liegt daher immer
    /// darin. Scheitert ein Teil vom ersten Start aus, folgen bis zu [`HOECHSTE_ANLAEUFE`]
    /// weitere Anläufe für diesen Teil mit festen Startwerten (Halton-Folge in `u` über die
    /// Bereiche, also in `ln x` für positive Größen und linear für Größen mit Vorzeichen,
    /// ohne Bereich stufenweise ±3 bis ±24 Dekaden um den ersten Start);
    /// frühere Teile bleiben.
    ///
    /// Eindeutigkeit ist nicht zugesichert: Hat ein Teil mehrere Lösungen in den Bereichen,
    /// liefert der Löser die vom Start aus gefundene. Das gilt auch für Fallblöcke: Sind
    /// zwei Fälle stimmig (die Lösung im einen Fall erfüllt dessen Bedingung, die im anderen
    /// ebenso), nimmt der Löser ohne Meldung den, in dem er vom Start aus landet.
    ///
    /// # Errors
    /// [`RechenFehler::KeineLoesung`], wenn ein Teil bei allen Anläufen scheitert;
    /// [`RechenFehler::Singulaer`], wenn die Exponenten am gelösten Ort nicht bestimmbar sind;
    /// sonst [`RechenFehler`] für Formeln, die sich nicht übersetzen lassen.
    pub fn loese(self) -> Result<Loesung<'f, 'm>, RechenFehler> {
        crate::abbruch::pruefe();
        // Scheitert die Rechnung, sagt die Meldung, wenn eine Laufgröße über die Skizze
        // hinausreicht, die `top`/`bottom` über ihr abtasten (dort gibt es keinen Wert).
        let grund = self.abtastung_ueber_die_skizze_hinaus();
        match (self.loese_innen(), grund) {
            (
                Err(
                    fehler @ (RechenFehler::KeineLoesung { .. }
                    | RechenFehler::NichtAuswertbar { .. }
                    | RechenFehler::Singulaer { .. }
                    | RechenFehler::KeineKonvergenz { .. }),
                ),
                Some(grund),
            ) => Err(RechenFehler::AbtastungVermutet(Box::new(AbtastVermutet {
                fehler,
                ..grund
            }))),
            (ergebnis, _) => ergebnis,
        }
    }

    /// Die Laufgröße einer Abtastung mit `top`/`bottom` reicht über die gezeichnete Skizze
    /// hinaus: Die Spanne in der Zählung der Stelle (ab dem Bezugspunkt) gegen die Ecken der
    /// Kontur, beides in der Einheit der Skizze.
    fn abtastung_ueber_die_skizze_hinaus(&self) -> Option<AbtastVermutet> {
        use crate::werkzeug::abtasten::Abtastart;
        let modell = self.frage.modell();
        for a in modell.abtastungen() {
            if !matches!(a.funktion(), Abtastart::Top | Abtastart::Bottom) {
                continue;
            }
            let Some(lauf) = a.lauf() else { continue };
            let Some(crate::feld::Feldrolle::Laufgroesse(l)) = modell.laeufe().rolle(lauf) else {
                continue;
            };
            let Some(spanne) = modell.laeufe().lauf(l).and_then(|l| l.spanne()) else {
                continue;
            };
            let Ok(einheit) = crate::einheit::lies(a.einheit()) else {
                continue;
            };
            // Nur wenn beide Grenzen der Spanne in der Frage bekannt sind: Mit einer
            // unbekannten Grenze (`L = max_x(Welle)`) wäre es ein Startwert.
            let bekannt = self.frage.bekannt_im_ausschnitt();
            if spanne
                .von()
                .groessen()
                .into_iter()
                .chain(spanne.bis().groessen())
                .any(|g| !bekannt.contains(&g))
            {
                continue;
            }
            let wert = |g: GroesseId| self.index.get(&g).and_then(|&i| self.werte.get(i)).copied();
            let (Some(von), Some(bis)) = (spanne.von().wert(&wert), spanne.bis().wert(&wert))
            else {
                continue;
            };
            // Die Laufgröße in der Einheit der Skizze, gezählt ab dem Bezugspunkt.
            let faktor = einheit.faktor();
            let versatz = a.bezug_lage().unwrap_or(0.0);
            let (lauf_von, lauf_bis) = (von / faktor, bis / faktor);
            let unten = a
                .grenzen()
                .iter()
                .map(|g| g.0)
                .fold(f64::INFINITY, f64::min)
                - versatz;
            let oben = a
                .grenzen()
                .iter()
                .map(|g| g.0)
                .fold(f64::NEG_INFINITY, f64::max)
                - versatz;
            let rand = 1e-9 * (oben - unten).abs();
            if a.grenzen().len() >= 2 && (lauf_von < unten - rand || lauf_bis > oben + rand) {
                return Some(AbtastVermutet {
                    fehler: RechenFehler::intern(),
                    lauf: modell.name_oder_kennung(lauf),
                    lauf_von,
                    lauf_bis,
                    skizze: a.skizze().to_owned(),
                    von: unten,
                    bis: oben,
                    einheit: a.einheit().to_owned(),
                });
            }
        }
        None
    }

    /// Die übersetzten Zeilen je Teil; leer für Teile mit Verläufen.
    fn zeilen_der_teile(
        &self,
        rechnung: Option<&std::sync::Arc<feldloeser::Feldrechnung>>,
    ) -> Result<Vec<Vec<Zeile>>, RechenFehler> {
        let frage = self.frage;
        let mut zeilen: Vec<Vec<Zeile>> = Vec::with_capacity(frage.teile().len());
        for (nr, teil) in frage.teile().iter().enumerate() {
            if rechnung.is_some_and(|r| r.hat_teil(nr)) {
                zeilen.push(Vec::new());
                continue;
            }
            zeilen.push(
                teil.bloecke()
                    .map(|b| self.zeile(b))
                    .collect::<Result<_, _>>()?,
            );
        }
        Ok(zeilen)
    }

    fn loese_innen(mut self) -> Result<Loesung<'f, 'm>, RechenFehler> {
        LOESUNGEN.with(|zahl| zahl.set(zahl.get().saturating_add(1)));
        let frage = self.frage;
        let rechnung = if frage.bedarf().is_empty() {
            None
        } else {
            Some(std::sync::Arc::new(feldloeser::Feldrechnung::neu(
                frage,
                &self.index,
                &|a| self.wahl(a),
            )?))
        };
        let zeilen = self.zeilen_der_teile(rechnung.as_ref())?;
        let lage0 = self.lage_zeichen();
        let werte0 = self.werte.clone();
        let direkt = self
            .loese_teile(&zeilen, rechnung.as_ref(), None)
            .and_then(|e| {
                self.pruefe_werkzeuge()?;
                Ok(e)
            });
        let gekippt = direkt.is_ok() && !self.lage_treu(&lage0);
        let (schritte, starts, anlaeufe) = if direkt.is_ok() && !gekippt || lage0.is_empty() {
            direkt?
        } else {
            // Eine Skizze bleibt auf dem gezeichneten Ast: Fortsetzung der Maße.
            let rechnung_ref = rechnung.as_ref();
            if let Some(e) = self.fortsetzung(&zeilen, rechnung_ref, &werte0, &lage0) {
                e
            } else {
                // Die Fortsetzung findet den Ast nicht: das Ergebnis des direkten Wegs gilt,
                // samt seiner Meldung.
                self.werte.clone_from(&werte0);
                self.loese_teile(&zeilen, rechnung_ref, None)
                    .and_then(|e| {
                        self.pruefe_werkzeuge()?;
                        Ok(e)
                    })?
            }
        };
        let empfindlichkeit = match &rechnung {
            Some(_) if self.ohne_einfluss => {
                Empfindlichkeit::offen(frage, Einflussgrund::NichtVerlangt)
            }
            Some(r) => {
                let jacobi = self.u_jacobi(&zeilen)?;
                match self.feld_einfluss(r, &jacobi) {
                    Ok(e) => Empfindlichkeit::aus_feld(frage, &self.index, e),
                    Err(grund) => Empfindlichkeit::offen(frage, grund),
                }
            }
            None => self.exponenten(&zeilen)?,
        };
        self.feld = rechnung;
        // Der Fall der letzten Zeilenrechnung ist der Fall an der Lösung.
        let mut stapel = Vec::new();
        let mut faelle = Vec::new();
        let mut segmente = Vec::new();
        for (teil, teil_zeilen) in frage.teile().iter().zip(&zeilen) {
            for (block, zeile) in teil.bloecke().zip(teil_zeilen) {
                if zeile.ist_fallblock() {
                    let fall = zeile
                        .fall(&self.werte, &mut stapel)
                        .ok_or(RechenFehler::intern())?;
                    faelle.push(Fallwahl { block, fall });
                }
                if let Zeile::Kennlinie(k) = zeile {
                    let segment = k.segment(&self.werte).ok_or(RechenFehler::intern())?;
                    segmente.push(Segmentwahl { block, segment });
                }
            }
        }
        self.pruefe_abtastreihenfolge()?;
        self.pruefe_wege()?;
        self.pruefe_strahlen(None)?;
        self.pruefe_ableitungen()?;
        Ok(Loesung {
            ort: self,
            empfindlichkeit,
            schritte,
            starts,
            anlaeufe,
            faelle,
            segmente,
        })
    }

    /// Löst alle Teile der Reihe nach vom jetzigen Stand aus. Liefert Schritte, Starts und
    /// Anläufe.
    fn loese_teile(
        &mut self,
        zeilen: &[Vec<Zeile>],
        rechnung: Option<&std::sync::Arc<feldloeser::Feldrechnung>>,
        nur_innen: Option<&HashSet<GroesseId>>,
    ) -> Result<(usize, Vec<Start>, u32), RechenFehler> {
        let frage = self.frage;
        // Frühere Verlaufslösungen gelten nicht mehr (die Maße können sich geändert haben);
        // sonst übersprünge der Verlaufslöser ein schon gelöstes Netz.
        self.gitter.clear();
        let mut schritte = 0;
        let mut starts = Vec::with_capacity(frage.teile().len());
        let mut anlaeufe = 0;
        let mut geloest: HashSet<GroesseId> =
            frage.bekannt_im_ausschnitt().iter().copied().collect();
        for (nr, (teil, teil_zeilen)) in frage.teile().iter().zip(zeilen).enumerate() {
            // Zwischenschritte der Fortsetzung lösen nur die Teile der Skizze.
            if nur_innen.is_some_and(|innen| !teil.groessen().any(|g| innen.contains(&g))) {
                starts.push(Start::Belegung);
                continue;
            }
            let art = match rechnung {
                Some(r) if r.hat_teil(nr) => Teilart::Feld {
                    rechnung: r,
                    nr,
                    geloest: &geloest,
                },
                _ => Teilart::Gewoehnlich(teil_zeilen),
            };
            let (s, start) = self.loese_teil(teil, &art)?;
            schritte += s;
            match start {
                Start::Anlauf(n) => anlaeufe += n,
                Start::OhneStartwerte => anlaeufe += 1,
                Start::Belegung | Start::Bereichsmitte | Start::Eins => {}
            }
            starts.push(start);
            geloest.extend(teil.groessen());
            // Stimmen die Abschnitte von `ray` nicht mehr, nicht erst den Verlaufslöser quälen.
            self.pruefe_strahlen(Some(&geloest))?;
        }
        // Verläufe ohne Bedingung im Ausschnitt (nur algebraisch) rechnen für sich.
        if let Some(r) = rechnung.filter(|_| nur_innen.is_none()) {
            let offen = r.offene_plaene(&self.gitter);
            if !offen.is_empty() {
                schritte += self.loese_feldteil(r, None, None, &offen, &geloest)?;
            }
        }
        Ok((schritte, starts, anlaeufe))
    }

    /// Drehsinne der Bögen jeder Skizze mit Unbekannten im Ausschnitt am jetzigen Stand
    /// (Eintrag, Drehsinne, ob die Lage frei von Umklapp-Befunden ist). Leer ohne ast-treue
    /// Skizze.
    fn lage_zeichen(&self) -> Vec<(usize, Vec<i8>, bool)> {
        let modell = self.frage.modell();
        let wert = |g: GroesseId| self.index.get(&g).and_then(|&i| self.werte.get(i)).copied();
        modell
            .werkzeuge()
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                e.groessen
                    .iter()
                    .any(|g| modell.groesse(*g).is_some_and(Groesse::ist_ast_treu))
                    && e.groessen.iter().any(|g| self.index.contains_key(g))
            })
            .map(|(n, e)| {
                (
                    n,
                    e.block.lagezeichen(e, &wert),
                    e.block.pruefe_loesung(e, &wert).is_ok(),
                )
            })
            .collect()
    }

    /// Ob die jetzige Lage dieselben Drehsinne hat wie `vorher` und nicht neu als umgeklappt
    /// gilt.
    fn lage_treu(&self, vorher: &[(usize, Vec<i8>, bool)]) -> bool {
        let modell = self.frage.modell();
        let wert = |g: GroesseId| self.index.get(&g).and_then(|&i| self.werte.get(i)).copied();
        vorher.iter().all(|(n, sinne, frei)| {
            let Some(e) = modell.werkzeuge().get(*n) else {
                return true;
            };
            let jetzt = e.block.lagezeichen(e, &wert);
            let gleich = sinne
                .iter()
                .zip(&jetzt)
                .all(|(a, b)| *a == 0 || *b == 0 || a == b);
            gleich && (!*frei || e.block.pruefe_loesung(e, &wert).is_ok())
        })
    }

    /// Fortsetzung für eine ast-treue Skizze: Die bekannten Maße der Zeilen gehen vom Wert,
    /// zu dem der Stand `werte0` die Zeilen erfüllt, in Schritten zum verlangten Wert. Jeder
    /// Schritt löst alle Teile vom vorigen Stand aus und darf den Drehsinn keines Bogens
    /// kippen. `None`, wenn es keinen solchen Weg gibt (der Stand ist dann unbestimmt).
    fn fortsetzung(
        &mut self,
        zeilen: &[Vec<Zeile>],
        rechnung: Option<&std::sync::Arc<feldloeser::Feldrechnung>>,
        werte0: &[f64],
        lage: &[(usize, Vec<i8>, bool)],
    ) -> Option<(usize, Vec<Start>, u32)> {
        let frage = self.frage;
        let modell = frage.modell();
        let mut stapel = Vec::new();
        // Unbekannte des Ausschnitts (dichter Index) und die Zeilen der Skizzenteile.
        let unbekannt: HashSet<usize> = frage
            .teile()
            .iter()
            .flat_map(Teil::groessen)
            .filter_map(|g| self.index.get(&g).copied())
            .collect();
        let innen: HashSet<GroesseId> = lage
            .iter()
            .filter_map(|(n, ..)| modell.werkzeuge().get(*n))
            .flat_map(|e| e.groessen.iter().copied())
            .collect();
        let mut tool_zeilen: Vec<&Zeile> = Vec::new();
        for (teil, teil_zeilen) in frage.teile().iter().zip(zeilen) {
            if teil.groessen().any(|g| innen.contains(&g)) {
                tool_zeilen.extend(teil_zeilen);
            }
        }
        let mut knoepfe: Vec<usize> = tool_zeilen
            .iter()
            .flat_map(|z| z.groessen())
            .filter(|k| !unbekannt.contains(k))
            .collect();
        knoepfe.sort_unstable();
        knoepfe.dedup();
        self.werte.clone_from(&werte0.to_vec());
        // Werte der Maße, mit denen die Zeilen am Stand `werte0` erfüllt sind: Gauss-Newton
        // über alle Maße zugleich (ein Maß steht oft in mehreren Zeilen, eine Zeile kann
        // mehrere Maße haben, etwa `r2 - r1`); ein Hauch Rückbindung an den verlangten Wert
        // hält Maße ohne eigene Zeile fest.
        let ziele: Vec<f64> = knoepfe
            .iter()
            .map(|&k| self.werte.get(k).copied())
            .collect::<Option<_>>()?;
        let p = masse_am_start(&tool_zeilen, &knoepfe, werte0, &ziele)?;
        let anfang: Vec<(usize, f64, f64)> = knoepfe
            .iter()
            .zip(&p)
            .zip(&ziele)
            .map(|((&k, &p0), &t)| {
                (
                    k,
                    if (p0 - t).abs() <= 1e-9 * t.abs().max(1e-9) {
                        t
                    } else {
                        p0
                    },
                    t,
                )
            })
            .collect();
        if anfang
            .iter()
            .all(|&(_, p0, t)| (p0 - t).abs() <= f64::EPSILON * t.abs())
        {
            return None;
        }
        let setze = |ort: &mut Self, anteil: f64| -> Option<()> {
            for &(k, p0, t) in &anfang {
                *ort.werte.get_mut(k)? = if anteil >= 1.0 {
                    t
                } else {
                    p0 + (t - p0) * anteil
                };
            }
            Some(())
        };
        // Am Stand `werte0` müssen die Zeilen mit den hergeleiteten Maßen erfüllt sein.
        setze(self, 0.0)?;
        let reste: Vec<Rest> = tool_zeilen
            .iter()
            .map(|z| z.rest(&self.werte, &mut stapel))
            .collect::<Option<_>>()?;
        if reste.iter().any(|r| r.wert.abs() > 1e-8) {
            return None;
        }
        let mut anteil = 0.0_f64;
        let mut schritt = 0.25_f64;
        for _ in 0..400 {
            let versuch = (anteil + schritt).min(1.0);
            let stand = self.werte.clone();
            setze(self, versuch)?;
            let letzter = versuch >= 1.0;
            let ok = self
                .loese_teile(zeilen, rechnung, (!letzter).then_some(&innen))
                .ok()
                .filter(|_| self.lage_treu(lage));
            if let Some(e) = ok {
                anteil = versuch;
                if letzter {
                    return self.pruefe_werkzeuge().ok().map(|()| e);
                }
                schritt = (schritt * 2.0).min(0.5);
            } else {
                self.werte = stand;
                schritt *= 0.5;
                if schritt < 1e-4 {
                    return None;
                }
            }
        }
        None
    }

    /// `der(f)` eines Verlaufs mit Fällen (`top`, `ray`, `cases`): An der Grenze zweier Fälle
    /// muss `f` selbst stetig sein; springt es, gibt es dort keine Ableitung.
    fn pruefe_ableitungen(&self) -> Result<(), RechenFehler> {
        use crate::fall::{Bedingung, Vergleichsart};
        let modell = self.frage.modell();
        for a in modell.formelableitungen() {
            let Some(block) = modell.block(a.block) else {
                continue;
            };
            let crate::modell::Inhalt::Faelle(faelle) = block.inhalt() else {
                continue;
            };
            // Ein SI-Wert in der Einheit der Größe, auf fünf Stellen.
            let mit_einheit = |g: GroesseId, si: f64| {
                let gr = modell.groesse(g);
                let e = gr.and_then(crate::modell::Groesse::gelesene_einheit);
                let roh = e.map_or(si, |e| (si - e.versatz()) / e.faktor());
                let rund: f64 = format!("{roh:.4e}").parse().unwrap_or(roh);
                let einheit = gr.map_or("", crate::modell::Groesse::einheit);
                format!("{rund} {einheit}").trim_end().to_owned()
            };
            // Die Laufgröße steht links, wie sie in SI umgerechnet wurde.
            let lauf_seite = |v: &crate::fall::Fallvergleich| match &v.links {
                Ausdruck::Umgerechnet {
                    innen,
                    faktor,
                    versatz,
                } if **innen == Ausdruck::Groesse(a.lauf) => Some((*faktor, *versatz)),
                Ausdruck::Groesse(g) if *g == a.lauf => Some((1.0, 0.0)),
                _ => None,
            };
            for paar in faelle.faelle().windows(2) {
                let [davor, danach] = paar else {
                    continue;
                };
                let Bedingung::Wenn { vergleiche, ist } = davor.bedingung() else {
                    continue;
                };
                // Die obere Grenze des Falls davor.
                let Some((v, (faktor, versatz))) = vergleiche
                    .iter()
                    .filter(|v| {
                        matches!(v.art, Vergleichsart::Kleiner | Vergleichsart::KleinerGleich)
                    })
                    .find_map(|v| lauf_seite(v).map(|l| (v, l)))
                else {
                    continue;
                };
                if !ist.is_empty() {
                    continue;
                }
                let Some(grenze) = v.rechts.wert(&|g| self.wert(g)) else {
                    continue;
                };
                // Der nächste Fall muss genau hier beginnen (sonst ist dazwischen eine Lücke).
                if let Bedingung::Wenn { vergleiche, .. } = danach.bedingung()
                    && let Some(untere) = vergleiche.iter().find(|u| {
                        matches!(
                            u.art,
                            Vergleichsart::Groesser | Vergleichsart::GroesserGleich
                        ) && lauf_seite(u).is_some()
                    })
                    && !untere
                        .rechts
                        .wert(&|g| self.wert(g))
                        .is_some_and(|u| (u - grenze).abs() <= 1e-9 * grenze.abs() + 1e-12)
                {
                    continue;
                }
                let roh = (grenze - versatz) / faktor;
                let belegung = |g: GroesseId| {
                    if g == a.lauf { Some(roh) } else { self.wert(g) }
                };
                let (Some(w1), Some(w2)) = (
                    davor.rechts().wert(&belegung),
                    danach.rechts().wert(&belegung),
                ) else {
                    continue;
                };
                if (w1 - w2).abs() > 1e-7 * (w1.abs() + w2.abs()) + 1e-14 {
                    return Err(RechenFehler::AbleitungSprung(Box::new(AbleitungsSprung {
                        verlauf: modell
                            .groesse(a.feld)
                            .map(|g| g.name().to_owned())
                            .unwrap_or_default(),
                        stelle: mit_einheit(a.lauf, grenze),
                        davor: mit_einheit(a.feld, w1),
                        danach: mit_einheit(a.feld, w2),
                    })));
                }
            }
        }
        Ok(())
    }

    /// `ray(S, P, phi)`: Die Grenzen der Abschnitte müssen in der gezeichneten Reihenfolge um
    /// `P` liegen, und in jedem Abschnitt muss der Strahl vorwärts eine Kante treffen.
    fn pruefe_strahlen(&self, geloest: Option<&HashSet<GroesseId>>) -> Result<(), RechenFehler> {
        use crate::werkzeug::strahl::strahlwert;
        for abtastung in self.frage.modell().abtastungen() {
            let Some(strahl) = abtastung.strahl() else {
                continue;
            };
            // Zwischendurch nur prüfen, was schon gerechnet ist.
            let fertig = |g: GroesseId| geloest.is_none_or(|s| s.contains(&g));
            if !abtastung
                .grenzen()
                .iter()
                .all(|(_, g)| g.is_some_and(fertig))
                || !strahl
                    .punkte
                    .iter()
                    .flatten()
                    .all(|p| p.iter().all(|&g| fertig(g)))
            {
                continue;
            }
            let fehler = |grund| RechenFehler::AbtastungStrahl {
                skizze: abtastung.skizze().to_owned(),
                punkt: abtastung.bezugspunkt().unwrap_or_default().to_owned(),
                grund,
            };
            let punkt_wert = |q: crate::werkzeug::PunktNr| -> Option<[f64; 2]> {
                let [x, y] = (*strahl.punkte.get(q.nummer())?)?;
                Some([self.wert(x)?, self.wert(y)?])
            };
            if let Some(z) = punkt_wert(strahl.zentrum) {
                for (name, mitte, rand) in &strahl.kreise {
                    if let (Some(m), Some(r)) = (punkt_wert(*mitte), punkt_wert(*rand))
                        && (z[0] - m[0]).hypot(z[1] - m[1]) < (r[0] - m[0]).hypot(r[1] - m[1])
                    {
                        return Err(fehler(StrahlGrund::ImKreis {
                            mitte: name.clone(),
                        }));
                    }
                }
            }
            let winkel: Vec<f64> = abtastung
                .grenzen()
                .iter()
                .filter_map(|(_, g)| g.and_then(|g| self.wert(g)))
                .collect();
            if winkel.len() != strahl.namen.len() {
                continue;
            }
            let Some(&erster) = winkel.first() else {
                continue;
            };
            // Aufsteigend, und die letzte Grenze liegt vor der ersten plus 2π.
            let folge = winkel.iter().copied().zip(strahl.namen.iter()).chain(
                strahl
                    .namen
                    .first()
                    .map(|n| (erster + std::f64::consts::TAU, n)),
            );
            let mut davor: Option<(f64, &String)> = None;
            for (w, name) in folge {
                if let Some((w_davor, name_davor)) = davor
                    && w < w_davor - 1e-9
                {
                    return Err(fehler(StrahlGrund::Vertauscht {
                        davor: name_davor.clone(),
                        danach: name.clone(),
                    }));
                }
                davor = Some((w, name));
            }
            // In jedem Abschnitt trifft der Strahl in der Mitte vorwärts die Kante.
            let punkt = |q: crate::werkzeug::PunktNr| -> Option<[f64; 2]> {
                let [x, y] = (*strahl.punkte.get(q.nummer())?)?;
                Some([self.wert(x)?, self.wert(y)?])
            };
            let rand: Vec<f64> = winkel
                .iter()
                .copied()
                .chain([erster + std::f64::consts::TAU])
                .collect();
            for (paar, treffer) in rand.windows(2).zip(&strahl.abschnitte) {
                let (Some(treffer), [von, bis]) = (treffer, paar) else {
                    continue;
                };
                let mitte = f64::midpoint(*von, *bis);
                match strahlwert::<f64>(*treffer, &mitte, strahl.zentrum, &punkt) {
                    Some(t) if t.is_finite() && t > 0.0 => {}
                    _ => return Err(fehler(StrahlGrund::AusserhalbDerFlaeche)),
                }
            }
        }
        Ok(())
    }

    /// Jeder Bogen eines Wegs behält seinen Öffnungswinkel diesseits oder jenseits von π:
    /// Wechselt er zwischen kleinem und großem Bogen, ist die Skizze umgeklappt.
    fn pruefe_wege(&self) -> Result<(), RechenFehler> {
        for abtastung in self.frage.modell().abtastungen() {
            let (Some(pruefung), Some(weg)) = (abtastung.wegpruefung(), abtastung.weg()) else {
                continue;
            };
            let punkt = |q: crate::werkzeug::PunktNr| -> Option<[f64; 2]> {
                let [x, y] = (*pruefung.punkte.get(q.nummer())?)?;
                Some([self.wert(x)?, self.wert(y)?])
            };
            for bogen in &pruefung.boegen {
                let [m, a, e] = bogen.punkte;
                let (Some(m), Some(a), Some(e)) = (punkt(m), punkt(a), punkt(e)) else {
                    continue;
                };
                let winkel = |p: [f64; 2]| (p[1] - m[1]).atan2(p[0] - m[0]);
                let jetzt = (winkel(e) - winkel(a)).rem_euclid(std::f64::consts::TAU);
                let pi = std::f64::consts::PI;
                if (jetzt < pi) != (bogen.gezeichnet < pi) {
                    return Err(RechenFehler::AbtastungWeg {
                        skizze: abtastung.skizze().to_owned(),
                        weg: weg.to_owned(),
                        bogen: bogen.name.clone(),
                        gezeichnet: bogen.gezeichnet.to_degrees(),
                        jetzt: jetzt.to_degrees(),
                    });
                }
            }
        }
        Ok(())
    }

    /// Die Abschnitte einer abgetasteten Skizze gelten nur, solange ihre Eckpunkte in der
    /// gezeichneten Reihenfolge liegen.
    fn pruefe_abtastreihenfolge(&self) -> Result<(), RechenFehler> {
        for abtastung in self.frage.modell().abtastungen() {
            let grenzen = abtastung.grenzen();
            let (Some(erste), Some(letzte)) = (grenzen.first(), grenzen.last()) else {
                continue;
            };
            let schwelle = 1e-6 * (letzte.0 - erste.0).abs();
            let mut davor: Option<(f64, &str)> = None;
            for ((_, groesse), name) in grenzen.iter().zip(abtastung.grenznamen()) {
                let (Some(groesse), Some(name)) = (groesse, name) else {
                    continue;
                };
                let Some(x) = self.wert(*groesse) else {
                    continue;
                };
                if let Some((x_davor, name_davor)) = davor
                    && x < x_davor - schwelle
                {
                    return Err(RechenFehler::AbtastungVertauscht {
                        skizze: abtastung.skizze().to_owned(),
                        links: name_davor.to_owned(),
                        rechts: name.clone(),
                    });
                }
                davor = Some((x, name.as_str()));
            }
        }
        Ok(())
    }

    /// Ein Teil nach seiner Art gerechnet: gewöhnlicher Newton oder mit Verläufen.
    fn newton_art(&mut self, teil: &Teil, art: &Teilart<'_>) -> Result<usize, RechenFehler> {
        match art {
            Teilart::Gewoehnlich(zeilen) => self.newton(teil, zeilen),
            Teilart::Feld {
                rechnung,
                nr,
                geloest,
            } => self.loese_feldteil(rechnung, Some(*nr), Some(teil), &[], geloest),
        }
    }

    /// Löst einen Teil vom ersten Start aus, bei Scheitern mit weiteren Anläufen.
    fn loese_teil(
        &mut self,
        teil: &Teil,
        art: &Teilart<'_>,
    ) -> Result<(usize, Start), RechenFehler> {
        let unbekannt: Vec<usize> = teil
            .groessen()
            .map(|g| self.index.get(&g).copied().ok_or(RechenFehler::intern()))
            .collect::<Result<_, _>>()?;
        if let Teilart::Gewoehnlich(zeilen) = art {
            self.im_wertebereich(teil, zeilen, &unbekannt)?;
        }
        let mut erster_start = Vec::with_capacity(unbekannt.len());
        let mut start = Start::Belegung;
        for &i in &unbekannt {
            erster_start.push(*self.werte.get(i).ok_or(RechenFehler::intern())?);
            match self
                .herkunft
                .get(i)
                .copied()
                .ok_or(RechenFehler::intern())?
            {
                Start::Eins => start = Start::Eins,
                Start::Bereichsmitte if start == Start::Belegung => start = Start::Bereichsmitte,
                Start::Bereichsmitte
                | Start::Belegung
                | Start::Anlauf(_)
                | Start::OhneStartwerte => {}
            }
        }
        let erster = match self.newton_art(teil, art) {
            Ok(s) => return Ok((s, start)),
            Err(f) if wiederholbar(&f) => f,
            Err(f) => return Err(f),
        };
        // Ast-Treue (ein Werkzeug wie die Skizze): kein gestreuter Anlauf, der Fehler des
        // ersten Starts ist die Meldung.
        let modell = self.frage;
        if teil
            .groessen()
            .any(|g| modell.groesse(g).is_some_and(Groesse::ist_ast_treu))
        {
            let erster = match art {
                Teilart::Gewoehnlich(zeilen) => self.verletzt_bleibt(teil, zeilen, erster),
                Teilart::Feld { .. } => erster,
            };
            for (&i, &x0) in unbekannt.iter().zip(&erster_start) {
                *self.werte.get_mut(i).ok_or(RechenFehler::intern())? = x0;
            }
            return Err(erster);
        }
        // Der erste Sprung zwischen Fällen; scheitern alle Anläufe, ist er die Meldung.
        let mut sprung = matches!(erster, RechenFehler::Fallsprung { .. }).then(|| erster.clone());
        let mut immer_singulaer = matches!(erster, RechenFehler::Singulaer { .. });
        // Der Rückfall: ein Anlauf, als hätte die Belegung für diese Unbekannten keinen Wert.
        // Ein Startwert macht die Lösung so nie schlechter findbar als keiner, auch wenn er mit
        // den übrigen Unbekannten (bei 1) in einem anderen Einzugsgebiet liegt.
        if self.setze_ohne_startwerte(&unbekannt, &erster_start)? {
            match self.newton_art(teil, art) {
                Ok(s) => return Ok((s, Start::OhneStartwerte)),
                Err(f) if wiederholbar(&f) => {
                    immer_singulaer &= matches!(f, RechenFehler::Singulaer { .. });
                    if sprung.is_none() && matches!(f, RechenFehler::Fallsprung { .. }) {
                        sprung = Some(f);
                    }
                }
                Err(f) => return Err(f),
            }
        }
        for n in 1..=HOECHSTE_ANLAEUFE {
            for ((j, &i), &x0) in unbekannt.iter().enumerate().zip(&erster_start) {
                let basis = HALTON_BASEN
                    .get(j % HALTON_BASEN.len())
                    .copied()
                    .ok_or(RechenFehler::intern())?;
                let h = van_der_corput(n, basis);
                let mass = self.masse.get(i).copied().ok_or(RechenFehler::intern())?;
                let u = self.anlauf_u(i, x0, n, h)?;
                *self.werte.get_mut(i).ok_or(RechenFehler::intern())? = mass.x(u);
            }
            match self.newton_art(teil, art) {
                Ok(s) => return Ok((s, Start::Anlauf(n))),
                Err(f) if wiederholbar(&f) => {
                    immer_singulaer &= matches!(f, RechenFehler::Singulaer { .. });
                    if sprung.is_none() && matches!(f, RechenFehler::Fallsprung { .. }) {
                        sprung = Some(f);
                    }
                }
                Err(f) => return Err(f),
            }
        }
        for (&i, &x0) in unbekannt.iter().zip(&erster_start) {
            *self.werte.get_mut(i).ok_or(RechenFehler::intern())? = x0;
        }
        if let Some(sprung) = sprung {
            return Err(sprung);
        }
        let ohne_bereich = self.ohne_bereich_namen(&unbekannt, immer_singulaer);
        Err(RechenFehler::KeineLoesung {
            bloecke: self.blocknamen(teil),
            anlaeufe: HOECHSTE_ANLAEUFE,
            ohne_bereich,
            erster: Box::new(erster),
            immer_singulaer,
            erreichbar: None,
        })
    }

    /// Namen der Unbekannten ohne Bereich mit beiden Grenzen (leer, wenn alle Anläufe singulär
    /// waren: dann hilft kein Bereich).
    fn ohne_bereich_namen(&self, unbekannt: &[usize], immer_singulaer: bool) -> Vec<String> {
        let modell = self.frage;
        unbekannt
            .iter()
            .filter(|_| !immer_singulaer)
            .filter(|&&i| match self.grenzen.get(i) {
                Some(None) => true,
                Some(Some((u, o))) => !(u.is_finite() && o.is_finite()),
                None => false,
            })
            .filter_map(|&i| self.groessen.get(i))
            .map(|&g| modell.name_oder_kennung(g))
            .collect()
    }

    /// Setzt die Unbekannten auf den ersten Start, die mit Startwert aus der Belegung auf den
    /// Start ohne Wert. `true`, wenn sich dadurch ein Wert vom ersten Start unterscheidet.
    fn setze_ohne_startwerte(
        &mut self,
        unbekannt: &[usize],
        erster_start: &[f64],
    ) -> Result<bool, RechenFehler> {
        let mut anders = false;
        for (&i, &x0) in unbekannt.iter().zip(erster_start) {
            // Das gescheiterte Newton-Verfahren lässt die Werte am letzten Stand: zurück zum Start.
            let w = match self.ohne_start.get(i).copied() {
                Some(Some(w)) => w,
                _ => x0,
            };
            anders |= w.to_bits() != x0.to_bits();
            *self.werte.get_mut(i).ok_or(RechenFehler::intern())? = w;
        }
        Ok(anders)
    }

    /// Ein Teil, der allein aus einer Kennlinie `x` aus bekanntem `y` bestimmt: Liegt `y`
    /// außerhalb der Stützwerte, gibt es keine Lösung, und die Meldung nennt den Wertebereich.
    fn im_wertebereich(
        &self,
        teil: &Teil,
        zeilen: &[Zeile],
        unbekannt: &[usize],
    ) -> Result<(), RechenFehler> {
        let ([Zeile::Kennlinie(k)], [x]) = (zeilen, unbekannt) else {
            return Ok(());
        };
        if *x != k.x.0 {
            return Ok(());
        }
        let wert = *self.werte.get(k.y.0).ok_or(RechenFehler::intern())?;
        let (von, bis) = k.kennlinie.wertebereich();
        if von <= wert && wert <= bis {
            return Ok(());
        }
        let block = teil.bloecke().next().ok_or(RechenFehler::intern())?;
        let g = *self.groessen.get(k.y.0).ok_or(RechenFehler::intern())?;
        Err(RechenFehler::AusserhalbKennlinie {
            block: self.frage.blockname(block),
            groesse: self.frage.name_oder_kennung(g),
            wert,
            von,
            bis,
        })
    }

    /// Kürzt einen Schritt in `u`, damit jede Unbekannte in ihrem Bereich bleibt: Eine
    /// Unbekannte am Rand, deren Schritt nach außen zeigt, bleibt stehen; sonst geht der
    /// Schritt höchstens [`ANTEIL_BIS_RAND`] des Wegs bis zum Rand. Gibt den Faktor zurück,
    /// mit dem `delta` danach zu multiplizieren ist, und die Unbekannten (dichter Index), deren
    /// Bereich den Schritt begrenzt hat, mit dem Rand, auf den er zeigte.
    fn bis_zum_rand(&self, unbekannt: &[usize], delta: &mut [f64]) -> (f64, Vec<(usize, Rand)>) {
        let mut faktor: f64 = 1.0;
        let mut am_rand = Vec::new();
        let mut engste = None;
        for (&i, d) in unbekannt.iter().zip(delta.iter_mut()) {
            let (Some(&x), Some(&mass), Some(Some((u, o)))) =
                (self.werte.get(i), self.masse.get(i), self.grenzen.get(i))
            else {
                continue;
            };
            let ux = mass.u(x);
            let (weg, rand) = if *d > 0.0 {
                (o - ux, Rand::Oben)
            } else {
                (u - ux, Rand::Unten)
            };
            if weg * d.signum() <= 0.0 {
                *d = 0.0;
                am_rand.push((i, rand));
            } else if (*d).abs() > ANTEIL_BIS_RAND * weg.abs() {
                let f = ANTEIL_BIS_RAND * weg.abs() / d.abs();
                if f < faktor {
                    faktor = f;
                    engste = Some((i, rand));
                }
            }
        }
        am_rand.extend(engste);
        (faktor, am_rand)
    }

    /// Kürzt einen Newton-Schritt: erst in den Bereichen halten ([`Ort::bis_zum_rand`],
    /// die begrenzenden Unbekannten landen in `begrenzend`), dann die Länge auf
    /// [`HOECHSTER_SCHRITT`] begrenzen. Gibt beide Faktoren zurück.
    fn kuerze(
        &self,
        unbekannt: &[usize],
        delta: &mut [f64],
        begrenzend: &mut Vec<(usize, Rand)>,
    ) -> (f64, f64) {
        let (rand, am_rand) = self.bis_zum_rand(unbekannt, delta);
        *begrenzend = am_rand;
        for d in delta.iter_mut() {
            *d *= rand;
        }
        let laenge = groesster_betrag(
            unbekannt
                .iter()
                .zip(delta.iter())
                .map(|(&i, d)| d / self.schrittmass(i)),
        );
        let begrenzung = if laenge > HOECHSTER_SCHRITT {
            HOECHSTER_SCHRITT / laenge
        } else {
            1.0
        };
        for d in delta.iter_mut() {
            *d *= begrenzung;
        }
        (rand, begrenzung)
    }

    /// `u` einer Unbekannten (dichter Index `stelle`) im Anlauf `anlauf` mit dem Halton-Wert
    /// `halton`:
    /// geschlossen gleich verteilt im Bereich, sonst um den ersten Start `x0` gestreut.
    fn anlauf_u(
        &self,
        stelle: usize,
        x0: f64,
        anlauf: u32,
        halton: f64,
    ) -> Result<f64, RechenFehler> {
        let grenzen = self
            .grenzen
            .get(stelle)
            .copied()
            .ok_or(RechenFehler::intern())?;
        let mass = self
            .masse
            .get(stelle)
            .copied()
            .ok_or(RechenFehler::intern())?;
        let wert = match grenzen {
            Some((unten, oben)) if unten.is_finite() && oben.is_finite() => {
                unten + halton * (oben - unten)
            }
            // Ohne Bereich oder mit offener Seite: um den ersten Start streuen, an
            // einer vorhandenen Grenze nach innen gespiegelt.
            _ => {
                let stufe = usize::try_from((anlauf - 1) / ANLAEUFE_JE_STUFE)
                    .map_err(|_| RechenFehler::intern())?;
                let streuung = STREUUNG_OHNE_BEREICH
                    .get(stufe)
                    .or(STREUUNG_OHNE_BEREICH.last())
                    .copied()
                    .ok_or(RechenFehler::intern())?;
                let schritt = (2.0 * halton - 1.0) * streuung;
                // Mit Vorzeichen und offener Seite: die Streuung als Faktor wie in
                // `ln x` (±3 Dekaden sind ±1000 Maßbreiten), nicht als Maßbreiten.
                let schritt = if Self::offen_linear(mass, grenzen) {
                    schritt.signum() * schritt.abs().exp_m1()
                } else {
                    schritt
                };
                let roh = mass.u(x0) + schritt;
                match grenzen {
                    Some((unten, _)) if roh < unten => unten + (unten - roh),
                    Some((_, oben)) if roh > oben => oben - (roh - oben),
                    Some(_) | None => roh,
                }
            }
        };
        Ok(wert)
    }

    /// `true` für eine Größe mit Vorzeichen ohne Bereich oder mit offener Seite.
    fn offen_linear(mass: Mass, grenzen: Option<(f64, f64)>) -> bool {
        matches!(mass, Mass::Linear { .. })
            && grenzen.is_none_or(|(u, o)| !(u.is_finite() && o.is_finite()))
    }

    /// Bezug der Schrittlänge einer Unbekannten (dichter Index): 1, bei einer Größe mit
    /// Vorzeichen und offener Seite `max(1, |u|)`, damit sie über viele Maßbreiten wachsen
    /// kann ([`HOECHSTER_SCHRITT`]).
    fn schrittmass(&self, i: usize) -> f64 {
        match (self.masse.get(i), self.grenzen.get(i), self.werte.get(i)) {
            (Some(&mass), Some(&grenzen), Some(&x)) if Self::offen_linear(mass, grenzen) => {
                mass.u(x).abs().max(1.0)
            }
            _ => 1.0,
        }
    }

    /// Namen und Ränder der Unbekannten, deren Bereich zuletzt begrenzt hat.
    fn namen_am_rand(&self, am_rand: &[(usize, Rand)]) -> Vec<(String, Rand)> {
        let modell = self.frage;
        am_rand
            .iter()
            .filter_map(|&(i, rand)| {
                self.groessen
                    .get(i)
                    .map(|&g| (modell.name_oder_kennung(g), rand))
            })
            .collect()
    }

    /// [`RechenFehler::Fallsprung`] für einen Sprung (Zeile, von, nach) eines Teils.
    fn kein_sprung(
        &self,
        teil: &Teil,
        sprung: Option<(usize, usize, usize)>,
    ) -> Result<(), RechenFehler> {
        let Some((z, von, nach)) = sprung else {
            return Ok(());
        };
        let block = teil.bloecke().nth(z).ok_or(RechenFehler::intern())?;
        let name = |n: usize| match self.frage.seiten(block) {
            Some(Seiten::Faelle(faelle)) => faelle
                .fall(n)
                .map_or_else(|| format!("{}", n + 1), |f| f.name().to_owned()),
            Some(
                Seiten::Gleichung(..)
                | Seiten::Ungleichung(..)
                | Seiten::Kennlinie(_)
                | Seiten::Staerke(_)
                | Seiten::Katalogspalte { .. }
                | Seiten::Keine,
            )
            | None => format!("{}", n + 1),
        };
        Err(RechenFehler::Fallsprung {
            block: self.frage.blockname(block),
            von: name(von),
            nach: name(nach),
        })
    }

    fn reste(&self, zeilen: &[Zeile], stapel: &mut Vec<f64>) -> Option<Vec<Rest>> {
        zeilen.iter().map(|z| z.rest(&self.werte, stapel)).collect()
    }

    /// Fehler für Zeilen eines Teils ohne Wert oder ohne endliche Ableitung am jetzigen
    /// Stand: Er nennt diese Blöcke (alle des Teils, wenn keiner einzeln scheitert) und die
    /// Werte ihrer Größen.
    fn ohne_wert(&self, teil: &Teil, zeilen: &[Zeile]) -> RechenFehler {
        let mut stapel = Vec::new();
        let mut scheitert = |z: &Zeile| {
            z.rest(&self.werte, &mut stapel)
                .and_then(|r| z.u_ableitungen(&self.werte, &r, &mut stapel))
                .is_none()
        };
        let mut gewaehlt: Vec<(Blockkennung, &Zeile)> = teil
            .bloecke()
            .zip(zeilen)
            .filter(|(_, z)| scheitert(z))
            .collect();
        let modell = self.frage;
        let werte_von = |indizes: &[usize]| -> Vec<(String, f64)> {
            indizes
                .iter()
                .filter_map(|&i| {
                    Some((
                        modell.name_oder_kennung(*self.groessen.get(i)?),
                        *self.werte.get(i)?,
                    ))
                })
                .collect()
        };
        // Ein Fallblock ohne zutreffenden Fall: eigene Meldung mit den Bedingungsgrößen.
        for (block, zeile) in &gewaehlt {
            if let Zeile::Faelle(faelle) = zeile
                && faelle.aktiv(&self.werte, &mut stapel).is_none()
            {
                if let Blockkennung::Modell(id) = block
                    && let Some(a) = self.frage.modell().abtastblock(*id)
                {
                    return RechenFehler::AbtastungAusserhalb(Box::new(AbtastAusserhalb {
                        ausdruck: a.ausdruck.clone(),
                        skizze: a.skizze.clone(),
                        einheit: a.einheit.clone(),
                        von: a.von,
                        bis: a.bis,
                        werte: werte_von(&faelle.bedingung),
                    }));
                }
                return RechenFehler::KeinFall {
                    block: self.frage.blockname(*block),
                    werte: werte_von(&faelle.bedingung),
                    mit_sonst: faelle.mit_sonst,
                };
            }
        }
        // Eine Kennlinie über einer Größe, die der Teil nicht bestimmt, außerhalb ihrer
        // Stellen: Kein Anlauf hilft, die Meldung nennt Kennlinie und Bereich.
        for (block, zeile) in &gewaehlt {
            if let Zeile::Kennlinie(k) = zeile
                && !teil.groessen().any(|g| self.index.get(&g) == Some(&k.x.0))
                && let (Some(wert), Some(&g)) = (k.x_wert(&self.werte), self.groessen.get(k.x.0))
            {
                let (von, bis) = k.kennlinie.bereich();
                return RechenFehler::AusserhalbKennlinie {
                    block: self.frage.blockname(*block),
                    groesse: self.frage.name_oder_kennung(g),
                    wert,
                    von,
                    bis,
                };
            }
        }
        if gewaehlt.is_empty() {
            gewaehlt = teil.bloecke().zip(zeilen).collect();
        }
        let modell = self.frage;
        let mut indizes: Vec<usize> = gewaehlt.iter().flat_map(|(_, z)| z.groessen()).collect();
        indizes.sort_unstable();
        indizes.dedup();
        RechenFehler::NichtAuswertbar {
            bloecke: gewaehlt
                .iter()
                .map(|(b, _)| self.frage.blockname(*b))
                .collect(),
            werte: indizes
                .into_iter()
                .filter_map(|i| {
                    Some((
                        modell.name_oder_kennung(*self.groessen.get(i)?),
                        *self.werte.get(i)?,
                    ))
                })
                .collect(),
        }
    }

    /// Jacobi-Matrix der Unbekannten eines Teils nach `u`; `spalte` ordnet dem dichten
    /// Index jeder Unbekannten ihre Spalte zu.
    fn jacobi_matrix(
        &self,
        zeilen: &[Zeile],
        reste: &[Rest],
        spalte: &HashMap<usize, usize>,
        stapel: &mut Vec<f64>,
    ) -> Option<Vec<Vec<f64>>> {
        let mut matrix = vec![vec![0.0; spalte.len()]; zeilen.len()];
        for ((zeile, rest), reihe) in zeilen.iter().zip(reste).zip(&mut matrix) {
            for (i, d) in zeile.u_ableitungen(&self.werte, rest, stapel)? {
                if let Some(&j) = spalte.get(&i)
                    && let Some(platz) = reihe.get_mut(j)
                {
                    *platz = d;
                }
            }
        }
        Some(matrix)
    }

    /// Newton in `u` für einen Teil. Gibt die Zahl der Schritte zurück.
    fn newton(&mut self, teil: &Teil, zeilen: &[Zeile]) -> Result<usize, RechenFehler> {
        let unbekannt: Vec<usize> = teil
            .groessen()
            .map(|g| self.index.get(&g).copied().ok_or(RechenFehler::intern()))
            .collect::<Result<_, _>>()?;
        let spalte: HashMap<usize, usize> =
            unbekannt.iter().enumerate().map(|(j, i)| (*i, j)).collect();
        let mut stapel = Vec::new();
        let mut reste = self
            .reste(zeilen, &mut stapel)
            .ok_or_else(|| self.ohne_wert(teil, zeilen))?;
        let mut letzte_begrenzung = Vec::new();
        let mut faelle = Fallbeobachtung::neu(zeilen, &self.werte, &mut stapel);
        for schritt in 0..HOECHSTE_SCHRITTE {
            let groesster = groesster_betrag(reste.iter().map(|r| r.wert));
            if geloest(&reste) {
                return Ok(schritt);
            }
            let matrix = self
                .jacobi_matrix(zeilen, &reste, &spalte, &mut stapel)
                .ok_or_else(|| self.ohne_wert(teil, zeilen))?;
            let rechts: Vec<f64> = reste.iter().map(|r| -r.wert).collect();
            let mut delta =
                loese_linear(matrix, rechts).ok_or_else(|| RechenFehler::Singulaer {
                    bloecke: self.blocknamen(teil),
                })?;
            let (rand, begrenzung) = self.kuerze(&unbekannt, &mut delta, &mut letzte_begrenzung);
            // Anteil des vollen Newton-Schritts, der nach Rand und Begrenzung bleibt. Er geht
            // in die geforderte Abnahme ein, sonst scheitert ein begrenzter Schritt weit weg
            // von der Lösung an einer zu strengen Bedingung.
            let anteil = rand * begrenzung;
            // Gedämpfter Schritt: halbieren, bis der Rest kleiner wird.
            let vorher: Vec<f64> = unbekannt
                .iter()
                .map(|&i| self.werte.get(i).copied().ok_or(RechenFehler::intern()))
                .collect::<Result<_, _>>()?;
            // Abstiegsprüfung mit den Zeilenskalen des alten Punkts.
            let skalen: Vec<f64> = reste.iter().map(|r| r.skala).collect();
            let alt: f64 = reste.iter().map(|r| (r.differenz / r.skala).powi(2)).sum();
            // Ist der Schritt begrenzt, wird zuerst der volle Newton-Schritt versucht: Bei
            // Potenzgesetzen positiver Größen ist er in `ln x` exakt, und ein Startwert viele Größenordnungen
            // daneben kostet sonst einen begrenzten Schritt je Faktor e^3.
            let voll = (begrenzung < 1.0).then(|| 1.0 / begrenzung);
            let halbierungen =
                std::iter::successors(Some(1.0_f64), |f| Some(f * 0.5)).take(HOECHSTE_HALBIERUNGEN);
            let mut angenommen = None;
            faelle.neuer_schritt();
            for faktor in voll.into_iter().chain(halbierungen) {
                for ((&i, &x0), &d) in unbekannt.iter().zip(&vorher).zip(&delta) {
                    let mass = self.masse.get(i).copied().ok_or(RechenFehler::intern())?;
                    *self.werte.get_mut(i).ok_or(RechenFehler::intern())? =
                        mass.schritt(x0, faktor * d);
                }
                faelle.versuch(zeilen, &self.werte, &mut stapel);
                let neu_fest: Option<f64> = zeilen
                    .iter()
                    .zip(&skalen)
                    .map(|(z, &skala)| {
                        z.fester_rest(&self.werte, skala, &mut stapel)
                            .map(|w| w * w)
                    })
                    .sum();
                // Voller Newton-Schritt: Armijo. Begrenzter Schritt weit weg von der Lösung:
                // kein Anstieg genügt, denn sein Fortschritt kann unter der Auflösung des
                // dominierenden Summanden liegen.
                let begrenzt = anteil < 1.0 && faktor <= 1.0;
                let abstieg = neu_fest.is_some_and(|neu| {
                    neu < alt * (1.0 - 1e-4 * faktor * anteil) || (begrenzt && neu <= alt)
                });
                if abstieg && let Some(neu) = self.reste(zeilen, &mut stapel) {
                    angenommen = Some(neu);
                    break;
                }
            }
            let Some(neu) = angenommen else {
                // Kein Abstieg mehr möglich: zurück zum letzten Stand.
                for (&i, &x0) in unbekannt.iter().zip(&vorher) {
                    *self.werte.get_mut(i).ok_or(RechenFehler::intern())? = x0;
                }
                if im_rauschen(&reste) {
                    return Ok(schritt);
                }
                // Führte der volle Schritt in einen anderen Fall, springt der Löser.
                self.kein_sprung(teil, faelle.sprung_im_versuch())?;
                return Err(RechenFehler::KeineKonvergenz {
                    bloecke: self.blocknamen(teil),
                    rest: groesster,
                    am_rand: self.namen_am_rand(&letzte_begrenzung),
                });
            };
            reste = neu;
            faelle.angenommen(zeilen, &self.werte, &mut stapel);
        }
        let rest = groesster_betrag(reste.iter().map(|r| r.wert));
        if im_rauschen(&reste) {
            return Ok(HOECHSTE_SCHRITTE);
        }
        // Wechselte ein Fallblock mehr als einmal, sprang der Löser zwischen seinen Fällen.
        self.kein_sprung(teil, faelle.sprung_im_verlauf())?;
        Err(RechenFehler::KeineKonvergenz {
            bloecke: self.blocknamen(teil),
            rest,
            am_rand: self.namen_am_rand(&letzte_begrenzung),
        })
    }

    /// Ableitungen jeder Zeile nach `u` am gelösten Ort, einmal für alle Ziele.
    #[expect(clippy::type_complexity, reason = "je Teil, je Zeile: dünne Reihe")]
    fn u_jacobi(&self, zeilen: &[Vec<Zeile>]) -> Result<Vec<Vec<Vec<(usize, f64)>>>, RechenFehler> {
        let mut stapel = Vec::new();
        let mut jacobi: Vec<Vec<Vec<(usize, f64)>>> = Vec::with_capacity(zeilen.len());
        for (teil, teil_zeilen) in self.frage.teile().iter().zip(zeilen) {
            let mut je_zeile = Vec::with_capacity(teil_zeilen.len());
            for zeile in teil_zeilen {
                let rest = zeile.rest(&self.werte, &mut stapel);
                let ableitungen = rest
                    .and_then(|r| zeile.u_ableitungen(&self.werte, &r, &mut stapel))
                    .ok_or_else(|| self.ohne_wert(teil, teil_zeilen))?;
                je_zeile.push(ableitungen);
            }
            jacobi.push(je_zeile);
        }
        Ok(jacobi)
    }

    /// Exponenten je Ziel (gesuchte Größen und unbekannte Ports der Nachweise) über eine
    /// adjungierte Lösung rückwärts über die Teile.
    fn exponenten(&self, zeilen: &[Vec<Zeile>]) -> Result<Empfindlichkeit, RechenFehler> {
        let frage = self.frage;
        let jacobi = self.u_jacobi(zeilen)?;
        // Teil jeder Unbekannten (dichter Index); `None` für bekannte Größen.
        let mut teil_von: Vec<Option<usize>> = vec![None; self.werte.len()];
        for (t, teil) in frage.teile().iter().enumerate() {
            for g in teil.groessen() {
                let i = *self.index.get(&g).ok_or(RechenFehler::intern())?;
                *teil_von.get_mut(i).ok_or(RechenFehler::intern())? = Some(t);
            }
        }
        let bekannt: HashSet<GroesseId> = frage.bekannt().iter().copied().collect();
        // Fortlaufende Nummer jeder Zeile über alle Teile; Zeilen je bekannter Größe.
        let mut erste_zeile = Vec::with_capacity(jacobi.len());
        let mut zeilenbloecke = Vec::new();
        let mut zeilen_von_bekannt: HashMap<usize, Vec<(usize, f64)>> = HashMap::new();
        // Zeilen mit einer bekannten Größe; nur dort braucht die Waage die Adjungierte.
        let mut mit_bekannten: Vec<bool> = Vec::new();
        for (teil, teil_jacobi) in frage.teile().iter().zip(&jacobi) {
            erste_zeile.push(zeilenbloecke.len());
            for (block, ableitungen) in teil.bloecke().zip(teil_jacobi) {
                let nummer = zeilenbloecke.len();
                zeilenbloecke.push(block);
                let mut hat_bekannte = false;
                for &(i, d) in ableitungen {
                    if teil_von.get(i).copied().flatten().is_none() {
                        zeilen_von_bekannt.entry(i).or_default().push((nummer, d));
                        hat_bekannte = true;
                    }
                }
                mit_bekannten.push(hat_bekannte);
            }
        }

        // Transponierte Matrix jedes Teils, einmal für alle Ziele.
        let mut teile = Vec::with_capacity(jacobi.len());
        for (teil, teil_jacobi) in frage.teile().iter().zip(&jacobi) {
            let spalten: Vec<usize> = teil
                .groessen()
                .map(|g| self.index.get(&g).copied().ok_or(RechenFehler::intern()))
                .collect::<Result<_, _>>()?;
            let mut matrix = vec![vec![0.0; teil_jacobi.len()]; spalten.len()];
            for (e, ableitungen) in teil_jacobi.iter().enumerate() {
                for &(i, d) in ableitungen {
                    if let Some(j) = spalten.iter().position(|&s| s == i)
                        && let Some(platz) = matrix.get_mut(j).and_then(|r| r.get_mut(e))
                    {
                        *platz = d;
                    }
                }
            }
            teile.push(AdjungierterTeil { spalten, matrix });
        }

        let mut rueckwaerts = Rueckwaerts {
            jacobi: &jacobi,
            teile: &teile,
            teil_von: &teil_von,
            erste_zeile: &erste_zeile,
            mit_bekannten: &mit_bekannten,
            rechts: vec![0.0; self.werte.len()],
            vorgemerkt: vec![false; teile.len()],
            beruehrt: Vec::new(),
        };
        let singulaer = |t: usize| RechenFehler::Singulaer {
            bloecke: frage
                .teile()
                .get(t)
                .map(|teil| self.blocknamen(teil))
                .unwrap_or_default(),
        };
        let mut ergebnis = HashMap::new();
        let mut adjungierte = HashMap::new();
        for &gesucht in frage.ziele() {
            let z = *self.index.get(&gesucht).ok_or(RechenFehler::intern())?;
            let (gradient, lambda_je_zeile) = rueckwaerts.ziel(z, &singulaer)?;
            // Dünn: nur bekannte Größen, die über einen Block auf das Ziel wirken.
            let mut exponenten: Vec<(usize, f64)> = gradient.into_iter().collect();
            exponenten.sort_unstable_by_key(|(i, _)| *i);
            ergebnis.insert(gesucht, exponenten);
            adjungierte.insert(gesucht, lambda_je_zeile);
        }
        Ok(Empfindlichkeit {
            bekannt,
            exponenten: ergebnis,
            adjungierte,
            zeilenbloecke,
            zeilen_von_bekannt,
            waage: None,
            offen: None,
            feld: None,
        })
    }
}

/// Ein Teil für die adjungierte Lösung: Spalten (dichter Index der Unbekannten) und
/// transponierte Jacobi-Matrix am gelösten Ort.
struct AdjungierterTeil {
    spalten: Vec<usize>,
    matrix: Vec<Vec<f64>>,
}

impl AdjungierterTeil {
    /// Löst `matrix * lambda = b`; ein einzelner Block ohne Elimination.
    fn loese(&self, b: Vec<f64>) -> Option<Vec<f64>> {
        if let ([reihe], [bi]) = (self.matrix.as_slice(), b.as_slice())
            && let [a] = reihe.as_slice()
        {
            let l = bi / a;
            return (*a != 0.0 && l.is_finite()).then(|| vec![l]);
        }
        loese_linear(self.matrix.clone(), b)
    }
}

/// Adjungierte Lösung rückwärts über die Teile, für ein Ziel nach dem anderen. Die dichten
/// Arbeitsfelder werden nach jedem Ziel nur an den berührten Stellen zurückgesetzt, der
/// Aufwand je Ziel ist daher die Größe seines Vorgängerbereichs.
struct Rueckwaerts<'a> {
    jacobi: &'a [Vec<Vec<(usize, f64)>>],
    teile: &'a [AdjungierterTeil],
    teil_von: &'a [Option<usize>],
    erste_zeile: &'a [usize],
    mit_bekannten: &'a [bool],
    rechts: Vec<f64>,
    vorgemerkt: Vec<bool>,
    beruehrt: Vec<usize>,
}

impl Rueckwaerts<'_> {
    /// Gradient von `u(z)` nach `u(x)` der bekannten Größen (dichter Index) und die
    /// Adjungierte je Zeilennummer, nur für Zeilen mit bekannten Größen.
    #[expect(clippy::type_complexity, reason = "zwei dünne Tabellen, nur im Modul")]
    fn ziel(
        &mut self,
        z: usize,
        singulaer: &dyn Fn(usize) -> RechenFehler,
    ) -> Result<(HashMap<usize, f64>, HashMap<usize, f64>), RechenFehler> {
        let mut gradient: HashMap<usize, f64> = HashMap::new();
        let mut lambda_je_zeile: HashMap<usize, f64> = HashMap::new();
        // Teile mit rechter Seite ungleich null, der späteste zuerst: Ein Teil erhält
        // Beiträge nur von späteren Teilen, die dann schon verarbeitet sind.
        let mut offen: BinaryHeap<usize> = BinaryHeap::new();
        let tz = hol_teil(self.teil_von, z)?;
        *self.rechts.get_mut(z).ok_or(RechenFehler::intern())? = 1.0;
        self.beruehrt.push(z);
        *self.vorgemerkt.get_mut(tz).ok_or(RechenFehler::intern())? = true;
        offen.push(tz);
        while let Some(t) = offen.pop() {
            let teil = self.teile.get(t).ok_or(RechenFehler::intern())?;
            let teil_jacobi = self.jacobi.get(t).ok_or(RechenFehler::intern())?;
            let b: Vec<f64> = teil
                .spalten
                .iter()
                .map(|&i| self.rechts.get(i).copied().ok_or(RechenFehler::intern()))
                .collect::<Result<_, _>>()?;
            // Rechte Seite genau null (etwa eine Brücke im Abgleich): Die Adjungierte ist null,
            // ohne zu lösen. Der Teil wird trotzdem durchlaufen, damit seine bekannten Größen
            // und die früheren Teile als strukturell wirkend mit Wirkung 0 erscheinen statt zu
            // fehlen; fehlen heißt „kein Weg zum Ziel“.
            let lambda = if b.iter().all(|x| *x == 0.0) {
                b
            } else {
                teil.loese(b).ok_or_else(|| singulaer(t))?
            };
            let erste = *self.erste_zeile.get(t).ok_or(RechenFehler::intern())?;
            lambda_je_zeile.extend(
                lambda
                    .iter()
                    .enumerate()
                    .map(|(e, l)| (erste + e, *l))
                    .filter(|(nummer, _)| {
                        self.mit_bekannten.get(*nummer).copied().unwrap_or(false)
                    }),
            );
            for (l, ableitungen) in lambda.iter().zip(teil_jacobi) {
                for &(i, d) in ableitungen {
                    match self.teil_von.get(i).copied().flatten() {
                        Some(u) if u == t => {}
                        Some(u) => {
                            *self.rechts.get_mut(i).ok_or(RechenFehler::intern())? -= l * d;
                            self.beruehrt.push(i);
                            let platz = self.vorgemerkt.get_mut(u).ok_or(RechenFehler::intern())?;
                            if !*platz {
                                *platz = true;
                                offen.push(u);
                            }
                        }
                        None => *gradient.entry(i).or_insert(0.0) -= l * d,
                    }
                }
            }
        }
        for i in self.beruehrt.drain(..) {
            if let Some(x) = self.rechts.get_mut(i) {
                *x = 0.0;
            }
            if let Some(u) = self.teil_von.get(i).copied().flatten()
                && let Some(v) = self.vorgemerkt.get_mut(u)
            {
                *v = false;
            }
        }
        Ok((gradient, lambda_je_zeile))
    }
}

/// Teil einer Unbekannten.
fn hol_teil(teil_von: &[Option<usize>], i: usize) -> Result<usize, RechenFehler> {
    teil_von
        .get(i)
        .copied()
        .flatten()
        .ok_or(RechenFehler::intern())
}

/// Wie ein Teil gerechnet wird.
enum Teilart<'a> {
    /// Gewöhnliche Zeilen, dichter Newton.
    Gewoehnlich(&'a [Zeile]),
    /// Mit Bedingungen an Verläufe: Gitter und Schwanz in einem Newton.
    Feld {
        rechnung: &'a feldloeser::Feldrechnung,
        nr: usize,
        geloest: &'a HashSet<GroesseId>,
    },
}

/// Je bekannter Größe (dichter Index): Beiträge der Blöcke zu einer Wirkung.
type Waage = HashMap<usize, Vec<(Blockkennung, f64)>>;

/// Exponenten und die Daten ihrer Zerlegung nach Blöcken.
#[derive(Debug, Clone)]
struct Empfindlichkeit {
    /// Bekannte Größen der Frage.
    bekannt: HashSet<GroesseId>,
    /// Je Ziel: Wirkungen `du_z / du_x` der bekannten Größen, die strukturell auf es wirken,
    /// als (dichter Index, Wirkung), aufsteigend nach Index. Alle übrigen haben 0.
    exponenten: HashMap<GroesseId, Vec<(usize, f64)>>,
    /// Je Ziel: Adjungierte je Zeilennummer, nur für Zeilen mit einer bekannten Größe;
    /// fehlende Zeilen haben den Wert 0.
    adjungierte: HashMap<GroesseId, HashMap<usize, f64>>,
    /// Block jeder Zeilennummer.
    zeilenbloecke: Vec<Blockkennung>,
    /// Je bekannter Größe (dichter Index): Zeilennummern und Ableitung des Rests nach `u`.
    zeilen_von_bekannt: HashMap<usize, Vec<(usize, f64)>>,
    /// Bei Fragen mit Verläufen: je Ziel, je bekannter Größe (dichter Index) die Beiträge
    /// der Blöcke aus der Vorwärtsrechnung. Dann gelten `adjungierte` und
    /// `zeilen_von_bekannt` nicht.
    waage: Option<HashMap<GroesseId, Waage>>,
    /// Warum die Exponenten fehlen (nur bei Fragen mit Verläufen möglich).
    offen: Option<Einflussgrund>,
    /// Die Vorwärtsrechnung über Verläufe (für Nachweise über Verläufe).
    feld: Option<std::sync::Arc<feldloeser::Feldeinfluss>>,
}

impl Empfindlichkeit {
    /// Ohne Exponenten: Jedes Ziel hat eine leere Liste, [`Loesung::einfluss_offen`] sagt
    /// warum.
    fn offen(frage: &GepruefteFrage<'_>, grund: Einflussgrund) -> Self {
        Self {
            bekannt: frage.bekannt().iter().copied().collect(),
            exponenten: frage.ziele().iter().map(|&z| (z, Vec::new())).collect(),
            adjungierte: frage.ziele().iter().map(|&z| (z, HashMap::new())).collect(),
            zeilenbloecke: Vec::new(),
            zeilen_von_bekannt: HashMap::new(),
            waage: Some(HashMap::new()),
            offen: Some(grund),
            feld: None,
        }
    }

    /// Aus der Vorwärtsrechnung über Verläufe: Wirkung = Summe der Beiträge aller Blöcke.
    fn aus_feld(
        frage: &GepruefteFrage<'_>,
        index: &HashMap<GroesseId, usize>,
        e: feldloeser::Feldeinfluss,
    ) -> Self {
        let mut exponenten = HashMap::new();
        let mut waage = HashMap::new();
        for &ziel in frage.ziele() {
            let Some(&z) = index.get(&ziel) else {
                exponenten.insert(ziel, Vec::new());
                waage.insert(ziel, HashMap::new());
                continue;
            };
            let mut je_bekannt: HashMap<usize, Vec<(Blockkennung, f64)>> = HashMap::new();
            for (s, &(k, block)) in e.saaten.iter().enumerate() {
                let hin = e
                    .erreicht
                    .get(s)
                    .and_then(|r| r.get(z))
                    .copied()
                    .unwrap_or(false);
                if !hin {
                    continue;
                }
                let d = e.du.get(s).and_then(|r| r.get(z)).copied().unwrap_or(0.0);
                je_bekannt.entry(k).or_default().push((block, d));
            }
            let mut liste: Vec<(usize, f64)> = je_bekannt
                .iter()
                .map(|(&k, beitraege)| (k, beitraege.iter().map(|(_, d)| d).sum()))
                .collect();
            liste.sort_unstable_by_key(|(i, _)| *i);
            exponenten.insert(ziel, liste);
            waage.insert(ziel, je_bekannt);
        }
        Self {
            bekannt: frage.bekannt().iter().copied().collect(),
            exponenten,
            adjungierte: HashMap::new(),
            zeilenbloecke: Vec::new(),
            zeilen_von_bekannt: HashMap::new(),
            waage: Some(waage),
            offen: None,
            feld: Some(std::sync::Arc::new(e)),
        }
    }
}

/// Die Lösung einer Frage am Ort: Werte aller Größen des Ausschnitts und die lokalen
/// Exponenten jeder gesuchten über jede bekannte Größe.
#[derive(Debug, Clone)]
pub struct Loesung<'f, 'm> {
    ort: Ort<'f, 'm>,
    empfindlichkeit: Empfindlichkeit,
    schritte: usize,
    starts: Vec<Start>,
    anlaeufe: u32,
    /// Aktiver Fall je Fallblock des Ausschnitts, in Lösungsreihenfolge.
    faelle: Vec<Fallwahl>,
    /// Aktives Segment je Kennlinie des Ausschnitts, in Lösungsreihenfolge.
    segmente: Vec<Segmentwahl>,
}

impl<'f, 'm> Loesung<'f, 'm> {
    /// Der gelöste Ort.
    #[must_use]
    pub fn ort(&self) -> &Ort<'f, 'm> {
        &self.ort
    }

    /// Wert einer Größe des Ausschnitts.
    #[must_use]
    pub fn wert(&self, groesse: GroesseId) -> Option<f64> {
        self.ort.wert(groesse)
    }

    /// Die gelösten Verläufe als Vorlage für die nächste Lösung derselben Frage.
    #[must_use]
    pub fn vorlage(&self) -> Vorlage {
        Vorlage {
            gitter: std::sync::Arc::new(self.ort.gitter.clone()),
            werte: std::sync::Arc::new(
                self.ort
                    .groessen
                    .iter()
                    .copied()
                    .zip(self.ort.werte.iter().copied())
                    .collect(),
            ),
        }
    }

    /// Ein gelöster Verlauf als Kurve in den Einheiten von Laufgröße und Verlauf; `None`,
    /// wenn `feld` kein Verlauf der Frage ist.
    #[must_use]
    pub fn verlauf(&self, feld: GroesseId) -> Option<Feldkurve> {
        self.ort
            .feld
            .as_ref()?
            .kurve(self.ort.frage, &self.ort.gitter, &self.ort.werte, feld)
    }

    /// Die Frage löst Verläufe (dann lohnt eine [`Vorlage`] für Nachbarpunkte).
    pub(crate) fn hat_verlaeufe(&self) -> bool {
        self.ort.feld.is_some()
    }

    /// Ein gelöster Verlauf an Anteilen `s` seines Bereichs (`x = Anfang + s·Spanne`):
    /// Stellen und Werte in den Einheiten von Laufgröße und Verlauf; an einer Bruchstelle
    /// der Wert rechts davon. Gleiche Anteile treffen bei anderer Länge dieselbe Stelle des
    /// Bauteils (für Bänder über einen Kasten). `None`, wenn `feld` kein gelöster Verlauf ist.
    #[must_use]
    pub fn verlauf_an_anteilen(
        &self,
        feld: GroesseId,
        anteile: &[f64],
    ) -> Option<(Vec<f64>, Vec<f64>)> {
        self.ort
            .feld
            .as_ref()?
            .an_anteilen(self.ort.frage, &self.ort.gitter, feld, anteile)
    }

    /// Bewertung eines Nachweises „für alle Stellen“ an Anteilen `s` des Bereichs seiner
    /// Laufgröße (wie [`Loesung::verlauf_an_anteilen`]): Laufgröße, Stellen, Werte und ob
    /// die Werte Abstände `rechts − links` (SI) sind, sonst Auslastungen (gleiche Regel wie
    /// [`Loesung::nachweis_ableitungen`]). `None`, wenn der Block kein solcher Nachweis der
    /// Frage ist.
    #[must_use]
    pub fn nachweis_an_anteilen(
        &self,
        block: impl Into<Blockkennung>,
        anteile: &[f64],
    ) -> Option<Nachweisanteile> {
        let block = block.into();
        let rechnung = self.ort.feld.as_ref()?;
        let crate::struktur::Seiten::Ungleichung(links, rechts) = self.ort.frage.seiten(block)?
        else {
            return None;
        };
        let abstand = crate::antwort::seiten_mit_abstand(self, links, rechts)?;
        let (lauf, x, werte) = rechnung.nachweis_an_anteilen(
            self.ort.frage,
            &self.ort.gitter,
            &self.ort.werte,
            links,
            rechts,
            abstand,
            anteile,
        )?;
        Some(Nachweisanteile {
            lauf,
            x,
            werte,
            abstand,
        })
    }

    /// Genaue Stelle und Wert einer Kennzahl (`max`, `min`, `argmax`, `argmin`, `first`,
    /// Stellenwert) über den gelösten Verläufen, wie sie der Löser als Knoten gesetzt hat.
    /// `None` für Integrale, Sprünge und Ableitungen oder wenn die Frage den Verlauf nicht
    /// löst.
    #[must_use]
    pub fn kennort(&self, knoten: &crate::Feldknoten) -> Option<Kennort> {
        self.ort.feld.as_ref()?.kennort(
            self.ort.frage,
            &self.ort.gitter,
            &self.ort.werte,
            &self.ort.masse,
            knoten,
        )
    }

    /// `true`, wenn Exponenten und Einflüsse fehlen (nur bei Fragen mit Verläufen, siehe
    /// [`Loesung::einfluss_grund`]); die Listen der Wirkungen sind dann leer, nicht null.
    #[must_use]
    pub fn einfluss_offen(&self) -> bool {
        self.empfindlichkeit.offen.is_some()
    }

    /// Ableitungen des gelösten Verlaufs `feld` nach jeder bekannten Größe, die auf ihn
    /// wirkt (für Geisterkurven ohne neues Lösen). Auf Anforderung, nicht Teil der Antwort;
    /// der Aufwand ist eine Auswertung der Stützstellen, die Zerlegung stammt vom Lösen.
    /// `None`, wenn `feld` kein gelöster Verlauf ist oder der Einfluss fehlt.
    #[must_use]
    pub fn verlauf_ableitungen(&self, feld: GroesseId) -> Option<Vec<Verlaufsableitung>> {
        let rechnung = self.ort.feld.as_ref()?;
        let einfluss = self.empfindlichkeit.feld.as_ref()?;
        self.ort.verlauf_ableitungen(rechnung, einfluss, feld)
    }

    /// Ableitungen der Kurve eines Nachweises „für alle Stellen“ (Auslastung oder Abstand
    /// je Stützstelle, wie die Antwort ihn bewertet) nach jeder bekannten Größe, die auf ihn
    /// wirkt, für Geisterkurven. `None`, wenn der Block kein solcher Nachweis der Frage ist
    /// oder der Einfluss fehlt.
    #[must_use]
    pub fn nachweis_ableitungen(
        &self,
        block: impl Into<Blockkennung>,
    ) -> Option<Vec<Nachweisableitung>> {
        let block = block.into();
        let rechnung = self.ort.feld.as_ref()?;
        let einfluss = self.empfindlichkeit.feld.as_ref()?;
        let crate::struktur::Seiten::Ungleichung(links, rechts) = self.ort.frage.seiten(block)?
        else {
            return None;
        };
        let abstand = crate::antwort::seiten_mit_abstand(self, links, rechts)?;
        self.ort
            .nachweis_ableitungen(rechnung, einfluss, block, links, rechts, abstand)
    }

    /// Extreme (`max`, `min`) über Verläufen, deren zweiter Buckel fast gleich hoch ist
    /// (bezogen unter [`KNAPPER_BUCKEL`]): Ihr Einfluss gilt nur einseitig.
    #[must_use]
    pub fn knappe_extreme(&self) -> &[Knappesextrem] {
        self.empfindlichkeit
            .feld
            .as_ref()
            .map_or(&[], |f| f.knapp.as_slice())
    }

    /// Warum Exponenten und Einflüsse fehlen; `None`, wenn sie da sind.
    #[must_use]
    pub fn einfluss_grund(&self) -> Option<&Einflussgrund> {
        self.empfindlichkeit.offen.as_ref()
    }

    /// Seiten eines Nachweises über Verläufe: Werte mit Kennzahlen oder, für alle Stellen,
    /// an der ungünstigsten Stelle (`verhaeltnis`: größtes `links/rechts`, sonst größtes
    /// `links - rechts`) mit dieser Stelle. Äußeres `None`: kein Verlauf beteiligt.
    #[expect(
        clippy::option_option,
        reason = "außen: Verlauf beteiligt, innen: auswertbar"
    )]
    pub(crate) fn seiten_im_verlauf(
        &self,
        links: &Ausdruck,
        rechts: &Ausdruck,
        verhaeltnis: bool,
    ) -> Option<Option<(f64, f64, Option<f64>)>> {
        let rechnung = self.ort.feld.as_ref()?;
        let modell = self.ort.frage.modell();
        let mit_verlauf = |a: &Ausdruck| {
            a.groessen().iter().any(|g| modell.feldrolle(*g).is_some()) || a.hat_feldknoten()
        };
        if !mit_verlauf(links) && !mit_verlauf(rechts) {
            return None;
        }
        Some(rechnung.seiten(
            self.ort.frage,
            &self.ort.gitter,
            &self.ort.werte,
            &self.ort.masse,
            links,
            rechts,
            verhaeltnis,
        ))
    }

    /// Ableitungen beider Seiten eines Nachweises über Verläufe nach `u` jeder bekannten
    /// Größe, die auf sie wirkt (wie [`Loesung::seiten_im_verlauf`] die Werte). `None`, wenn
    /// der Einfluss fehlt oder eine Seite nicht ableitbar ist.
    pub(crate) fn seiten_einfluss_im_verlauf(
        &self,
        links: &Ausdruck,
        rechts: &Ausdruck,
        verhaeltnis: bool,
    ) -> Option<Vec<(GroesseId, f64, f64)>> {
        let rechnung = self.ort.feld.as_ref()?;
        let einfluss = self.empfindlichkeit.feld.as_ref()?;
        self.ort
            .seiten_einfluss(rechnung, einfluss, links, rechts, verhaeltnis)?
            .into_iter()
            .map(|(i, l, r)| Some((*self.ort.groessen.get(i)?, l, r)))
            .collect()
    }

    /// Lokaler Exponent `d ln(gesucht) / d ln(bekannt)` zwischen zwei positiven Größen.
    ///
    /// `find` ist ein Ziel der Frage (eine gesuchte Größe oder ein unbekannter Port eines
    /// Nachweises, siehe [`GepruefteFrage::ziele`]). `None`, wenn `find` kein Ziel oder
    /// `known` nicht bekannt ist oder eine der beiden ein Vorzeichen hat (dann gilt
    /// [`Loesung::einfluss`]). Eine bekannte Größe außerhalb des Ausschnitts hat den
    /// Exponenten 0.
    #[must_use]
    pub fn exponent(&self, gesucht: GroesseId, bekannt: GroesseId) -> Option<f64> {
        let einfluss = self.einfluss(gesucht, bekannt)?;
        match einfluss.form() {
            Wirkform::Exponent => Some(einfluss.wert()),
            Wirkform::RelativJeEinheit | Wirkform::EinheitenJeRelativ | Wirkform::Steigung => None,
        }
    }

    /// Wirkung von `known` auf `find` in der Form nach ihren Wertarten.
    ///
    /// `None` wie bei [`Loesung::exponent`], außer dass jede Wertart erlaubt ist. Eine
    /// bekannte Größe außerhalb des Ausschnitts hat die Wirkung 0.
    #[must_use]
    pub fn einfluss(&self, gesucht: GroesseId, bekannt: GroesseId) -> Option<Einfluss> {
        let roh = self.wirkung_roh(gesucht, bekannt)?;
        Some(Einfluss::aus_roh(
            roh,
            self.mass(gesucht)?,
            self.mass_oder_log(bekannt),
        ))
    }

    /// Maß einer Größe des Ausschnitts.
    pub(crate) fn mass(&self, groesse: GroesseId) -> Option<Mass> {
        self.ort
            .index
            .get(&groesse)
            .and_then(|i| self.ort.masse.get(*i))
            .copied()
    }

    /// Maß einer Größe, auch außerhalb des Ausschnitts (nach ihrer Wertart im Modell).
    pub(crate) fn mass_oder_log(&self, groesse: GroesseId) -> Mass {
        self.mass(groesse)
            .unwrap_or_else(|| Mass::von(self.ort.frage.groesse(groesse)))
    }

    /// Wirkung `du(gesucht) / du(bekannt)` im Maß des Lösers.
    pub(crate) fn wirkung_roh(&self, gesucht: GroesseId, bekannt: GroesseId) -> Option<f64> {
        let e = &self.empfindlichkeit;
        let liste = e.exponenten.get(&gesucht)?;
        if !e.bekannt.contains(&bekannt) {
            return None;
        }
        let wert = self
            .ort
            .index
            .get(&bekannt)
            .and_then(|i| liste.binary_search_by_key(i, |(j, _)| *j).ok())
            .and_then(|k| liste.get(k))
            .map_or(0.0, |(_, w)| *w);
        Some(wert)
    }

    /// Die bekannten Größen, die strukturell auf das Ziel wirken, mit ihrer Wirkung
    /// `du_z / du_x` im Maß des Lösers, in der Reihenfolge des Ausschnitts. `None`, wenn
    /// `goal` kein Ziel der Frage ist.
    pub(crate) fn wirkungen(&self, ziel: GroesseId) -> Option<Vec<(GroesseId, f64)>> {
        self.empfindlichkeit
            .exponenten
            .get(&ziel)?
            .iter()
            .map(|&(i, w)| Some((*self.ort.groessen.get(i)?, w)))
            .collect()
    }

    /// Position einer Größe in der Reihenfolge des Ausschnitts.
    pub(crate) fn rang(&self, groesse: GroesseId) -> Option<usize> {
        self.ort.index.get(&groesse).copied()
    }

    /// Zerlegung der Wirkung `du(gesucht) / du(bekannt)` nach den Blöcken des Ausschnitts,
    /// in denen `known` steht: Beitrag von Block B ist
    /// `-(Adjungierte von gesucht, Zeile B) * d Rest_B / du(bekannt)`. Die Summe ist die
    /// Wirkung. Das Produkt hängt nicht von der Skalierung der Zeile ab, weil die
    /// Adjungierte mit dem Kehrwert skaliert.
    ///
    /// Nur Blöcke, von denen `find` abhängt. Reihenfolge wie im Ausschnitt. `None`, wenn
    /// `find` kein Ziel ist; leer, wenn `known` nicht im Ausschnitt vorkommt.
    pub(crate) fn zerlegung(
        &self,
        gesucht: GroesseId,
        bekannt: GroesseId,
    ) -> Option<Vec<(Blockkennung, f64)>> {
        let e = &self.empfindlichkeit;
        if let Some(waage) = &e.waage {
            let je_bekannt = waage.get(&gesucht)?;
            return Some(
                self.ort
                    .index
                    .get(&bekannt)
                    .and_then(|i| je_bekannt.get(i))
                    .cloned()
                    .unwrap_or_default(),
            );
        }
        let lambda = e.adjungierte.get(&gesucht)?;
        let Some(zeilen) = self
            .ort
            .index
            .get(&bekannt)
            .and_then(|i| e.zeilen_von_bekannt.get(i))
        else {
            return Some(Vec::new());
        };
        zeilen
            .iter()
            .filter_map(|&(nummer, d)| Some((*lambda.get(&nummer)?, nummer, d)))
            .map(|(l, nummer, d)| Some((*e.zeilenbloecke.get(nummer)?, -l * d)))
            .collect()
    }

    /// Alle Werte des Ausschnitts als Belegung, etwa als Startwerte einer weiteren Frage.
    #[must_use]
    pub fn belegung(&self) -> Belegung {
        self.ort.belegung()
    }

    /// Beziffert den Widerspruch an einer überbestimmten Stelle
    /// ([`crate::Struktur::ueberschuss`]): beide Seiten der Gleichung des Blocks mit den
    /// Werten dieser Lösung und, für bekannte Größen außerhalb des Ausschnitts, denen der
    /// `belegung` (dieselbe, aus der der Ort entstand).
    ///
    /// Eine eigene Abfrage, nicht Teil jeder Antwort. [`Widerspruch::OhneZahl`], wenn eine
    /// Größe des Blocks keinen Wert hat (sie folgt erst aus anderen Bekannten), eine Seite
    /// keinen endlichen Wert hat oder der Block keine Gleichung und keine Stärke ist.
    #[must_use]
    pub fn widerspruch(&self, stelle: &UeberbestimmteStelle, belegung: &Belegung) -> Widerspruch {
        self.abweichung(stelle.block(), belegung).map_or(
            Widerspruch::OhneZahl,
            |(abweichung, stimmt)| {
                if stimmt {
                    Widerspruch::Stimmt(abweichung)
                } else {
                    Widerspruch::Widerspricht(abweichung)
                }
            },
        )
    }

    /// Beide Seiten eines Blocks und ob sein Rest unter der Lösertoleranz liegt.
    fn abweichung(&self, block: Blockkennung, belegung: &Belegung) -> Option<(Abweichung, bool)> {
        let frage = self.ort.frage();
        let staerke;
        let (links, rechts) = match frage.seiten(block)? {
            Seiten::Gleichung(links, rechts) => (links, rechts),
            Seiten::Staerke(ports) => {
                staerke = staerke_gleichung(&bezugswerte(frage, block, ports).ok()?);
                (&staerke.0, &staerke.1)
            }
            Seiten::Ungleichung(..)
            | Seiten::Faelle(_)
            | Seiten::Kennlinie(_)
            | Seiten::Katalogspalte { .. }
            | Seiten::Keine => return None,
        };
        let ports = frage.ports(block);
        let mut werte = Vec::with_capacity(ports.len());
        let mut vorzeichen = false;
        for &g in &ports {
            let wert = self.wert(g).or_else(|| {
                frage
                    .bekannt()
                    .contains(&g)
                    .then(|| belegung.wert(g))
                    .flatten()
            })?;
            werte.push(wert);
            vorzeichen |= matches!(Mass::von(frage.groesse(g)), Mass::Linear { .. });
        }
        let index: HashMap<GroesseId, usize> =
            ports.iter().enumerate().map(|(i, g)| (*g, i)).collect();
        let mut stapel = Vec::new();
        let mut wert =
            |programm: Result<Programm, RechenFehler>| programm.ok()?.wert(&werte, &mut stapel);
        let l = wert(Programm::aus(links, &index))?;
        let r = wert(Programm::aus(rechts, &index))?;
        let bl = wert(Programm::betrag(links, &index))?;
        let br = wert(Programm::betrag(rechts, &index))?;
        let rest = Rest::aus(l, r, bl, br, vorzeichen)?;
        // Gerechnet wird in SI; gezeigt werden beide Seiten in der Einheit der Größe, die
        // allein auf einer Seite steht (`R = G*d^4/...` in der Einheit von `R`).
        let (l, r) = match (links, rechts) {
            (
                Ausdruck::Umgerechnet {
                    innen,
                    faktor,
                    versatz,
                },
                _,
            )
            | (
                _,
                Ausdruck::Umgerechnet {
                    innen,
                    faktor,
                    versatz,
                },
            ) if matches!(**innen, Ausdruck::Groesse(_)) => {
                ((l - versatz) / faktor, (r - versatz) / faktor)
            }
            _ => (l, r),
        };
        let groesste = l.abs().max(r.abs());
        let relativ = if groesste > 0.0 {
            (l - r).abs() / groesste
        } else {
            0.0
        };
        let stimmt = geloest(std::slice::from_ref(&rest));
        Some((
            Abweichung {
                links: l,
                rechts: r,
                relativ,
            },
            stimmt,
        ))
    }

    /// Summe der Newton-Schritte über alle Teile, je Teil die des erfolgreichen Anlaufs.
    #[must_use]
    pub fn schritte(&self) -> usize {
        self.schritte
    }

    /// Woher der Start jedes Teils kam, in der Reihenfolge von [`GepruefteFrage::teile`].
    #[must_use]
    pub fn starts(&self) -> &[Start] {
        &self.starts
    }

    /// Zahl der weiteren Anläufe über alle Teile (0, wenn jeder Teil vom ersten Start aus
    /// gelöst wurde).
    #[must_use]
    pub fn anlaeufe(&self) -> u32 {
        self.anlaeufe
    }

    /// Aktiver Fall je Fallblock des Ausschnitts, in Lösungsreihenfolge.
    #[must_use]
    pub fn faelle(&self) -> &[Fallwahl] {
        &self.faelle
    }

    /// Aktives Segment je Kennlinie des Ausschnitts, in Lösungsreihenfolge.
    #[must_use]
    pub fn segmente(&self) -> &[Segmentwahl] {
        &self.segmente
    }

    /// Nummer des aktiven Segments einer Kennlinie; `None` für andere Blöcke und Blöcke
    /// außerhalb des Ausschnitts.
    #[must_use]
    pub fn segment(&self, block: impl Into<Blockkennung>) -> Option<usize> {
        let block = block.into();
        self.segmente
            .iter()
            .find(|w| w.block == block)
            .map(|w| w.segment)
    }

    /// Nummer des aktiven Falls eines Fallblocks; `None` für andere Blöcke und Blöcke
    /// außerhalb des Ausschnitts.
    #[must_use]
    pub fn fall(&self, block: impl Into<Blockkennung>) -> Option<usize> {
        let block = block.into();
        self.faelle
            .iter()
            .find(|w| w.block == block)
            .map(|w| w.fall)
    }
}

/// Beide Seiten der Gleichung einer überbestimmten Stelle mit den bekannten Werten.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Abweichung {
    links: f64,
    rechts: f64,
    relativ: f64,
}

impl Abweichung {
    /// Wert der linken Seite. Für einen Block `R = …` der gegebene Wert von `R`.
    #[must_use]
    pub fn links(&self) -> f64 {
        self.links
    }

    /// Wert der rechten Seite.
    #[must_use]
    pub fn rechts(&self) -> f64 {
        self.rechts
    }

    /// Relative Abweichung `|links - rechts| / max(|links|, |rechts|)`, null bei zwei Nullen.
    #[must_use]
    pub fn relativ(&self) -> f64 {
        self.relativ
    }
}

/// Ob die bekannten Werte an einer überbestimmten Stelle zusammenpassen, siehe
/// [`Loesung::widerspruch`]. Die Schwelle ist die Toleranz des Lösers; wie mild eine
/// kleine Abweichung gezeigt wird (etwa gerundete Eingaben), entscheidet der Aufrufer
/// anhand von [`Abweichung::relativ`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Widerspruch {
    /// Der Rest der Gleichung liegt unter der Toleranz des Lösers: Die Werte stimmen überein.
    Stimmt(Abweichung),
    /// Die Werte widersprechen sich.
    Widerspricht(Abweichung),
    /// Die Stelle lässt sich nicht beziffern.
    OhneZahl,
}

/// Die Ports eines Stärke-Blocks mit ihrem Wert am Punkt der Frage.
///
/// # Errors
/// [`RechenFehler::OhneBezug`] ohne Punkt oder wenn er eine Größe nicht belegt,
/// [`RechenFehler::NichtPositiv`] für einen Wert am Punkt, der nicht über null liegt.
pub(crate) fn bezugswerte(
    frage: &GepruefteFrage<'_>,
    block: Blockkennung,
    ports: &[StaerkePort],
) -> Result<Vec<(StaerkePort, f64)>, RechenFehler> {
    let modell = frage;
    let Some(punkt) = frage.bezug() else {
        return Err(RechenFehler::OhneBezug {
            block: frage.blockname(block),
            punkt: None,
            fehlend: ports
                .iter()
                .map(|p| modell.name_oder_kennung(p.groesse))
                .collect(),
        });
    };
    let wert = |g: GroesseId| punkt.werte().iter().find(|(h, _)| *h == g).map(|(_, w)| *w);
    let fehlend: Vec<String> = ports
        .iter()
        .filter(|p| wert(p.groesse).is_none())
        .map(|p| modell.name_oder_kennung(p.groesse))
        .collect();
    if !fehlend.is_empty() {
        return Err(RechenFehler::OhneBezug {
            block: frage.blockname(block),
            punkt: Some(punkt.name().to_owned()),
            fehlend,
        });
    }
    ports
        .iter()
        .map(|p| {
            let w = wert(p.groesse).ok_or(RechenFehler::intern())?;
            if w > 0.0 && w.is_finite() {
                Ok((*p, w))
            } else {
                Err(RechenFehler::NichtPositiv {
                    name: modell.name_oder_kennung(p.groesse),
                    wert: w,
                })
            }
        })
        .collect()
}

/// Ein Stärke-Block als Gleichung `Π (x_i / x_i0)^e_i = 1` mit den Werten `x_i0` am Bezug.
/// In der Form [`Form::Log`] ist ihr Rest `Σ e_i (ln x_i - ln x_i0)`.
pub(crate) fn staerke_gleichung(bezug: &[(StaerkePort, f64)]) -> (Ausdruck, Ausdruck) {
    let faktor = |(port, x0): &(StaerkePort, f64)| {
        let verhaeltnis = Ausdruck::Div(
            Box::new(Ausdruck::Groesse(port.groesse)),
            Box::new(Ausdruck::Zahl(*x0)),
        );
        if (port.exponent - 1.0).abs() > 0.0 {
            Ausdruck::Pot(
                Box::new(verhaeltnis),
                Box::new(Ausdruck::Zahl(port.exponent)),
            )
        } else {
            verhaeltnis
        }
    };
    let links = bezug
        .iter()
        .map(faktor)
        .reduce(|a, b| Ausdruck::Mul(Box::new(a), Box::new(b)))
        .unwrap_or(Ausdruck::Zahl(1.0));
    (links, Ausdruck::Zahl(1.0))
}

/// Fehler eines Teils, nach dem ein weiterer Anlauf sinnvoll ist.
fn wiederholbar(fehler: &RechenFehler) -> bool {
    match fehler {
        RechenFehler::NichtAuswertbar { .. }
        | RechenFehler::Singulaer { .. }
        | RechenFehler::KeineKonvergenz { .. }
        | RechenFehler::Fallsprung { .. }
        | RechenFehler::KeinFall { .. } => true,
        RechenFehler::FehlenderWert { .. }
        | RechenFehler::NichtEndlich { .. }
        | RechenFehler::NichtPositiv { .. }
        | RechenFehler::AusserhalbBereich { .. }
        | RechenFehler::KeineLoesung { .. }
        | RechenFehler::KeineGleichung { .. }
        | RechenFehler::AusserhalbKennlinie { .. }
        | RechenFehler::AbtastungAusserhalb(_)
        | RechenFehler::AbtastungVertauscht { .. }
        | RechenFehler::AbtastungWeg { .. }
        | RechenFehler::AbtastungVermutet(_)
        | RechenFehler::AbtastungStrahl { .. }
        | RechenFehler::AbleitungSprung(_)
        | RechenFehler::OhneBezug { .. }
        | RechenFehler::NichtInMenge { .. }
        | RechenFehler::WahlFehlt { .. }
        | RechenFehler::ZeileUnbestimmt { .. }
        | RechenFehler::Verlauf(_)
        | RechenFehler::Umgeklappt { .. }
        | RechenFehler::Intern(_) => false,
    }
}

/// `n`-tes Glied der Van-der-Corput-Folge zur Basis `basis`, in (0, 1) für `n >= 1`.
fn van_der_corput(mut n: u32, basis: u32) -> f64 {
    let mut wert = 0.0;
    let mut stelle = 1.0 / f64::from(basis);
    while n > 0 {
        wert += f64::from(n % basis) * stelle;
        n /= basis;
        stelle /= f64::from(basis);
    }
    wert
}

fn groesster_betrag(werte: impl Iterator<Item = f64>) -> f64 {
    werte.fold(0.0, |m, x| m.max(x.abs()))
}

/// Jede Zeile ist kleiner als die Toleranz oder liegt im Rundungsrauschen.
fn geloest(reste: &[Rest]) -> bool {
    reste
        .iter()
        .all(|r| r.wert.abs() < TOLERANZ.max(4.0 * r.rauschen))
}

/// Wie [`geloest`], mit mehr Spielraum, wenn kein Abstieg mehr möglich ist.
fn im_rauschen(reste: &[Rest]) -> bool {
    reste
        .iter()
        .all(|r| r.wert.abs() < (1e3 * TOLERANZ).max(64.0 * r.rauschen))
}

/// Zeilen, die kleiner als dieser Anteil der größten Matrixzahl sind, gelten als Rauschen.
const RELATIV_ZEILE: f64 = 1e-13;

/// Werte der Maße (`knoepfe`, dichter Index), mit denen die Zeilen am Stand `werte0` erfüllt
/// sind: Gauss-Newton über alle Maße zugleich (ein Maß steht oft in mehreren Zeilen, eine
/// Zeile kann mehrere Maße haben, etwa `r2 - r1`). Ein Hauch Rückbindung an den Wert in
/// `werte0` hält Maße ohne eigene Zeile fest. `None`, wenn die Rechnung scheitert.
fn masse_am_start(
    zeilen: &[&Zeile],
    knoepfe: &[usize],
    werte0: &[f64],
    start: &[f64],
) -> Option<Vec<f64>> {
    let mut stand = werte0.to_vec();
    let mut stapel = Vec::new();
    let mut masse = start.to_vec();
    let mut rest_bei = |masse: &[f64]| -> Option<Vec<f64>> {
        for (&k, &x) in knoepfe.iter().zip(masse) {
            *stand.get_mut(k)? = x;
        }
        zeilen
            .iter()
            .map(|z| z.rest(&stand, &mut stapel).map(|r| r.differenz))
            .collect()
    };
    let n = masse.len();
    for _ in 0..20 {
        let rest = rest_bei(&masse)?;
        let groesst = rest.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
        let mass = masse.iter().fold(1.0_f64, |m, x| m.max(x.abs()));
        if groesst < 1e-12 * mass {
            break;
        }
        let mut spalten: Vec<Vec<f64>> = Vec::with_capacity(n);
        for j in 0..n {
            let mut versetzt = masse.clone();
            let schritt = 1e-6 * masse.get(j)?.abs().max(1e-3);
            *versetzt.get_mut(j)? += schritt;
            let neu = rest_bei(&versetzt)?;
            spalten.push(
                neu.iter()
                    .zip(&rest)
                    .map(|(a, b)| (a - b) / schritt)
                    .collect(),
            );
        }
        let mut normal = vec![vec![0.0; n]; n];
        let mut rechts = vec![0.0; n];
        for i in 0..n {
            for j in 0..n {
                let skalar: f64 = spalten
                    .get(i)?
                    .iter()
                    .zip(spalten.get(j)?)
                    .map(|(a, b)| a * b)
                    .sum();
                *normal.get_mut(i)?.get_mut(j)? = skalar;
            }
            *normal.get_mut(i)?.get_mut(i)? += 1e-10;
            *rechts.get_mut(i)? = -spalten
                .get(i)?
                .iter()
                .zip(&rest)
                .map(|(a, b)| a * b)
                .sum::<f64>();
        }
        let schritt = loese_linear(normal, rechts)?;
        for (x, dx) in masse.iter_mut().zip(&schritt) {
            *x += dx;
        }
        if masse.iter().any(|x| !x.is_finite()) {
            return None;
        }
    }
    Some(masse)
}

/// Löst `a x = b` durch Gauß-Elimination mit Spaltenpivot. `None` bei singulärer Matrix
/// oder unpassenden Maßen. Ohne Indexzugriff, der paniken kann.
pub(crate) fn loese_linear(mut a: Vec<Vec<f64>>, b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    if a.len() != n || a.iter().any(|r| r.len() != n) {
        return None;
    }
    // Erweiterte Matrix [a | b].
    for (reihe, bi) in a.iter_mut().zip(b) {
        reihe.push(bi);
    }
    // Zeilen auf gleiche Größe bringen: Zeilen mit sehr verschiedenen Maßstäben (eine
    // Bedingung in Metern neben einer in Newton) sollen die Singularitätsprüfung nicht
    // verfälschen. Die Lösung ändert das nicht. Eine Zeile, die gegen die größte der Matrix
    // verschwindet (Rundungsrauschen), wird nicht aufgeblasen und macht die Matrix singulär.
    let gross = a
        .iter()
        .flat_map(|r| r.iter().take(n))
        .fold(0.0_f64, |m, x| m.max(x.abs()));
    if !gross.is_finite() {
        return None;
    }
    for reihe in &mut a {
        let g = reihe.iter().take(n).fold(0.0_f64, |m, x| m.max(x.abs()));
        if g >= RELATIV_ZEILE * gross && g > 0.0 {
            for x in reihe.iter_mut() {
                *x /= g;
            }
        }
    }
    let groesste = a
        .iter()
        .flat_map(|r| r.iter().take(n))
        .fold(0.0_f64, |m, x| m.max(x.abs()));
    if groesste == 0.0 {
        return None;
    }
    for k in 0..n {
        let rest = a.get_mut(k..)?;
        let (p, _) = rest
            .iter()
            .enumerate()
            .map(|(p, r)| (p, r.get(k).map_or(0.0, |x| x.abs())))
            .max_by(|x, y| x.1.total_cmp(&y.1))?;
        if p != 0 {
            let teil = rest.get_mut(..=p)?;
            if let Some((erste, uebrige)) = teil.split_first_mut()
                && let Some(letzte) = uebrige.last_mut()
            {
                std::mem::swap(erste, letzte);
            }
        }
        let (kopf, unten) = rest.split_first_mut()?;
        let pivot = *kopf.get(k)?;
        if pivot.abs() <= 1e-14 * groesste {
            return None;
        }
        for reihe in unten {
            let faktor = reihe.get(k)? / pivot;
            if faktor != 0.0 {
                for (x, y) in reihe.iter_mut().zip(kopf.iter()).skip(k) {
                    *x -= faktor * y;
                }
            }
        }
    }
    // Rückwärts einsetzen.
    let mut x = vec![0.0; n];
    for k in (0..n).rev() {
        let reihe = a.get(k)?;
        let summe: f64 = reihe
            .iter()
            .zip(&x)
            .skip(k + 1)
            .take(n - k - 1)
            .map(|(aij, xj)| aij * xj)
            .sum();
        let wert = (reihe.get(n)? - summe) / reihe.get(k)?;
        *x.get_mut(k)? = wert;
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gauss_loest_mit_pivot() {
        let a = vec![
            vec![0.0, 2.0, 1.0],
            vec![-1.0, -1.0, 1.0],
            vec![2.0, 2.0, -1.0],
        ];
        let x = loese_linear(a.clone(), vec![3.0, -1.0, 3.0]).unwrap();
        for (reihe, b) in a.iter().zip([3.0, -1.0, 3.0]) {
            let ax: f64 = reihe.iter().zip(&x).map(|(p, q)| p * q).sum();
            assert!((ax - b).abs() < 1e-12);
        }
        assert!(loese_linear(vec![vec![1.0, 2.0], vec![2.0, 4.0]], vec![1.0, 2.0]).is_none());
        assert!(loese_linear(vec![vec![1.0]], vec![1.0, 2.0]).is_none());
    }

    /// Zeilen mit Maßstäben von 1e-6 bis 1e5 sind regulär; die Lösung bleibt dieselbe.
    #[test]
    fn schlecht_skaliert_aber_regulaer() {
        let a = vec![vec![1.0e5, 2.0e5], vec![3.0e-6, 1.0e-6]];
        let x = loese_linear(a, vec![3.0e5, 4.0e-6]).unwrap();
        assert!(
            (x[0] - 1.0).abs() < 1e-9 && (x[1] - 1.0).abs() < 1e-9,
            "{x:?}"
        );
        // Vor der Zeilenskalierung "singulär": Pivot 5e-10 nach der Elimination, Schwelle 1e-9.
        let a = vec![vec![1.0e5, 1.0e5], vec![1.0e-7, 1.0e-7 + 5.0e-10]];
        let x = loese_linear(a, vec![2.0e5, 2.0e-7 + 5.0e-10]).unwrap();
        assert!(
            (x[0] - 1.0).abs() < 1e-6 && (x[1] - 1.0).abs() < 1e-6,
            "{x:?}"
        );
    }

    /// Wirklich singulär bleibt singulär, auch mit Zeilen sehr verschiedener Größe und einer
    /// Zeile nur aus Rauschen.
    #[test]
    fn singulaer_bleibt_singulaer() {
        let a = vec![vec![1.0e5, 2.0e5], vec![1.0e-6, 2.0e-6]];
        assert!(loese_linear(a, vec![1.0, 1.0]).is_none());
        let a = vec![vec![1.0e5, 2.0e5], vec![1.0e-20, -3.0e-21]];
        assert!(loese_linear(a, vec![1.0, 0.0]).is_none());
        let a = vec![vec![1.0, 2.0], vec![0.0, 0.0]];
        assert!(loese_linear(a, vec![1.0, 0.0]).is_none());
    }
}

/// Bewertung eines Nachweises für alle Stellen an Anteilen des Bereichs
/// ([`Loesung::nachweis_an_anteilen`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Nachweisanteile {
    /// Die Laufgröße.
    pub lauf: LaufId,
    /// Stellen in der Einheit der Laufgröße.
    pub x: Vec<f64>,
    /// Auslastung oder Abstand (SI) je Stelle.
    pub werte: Vec<f64>,
    /// `true`: Abstände `rechts − links`; `false`: Auslastungen.
    pub abstand: bool,
}
