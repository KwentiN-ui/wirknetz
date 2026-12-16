//! Bild einer Ebene (M18 A5): die Elemente eines Bausteins oder der obersten Ebene eines
//! Modells, unaufgelöst, mit einer Lage ohne Frage. Der Dienst rechnet die Lage, die
//! App zeichnet nur.

use serde::{Deserialize, Serialize};

use crate::antwort::{BlockInfo, GroesseInfo, Zustand};
use crate::bild::{Kasten, KnotenNr};
use crate::datei::{DateiPfad, Rechenstand};
use crate::diskret::AuswahlInfo;
use crate::fehler::FrageFehler;
use crate::frage::Frage;
use crate::herkunft::Gleichsetzung;
use crate::kennung::{BausteinName, ModellName, TeilName, TeilPfad};

/// Welche Ebene einer Datei.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Ebenenwahl {
    /// Die oberste Ebene des Modells der Datei.
    Oberste,
    /// Ein Baustein, den die Datei sieht (in ihr oder in einer genutzten Datei).
    Baustein(BausteinName),
}

/// Anfrage des Bilds einer Ebene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EbenenAnfrage {
    /// Die Datei, deren zuletzt fehlerfrei gelesener Stand gezeichnet wird. Bei einem
    /// Baustein bestimmt sie, welche Verwendungen er hat.
    pub datei: DateiPfad,
    /// Die Ebene.
    pub ebene: Ebenenwahl,
    /// Nur die Elemente, deren Kasten dieses Fenster der Lage schneidet; ohne Fenster alle.
    /// Die Lage ist dieselbe wie ohne Fenster.
    pub fenster: Option<Kasten>,
    /// Eine Frage an das Modell der Datei: Dann nennt die Antwort je Element Rolle und Wert,
    /// für jede Verwendung getrennt. Die Lage ändert sich dadurch nicht.
    pub frage: Option<Frage>,
    /// Mit Fenster: das Fenster um dieses Element legen (Schreibweise wie in der Adresse,
    /// `art:name`, etwa `groesse:f_80`), Größe des Fensters wie angefragt.
    #[serde(default)]
    pub um: Option<String>,
    /// Ohne Frage, auf der obersten Ebene: der Punkt, an dem das Bild den Kurzstatus der
    /// Teile zeigt (größte Auslastung ihrer Nachweise, Werte der Kennwerte im Symbol).
    #[serde(default)]
    pub punkt: Option<crate::PunktName>,
    /// Blöcke mit mehreren Zeilen (Namen der Gruppen), die das Bild eingeklappt zeigt: Ihr
    /// Knoten ist nur so hoch wie sein Kopf mit der Zahl der Gleichungen.
    #[serde(default)]
    pub eingeklappt: Vec<String>,
}

/// Erste und letzte Zeile eines Elements in seiner Datei, ab 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Zeilen {
    /// Erste Zeile.
    pub erste: usize,
    /// Letzte Zeile.
    pub letzte: usize,
}

/// Ein Teil eines anderen Bausteins, das den gezeichneten einsetzt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Einsatz {
    /// Der äußere Baustein.
    pub baustein: BausteinName,
    /// Das Teil in ihm.
    pub teil: TeilName,
}

/// Eine Verwendung eines Bausteins in einem Modell des Ordners.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Verwendung {
    /// Das Modell.
    pub modell: ModellName,
    /// Pfad des Teils im Modell.
    pub pfad: TeilPfad,
}

/// Was über der Ebene steht.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ebenenkopf {
    /// Die Ebene, wie angefragt.
    pub ebene: Ebenenwahl,
    /// Die Datei, in der die Ebene steht (bei einem Baustein aus einer genutzten Datei
    /// diese).
    pub datei: DateiPfad,
    /// Zeilen der Ebene in ihrer Datei: beim Baustein von `component` bis `end`, bei der
    /// obersten Ebene die ganze Datei.
    pub zeilen: Zeilen,
    /// Verwendungen im Modell der angefragten Datei, in der Reihenfolge des Baums der Teile;
    /// leer für die oberste Ebene und für einen Baustein aus einer Bibliothek.
    pub verwendungen: Vec<TeilPfad>,
    /// Verwendungen in allen Modellen des Ordners, die den Baustein aus derselben Datei
    /// lesen, das Modell der angefragten Datei zuerst; leer für die oberste Ebene.
    pub alle_verwendungen: Vec<Verwendung>,
    /// Teile anderer Bausteine, die diesen einsetzen.
    pub eingesetzt_in: Vec<Einsatz>,
    /// Nur für die oberste Ebene: die Bausteine, die in dieser Datei stehen (eine
    /// Bibliotheksdatei hat oft nur sie).
    #[serde(default)]
    pub bausteine: Vec<BausteinName>,
    /// Bausteine, die sich auf dieser Ebene als Teil einsetzen lassen: alle, die das Modell
    /// der Datei kennt (auch aus genutzten Dateien), ohne die Ebene selbst und ohne die,
    /// die sie verwenden.
    #[serde(default)]
    pub einsetzbar: Vec<Bausteinwahl>,
    /// In der Ebene eines Bausteins: sein Symbol (leer ohne Abschnitt `symbol`) und die
    /// Namen seiner Anschlüsse, zum Zeichnen des Symbols.
    #[serde(default)]
    pub symbol: Option<Symbolbild>,
    /// Die Anschlüsse des Bausteins (nur in seiner Ebene).
    #[serde(default)]
    pub anschluesse: Vec<String>,
}

/// Ein Baustein zum Einsetzen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bausteinwahl {
    /// Name.
    pub name: BausteinName,
    /// Seine Anschlüsse in der Reihenfolge des Texts.
    pub anschluesse: Vec<String>,
    /// Die Datei, in der er steht, wenn es nicht die Datei der Ebene ist.
    pub aus: Option<DateiPfad>,
    /// Die Kommentarzeilen (`# …`) direkt über seiner Kopfzeile, ohne `#`; leer ohne.
    #[serde(default)]
    pub beschreibung: String,
    /// Sein Symbol (ohne Abschnitt `symbol`: `None`), für die Vorschau.
    #[serde(default)]
    pub symbol: Option<Symbolbild>,
    /// Kein Baustein, sondern eine Anschlussart (`connector … end`): ihre Glieder. Sie
    /// lässt sich nicht als Teil einsetzen, sondern als `port name: Art` in einem
    /// Baustein ([`crate::Befehl::AnschlussAnlegen`]).
    #[serde(default)]
    pub anschlussart: Option<Vec<Artglied>>,
    /// Ein Speicher (leitet einen Verlauf über eine geteilte Laufgröße wie `Time` ab):
    /// Die Bibliothek zeigt ein Uhrzeichen.
    #[serde(default)]
    pub speicher: bool,
}

impl Bausteinwahl {
    /// Ob es eine Anschlussart ist (kein Baustein).
    #[must_use]
    pub fn ist_anschlussart(&self) -> bool {
        self.anschlussart.is_some()
    }
}

/// Ein Glied einer Anschlussart, für die Bibliothek.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artglied {
    /// Name (`s`).
    pub name: String,
    /// Einheit, wie sie dasteht (`mm`).
    pub einheit: String,
    /// `flow`: summiert sich im Knoten zu null.
    pub fluss: bool,
    /// Beschreibung in der Sprache der Oberfläche; leer ohne.
    pub beschreibung: String,
}

/// Ein Werkzeug (etwa eine Skizze) als ein Knoten der Ebene; seine inneren Größen und
/// Blöcke zeigt es nicht einzeln, das Werkzeug selbst öffnet sie.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WerkzeugInfo {
    /// Art.
    pub art: crate::Werkzeugart,
    /// Name in der Ebene.
    pub name: String,
    /// Beschreibung aus dem Kopf.
    pub beschreibung: Option<String>,
    /// Umriss als Vorschau: Linienzüge im Feld −1..1 (y nach unten, Seitenverhältnis
    /// erhalten), ohne Hilfslinien.
    pub umriss: Vec<Vec<[f64; 2]>>,
    /// Im Bild einer Frage: Die Skizze steht an einem Skizzenplatz, aber keine gewählte Zeile
    /// wählt sie (abgeblendet zeichnen).
    #[serde(default)]
    pub abgeblendet: bool,
}

/// Ein Element der Ebene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Ebenenelement {
    /// Eine Größe der Ebene, mit Beschreibung, Einheit und Art; Name wie in der Ebene.
    Groesse(GroesseInfo),
    /// Ein Block mit Wissensform und Inhalt als Text (ohne die Spalten eines Katalogs:
    /// die zeigt der Katalog).
    Block(BlockInfo),
    /// Eine Auswahl oder ein Katalog, dieser mit höchstens
    /// [`crate::KATALOG_ZEILEN_BILD`] Zeilen seiner Tabelle.
    Auswahl(AuswahlInfo),
    /// Ein Werkzeug als ein Knoten mit seinem Umriss.
    Werkzeug(WerkzeugInfo),
    /// Ein Teil als Kasten.
    Teil {
        /// Name in der Ebene.
        name: TeilName,
        /// Der eingesetzte Baustein.
        baustein: BausteinName,
        /// Zahl der Verwendungen dieses Bausteins im Modell der angefragten Datei.
        verwendungen: usize,
        /// Die übergebenen Größen.
        gleichgesetzt: Vec<Gleichsetzung>,
        /// Größen des Teils (voller Name, etwa `links.p`), die Blöcke dieser Ebene
        /// verwenden, ohne dass sie übergeben sind.
        #[serde(default)]
        aussen_benutzt: Vec<crate::GroesseName>,
        /// Die Plätze am Rand: erst die Anschlüsse des Bausteins in der Reihenfolge des
        /// Texts, dann die übrigen Größen, die von außen benutzt werden (gestrichelt).
        /// Wo sie sitzen, sagt [`anschlussplatz`].
        #[serde(default)]
        anschluesse: Vec<Teilanschluss>,
        /// Das Symbol seines Bausteins; `None` ohne Abschnitt `symbol` (dann ein Kasten).
        #[serde(default)]
        symbol: Option<Symbolbild>,
        /// Nachweise im Baustein, auch in seinen Teilen: Das Bild zeigt sie als Marke am
        /// Teil, damit keiner übersehen wird.
        #[serde(default)]
        nachweise: usize,
        /// Der Baustein ist ein Speicher (leitet einen Verlauf über eine geteilte
        /// Laufgröße wie `Time` ab): Das Bild zeigt ein Uhrzeichen.
        #[serde(default)]
        speicher: bool,
    },
}

/// Das Symbol eines Bausteins (Abschnitt `symbol`): Formen im Feld −100..100 (y nach
/// unten), in Zeichenreihenfolge (die letzte liegt vorn), und die Plätze der Anschlüsse.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Symbolbild {
    /// Die Formen.
    pub formen: Vec<Symbolform>,
    /// Anschluss (Name der Größe im Baustein) und sein Platz im Feld.
    pub plaetze: Vec<(String, (i32, i32))>,
}

/// Eine Form im Symbol, Koordinaten im Feld.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Symbolform {
    /// Zwei gegenüberliegende Ecken.
    Rechteck {
        /// Eine Ecke.
        von: (i32, i32),
        /// Die gegenüberliegende.
        bis: (i32, i32),
        /// Gefüllt.
        gefuellt: bool,
    },
    /// Mitte und Halbachsen.
    Ellipse {
        /// Mitte.
        mitte: (i32, i32),
        /// Halbachse nach rechts.
        rx: i32,
        /// Halbachse nach unten.
        ry: i32,
        /// Gefüllt.
        gefuellt: bool,
    },
    /// Ein Linienzug (mindestens zwei Punkte).
    Linie {
        /// Seine Punkte.
        punkte: Vec<(i32, i32)>,
    },
    /// Ein geschlossenes Vieleck (mindestens drei Punkte).
    Vieleck {
        /// Seine Ecken.
        punkte: Vec<(i32, i32)>,
        /// Gefüllt.
        gefuellt: bool,
    },
    /// Ein Text um seine Mitte.
    Text {
        /// Mitte.
        mitte: (i32, i32),
        /// Schrifthöhe im Feld.
        hoehe: i32,
        /// Der Inhalt, wie er im Text steht (mit `{name}`, `{component}`, `{x}`).
        inhalt: String,
        /// Der Inhalt in Stücken.
        stuecke: Vec<Symboltextstueck>,
    },
}

/// Ein Stück eines Texts im Symbol.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Symboltextstueck {
    /// Fester Text.
    Fest(String),
    /// Der Name des Teils.
    Name,
    /// Der Name des Bausteins.
    Baustein,
    /// Eine Größe des Bausteins (ohne Frage ihr Formelzeichen).
    Groesse(String),
}

/// Seitenlänge des Kastens eines Teils mit Symbol (das Feld −100..100 füllt ihn).
pub const SYMBOL_KASTEN: f64 = 120.0;

/// Ein Punkt des Felds im Kasten eines Teils mit Symbol.
#[must_use]
pub fn symbolpunkt(kasten: &Kasten, (x, y): (i32, i32)) -> (f64, f64) {
    (
        kasten.x + (f64::from(x) + 100.0) / 200.0 * kasten.breite,
        kasten.y + (f64::from(y) + 100.0) / 200.0 * kasten.hoehe,
    )
}

/// Ein Platz am Rand eines Teils.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Teilanschluss {
    /// Name der Größe im Baustein.
    pub name: String,
    /// Ihre Beschreibung, leer ohne.
    pub beschreibung: String,
    /// Ihre Einheit.
    pub einheit: String,
    /// Ein Anschluss des Bausteins; sonst eine andere Größe, die von außen benutzt wird
    /// (gestrichelt).
    pub anschluss: bool,
    /// Die Größe der Ebene, der sie übergeben ist.
    pub aussen: Option<crate::GroesseName>,
    /// Ihr Platz im Symbol des Bausteins (Feld −100..100), wenn es einen nennt.
    #[serde(default)]
    pub symbolort: Option<(i32, i32)>,
    /// Für einen Anschluss mit Art (`port a: Flange`): die Art. Der Platz steht dann für
    /// alle Glieder (`a.s`, `a.F`), `aussen` nennt den Anschluss, an dem er hängt.
    #[serde(default)]
    pub art: Option<Anschlussartbild>,
    /// Ist die Größe Spalte einer Variantentabelle des Bausteins: deren Name. Dann bindet man
    /// nicht sie, sondern die Tabelle (`s1.Werkstoff`).
    #[serde(default)]
    pub spalte_von: Option<String>,
}

/// Die Art eines Anschlusses mit Art am Platz eines Teils.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Anschlussartbild {
    /// Der Name der Art (`Flange`).
    pub name: String,
    /// Ob sie einen Fluss hat.
    pub fluss: bool,
    /// Ob der Anschluss offen ist: mit Fluss, aber mit keinem anderen verbunden.
    pub offen: bool,
    /// Die Glieder der Art, wie sie heißen (`s`, `F`).
    pub glieder: Vec<String>,
}

/// Höhe des Kopfs eines Teils (Name und Baustein) über den Plätzen seiner Anschlüsse.
pub const TEIL_KOPF: f64 = 40.0;
/// Abstand der Plätze am Rand eines Teils.
pub const TEIL_ANSCHLUSS: f64 = 18.0;

/// Reihen der Plätze eines Teils mit `anzahl` Plätzen (links und rechts je eine Spalte).
#[must_use]
pub fn anschlussreihen(anzahl: usize) -> usize {
    anzahl.div_ceil(2)
}

/// Mitte des Platzes `nr` von `anzahl` am Rand des Teils im Kasten `kasten`, und ob er links
/// sitzt: die erste Hälfte links von oben nach unten, die zweite rechts.
#[must_use]
pub fn anschlussplatz(kasten: &Kasten, nr: usize, anzahl: usize) -> (f64, f64, bool) {
    let reihen = anschlussreihen(anzahl);
    let links = nr < reihen;
    let reihe = if links { nr } else { nr - reihen };
    let y = kasten.y
        + TEIL_KOPF
        + (f64::from(u32::try_from(reihe).unwrap_or(0)) + 0.5) * TEIL_ANSCHLUSS;
    let x = if links {
        kasten.x
    } else {
        kasten.x + kasten.breite
    };
    (x, y, links)
}

/// Mitten der Plätze eines Teils im Kasten `kasten`, und ob sie links sitzen. `ziele` nennt
/// je Platz die Mitte der Größe, der er übergeben ist: Ein Platz sitzt auf der Seite seines
/// Ziels (höchstens so viele je Seite, wie der Kasten Reihen fasst, mindestens
/// [`anschlussreihen`]; was nicht passt, wechselt die Seite) und
/// innerhalb der Seite in der Reihenfolge der Ziele von oben nach unten, damit sich Linien
/// nicht kreuzen. Plätze ohne Ziel behalten ihre Seite aus [`anschlussplatz`].
#[must_use]
pub fn anschlussplaetze(kasten: &Kasten, ziele: &[Option<(f64, f64)>]) -> Vec<(f64, f64, bool)> {
    /// Ein Platz auf dem Weg zu seiner Seite.
    struct Platz {
        nr: usize,
        links: bool,
        /// Sortierschlüssel in der Seite: y des Ziels, sonst des Platzes von heute.
        y: f64,
        /// x des Ziels, sonst die Mitte des Teils.
        x: f64,
    }
    let n = ziele.len();
    // So viele Reihen, wie der Kasten fasst, mindestens die halbe Zahl der Plätze.
    let fasst = ((kasten.hoehe - TEIL_KOPF - 6.0) / TEIL_ANSCHLUSS).floor();
    let fasst = if fasst.is_finite() && fasst > 0.0 {
        format!("{fasst:.0}").parse::<usize>().unwrap_or(0)
    } else {
        0
    };
    let reihen = anschlussreihen(n).max(fasst.min(n));
    let mitte = kasten.x + kasten.breite / 2.0;
    let wunsch: Vec<Platz> = ziele
        .iter()
        .enumerate()
        .map(|(nr, z)| {
            let (_, y, links) = anschlussplatz(kasten, nr, n);
            match z {
                Some((zx, zy)) => Platz {
                    nr,
                    links: *zx < mitte,
                    y: *zy,
                    x: *zx,
                },
                None => Platz {
                    nr,
                    links,
                    y,
                    x: mitte,
                },
            }
        })
        .collect();
    let (mut links, mut rechts): (Vec<Platz>, Vec<Platz>) =
        wunsch.into_iter().partition(|p| p.links);
    // Zu viele auf einer Seite: die mit dem fernsten Ziel wechseln.
    links.sort_by(|a, b| a.x.total_cmp(&b.x));
    while links.len() > reihen {
        if let Some(p) = links.pop() {
            rechts.push(p);
        }
    }
    rechts.sort_by(|a, b| b.x.total_cmp(&a.x));
    while rechts.len() > reihen {
        if let Some(p) = rechts.pop() {
            links.push(p);
        }
    }
    let mut plaetze = vec![(0.0, 0.0, true); n];
    for (seite, mut liste) in [(true, links), (false, rechts)] {
        liste.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.nr.cmp(&b.nr)));
        for (reihe, p) in liste.iter().enumerate() {
            let y = kasten.y
                + TEIL_KOPF
                + (f64::from(u32::try_from(reihe).unwrap_or(0)) + 0.5) * TEIL_ANSCHLUSS;
            let x = if seite {
                kasten.x
            } else {
                kasten.x + kasten.breite
            };
            if let Some(ziel) = plaetze.get_mut(p.nr) {
                *ziel = (x, y, seite);
            }
        }
    }
    plaetze
}

/// Ein Element mit seinem Platz.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ebenenknoten {
    /// Das Element.
    pub element: Ebenenelement,
    /// Platz in der Lage (linke obere Ecke, Breite, Höhe); Kästen überdecken sich nicht.
    pub kasten: Kasten,
    /// Zeilen des Elements in der Datei der Ebene.
    pub zeilen: Zeilen,
    /// Bei einem Teil: die Plätze seiner Anschlüsse in der Reihenfolge von
    /// [`Ebenenelement::Teil`]`::anschluesse`, jeder auf der Seite, zu der seine Linie führt.
    #[serde(default)]
    pub plaetze: Vec<Platzlage>,
    /// Bei einem Teil mit Symbol: wie die Anordnung das Symbol gedreht oder gespiegelt hat
    /// (Schaltpläne). Plätze und Formen drehen mit, Texte bleiben aufrecht.
    #[serde(default)]
    pub drehung: Drehung,
    /// Der Platz steht im Text (`@ x, y`): Der Kasten sitzt genau dort, mit der Mitte auf dem
    /// Platz.
    #[serde(default)]
    pub platz_fest: bool,
    /// `rotate` oder `mirror` stehen im Text: Die Anordnung wählt die Drehung nicht selbst.
    #[serde(default)]
    pub drehung_fest: bool,
}

/// Drehung eines Knotens im Bild: erst gespiegelt (links und rechts getauscht), dann
/// `viertel` Vierteldrehungen im Uhrzeigersinn. Steht sie im Text (`rotate`, `mirror`), gilt
/// sie; sonst wählt sie die Anordnung (Schaltpläne).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Drehung {
    /// Vierteldrehungen im Uhrzeigersinn (0..4).
    pub viertel: u8,
    /// Vor der Drehung links und rechts getauscht.
    pub gespiegelt: bool,
}

impl Drehung {
    /// Alle acht Lagen, die ungedrehte zuerst.
    pub const ALLE: [Self; 8] = [
        Self::neu(0, false),
        Self::neu(0, true),
        Self::neu(1, false),
        Self::neu(1, true),
        Self::neu(3, false),
        Self::neu(3, true),
        Self::neu(2, false),
        Self::neu(2, true),
    ];

    /// Die Lage aus Vierteln und Spiegelung.
    #[must_use]
    pub const fn neu(viertel: u8, gespiegelt: bool) -> Self {
        Self {
            viertel: viertel % 4,
            gespiegelt,
        }
    }

    /// Ob das Symbol unverändert steht.
    #[must_use]
    pub const fn ist_keine(self) -> bool {
        self.viertel.is_multiple_of(4) && !self.gespiegelt
    }

    /// Ein Punkt des Felds (Mitte 0, 0) nach Spiegelung und Drehung.
    #[must_use]
    pub fn wende(self, (x, y): (f64, f64)) -> (f64, f64) {
        let x = if self.gespiegelt { -x } else { x };
        match self.viertel % 4 {
            1 => (-y, x),
            2 => (-x, -y),
            3 => (y, -x),
            _ => (x, y),
        }
    }

    /// Wie [`Self::wende`] für ganzzahlige Feldpunkte.
    #[must_use]
    pub fn wende_feld(self, (x, y): (i32, i32)) -> (i32, i32) {
        let x = if self.gespiegelt { -x } else { x };
        match self.viertel % 4 {
            1 => (-y, x),
            2 => (-x, -y),
            3 => (y, -x),
            _ => (x, y),
        }
    }

    /// Die Umformung für SVG (rechts zuerst angewandt): Drehung nach Spiegelung.
    #[must_use]
    pub fn svg(self) -> String {
        let mut s = String::new();
        if !self.viertel.is_multiple_of(4) {
            s = format!(" rotate({})", u32::from(self.viertel % 4) * 90);
        }
        if self.gespiegelt {
            s.push_str(" scale(-1 1)");
        }
        s
    }
}

/// Art einer Verbindung.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Verbindungsart {
    /// Ein Block verwendet eine Größe (`a` Block, `b` Größe oder das Teil, in dem sie
    /// liegt).
    Port,
    /// Ein Fallblock fragt eine Auswahl ab (`a` Block, `b` Auswahl).
    Wahl,
    /// Eine Spalte eines Katalogs (`a` Katalog, `b` Größe).
    Spalte,
    /// Einem Teil ist eine Größe oder Auswahl übergeben (`a` Teil, `b` Größe oder Auswahl),
    /// `innen` ist ihr Name im Baustein.
    Uebergabe {
        /// Name im Baustein.
        innen: String,
    },
    /// Ein Block verwendet die Größe `innen` eines Teils über ihren Pfad (`a` Block, `b`
    /// Teil); die Linie endet an ihrem Platz.
    Teilgroesse {
        /// Name im Baustein.
        innen: String,
    },
}

/// Die Enden einer Verbindung `art` von `a` nach `b`, die an einem Platz am Rand eines
/// Teils liegen (je Element mit seinen Plätzen): die Übergabe am Teil `a` (und am Teil `b`,
/// wenn sie einen Pfad in dieses nennt, `n = s1.n`), die Teilgröße am Teil `b`.
#[must_use]
pub fn platzenden(
    a: (&Ebenenelement, &[Platzlage]),
    b: (&Ebenenelement, &[Platzlage]),
    art: &Verbindungsart,
) -> (Option<Platzlage>, Option<Platzlage>) {
    let ende = |(e, plaetze): (&Ebenenelement, &[Platzlage]), innen: &str| match e {
        Ebenenelement::Teil { anschluesse, .. } => anschluesse
            .iter()
            .position(|p| p.name == innen)
            .and_then(|nr| plaetze.get(nr).copied()),
        _ => None,
    };
    match art {
        Verbindungsart::Uebergabe { innen } => {
            let aussen = match a.0 {
                Ebenenelement::Teil { anschluesse, .. } => anschluesse
                    .iter()
                    .find(|p| &p.name == innen)
                    .and_then(|p| p.aussen.clone()),
                _ => None,
            };
            let am_b = match (b.0, aussen) {
                (Ebenenelement::Teil { name, .. }, Some(g)) => g
                    .als_str()
                    .strip_prefix(name.als_str())
                    .and_then(|r| r.strip_prefix(crate::PFAD_TRENNER))
                    .and_then(|x| ende(b, x)),
                _ => None,
            };
            (ende(a, innen), am_b)
        }
        Verbindungsart::Teilgroesse { innen } => (None, ende(b, innen)),
        _ => (None, None),
    }
}

/// Zeile der Variantentabelle im Knoten (Höhe): Name, Zeile am Punkt, dann je Spalte eine.
pub const TABELLENZEILE: f64 = 15.0;

/// Höhe der Mitte der Zeile der Spalte `nr` einer Variantentabelle über der Oberkante ihres
/// Knotens: dort enden die Linien der Spalte.
#[must_use]
pub fn spaltenzeile_dy(nr: usize) -> f64 {
    (f64::from(u32::try_from(nr).unwrap_or(u32::MAX)) + 3.1) * TABELLENZEILE - 4.0
}

/// Ein Platz am Rand eines Teils im Bild: Mitte und Seite.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Platzlage {
    /// Waagrecht.
    pub x: f64,
    /// Senkrecht.
    pub y: f64,
    /// Am linken Rand (sonst am rechten).
    pub links: bool,
    /// Oben oder unten am gedrehten Symbol: Die Linie verlässt den Platz senkrecht, der
    /// Name steht rechts daneben.
    #[serde(default)]
    pub senkrecht: bool,
}

/// Punkt im Linienzug einer Verbindung.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Wegpunkt {
    /// Waagrecht.
    pub x: f64,
    /// Senkrecht.
    pub y: f64,
}

/// Eine Verbindung zwischen zwei Elementen, ungerichtet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Verbindung {
    /// Erstes Ende (siehe [`Verbindungsart`]).
    pub a: KnotenNr,
    /// Zweites Ende.
    pub b: KnotenNr,
    /// Art.
    pub art: Verbindungsart,
    /// Bei einem Block mit mehreren Zeilen an einem Ende: die Zeilen (Nummern in
    /// [`BlockInfo::zeilen`]), die diese Verbindung nennen; sonst leer.
    #[serde(default)]
    pub zeilen: Vec<usize>,
    /// Der ganze Linienzug vom Rand von `a` (oder seinem Platz) zum Rand von `b`, nur
    /// waagrechte und senkrechte Stücke. Leer: gerade Linie von Mitte zu Mitte (nur, wenn
    /// der Dienst keinen Weg legen konnte).
    pub weg: Vec<Wegpunkt>,
}

/// Die Lage einer Ebene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ebenenlage {
    /// Breite der ganzen Lage (auch mit Fenster).
    pub breite: f64,
    /// Höhe der ganzen Lage.
    pub hoehe: f64,
    /// Die Elemente (im Fenster).
    pub knoten: Vec<Ebenenknoten>,
    /// Verbindungen zwischen ihnen.
    pub verbindungen: Vec<Verbindung>,
    /// Verbindungen von einem Element im Fenster zu einem außerhalb, als Stummel.
    pub stummel: Vec<Stummel>,
    /// Elemente außerhalb des Fensters.
    pub ausserhalb: usize,
    /// Das Fenster, das der Dienst benutzt hat (um [`EbenenAnfrage::um`] gelegt); ohne
    /// Fenster `None`.
    #[serde(default)]
    pub fenster: Option<Kasten>,
    /// Sichtbare Knotenpunkte, an denen ein gebündelter Strang (mehrere Verbindungen zu
    /// derselben Größe oder demselben Platz) zu einem Ende abzweigt.
    #[serde(default)]
    pub abzweige: Vec<Abzweig>,
}

/// Ein Knotenpunkt eines gebündelten Strangs: Hier zweigt eine Leitung ab.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Abzweig {
    /// Ort in der Lage.
    pub ort: Wegpunkt,
    /// Welche Art Leitung abzweigt (bestimmt die Farbe wie die der Linie).
    pub art: Abzweigart,
}

/// Art der Leitungen an einem [`Abzweig`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Abzweigart {
    /// Übergaben an Teile (wie [`Verbindungsart::Uebergabe`]).
    Uebergabe,
    /// Alle anderen Linien (Blöcke an Größen, Kataloge, Auswahlen).
    Kante,
}

/// Eine Verbindung aus dem Fenster hinaus: das Element drinnen und der Kasten des
/// Elements draußen, damit die Oberfläche die Richtung zeichnen kann.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stummel {
    /// Das Element im Fenster.
    pub innen: KnotenNr,
    /// Kasten des Elements außerhalb.
    pub aussen: Kasten,
    /// Art der Verbindung; `innen` ist das Ende, das die Art als `a` oder `b` nennt, wie
    /// bei [`Verbindung`].
    pub art: Verbindungsart,
    /// Ob das Element im Fenster das Ende `a` der Verbindung ist.
    pub innen_ist_a: bool,
}

impl Ebenenlage {
    /// Knoten zur Nummer.
    #[must_use]
    pub fn knoten(&self, nr: KnotenNr) -> Option<&Ebenenknoten> {
        self.knoten.get(nr.stelle())
    }
}

/// Rolle und Wert eines Elements in der Antwort einer Frage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Elementwert {
    /// Bekannt mit dem Wert, wie in der Frage eingegeben.
    Bekannt {
        /// Wert als Text.
        wert: String,
    },
    /// Gesucht, mit Zahl, wenn die Antwort eine hat.
    Gesucht {
        /// Wert am Ort.
        wert: Option<f64>,
    },
    /// Nachweis, mit Zustand, wenn bewertet.
    Nachweis {
        /// Erfüllt oder verletzt.
        zustand: Option<Zustand>,
        /// Auslastung `links / rechts`, wenn bewertet und ohne Größe mit Vorzeichen; für
        /// den Balken am Nachweis im Bild.
        #[serde(default)]
        auslastung: Option<f64>,
    },
    /// Weder bekannt noch gesucht noch Nachweis, aber im Ausschnitt der Frage: eine Größe,
    /// die auf dem Weg zur Antwort mitgerechnet wird, oder ein Block, den die Antwort
    /// braucht. Was keinen Wert hat, liegt außerhalb des Ausschnitts.
    ImAusschnitt,
    /// Wie [`Elementwert::ImAusschnitt`], mit dem Wert, den die Größe beim Lösen bekam: ein
    /// Zwischenergebnis auf dem Weg zur Antwort.
    Zwischen {
        /// Wert am Ort.
        wert: f64,
    },
}

/// Werte der Elemente in einer Verwendung.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Verwendungswerte {
    /// Pfad der Verwendung; leer für die oberste Ebene.
    pub pfad: TeilPfad,
    /// Wert je Knoten, der in der Frage vorkommt.
    pub werte: Vec<(KnotenNr, Elementwert)>,
    /// Werte der Zeilen eines Blocks mit mehreren Zeilen (Nachweise der Frage): Knoten,
    /// Nummer der Zeile darin, Wert.
    #[serde(default)]
    pub zeilenwerte: Vec<(KnotenNr, usize, Elementwert)>,
    /// Werte der Größen in Teilen, die Blöcke dieser Ebene verwenden
    /// ([`Ebenenelement::Teil`] `aussen_benutzt`), die an Plätzen oder in Texten des Symbols
    /// stehen oder die die Frage als bekannt oder gesucht nennt (in allen Tiefen), mit dem
    /// Namen wie auf dieser Ebene und der Einheit.
    #[serde(default)]
    pub in_teilen: Vec<(crate::GroesseName, Elementwert, String)>,
    /// Nachweise der Frage in Teilen dieser Ebene, je Teil zusammengefasst (Marke am Teil).
    #[serde(default)]
    pub nachweise_in_teilen: Vec<(TeilName, Teilnachweise)>,
}

/// Die Nachweise der Frage in einem Teil (in allen Tiefen), zusammengefasst für die Marke.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Teilnachweise {
    /// Nachweise der Frage im Teil.
    pub anzahl: usize,
    /// Davon verletzt.
    pub verletzt: usize,
    /// Höchste Auslastung unter denen mit Auslastung (ohne Größe mit Vorzeichen).
    pub hoechste: Option<f64>,
    /// Name des Nachweises mit der höchsten Auslastung, im Teil (`Grenze`, `f.Grenze`).
    #[serde(default)]
    pub massgebend: String,
}

/// Das Bild einer Ebene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ebenenbild {
    /// Stand, auf dem gezeichnet ist, und ob die Datei dort Fehler hat (dann ist ihr
    /// letzter guter Stand gezeichnet).
    pub rechenstand: Rechenstand,
    /// Kopfzeile.
    pub kopf: Ebenenkopf,
    /// Lage oder Zahlen.
    pub inhalt: Ebeneninhalt,
    /// Mit Frage: Werte je Verwendung oder der Fehler der Frage.
    pub werte: Option<Result<Vec<Verwendungswerte>, FrageFehler>>,
    /// Hinweise vom Bauen auf dieser Ebene und ihre Bilanz (Scheibe 5, Teil C).
    #[serde(default)]
    pub bau: Bauzustand,
    /// Ohne Frage, mit [`EbenenAnfrage::punkt`]: der Kurzstatus der Teile an diesem Punkt
    /// (nur `in_teilen` und `nachweise_in_teilen` sind belegt).
    #[serde(default)]
    pub am_punkt: Option<Verwendungswerte>,
}

/// Hinweise vom Bauen für eine Ebene und die Bilanz ihrer Freiheiten.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Bauzustand {
    /// Größen der Ebene, die kein Block und kein Teil nennt (sie tragen eine Marke).
    pub ohne_verwendung: Vec<String>,
    /// Größen der Ebene, die nur ein Block nennt, mit diesem Block (ohne Marke).
    pub in_einem_block: Vec<(String, String)>,
    /// Größen der Ebene, die nur aus einem Katalog kommen, mit dem Katalog (B2).
    #[serde(default)]
    pub nur_aus_katalog: Vec<(String, String)>,
    /// Die Bilanz: Größen, Gleichungen, Werte vorzugeben.
    pub bilanz: Option<Bilanz>,
    /// Der Anteil der Werkzeuge an Größen und Gleichungen der Bilanz (schon darin
    /// enthalten), in der Reihenfolge des Texts.
    #[serde(default)]
    pub werkzeuge: Vec<Werkzeuganteil>,
}

/// Bilanz der Freiheiten einer Ebene samt ihrer Teile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bilanz {
    /// Größen.
    pub groessen: usize,
    /// Gleichungen.
    pub gleichungen: usize,
    /// Nachweise.
    pub nachweise: usize,
    /// Werte, die man vorgeben muss (Größen minus Gleichungen; negativ: mehr Gleichungen).
    pub vorzugeben: isize,
}

/// Wie viele Größen und Gleichungen ein Werkzeug (etwa eine Skizze) zur Bilanz beiträgt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Werkzeuganteil {
    /// Art des Werkzeugs.
    pub art: crate::Werkzeugart,
    /// Name des Werkzeugs.
    pub name: String,
    /// Innere Größen und Ergebnisse.
    pub groessen: usize,
    /// Gleichungen des Werkzeugs.
    pub gleichungen: usize,
}

/// Lage einer Ebene oder der Grund, warum keine kommt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Ebeneninhalt {
    /// Die Lage.
    Lage(Ebenenlage),
    /// Mehr als [`crate::GRENZE_BILD`] Elemente im Fenster (oder ohne Fenster in der
    /// Ebene); ein kleineres Fenster gibt ein Bild.
    ZuGross {
        /// Elemente im Fenster.
        elemente: usize,
        /// Verbindungen zwischen ihnen.
        verbindungen: usize,
        /// Die Grenze.
        grenze: usize,
        /// Breite der ganzen Lage.
        breite: f64,
        /// Höhe der ganzen Lage.
        hoehe: f64,
    },
    /// Die Ebene hat mehr als [`GRENZE_EBENE`] Elemente: Es wird keine Lage gerechnet.
    EbeneZuGross {
        /// Elemente der Ebene.
        elemente: usize,
        /// Die Grenze.
        grenze: usize,
    },
}

/// Höchstzahl der Elemente einer Ebene, für die eine Lage gerechnet wird. Die Lage wird
/// immer für die ganze Ebene gerechnet (und je Stand gemerkt), auch wenn ein Fenster nur
/// einen Teil zeigt.
pub const GRENZE_EBENE: usize = 20_000;

/// Breite eines Zeichens der Beschriftung im Bild einer Ebene (Schrift 12 px, reichlich
/// gerechnet). Der Dienst macht Kästen so breit, dass ihr Name hineinpasst; die App kürzt
/// mit derselben Rechnung, was darüber hinausgeht.
pub const ZEICHENBREITE: f64 = 7.5;

/// Freier Rand links und rechts der Beschriftung in ihrem Kasten.
pub const INNENRAND: f64 = 8.0;

/// Breite, die eine Beschriftung aus `zeichen` Zeichen mit ihrem Rand braucht.
#[must_use]
pub fn breite_fuer(zeichen: usize) -> f64 {
    f64::from(u32::try_from(zeichen).unwrap_or(u32::MAX)) * ZEICHENBREITE + 2.0 * INNENRAND
}

/// Wie viele Zeichen in eine Form dieser Breite passen (mindestens eins).
#[must_use]
pub fn zeichen_in(breite: f64) -> usize {
    let n = ((breite - 2.0 * INNENRAND) / ZEICHENBREITE).floor();
    if n.is_finite() && n >= 1.0 {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "abgerundete, positive, endliche Zahl kleiner als die Breite"
        )]
        let z = n as usize;
        z
    } else {
        1
    }
}

/// Warum es kein Bild einer Ebene gibt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum EbenenFehler {
    /// Die Datei gibt es nicht.
    UnbekannteDatei {
        /// Die Datei.
        datei: DateiPfad,
    },
    /// Die Datei hat noch keinen fehlerfreien Stand.
    KeinGuterStand {
        /// Die Datei.
        datei: DateiPfad,
    },
    /// Die Datei sieht keinen Baustein dieses Namens.
    UnbekannterBaustein {
        /// Der Name.
        baustein: BausteinName,
    },
    /// Die Datei hat kein Teil mit diesem Pfad.
    UnbekanntesTeil {
        /// Der Pfad.
        teil: String,
    },
}

impl std::fmt::Display for EbenenFehler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnbekannteDatei { datei } => schreibe!(
                f,
                "Die Datei {datei} gibt es nicht",
                "The file {datei} does not exist"
            ),
            Self::KeinGuterStand { datei } => {
                schreibe!(
                    f,
                    "Die Datei {datei} wurde noch nie ohne Fehler gelesen",
                    "The file {datei} has never been read without errors"
                )
            }
            Self::UnbekannterBaustein { baustein } => {
                schreibe!(
                    f,
                    "Die Datei sieht keinen Baustein {baustein}",
                    "The file sees no component {baustein}"
                )
            }
            Self::UnbekanntesTeil { teil } => {
                schreibe!(
                    f,
                    "Die Datei hat kein Teil {teil}",
                    "The file has no part {teil}"
                )
            }
        }
    }
}

impl std::error::Error for EbenenFehler {}

/// Anfrage der Übersicht einer Datei für den Baum: ihre Bausteine, die Teile (die
/// äußersten oder die Kinder eines Teils) und die Größen für Hinweise im Code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UebersichtAnfrage {
    /// Die Datei.
    pub datei: DateiPfad,
    /// Ohne: die äußersten Teile; mit: die Kinder dieses Teils.
    pub unter: Option<TeilPfad>,
}

/// Ein Baustein, der in einer Datei steht.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BausteinEintrag {
    /// Name.
    pub name: BausteinName,
    /// Zeilen von `component` bis `end`.
    pub zeilen: Zeilen,
    /// Zahl der Verwendungen im Modell der Datei.
    pub verwendungen: usize,
}

/// Ein Teil im Baum.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeilEintrag {
    /// Pfad im Modell.
    pub pfad: TeilPfad,
    /// Name.
    pub name: TeilName,
    /// Der eingesetzte Baustein.
    pub baustein: BausteinName,
    /// Zahl der Teile darin.
    pub kinder: usize,
}

/// Übersicht einer Datei auf ihrem letzten fehlerfreien Stand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dateiuebersicht {
    /// Die Bausteine, die in der Datei stehen, in der Reihenfolge des Texts.
    pub bausteine: Vec<BausteinEintrag>,
    /// Die Teile (äußerste oder Kinder), in der Reihenfolge des Texts.
    pub teile: Vec<TeilEintrag>,
    /// Die Größen der Datei (oberste Ebene und ihre Bausteine) mit Beschreibung, Einheit und
    /// Art, je Name einmal, für Hinweise beim Überfahren im Code.
    pub groessen: Vec<GroesseInfo>,
    /// Die gespeicherten Fragen der Datei (nur ohne [`UebersichtAnfrage::unter`]).
    #[serde(default)]
    pub fragen: Vec<crate::GespeicherteFrage>,
    /// Die Werkzeuge der obersten Ebene der Datei (Skizzen …), in der Reihenfolge des Texts.
    #[serde(default)]
    pub werkzeuge: Vec<crate::WerkzeugEintrag>,
}

#[cfg(test)]
mod tests_beschriftung {
    use super::*;

    #[test]
    fn plaetze_auf_der_seite_ihres_ziels() {
        let k = Kasten {
            x: 0.0,
            y: 0.0,
            breite: 100.0,
            hoehe: 100.0,
        };
        // Vier Plätze: zwei Ziele rechts (unten, oben), eines links, eines ohne Ziel.
        let p = anschlussplaetze(
            &k,
            &[
                Some((300.0, 90.0)),
                Some((300.0, 10.0)),
                Some((-200.0, 50.0)),
                None,
            ],
        );
        assert!(!p[0].2 && !p[1].2, "Ziele rechts: rechte Seite");
        assert!(p[1].1 < p[0].1, "oberes Ziel, oberer Platz");
        assert!(p[2].2, "Ziel links: linke Seite");
        // Drei Ziele rechts, der Kasten fasst zwei Reihen: das nächste wechselt nach links.
        let zwei = Kasten {
            hoehe: TEIL_KOPF + 2.0 * TEIL_ANSCHLUSS + 6.0,
            ..k
        };
        let p = anschlussplaetze(
            &zwei,
            &[Some((300.0, 0.0)), Some((120.0, 0.0)), Some((400.0, 0.0))],
        );
        assert_eq!(p.iter().filter(|x| x.2).count(), 1);
        assert!(p[1].2, "das nächste Ziel wechselt die Seite");
        // Fasst der Kasten drei Reihen, bleiben alle rechts.
        let p = anschlussplaetze(
            &k,
            &[Some((300.0, 0.0)), Some((120.0, 0.0)), Some((400.0, 0.0))],
        );
        assert!(p.iter().all(|x| !x.2));
    }

    #[test]
    fn was_breite_fuer_verlangt_passt_hinein() {
        for n in [1, 5, 18, 40] {
            assert_eq!(zeichen_in(breite_fuer(n)), n);
        }
        assert_eq!(zeichen_in(0.0), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::antwort::{BlockForm, Wertart};
    use crate::fall::Blockinhalt;
    use crate::herkunft::Herkunft;
    use crate::kennung::{BlockName, Blockkennung, GroesseName, TeilName};

    fn hin_und_zurueck<T: Serialize + for<'de> Deserialize<'de> + PartialEq + std::fmt::Debug>(
        x: &T,
    ) {
        let text = serde_json::to_string(x).unwrap();
        let zurueck: T = serde_json::from_str(&text).unwrap();
        assert_eq!(&zurueck, x, "{text}");
    }

    fn nr(i: usize) -> KnotenNr {
        KnotenNr::aus_stelle(i).unwrap()
    }

    #[test]
    #[expect(clippy::too_many_lines, reason = "eine Variante je Zeile")]
    fn jede_variante_ueber_die_leitung() {
        let kasten = Kasten {
            x: 1.0,
            y: 2.0,
            breite: 3.0,
            hoehe: 4.0,
        };
        let datei = DateiPfad::neu("a.wn").unwrap();
        for ebene in [
            Ebenenwahl::Oberste,
            Ebenenwahl::Baustein(BausteinName::neu("Stufe")),
        ] {
            hin_und_zurueck(&EbenenAnfrage {
                datei: datei.clone(),
                ebene,
                fenster: Some(kasten),
                frage: None,
                um: None,
                punkt: None,
                eingeklappt: Vec::new(),
            });
        }
        let zeilen = Zeilen {
            erste: 1,
            letzte: 2,
        };
        let elemente = vec![
            Ebenenelement::Groesse(GroesseInfo {
                name: GroesseName::neu("Q"),
                einheit: "N".into(),
                beschreibung: "Nutzlast".into(),
                bereich: None,
                wertart: Wertart::Positiv,
                herkunft: Herkunft::direkt("Q"),
                menge: crate::Wertemenge::Stetig,
                anschluss: false,
                lauf: crate::Laufrolle::Verlauf { lauf: "t".into() },
                formel: None,
                randbedingung_fuer: Vec::new(),
                glied_von: None,
                spalte: None,
            }),
            Ebenenelement::Block(BlockInfo {
                name: Blockkennung::Modell(BlockName::neu("B")),
                form: BlockForm::Gleichung,
                formel: "b = 2*a".into(),
                inhalt: Blockinhalt::Formel,
                herkunft: Herkunft::direkt("B"),
                randbedingung_fuer: Vec::new(),
                zeilen: Vec::new(),
            }),
            Ebenenelement::Auswahl(AuswahlInfo {
                name: crate::AuswahlName::neu("W"),
                zeilen: crate::Liste::aus(std::iter::empty()),
                katalog: None,
                am_punkt: None,
                weitere: Vec::new(),
            }),
            Ebenenelement::Teil {
                name: TeilName::neu("s1"),
                baustein: BausteinName::neu("Stufe"),
                verwendungen: 2,
                speicher: true,
                gleichgesetzt: vec![Gleichsetzung {
                    innen: "n".into(),
                    aussen: GroesseName::neu("n2"),
                }],
                aussen_benutzt: Vec::new(),
                anschluesse: vec![Teilanschluss {
                    name: "n".into(),
                    beschreibung: String::new(),
                    einheit: "1/s".into(),
                    anschluss: true,
                    aussen: Some(GroesseName::neu("n2")),
                    symbolort: Some((-100, 0)),
                    art: None,
                    spalte_von: None,
                }],
                symbol: Some(Symbolbild {
                    formen: vec![
                        Symbolform::Ellipse {
                            mitte: (0, 0),
                            rx: 80,
                            ry: 60,
                            gefuellt: false,
                        },
                        Symbolform::Text {
                            mitte: (0, 0),
                            hoehe: 30,
                            inhalt: "{name}".into(),
                            stuecke: vec![Symboltextstueck::Name],
                        },
                    ],
                    plaetze: vec![("n".into(), (-100, 0))],
                }),
                nachweise: 1,
            },
        ];
        let lage = Ebenenlage {
            fenster: None,
            breite: 10.0,
            hoehe: 20.0,
            knoten: elemente
                .into_iter()
                .map(|element| Ebenenknoten {
                    element,
                    kasten,
                    zeilen,
                    plaetze: Vec::new(),
                    drehung: Drehung::default(),
                    platz_fest: false,
                    drehung_fest: false,
                })
                .collect(),
            verbindungen: [
                Verbindungsart::Port,
                Verbindungsart::Wahl,
                Verbindungsart::Spalte,
                Verbindungsart::Uebergabe { innen: "n".into() },
            ]
            .into_iter()
            .map(|art| Verbindung {
                a: nr(0),
                b: nr(1),
                art,
                zeilen: Vec::new(),
                weg: vec![Wegpunkt { x: 1.0, y: 2.0 }],
            })
            .collect(),
            stummel: vec![Stummel {
                innen: nr(0),
                aussen: kasten,
                art: Verbindungsart::Port,
                innen_ist_a: true,
            }],
            ausserhalb: 3,
            abzweige: vec![Abzweig {
                ort: Wegpunkt { x: 5.0, y: 6.0 },
                art: Abzweigart::Uebergabe,
            }],
        };
        let kopf = Ebenenkopf {
            ebene: Ebenenwahl::Baustein(BausteinName::neu("Stufe")),
            datei: datei.clone(),
            zeilen,
            verwendungen: vec![TeilPfad::neu("s1")],
            alle_verwendungen: vec![Verwendung {
                modell: ModellName::neu("a"),
                pfad: TeilPfad::neu("s1"),
            }],
            eingesetzt_in: vec![Einsatz {
                baustein: BausteinName::neu("Aussen"),
                teil: TeilName::neu("i"),
            }],
            bausteine: Vec::new(),
            einsetzbar: Vec::new(),
            symbol: None,
            anschluesse: Vec::new(),
        };
        let werte = vec![Verwendungswerte {
            pfad: TeilPfad::neu("s1"),
            zeilenwerte: Vec::new(),
            werte: vec![
                (nr(0), Elementwert::Bekannt { wert: "3".into() }),
                (nr(0), Elementwert::Gesucht { wert: Some(1.5) }),
                (
                    nr(1),
                    Elementwert::Nachweis {
                        zustand: None,
                        auslastung: None,
                    },
                ),
            ],
            in_teilen: Vec::new(),
            nachweise_in_teilen: vec![(
                TeilName::neu("s1"),
                Teilnachweise {
                    anzahl: 2,
                    verletzt: 1,
                    hoechste: Some(1.2),
                    massgebend: "Grenze".into(),
                },
            )],
        }];
        for inhalt in [
            Ebeneninhalt::Lage(lage),
            Ebeneninhalt::ZuGross {
                elemente: 400,
                verbindungen: 9,
                grenze: crate::GRENZE_BILD,
                breite: 1.0,
                hoehe: 2.0,
            },
            Ebeneninhalt::EbeneZuGross {
                elemente: 30_000,
                grenze: GRENZE_EBENE,
            },
        ] {
            hin_und_zurueck(&Ebenenbild {
                rechenstand: Rechenstand::ANFANG,
                kopf: kopf.clone(),
                inhalt,
                werte: Some(Ok(werte.clone())),
                am_punkt: None,
                bau: crate::Bauzustand {
                    ohne_verwendung: vec!["x".into()],
                    in_einem_block: vec![("m".into(), "Masse".into())],
                    nur_aus_katalog: vec![("d".into(), "Gewinde".into())],
                    bilanz: Some(crate::Bilanz {
                        groessen: 5,
                        gleichungen: 3,
                        nachweise: 1,
                        vorzugeben: 2,
                    }),
                    werkzeuge: vec![crate::Werkzeuganteil {
                        art: crate::Werkzeugart::Skizze,
                        name: "Profil".into(),
                        groessen: 24,
                        gleichungen: 16,
                    }],
                },
            });
        }
        for f in [
            EbenenFehler::UnbekannteDatei {
                datei: datei.clone(),
            },
            EbenenFehler::KeinGuterStand { datei },
            EbenenFehler::UnbekannterBaustein {
                baustein: BausteinName::neu("X"),
            },
        ] {
            hin_und_zurueck(&Err::<Ebenenbild, _>(f));
        }
    }

    #[test]
    fn uebersicht_ueber_die_leitung() {
        for unter in [None, Some(TeilPfad::neu("s1"))] {
            hin_und_zurueck(&UebersichtAnfrage {
                datei: DateiPfad::neu("a.wn").unwrap(),
                unter,
            });
        }
        hin_und_zurueck(&Dateiuebersicht {
            fragen: Vec::new(),
            werkzeuge: vec![crate::WerkzeugEintrag {
                art: crate::Werkzeugart::Skizze,
                name: "Profil".into(),
                beschreibung: None,
            }],
            bausteine: vec![BausteinEintrag {
                name: BausteinName::neu("Stufe"),
                zeilen: Zeilen {
                    erste: 6,
                    letzte: 80,
                },
                verwendungen: 2,
            }],
            teile: vec![TeilEintrag {
                pfad: TeilPfad::neu("s1"),
                name: TeilName::neu("s1"),
                baustein: BausteinName::neu("Stufe"),
                kinder: 0,
            }],
            groessen: vec![GroesseInfo {
                name: GroesseName::neu("Q"),
                einheit: "kg".into(),
                beschreibung: "Nutzlast".into(),
                bereich: None,
                wertart: Wertart::Positiv,
                herkunft: Herkunft::direkt("Q"),
                menge: crate::Wertemenge::Stetig,
                anschluss: false,
                lauf: crate::Laufrolle::Keine,
                formel: None,
                randbedingung_fuer: Vec::new(),
                glied_von: None,
                spalte: None,
            }],
        });
    }
}

/// Anfrage des Finders (Strg+K): ein Suchtext an die Datei der Werkbank.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindAnfrage {
    /// Die Datei, deren Modell (mit Bausteinen aus genutzten Dateien) durchsucht wird.
    pub datei: DateiPfad,
    /// Der Suchtext; leer: nichts.
    pub text: String,
}

/// Vorschlag des leeren Finders aus dem Zustand der Frage: ein Treffer und warum er
/// vorgeschlagen wird.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Findvorschlag {
    /// Kurz, warum: etwa „fehlt für s“, „Nachweis lässt sich auswerten“.
    pub grund: String,
    /// Der Treffer.
    pub fund: Fund,
}

/// Höchstens so viele Vorschläge des leeren Finders.
pub const VORSCHLAEGE_HOECHSTENS: usize = 12;

/// Ein Treffer des Finders.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Fund {
    /// Ein Element einer Ebene.
    Element {
        /// Die Ebene: `None` die oberste des Modells, sonst ein Baustein.
        ebene: Option<BausteinName>,
        /// Das Element mit seinen Angaben.
        element: Box<Ebenenelement>,
        /// Seine Zeilen in der Datei der Ebene.
        zeilen: Zeilen,
        /// In einem Baustein: die Verwendung, für die der Treffer steht (je Verwendung ein
        /// Treffer, damit sich die Größe dort fragen lässt); sonst `None`.
        ort: Option<TeilPfad>,
    },
    /// Ein Baustein, den die Datei sieht.
    Baustein {
        /// Sein Name.
        name: BausteinName,
        /// Seine Verwendungen im Modell.
        verwendungen: usize,
    },
    /// Eine andere Datei des Ordners.
    Datei {
        /// Ihr Pfad.
        pfad: DateiPfad,
    },
}

/// Höchstzahl der Treffer des Finders.
pub const FUNDE_HOECHSTENS: usize = 40;
