//! Antworten des Servers.

use serde::{Deserialize, Serialize};

use crate::herkunft::Herkunft;
use crate::kennung::{BlockName, Blockkennung, GroesseName, ModellName, PunktName};

/// Eine begrenzte Liste: höchstens [`crate::HOECHSTENS`] Einträge und die Gesamtzahl.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Liste<T> {
    eintraege: Vec<T>,
    gesamt: usize,
}

impl<T> Liste<T> {
    /// Nimmt die ersten [`crate::HOECHSTENS`] Einträge und zählt alle.
    pub fn aus(alle: impl IntoIterator<Item = T>) -> Self {
        let mut eintraege = Vec::new();
        let mut gesamt = 0;
        for eintrag in alle {
            if eintraege.len() < crate::HOECHSTENS {
                eintraege.push(eintrag);
            }
            gesamt += 1;
        }
        Self { eintraege, gesamt }
    }

    /// Liste aus bereits begrenzten Einträgen und der Gesamtzahl; überzählige Einträge
    /// werden abgeschnitten.
    #[must_use]
    pub fn begrenzt(mut eintraege: Vec<T>, gesamt: usize) -> Self {
        eintraege.truncate(crate::HOECHSTENS);
        let gesamt = gesamt.max(eintraege.len());
        Self { eintraege, gesamt }
    }

    /// Die gezeigten Einträge.
    #[must_use]
    pub fn eintraege(&self) -> &[T] {
        &self.eintraege
    }

    /// Zahl aller Einträge, auch der nicht gezeigten.
    #[must_use]
    pub fn gesamt(&self) -> usize {
        self.gesamt
    }

    /// Zahl der nicht gezeigten Einträge.
    #[must_use]
    pub fn weggelassen(&self) -> usize {
        self.gesamt.saturating_sub(self.eintraege.len())
    }
}

/// Art einer Größe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Art {
    /// Wir legen den Wert fest.
    Waehlbar,
    /// Muss für alle Werte des Bereichs gelten.
    Abzudecken,
    /// Ohne unseren Einfluss.
    Unsicher,
    /// Keine Art angegeben: folgt aus dem Modell.
    Folgt,
}

/// Was der Browser über eine Größe zeigt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroesseInfo {
    /// Name.
    pub name: GroesseName,
    /// Einheit als Text.
    pub einheit: String,
    /// Art.
    pub art: Art,
    /// Beschreibung, leer wenn keine angegeben ist.
    pub beschreibung: String,
    /// Bereich, falls im Modell angegeben.
    pub bereich: Option<Bereich>,
    /// Herkunft aus Teilen.
    pub herkunft: Herkunft,
}

/// Bereich einer Größe: untere und obere Grenze, beide positiv.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bereich {
    /// Untere Grenze.
    pub unten: f64,
    /// Obere Grenze.
    pub oben: f64,
}

/// Wissensform eines Blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BlockForm {
    /// Abhängigkeit ohne weiteres Wissen.
    Abhaengigkeit,
    /// Waage (Richtung).
    Waage,
    /// Stärke (Exponenten).
    Staerke,
    /// Gleichung.
    Gleichung,
    /// Ungleichung.
    Ungleichung,
}

/// Was der Browser über einen Block zeigt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockInfo {
    /// Name, mit Herkunft (Modell oder Zusatzblock).
    pub name: Blockkennung,
    /// Wissensform.
    pub form: BlockForm,
    /// Inhalt als Text, etwa `W = b*h^2/6`.
    pub formel: String,
    /// Herkunft aus Teilen; ein Zusatzblock steht direkt in der Frage.
    pub herkunft: Herkunft,
}

/// Warum ein Modell nicht geladen ist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LadeFehler {
    /// Die Datei ließ sich nicht lesen.
    Datei {
        /// Meldung des Betriebssystems.
        text: String,
    },
    /// Der Text ist kein gültiges Modell.
    Lesen {
        /// Zeile, ab 1 gezählt.
        zeile: usize,
        /// Meldung des Kerns.
        text: String,
    },
}

/// Zustand eines Modells auf dem Server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModellZustand {
    /// Geladen und bereit für Fragen.
    Geladen {
        /// Zahl der Größen.
        groessen: usize,
        /// Zahl der Blöcke.
        bloecke: usize,
        /// Zahl der Punkte.
        punkte: usize,
    },
    /// Nicht geladen.
    Fehlerhaft(LadeFehler),
}

/// Ein Eintrag der Modellliste.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModellEintrag {
    /// Name.
    pub name: ModellName,
    /// Zustand.
    pub zustand: ModellZustand,
}

/// Ein Wert eines Punkts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PunktWert {
    /// Die Größe mit ihren Angaben, damit der Browser sie ohne Nachladen in die Frage
    /// übernehmen kann.
    pub groesse: GroesseInfo,
    /// Ihr Wert.
    pub wert: f64,
}

/// Ein Punkt des Modells zur Vorbelegung.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PunktInfo {
    /// Name.
    pub name: PunktName,
    /// Werte, höchstens [`crate::HOECHSTENS`].
    pub werte: Liste<PunktWert>,
}

/// Richtung, in die eine gesuchte Größe einer bekannten folgt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Richtung {
    /// Wächst die bekannte Größe, wächst die gesuchte.
    Steigt,
    /// Wächst die bekannte Größe, fällt die gesuchte.
    Faellt,
    /// Kein Einfluss.
    KeinEinfluss,
}

/// Lokaler Exponent `d ln z / d ln x` mit Richtung.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Exponent {
    /// Wert.
    pub wert: f64,
    /// Richtung.
    pub richtung: Richtung,
}

/// Beitrag eines Blocks zu einem Exponenten (Waage).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Beitrag {
    /// Der Block.
    pub block: Blockkennung,
    /// Sein Beitrag; positiv steigert, negativ senkt.
    pub wert: f64,
}

/// Wirkung einer bekannten Größe auf eine gesuchte.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wirkung {
    /// Die bekannte Größe.
    pub bekannt: GroesseName,
    /// Exponent.
    pub exponent: Exponent,
    /// Waage: Beiträge der Blöcke, nach Betrag absteigend.
    pub waage: Liste<Beitrag>,
}

/// Ergebnis für eine gesuchte Größe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ergebnis {
    /// Die gesuchte Größe.
    pub gesucht: GroesseName,
    /// Ihr Wert am Ort.
    pub wert: f64,
    /// Wirkung jeder bekannten Größe des Ausschnitts.
    pub wirkungen: Liste<Wirkung>,
}

/// Eine Stütze: bekannte Größe mit ihrem Exponenten.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stuetze {
    /// Die bekannte Größe.
    pub bekannt: GroesseName,
    /// Exponent.
    pub exponent: Exponent,
}

/// Stützen einer gesuchten Größe, nach Betrag des Exponenten absteigend.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stuetzen {
    /// Die gesuchte Größe.
    pub gesucht: GroesseName,
    /// Rangfolge.
    pub liste: Liste<Stuetze>,
}

/// Zustand eines Nachweises.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Zustand {
    /// `links <= rechts`.
    Erfuellt,
    /// `links > rechts`.
    Verletzt,
}

/// Abstand zur Grenze über eine bekannte Größe, Näherung erster Ordnung.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Abstand {
    /// Faktor, mit dem die Größe zu multiplizieren ist, bis die Auslastung 1 erreicht.
    Faktor(f64),
    /// Der Faktor läge außerhalb von 0,1 bis 10; so weit trägt die erste Näherung nicht.
    Fern,
    /// Die Größe hat keinen Einfluss auf die Auslastung.
    KeinEinfluss,
}

/// Abstand über eine bekannte Größe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AbstandErsterOrdnung {
    /// Die bekannte Größe.
    pub bekannt: GroesseName,
    /// Exponent der Auslastung über diese Größe.
    pub exponent: Exponent,
    /// Abstand in erster Näherung.
    pub abstand: Abstand,
}

/// Reichweite eines Nachweises am Ort.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reichweite {
    /// Linke Seite.
    pub links: f64,
    /// Rechte Seite.
    pub rechts: f64,
    /// Auslastung `links / rechts`.
    pub auslastung: f64,
    /// Erfüllt oder verletzt.
    pub zustand: Zustand,
    /// Abstände je bekannter Größe.
    pub abstaende: Liste<AbstandErsterOrdnung>,
}

/// Bewertung eines Nachweises.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NachweisStand {
    /// Bewertet.
    Bewertet(Reichweite),
    /// Am Ort nicht bewertbar; die übrige Antwort gilt.
    NichtBewertbar {
        /// Meldung des Kerns.
        text: String,
    },
}

/// Ein Nachweis der Frage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Nachweis {
    /// Der Ungleichungs-Block.
    pub block: Blockkennung,
    /// Bewertung.
    pub stand: NachweisStand,
}

/// Größe des geprüften Ausschnitts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ausschnitt {
    /// Größen im Ausschnitt (bekannte und unbekannte).
    pub groessen: usize,
    /// Gleichungs-Blöcke im Ausschnitt.
    pub bloecke: usize,
    /// Newton-Schritte der Lösung.
    pub schritte: usize,
}

/// Name, Einheit, Beschreibung und Formeltext aller Größen und Blöcke, die die Antwort
/// nennt, damit der Browser nichts nachladen muss.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Verzeichnis {
    /// Größen.
    pub groessen: Vec<GroesseInfo>,
    /// Blöcke.
    pub bloecke: Vec<BlockInfo>,
}

impl Verzeichnis {
    /// Angaben zu einer Größe.
    #[must_use]
    pub fn groesse(&self, name: &GroesseName) -> Option<&GroesseInfo> {
        self.groessen.iter().find(|g| &g.name == name)
    }

    /// Angaben zu einem Block.
    #[must_use]
    pub fn block(&self, name: &BlockName) -> Option<&BlockInfo> {
        self.bloecke.iter().find(|b| b.name.name() == name)
    }
}

/// Woher die Startwerte kamen: Zahl der Teile je Herkunft und die weiteren Anläufe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Startauskunft {
    /// Teile, deren Unbekannte alle einen Wert aus Startpunkt oder Frage hatten.
    pub aus_werten: usize,
    /// Teile mit mindestens einer Unbekannten in der Mitte ihres Bereichs.
    pub bereichsmitte: usize,
    /// Teile mit mindestens einer Unbekannten ohne Wert und ohne Bereich, gestartet bei 1.
    pub bei_eins: usize,
    /// Teile, die erst ein weiterer Anlauf gelöst hat.
    pub nach_anlauf: usize,
    /// Weitere Anläufe über alle Teile.
    pub anlaeufe: u32,
}

/// Antwort auf eine Frage der Art "Verhalten", in fester Gestalt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Antwort {
    /// Das Modell.
    pub modell: ModellName,
    /// Größe des Ausschnitts.
    pub ausschnitt: Ausschnitt,
    /// Woher die Startwerte der Teile kamen und wie viele weitere Anläufe nötig waren.
    pub start_auskunft: Startauskunft,
    /// Startpunkt, falls einer genannt war.
    pub start: Option<PunktName>,
    /// Ergebnis je gesuchter Größe (Wert und Exponenten mit Waage).
    pub ergebnisse: Vec<Ergebnis>,
    /// Stützen je gesuchter Größe.
    pub stuetzen: Vec<Stuetzen>,
    /// Reichweite je Nachweis.
    pub nachweise: Vec<Nachweis>,
    /// Zusatzblöcke der Frage, die nicht in die Antwort eingehen: Ungleichungen, die nicht
    /// als Nachweis genannt sind, und Gleichungen außerhalb des Ausschnitts.
    pub ungenutzte_zusatzbloecke: Vec<BlockName>,
    /// Angaben zu allen genannten Größen und Blöcken.
    pub verzeichnis: Verzeichnis,
}
