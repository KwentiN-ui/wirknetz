//! Antworten des Dienstes.

use serde::{Deserialize, Serialize};

use crate::fall::{Blockinhalt, Fallstand, Segmentstand};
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

/// Was die App über eine Größe zeigt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroesseInfo {
    /// Name.
    pub name: GroesseName,
    /// Einheit als Text.
    pub einheit: String,
    /// Beschreibung, leer wenn keine angegeben ist.
    pub beschreibung: String,
    /// Bereich, falls im Modell angegeben; eine Seite darf offen sein.
    pub bereich: Option<Grenzen>,
    /// Wertart: positiv oder mit Vorzeichen (Bereich mit unterer Grenze ≤ 0 oder nach
    /// unten offen).
    pub wertart: Wertart,
    /// Herkunft aus Teilen.
    pub herkunft: Herkunft,
    /// Welche Werte die Größe annimmt.
    pub menge: crate::Wertemenge,
    /// Ein Anschluss ihres Bausteins (`port` statt `quantity`): am Rand jedes Teils
    /// sichtbar.
    #[serde(default)]
    pub anschluss: bool,
    /// Rolle für Verläufe: Laufgröße (`domain t [s] 0..T`), Verlauf über einer
    /// (`quantity x(t)`) oder keine.
    #[serde(default)]
    pub lauf: Laufrolle,
    /// Die Formel der Kurzform `quantity A [m^2] = Formel` (rechte Seite), wenn die Zeile
    /// der Größe eine trägt: Die Ebene zeigt sie im Knoten statt eines eigenen Blocks.
    #[serde(default)]
    pub formel: Option<String>,
    /// Die Verläufe, die die Formel der Kurzform an einzelnen Stellen liest
    /// (`quantity x0 [m] = x(0)`): Für sie ist die Größe eine Randbedingung.
    #[serde(default)]
    pub randbedingung_fuer: Vec<GroesseName>,
    /// Ein Glied eines Anschlusses mit Art (`a.s` von `port a: Flange`): Einheit, Bereich
    /// und Beschreibung kommen aus der Art, außen zeigt das Teil nur den Anschluss `a`.
    #[serde(default)]
    pub glied_von: Option<Box<Gliedvon>>,
    /// Die Variantentabelle, deren Spalte die Größe ist (`variants W: E [GPa]`): Sie wird
    /// nur über die Zeile der Tabelle gesetzt, nicht als eigener Punktwert.
    #[serde(default)]
    pub spalte: Option<Spaltenauskunft>,
}

/// Wozu eine Größe als Spalte einer Variantentabelle gehört.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spaltenauskunft {
    /// Die Tabelle (`Werkstoff`, bei Teilen mit Teilname: `s1.Werkstoff`).
    pub tabelle: String,
    /// Ob die Spalte eine Formel enthält (sonst nur Zahlen).
    pub formel: bool,
}

/// Der Anschluss mit Art, zu dem eine Größe als Glied gehört.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gliedvon {
    /// Der Anschluss (`a`).
    pub anschluss: String,
    /// Seine Art (`Flange`).
    pub art: String,
    /// Alle Glieder des Anschlusses mit vollem Namen (`a.s`, `a.F`).
    pub glieder: Vec<GroesseName>,
}

/// Die Rolle einer Größe für Verläufe (Konzept `konzept_dgl.md`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Laufrolle {
    /// Eine gewöhnliche Größe: eine Zahl.
    #[default]
    Keine,
    /// Eine Laufgröße (Domain): Verläufe laufen über sie, zwischen den Grenzen `von..bis`
    /// (Formeln in ihrer Einheit, etwa `0` und `T`).
    Laufgroesse {
        /// Untere Grenze als Text.
        von: String,
        /// Obere Grenze als Text.
        bis: String,
    },
    /// Eine geteilte Laufgröße ohne Spanne (`domain Time [s]`): die Frage gibt die Spanne.
    Geteilt,
    /// Ein Verlauf über der Laufgröße dieses Namens (`x(t)`).
    Verlauf {
        /// Name der Laufgröße.
        lauf: String,
    },
}

impl Laufrolle {
    /// Das Zeichen, wie es der Knoten im Bild zeigt: `x(t)` für einen Verlauf,
    /// `t ∈ 0 … T` für eine Laufgröße, sonst `name`. Der Dienst misst den Kasten danach.
    #[must_use]
    pub fn zeichen(&self, name: &str) -> String {
        match self {
            Self::Verlauf { lauf } => format!("{name}({lauf})"),
            Self::Laufgroesse { von, bis } => format!("{name} ∈ {von} … {bis}"),
            Self::Geteilt | Self::Keine => name.to_owned(),
        }
    }
}

/// Wertart einer Größe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Wertart {
    /// Nur positive Werte (der Normalfall).
    Positiv,
    /// Auch null und negative Werte; der Bereich gibt den Maßstab.
    MitVorzeichen,
}

/// Bereich einer Größe: untere und obere Grenze; die untere ist für Größen mit Vorzeichen
/// null oder negativ.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bereich {
    /// Untere Grenze.
    pub unten: f64,
    /// Obere Grenze.
    pub oben: f64,
}

/// Bereich einer Größe im Modell: zwei Grenzen, von denen eine fehlen darf (`0..` ist nach
/// oben offen, `..50` nach unten). Mindestens eine ist da.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Grenzen {
    /// Untere Grenze; `None`, wenn der Bereich nach unten offen ist.
    pub unten: Option<f64>,
    /// Obere Grenze; `None`, wenn der Bereich nach oben offen ist.
    pub oben: Option<f64>,
}

impl Grenzen {
    /// Beide Grenzen als geschlossener Bereich; `None`, wenn eine Seite offen ist.
    #[must_use]
    pub fn geschlossen(&self) -> Option<Bereich> {
        Some(Bereich {
            unten: self.unten?,
            oben: self.oben?,
        })
    }

    /// `true`, wenn der Wert im Bereich liegt (Grenzen eingeschlossen).
    #[must_use]
    pub fn enthaelt(&self, wert: f64) -> bool {
        self.unten.is_none_or(|u| u <= wert) && self.oben.is_none_or(|o| wert <= o)
    }

    /// Maßstab einer Größe mit Vorzeichen wie im Kern (`Bereich::massbreite`): die Breite
    /// eines geschlossenen Bereichs, bei einer offenen Seite der Betrag der vorhandenen
    /// Grenze, mindestens 1.
    #[must_use]
    pub fn massbreite(&self) -> f64 {
        match (self.unten, self.oben) {
            (Some(u), Some(o)) => o - u,
            (Some(g), None) | (None, Some(g)) => g.abs().max(1.0),
            (None, None) => 1.0,
        }
    }

    /// Vorgabespanne um `x0` wie im Kern (`Bereich::spanne_um`): geschlossen der ganze
    /// Bereich, eine offene Seite so weit über `x0` hinaus wie die vorhandene Grenze auf der
    /// anderen Seite entfernt ist, mindestens eine [`Grenzen::massbreite`].
    #[must_use]
    pub fn spanne_um(&self, x0: f64) -> (f64, f64) {
        let weit = |grenze: f64| (x0 - grenze).abs().max(self.massbreite());
        match (self.unten, self.oben) {
            (Some(u), Some(o)) => (u, o),
            (Some(u), None) => (u, x0.max(u) + weit(u)),
            (None, Some(o)) => (x0.min(o) - weit(o), o),
            (None, None) => (x0 - self.massbreite(), x0 + self.massbreite()),
        }
    }

    /// Als Text `von..bis` mit `zahl`; eine offene Seite bleibt leer (`0..`, `..50`).
    #[must_use]
    pub fn text(&self, zahl: impl Fn(f64) -> String) -> String {
        format!(
            "{}..{}",
            self.unten.map(&zahl).unwrap_or_default(),
            self.oben.map(&zahl).unwrap_or_default()
        )
    }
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
    /// Fallblock oder Stufentabelle: je Fall eine Gleichung.
    Fallblock,
    /// Kennlinie aus Stützpunkten.
    Kennlinie,
    /// Spalte eines Katalogs: setzt ihre Größe auf den Wert der gewählten Zeile.
    Katalog,
}

/// Was die App über einen Block zeigt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlockInfo {
    /// Name, mit Herkunft (Modell oder Zusatzblock).
    pub name: Blockkennung,
    /// Wissensform.
    pub form: BlockForm,
    /// Inhalt als Text in einer Zeile, etwa `W = b*h^2/6`; bei Fallblock und Kennlinie eine
    /// Zusammenfassung zum Suchen.
    pub formel: String,
    /// Fälle oder Kennlinie, sonst nur die Formel.
    pub inhalt: Blockinhalt,
    /// Herkunft aus Teilen; ein Zusatzblock steht direkt in der Frage.
    pub herkunft: Herkunft,
    /// Die Verläufe, die der Block an einzelnen Stellen liest (`w(L)`, `der(w)(0)`,
    /// `jump(V, a)`): Für sie ist er eine Rand- oder Übergangsbedingung.
    #[serde(default)]
    pub randbedingung_fuer: Vec<GroesseName>,
    /// Die Zeilen des Blocks (`block Name:` mit Folgezeilen). Ein einzeiliger Block hat genau
    /// eine Zeile ohne Namen; leer nur bei Angaben, die der Dienst nicht für ein Bild baut
    /// (Zusatzblöcke, Auswahl in Fragen).
    #[serde(default)]
    pub zeilen: Vec<Blockzeile>,
}

/// Höhe des Kopfs eines Knotens mit mehreren Zeilen im Bild der Ebene.
pub const GRUPPE_KOPF: f64 = 26.0;
/// Höhe einer Zeile in einem Knoten mit mehreren Zeilen (eingeklappt: die eine Zeile mit der
/// Zahl der Gleichungen).
pub const GRUPPE_ZEILE: f64 = 17.0;

impl BlockInfo {
    /// Ob der Block mehrere Zeilen hat (`block Name:` mit Folgezeilen): Sein Name ist dann
    /// der der Gruppe, nicht der eines Blocks des Modells.
    #[must_use]
    pub fn ist_gruppe(&self) -> bool {
        self.zeilen
            .first()
            .is_some_and(|z| z.block.als_str() != self.name.name().als_str())
    }
}

/// Eine Zeile eines Blocks mit mehreren Zeilen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Blockzeile {
    /// Der Block der Zeile im Modell (`Gruppe: Zeile`); bei einem einzeiligen Block sein
    /// eigener Name. Die Auswahl der Zeile ist dieser Block.
    pub block: BlockName,
    /// Der Zeilenname, wenn die Zeile einen trägt.
    pub name: Option<String>,
    /// Wissensform der Zeile (Gleichung, Nachweis, frühe Form).
    pub form: BlockForm,
    /// Inhalt der Zeile als Text in einer Zeile.
    pub formel: String,
    /// Die Größen der Zeile mit ihrer Beschreibung.
    pub groessen: Vec<Zeilengroesse>,
    /// Zeile der Datei (ab 1), in der die Zeile steht; 0, wenn unbekannt.
    #[serde(default)]
    pub zeile: usize,
}

/// Eine Größe in einer [`Blockzeile`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Zeilengroesse {
    /// Name in der Ebene.
    pub name: GroesseName,
    /// Beschreibung der Größe; leer, wenn keine da ist.
    pub beschreibung: String,
}

impl Antwort {
    /// Die Ergebnisse mit Zahl, in der Reihenfolge der Frage.
    pub fn mit_zahl(&self) -> impl Iterator<Item = &Ergebnis> {
        self.ergebnisse
            .iter()
            .filter_map(crate::Fruehergebnis::mit_zahl)
    }

    /// Die Ergebnisse ohne Zahl, in der Reihenfolge der Frage.
    pub fn ohne_zahl(&self) -> impl Iterator<Item = &crate::OhneZahl> {
        self.ergebnisse
            .iter()
            .filter_map(crate::Fruehergebnis::ohne_zahl)
    }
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
    /// Ein Stärke-Block enthält eine Größe mit Vorzeichen; ein Potenzgesetz verbindet nur
    /// positive Größen.
    StaerkeMitVorzeichen {
        /// Zeile, ab 1 gezählt.
        zeile: usize,
        /// Der Block.
        block: BlockName,
        /// Die Größe mit Vorzeichen.
        groesse: GroesseName,
    },
}

/// Zustand eines Modells im Dienst.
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
    /// Die Größe mit ihren Angaben, damit die App sie ohne Nachladen in die Frage
    /// übernehmen kann.
    pub groesse: GroesseInfo,
    /// Ihr Wert.
    pub wert: f64,
    /// `true`, wenn der Wert schon aus den übrigen Werten des Punkts folgt (Kern:
    /// `Punktrolle::Folge`). Beim Übernehmen wird er nicht bekannt, sonst wäre die Frage
    /// überbestimmt; als Startwert dient er weiter.
    pub folge: bool,
}

/// Ein Punkt des Modells zur Vorbelegung.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PunktInfo {
    /// Name.
    pub name: PunktName,
    /// Alle Werte des Punkts: wer ihn übernimmt, braucht jeden (eine Kappung ließe die
    /// Frage still unbestimmt).
    pub werte: Vec<PunktWert>,
    /// Gewählte Zeilen von Auswahlen.
    pub wahlen: Vec<crate::Wahl>,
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

/// Form der Wirkung einer Größe `x` auf eine Größe `z`, nach ihren Wertarten.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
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

/// Lokaler Einfluss einer Größe auf eine andere: Wert in seiner Form, mit Richtung.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Einfluss {
    /// Form des Werts.
    pub form: Wirkform,
    /// Wert in dieser Form.
    pub wert: f64,
    /// Richtung.
    pub richtung: Richtung,
}

/// Beitrag eines Blocks zu einem Einfluss (Waage), in der Form des Einflusses.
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
    /// Einfluss.
    pub einfluss: Einfluss,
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
    /// Wie genau der Wert gilt; auf Stärke eine Näherung um [`Antwort::bezug`].
    pub kennzeichnung: crate::Kennzeichnung,
    /// Bei einer Größe mit Wertemenge die erlaubten Werte um den stetigen Wert.
    pub nachbarn: Option<crate::Nachbarn>,
}

/// Eine Stütze: bekannte Größe mit ihrem Einfluss.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stuetze {
    /// Die bekannte Größe.
    pub bekannt: GroesseName,
    /// Einfluss.
    pub einfluss: Einfluss,
}

/// Stützen einer gesuchten Größe, nach Betrag des bezogenen Einflusses absteigend.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stuetzen {
    /// Die gesuchte Größe.
    pub gesucht: GroesseName,
    /// Rangfolge.
    pub liste: Liste<Stuetze>,
    /// Die Wahlen, von denen die gesuchte Größe abhängt; eine Auswahl steht hier als
    /// Wahl, nie als Zahl.
    pub wahlen: Vec<crate::Wahl>,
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
    /// Faktor, mit dem die positive Größe zu multiplizieren ist, bis die Grenze erreicht
    /// ist (Auslastung 1 oder Abstand null).
    Faktor(f64),
    /// Wert, den die Größe mit Vorzeichen an der Grenze hätte.
    Wert(f64),
    /// Der Faktor läge außerhalb von 0,1 bis 10, der Wert außerhalb des Bereichs; so weit
    /// trägt die erste Näherung nicht.
    Fern,
    /// Die Größe hat keinen Einfluss auf den Nachweis.
    KeinEinfluss,
}

/// Abstand über eine bekannte Größe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AbstandErsterOrdnung {
    /// Die bekannte Größe.
    pub bekannt: GroesseName,
    /// Einfluss der Größe auf die Auslastung oder den Abstand.
    pub einfluss: Einfluss,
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

/// Spielraum eines Nachweises mit einer Größe mit Vorzeichen: statt einer Auslastung der
/// Abstand zulässige minus beanspruchte Seite, in der Einheit der Ungleichung.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spielraum {
    /// Linke Seite.
    pub links: f64,
    /// Rechte Seite.
    pub rechts: f64,
    /// Abstand; erfüllt bei ≥ 0.
    pub abstand: f64,
    /// Erfüllt oder verletzt.
    pub zustand: Zustand,
    /// Abstände zur Grenze je bekannter Größe.
    pub abstaende: Liste<AbstandErsterOrdnung>,
}

/// Bewertung eines auswertbaren Nachweises.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Bewertung {
    /// Auslastung, wenn keine Größe mit Vorzeichen vorkommt.
    Auslastung(Reichweite),
    /// Abstand, sonst.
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

    /// Abstände zur Grenze je bekannter Größe.
    #[must_use]
    pub fn abstaende(&self) -> &Liste<AbstandErsterOrdnung> {
        match self {
            Self::Auslastung(r) => &r.abstaende,
            Self::Abstand(s) => &s.abstaende,
        }
    }
}

/// Bewertung eines Nachweises.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NachweisStand {
    /// Bewertet, mit Auslastung oder Abstand.
    Bewertet(Bewertung),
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
/// nennt, damit die App nichts nachladen muss.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Verzeichnis {
    /// Größen.
    pub groessen: Vec<GroesseInfo>,
    /// Blöcke.
    pub bloecke: Vec<BlockInfo>,
    /// Auswahlen und Kataloge.
    pub auswahlen: Vec<crate::AuswahlInfo>,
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

    /// Angaben zu einer Auswahl.
    #[must_use]
    pub fn auswahl(&self, name: &crate::AuswahlName) -> Option<&crate::AuswahlInfo> {
        self.auswahlen.iter().find(|a| &a.name == name)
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
    /// Teile, bei denen der gewählte Startpunkt nicht erreicht wurde: Der Kern löste sie erst
    /// mit einem weiteren Anlauf oder ohne die Startwerte, und mindestens eine Unbekannte,
    /// die der Punkt belegt, liegt deutlich anderswo. Die gezeigte Lösung kann eine andere
    /// sein als die gewählte (oder dieselbe, wenn es nur eine gibt).
    #[serde(default)]
    pub start_verfehlt: usize,
    /// Weitere Anläufe über alle Teile.
    pub anlaeufe: u32,
}

/// Antwort auf eine Frage der Art "Verhalten", in fester Gestalt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Antwort {
    /// Stand des Modellordners, auf dem gerechnet ist, und ob das Modell dort Fehler hat
    /// (dann ist mit seinem letzten guten Stand gerechnet).
    pub rechenstand: crate::Rechenstand,
    /// Das Modell.
    pub modell: ModellName,
    /// Größe des Ausschnitts.
    pub ausschnitt: Ausschnitt,
    /// Woher die Startwerte der Teile kamen und wie viele weitere Anläufe nötig waren.
    pub start_auskunft: Startauskunft,
    /// Startpunkt, falls einer genannt war.
    pub start: Option<PunktName>,
    /// Ergebnis je gesuchter Größe, in der Reihenfolge der Frage: mit Zahl (Wert und
    /// Exponenten mit Waage) oder ohne Zahl (Tendenzen).
    pub ergebnisse: Vec<crate::Fruehergebnis>,
    /// Der Punkt, um den Werte mit Zahl genähert sind, wenn einer auf einer Stärke steht.
    pub bezug: Option<PunktName>,
    /// Die Wahlen der Auswahlen im Ausschnitt, wie gerechnet (aus Frage und Startpunkt).
    pub wahlen: Vec<crate::Wahl>,
    /// Bekannte Größen mit Wertemenge und Auswahlen im Ausschnitt: Für sie gibt es
    /// „Was die Nachbarwahl ändert“ ([`crate::WirkungAnfrage`]).
    pub nachbarquellen: Vec<crate::Wirkungsquelle>,
    /// Was fehlt für Zahlen: Blöcke unterhalb von Stärke im Ausschnitt, in
    /// Lösungsreihenfolge; leer, wenn jede gesuchte Größe eine Zahl hat.
    pub heben: Vec<Blockkennung>,
    /// Stützen je gesuchter Größe.
    pub stuetzen: Vec<Stuetzen>,
    /// Reichweite je Nachweis.
    pub nachweise: Vec<Nachweis>,
    /// Gewählte Nachweise, die nicht bewertet sind, weil eine gesuchte Größe keine Zahl hat.
    pub nicht_bewertet: Vec<crate::NichtBewertet>,
    /// Stand je Fallblock des Ausschnitts.
    pub faelle: Liste<Fallstand>,
    /// Aktives Segment je Kennlinie des Ausschnitts.
    pub segmente: Liste<Segmentstand>,
    /// Zusatzblöcke der Frage, die nicht in die Antwort eingehen: Ungleichungen, die nicht
    /// als Nachweis genannt sind, und Gleichungen außerhalb des Ausschnitts.
    pub ungenutzte_zusatzbloecke: Vec<BlockName>,
    /// Was an der Frage überzählig ist (ein Hinweis, die Antwort gilt trotzdem).
    #[serde(default)]
    pub ueberzaehlig: Ueberzaehlig,
    /// Gewählte Nachweise, die sich mit der Frage nicht auswerten lassen, weil eine ihrer
    /// Größen (meist die Grenze) keinen Wert hat. Die Antwort gilt ohne sie.
    #[serde(default)]
    pub nicht_auswertbar: Vec<NichtAuswertbar>,
    /// Gesuchte Größen, die unbestimmt bleiben, während die übrigen beantwortet sind: je
    /// Größe, was bekannt sein müsste.
    #[serde(default)]
    pub unbestimmt: Vec<crate::Fehlt>,
    /// Gelöste Verläufe je Laufgröße (Felder wie `w(x)`), leer ohne Verläufe.
    #[serde(default)]
    pub laeufe: Vec<crate::Laufbild>,
    /// Warum Einflüsse und Grenzabstände fehlen (bei Verläufen: das System ist an der
    /// Lösung singulär oder nicht ableitbar), in Worten; `None`, wenn sie da sind. Die
    /// Listen sind dann leer.
    #[serde(default)]
    pub einfluss_offen: Option<String>,
    /// Hinweise zu abgetasteten Skizzen, deren Eckpunkte nach dem Lösen auseinanderliegen.
    #[serde(default)]
    pub abtasthinweise: Vec<Abtasthinweis>,
    /// Angaben zu allen genannten Größen und Blöcken.
    pub verzeichnis: Verzeichnis,
}

/// Zwei Eckpunkte einer abgetasteten Skizze, die in der Zeichnung auf derselben Stelle lagen
/// und nach dem Lösen auseinanderliegen: Der Abschnitt dazwischen fehlt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Abtasthinweis {
    /// Der Satz des Kerns.
    pub text: String,
    /// Name der Skizze.
    pub skizze: String,
    /// Die Zeile, die beide zusammenhält (`vertical B C`), als Korrektur zum Einfügen; leer,
    /// wenn die Skizze sie schon hat.
    pub zeile: String,
}

/// Ein gewählter Nachweis, der die Frage unbestimmt machte und darum weggelassen ist.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NichtAuswertbar {
    /// Der Nachweis.
    pub nachweis: BlockName,
    /// Was ihm fehlt: je unbestimmter Größe die Vorschläge, was bekannt sein müsste.
    pub fehlt: Vec<crate::Fehlt>,
}

/// Überzähliges an einer Frage: bekannte Größen ohne Wirkung und Stellen, an denen ein Block
/// eine schon festliegende Größe ein zweites Mal festlegt.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Ueberzaehlig {
    /// Bekannte Größen, die auf keine gesuchte Größe und keinen gewählten Nachweis wirken.
    pub nicht_gebraucht: Vec<GroesseName>,
    /// Überbestimmte Stellen außerhalb des Ausschnitts.
    pub stellen: Vec<Ueberbestimmt>,
}

impl Ueberzaehlig {
    /// Nichts ist überzählig.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nicht_gebraucht.is_empty() && self.stellen.is_empty()
    }
}

/// Eine überbestimmte Stelle: Ein Block legt eine Größe fest, die die Bekannten schon
/// festlegen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ueberbestimmt {
    /// Der Block.
    pub block: Blockkennung,
    /// Die beteiligten bekannten Größen.
    pub bekannte: Vec<GroesseName>,
    /// Ob die Werte zueinander passen.
    pub stand: Widerspruchsstand,
}

/// Passen die Werte an einer überbestimmten Stelle zusammen?
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Widerspruchsstand {
    /// Beide Seiten stimmen im Rahmen der Lösertoleranz.
    Stimmt,
    /// Die Seiten weichen ab: linke und rechte Seite, relative Abweichung.
    Widerspricht {
        /// Linke Seite.
        links: f64,
        /// Rechte Seite.
        rechts: f64,
        /// Relative Abweichung.
        relativ: f64,
    },
    /// Lässt sich nicht beziffern (eine Größe folgt erst aus anderen Bekannten).
    OhneZahl,
}

/// Die geteilte Laufgröße eines Modells ohne Spanne (`domain Time [s]`, K9): was die Frage
/// für ihre Zeile „Zeit“ braucht.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Zeitangaben {
    /// Die geteilte Laufgröße (`Time`).
    pub lauf: GroesseInfo,
    /// Ob ein Block eine Ableitung über sie nennt (Masse, Kondensator …): Stationär sind
    /// diese Speicher eingeschwungen.
    pub speicher: bool,
    /// Größen, die es nur mit Zeitspanne gibt (Anfangswerte, Kennwerte über der Zeit):
    /// Stationär bestimmt sie kein Block.
    pub nur_mit_spanne: Vec<GroesseName>,
    /// Die Anfangswerte (`a.s(0) = s_0`), eine Teilmenge von `nur_mit_spanne`.
    pub anfangswerte: Vec<Anfangswertinfo>,
}

/// Ein Anfangswert: Der Block `w(0) = w_0` oder `der(w, n)(0) = w_0` bestimmt ihn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Anfangswertinfo {
    /// Die Größe `w_0`.
    pub groesse: GroesseInfo,
    /// Der Verlauf `w`.
    pub verlauf: GroesseName,
    /// Ordnung der Ableitung, 0 für `w(0)`.
    pub ordnung: u8,
}
