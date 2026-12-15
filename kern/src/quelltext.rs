//! Der Text einer `.wn`-Datei als Folge von Stücken, verlustfrei lesbar und schreibbar.
//!
//! Ein [`Quelltext`] teilt die Datei in Stücke: Elemente mit ihrem Text (eine Zeile oder,
//! bei `cases`, `steps`, `curve` und `variants`, der Kopf mit seinen Zeilen), ganze
//! Kommentarzeilen und Leerzeilen. [`Quelltext::schreibe`] gibt den gelesenen Text
//! zeichengenau zurück, mit Umlauten,
//! Tabulatoren und `\r\n`. Der Quelltext hält kein Modell; das Modell entsteht aus ihm
//! ([`Quelltext::modell`]).
//!
//! Vier Grundhandlungen ändern ihn, jede nur in den Zeilen, die sie betrifft, und jede
//! lässt ihn bei einem Fehler unverändert:
//! - [`Quelltext::ersetze`] ersetzt den Text eines Elements,
//! - [`Quelltext::fuege_ein`] fügt ein Element nach einem anderen, am Ende eines Bausteins
//!   oder am Ende der Datei ein,
//! - [`Quelltext::entferne`] entfernt ein Element. **Ein Kommentar direkt über dem
//!   Element (ohne Leerzeile dazwischen) geht mit, bei einem Anschluss auch sein Platz im
//!   Abschnitt `symbol`**; das sind die beiden Regeln dieser Art. Ein Baustein geht mit
//!   allem bis zu seinem `end`.
//! - [`Quelltext::benenne_um`] benennt eine Größe, einen Block, einen Baustein oder ein Teil
//!   um, mit allen Verweisen (Formeln, Fälle, Punkte, Datenreihen, Übergaben an Teile und
//!   Pfade wie `s1.x`). Kommentare und Beschreibungen bleiben unberührt.
//!
//! Neuer Text eines Elements wird gelesen und geprüft wie in der Datei: Ein Fehler, der in
//! ihm liegt, verhindert die Änderung und nennt die Stelle im neuen Text. Fehler an anderen
//! Stellen der Datei (etwa weil ein Name noch fehlt) verhindern sie nicht; eine Datei darf
//! während des Bearbeitens unfertig sein.
//!
//! Neue Elemente aus einem typisierten Entwurf legt [`Quelltext::fuege_entwurf_ein`] an
//! ([`crate::entwurf`]). Wo die Elemente im Bild liegen, steht nicht im Text.
//!
//! Das Symbol eines Bausteins ([`crate::symbol`]) setzt [`Quelltext::setze_symbol`] als
//! Ganzes; einzelne Formen ändern [`Quelltext::fuege_form_an`],
//! [`Quelltext::ersetze_form`], [`Quelltext::entferne_form`], [`Quelltext::reihe_form`]
//! und [`Quelltext::verschiebe_formen`], den Platz eines Anschlusses
//! [`Quelltext::setze_platz`]. Umbenennen führt die Plätze und die Platzhalter in Texten
//! mit.
//!
//! Teile verbindet und trennt der Quelltext mit [`Quelltext::verbinde`],
//! [`Quelltext::verbinde_teile`] und [`Quelltext::trenne`]; ein Teil aus einer anderen
//! Datei setzt [`Quelltext::fuege_teil_ein`] ein. [`Quelltext::fasse_zusammen`] macht aus
//! einer Auswahl einen Baustein, [`Quelltext::loese_auf`] löst ein Teil wieder auf; beide
//! geben den neuen Stand zurück, statt den Quelltext zu ändern.
//!
//! Die Werte und Wahlen eines Punkts ändert [`Quelltext::setze_punktwerte`]; ein neuer
//! Punkt ist ein Entwurf ([`crate::entwurf::Entwurf::Punkt`]).
//!
//! Die Zellen, Zeilen und Spalten eines Katalogs ändern [`Quelltext::setze_katalogzelle`],
//! [`Quelltext::fuege_katalogzeile_ein`], [`Quelltext::entferne_katalogzeile`],
//! [`Quelltext::fuege_katalogspalte_ein`] und [`Quelltext::entferne_katalogspalte`]; ein
//! neuer Katalog ist ein Entwurf ([`crate::entwurf::Entwurf::Katalog`]).
//!
//! Für den Editor gibt der Quelltext dazu, ohne sich zu ändern: den kanonischen Text
//! ([`Quelltext::formatiert`], [`crate::formatieren`]), die Gliederung der Datei
//! ([`Quelltext::gliederung`], [`crate::gliederung`]) und das Verzeichnis seiner Namen mit
//! der Auskunft an einer Stelle ([`Quelltext::verzeichnis`], [`crate::verzeichnis`]).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

use crate::ausdruck::gefaltet;
use crate::baustein::lies_teil_kopf;
use crate::bibliothek::{Fehlend, KeineQuelle, Quelle, Verbund, lade_in};
use crate::bild::Bildart;
use crate::frage::{FRAGE, Fragewort, Fragezeile, zerlege_zeile};
use crate::lesen::{
    Blockart, Fallzeile, Gelesen, LeseFehler, erstes_wort, formel_der_groessenzeile,
    ist_katalogzeile, ist_schluesselwort, ist_stuetzpunkt, lies_groesse_teile,
    lies_modell_alles_gehalten, lies_modell_alles_in, ohne_kommentar,
};
use crate::modell::{pruefe_groessenname, pruefe_wertemenge};
use crate::symbol::{ANSCHLUSS, SYMBOL, platzhalter_der_zeile};
use crate::textstelle::{Datei, Stelle};
use crate::werkzeug::Werkzeugart;

mod ebene;
mod entwurf;
mod formel;
mod frage;
mod gruppe;
mod katalog;
mod metadaten;
mod punkte;
mod symbol;
mod teile;
mod umbau;
mod verweise;
mod werkzeug;
pub use katalog::{
    Katalogzeile, Kopfspalte, Variantentext, Wahlort, Wahlstelle, Zeilenort, Zeilentext,
    Zeilenverlust, Zellentext,
};
pub use punkte::{Beispieluebernahme, Punktaenderung};
pub use symbol::Reihung;
pub use teile::{Eingesetzt, Getrennt, Teilgroesse, Verbindung, Verbunden};
pub use umbau::{
    Aufgeloest, Bereichsverlust, Umbaufehler, Umbauhindernis, Umbaunamen, Zusammengefasst,
};
pub use verweise::Mitgenommen;

/// Art eines Elements im Quelltext, nach seinem Schlüsselwort.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Elementart {
    /// `quantity`.
    Groesse,
    /// `variants` ohne Spalten.
    Auswahl,
    /// `variants` mit Spalten und seinen Zeilen.
    Katalog,
    /// `block`, `cases`, `steps`, `curve`.
    Block,
    /// `part`.
    Teil,
    /// `point`.
    Punkt,
    /// `data`.
    Daten,
    /// `uncertainty` einer Datenreihe (Name ist der der Reihe).
    Unschaerfe,
    /// `row` einer Datenreihe (Name ist der der Reihe).
    Messung,
    /// `component`: nur die Kopfzeile, sein Inhalt sind eigene Stücke.
    Baustein,
    /// `end` eines Bausteins.
    Ende,
    /// Der Abschnitt `symbol` eines Bausteins von `symbol` bis zu seinem `end`, ohne
    /// Namen ([`crate::symbol`]).
    Symbol,
    /// Der Abschnitt `question` von der Kopfzeile bis zu seinem `end`, mit dem Namen der
    /// Frage ([`crate::frage`]); nur in der obersten Ebene.
    Frage,
    /// Ein Werkzeugabschnitt wie `sketch` von der Kopfzeile bis zu seinem `end`, mit dem
    /// Namen des Werkzeugs ([`crate::werkzeug`]).
    Werkzeug,
    /// `import` mit dem Pfad als Name (wie er dasteht, ohne Anführungszeichen).
    Nutze,
    /// Der eigene Block `{ … }` eines Bausteins, einer Anschlussart oder der Datei, ohne
    /// Namen ([`crate::metadaten`]).
    Metadaten,
    /// Eine Zeile, die der Leser nicht annimmt (sie bleibt erhalten).
    Unbekannt,
}

/// Woran ein Element im Modell zu erkennen ist: Art, gefalteter Name und der Baustein, in
/// dem es steht. Größen, Auswahlen, Teile, Blöcke, Punkte und Datenreihen sind über
/// diesen Schlüssel eindeutig.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Schluessel {
    /// Art.
    pub art: Elementart,
    /// Name, gefaltet (für `uncertainty` und `row` der Name der Reihe).
    pub name: String,
    /// Der Baustein (gefaltet), in dem das Element steht; `None` im Modell selbst.
    pub baustein: Option<String>,
}

/// Was ein Stück ist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stueckart {
    /// Ein Element mit seinem Schlüssel.
    Element(Schluessel),
    /// Eine Zeile nur mit Kommentar.
    Kommentar,
    /// Eine leere Zeile (oder nur Leerraum).
    Leerzeile,
}

/// Ein Stück des Quelltexts: seine Art und sein Text mit Zeilenenden.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stueck {
    art: Stueckart,
    text: String,
}

impl Stueck {
    /// Was das Stück ist.
    #[must_use]
    pub fn art(&self) -> &Stueckart {
        &self.art
    }

    /// Sein Text, mit Zeilenenden.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Seine Art im Bild, wenn das Stück ein Element ist, das im Bild liegt; für ein
    /// Werkzeug nach dem Wort seiner Kopfzeile.
    #[must_use]
    pub fn bildart(&self) -> Option<Bildart> {
        let schluessel = self.schluessel()?;
        if schluessel.art == Elementart::Werkzeug {
            return Werkzeugart::von(erstes_wort(&self.text).0).map(Bildart::Werkzeug);
        }
        Bildart::von_elementart(schluessel.art)
    }

    fn schluessel(&self) -> Option<&Schluessel> {
        match &self.art {
            Stueckart::Element(s) => Some(s),
            Stueckart::Kommentar | Stueckart::Leerzeile => None,
        }
    }
}

/// Platz eines Stücks im Quelltext. Nach einer Änderung gelten alte Plätze nicht mehr.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Platz(usize);

impl Platz {
    /// Nummer des Stücks, ab 0.
    #[must_use]
    pub fn nummer(self) -> usize {
        self.0
    }
}

/// Wo ein neues Element hinkommt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Einfuegeort<'a> {
    /// Direkt nach diesem Element (bei einem Baustein: nach seinem `end`).
    Nach(Platz),
    /// Als letztes Element des Bausteins mit diesem Namen, vor `end`.
    EndeVon(&'a str),
    /// Am Ende der Datei.
    Dateiende,
}

/// Was umbenannt wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Umbenennung<'a> {
    /// Eine Größe im Modell (`None`) oder im Baustein mit diesem Namen.
    Groesse(Option<&'a str>),
    /// Ein Block im Modell oder in einem Baustein.
    Block(Option<&'a str>),
    /// Ein Teil im Modell oder in einem Baustein.
    Teil(Option<&'a str>),
    /// Ein Baustein.
    Baustein,
}

/// Warum eine Änderung nicht geht. Der Quelltext ist dann unverändert.
#[derive(Debug, Clone, PartialEq)]
pub enum Aenderungsfehler {
    /// Der neue Text hat einen Fehler. Die Stelle zählt im neuen Text, Zeile 1 ist seine
    /// erste Zeile.
    Lesen(LeseFehler),
    /// Der neue Text ist nicht genau ein Element, davor höchstens Kommentarzeilen (keine
    /// Leerzeilen, nichts danach).
    KeinElement {
        /// Zahl der Stücke im neuen Text, die Elemente sind.
        stuecke: usize,
    },
    /// Der neue Text ist ein `component` oder `end`; Bausteine werden zeilenweise gebaut.
    Bausteinzeile,
    /// Platz und Metadaten dieses Elements lassen sich nicht ändern, ohne etwas zu verlieren
    /// (doppelter Schlüssel, offene Klammer, Kommentar in einem mehrzeiligen Wert); erst
    /// von Hand in Ordnung bringen.
    AnhangUnlesbar {
        /// Der Platz des Elements.
        platz: Platz,
    },
    /// Kein Element an diesem Platz.
    KeinPlatz {
        /// Der Platz.
        platz: Platz,
    },
    /// Kein Baustein dieses Namens.
    UnbekannterBaustein {
        /// Der Name.
        name: String,
    },
    /// Nichts dieses Namens zum Umbenennen.
    UnbekannterName {
        /// Der Name.
        name: String,
    },
    /// Der Name steht in einer genutzten Datei (ein Baustein oder etwas in einem Baustein
    /// dort). [`Quelltext::benenne_um`] ändert nur die eine Datei; über alle Dateien des
    /// Modellordners benennt [`crate::umbenennen::benenne_um`] um.
    InAndererDatei {
        /// Der Name.
        name: String,
        /// Pfad der Datei.
        datei: String,
    },
    /// Der neue Name ist schon vergeben.
    NameVergeben {
        /// Der Name.
        name: String,
    },
    /// Ein Name oder Wert eines Entwurfs enthält einen Zeilenumbruch.
    Zeilenumbruch {
        /// Der Text.
        text: String,
    },
    /// Der neue Name ist ein Schlüsselwort oder kein gültiger Name.
    UngueltigerName {
        /// Der Name.
        name: String,
    },
    /// Der neue Name einer Zeile eines Katalogs oder einer Auswahl ist kein Zeilenname
    /// ([`crate::zeilenname::ist_zeilenname`]).
    UngueltigerZeilenname {
        /// Der Name.
        name: String,
    },
    /// Eine Größe außerhalb eines Bausteins soll Anschluss werden; Anschlüsse gibt es nur
    /// in Bausteinen.
    AnschlussAusserhalb,
    /// Die Zeile des Teils ist nicht lesbar (Name, Baustein oder Übergaben); sie wird im
    /// Text berichtigt.
    TeilUnlesbar {
        /// Name des Teils.
        name: String,
    },
    /// Das Teil übergibt diese Größe nicht.
    KeineUebergabe {
        /// Name des Teils.
        teil: String,
        /// Die Größe oder Auswahl im Baustein.
        name: String,
    },
    /// Eine Größe soll einer Auswahl gleichgesetzt werden oder umgekehrt.
    UngleicheArt {
        /// Der Name im Baustein.
        innen: String,
        /// Der Name auf der Ebene.
        aussen: String,
    },
    /// Ein Anschluss mit Art (`port a: Flange`) soll etwas anderem als einem Anschluss
    /// derselben Art gleichgesetzt werden; `None` steht für eine Größe ohne Art.
    AnschlussartUngleich {
        /// Der Name im Baustein (oder der Anschluss des ersten Teils).
        innen: String,
        /// Der Name auf der Ebene (oder der Anschluss des zweiten Teils).
        aussen: String,
        /// Die Art innen und die außen.
        arten: Box<[Option<String>; 2]>,
    },
    /// Die Größe im Baustein und die Größe, der sie gleichgesetzt werden soll, haben
    /// verschiedene Einheiten.
    EinheitUngleich {
        /// Der Name im Baustein.
        innen: String,
        /// Der Name auf der Ebene (oder die Größe des zweiten Teils).
        aussen: String,
        /// Die Einheit innen und die außen.
        einheiten: Box<[String; 2]>,
    },
    /// Zwei Teile ohne bestehende Größe der Ebene zu verbinden legt eine Größe an; für
    /// eine Auswahl geht das nicht, sie braucht eine Auswahl der Ebene mit denselben
    /// Zeilen ([`Quelltext::verbinde`]).
    NurGroessen {
        /// Der Name der Auswahl im Baustein.
        name: String,
    },
    /// Das Symbol soll einen Platz für etwas bekommen, das kein Anschluss des Bausteins
    /// ist.
    KeinAnschluss {
        /// Der Name.
        name: String,
    },
    /// Das Symbol hat keine Form mit dieser Nummer.
    KeineForm {
        /// Die Nummer, ab 0.
        nummer: usize,
    },
    /// Die Form verließe beim Verschieben das Feld des Symbols.
    AusserhalbFeld {
        /// Die Nummer der Form.
        nummer: usize,
    },
    /// Die Zeile des Punkts ist nicht lesbar (Doppelpunkt fehlt oder ein Eintrag ist kein
    /// Paar `name = wert`); sie wird im Text berichtigt.
    PunktUnlesbar {
        /// Name des Punkts.
        name: String,
    },
    /// Ein Punkt soll für eine Auswahl eine Zahl oder für eine Größe eine Zeile bekommen.
    FalscherPunkteintrag {
        /// Der Name der Größe oder Auswahl.
        name: String,
        /// Ob der Name eine Auswahl (oder ein Katalog) ist; sonst ist er eine Größe.
        ist_auswahl: bool,
    },
    /// Der Wert für eine Größe eines Punkts ist keine endliche Zahl.
    KeineZahl {
        /// Die Größe.
        groesse: String,
        /// Der Wert, wie er übergeben wurde.
        wert: String,
    },
    /// Die Einheit am Wert einer Größe ist unlesbar oder passt nicht zu ihr
    /// ([`crate::wertangabe`]).
    Werteinheit {
        /// Die Größe.
        groesse: String,
        /// Was nicht stimmt.
        fehler: Box<crate::wertangabe::Wertfehler>,
    },
    /// Das Werkzeug hat keine Zeile an diesem Platz (gezählt ohne Leer- und
    /// Kommentarzeilen, ab 0) oder keinen Punkt dieses Namens.
    KeineWerkzeugzeile {
        /// Das Werkzeug.
        werkzeug: String,
        /// Die Zeile oder der Punkt.
        zeile: String,
    },
    /// Die neue Zeile beginnt mit keinem Wort dieses Werkzeugs, oder sie ist keine
    /// Bedingung mit Wert.
    FremdeWerkzeugzeile {
        /// Das Werkzeug.
        werkzeug: String,
        /// Die Zeile.
        zeile: String,
    },
    /// Die Auswahl hat keine Zeile dieses Namens.
    KeineZeile {
        /// Die Auswahl.
        auswahl: String,
        /// Die Zeile.
        zeile: String,
    },
    /// Das Element an diesem Platz ist kein Block mit mehreren Zeilen
    /// ([`crate::gruppe`]), oder er hat keine Zeile mit dieser Nummer.
    KeineGruppenzeile {
        /// Name der Gruppe; leer, wenn dort keine Gruppe steht.
        gruppe: String,
        /// Die Nummer der Zeile, ab 0.
        nummer: usize,
    },
    /// Der Inhalt einer Zeile eines Blocks ist leer.
    LeereGruppenzeile,
    /// Dieses Element lässt sich nicht in einen Block mit mehreren Zeilen zusammenfassen:
    /// `cases`, `steps`, `curve`, die Kurzform `quantity A = Formel` und alles, was kein
    /// einzelner Block ist.
    NichtZusammenfassbar {
        /// Name des Elements.
        name: String,
    },
    /// Größe oder Block lassen sich nicht zwischen der Kurzform `quantity A [m^2] =
    /// Formel` und dem Block `block A: A = Formel` umwandeln.
    NichtUmwandelbar {
        /// Name der Größe oder des Blocks.
        name: String,
    },
    /// Mit dem neuen Bereich wäre die Zeile der Größe nicht mehr lesbar.
    BereichUngueltig {
        /// Name der Größe.
        groesse: String,
        /// Warum, als Satzteil.
        grund: String,
    },
    /// Der Punkt hat keinen Wert und keine Wahl für diesen Namen; es gibt nichts zu
    /// entfernen.
    KeinPunktwert {
        /// Name des Punkts.
        punkt: String,
        /// Die Größe oder Auswahl.
        name: String,
    },
    /// Der Katalog oder die Auswahl ist nicht lesbar (Doppelpunkt fehlt, ein Eintrag ist
    /// leer, eine Zeile hat nicht einen Wert je Spalte), oder die Änderung ließe eine
    /// Zeile nicht mehr zu ihm gehören; er wird im Text berichtigt.
    KatalogUnlesbar {
        /// Name des Katalogs.
        name: String,
    },
    /// Eine einfache Auswahl hat keine Spalten und keine Zellen.
    KeinKatalog {
        /// Name der Auswahl.
        name: String,
    },
    /// Der Katalog hat keine Spalte für diese Größe.
    KeineSpalte {
        /// Name des Katalogs.
        katalog: String,
        /// Die Größe.
        groesse: String,
    },
    /// Der Katalog hat diese Größe schon als Spalte.
    SpalteVergeben {
        /// Name des Katalogs.
        katalog: String,
        /// Die Größe.
        groesse: String,
    },
    /// Der Katalog oder die Auswahl hat schon eine Zeile dieses Namens.
    ZeileVergeben {
        /// Name des Katalogs oder der Auswahl.
        auswahl: String,
        /// Die Zeile.
        zeile: String,
    },
    /// Eine neue Zeile braucht einen Wert je Spalte, eine neue Spalte einen je Zeile.
    FalscheWertezahl {
        /// Name des Katalogs.
        katalog: String,
        /// Zahl der Spalten oder Zeilen.
        erwartet: usize,
        /// Zahl der übergebenen Werte.
        gefunden: usize,
    },
    /// Die letzte Zeile eines Katalogs oder einer Auswahl bleibt; ohne Zeile wären sie
    /// nicht lesbar.
    LetzteZeile {
        /// Name des Katalogs oder der Auswahl.
        auswahl: String,
    },
    /// Die Bedingung eines Fallblocks nennt die Zeile, die entfernt werden soll
    /// (`if Werkstoff is S235`); erst die Bedingung ändern.
    ZeileInBedingung {
        /// Name des Katalogs oder der Auswahl.
        auswahl: String,
        /// Die Zeile.
        zeile: String,
        /// Die Stellen der Bedingungen, je mit ihrem Block.
        stellen: Vec<Wahlstelle>,
    },
    /// Die letzte Spalte eines Katalogs bleibt; ohne Spalte wäre er nicht lesbar.
    LetzteSpalte {
        /// Name des Katalogs.
        katalog: String,
    },
}

impl fmt::Display for Aenderungsfehler {
    #[expect(clippy::too_many_lines, reason = "ein Zweig je Fehler")]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lesen(fehler) => {
                schreibe!(f, "im neuen Text, {fehler}", "in the new text, {fehler}")
            }
            Self::KeinElement { stuecke } => {
                schreibe!(
                    f,
                    "der neue Text hat {stuecke} Stücke statt eines Elements",
                    "the new text has {stuecke} pieces instead of one element"
                )
            }
            Self::Bausteinzeile => schreibe!(
                f,
                "`component` und `end` gehen nur als eigene Zeilen",
                "`component` and `end` only work as lines of their own"
            ),
            Self::AnhangUnlesbar { platz } => schreibe!(
                f,
                "Platz und Metadaten des Elements an Platz {} sind nicht lesbar; erst von Hand ordnen",
                "place and metadata of the element at place {} are not readable; fix them by hand first",
                platz.0
            ),
            Self::KeinPlatz { platz } => schreibe!(
                f,
                "kein Element an Platz {}",
                "no element at place {}",
                platz.0
            ),
            Self::UnbekannterBaustein { name } => {
                schreibe!(f, "kein Baustein \"{name}\"", "no component \"{name}\"")
            }
            Self::UnbekannterName { name } => {
                schreibe!(f, "nichts heißt \"{name}\"", "nothing is named \"{name}\"")
            }
            Self::InAndererDatei { name, datei } => schreibe!(
                f,
                "\"{name}\" steht in der genutzten Datei \"{datei}\" und wird dort umbenannt",
                "\"{name}\" is in the used file \"{datei}\" and is renamed there"
            ),
            Self::NameVergeben { name } => schreibe!(
                f,
                "\"{name}\" ist schon vergeben",
                "\"{name}\" is already taken"
            ),
            Self::UngueltigerName { name } => schreibe!(
                f,
                "\"{name}\" ist kein gültiger Name",
                "\"{name}\" is not a valid name"
            ),
            Self::UngueltigerZeilenname { name } => schreibe!(
                f,
                "\"{}\" ist kein gültiger Zeilenname ({})",
                "\"{}\" is not a valid row name ({})",
                name.escape_debug(),
                crate::zeilenname::regel()
            ),
            Self::Zeilenumbruch { text } => {
                schreibe!(
                    f,
                    "\"{}\" enthält einen Zeilenumbruch",
                    "\"{}\" contains a line break",
                    text.escape_debug()
                )
            }
            Self::AnschlussAusserhalb => schreibe!(
                f,
                "Anschlüsse gibt es nur in einem Baustein",
                "ports only exist in a component"
            ),
            Self::TeilUnlesbar { name } => {
                schreibe!(
                    f,
                    "die Zeile des Teils \"{name}\" ist nicht lesbar",
                    "the line of the part \"{name}\" is not readable"
                )
            }
            Self::KeineUebergabe { teil, name } => {
                schreibe!(
                    f,
                    "Teil \"{teil}\" übergibt \"{name}\" nicht",
                    "part \"{teil}\" does not pass \"{name}\""
                )
            }
            Self::UngleicheArt { innen, aussen } => schreibe!(
                f,
                "\"{innen}\" und \"{aussen}\": eine Größe und eine Variantentabelle lassen sich nicht gleichsetzen",
                "\"{innen}\" and \"{aussen}\": a quantity and a variant table cannot be equated"
            ),
            Self::AnschlussartUngleich {
                innen,
                aussen,
                arten,
            } => {
                let [art_innen, art_aussen] = arten.as_ref();
                match (art_innen, art_aussen) {
                    (Some(a), Some(b)) => schreibe!(
                        f,
                        "\"{innen}\" ist ein Anschluss der Art {a}, \"{aussen}\" einer der Art {b}; nur gleiche Arten lassen sich verbinden",
                        "\"{innen}\" is a connector of kind {a}, \"{aussen}\" one of kind {b}; only equal kinds can be connected"
                    ),
                    (Some(a), None) | (None, Some(a)) => schreibe!(
                        f,
                        "\"{innen}\" und \"{aussen}\": ein Anschluss der Art {a} lässt sich nur mit einem Anschluss derselben Art verbinden",
                        "\"{innen}\" and \"{aussen}\": a connector of kind {a} can only be connected to a connector of the same kind"
                    ),
                    (None, None) => schreibe!(
                        f,
                        "\"{innen}\" und \"{aussen}\" lassen sich nicht verbinden",
                        "\"{innen}\" and \"{aussen}\" cannot be connected"
                    ),
                }
            }
            Self::EinheitUngleich {
                innen,
                aussen,
                einheiten,
            } => {
                let [einheit_innen, einheit_aussen] = einheiten.as_ref();
                schreibe!(
                    f,
                    "\"{innen}\" hat die Einheit [{einheit_innen}], \"{aussen}\" die Einheit [{einheit_aussen}]; ihre Dimensionen sind verschieden",
                    "\"{innen}\" has the unit [{einheit_innen}], \"{aussen}\" the unit [{einheit_aussen}]; their dimensions differ"
                )
            }
            Self::NurGroessen { name } => schreibe!(
                f,
                "\"{name}\" ist eine Variantentabelle; sie wird mit einer Variantentabelle der Ebene verbunden",
                "\"{name}\" is a variant table; it is connected to a variant table of the level"
            ),
            Self::KeinAnschluss { name } => {
                schreibe!(
                    f,
                    "\"{name}\" ist kein Anschluss des Bausteins",
                    "\"{name}\" is not a port of the component"
                )
            }
            Self::KeineForm { nummer } => {
                schreibe!(
                    f,
                    "das Symbol hat keine Form mit der Nummer {nummer}",
                    "the symbol has no shape with number {nummer}"
                )
            }
            Self::AusserhalbFeld { nummer } => schreibe!(
                f,
                "die Form {nummer} verließe das Feld des Symbols (-100 bis 100)",
                "the shape {nummer} would leave the field of the symbol (-100 to 100)"
            ),
            Self::PunktUnlesbar { name } => {
                schreibe!(
                    f,
                    "die Zeile des Punkts \"{name}\" ist nicht lesbar",
                    "the line of the point \"{name}\" is not readable"
                )
            }
            Self::FalscherPunkteintrag {
                name,
                ist_auswahl: true,
            } => schreibe!(
                f,
                "\"{name}\" ist eine Variantentabelle; ein Punkt wählt eine ihrer Zeilen",
                "\"{name}\" is a variant table; a point picks one of its rows"
            ),
            Self::FalscherPunkteintrag {
                name,
                ist_auswahl: false,
            } => schreibe!(
                f,
                "\"{name}\" ist eine Größe; ein Punkt gibt ihr eine Zahl",
                "\"{name}\" is a quantity; a point gives it a number"
            ),
            Self::KeineZahl { groesse, wert } => {
                schreibe!(
                    f,
                    "\"{wert}\" ist keine Zahl für \"{groesse}\"",
                    "\"{wert}\" is not a number for \"{groesse}\""
                )
            }
            Self::Werteinheit { groesse, fehler } => {
                schreibe!(
                    f,
                    "Wert von \"{groesse}\": {fehler}",
                    "value of \"{groesse}\": {fehler}"
                )
            }
            Self::KeineWerkzeugzeile { werkzeug, zeile } => schreibe!(
                f,
                "{werkzeug} hat keine Zeile \"{zeile}\"",
                "{werkzeug} has no line \"{zeile}\""
            ),
            Self::FremdeWerkzeugzeile { werkzeug, zeile } => schreibe!(
                f,
                "\"{zeile}\" passt nicht in {werkzeug}",
                "\"{zeile}\" does not fit into {werkzeug}"
            ),
            Self::KeineZeile { auswahl, zeile } => {
                schreibe!(
                    f,
                    "\"{auswahl}\" hat keine Zeile \"{zeile}\"",
                    "\"{auswahl}\" has no row \"{zeile}\""
                )
            }
            Self::KeineGruppenzeile { gruppe, nummer } if gruppe.is_empty() => schreibe!(
                f,
                "hier steht kein Block mit mehreren Zeilen (Zeile {nummer})",
                "there is no block with several lines here (line {nummer})"
            ),
            Self::KeineGruppenzeile { gruppe, nummer } => schreibe!(
                f,
                "der Block \"{gruppe}\" hat keine Zeile {nummer}",
                "the block \"{gruppe}\" has no line {nummer}"
            ),
            Self::LeereGruppenzeile => schreibe!(
                f,
                "der Inhalt der Zeile ist leer",
                "the content of the line is empty"
            ),
            Self::NichtZusammenfassbar { name } => schreibe!(
                f,
                "\"{name}\" lässt sich nicht in einen Block mit mehreren Zeilen fassen",
                "\"{name}\" cannot be put into a block with several lines"
            ),
            Self::NichtUmwandelbar { name } => {
                schreibe!(
                    f,
                    "\"{name}\" lässt sich nicht umwandeln: eine Größe mit Formel wird der Block \
                     `block {name}: {name} = …`, ein solcher Block die Formel einer Größe \
                     {name} ohne Formel",
                    "\"{name}\" cannot be converted: a quantity with formula becomes the block \
                     `block {name}: {name} = …`, such a block the formula of a quantity {name} \
                     without formula"
                )
            }
            Self::BereichUngueltig { groesse, grund } => {
                schreibe!(
                    f,
                    "der Bereich geht für \"{groesse}\" nicht: {grund}",
                    "the range does not work for \"{groesse}\": {grund}"
                )
            }
            Self::KeinPunktwert { punkt, name } => {
                schreibe!(
                    f,
                    "Punkt \"{punkt}\" hat keinen Eintrag für \"{name}\"",
                    "point \"{punkt}\" has no entry for \"{name}\""
                )
            }
            Self::KatalogUnlesbar { name } => {
                schreibe!(
                    f,
                    "die Variantentabelle \"{name}\" ist nicht lesbar",
                    "the variant table \"{name}\" is not readable"
                )
            }
            Self::KeinKatalog { name } => {
                schreibe!(
                    f,
                    "\"{name}\" ist eine Variantentabelle ohne Spalten",
                    "\"{name}\" is a variant table without columns"
                )
            }
            Self::KeineSpalte { katalog, groesse } => {
                schreibe!(
                    f,
                    "\"{katalog}\" hat keine Spalte \"{groesse}\"",
                    "\"{katalog}\" has no column \"{groesse}\""
                )
            }
            Self::SpalteVergeben { katalog, groesse } => {
                schreibe!(
                    f,
                    "\"{katalog}\" hat die Spalte \"{groesse}\" schon",
                    "\"{katalog}\" already has the column \"{groesse}\""
                )
            }
            Self::ZeileVergeben { auswahl, zeile } => {
                schreibe!(
                    f,
                    "\"{auswahl}\" hat die Zeile \"{zeile}\" schon",
                    "\"{auswahl}\" already has the row \"{zeile}\""
                )
            }
            Self::FalscheWertezahl {
                katalog,
                erwartet,
                gefunden,
            } => schreibe!(
                f,
                "\"{katalog}\" braucht hier {erwartet} Werte, übergeben sind {gefunden}",
                "\"{katalog}\" needs {erwartet} values here, {gefunden} are given"
            ),
            Self::LetzteZeile { auswahl } => {
                schreibe!(
                    f,
                    "die letzte Zeile von \"{auswahl}\" bleibt",
                    "the last row of \"{auswahl}\" stays"
                )
            }
            Self::ZeileInBedingung {
                auswahl,
                zeile,
                stellen,
            } => {
                schreibe!(
                    f,
                    "die Zeile \"{zeile}\" von \"{auswahl}\" steht in einer Bedingung:",
                    "the row \"{zeile}\" of \"{auswahl}\" is used in a condition:"
                )?;
                for stelle in stellen {
                    let (Wahlort::Block(name) | Wahlort::Punkt(name) | Wahlort::Frage(name)) =
                        &stelle.ort;
                    schreibe!(
                        f,
                        " \"{name}\" Zeile {};",
                        " \"{name}\" line {};",
                        stelle.stelle.zeile
                    )?;
                }
                Ok(())
            }
            Self::LetzteSpalte { katalog } => {
                schreibe!(
                    f,
                    "die letzte Spalte von \"{katalog}\" bleibt",
                    "the last column of \"{katalog}\" stays"
                )
            }
        }
    }
}

impl std::error::Error for Aenderungsfehler {}

/// Die Datei als Folge von Stücken.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Quelltext {
    stuecke: Vec<Stueck>,
    /// Zeilenende der Datei (`\n` oder `\r\n`), für neue Zeilen.
    zeilenende: &'static str,
    /// Die Texte der genutzten Dateien nach Pfad, wie beim Lesen geladen.
    bibliothek: BTreeMap<String, String>,
    /// Pfad der Datei unter der Wurzel der Quelle; leer, wenn sie dort liegt und ihr Name
    /// keine Rolle spielt.
    pfad: String,
}

/// Eine Zeile mit ihrem Zeilenende.
struct Rohzeile<'a> {
    ganz: &'a str,
    inhalt: &'a str,
}

fn rohzeilen(text: &str) -> Vec<Rohzeile<'_>> {
    text.split_inclusive('\n')
        .map(|ganz| Rohzeile {
            ganz,
            inhalt: ohne_kommentar(ganz.trim_end_matches(['\n', '\r'])).trim(),
        })
        .collect()
}

/// Art einer nicht leeren Zeile als Kopf eines Elements, nach ihrem ersten Wort und dem
/// Rest der Zeile: `variants Name` ohne Spalten ist eine Auswahl, mit Spalten
/// (`variants Name: a, b`) ein Katalog.
pub(crate) fn kopfart_der_zeile(wort: &str, rest: &str) -> Elementart {
    match kopfart(wort) {
        Elementart::Katalog if crate::lesen::tabellenkopf(rest).1.is_none() => Elementart::Auswahl,
        art => art,
    }
}

/// Art einer nicht leeren Zeile als Kopf eines Elements nach ihrem ersten Wort; eine
/// Variantentabelle gilt hier als Katalog ([`kopfart_der_zeile`] unterscheidet).
pub(crate) fn kopfart(wort: &str) -> Elementart {
    match wort {
        "quantity" | "port" | "domain" | crate::anschlussart::FLOW => Elementart::Groesse,
        crate::lesen::VARIANTEN => Elementart::Katalog,
        "block" | "cases" | "steps" | "curve" => Elementart::Block,
        "part" => Elementart::Teil,
        "point" => Elementart::Punkt,
        "data" => Elementart::Daten,
        "uncertainty" => Elementart::Unschaerfe,
        "row" => Elementart::Messung,
        "component" | crate::anschlussart::CONNECTOR => Elementart::Baustein,
        "end" => Elementart::Ende,
        SYMBOL => Elementart::Symbol,
        FRAGE => Elementart::Frage,
        crate::bibliothek::IMPORT => Elementart::Nutze,
        w if Werkzeugart::von(w).is_some() => Elementart::Werkzeug,
        _ => Elementart::Unbekannt,
    }
}

/// Name eines Elements aus seiner Kopfzeile, gefaltet.
fn kopfname(art: Elementart, rest: &str) -> String {
    gefaltet(kopfname_stueck(art, rest)).into_owned()
}

/// Name eines Elements als Stück seiner Kopfzeile (`rest`: die Zeile nach dem
/// Schlüsselwort); bei `import` der Pfad zwischen den Anführungszeichen. Leer ohne Namen.
pub(crate) fn kopfname_stueck(art: Elementart, rest: &str) -> &str {
    match art {
        // `quantity w(x) [m]`: der Name ohne die Laufgröße.
        Elementart::Groesse => {
            // `port a: Art`: der Name vor dem Doppelpunkt.
            if let Some((name, _)) = crate::lesen::buendelzeile(rest) {
                return name;
            }
            let wort = erstes_wort(rest).0;
            wort.split_once('(').map_or(wort, |(name, _)| name)
        }
        Elementart::Baustein | Elementart::Frage | Elementart::Werkzeug => erstes_wort(rest).0,
        Elementart::Ende | Elementart::Symbol | Elementart::Unbekannt => {
            rest.get(..0).unwrap_or_default()
        }
        Elementart::Nutze => crate::bibliothek::zerlege_import(rest)
            .map_or(rest.get(..0).unwrap_or_default(), |z| z.pfad),
        Elementart::Auswahl | Elementart::Katalog => crate::lesen::tabellenkopf(rest).0,
        _ => rest
            .split_once(':')
            .map_or(rest.get(..0).unwrap_or_default(), |(n, _)| n.trim()),
    }
}

/// Ob eine Zeile mit diesem ersten Wort zum Element mit diesem Kopf gehört.
fn gehoert_zu(kopf: &str, wort: &str) -> bool {
    match kopf {
        crate::lesen::VARIANTEN => ist_katalogzeile(wort),
        "cases" => Fallzeile::von(wort).is_some_and(|z| z.passt_zu(Blockart::Faelle)),
        "steps" => Fallzeile::von(wort).is_some_and(|z| z.passt_zu(Blockart::Stufen)),
        "curve" => ist_stuetzpunkt(wort),
        _ => false,
    }
}

/// Die Zeile ohne Kommentar und ohne Anhang (`@ x, y {…}`) hinter dem Kopf.
fn kopf_ohne_anhang(zeile: &str) -> &str {
    crate::metadaten::teile(zeile)
        .into_iter()
        .next()
        .map_or("", |t| t.kopf)
}

/// Die Zahl der Zeichen Leerraum am Anfang einer Zeile.
fn einzug_von(zeile: &str) -> usize {
    zeile.len() - zeile.trim_start().len()
}

/// Ob `rest` hinter `block` der Kopf eines Blocks mit mehreren Zeilen sein kann: ein Name
/// und ein Doppelpunkt, sonst nichts.
pub(crate) fn ist_gruppenkopf(rest: &str) -> bool {
    let rest = rest.trim();
    rest.strip_suffix(':').is_some_and(|n| !n.trim().is_empty())
}

/// Bis wohin (ausschließlich) die Zeilen unter dem Kopf `zeilen[kopf]` zur Gruppe gehören:
/// die tiefer eingerückten, auch über Kommentare und Leerzeilen hinweg, aber nicht über die
/// letzte hinaus. `kopf + 1` ohne Folgezeile.
fn ende_der_gruppe(zeilen: &[Rohzeile<'_>], naechste: usize) -> usize {
    let einzug = naechste
        .checked_sub(1)
        .and_then(|k| zeilen.get(k))
        .map_or(0, |z| einzug_von(z.ganz));
    let mut bis = naechste;
    for (k, z) in zeilen.iter().enumerate().skip(naechste) {
        if z.inhalt.is_empty() {
            continue;
        }
        if einzug_von(z.ganz) <= einzug {
            break;
        }
        bis = k + 1;
    }
    bis
}

/// Teilt Zeilen in Stücke. `component` ist der Baustein, in dem die erste Zeile steht.
#[expect(clippy::too_many_lines, reason = "eine Schleife über die Zeilenarten")]
fn gliedere(zeilen: &[Rohzeile<'_>], mut baustein: Option<String>) -> Vec<Stueck> {
    let mut stuecke = Vec::with_capacity(zeilen.len());
    let mut i = 0;
    while let Some(zeile) = zeilen.get(i) {
        i += 1;
        if zeile.inhalt.is_empty() {
            let art = if zeile.ganz.trim().is_empty() {
                Stueckart::Leerzeile
            } else {
                Stueckart::Kommentar
            };
            stuecke.push(Stueck {
                art,
                text: zeile.ganz.to_owned(),
            });
            continue;
        }
        let (wort, rest) = erstes_wort(zeile.inhalt);
        let mut text = zeile.ganz.to_owned();
        // Ein abgesetzter Block `{ … }` am Kopf geht über mehrere Zeilen.
        let mut tiefe = crate::metadaten::anhangs_tiefe(zeile.inhalt);
        while tiefe > 0 {
            let Some(folge) = zeilen.get(i).filter(|z| !z.ganz.trim().is_empty()) else {
                break;
            };
            text.push_str(folge.ganz);
            tiefe = crate::metadaten::tiefe_nach(folge.inhalt, tiefe);
            i += 1;
        }
        if zeile.inhalt.starts_with('{') {
            stuecke.push(Stueck {
                art: Stueckart::Element(Schluessel {
                    art: Elementart::Metadaten,
                    name: String::new(),
                    baustein: baustein.clone(),
                }),
                text,
            });
            continue;
        }
        let abschnitt = wort;
        if matches!(abschnitt, SYMBOL | FRAGE) || Werkzeugart::von(abschnitt).is_some() {
            // Der Abschnitt reicht bis zu seinem `ende`; fehlt es, bis vor den nächsten
            // Baustein (eine Frage auch bis vor die nächste Frage) oder zur letzten Zeile
            // mit Inhalt.
            let mut bis = i;
            let mut j = i;
            while let Some(z) = zeilen.get(j) {
                j += 1;
                if z.inhalt.is_empty() {
                    continue;
                }
                let erstes = erstes_wort(z.inhalt).0;
                if erstes == "component"
                    || erstes == crate::anschlussart::CONNECTOR
                    || (abschnitt == FRAGE && erstes == FRAGE)
                {
                    break;
                }
                bis = j;
                if erstes == "end" {
                    break;
                }
            }
            for dazu in zeilen.get(i..bis).unwrap_or_default() {
                text.push_str(dazu.ganz);
            }
            i = bis;
        }
        // `block Name:` ohne Inhalt nimmt die tiefer eingerückten Zeilen darunter mit, auch
        // über Kommentare und Leerzeilen hinweg, aber nicht über die letzte hinaus.
        if wort == "block" && ist_gruppenkopf(erstes_wort(kopf_ohne_anhang(zeile.ganz)).1) {
            let bis = ende_der_gruppe(zeilen, i);
            for dazu in zeilen.get(i..bis).unwrap_or_default() {
                text.push_str(dazu.ganz);
            }
            i = bis;
        }
        // Zeilen, die zum Element gehören, auch über Kommentare und Leerzeilen hinweg.
        let mut j = i;
        while let Some(z) = zeilen.get(j) {
            if z.inhalt.is_empty() {
                j += 1;
                continue;
            }
            if !gehoert_zu(wort, erstes_wort(z.inhalt).0) {
                break;
            }
            for dazwischen in zeilen.get(i..=j).unwrap_or_default() {
                text.push_str(dazwischen.ganz);
            }
            j += 1;
            i = j;
        }
        let art = if Fallzeile::von(wort).is_some() || ist_stuetzpunkt(wort) {
            Elementart::Unbekannt
        } else {
            kopfart_der_zeile(wort, rest)
        };
        let name = kopfname(art, rest);
        let schluessel = Schluessel {
            art,
            name: name.clone(),
            baustein: match art {
                Elementart::Baustein => None,
                _ => baustein.clone(),
            },
        };
        match art {
            Elementart::Baustein => baustein = Some(name),
            Elementart::Ende => baustein = None,
            _ => {}
        }
        stuecke.push(Stueck {
            art: Stueckart::Element(schluessel),
            text,
        });
    }
    stuecke
}

impl Quelltext {
    /// Liest einen Text. Jeder Text ist ein Quelltext, auch ein fehlerhafter; Fehler meldet
    /// erst [`Quelltext::modell`]. Linear in der Länge des Texts.
    #[must_use]
    pub fn lies(text: &str) -> Self {
        Self::lies_mit(text, &KeineQuelle)
    }

    /// Liest einen Text, der mit `import` andere Dateien nutzt, und hält deren Texte aus
    /// `quelle` fest: [`Quelltext::modell`] und die Prüfung der Änderungen lesen sie von
    /// dort, nicht erneut aus der Quelle. Eine Datei, die erst eine Änderung nutzt, fehlt
    /// also; dann den Quelltext neu lesen.
    #[must_use]
    pub fn lies_mit(text: &str, quelle: &dyn Quelle) -> Self {
        Self::lies_in("", text, quelle)
    }

    /// Wie [`Quelltext::lies_mit`] für eine Datei mit dem Pfad `pfad` unter der Wurzel
    /// von `quelle` (etwa `projekte/kran.wn`): Ihre `import`-Zeilen gelten relativ zu ihrem
    /// Ordner und dürfen mit `..` bis zur Wurzel führen; die Pfade der Quelle und der
    /// Befehle über Dateien ([`Quelltext::fuege_teil_ein`]) zählen ab der Wurzel.
    #[must_use]
    pub fn lies_in(pfad: &str, text: &str, quelle: &dyn Quelle) -> Self {
        let zeilenende = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let bibliothek = lade_in(text, pfad, quelle, Fehlend::Fehlt)
            .dateien
            .into_iter()
            .skip(1)
            .map(|d| (d.pfad, d.text.into_owned()))
            .collect();
        Self {
            stuecke: gliedere(&rohzeilen(text), None),
            zeilenende,
            bibliothek,
            pfad: pfad.to_owned(),
        }
    }

    /// Pfad der Datei unter der Wurzel ihrer Quelle ([`Quelltext::lies_in`]), sonst leer.
    #[must_use]
    pub fn pfad(&self) -> &str {
        &self.pfad
    }

    /// Der Text, zeichengenau wie gelesen (mit den Änderungen).
    #[must_use]
    pub fn schreibe(&self) -> String {
        let mut text = String::with_capacity(self.stuecke.iter().map(|s| s.text.len()).sum());
        for stueck in &self.stuecke {
            text.push_str(&stueck.text);
        }
        text
    }

    /// Liest das Modell aus dem Quelltext, mit allen Fehlern.
    #[must_use]
    pub fn modell(&self) -> Gelesen {
        lies_modell_alles_gehalten(&self.schreibe(), &self.pfad, &self.bibliothek)
    }

    /// Zeilenende der Datei (`\n` oder `\r\n`).
    #[must_use]
    pub fn zeilenende(&self) -> &'static str {
        self.zeilenende
    }

    /// Die Texte der genutzten Dateien nach Pfad.
    pub(crate) fn bibliothek(&self) -> &BTreeMap<String, String> {
        &self.bibliothek
    }

    /// Die Stücke in der Reihenfolge der Datei.
    #[must_use]
    pub fn stuecke(&self) -> &[Stueck] {
        &self.stuecke
    }

    /// Das Stück an einem Platz.
    #[must_use]
    pub fn stueck(&self, platz: Platz) -> Option<&Stueck> {
        self.stuecke.get(platz.0)
    }

    /// Platz des ersten Elements mit diesem Schlüssel (der Name darf ungefaltet sein).
    #[must_use]
    pub fn finde(&self, art: Elementart, name: &str, baustein: Option<&str>) -> Option<Platz> {
        let name = gefaltet(name.trim());
        let baustein = baustein.map(|b| gefaltet(b.trim()));
        self.stuecke
            .iter()
            .position(|s| {
                s.schluessel().is_some_and(|k| {
                    k.art == art
                        && k.name == name.as_ref()
                        && k.baustein.as_deref() == baustein.as_deref()
                })
            })
            .map(Platz)
    }

    /// Erste Zeile (ab 1) des Stücks an `platz`.
    fn erste_zeile(&self, platz: usize) -> usize {
        self.stuecke
            .get(..platz)
            .unwrap_or_default()
            .iter()
            .map(|s| s.text.matches('\n').count())
            .sum::<usize>()
            + 1
    }

    /// Liest neuen Text als genau ein Element im Baustein `component`.
    fn neues_element(
        &self,
        text: &str,
        baustein: Option<&String>,
    ) -> Result<Vec<Stueck>, Aenderungsfehler> {
        let mut text = text.to_owned();
        if !text.ends_with('\n') {
            text.push_str(self.zeilenende);
        }
        let stuecke = gliedere(&rohzeilen(&text), baustein.cloned());
        // Kommentarzeilen direkt davor gehen mit, damit Entferntes in einem Zug
        // zurückkommt; Leerzeilen nicht.
        let elemente = stuecke.iter().filter(|s| s.schluessel().is_some()).count();
        let passt = matches!(
            stuecke.split_last(),
            Some((element, davor))
                if element.schluessel().is_some()
                    && davor.iter().all(|s| s.art == Stueckart::Kommentar)
        );
        if !passt {
            return Err(Aenderungsfehler::KeinElement { stuecke: elemente });
        }
        if stuecke.iter().filter_map(Stueck::schluessel).any(|s| {
            matches!(
                s.art,
                Elementart::Baustein | Elementart::Ende | Elementart::Symbol
            )
        }) {
            return Err(Aenderungsfehler::Bausteinzeile);
        }
        Ok(stuecke)
    }

    /// Setzt `neu` an die Stelle `von..bis` (Stücke) und prüft die neuen Zeilen: Ein
    /// Fehler darin verhindert die Änderung.
    /// Mit `quelle` werden Dateien nachgeladen, die erst die Änderung nutzt.
    fn setze(
        &mut self,
        von: usize,
        bis: usize,
        neu: Vec<Stueck>,
        quelle: Option<&dyn Quelle>,
    ) -> Result<Vec<LeseFehler>, Aenderungsfehler> {
        let erste = self.erste_zeile(von);
        let zeilen: usize = neu.iter().map(|s| s.text.matches('\n').count()).sum();
        let mut kandidat = self.stuecke.clone();
        kandidat.splice(von..bis, neu);
        let text: String = kandidat.iter().map(|s| s.text.as_str()).collect();
        let mut bibliothek = None;
        if let Some(quelle) = quelle {
            let verbund = Verbund(&self.bibliothek, quelle);
            let mut neue = self.bibliothek.clone();
            for datei in lade_in(&text, &self.pfad, &verbund, Fehlend::Fehlt)
                .dateien
                .into_iter()
                .skip(1)
            {
                neue.entry(datei.pfad)
                    .or_insert_with(|| datei.text.into_owned());
            }
            bibliothek = Some(neue);
        }
        // Mit Quelle ist alles geladen, was es gibt: Was dann fehlt, gibt es nicht.
        let gelesen = match &bibliothek {
            Some(neue) => lies_modell_alles_in(&text, &self.pfad, neue),
            None => lies_modell_alles_gehalten(&text, &self.pfad, &self.bibliothek),
        };
        if let Some(fehler) = gelesen.fehler.iter().find(|f| {
            f.stelle.datei == Datei::HAUPT && (erste..erste + zeilen).contains(&f.stelle.zeile)
        }) {
            return Err(Aenderungsfehler::Lesen(LeseFehler {
                stelle: Stelle {
                    zeile: fehler.stelle.zeile + 1 - erste,
                    ..fehler.stelle
                },
                ..fehler.clone()
            }));
        }
        self.stuecke = kandidat;
        if let Some(bibliothek) = bibliothek {
            self.bibliothek = bibliothek;
        }
        Ok(gelesen.fehler)
    }

    /// Ersetzt den Text des Elements an `platz`. Der neue Text ist genau ein Element und
    /// bleibt im selben Baustein.
    ///
    /// # Errors
    /// [`Aenderungsfehler`], der Quelltext bleibt dann unverändert.
    pub fn ersetze(&mut self, platz: Platz, text: &str) -> Result<(), Aenderungsfehler> {
        self.ersetze_aus(platz, text, None)
    }

    /// Wie [`Quelltext::ersetze`]; nutzt der neue Text eine Datei, die noch nicht geladen
    /// ist, kommt sie aus `quelle`.
    ///
    /// # Errors
    /// Wie [`Quelltext::ersetze`].
    pub fn ersetze_mit(
        &mut self,
        platz: Platz,
        text: &str,
        quelle: &dyn Quelle,
    ) -> Result<(), Aenderungsfehler> {
        self.ersetze_aus(platz, text, Some(quelle))
    }

    fn ersetze_aus(
        &mut self,
        platz: Platz,
        text: &str,
        quelle: Option<&dyn Quelle>,
    ) -> Result<(), Aenderungsfehler> {
        let alt = self
            .stuecke
            .get(platz.0)
            .and_then(Stueck::schluessel)
            .filter(|s| {
                !matches!(
                    s.art,
                    Elementart::Baustein | Elementart::Ende | Elementart::Symbol
                )
            })
            .ok_or(Aenderungsfehler::KeinPlatz { platz })?;
        let neu = self.neues_element(text, alt.baustein.as_ref())?;
        self.setze(platz.0, platz.0 + 1, neu, quelle).map(|_| ())
    }

    /// Fügt ein Element ein.
    ///
    /// # Errors
    /// [`Aenderungsfehler`], der Quelltext bleibt dann unverändert.
    pub fn fuege_ein(&mut self, ort: Einfuegeort<'_>, text: &str) -> Result<(), Aenderungsfehler> {
        self.fuege_ein_aus(ort, text, None)
    }

    /// Wie [`Quelltext::fuege_ein`]; nutzt der neue Text eine Datei, die noch nicht
    /// geladen ist (etwa eine neue `import`-Zeile), kommt sie aus `quelle`. Ohne Quelle ist
    /// sie [`crate::NutzeFehler::DateiNichtGeladen`].
    ///
    /// # Errors
    /// Wie [`Quelltext::fuege_ein`].
    pub fn fuege_ein_mit(
        &mut self,
        ort: Einfuegeort<'_>,
        text: &str,
        quelle: &dyn Quelle,
    ) -> Result<(), Aenderungsfehler> {
        self.fuege_ein_aus(ort, text, Some(quelle))
    }

    fn fuege_ein_aus(
        &mut self,
        ort: Einfuegeort<'_>,
        text: &str,
        quelle: Option<&dyn Quelle>,
    ) -> Result<(), Aenderungsfehler> {
        let (stelle, baustein) = match ort {
            Einfuegeort::Nach(platz) => {
                let schluessel = self
                    .stuecke
                    .get(platz.0)
                    .and_then(Stueck::schluessel)
                    .ok_or(Aenderungsfehler::KeinPlatz { platz })?;
                match schluessel.art {
                    Elementart::Baustein => (self.ende_von(platz.0) + 1, None),
                    Elementart::Ende => (platz.0 + 1, None),
                    _ => (platz.0 + 1, schluessel.baustein.clone()),
                }
            }
            Einfuegeort::EndeVon(name) => {
                let kopf = self
                    .finde(Elementart::Baustein, name, None)
                    .ok_or_else(|| Aenderungsfehler::UnbekannterBaustein {
                        name: name.to_owned(),
                    })?;
                let ende = self.ende_von(kopf.0);
                (ende, Some(gefaltet(name.trim()).into_owned()))
            }
            Einfuegeort::Dateiende => (self.stuecke.len(), None),
        };
        let neu = self.neues_element(text, baustein.as_ref())?;
        // Eine letzte Zeile ohne Zeilenende bekommt eins, damit das Neue eine eigene Zeile ist.
        let mut vorher = None;
        if let Some(davor) = stelle.checked_sub(1).and_then(|i| self.stuecke.get_mut(i))
            && !davor.text.ends_with('\n')
        {
            vorher = Some(davor.text.clone());
            davor.text.push_str(self.zeilenende);
        }
        let ergebnis = self.setze(stelle, stelle, neu, quelle).map(|_| ());
        if let (Err(_), Some(text)) = (&ergebnis, vorher)
            && let Some(davor) = stelle.checked_sub(1).and_then(|i| self.stuecke.get_mut(i))
        {
            davor.text = text;
        }
        ergebnis
    }

    /// Macht die Größe an `platz` zum Anschluss ihres Bausteins (`port` statt
    /// `quantity`) oder zurück zur Größe. Nur das Schlüsselwort ändert sich, der Rest der
    /// Zeile bleibt zeichengenau. Ist sie es schon, ändert sich nichts. Für eine Größe in
    /// einer genutzten Datei geht der Befehl an den Quelltext dieser Datei.
    ///
    /// # Errors
    /// [`Aenderungsfehler::KeinPlatz`], wenn dort keine Größe steht;
    /// [`Aenderungsfehler::AnschlussAusserhalb`] für eine Größe außerhalb eines Bausteins.
    pub fn setze_anschluss(
        &mut self,
        platz: Platz,
        anschluss: bool,
    ) -> Result<(), Aenderungsfehler> {
        let stueck = self
            .stuecke
            .get_mut(platz.0)
            .filter(|s| s.schluessel().is_some_and(|k| k.art == Elementart::Groesse))
            .ok_or(Aenderungsfehler::KeinPlatz { platz })?;
        if anschluss && stueck.schluessel().is_some_and(|k| k.baustein.is_none()) {
            return Err(Aenderungsfehler::AnschlussAusserhalb);
        }
        let wort = erstes_wort(stueck.text.trim_start()).0;
        if (wort == "port") == anschluss {
            return Ok(());
        }
        let von = stueck.text.len() - stueck.text.trim_start().len();
        let neu = if anschluss { "port" } else { "quantity" };
        stueck.text.replace_range(von..von + wort.len(), neu);
        let schluessel = stueck.schluessel().cloned();
        if !anschluss
            && let Some(Schluessel {
                name,
                baustein: Some(baustein),
                ..
            }) = schluessel
        {
            self.entferne_platzzeile(&baustein, &name);
        }
        Ok(())
    }

    /// Setzt den Bereich der Größe an `platz` auf `von..bis` oder nimmt ihn weg (`None`).
    /// Die Grenzen stehen danach da, wie sie übergeben sind; alles andere in der Zeile
    /// (Art, Wertemenge, Beschreibung, Kommentar, Abstände) bleibt zeichengenau. Ein neuer
    /// Bereich steht hinter der Art, sonst hinter der Einheit. Kein Lesen des Modells.
    ///
    /// # Errors
    /// [`Aenderungsfehler::KeinPlatz`], wenn dort keine Größe steht;
    /// [`Aenderungsfehler::BereichUngueltig`], wenn die Zeile mit dem Bereich nicht lesbar
    /// wäre (Grenzen keine Zahlen oder verkehrt, `integer` ohne Bereich, ein Wert der Liste
    /// `from` außerhalb). Der Quelltext ist dann unverändert.
    pub fn setze_bereich(
        &mut self,
        platz: Platz,
        bereich: Option<(&str, &str)>,
    ) -> Result<(), Aenderungsfehler> {
        let stueck = self
            .stuecke
            .get_mut(platz.0)
            .filter(|s| s.schluessel().is_some_and(|k| k.art == Elementart::Groesse))
            .ok_or(Aenderungsfehler::KeinPlatz { platz })?;
        let text = &stueck.text;
        let zeile = ohne_kommentar(text.lines().next().unwrap_or_default());
        let (_, rest) = erstes_wort(zeile);
        let ungueltig = |name: &str, grund: String| Aenderungsfehler::BereichUngueltig {
            groesse: name.to_owned(),
            grund,
        };
        let name = erstes_wort(rest).0;
        let (_, teile) =
            lies_groesse_teile(rest).map_err(|roh| ungueltig(name, roh.ursache.to_string()))?;
        let ab = |stueck: &str| stueck.as_ptr().addr().saturating_sub(text.as_ptr().addr());
        let neu = bereich.map(|(von, bis)| format!("{}..{}", von.trim(), bis.trim()));
        let mut geaendert = text.clone();
        match (teile.bereich(), &neu) {
            (Some(alt), Some(neu)) => {
                geaendert.replace_range(ab(alt)..ab(alt) + alt.len(), neu);
            }
            (Some(alt), None) => {
                // Mit dem Leerraum davor.
                let bis = ab(alt) + alt.len();
                let von = text.get(..ab(alt)).map_or(ab(alt), |t| t.trim_end().len());
                geaendert.replace_range(von..bis, "");
            }
            (None, Some(neu)) => {
                // Hinter der Einheit.
                let nach_einheit = rest.find(']').map_or(rest.len(), |i| i + 1);
                let hinter = ab(rest) + nach_einheit;
                geaendert.insert_str(hinter, &format!(" {neu}"));
            }
            (None, None) => return Ok(()),
        }
        // Die neue Zeile muss als Größe lesbar sein, mit gültiger Wertemenge.
        let neue_zeile = ohne_kommentar(geaendert.lines().next().unwrap_or_default());
        let mut groesse = lies_groesse_teile(erstes_wort(neue_zeile).1)
            .map_err(|roh| ungueltig(name, roh.ursache.to_string()))?
            .0;
        pruefe_wertemenge(&mut groesse).map_err(|fehler| ungueltig(name, fehler.to_string()))?;
        stueck.text = geaendert;
        Ok(())
    }

    /// Platz des `end` zum Baustein an `kopf` (oder das letzte Stück, wenn es fehlt).
    fn ende_von(&self, kopf: usize) -> usize {
        self.stuecke
            .iter()
            .enumerate()
            .skip(kopf + 1)
            .find(|(_, s)| {
                s.schluessel()
                    .is_some_and(|k| matches!(k.art, Elementart::Ende | Elementart::Baustein))
            })
            .map_or(self.stuecke.len().saturating_sub(1), |(i, _)| i)
    }

    /// Entfernt das Element an `platz` mit einem Kommentar direkt darüber (ohne Leerzeile
    /// dazwischen); ein Anschluss auch mit seinem Platz im Abschnitt `symbol` (ein
    /// Platzhalter `{x}` in einem Text bleibt stehen und wird beim Lesen ein Hinweis). Ein
    /// Baustein geht mit allem bis zu seinem `end`. Der Abschnitt `symbol` selbst geht als
    /// Ganzes.
    ///
    /// # Errors
    /// [`Aenderungsfehler::KeinPlatz`], wenn dort kein Element steht.
    pub fn entferne(&mut self, platz: Platz) -> Result<(), Aenderungsfehler> {
        let schluessel = self
            .stuecke
            .get(platz.0)
            .and_then(Stueck::schluessel)
            .filter(|s| s.art != Elementart::Ende)
            .ok_or(Aenderungsfehler::KeinPlatz { platz })?;
        let bis = match schluessel.art {
            Elementart::Baustein => self.ende_von(platz.0) + 1,
            _ => platz.0 + 1,
        };
        let mut von = platz.0;
        while von > 0
            && self
                .stuecke
                .get(von - 1)
                .is_some_and(|s| s.art == Stueckart::Kommentar)
        {
            von -= 1;
        }
        let anschluss = (self.stuecke.get(platz.0).and_then(Stueck::bildart)
            == Some(Bildart::Groesse))
        .then(|| {
            schluessel
                .baustein
                .clone()
                .map(|b| (b, schluessel.name.clone()))
        })
        .flatten();
        self.stuecke.drain(von..bis.min(self.stuecke.len()));
        if let Some((baustein, name)) = anschluss {
            self.entferne_platzzeile(&baustein, &name);
        }
        Ok(())
    }

    /// Benennt eine Größe, einen Block, ein Teil oder einen Baustein um, mit allen
    /// Verweisen. Linear in der Länge des Texts.
    /// Nur in dieser Datei: Was andere Dateien nutzen oder was in einer genutzten Datei
    /// steht, benennt [`crate::umbenennen::benenne_um`] über alle Dateien um.
    ///
    /// # Errors
    /// [`Aenderungsfehler`]: unbekannter alter Name, vergebener oder ungültiger neuer Name.
    pub fn benenne_um(
        &mut self,
        was: Umbenennung<'_>,
        alt: &str,
        neu: &str,
    ) -> Result<(), Aenderungsfehler> {
        let alt_g = gefaltet(alt.trim()).into_owned();
        let neu = neu.trim();
        let neu_g = gefaltet(neu).into_owned();
        let (arten, bereich): (&[Elementart], Option<String>) = match was {
            Umbenennung::Groesse(b) => {
                (&[Elementart::Groesse], b.map(|b| gefaltet(b).into_owned()))
            }
            Umbenennung::Block(b) => (&[Elementart::Block], b.map(|b| gefaltet(b).into_owned())),
            Umbenennung::Teil(b) => (&[Elementart::Teil], b.map(|b| gefaltet(b).into_owned())),
            Umbenennung::Baustein => (&[Elementart::Baustein], None),
        };
        let gibt = |art: Elementart, name: &str| {
            self.stuecke
                .iter()
                .filter_map(Stueck::schluessel)
                .any(|k| k.art == art && k.name == name && k.baustein == bereich)
        };
        if !arten.iter().any(|a| gibt(*a, &alt_g)) {
            // Ein Baustein, oder der Baustein des Namens, in einer genutzten Datei.
            let baustein = match was {
                Umbenennung::Baustein => Some(alt_g.as_str()),
                _ => bereich.as_deref(),
            };
            if let Some(datei) = baustein.and_then(|b| self.datei_mit_baustein(b)) {
                return Err(Aenderungsfehler::InAndererDatei {
                    name: alt.to_owned(),
                    datei: datei.to_owned(),
                });
            }
            return Err(Aenderungsfehler::UnbekannterName {
                name: alt.to_owned(),
            });
        }
        let gueltig = match was {
            Umbenennung::Block(_) => !neu.is_empty() && !neu.contains(':'),
            _ => pruefe_groessenname(neu).is_ok(),
        };
        if !gueltig
            || ist_schluesselwort(neu)
            || RESERVIERT.contains(&neu)
            || FUNKTIONEN.contains(&neu_g.as_str())
        {
            return Err(Aenderungsfehler::UngueltigerName {
                name: neu.to_owned(),
            });
        }
        // Größen, Auswahlen und Teile teilen sich die Namen eines Sichtbereichs.
        let mitbewerber: &[Elementart] = match was {
            Umbenennung::Groesse(_) | Umbenennung::Teil(_) => &[
                Elementart::Groesse,
                Elementart::Auswahl,
                Elementart::Katalog,
                Elementart::Teil,
            ],
            Umbenennung::Block(_) => &[Elementart::Block],
            Umbenennung::Baustein => &[Elementart::Baustein],
        };
        if neu_g != alt_g && mitbewerber.iter().any(|a| gibt(*a, &neu_g)) {
            return Err(Aenderungsfehler::NameVergeben {
                name: neu.to_owned(),
            });
        }
        let ziel = Ziel {
            was,
            bereich,
            alt: alt_g,
        };
        let teile = self.teile_je_bereich();
        let mut text = String::with_capacity(self.stuecke.iter().map(|s| s.text.len()).sum());
        for stueck in &self.stuecke {
            match stueck.schluessel() {
                Some(k) => {
                    // Der Anhang `@ …  {…}` gehört der Zeile, aber kein Name darin ist ein Verweis.
                    let (maske, anhang) = crate::metadaten::maskiere_anhang(&stueck.text);
                    let mut umgeschrieben = String::new();
                    benenne_im_stueck(&maske, k, &ziel, neu, &teile, &mut umgeschrieben);
                    text.push_str(&crate::metadaten::stelle_anhang_wieder(
                        umgeschrieben,
                        anhang,
                    ));
                }
                None => text.push_str(&stueck.text),
            }
        }
        self.stuecke = gliedere(&rohzeilen(&text), None);
        Ok(())
    }

    /// Pfad der genutzten Datei, in der der Baustein `name` (gefaltet) steht.
    fn datei_mit_baustein(&self, name: &str) -> Option<&str> {
        self.bibliothek.iter().find_map(|(pfad, text)| {
            gliedere(&rohzeilen(text), None)
                .iter()
                .filter_map(Stueck::schluessel)
                .any(|k| k.art == Elementart::Baustein && k.name == name)
                .then_some(pfad.as_str())
        })
    }

    /// Je Sichtbereich (Modell `None` oder Baustein) die Teile mit ihrem Baustein, gefaltet.
    fn teile_je_bereich(&self) -> HashMap<Option<String>, HashMap<String, String>> {
        let mut teile: HashMap<Option<String>, HashMap<String, String>> = HashMap::new();
        for stueck in &self.stuecke {
            let Some(k) = stueck.schluessel().filter(|k| k.art == Elementart::Teil) else {
                continue;
            };
            let (_, rest) = erstes_wort(ohne_kommentar(stueck.text.trim_end()).trim());
            if let Ok(kopf) = lies_teil_kopf(rest) {
                teile
                    .entry(k.baustein.clone())
                    .or_default()
                    .insert(k.name.clone(), gefaltet(kopf.baustein).into_owned());
            }
        }
        teile
    }
}

/// Wörter, die in Köpfen und Bedingungen eine Bedeutung haben und kein Name sein dürfen.
pub(crate) const RESERVIERT: [&str; 9] = [
    "over", "per", "is", "and", "or", "from", "integer", "depends", "balance",
];

/// Namen der Funktionen in Formeln: kein neuer Name, und ein Name vor `(` ist nie ein
/// Verweis.
pub(crate) const FUNKTIONEN: [&str; 18] = [
    "sin", "cos", "tan", "exp", "ln", "sqrt", "asin", "acos", "atan", "abs", "min", "max", "der",
    "argmax", "argmin", "integral", "first", "jump",
];

/// Was umbenannt wird, gefaltet.
struct Ziel<'a> {
    was: Umbenennung<'a>,
    bereich: Option<String>,
    alt: String,
}

/// Wie ein Stück einer Zeile zu lesen ist.
#[derive(Clone)]
enum Bezug {
    /// Name eines Elements dieser Art im Sichtbereich der Zeile.
    Name(Elementart),
    /// Name eines Bausteins.
    Baustein,
    /// Größen und Pfade im Sichtbereich der Zeile.
    Groessen,
    /// Größen und Pfade im Baustein mit diesem Namen (innere Seite einer Übergabe).
    GroessenIn(String),
}

/// Byte, an dem `part` in `integer` beginnt.
fn versatz(ganz: &str, teil: &str) -> Option<usize> {
    teil.as_ptr().addr().checked_sub(ganz.as_ptr().addr())
}

/// Die Stücke einer Zeile, die Namen tragen, mit ihrer Lesart.
#[expect(clippy::too_many_lines, reason = "ein Zweig je Art von Zeile")]
fn bezuege<'a>(inhalt: &'a str, kopf: &str) -> Vec<(&'a str, Bezug)> {
    let (wort, rest) = erstes_wort(inhalt);
    let vor_und_nach = |art| match rest.split_once(':') {
        Some((name, nach)) => vec![(name.trim(), Bezug::Name(art)), (nach, Bezug::Groessen)],
        None => Vec::new(),
    };
    // Zeilen des Abschnitts `symbol`: der Anschluss eines Platzes und die Größen in den
    // Platzhaltern eines Texts.
    if kopfart(erstes_wort(kopf).0) == Elementart::Symbol {
        if wort == ANSCHLUSS {
            return match rest.split_once(':') {
                Some((name, _)) => vec![(name.trim(), Bezug::Name(Elementart::Groesse))],
                None => Vec::new(),
            };
        }
        return platzhalter_der_zeile(inhalt)
            .into_iter()
            .map(|name| (name, Bezug::Groessen))
            .collect();
    }
    // Zeilen eines Werkzeugs: die Formeln über Größen des Modells, die das Werkzeug nennt.
    if let Some(art) = Werkzeugart::von(erstes_wort(kopf).0) {
        if std::ptr::eq(inhalt, kopf) {
            return Vec::new();
        }
        return crate::werkzeug::formelstuecke(art, inhalt)
            .into_iter()
            .filter_map(|(von, bis)| inhalt.get(von..bis))
            .map(|stueck| (stueck, Bezug::Groessen))
            .collect();
    }
    // Zeilen des Abschnitts `frage`: die Größen und Nachweise des Modells, die sie nennen.
    if kopfart(erstes_wort(kopf).0) == Elementart::Frage {
        if std::ptr::eq(inhalt, kopf) {
            return Vec::new();
        }
        let Some(fragewort) = Fragewort::von(wort) else {
            return match Fallzeile::von(wort) {
                Some(Fallzeile::Wenn | Fallzeile::Sonst) => vec![(rest, Bezug::Groessen)],
                Some(Fallzeile::Bis | Fallzeile::Je) | None => Vec::new(),
            };
        };
        let namen = |paare: Vec<crate::frage::Paar<'a>>| {
            paare
                .into_iter()
                .map(|p| (p.name, Bezug::Groessen))
                .collect()
        };
        return match zerlege_zeile(fragewort, rest) {
            Ok(
                Fragezeile::Bekannt(paare)
                | Fragezeile::Streuung(paare)
                | Fragezeile::Spanne(paare),
            ) => namen(paare),
            Ok(Fragezeile::Auslegungsfall { werte, .. }) => namen(werte),
            Ok(Fragezeile::Gesucht(liste) | Fragezeile::Konstant(liste)) => {
                liste.into_iter().map(|n| (n, Bezug::Groessen)).collect()
            }
            Ok(Fragezeile::Optimiere(freie) | Fragezeile::Bereich(freie)) => freie
                .into_iter()
                .map(|f| (f.name, Bezug::Groessen))
                .collect(),
            Ok(Fragezeile::Ziel { groesse, .. }) => vec![(groesse, Bezug::Groessen)],
            Ok(Fragezeile::Nachweise(liste)) => liste
                .into_iter()
                .map(|n| (n, Bezug::Name(Elementart::Block)))
                .collect(),
            Ok(Fragezeile::Block(_) | Fragezeile::Tabelle(_)) => match rest.split_once(':') {
                Some((_, nach)) => vec![(nach, Bezug::Groessen)],
                None => Vec::new(),
            },
            Ok(Fragezeile::Start(_)) | Err(_) => Vec::new(),
        };
    }
    // Zeilen unter einem Kopf.
    if !std::ptr::eq(inhalt, kopf) && !kopf.is_empty() {
        return match Fallzeile::von(wort) {
            Some(Fallzeile::Wenn | Fallzeile::Sonst) => vec![(rest, Bezug::Groessen)],
            Some(Fallzeile::Bis | Fallzeile::Je) | None => Vec::new(),
        };
    }
    match wort {
        "port" if crate::lesen::buendelzeile(rest).is_some() => {
            match crate::lesen::buendelzeile(rest) {
                Some((name, nach)) => vec![
                    (name, Bezug::Name(Elementart::Groesse)),
                    (erstes_wort(nach).0, Bezug::Baustein),
                ],
                None => Vec::new(),
            }
        }
        "quantity" | "port" | crate::anschlussart::FLOW => {
            let mut liste = vec![(erstes_wort(rest).0, Bezug::Name(Elementart::Groesse))];
            if let Some(formel) = formel_der_groessenzeile(rest) {
                liste.push((formel, Bezug::Groessen));
            }
            liste
        }
        "block" | "cases" | "steps" | "curve" => vor_und_nach(Elementart::Block),
        crate::lesen::VARIANTEN => vor_und_nach(Elementart::Katalog),
        "data" => vor_und_nach(Elementart::Daten),
        "point" => match rest.split_once(':') {
            Some((_, nach)) => nach
                .split(',')
                .filter_map(|e| e.split_once('=').map(|(g, _)| (g, Bezug::Groessen)))
                .collect(),
            None => Vec::new(),
        },
        "component" | crate::anschlussart::CONNECTOR => {
            vec![(erstes_wort(rest).0, Bezug::Baustein)]
        }
        "part" => {
            let Ok(kopf) = lies_teil_kopf(rest) else {
                return Vec::new();
            };
            let mut liste = vec![
                (kopf.name, Bezug::Name(Elementart::Teil)),
                (kopf.baustein, Bezug::Baustein),
            ];
            let baustein = gefaltet(kopf.baustein).into_owned();
            if let Some((_, klammer)) = rest.split_once('(') {
                for paar in klammer.trim_end_matches(')').split(',') {
                    if let Some((innen, aussen)) = paar.split_once('=') {
                        liste.push((innen, Bezug::GroessenIn(baustein.clone())));
                        liste.push((aussen, Bezug::Groessen));
                    }
                }
            }
            liste
        }
        _ => Vec::new(),
    }
}

/// Die Bytes einer Zeile, an denen das Ziel genannt ist: sein Name im Kopf und alle
/// Verweise. `kopfzeile` ist der Inhalt der ersten Zeile des Stücks, `range` der
/// Sichtbereich des Stücks.
fn nennungen_der_zeile(
    zeile: &str,
    inhalt: &str,
    kopfzeile: &str,
    bereich: Option<&String>,
    ziel: &Ziel<'_>,
    teile: &HashMap<Option<String>, HashMap<String, String>>,
) -> Vec<(usize, usize)> {
    let mut ersetzungen: Vec<(usize, usize)> = Vec::new();
    for (stueck, bezug) in bezuege(inhalt, kopfzeile) {
        let Some(anfang) = versatz(zeile, stueck) else {
            continue;
        };
        match bezug {
            Bezug::Name(art) => {
                let name = stueck.trim();
                let passt = match (ziel.was, art) {
                    (Umbenennung::Groesse(_), Elementart::Groesse)
                    | (Umbenennung::Block(_), Elementart::Block)
                    | (Umbenennung::Teil(_), Elementart::Teil) => bereich == ziel.bereich.as_ref(),
                    _ => false,
                };
                if passt
                    && gefaltet(name) == ziel.alt.as_str()
                    && let Some(a) = versatz(zeile, name)
                {
                    ersetzungen.push((a, a + name.len()));
                }
            }
            Bezug::Baustein => {
                let name = stueck.trim();
                if ziel.was == Umbenennung::Baustein
                    && gefaltet(name) == ziel.alt.as_str()
                    && let Some(a) = versatz(zeile, name)
                {
                    ersetzungen.push((a, a + name.len()));
                }
            }
            Bezug::Groessen => {
                pfade(stueck, anfang, bereich, ziel, teile, &mut ersetzungen);
            }
            Bezug::GroessenIn(baustein) => {
                pfade(
                    stueck,
                    anfang,
                    Some(&baustein),
                    ziel,
                    teile,
                    &mut ersetzungen,
                );
            }
        }
    }
    ersetzungen.sort_unstable();
    ersetzungen
}

/// Schreibt den Text eines Stücks mit umbenannten Namen nach `from`.
fn benenne_im_stueck(
    text: &str,
    schluessel: &Schluessel,
    ziel: &Ziel<'_>,
    neu: &str,
    teile: &HashMap<Option<String>, HashMap<String, String>>,
    aus: &mut String,
) {
    let mut kopf: Option<&str> = None;
    for zeile in text.split_inclusive('\n') {
        let inhalt = ohne_kommentar(zeile.trim_end_matches(['\n', '\r'])).trim();
        if inhalt.is_empty() {
            aus.push_str(zeile);
            continue;
        }
        let kopfzeile = *kopf.get_or_insert(inhalt);
        let mut bisher = 0;
        for (a, e) in nennungen_der_zeile(
            zeile,
            inhalt,
            kopfzeile,
            schluessel.baustein.as_ref(),
            ziel,
            teile,
        ) {
            if a < bisher {
                continue;
            }
            aus.push_str(zeile.get(bisher..a).unwrap_or_default());
            aus.push_str(neu);
            bisher = e;
        }
        aus.push_str(zeile.get(bisher..).unwrap_or_default());
    }
}

/// Sucht in `text` (ab Byte `anfang` der Zeile) Namen und Pfade, die auf das Ziel zeigen,
/// und vermerkt die Bytes der zu ersetzenden Glieder.
fn pfade(
    text: &str,
    anfang: usize,
    bereich: Option<&String>,
    ziel: &Ziel<'_>,
    teile: &HashMap<Option<String>, HashMap<String, String>>,
    ersetzungen: &mut Vec<(usize, usize)>,
) {
    let mut wortanfang = None;
    let ist_namenszeichen = |c: char| {
        c.is_alphanumeric() || c == '_' || c == '.' || crate::ausdruck::ist_kombinierend(c)
    };
    let mut woerter = Vec::new();
    // In Anführungszeichen steht ein Zeilenname ([`crate::zeilenname`]), keine Größe.
    let mut in_text = false;
    for (i, c) in text
        .char_indices()
        .chain(std::iter::once((text.len(), ' ')))
    {
        if c == '"' {
            in_text = !in_text;
        }
        match (wortanfang, ist_namenszeichen(c) && !in_text) {
            (None, true) => wortanfang = Some(i),
            (Some(a), false) => {
                woerter.push((a, i));
                wortanfang = None;
            }
            _ => {}
        }
    }
    for (a, e) in woerter {
        let Some(wort) = text.get(a..e) else { continue };
        if wort.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
            continue;
        }
        // Ein Name direkt vor einer Klammer ist ein Funktionsaufruf.
        if text
            .get(e..)
            .is_some_and(|danach| danach.trim_start().starts_with('('))
        {
            continue;
        }
        // Glied für Glied: Teile führen in ihren Baustein, das letzte ist die Größe.
        let mut sicht = bereich.cloned();
        let mut glied_anfang = a;
        let glieder: Vec<&str> = wort.split('.').collect();
        for (k, glied) in glieder.iter().enumerate() {
            let letztes = k + 1 == glieder.len();
            let g = gefaltet(glied);
            let trifft = match ziel.was {
                Umbenennung::Groesse(_) => letztes,
                Umbenennung::Teil(_) => !letztes,
                Umbenennung::Block(_) | Umbenennung::Baustein => false,
            } && sicht == ziel.bereich
                && g == ziel.alt.as_str();
            if trifft {
                ersetzungen.push((anfang + glied_anfang, anfang + glied_anfang + glied.len()));
            }
            if !letztes {
                let naechste = teile.get(&sicht).and_then(|t| t.get(g.as_ref())).cloned();
                let Some(naechste) = naechste else { break };
                sicht = Some(naechste);
            }
            glied_anfang += glied.len() + 1;
        }
    }
}

/// Die gefalteten Namen der Elemente einer Art im Quelltext, für Tests und Prüfungen.
#[must_use]
pub fn namen(quelltext: &Quelltext, art: Elementart) -> HashSet<String> {
    quelltext
        .stuecke
        .iter()
        .filter_map(Stueck::schluessel)
        .filter(|k| k.art == art)
        .map(|k| k.name.clone())
        .collect()
}
