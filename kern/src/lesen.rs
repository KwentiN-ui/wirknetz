//! Textformat `.wn` lesen.
//!
//! ```text
//! quantity <name> [<einheit>] [<von>..<bis>] [integer|from <wert>, ...] ["Beschreibung"]
//! variants <Name>
//!   <zeile>                             (<zeile>: S235 oder "6204")
//! variants <Name>: <größe> [<einheit>], <größe>, ...
//!   <zeile>: <wert>, <wert>, ...
//! block <Name>: <ausdruck> = <ausdruck>
//! block <Name>: <ausdruck> <= <ausdruck>
//! block <Name>: depends a, b, c
//! block <Name>: balance a, b | c, d
//! block <Name>: scaling a^1 * b^-0.75 * c^2
//! point <Name>: a = 1.0, b = 2e3
//! data <Name>: a, b
//! uncertainty <Name>: 0.25, -
//! row <Name>: 21.5, 0.030±0.005
//! import "<pfad>": <Baustein>, ...
//! component <Name>
//! part <name>: <Baustein> (innen = außen, ...)
//! end
//! cases <Name>:
//!   if <vergleich> [and <vergleich> ...]: <ausdruck> = <ausdruck>
//!   else: <ausdruck> = <ausdruck>
//! steps <Name>: <größe> over <größe>
//!   upto <wert>: <wert>
//!   else: <wert>
//! curve <Name>: <größe> over <größe>
//!   <stelle>: <wert>
//! ```
//! Ein Fallblock (`cases`) und eine Stufentabelle (`steps`) nehmen die direkt folgenden
//! Zeilen mit `if`, `else` beziehungsweise `upto`, `else` als ihre Fälle, siehe
//! [`crate::fall`]. Ein Vergleich ist `<`, `<=`, `>` oder `>=`; `upto g` heißt `<= g`.
//! `a >= b` wird als Ungleichung `b <= a` gespeichert. Eine Kennlinie (`curve`) nimmt
//! die direkt folgenden Zeilen `<stelle>: <wert>` als Stützpunkte, siehe
//! [`crate::kennlinie`]; eine solche Zeile beginnt mit einer Ziffer, einem Vorzeichen oder
//! einem Punkt.
//! Die eckigen Klammern um die Einheit stehen wörtlich im Text und sind Pflicht
//! (dimensionslos: `[1]`),
//! Bereich und Beschreibung sind wahlweise und stehen in dieser Reihenfolge.
//! `#` leitet einen Kommentar ein (außer in einer Beschreibung), Leerzeilen sind erlaubt.
//! Größen dürfen in der Datei auch nach den Blöcken stehen, die sie benutzen:
//! Zuerst werden alle `quantity`-Zeilen gelesen, dann die Variantentabellen, dann
//! die Teile, danach Blöcke, Punkte und Datenreihen.
//!
//! Eine Größe nimmt mit `integer` nur ganze Zahlen ihres Bereichs an, mit `from` nur die Werte
//! der Liste (streng steigend; ohne Bereich folgt er aus der Liste). Eine Variantentabelle
//! (`variants`) ist eine Größe ohne Zahl: Ihr Wert ist einer ihrer Zeilennamen (die direkt
//! folgenden Zeilen), ein Punkt setzt ihn mit `Werkstoff = S235`, eine Frage mit
//! `known Werkstoff = S235`. Mit Spalten (ein Katalog) trägt jede Zeile
//! (`<zeile>: <wert>, ...`) je Spaltengröße einen Wert; eine Einheit im Kopf
//! (`Re [MPa]`) gilt für Zahlen ohne eigene Einheit; er legt je Spalte einen
//! Block `Name (spalte)` an ([`crate::Inhalt::Katalogspalte`]). Spalten eines Katalogs sind
//! Größen dieses Sichtbereichs, keine Pfade in Teile.
//!
//! Der Name einer Zeile ist ohne Anführungszeichen ein Bezeichner wie der Name einer Größe
//! (`S235`) und in Anführungszeichen jeder Text ohne Anführungszeichen und Zeilenumbruch
//! (`"6204"`, `"8.8"`, `"M10x1,5"`, `"IPE 200"`); `"M12"` und `M12` sind derselbe Name.
//! Das gilt überall, wo eine Zeile genannt wird: unter `variants`, als Wahl
//! in `point` und unter `known` einer Frage, nach `is` in einer Bedingung und in der Zeile
//! `per:` einer Stufentabelle, siehe [`crate::zeilenname`].
//!
//! Eine Datenreihe beginnt mit `data` und ihren Spalten. Danach, unter ihrem Namen:
//! wahlweise einmal `uncertainty` mit der absoluten halben Breite je Spalte (`-` für keine
//! Angabe), und je Messung eine `row` mit einem Wert je Spalte. Eine Zelle darf ihre
//! eigene Unschärfe tragen: `0.030±0.005` (oder `0.030+-0.005`).
//!
//! Ein Baustein reicht von `component` bis `end` und enthält nur `quantity`, `block` und
//! `part`. Ein Teil verwendet einen Baustein, der vor ihm steht; seine Größen und Blöcke
//! heißen dann `teil.name`. Gleichgesetzte Größen in Klammern sind die Größen außen. Pfade
//! wie `s1.z1` stehen überall, wo ein Größenname steht. Den Baum der Teile und die
//! Herkunft jeder Größe gibt das [`Modell`] heraus. Mit `import "pfad": …` kommen Bausteine
//! aus anderen Dateien dazu ([`crate::bibliothek`], [`lies_modell_mit`]).
//!
//! Die Schlüsselwörter sind englisch ([`schluesselwoerter`]). Namen dürfen Umlaute und griechische
//! Buchstaben enthalten, siehe [`crate::ausdruck`]. Doppelgänger wie `µ` (Mikro) und `μ`
//! (My) sind derselbe Name ([`crate::ausdruck::DOPPELGAENGER`]). In Formeln gelten
//! geschützte Leerzeichen, das Minuszeichen `−` und die Malpunkte `·` und `⋅` wie ihr
//! ASCII-Gegenstück ([`crate::ausdruck::FORMELZEICHEN`]).
//!
//! Jeder Fehler nennt die [`Stelle`] des fehlerhaften Stücks (Zeile, Spalte und Länge in
//! Zeichen), bei Formeln die Stelle in der Formel. [`lies_modell`] gibt den ersten Fehler,
//! [`lies_modell_alles`] alle, je fehlerhaftem Element einen, und das Modell aus dem Rest.
//! Woher ein Element stammt, sagt [`Modell::stelle`].

use std::error::Error;
use std::fmt;

pub(crate) mod feld;

/// Die Schlüsselwörter, mit denen eine Zeile beginnen kann, in der Reihenfolge, in der
/// Meldungen und Vorschläge sie nennen. Die einzige Stelle dieser Liste: Die Meldung
/// [`LeseUrsache::UnbekannteZeile`] und [`crate::vorschlag`] nehmen sie von hier. Zeilen
/// unter `cases` und `steps` beginnen dazu mit `if`, `per`, `upto` oder `else`.
pub const ZEILENANFAENGE: [&str; 19] = [
    "quantity",
    "domain",
    "port",
    "flow",
    "variants",
    "block",
    "cases",
    "steps",
    "curve",
    "part",
    "point",
    "data",
    "uncertainty",
    "row",
    "import",
    "component",
    "connector",
    "question",
    "end",
];

/// Das Wort einer Variantentabelle (`variants Name: spalte, …` oder `variants Name`).
pub const VARIANTEN: &str = "variants";

/// Die Wörter der Zeilen unter `cases` und `steps`.
pub(crate) const FALLWOERTER: [&str; 4] = ["if", "per", "upto", "else"];

/// Die Schlüsselwörter des Textformats, wie ein Editor sie hervorhebt, aus denselben Listen,
/// aus denen der Kern liest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schluesselwoerter {
    /// Wörter, die nur als erstes Wort einer Zeile Schlüsselwort sind (Zeilenanfänge,
    /// Zeilen in `question` und unter `cases`/`steps`); sonst dürfen sie Namen
    /// sein.
    pub zeilenanfang: Vec<&'static str>,
    /// Wörter, die überall Schlüsselwort sind und kein Name sein dürfen.
    pub ueberall: Vec<&'static str>,
}

/// Die Wörter, die nur als erstes Wort einer Zeile Schlüsselwort sind (englisch).
fn zeilenanfangswoerter() -> impl Iterator<Item = &'static str> {
    ZEILENANFAENGE
        .into_iter()
        .chain(crate::frage::Fragewort::ALLE.map(crate::frage::Fragewort::wort))
        .chain([crate::symbol::ANSCHLUSS])
        .chain(crate::werkzeug::woerter())
        .chain(crate::werkzeug::zeilenwoerter())
        .chain(FALLWOERTER)
}

/// Die Wörter, die überall Schlüsselwort sind und kein Name sein dürfen (englisch).
fn ueberall_woerter() -> impl Iterator<Item = &'static str> {
    crate::quelltext::RESERVIERT
        .into_iter()
        .chain(["scaling", "min", "max"])
        .chain(FALLWOERTER)
}

/// Die Schlüsselwörter des Textformats, siehe [`Schluesselwoerter`].
#[must_use]
pub fn schluesselwoerter() -> Schluesselwoerter {
    fn einmal(woerter: impl IntoIterator<Item = &'static str>) -> Vec<&'static str> {
        let mut liste: Vec<&'static str> = Vec::new();
        for wort in woerter {
            if !liste.contains(&wort) {
                liste.push(wort);
            }
        }
        liste
    }
    Schluesselwoerter {
        zeilenanfang: einmal(zeilenanfangswoerter()),
        ueberall: einmal(ueberall_woerter()),
    }
}

use std::collections::{HashMap, HashSet};

use crate::ausdruck::{self, Ausdruck, FormelFehler, gefaltet, lies_zahl};
use crate::baustein::{self, BausteinFehler, RohBaustein, Rohart, Vorlagen};
use crate::bibliothek::{self, Fehlend, KeineQuelle, Ladung, NutzeFehler, Quelle};
use crate::bild::Hinweis;
use crate::fall::{
    Bedingung, Faelle, Fall, FallFehler, Fallvergleich, Stufe, Stufengrenze, Stufenspalten,
    Stufentabelle, Vergleichsart,
};
use crate::frage::{FragenFehler, RohFrage, lies_fragen};
use crate::id::{AuswahlId, BlockId, DatenreiheId, GroesseId};
use crate::kennlinie::{Kennlinie, KennlinieFehler};
use crate::modell::{
    Auswahl, Bereich, Freigabe, Groesse, Inhalt, Modell, ModellBauer, ModellFehler, StaerkePort,
    Streuart, Wertemenge, Zeilenwahl, Zelle,
};
use crate::symbol::{Fundstelle, SymbolFehler, lies_symbol};
use crate::textstelle::{
    Datei, Element, Fundort, Karten, Katalogstellen, Katalogzeilenstellen, Punkteintrag, Punktpaar,
    Spanne, Stelle, umfasst,
};
use crate::werkzeug::{RohWerkzeug, WerkzeugFehler};
use crate::wertangabe::{self, Wertfehler};
use crate::zeilenname::{self, Geschrieben, Zeilennamenfehler, teile, teile_einmal, woerter};

/// Seite einer Gleichung oder Ungleichung.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seite {
    /// Links vom Vergleichszeichen.
    Links,
    /// Rechts vom Vergleichszeichen.
    Rechts,
}

/// Ursache eines Lesefehlers.
#[derive(Debug, Clone, PartialEq)]
pub enum LeseUrsache {
    /// Die Zeile beginnt nicht mit einem bekannten Schlüsselwort.
    UnbekannteZeile {
        /// Das erste Wort der Zeile.
        wort: String,
    },
    /// Nach `quantity` fehlt der Name.
    NameFehlt,
    /// `quantity T(X, Time)`: ein Verlauf über mehreren Laufgrößen; die Schreibweise steht
    /// fest, der Kern rechnet ihn noch nicht.
    MehrereLaufgroessen {
        /// Der Verlauf, wie er dasteht (`T(X, Time)`).
        feld: String,
    },
    /// Eine Laufgröße (`domain`) braucht einen Bereich `von..bis`.
    LaufOhneBereich {
        /// Name der Laufgröße.
        name: String,
    },
    /// Die Einheit in eckigen Klammern fehlt oder ist nicht geschlossen.
    EinheitFehlt,
    /// Die Einheit ist leer; dimensionslose Größen haben `[1]`.
    EinheitLeer,
    /// Ein Bereich `von..bis` enthält keine Zahl.
    BereichUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
    /// Eine Beschreibung beginnt mit `"`, endet aber nicht damit.
    BeschreibungOffen,
    /// In einer `quantity`-Zeile steht ein Wert (`quantity s [Pa] 320e6`): Werte stehen in
    /// einem Block, einem Punkt oder der Frage, nicht bei der Größe.
    WertInGroesse {
        /// Der Wert, wie er dasteht.
        wert: String,
    },
    /// Eine `quantity`-Zeile erklärt eine Größe, die der Kopf einer Variantentabelle als
    /// Spalte nennt: Die Tabelle erklärt ihre Spalten selbst.
    GroesseImKopf {
        /// Name der Größe.
        name: String,
    },
    /// Ein Punkt nennt für eine Größe, die die gewählte Zeile frei lässt, einen Wert außerhalb
    /// dessen, was die Zelle ihr lässt.
    PunktAusserhalbDerZelle {
        /// Name der Größe.
        name: String,
        /// Die Zeile, die der Punkt wählt, als `Tabelle = Zeile`.
        zeile: String,
        /// Was die Zelle lässt, wie sie dasteht.
        zelle: String,
    },
    /// Ein Punkt nennt den Wert einer Größe, die Spalte einer Variantentabelle ist: Der Punkt
    /// wählt die Zeile der Tabelle, ihre Spalten gehören der Tabelle.
    SpaltengroesseImPunkt {
        /// Name der Größe, wie er im Punkt steht.
        name: String,
        /// Die Tabelle, deren Spalte sie ist.
        tabelle: String,
    },
    /// Der Name eines Skizzenplatzes im Kopf einer Tabelle ist schon der einer Größe oder
    /// Skizze.
    SkizzenplatzNameBelegt {
        /// Der Name des Platzes.
        platz: String,
    },
    /// Die Zelle eines Skizzenplatzes nennt keine Skizze.
    ZelleOhneSkizze {
        /// Was in der Zelle steht.
        zelle: String,
        /// Der Skizzenplatz.
        platz: String,
        /// Die Tabelle.
        tabelle: String,
    },
    /// Eine Formel über einen Skizzenplatz nennt eine Größe der Skizze (einen Punkt), die die
    /// Skizze einer Zeile der Tabelle nicht hat.
    SkizzenpunktFehlt {
        /// Die Skizze, in der sie fehlt.
        skizze: String,
        /// Die Größe, wie die Formel sie nennt, ohne den Namen der Skizze.
        groesse: String,
        /// Der Skizzenplatz.
        platz: String,
    },
    /// Eine Zelle einer Spalte ist keine Zahl, Formel, Zeile, kein Bereich und keine Reihe.
    ZelleUnlesbar {
        /// Was in der Zelle steht.
        zelle: String,
    },
    /// Die Grenzen einer freien Zelle sind vertauscht (`40..12`).
    ZelleGrenzenVertauscht {
        /// Die Zelle.
        zelle: String,
    },
    /// Die Abweichung einer streuenden Zelle (`210±5`) ist negativ.
    StreuungNegativ {
        /// Die Zelle.
        zelle: String,
    },
    /// Hinter einer Formel steht `±`: Nur eine Zahl kann streuen.
    StreuungInFormelzelle {
        /// Die Zelle.
        zelle: String,
    },
    /// Eine Zelle einer Spalte, deren Größe ein Verlauf ist, streut oder ist frei: Ein
    /// Verlauf ist ein Wert (konstant) oder eine Formel über der Laufgröße.
    ZelleBeiVerlauf {
        /// Die Zelle.
        zelle: String,
        /// Der Verlauf der Spalte.
        groesse: String,
    },
    /// Eine Spalte, in der eine andere Zelle eine Formel ist, hat eine streuende Zelle.
    StreuungInFormelspalte {
        /// Die Zelle.
        zelle: String,
        /// Die Spaltengröße.
        groesse: String,
    },
    /// Nach `=` in einer `quantity`-Zeile steht keine Formel.
    FormelFehlt,
    /// Am Ende der Zeile steht noch Text, der nicht passt.
    UnerwarteterText {
        /// Der übrige Text.
        text: String,
    },
    /// Nach dem Namen eines Blocks oder Punkts fehlt der Doppelpunkt.
    DoppelpunktFehlt,
    /// Der Inhalt eines Blocks ist weder Formel noch Schlüsselwort.
    UnbekannterInhalt {
        /// Der gelesene Text.
        text: String,
    },
    /// Eine Waage hat kein `|` zwischen den Seiten.
    WaageOhneTrenner,
    /// Ein Glied eines Stärke-Blocks ist nicht `name^zahl`.
    StaerkeUnlesbar {
        /// Das Glied.
        text: String,
    },
    /// Eine Größe ist nicht angelegt.
    UnbekannteGroesse {
        /// Der Name.
        name: String,
    },
    /// Ein Punkt nennt eine Größe, die nicht angelegt ist.
    UnbekannteGroesseImPunkt {
        /// Der Name.
        name: String,
    },
    /// Ein Wert eines Punkts ist nicht `name = zahl`.
    PunktwertUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
    /// Ein Wert einer Größe (Punkt, `known`, `range`, `optimize`, `designcase`) hat
    /// eine unlesbare oder unpassende Einheit ([`crate::wertangabe`]).
    Wert {
        /// Die Größe.
        groesse: String,
        /// Was nicht stimmt.
        fehler: Box<Wertfehler>,
    },
    /// Werte von Größen mit Dimension stehen ohne Einheit da ([`crate::wertangabe`]). Die
    /// Stelle reicht vom ersten bis zum letzten solchen Wert der Zeile.
    EinheitenFehlen {
        /// Die Größen ohne Einheit am Wert, mit ihrer Einheit.
        groessen: Vec<(String, String)>,
        /// Der Text der Stelle mit allen Einheiten ergänzt: der Korrekturvorschlag.
        ersatz: String,
    },
    /// `uncertainty` oder `row` nennt eine Datenreihe, die (noch) nicht mit `data` angelegt ist.
    UnbekannteDatenreihe {
        /// Der Name.
        name: String,
    },
    /// Ein Wert einer Datenreihe ist weder Zahl noch `zahl±zahl` (in `uncertainty`: Zahl oder `-`).
    DatenwertUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
    /// Eine Seite einer Formel ist fehlerhaft.
    Formel {
        /// Welche Seite.
        seite: Seite,
        /// Der Fehler der Formel.
        fehler: FormelFehler,
    },
    /// Ein Fallblock oder eine Stufentabelle ohne Fall.
    FallblockLeer {
        /// Name des Blocks.
        name: String,
    },
    /// `else` steht nicht als letzter Fall (die Zeile ist die von `else`).
    SonstNichtZuletzt,
    /// Die Grenzen einer Stufentabelle steigen nicht streng.
    StufenNichtSteigend {
        /// Die Grenze dieser Zeile.
        grenze: f64,
        /// Die Grenze davor.
        vorher: f64,
    },
    /// Eine Bedingung ist nicht ein oder mehrere Vergleiche `<`, `<=`, `>`, `>=`, mit `and`
    /// verbunden.
    BedingungUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
    /// Ein Fall hat keine Gleichung `a = b`.
    FallOhneGleichung {
        /// Der gelesene Text.
        text: String,
    },
    /// `block Name:` ohne Inhalt und ohne eingerückte Folgezeile ([`crate::gruppe`]).
    LeereGruppe {
        /// Der Kopf ohne das Wort `block`, wie er dasteht (`Name:`).
        kopf: String,
    },
    /// Eine Zeile unter `block Name:` hat einen Doppelpunkt, aber keinen Namen davor oder
    /// keinen Inhalt dahinter.
    GruppenzeileLeer {
        /// Die Zeile, wie sie dasteht.
        text: String,
    },
    /// Eine Zeile unter `block Name:` beginnt mit einem Schlüsselwort: Nur Gleichungen,
    /// Ungleichungen, `depends`, `balance` und `scaling` stehen in einem Block mit
    /// mehreren Zeilen.
    ZeileNichtImBlock {
        /// Das erste Wort der Zeile.
        wort: String,
    },
    /// Eine Zeile mit `if`, `else` oder `upto` steht nicht unter einem passenden
    /// `cases` oder `steps`.
    FallzeileOhneBlock {
        /// Das erste Wort der Zeile.
        wort: String,
    },
    /// Der Kopf einer Stufentabelle ist nicht `Name: größe over größe` mit oder ohne
    /// `per Auswahl`.
    StufenKopfUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
    /// Die Stützpunkte ergeben keine Kennlinie.
    Kennlinie(KennlinieFehler),
    /// Eine Zeile `<stelle>: <wert>` steht nicht unter einer Kennlinie.
    StuetzpunktOhneKennlinie {
        /// Der gelesene Text.
        text: String,
    },
    /// An einer Zeile, die kein Knoten im Bild ist (`point`, `import`, Zeilen in `question`
    /// …), hängt ein Anhang `@ …` oder `{ … }`.
    AnhangOhneKnoten {
        /// Das erste Wort der Zeile.
        wort: String,
        /// Ob der Anhang in einer Zeile steht und eine Korrektur ihn entfernen kann.
        entfernbar: bool,
    },
    /// Die Liste nach `from` ist keine Folge von Zahlen, mit Komma getrennt.
    ListeUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
    /// Eine Zeile eines Katalogs ist nicht `<zeile>: <wert>, ...`.
    KatalogzeileUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
    /// Ein Punkt, eine Bedingung `is` oder eine Spalte einer Stufentabelle nennt eine
    /// Ein Zeilenname ist nicht lesbar: Anführungszeichen offen, leer, oder ohne
    /// Anführungszeichen kein Bezeichner ([`crate::zeilenname`]).
    Zeilenname(Zeilennamenfehler),
    /// Eine Beschreibung in mehreren Sprachen ist falsch geschrieben
    /// ([`crate::mehrsprachig`]).
    Beschreibung(crate::mehrsprachig::Beschreibungsfehler),
    /// Zeile, die die Auswahl nicht hat.
    UnbekannteAuswahlzeile {
        /// Name der Auswahl.
        auswahl: String,
        /// Der Zeilenname.
        zeile: String,
    },
    /// `is` oder `per` nennt etwas, das keine Auswahl ist, etwa eine Größe mit Zahl.
    KeineAuswahl {
        /// Der gelesene Name.
        name: String,
    },
    /// Die Zeile `per:` einer Stufentabelle nennt nicht genau die Zeilen der Auswahl, jede
    /// einmal.
    SpaltenUngleichAuswahl {
        /// Name der Auswahl.
        auswahl: String,
        /// Die gelesenen Spalten.
        spalten: String,
    },
    /// Eine Stufentabelle `per Auswahl` ohne Zeile `per:` als erste Zeile.
    JeZeileFehlt {
        /// Name der Auswahl.
        auswahl: String,
    },
    /// Eine Zeile einer Stufentabelle mit Spalten hat nicht je Spalte einen Wert.
    StufenzeileUnvollstaendig {
        /// Zahl der Spalten.
        erwartet: usize,
        /// Zahl der gelesenen Werte.
        gelesen: usize,
    },
    /// Das Modell lehnt den Eintrag ab.
    Modell(ModellFehler),
    /// Fehler an Bausteinen und Teilen.
    Baustein(BausteinFehler),
    /// Fehler an `import` und genutzten Dateien.
    Nutze(NutzeFehler),
    /// Fehler am Abschnitt `symbol`.
    Symbol(SymbolFehler),
    /// Fehler in einem Werkzeugabschnitt ([`crate::werkzeug`]).
    Werkzeug(WerkzeugFehler),
    /// Fehler an einem Abschnitt `question`.
    Frage(FragenFehler),
    /// Ab [`HOECHSTENS_FEHLER`] Fehlern liest [`lies_modell_alles`] nicht weiter; dieser
    /// Eintrag steht dann zuletzt.
    WeitereAusgelassen,
}

/// Höchstens so viele Fehler meldet [`lies_modell_alles`], danach
/// [`LeseUrsache::WeitereAusgelassen`].
pub const HOECHSTENS_FEHLER: usize = 1000;

/// Ob ein Fehler für sich steht oder nur aus einem anderen folgt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fehlerart {
    /// Der Fehler steht für sich.
    Eigen,
    /// Der Fehler entsteht nur, weil ein anderes Element fehlerhaft war und ausgelassen
    /// wurde: ein Name, dessen Element (Größe, Block, Auswahl, Datenreihe, Teil oder
    /// Baustein) wegen eines eigenen Fehlers fehlt.
    Folge,
}

/// Ein Lesefehler mit Stelle, Ursache und Art.
#[derive(Debug, Clone, PartialEq)]
pub struct LeseFehler {
    /// Das fehlerhafte Stück im Text (der Name, die Zahl, das Zeichen). Bei Fehlern in
    /// einer Formel die Stelle in der Formel.
    pub stelle: Stelle,
    /// Ursache.
    pub ursache: LeseUrsache,
    /// Eigener Fehler oder Folge eines anderen.
    pub art: Fehlerart,
}

/// Alle Fehler einer Datei und das Modell aus dem Rest.
#[derive(Debug)]
pub struct Gelesen {
    /// Das Modell ohne die fehlerhaften Elemente; `None`, wenn das Lesen abgebrochen ist
    /// ([`HOECHSTENS_FEHLER`]) oder ein Teil nur halb eingesetzt werden konnte.
    pub modell: Option<Modell>,
    /// Die Fehler in der Reihenfolge des Texts, je fehlerhaftem Element höchstens einer;
    /// die der gelesenen Datei zuerst, dann die der genutzten Dateien.
    pub fehler: Vec<LeseFehler>,
    /// Hinweise in der Reihenfolge des Texts, die der gelesenen Datei zuerst: Sie hindern
    /// weder das Speichern noch das Rechnen ([`crate::bild::Hinweis`]).
    pub hinweise: Vec<Hinweis>,
    /// Die Pfade der gelesenen Dateien nach [`Datei::nummer`]: die gelesene Datei selbst
    /// (leer) und die genutzten (relativ zu ihrem Ordner).
    pub dateien: Vec<String>,
    /// Platz und Metadaten der gelesenen Datei ([`crate::metadaten`]).
    pub metadaten: crate::metadaten::Metadaten,
}

impl LeseUrsache {
    /// Der Name einer Größe, die der Text nennt, die aber nicht angelegt ist (auch in einer
    /// Formel); `None` für jede andere Ursache. Für Angebote wie „Größe anlegen“, ohne den
    /// Satz der Meldung zu lesen.
    #[must_use]
    pub fn fehlende_groesse(&self) -> Option<&str> {
        match self {
            Self::UnbekannteGroesse { name }
            | Self::Formel {
                fehler: FormelFehler::UnbekannteGroesse { name, .. },
                ..
            } => Some(name),
            Self::Formel { .. }
            | Self::Modell(_)
            | Self::Baustein(_)
            | Self::Nutze(_)
            | Self::Symbol(_)
            | Self::Werkzeug(_)
            | Self::Frage(_)
            | Self::Kennlinie(_)
            | Self::Zeilenname(_)
            | Self::Beschreibung(_)
            | Self::UnbekannteZeile { .. }
            | Self::StuetzpunktOhneKennlinie { .. }
            | Self::NameFehlt
            | Self::LaufOhneBereich { .. }
            | Self::MehrereLaufgroessen { .. }
            | Self::EinheitFehlt
            | Self::EinheitLeer
            | Self::BereichUnlesbar { .. }
            | Self::BeschreibungOffen
            | Self::WertInGroesse { .. }
            | Self::GroesseImKopf { .. }
            | Self::SpaltengroesseImPunkt { .. }
            | Self::PunktAusserhalbDerZelle { .. }
            | Self::SkizzenplatzNameBelegt { .. }
            | Self::ZelleOhneSkizze { .. }
            | Self::SkizzenpunktFehlt { .. }
            | Self::ZelleUnlesbar { .. }
            | Self::ZelleGrenzenVertauscht { .. }
            | Self::StreuungNegativ { .. }
            | Self::StreuungInFormelzelle { .. }
            | Self::ZelleBeiVerlauf { .. }
            | Self::StreuungInFormelspalte { .. }
            | Self::FormelFehlt
            | Self::UnerwarteterText { .. }
            | Self::DoppelpunktFehlt
            | Self::UnbekannterInhalt { .. }
            | Self::WaageOhneTrenner
            | Self::StaerkeUnlesbar { .. }
            | Self::UnbekannteGroesseImPunkt { .. }
            | Self::PunktwertUnlesbar { .. }
            | Self::Wert { .. }
            | Self::EinheitenFehlen { .. }
            | Self::UnbekannteDatenreihe { .. }
            | Self::DatenwertUnlesbar { .. }
            | Self::FallblockLeer { .. }
            | Self::SonstNichtZuletzt
            | Self::StufenNichtSteigend { .. }
            | Self::BedingungUnlesbar { .. }
            | Self::FallOhneGleichung { .. }
            | Self::FallzeileOhneBlock { .. }
            | Self::LeereGruppe { .. }
            | Self::GruppenzeileLeer { .. }
            | Self::ZeileNichtImBlock { .. }
            | Self::StufenKopfUnlesbar { .. }
            | Self::ListeUnlesbar { .. }
            | Self::AnhangOhneKnoten { .. }
            | Self::KatalogzeileUnlesbar { .. }
            | Self::UnbekannteAuswahlzeile { .. }
            | Self::KeineAuswahl { .. }
            | Self::SpaltenUngleichAuswahl { .. }
            | Self::JeZeileFehlt { .. }
            | Self::StufenzeileUnvollstaendig { .. }
            | Self::WeitereAusgelassen => None,
        }
    }
}

impl fmt::Display for LeseUrsache {
    #[expect(clippy::too_many_lines, reason = "eine Meldung je Variante")]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnbekannteZeile { wort } => {
                let (letzter, davor) = ZEILENANFAENGE.split_last().unwrap_or((&"", &[]));
                schreibe!(
                    f,
                    "\"{wort}\": Zeile muss mit {} oder {letzter} beginnen",
                    "\"{wort}\": a line must start with {} or {letzter}",
                    davor.join(", ")
                )
            }
            Self::FallblockLeer { name } => schreibe!(
                f,
                "\"{name}\" hat keinen Fall, darunter fehlen Zeilen mit `if`, `upto` oder `else`",
                "\"{name}\" has no case, lines with `if`, `upto` or `else` are missing below it"
            ),
            Self::SonstNichtZuletzt => schreibe!(
                f,
                "`else` muss der letzte Fall sein",
                "`else` must be the last case"
            ),
            Self::StufenNichtSteigend { grenze, vorher } => schreibe!(
                f,
                "Grenze {grenze} ist nicht größer als die Grenze {vorher} davor, die Grenzen müssen steigen",
                "limit {grenze} is not greater than the limit {vorher} before it, the limits must increase"
            ),
            Self::BedingungUnlesbar { text } => schreibe!(
                f,
                "\"{text}\" ist keine Bedingung: ein oder mehrere Vergleiche mit <, <=, > oder >=, verbunden mit `and`",
                "\"{text}\" is not a condition: one or more comparisons with <, <=, > or >=, joined with `and`"
            ),
            Self::FallOhneGleichung { text } => {
                schreibe!(
                    f,
                    "\"{text}\" ist keine Gleichung a = b",
                    "\"{text}\" is not an equation a = b"
                )
            }
            Self::LeereGruppe { kopf } => schreibe!(
                f,
                "\"block {kopf}\" hat keinen Inhalt und keine eingerückte Zeile darunter; `depends` dahinter schreiben oder Zeilen darunter",
                "\"block {kopf}\" has no content and no indented line below it; write `depends` after it or add lines below"
            ),
            Self::GruppenzeileLeer { text } => schreibe!(
                f,
                "\"{text}\": Zeile in einem Block braucht vor dem Doppelpunkt einen Namen und dahinter einen Inhalt",
                "\"{text}\": a line in a block needs a name before the colon and content after it"
            ),
            Self::ZeileNichtImBlock { wort } => schreibe!(
                f,
                "\"{wort}\" steht nicht in einem Block: Unter `block Name:` stehen nur Gleichungen, Ungleichungen, `depends`, `balance` und `scaling`",
                "\"{wort}\" is not allowed in a block: below `block Name:` only equations, inequalities, `depends`, `balance` and `scaling` may stand"
            ),
            Self::FallzeileOhneBlock { wort } => schreibe!(
                f,
                "\"{wort}\" steht nicht unter `cases` (if, else) oder `steps` (per, upto, else)",
                "\"{wort}\" is not below `cases` (if, else) or `steps` (per, upto, else)"
            ),
            Self::StufenKopfUnlesbar { text } => schreibe!(
                f,
                "\"{text}\" ist nicht von der Form `Name: Größe over Größe (per Auswahl)`",
                "\"{text}\" is not of the form `Name: quantity over quantity (per choice)`"
            ),
            Self::Kennlinie(fehler) => write!(f, "{fehler}"),
            Self::StuetzpunktOhneKennlinie { text } => schreibe!(
                f,
                "\"{text}\" steht nicht unter einer Kennlinie (`curve Name: Größe over Größe`)",
                "\"{text}\" is not below a curve (`curve Name: quantity over quantity`)"
            ),
            Self::NameFehlt => {
                schreibe!(f, "Name der Größe fehlt", "name of the quantity is missing")
            }
            Self::MehrereLaufgroessen { feld } => schreibe!(
                f,
                "{feld}: Verläufe über mehreren Laufgrößen gehen noch nicht; heute verläuft eine \
                 Größe über einer Laufgröße",
                "{feld}: fields over several domains are not supported yet; today a quantity \
                 runs over one domain"
            ),
            Self::LaufOhneBereich { name } => schreibe!(
                f,
                "Laufgröße \"{name}\" braucht im Baustein eine Spanne, z. B. domain {name} [m] 0..L; ohne Spanne ist sie eine geteilte Laufgröße wie Time und steht auf oberster Ebene einer Datei",
                "domain \"{name}\" needs a span inside a component, e.g. domain {name} [m] 0..L; without a span it is a shared domain like Time and stands at the top level of a file"
            ),
            Self::EinheitFehlt => schreibe!(
                f,
                "Einheit in eckigen Klammern fehlt, z. B. [m] oder [1]",
                "unit in square brackets is missing, e.g. [m] or [1]"
            ),
            Self::EinheitLeer => schreibe!(
                f,
                "Einheit ist leer, für dimensionslose Größen [1] schreiben",
                "unit is empty, write [1] for dimensionless quantities"
            ),
            Self::BereichUnlesbar { text } => {
                schreibe!(
                    f,
                    "Bereich \"{text}\" ist nicht von der Form von..bis",
                    "range \"{text}\" is not of the form from..to"
                )
            }
            Self::BeschreibungOffen => schreibe!(
                f,
                "Beschreibung endet nicht mit `\"`, z. B. \"Kraft am Rad\"",
                "description does not end with `\"`, e.g. \"force at the wheel\""
            ),
            Self::WertInGroesse { wert } => schreibe!(
                f,
                "ein Wert ({wert}) steht nicht so in der `quantity`-Zeile: fest mit `= {wert}` \
                 (mit Einheit, z. B. `quantity s [Pa] = 320e6[Pa]`), als Arbeitspunkt in einer \
                 `point`-Zeile oder in der Frage unter `known`",
                "a value ({wert}) does not belong in the `quantity` line like this: fixed with \
                 `= {wert}` (with unit, e.g. `quantity s [Pa] = 320e6[Pa]`), as working point in \
                 a `point` line or in the question under `known`"
            ),
            Self::GroesseImKopf { name } => schreibe!(
                f,
                "die Größe \"{name}\" steht im Kopf einer Variantentabelle; dort wird sie \
                 erklärt (Einheit, Beschreibung, Bereich), eine eigene `quantity`-Zeile entfällt",
                "the quantity \"{name}\" is a column of a variant table; the table head \
                 declares it (unit, description, range), a `quantity` line of its own is not allowed"
            ),
            Self::PunktAusserhalbDerZelle { name, zeile, zelle } => schreibe!(
                f,
                "der Wert von \"{name}\" liegt außerhalb dessen, was die Zeile ({zeile}) der \
                 Größe lässt: {zelle}",
                "the value of \"{name}\" is outside of what the row ({zeile}) leaves to the \
                 quantity: {zelle}"
            ),
            Self::SpaltengroesseImPunkt { name, tabelle } => schreibe!(
                f,
                "\"{name}\" ist eine Spalte der Variantentabelle \"{tabelle}\": der Punkt wählt \
                 die Zeile (`{tabelle} = Zeile`), den Wert nennt er nicht",
                "\"{name}\" is a column of the variant table \"{tabelle}\": the point picks \
                 the row (`{tabelle} = row`) and does not name the value"
            ),
            Self::SkizzenplatzNameBelegt { platz } => schreibe!(
                f,
                "der Skizzenplatz \"{platz}\" heißt wie eine Größe oder Skizze; der Platz braucht \
                 einen eigenen Namen",
                "the sketch slot \"{platz}\" has the name of a quantity or sketch; the slot needs \
                 a name of its own"
            ),
            Self::ZelleOhneSkizze {
                zelle,
                platz,
                tabelle,
            } => schreibe!(
                f,
                "\"{zelle}\" ist keine Skizze: die Zelle des Skizzenplatzes \"{platz}\" in \
                 \"{tabelle}\" nennt eine Skizze dieser Datei",
                "\"{zelle}\" is not a sketch: the cell of the sketch slot \"{platz}\" in \
                 \"{tabelle}\" names a sketch of this file"
            ),
            Self::SkizzenpunktFehlt {
                skizze,
                groesse,
                platz,
            } => schreibe!(
                f,
                "die Skizze \"{skizze}\" hat kein \"{groesse}\", das die Formel über den \
                 Skizzenplatz \"{platz}\" braucht; jede Skizze der Spalte braucht es unter \
                 demselben Namen",
                "the sketch \"{skizze}\" has no \"{groesse}\" that the formula over the \
                 sketch slot \"{platz}\" needs; every sketch of the column needs it under the \
                 same name"
            ),
            Self::ZelleUnlesbar { zelle } => schreibe!(
                f,
                "\"{zelle}\" ist keine Zelle: erlaubt sind ein Wert (`210`, `235[MPa]`, `2*105`), \
                 ein streuender Wert (`210±5`, `210±2%`), eine Formel (`pi*D^2/4`), der Name \
                 einer Zeile, ein Bereich (`12..40`, `12..`, `..40`), eine Reihe (`from (1, 1.5, \
                 2)`) oder `-`",
                "\"{zelle}\" is not a cell: allowed are a value (`210`, `235[MPa]`, `2*105`), a \
                 scattering value (`210±5`, `210±2%`), a formula (`pi*D^2/4`), the name of a row, \
                 a range (`12..40`, `12..`, `..40`), a list (`from (1, 1.5, 2)`) or `-`"
            ),
            Self::ZelleGrenzenVertauscht { zelle } => schreibe!(
                f,
                "die Grenzen in \"{zelle}\" sind vertauscht: erst die kleinere, dann die größere",
                "the bounds in \"{zelle}\" are swapped: the smaller one comes first"
            ),
            Self::StreuungNegativ { zelle } => schreibe!(
                f,
                "die Abweichung in \"{zelle}\" ist negativ; hinter `±` steht eine Abweichung \
                 ohne Vorzeichen, die nach oben und unten gilt",
                "the deviation in \"{zelle}\" is negative; `±` takes a deviation without a sign \
                 that applies upwards and downwards"
            ),
            Self::StreuungInFormelzelle { zelle } => schreibe!(
                f,
                "\"{zelle}\" streut nicht: Nur eine Zahl kann mit `±` streuen, keine Formel",
                "\"{zelle}\" cannot scatter: only a number can take `±`, not a formula"
            ),
            Self::ZelleBeiVerlauf { zelle, groesse } => schreibe!(
                f,
                "\"{zelle}\": Der Verlauf \"{groesse}\" hat in der Tabelle einen Wert oder \
                 eine Formel über der Laufgröße; `±`, `-`, Bereiche und `from` gehen nicht",
                "\"{zelle}\": the field \"{groesse}\" takes a value or a formula over its \
                 domain in the table; `±`, `-`, ranges and `from` are not allowed"
            ),
            Self::StreuungInFormelspalte { zelle, groesse } => schreibe!(
                f,
                "\"{zelle}\" streut, aber die Spalte \"{groesse}\" hat auch Formeln; nur eine \
                 Spalte aus Zahlen kann streuen",
                "\"{zelle}\" scatters, but the column \"{groesse}\" also has formulas; only a \
                 column of numbers can scatter"
            ),
            Self::FormelFehlt => schreibe!(
                f,
                "nach `=` fehlt die Formel der Größe, z. B. quantity A [m^2] = pi*d^2/4",
                "the formula of the quantity is missing after `=`, e.g. quantity A [m^2] = pi*d^2/4"
            ),
            Self::UnerwarteterText { text } => schreibe!(
                f,
                "unerwarteter Text \"{text}\"; entfernen oder als Kommentar hinter # schreiben",
                "unexpected text \"{text}\"; remove it or write it as a comment after #"
            ),
            Self::DoppelpunktFehlt => schreibe!(
                f,
                "Doppelpunkt nach dem Namen fehlt; Name und Inhalt trennt ein Doppelpunkt, z. B. Name: …",
                "colon after the name is missing; a colon separates name and content, e.g. Name: …"
            ),
            Self::UnbekannterInhalt { text } => schreibe!(
                f,
                "\"{text}\" ist weder Gleichung, Ungleichung noch `depends`, `balance` oder `scaling`",
                "\"{text}\" is neither equation, inequality nor `depends`, `balance` or `scaling`"
            ),
            Self::WaageOhneTrenner => schreibe!(
                f,
                "Waage braucht | zwischen den Seiten, z. B. block W: balance I | h, b",
                "balance needs | between the sides, e.g. block W: balance I | h, b"
            ),
            Self::StaerkeUnlesbar { text } => {
                schreibe!(
                    f,
                    "\"{text}\" ist nicht von der Form name^exponent, z. B. block S: scaling q*A^-1",
                    "\"{text}\" is not of the form name^exponent, e.g. block S: scaling q*A^-1"
                )
            }
            Self::UnbekannteGroesse { name } => schreibe!(
                f,
                "Größe \"{name}\" ist nicht angelegt; {}",
                "quantity \"{name}\" is not defined; {}",
                crate::ausdruck::anlegen_hinweis(name)
            ),
            Self::UnbekannteGroesseImPunkt { name } => {
                schreibe!(
                    f,
                    "Punkt nennt Größe \"{name}\", die nicht angelegt ist; {}",
                    "point names quantity \"{name}\", which is not defined; {}",
                    crate::ausdruck::anlegen_hinweis(name)
                )
            }
            Self::PunktwertUnlesbar { text } => {
                schreibe!(
                    f,
                    "\"{text}\" ist nicht von der Form name = zahl, z. B. a = 2[m]",
                    "\"{text}\" is not of the form name = number, e.g. a = 2[m]"
                )
            }
            Self::Wert { groesse, fehler } => schreibe!(
                f,
                "Wert von \"{groesse}\": {fehler}",
                "value of \"{groesse}\": {fehler}"
            ),
            Self::EinheitenFehlen { groessen, .. } => {
                let liste: Vec<String> = groessen
                    .iter()
                    .map(|(name, einheit)| format!("{name} [{einheit}]"))
                    .collect();
                let beispiel = groessen
                    .first()
                    .map(|(name, einheit)| {
                        formatiere!(
                            ", z. B. {name} = 2[{einheit}]",
                            ", e.g. {name} = 2[{einheit}]"
                        )
                    })
                    .unwrap_or_default();
                schreibe!(
                    f,
                    "Wert ohne Einheit: {}; ein Wert einer Größe mit Einheit trägt sie in \
                     eckigen Klammern{beispiel}",
                    "value without unit: {}; a value of a quantity with a unit carries it in \
                     square brackets{beispiel}",
                    liste.join(", ")
                )
            }
            Self::UnbekannteDatenreihe { name } => schreibe!(
                f,
                "Datenreihe \"{name}\" ist nicht angelegt, zuerst `data {name}: ...` schreiben",
                "data series \"{name}\" is not defined, write `data {name}: ...` first"
            ),
            Self::DatenwertUnlesbar { text } => {
                schreibe!(
                    f,
                    "\"{text}\" ist weder Zahl noch zahl±unschärfe",
                    "\"{text}\" is neither a number nor number±uncertainty"
                )
            }
            Self::Formel { seite, fehler } => {
                let seite = match seite {
                    Seite::Links => t!("linke", "left"),
                    Seite::Rechts => t!("rechte", "right"),
                };
                schreibe!(f, "{seite} Seite, {fehler}", "{seite} side, {fehler}")
            }
            Self::AnhangOhneKnoten { wort, .. } => schreibe!(
                f,
                "An einer Zeile `{wort}` hängt kein Platz und kein Block: Sie ist kein Knoten im Bild",
                "no place or block can hang on a `{wort}` line: it is not a node in the picture"
            ),
            Self::ListeUnlesbar { text } => schreibe!(
                f,
                "\"{text}\" ist keine Liste von Zahlen, mit Komma getrennt",
                "\"{text}\" is not a list of numbers separated by commas"
            ),
            Self::KatalogzeileUnlesbar { text } => schreibe!(
                f,
                "\"{text}\" ist keine Tabellenzeile der Form Name: wert, wert, ...",
                "\"{text}\" is not a table row of the form Name: value, value, ..."
            ),
            Self::Zeilenname(fehler) => write!(f, "{fehler}"),
            Self::Beschreibung(fehler) => write!(f, "{fehler}"),
            Self::UnbekannteAuswahlzeile { auswahl, zeile } => {
                schreibe!(
                    f,
                    "Variantentabelle \"{auswahl}\" hat keine Zeile \"{zeile}\"",
                    "variant table \"{auswahl}\" has no row \"{zeile}\""
                )
            }
            Self::KeineAuswahl { name } => schreibe!(
                f,
                "\"{name}\" ist keine Variantentabelle; `is` und `per` gehen nur mit einer",
                "\"{name}\" is not a variant table; `is` and `per` only work with one"
            ),
            Self::SpaltenUngleichAuswahl { auswahl, spalten } => schreibe!(
                f,
                "die Spalten \"{spalten}\" sind nicht genau die Zeilen der Tabelle \"{auswahl}\", \
                 jede einmal",
                "the columns \"{spalten}\" are not exactly the rows of the table \"{auswahl}\", \
                 each once"
            ),
            Self::JeZeileFehlt { auswahl } => schreibe!(
                f,
                "die Stufentabelle je \"{auswahl}\" braucht als erste Zeile per: mit den \
                 Spalten",
                "the step table per \"{auswahl}\" needs per: with the columns as its first \
                 line"
            ),
            Self::StufenzeileUnvollstaendig { erwartet, gelesen } => schreibe!(
                f,
                "die Zeile hat {gelesen} Werte, die Tabelle {erwartet} Spalten",
                "the line has {gelesen} values, the table {erwartet} columns"
            ),
            Self::Modell(fehler) => write!(f, "{fehler}"),
            Self::Baustein(fehler) => write!(f, "{fehler}"),
            Self::Nutze(fehler) => write!(f, "{fehler}"),
            Self::Symbol(fehler) => write!(f, "{fehler}"),
            Self::Werkzeug(fehler) => write!(f, "{fehler}"),
            Self::Frage(fehler) => write!(f, "{fehler}"),
            Self::WeitereAusgelassen => {
                schreibe!(f, "weitere Fehler ausgelassen", "further errors omitted")
            }
        }
    }
}

impl fmt::Display for LeseFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.stelle, self.ursache)?;
        match self.art {
            Fehlerart::Eigen => Ok(()),
            Fehlerart::Folge => schreibe!(f, " (Folgefehler)", " (follow-up error)"),
        }
    }
}

impl Error for LeseFehler {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match &self.ursache {
            LeseUrsache::Formel { fehler, .. } => Some(fehler),
            LeseUrsache::Modell(fehler) => Some(fehler),
            LeseUrsache::Baustein(fehler) => Some(fehler),
            LeseUrsache::Nutze(fehler) => Some(fehler),
            LeseUrsache::Symbol(fehler) => Some(fehler),
            LeseUrsache::Werkzeug(fehler) => Some(fehler),
            LeseUrsache::Frage(fehler) => Some(fehler),
            LeseUrsache::Kennlinie(fehler) => Some(fehler),
            LeseUrsache::Zeilenname(fehler) => Some(fehler),
            LeseUrsache::Beschreibung(fehler) => Some(fehler),
            LeseUrsache::UnbekannteZeile { .. }
            | LeseUrsache::StuetzpunktOhneKennlinie { .. }
            | LeseUrsache::NameFehlt
            | LeseUrsache::LaufOhneBereich { .. }
            | LeseUrsache::MehrereLaufgroessen { .. }
            | LeseUrsache::EinheitFehlt
            | LeseUrsache::EinheitLeer
            | LeseUrsache::BereichUnlesbar { .. }
            | LeseUrsache::BeschreibungOffen
            | LeseUrsache::WertInGroesse { .. }
            | LeseUrsache::GroesseImKopf { .. }
            | LeseUrsache::SpaltengroesseImPunkt { .. }
            | LeseUrsache::PunktAusserhalbDerZelle { .. }
            | LeseUrsache::SkizzenplatzNameBelegt { .. }
            | LeseUrsache::ZelleOhneSkizze { .. }
            | LeseUrsache::SkizzenpunktFehlt { .. }
            | LeseUrsache::ZelleUnlesbar { .. }
            | LeseUrsache::ZelleGrenzenVertauscht { .. }
            | LeseUrsache::StreuungNegativ { .. }
            | LeseUrsache::StreuungInFormelzelle { .. }
            | LeseUrsache::ZelleBeiVerlauf { .. }
            | LeseUrsache::StreuungInFormelspalte { .. }
            | LeseUrsache::FormelFehlt
            | LeseUrsache::UnerwarteterText { .. }
            | LeseUrsache::DoppelpunktFehlt
            | LeseUrsache::UnbekannterInhalt { .. }
            | LeseUrsache::WaageOhneTrenner
            | LeseUrsache::StaerkeUnlesbar { .. }
            | LeseUrsache::UnbekannteGroesse { .. }
            | LeseUrsache::UnbekannteGroesseImPunkt { .. }
            | LeseUrsache::PunktwertUnlesbar { .. }
            | LeseUrsache::Wert { .. }
            | LeseUrsache::EinheitenFehlen { .. }
            | LeseUrsache::UnbekannteDatenreihe { .. }
            | LeseUrsache::DatenwertUnlesbar { .. }
            | LeseUrsache::FallblockLeer { .. }
            | LeseUrsache::SonstNichtZuletzt
            | LeseUrsache::StufenNichtSteigend { .. }
            | LeseUrsache::BedingungUnlesbar { .. }
            | LeseUrsache::FallOhneGleichung { .. }
            | LeseUrsache::FallzeileOhneBlock { .. }
            | LeseUrsache::LeereGruppe { .. }
            | LeseUrsache::GruppenzeileLeer { .. }
            | LeseUrsache::ZeileNichtImBlock { .. }
            | LeseUrsache::StufenKopfUnlesbar { .. }
            | LeseUrsache::ListeUnlesbar { .. }
            | LeseUrsache::AnhangOhneKnoten { .. }
            | LeseUrsache::KatalogzeileUnlesbar { .. }
            | LeseUrsache::UnbekannteAuswahlzeile { .. }
            | LeseUrsache::KeineAuswahl { .. }
            | LeseUrsache::SpaltenUngleichAuswahl { .. }
            | LeseUrsache::JeZeileFehlt { .. }
            | LeseUrsache::StufenzeileUnvollstaendig { .. }
            | LeseUrsache::WeitereAusgelassen => None,
        }
    }
}

impl From<BausteinFehler> for LeseUrsache {
    fn from(fehler: BausteinFehler) -> Self {
        Self::Baustein(fehler)
    }
}

impl From<ModellFehler> for LeseUrsache {
    fn from(fehler: ModellFehler) -> Self {
        Self::Modell(fehler)
    }
}

/// Eine Zeile ohne Kommentar. Alle Texte sind Stücke des gelesenen Texts.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Zeile<'a> {
    /// Datei der Zeile.
    pub(crate) datei: Datei,
    /// Nummer, ab 1.
    pub(crate) nummer: usize,
    /// Erstes Wort.
    pub(crate) wort: &'a str,
    /// Rest nach dem ersten Wort, ohne Leerraum am Rand.
    pub(crate) rest: &'a str,
    /// Die ganze Zeile ohne Kommentar und ohne Leerraum am Rand.
    pub(crate) ganz: &'a str,
    /// Zeichen Leerraum vor der Zeile.
    pub(crate) einzug: usize,
    /// Die eingerückten Folgezeilen eines Blocks mit mehreren Zeilen (`block Name:` ohne
    /// Inhalt), vom Anfang der ersten bis zum Ende der letzten, mit den Kommentaren und
    /// Leerzeilen dazwischen; leer sonst. Die Folgezeilen stehen nicht in der Liste der
    /// Zeilen, nur hier ([`Zeile::folgezeilen`]).
    folge: &'a str,
    /// Nummer der ersten Zeile von `folge`.
    folge_ab: usize,
}

impl<'a> Zeile<'a> {
    /// Die Folgezeilen eines Blocks mit mehreren Zeilen, ohne Kommentare und Leerzeilen.
    pub(crate) fn folgezeilen(&self) -> Vec<Zeile<'a>> {
        zerlege_flach(self.folge, self.datei, self.folge_ab)
    }

    /// Ob dies der Kopf eines Blocks mit mehreren Zeilen ist: `block Name:` ohne Inhalt, mit
    /// mindestens einer Folgezeile.
    pub(crate) fn ist_gruppenkopf(&self) -> bool {
        !self.folge.is_empty()
    }

    /// Letzte Zeile des Kopfs mit seinen Folgezeilen.
    pub(crate) fn letzte_nummer(&self) -> usize {
        if self.folge.is_empty() {
            self.nummer
        } else {
            self.folge_ab + self.folge.matches('\n').count()
        }
    }
}

/// Die Zeilen eines Texts ohne Kommentare und Leerzeilen. Die eingerückten Zeilen unter
/// `block Name:` ohne Inhalt gehören zu diesem Kopf und stehen nicht einzeln darin.
pub(crate) fn zerlege(text: &str, datei: Datei) -> Vec<Zeile<'_>> {
    let flach = zerlege_flach(text, datei, 1);
    let mut zeilen: Vec<Zeile<'_>> = Vec::with_capacity(flach.len());
    let mut es = flach.into_iter().peekable();
    while let Some(mut kopf) = es.next() {
        if kopf.wort == VARIANTEN {
            // Der Kopf einer Tabelle darf nach einem Komma umbrechen: Die Zeilen, die er sich
            // nimmt, gehen in eine ein, deren Rest ein zusammenhängendes Stück des Texts ist
            // (mit den Zeilenenden und Kommentaren dazwischen; [`kopfeintraege`] überliest sie).
            let versatz =
                |stueck: &str| stueck.as_ptr().addr().saturating_sub(text.as_ptr().addr());
            let mut bis = versatz(kopf.ganz) + kopf.ganz.len();
            while text.get(..bis).is_some_and(|t| t.ends_with(','))
                && let Some(weiter) = es.next()
            {
                bis = versatz(weiter.ganz) + weiter.ganz.len();
                let von = versatz(kopf.ganz);
                kopf.ganz = text.get(von..bis).unwrap_or(kopf.ganz);
                let rest_von = versatz(kopf.rest).min(bis);
                kopf.rest = text.get(rest_von..bis).unwrap_or(kopf.rest);
            }
        }
        if kopf.wort == "block"
            && name_und_rest(kopf.rest).is_ok_and(|(n, r)| !n.is_empty() && r.is_empty())
        {
            let mut erste: Option<&str> = None;
            let mut letzte: &str = "";
            let mut ab = 0;
            while let Some(z) = es.next_if(|z| z.einzug > kopf.einzug) {
                if erste.is_none() {
                    erste = Some(z.ganz);
                    ab = z.nummer;
                }
                letzte = z.ganz;
            }
            if let Some(erste) = erste {
                let von = erste.as_ptr().addr().saturating_sub(text.as_ptr().addr());
                let bis =
                    (letzte.as_ptr().addr() + letzte.len()).saturating_sub(text.as_ptr().addr());
                kopf.folge = text.get(von..bis).unwrap_or_default();
                kopf.folge_ab = ab;
            }
        }
        zeilen.push(kopf);
    }
    zeilen
}

/// Die Zeilen eines Texts ohne Kommentare, Leerzeilen und Anhang `@ x, y {…}`, jede für sich;
/// die erste Zeile des Texts hat die Nummer `erste`.
fn zerlege_flach(text: &str, datei: Datei, erste: usize) -> Vec<Zeile<'_>> {
    // Ohne den Anhang: Alle Leser sehen nur den Rest der Kopfzeile.
    crate::metadaten::teile(text)
        .into_iter()
        .filter(|teil| !teil.kopf.is_empty())
        .map(|teil| {
            let (wort, rest) = erstes_wort(teil.kopf);
            let anfang = teil
                .kopf
                .as_ptr()
                .addr()
                .saturating_sub(text.as_ptr().addr());
            let zeilenanfang = text
                .get(..anfang)
                .and_then(|davor| davor.rfind('\n'))
                .map_or(0, |i| i + 1);
            let einzug = text
                .get(zeilenanfang..anfang)
                .map_or(0, |vor| vor.chars().count());
            Zeile {
                datei,
                nummer: teil.nummer + erste - 1,
                wort,
                rest,
                ganz: teil.kopf,
                einzug,
                folge: "",
                folge_ab: 0,
            }
        })
        .collect()
}

/// Die Einträge im Kopf einer Tabelle (`E [GPa] "Elastizitätsmodul", Re [MPa]`): getrennt
/// an Kommas außerhalb von Anführungszeichen, runden und eckigen Klammern. Ein Kopf, der
/// nach einem Komma umbricht, hat Zeilenenden und Kommentare zwischen den Einträgen; sie
/// gehören zu keinem. Leere Einträge fehlen.
pub(crate) fn kopfeintraege<'t>(text: &'t str) -> Vec<&'t str> {
    let mut aus = Vec::new();
    let mut tiefe = 0_usize;
    let mut in_text = false;
    let mut anfang = 0;
    let mut kommentar_bis = 0;
    let schliesse = |von: usize, bis: usize, aus: &mut Vec<&'t str>| {
        let mut eintrag = text.get(von..bis).unwrap_or_default();
        // Kommentarzeilen am Anfang eines Eintrags (hinter dem Komma der Zeile davor).
        while let Some(nach) = eintrag.trim_start().strip_prefix('#') {
            eintrag = nach.split_once('\n').map_or("", |(_, r)| r);
        }
        let eintrag = eintrag.trim();
        if !eintrag.is_empty() {
            aus.push(eintrag);
        }
    };
    for (i, z) in text.char_indices() {
        if i < kommentar_bis {
            continue;
        }
        match z {
            '"' => in_text = !in_text,
            '#' if !in_text => {
                // Ein Kommentar hinter einem Komma: bis zum Zeilenende, ohne ihn zu zählen.
                kommentar_bis = text
                    .get(i..)
                    .and_then(|r| r.find('\n'))
                    .map_or(text.len(), |n| i + n);
            }
            '(' | '[' if !in_text => tiefe += 1,
            ')' | ']' if !in_text => tiefe = tiefe.saturating_sub(1),
            ',' if !in_text && tiefe == 0 => {
                schliesse(anfang, i, &mut aus);
                anfang = i + 1;
            }
            _ => {}
        }
    }
    schliesse(anfang, text.len(), &mut aus);
    aus
}

/// Ein Fehler mit dem Stück des Texts, das er trifft, noch ohne Zeile und Spalte. Bei
/// [`LeseUrsache::Formel`] ist das Stück die ganze Formel, die Stelle darin nennt der
/// Formelfehler.
#[derive(Debug)]
pub(crate) struct Roh<'a> {
    pub(crate) stueck: &'a str,
    pub(crate) ursache: LeseUrsache,
}

/// Hängt an einen Fehler das Stück, das er trifft.
pub(crate) trait An<'a, T> {
    fn an(self, stueck: &'a str) -> Result<T, Roh<'a>>;
}

impl<'a, T, E: Into<LeseUrsache>> An<'a, T> for Result<T, E> {
    fn an(self, stueck: &'a str) -> Result<T, Roh<'a>> {
        self.map_err(|f| Roh {
            stueck,
            ursache: f.into(),
        })
    }
}

/// Ein Fehler an `stueck`.
pub(crate) fn roh(stueck: &str, ursache: impl Into<LeseUrsache>) -> Roh<'_> {
    Roh {
        stueck,
        ursache: ursache.into(),
    }
}

/// Das Lesen bricht ab: beim ersten Fehler oder nach [`HOECHSTENS_FEHLER`] Fehlern.
pub(crate) struct Abbruch;

/// Ob beim ersten Fehler abgebrochen wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Modus {
    Erster,
    Alle,
}

/// Welche Art Name ein fehlerhaftes Element trägt: Nur ein fehlender Name derselben Art
/// ist eine Folge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Namensart {
    Groesse,
    Auswahl,
    Datenreihe,
    /// Eine Zeile einer Variantentabelle, als `tabelle/zeile`.
    Zeile,
}

/// Sammelt die Fehler einer Datei und merkt sich, welche Elemente fehlen.
pub(crate) struct Sammler<'k, 'a> {
    pub(crate) karten: &'k Karten<'a>,
    modus: Modus,
    fehler: Vec<LeseFehler>,
    hinweise: Vec<Hinweis>,
    /// Art und gefalteter Name der fehlerhaften Elemente im laufenden Sichtbereich.
    namen: HashSet<(Namensart, String)>,
    /// Gefaltete Namen fehlerhafter Teile im laufenden Sichtbereich, mit Punkt.
    teile: Vec<String>,
    /// Gefaltete Namen fehlerhafter Bausteine.
    bausteine: HashSet<String>,
    /// Ein Teil wurde nur halb eingesetzt: Das Modell taugt nicht mehr.
    pub(crate) verdorben: bool,
}

impl<'k, 'a> Sammler<'k, 'a> {
    fn neu(karten: &'k Karten<'a>, modus: Modus) -> Self {
        Self {
            karten,
            modus,
            fehler: Vec::new(),
            hinweise: Vec::new(),
            namen: HashSet::new(),
            teile: Vec::new(),
            bausteine: HashSet::new(),
            verdorben: false,
        }
    }

    pub(crate) fn anzahl(&self) -> usize {
        self.fehler.len()
    }

    /// Vermerkt einen Hinweis.
    pub(crate) fn hinweis(&mut self, hinweis: Hinweis) {
        self.hinweise.push(hinweis);
    }

    /// Ein neuer Sichtbereich (Baustein oder Modell): Namen gelten nur in ihrem.
    fn neuer_bereich(&mut self) {
        self.namen.clear();
        self.teile.clear();
    }

    /// Meldet einen Fehler.
    pub(crate) fn melde(&mut self, roh: Roh<'_>) -> Result<(), Abbruch> {
        let art = if self.ist_folge(&roh.ursache) {
            Fehlerart::Folge
        } else {
            Fehlerart::Eigen
        };
        let stelle = self.stelle_von(&roh);
        self.melde_an(stelle, roh.ursache, art)
    }

    /// Meldet einen Fehler an einer schon bekannten Stelle.
    pub(crate) fn melde_an(
        &mut self,
        stelle: Stelle,
        ursache: LeseUrsache,
        art: Fehlerart,
    ) -> Result<(), Abbruch> {
        if self.fehler.len() >= HOECHSTENS_FEHLER {
            self.fehler.push(LeseFehler {
                stelle,
                ursache: LeseUrsache::WeitereAusgelassen,
                art: Fehlerart::Eigen,
            });
            return Err(Abbruch);
        }
        self.fehler.push(LeseFehler {
            stelle,
            ursache,
            art,
        });
        match self.modus {
            Modus::Erster => Err(Abbruch),
            Modus::Alle => Ok(()),
        }
    }

    /// Ergebnis eines Elements: Ein Fehler wird gemeldet und das Element als fehlend
    /// vermerkt.
    pub(crate) fn element<T>(
        &mut self,
        zeile: &Zeile<'_>,
        ergebnis: Result<T, Roh<'_>>,
    ) -> Result<Option<T>, Abbruch> {
        match ergebnis {
            Ok(wert) => Ok(Some(wert)),
            Err(roh) => {
                self.fehlt(zeile);
                self.melde(roh)?;
                Ok(None)
            }
        }
    }

    /// Vermerkt eine nicht lesbare Zeile eines Katalogs: Wer sie wählt, meldet eine Folge.
    fn zeile_fehlt(&mut self, katalog: &str, zeile: &str) {
        self.namen.insert((
            Namensart::Zeile,
            format!("{}/{}", gefaltet(katalog), gefaltet(zeile)),
        ));
    }

    /// Vermerkt das Element einer Zeile als fehlend.
    fn fehlt(&mut self, zeile: &Zeile<'_>) {
        let nach_doppelpunkt = || zeile.rest.split_once(':').map_or("", |(n, _)| n.trim());
        let (art, name) = match zeile.wort {
            "port" if buendelzeile(zeile.rest).is_some() => {
                if let Some((name, _)) = buendelzeile(zeile.rest) {
                    self.teile.push(format!("{}.", gefaltet(name)));
                }
                return;
            }
            "quantity" | "port" | "domain" => {
                let wort = erstes_wort(zeile.rest).0;
                (
                    Namensart::Groesse,
                    feld::name_und_lauf(wort).map_or(wort, |(name, _)| name),
                )
            }
            "variants" => (Namensart::Auswahl, tabellenkopf(zeile.rest).0),
            "data" => (Namensart::Datenreihe, nach_doppelpunkt()),
            "part" => {
                let name = nach_doppelpunkt();
                if !name.is_empty() {
                    self.teile.push(format!("{}.", gefaltet(name)));
                }
                return;
            }
            _ => return,
        };
        if !name.is_empty() {
            self.namen.insert((art, gefaltet(name).into_owned()));
        }
    }

    /// Vermerkt ein Werkzeug als fehlerhaft: Seine inneren Größen `Name.…` fehlen als
    /// Folge.
    pub(crate) fn werkzeug_fehlt(&mut self, name: &str) {
        if !name.is_empty() {
            self.teile.push(format!("{}.", gefaltet(name)));
        }
    }

    /// Vermerkt einen Baustein als fehlerhaft.
    pub(crate) fn baustein_fehlt(&mut self, name: &str) {
        self.bausteine.insert(gefaltet(name.trim()).into_owned());
    }

    /// Ob ein Fehler nur einen fehlenden Namen meldet, dessen Element fehlerhaft war.
    fn ist_folge(&self, ursache: &LeseUrsache) -> bool {
        use Namensart::{Auswahl, Datenreihe, Groesse};
        let (arten, name): (&[Namensart], _) = match ursache {
            // `Lager = 6205` im Punkt: Fehlt der Katalog `Lager` wegen eigener Fehler, ist
            // das keine Größe, die nicht angelegt wäre.
            LeseUrsache::UnbekannteGroesseImPunkt { name } => (&[Groesse, Auswahl], name),
            LeseUrsache::UnbekannteGroesse { name }
            | LeseUrsache::Formel {
                fehler: FormelFehler::UnbekannteGroesse { name, .. },
                ..
            } => (&[Groesse], name),
            LeseUrsache::KeineAuswahl { name } => (&[Auswahl], name),
            LeseUrsache::UnbekannteDatenreihe { name } => (&[Datenreihe], name),
            LeseUrsache::Baustein(BausteinFehler::GleichsetzenAussenUnbekannt { name, .. }) => {
                (&[Groesse, Auswahl], name)
            }
            LeseUrsache::Baustein(
                BausteinFehler::UnbekannterBaustein { name }
                | BausteinFehler::UnbekannteArt { name },
            ) => {
                return self.bausteine.contains(gefaltet(name.trim()).as_ref());
            }
            LeseUrsache::UnbekannteAuswahlzeile { auswahl, zeile } => {
                let name = format!("{}/{}", gefaltet(auswahl.trim()), gefaltet(zeile.trim()));
                return self.namen.contains(&(Namensart::Zeile, name));
            }
            _ => return false,
        };
        let name = gefaltet(name.trim()).into_owned();
        let teil = self.teile.iter().any(|t| name.starts_with(t));
        teil || arten
            .iter()
            .any(|art| self.namen.contains(&(*art, name.clone())))
    }

    fn stelle_von(&self, roh: &Roh<'_>) -> Stelle {
        match &roh.ursache {
            LeseUrsache::Formel { fehler, .. } => {
                let zeichen = fehler.stelle();
                let rest = roh.stueck.chars().count().saturating_sub(zeichen);
                self.karten
                    .stelle_in(roh.stueck, zeichen, formel_laenge(fehler).min(rest))
            }
            _ => self.karten.stelle(roh.stueck),
        }
    }

    /// Fundort eines Elements mit dem Namen `name` über die Zeilen `erste` bis `letzte`.
    pub(crate) fn fundort(&self, name: &str, erste: usize, letzte: usize) -> Fundort {
        Fundort {
            name: self.karten.stelle(name),
            zeilen: Spanne { erste, letzte },
            teile: Box::default(),
        }
    }
}

/// Länge des Stücks, das ein Formelfehler trifft, in Zeichen.
fn formel_laenge(fehler: &FormelFehler) -> usize {
    match fehler {
        FormelFehler::UnbekannteGroesse { name, .. }
        | FormelFehler::UnbekannteFunktion { name, .. }
        | FormelFehler::GroesseImWert { name, .. } => name.chars().count(),
        FormelFehler::KeineZahl { text, .. } | FormelFehler::ZahlNichtEndlich { text, .. } => {
            text.chars().count()
        }
        FormelFehler::UnerwartetesZeichen { .. }
        | FormelFehler::KlammerFehlt { .. }
        | FormelFehler::WertErwartet { .. }
        | FormelFehler::EndeZuFrueh { .. }
        | FormelFehler::KommaFehlt { .. }
        | FormelFehler::ZuTief { .. }
        | FormelFehler::ZusammengesetztesZeichen { .. }
        | FormelFehler::EinheitUnlesbar { .. }
        | FormelFehler::EinheitImWert { .. }
        | FormelFehler::VerlaufErwartet { .. }
        | FormelFehler::VergleichFehlt { .. }
        | FormelFehler::GrenzeFehlt { .. }
        | FormelFehler::OhneBezugspunkt { .. }
        | FormelFehler::AbtastargumenteFalsch { .. }
        | FormelFehler::PlatzMitLaufgroesse { .. } => 1,
        FormelFehler::OrdnungUngueltig { text, .. } => text.chars().count().max(1),
    }
}

/// Liest ein Modell aus dem Textformat. Eine `import`-Zeile ist hier ein Fehler (die Datei
/// fehlt), siehe [`lies_modell_mit`].
///
/// # Errors
/// Der erste [`LeseFehler`] mit Stelle und Ursache, in der Reihenfolge, in der der Leser
/// die Zeilen durchgeht (Bausteine, dann Größen und Auswahlen, Kataloge, Teile, zuletzt
/// Blöcke, Punkte und Datenreihen).
pub fn lies_modell(text: &str) -> Result<Modell, LeseFehler> {
    lies_modell_mit(text, &KeineQuelle)
}

/// Liest ein Modell, das mit `import` Bausteine aus anderen Dateien verwendet; deren Text
/// kommt aus `quelle` ([`crate::bibliothek`]).
///
/// # Errors
/// Der erste [`LeseFehler`] wie bei [`lies_modell`]; Fehler an `import`-Zeilen zuerst. Den
/// Pfad zur Datei eines Fehlers nennt [`lies_modell_alles_mit`].
pub fn lies_modell_mit(text: &str, quelle: &dyn Quelle) -> Result<Modell, LeseFehler> {
    let Gelesen { modell, fehler, .. } = lies(text, "", quelle, Modus::Erster, Fehlend::Fehlt);
    match (fehler.into_iter().next(), modell) {
        (None, Some(modell)) => Ok(modell),
        (Some(fehler), _) => Err(fehler),
        // Ohne Fehler gibt es immer ein Modell; der Zweig bleibt für den Typ.
        (None, None) => Err(LeseFehler {
            stelle: Stelle {
                datei: Datei::HAUPT,
                zeile: 1,
                spalte: 1,
                laenge: 0,
            },
            ursache: LeseUrsache::WeitereAusgelassen,
            art: Fehlerart::Eigen,
        }),
    }
}

/// Liest ein Modell und meldet alle Fehler der Datei, je fehlerhaftem Element höchstens
/// einen, in der Reihenfolge des Texts. Ein fehlerhaftes Element wird ausgelassen, Fehler,
/// die nur daraus folgen, tragen [`Fehlerart::Folge`]. Ein Baustein mit einem Fehler wird
/// ganz ausgelassen. Das Modell aus dem Rest kommt mit, siehe [`Gelesen::modell`].
#[must_use]
pub fn lies_modell_alles(text: &str) -> Gelesen {
    lies_modell_alles_mit(text, &KeineQuelle)
}

/// Wie [`lies_modell_alles`] mit Bausteinen aus anderen Dateien ([`lies_modell_mit`]). Die
/// Fehler der gelesenen Datei stehen zuerst, danach die jeder genutzten Datei; den Pfad zu
/// [`Stelle::datei`] nennt [`Gelesen::dateien`].
#[must_use]
pub fn lies_modell_alles_mit(text: &str, quelle: &dyn Quelle) -> Gelesen {
    lies_alles(text, quelle, Fehlend::Fehlt)
}

/// Wie [`lies_modell_alles_mit`]; eine Datei, die `quelle` nicht kennt, ist
/// [`NutzeFehler::DateiNichtGeladen`] statt fehlend.
/// Die Datei hat den Pfad `pfad` unter der Wurzel von `quelle` (leer: sie liegt dort).
pub(crate) fn lies_modell_alles_gehalten(text: &str, pfad: &str, quelle: &dyn Quelle) -> Gelesen {
    lies_alles_in(text, pfad, quelle, Fehlend::NichtGeladen)
}

/// Wie [`lies_modell_alles_mit`] für eine Datei mit dem Pfad `pfad` unter der Wurzel von
/// `quelle`: Ihre `import`-Zeilen gelten relativ zu ihrem Ordner, die Pfade in
/// [`Gelesen::dateien`] zählen ab der Wurzel.
#[must_use]
pub fn lies_modell_alles_in(text: &str, pfad: &str, quelle: &dyn Quelle) -> Gelesen {
    lies_alles_in(text, pfad, quelle, Fehlend::Fehlt)
}

fn lies_alles(text: &str, quelle: &dyn Quelle, fehlend: Fehlend) -> Gelesen {
    lies_alles_in(text, "", quelle, fehlend)
}

fn lies_alles_in(text: &str, pfad: &str, quelle: &dyn Quelle, fehlend: Fehlend) -> Gelesen {
    let mut gelesen = lies(text, pfad, quelle, Modus::Alle, fehlend);
    // Die Durchgänge des Lesers folgen nicht der Reihenfolge des Texts; ein Abbruch nach
    // zu vielen Fehlern bleibt zuletzt.
    let ende = match gelesen.fehler.last() {
        Some(f) if f.ursache == LeseUrsache::WeitereAusgelassen => gelesen.fehler.pop(),
        _ => None,
    };
    gelesen.fehler.sort_by_key(|f| f.stelle);
    gelesen.fehler.extend(ende);
    gelesen.hinweise.sort_by_key(|h| h.stelle);
    gelesen
}

fn lies(text: &str, pfad: &str, quelle: &dyn Quelle, modus: Modus, fehlend: Fehlend) -> Gelesen {
    let ladung = bibliothek::lade_in(text, pfad, quelle, fehlend);
    let karten = Karten::neu(ladung.dateien.iter().map(|d| d.text.as_ref()));
    let mut sammler = Sammler::neu(&karten, modus);
    // Platz und Metadaten jeder Datei: die Symbole der Bausteine stehen in ihren Dateien.
    let gelesene: Vec<_> = ladung
        .dateien
        .iter()
        .map(|d| crate::metadaten::lies_metadaten(&d.text, &karten))
        .collect();
    let metadaten: Vec<&crate::metadaten::Metadaten> = gelesene.iter().map(|g| &g.0).collect();
    let modell = lies_mit(&ladung, &metadaten, &mut sammler).ok();
    let mut haupt = crate::metadaten::Metadaten::default();
    for (nummer, (metadaten, fehler, hinweise)) in gelesene.into_iter().enumerate() {
        for f in fehler {
            // Nach dem Abbruch ist nichts mehr zu melden.
            let _ = sammler.melde_an(f.stelle, f.ursache, f.art);
        }
        sammler.hinweise.extend(hinweise);
        if nummer == Datei::HAUPT.nummer() {
            haupt = metadaten;
        }
    }
    let metadaten = haupt;
    let modell = modell.filter(|_| match modus {
        Modus::Erster => sammler.fehler.is_empty(),
        Modus::Alle => !sammler.verdorben,
    });
    let fehler = sammler.fehler;
    Gelesen {
        modell,
        fehler,
        hinweise: sammler.hinweise,
        dateien: ladung.dateien.into_iter().map(|d| d.pfad).collect(),
        metadaten,
    }
}

/// Die Bausteine aller Dateien, die Zeilen der gelesenen Datei außerhalb von Bausteinen,
/// ihre Fragen und ihre Werkzeuge dort.
type Gegliedert<'a> = (
    Vec<RohBaustein<'a>>,
    Vec<Zeile<'a>>,
    Vec<RohFrage<'a>>,
    Vec<RohWerkzeug<'a>>,
);

/// Teilt jede Datei in Bausteine und Zeilen außerhalb. Gibt die Bausteine aller Dateien
/// (jede Datei nach denen, die sie nutzt) und die Zeilen der gelesenen Datei außerhalb von
/// Bausteinen. Von einer importierten Datei zählen nur die gebrauchten Bausteine; ein
/// Baustein, dessen Name schon in einer anderen Datei vorkommt, fällt weg.
fn gliedere_alle<'a>(
    ladung: &'a Ladung<'_>,
    sammler: &mut Sammler<'_, '_>,
) -> Result<Gegliedert<'a>, Abbruch> {
    let mut bausteine: Vec<RohBaustein<'a>> = Vec::new();
    let mut herkunft: HashMap<String, usize> = HashMap::new();
    let mut wurzel = Vec::new();
    let mut fragen = Vec::new();
    let mut werkzeuge = Vec::new();
    for &nummer in &ladung.reihenfolge {
        let Some(datei) = ladung.dateien.get(nummer) else {
            continue;
        };
        let mut zeilen = zerlege(&datei.text, Datei(nummer));
        if nummer != Datei::HAUPT.nummer() {
            // Von einer importierten Datei nur die Zeilen der gebrauchten Bausteine.
            zeilen.retain(|z| datei.in_gebrauchtem(z.nummer));
        }
        let gliederung = baustein::gliedere(&zeilen, sammler)?;
        if nummer == Datei::HAUPT.nummer() {
            wurzel = gliederung.wurzel;
            fragen = gliederung.fragen;
            werkzeuge = gliederung.werkzeuge;
        }
        let mut gebraucht = Vec::new();
        for gelesen in gliederung.bausteine {
            if nummer == Datei::HAUPT.nummer() {
                gebraucht.push(gelesen);
                continue;
            }
            // Von einer importierten Datei nur, was das Modell braucht, unter jedem Namen,
            // unter dem es ihn braucht (eigener Name und Aliase).
            let namen = ladung.gelesen_als(nummer, &gelesen.name);
            for name in namen {
                let mut kopie = gelesen.clone();
                kopie.name = name;
                gebraucht.push(kopie);
            }
        }
        for gelesen in gebraucht {
            // Geteilte Laufgrößen gelten je Datei (`Vorlagen::finde_lauf`); gleiche Namen
            // aus verschiedenen Dateien sind verschiedene Laufgrößen.
            if gelesen.art == Rohart::Laufgroesse {
                bausteine.push(gelesen);
                continue;
            }
            if let Some(&erste) = herkunft.get(&gelesen.name) {
                let pfad = ladung
                    .dateien
                    .get(erste)
                    .map(|d| d.pfad.clone())
                    .unwrap_or_default();
                sammler.melde(roh(
                    gelesen.name_stueck,
                    NutzeFehler::BausteinInZweiDateien {
                        name: gelesen.name.clone(),
                        dateien: Box::new([pfad, datei.pfad.clone()]),
                    },
                ))?;
                continue;
            }
            herkunft.insert(gelesen.name.clone(), nummer);
            bausteine.push(gelesen);
        }
    }
    Ok((bausteine, wurzel, fragen, werkzeuge))
}

#[expect(clippy::too_many_lines, reason = "ein Schritt je Lesestufe")]
fn lies_mit(
    ladung: &Ladung<'_>,
    metadaten: &[&crate::metadaten::Metadaten],
    sammler: &mut Sammler<'_, '_>,
) -> Result<Modell, Abbruch> {
    for fehler in &ladung.fehler {
        let stueck = ladung
            .dateien
            .get(fehler.datei)
            .and_then(|d| d.text.get(fehler.von..fehler.bis))
            .unwrap_or_default();
        sammler.melde(roh(stueck, fehler.ursache.clone()))?;
    }
    let (mut bausteine, wurzel, fragen, werkzeuge) = gliedere_alle(ladung, sammler)?;
    let sicht = ladung.sicht();
    baustein::pruefe_kreise(&mut bausteine, &sicht, sammler)?;
    let mut vorlagen = Vorlagen::neu(&bausteine, sicht);
    // Geteilte Laufgrößen vor allem: Anschlussarten und Bausteine nennen sie.
    for roh in bausteine.iter().filter(|b| b.art == Rohart::Laufgroesse) {
        sammler.neuer_bereich();
        let pfad = ladung
            .dateien
            .get(roh.datei.nummer())
            .map_or("", |d| d.pfad.as_str());
        match feld::lies_geteilten(roh, pfad, sammler)? {
            Some(lauf) => {
                let fundort = sammler.fundort(roh.name_stueck, roh.zeile, roh.ende);
                vorlagen.lauf_ablegen(roh.datei, &roh.name, lauf, fundort);
            }
            None => sammler.baustein_fehlt(&roh.name),
        }
    }
    // Anschlussarten zuerst: Bausteine nennen sie in `port a: Art`.
    for roh in bausteine.iter().filter(|b| b.art == Rohart::Anschlussart) {
        sammler.neuer_bereich();
        let vorher = sammler.anzahl();
        let art = baustein::lies_art(roh, &vorlagen, sammler)?;
        match art {
            Some(art) if !roh.kaputt && sammler.anzahl() == vorher => vorlagen.art_ablegen(art),
            _ => sammler.baustein_fehlt(&roh.name),
        }
    }
    for roh in bausteine.iter().filter(|b| b.art == Rohart::Baustein) {
        sammler.neuer_bereich();
        let vorher = sammler.anzahl();
        let mut bauer = ModellBauer::neu();
        let verdorben = std::mem::replace(&mut sammler.verdorben, false);
        lies_bereich(
            &roh.zeilen,
            &roh.werkzeuge,
            true,
            &mut bauer,
            &vorlagen,
            sammler,
        )?;
        sammler.verdorben = verdorben;
        let fundort = sammler.fundort(roh.name_stueck, roh.zeile, roh.ende);
        // Das Symbol ändert nichts am Baustein: Seine Fehler lassen ihn bestehen.
        let fehlerhaft = roh.kaputt || sammler.anzahl() > vorher;
        let netz = bauer.fertig();
        let leer = crate::metadaten::Metadaten::default();
        let wo = Fundstelle {
            text: ladung
                .dateien
                .get(roh.datei.nummer())
                .map_or("", |d| d.text.as_ref()),
            metadaten: metadaten.get(roh.datei.nummer()).copied().unwrap_or(&leer),
            zeile: roh.zeile,
            ende: roh.ende,
        };
        let symbol = lies_symbol(&wo, &netz, !fehlerhaft, sammler)?;
        let beispiele = baustein::beispielpunkte(&roh.zeilen);
        if fehlerhaft || !vorlagen.ablegen(&roh.name, netz, fundort, symbol, beispiele) {
            sammler.baustein_fehlt(&roh.name);
        }
    }
    sammler.neuer_bereich();
    let mut bauer = ModellBauer::neu();
    for roh in bausteine.iter().filter(|b| b.art != Rohart::Laufgroesse) {
        bauer.fundort(
            Element::Baustein(&roh.name),
            sammler.fundort(roh.name_stueck, roh.zeile, roh.ende),
        );
    }
    let vorher = sammler.anzahl();
    lies_bereich(&wurzel, &werkzeuge, false, &mut bauer, &vorlagen, sammler)?;
    let ganz = sammler.anzahl() == vorher;
    let mut modell = bauer.fertig();
    modell.setze_anschlussarten(vorlagen.arten());
    modell.setze_dateien(ladung.dateien.iter().map(|d| d.pfad.clone()).collect());
    modell.setze_bausteine(vorlagen.in_bausteine());
    // Die Spalten einer Tabelle gehören ihr: Ein Punkt wählt die Zeile, nicht den Wert.
    if ganz {
        spalten_im_punkt(&modell, sammler)?;
    }
    let ganz = ganz && sammler.anzahl() == vorher;
    if ganz {
        for hinweis in modell.hinweise_an_punktwerten() {
            sammler.hinweis(hinweis);
        }
        for hinweis in modell.hinweise_an_katalogwerten() {
            sammler.hinweis(hinweis);
        }
        for hinweis in modell.hinweise_an_werkzeugen() {
            sammler.hinweis(hinweis);
        }
        for hinweis in modell.hinweise_beim_bauen() {
            sammler.hinweis(hinweis);
        }
    }
    // Die Fragen zuletzt: Sie lesen gegen das fertige Modell und ändern es nicht.
    let fragen = lies_fragen(&fragen, &modell, ganz, sammler)?;
    modell.setze_fragen(fragen);
    if ganz {
        for hinweis in modell.offene_anschluesse() {
            sammler.hinweis(hinweis);
        }
    }
    Ok(modell)
}

/// Meldet jeden Wert im Punkt, der eine Spalte einer Variantentabelle setzt.
fn spalten_im_punkt(modell: &Modell, sammler: &mut Sammler<'_, '_>) -> Result<(), Abbruch> {
    for nummer in 0..modell.punkte().len() {
        for paar in modell.punktpaare(nummer) {
            let Punkteintrag::Wert(g) = paar.eintrag else {
                continue;
            };
            let Some((tabelle, _)) = modell.spalte_von(g) else {
                continue;
            };
            let punkt = modell.punkte().get(nummer);
            let zeile = punkt.and_then(|p| p.wahl(tabelle));
            // Lässt die gewählte Zeile die Größe frei, ist sie im Punkt eine gewöhnliche Größe,
            // in den Grenzen der Zelle.
            if let (Some(zeile), Some(zelle)) = (zeile, zeile.and_then(|z| modell.zelle_frei(g, z)))
            {
                let wert = punkt.and_then(|p| p.wert(g));
                if wert.is_some_and(|w| !zelle.laesst(w)) {
                    sammler.melde_an(
                        paar.name,
                        LeseUrsache::PunktAusserhalbDerZelle {
                            name: modell.name(g).unwrap_or_default().to_owned(),
                            zeile: format!(
                                "{} = {}",
                                modell.auswahlname_oder_kennung(tabelle),
                                modell
                                    .auswahl(tabelle)
                                    .and_then(|a| a.zeilen().get(zeile).cloned())
                                    .unwrap_or_default()
                            ),
                            zelle: modell.schreibe_zelle(g, zeile).unwrap_or_default(),
                        },
                        Fehlerart::Eigen,
                    )?;
                }
                continue;
            }
            sammler.melde_an(
                paar.name,
                LeseUrsache::SpaltengroesseImPunkt {
                    name: modell.name(g).unwrap_or_default().to_owned(),
                    tabelle: modell.auswahlname_oder_kennung(tabelle),
                },
                Fehlerart::Eigen,
            )?;
        }
    }
    Ok(())
}

/// Ein gelesener Katalog vor dem Anlegen: Kopfzeile und seine Zeilen.
type RohKatalog<'z, 'a> = (Zeile<'a>, &'z [Zeile<'a>]);

/// Eine Größe mit der Kurzform `quantity A [m^2] = Formel`: Ihr Block entsteht mit den
/// anderen Blöcken, wenn alle Größen angelegt sind.
#[derive(Clone, Copy)]
struct Groessenformel<'a> {
    zeile: Zeile<'a>,
    groesse: crate::id::GroesseId,
    /// Der Name, wie er dasteht.
    name: &'a str,
    /// Die Formel ohne `=`.
    formel: &'a str,
}

/// Die Skizzenplätze einer Tabelle: Name und je Zeile die Skizze.
type Platzliste = Vec<(String, Vec<String>)>;

/// Liest die Gleichung einer Zeile (mit eingesetzter Skizze) aus dem Text.
type Zeilenleser<'f> =
    dyn Fn(usize, &ModellBauer) -> Result<(Ausdruck, Ausdruck), LeseUrsache> + 'f;

/// Die Wörter eines Texts (Bezeichner), gefaltet.
fn bezeichner(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty())
        .map(|w| gefaltet(w).into_owned())
}

/// Die Tabelle, deren Skizzenplatz in `text` als Wort steht, mit allen Plätzen dieser
/// Tabelle (Name und je Zeile die Skizze).
fn plaetze_in(bauer: &ModellBauer, text: &str) -> Option<(AuswahlId, Platzliste)> {
    if bauer.plaetze().is_empty() {
        return None;
    }
    let woerter: HashSet<String> = bezeichner(text).collect();
    let erster = bauer
        .plaetze()
        .iter()
        .find(|p| woerter.contains(gefaltet(p.name()).as_ref()))?;
    let auswahl = erster.auswahl();
    let alle = bauer
        .plaetze()
        .iter()
        .filter(|p| p.auswahl() == auswahl)
        .map(|p| (p.name().to_owned(), p.skizzen().to_vec()))
        .collect();
    Some((auswahl, alle))
}

/// Die Abtastfunktion mit einem Skizzenplatz als erstem und einer Laufgröße als zweitem
/// Argument in `text`: Funktion, Platz und Stelle der Klammer.
///
/// Übergang: Die Erkennung geht über den Formeltext, weil der Platz beim Lesen je Zeile durch
/// die Skizze ersetzt wird. A1b (Skizzenplatz mit Laufgröße als Stelle) entfernt diese
/// Meldung wieder.
fn platz_mit_laufgroesse(
    bauer: &ModellBauer,
    text: &str,
    plaetze: &[(String, Vec<String>)],
) -> Option<FormelFehler> {
    for art in crate::werkzeug::abtasten::Abtastart::ALLE {
        if !art.hat_stelle() {
            continue;
        }
        let kopf = format!("{}(", art.name());
        let mut ab = 0;
        while let Some(i) = text[ab..].find(&kopf) {
            let klammer = ab + i + kopf.len();
            ab = klammer;
            let mut teile = text[klammer..].splitn(3, [',', ')']);
            let (erstes, zweites) = (teile.next()?.trim(), teile.next().unwrap_or("").trim());
            let platz = plaetze
                .iter()
                .find(|(n, _)| gefaltet(n) == gefaltet(erstes));
            if let Some((platz, _)) = platz
                && bauer.ist_laufgroesse(zweites)
            {
                return Some(FormelFehler::PlatzMitLaufgroesse {
                    stelle: klammer - 1,
                    funktion: art.name().to_owned(),
                    platz: platz.clone(),
                });
            }
        }
    }
    None
}

/// Setzt in `text` für jeden Platz seine Skizze ein (ganze Wörter, ohne Rücksicht auf
/// Groß- und Kleinschreibung).
fn skizze_einsetzen(text: &str, plaetze: &[(String, Vec<String>)], zeile: usize) -> String {
    let mut aus = String::with_capacity(text.len());
    let mut wort = String::new();
    let ende = |wort: &mut String, aus: &mut String| {
        if let Some((_, skizzen)) = plaetze
            .iter()
            .find(|(n, _)| gefaltet(n) == gefaltet(wort.as_str()))
        {
            aus.push_str(skizzen.get(zeile).map_or(wort.as_str(), String::as_str));
        } else {
            aus.push_str(wort);
        }
        wort.clear();
    };
    for c in text.chars() {
        if c.is_alphanumeric() || c == '_' {
            wort.push(c);
        } else {
            ende(&mut wort, &mut aus);
            aus.push(c);
        }
    }
    ende(&mut wort, &mut aus);
    aus
}

/// Macht aus einer unbekannten Größe `Skizze.Punkt…` einer Zeile den Fehler, dass der Skizze
/// dieser Zeile der Punkt fehlt.
fn skizzenpunkt_fehlt(
    ursache: &LeseUrsache,
    plaetze: &[(String, Vec<String>)],
    zeile: usize,
) -> Option<LeseUrsache> {
    let LeseUrsache::Formel {
        fehler: FormelFehler::UnbekannteGroesse { name, .. },
        ..
    } = ursache
    else {
        return None;
    };
    plaetze.iter().find_map(|(platz, skizzen)| {
        let skizze = skizzen.get(zeile)?;
        let rest = name.strip_prefix(skizze.as_str())?.strip_prefix('.')?;
        Some(LeseUrsache::SkizzenpunktFehlt {
            skizze: skizze.clone(),
            groesse: rest.to_owned(),
            platz: platz.clone(),
        })
    })
}

/// Legt den Block mit Fällen je Zeile der Tabelle an: Der Platz ist in jedem Fall durch die
/// Skizze der Zeile ersetzt. `je_zeile` liest die Gleichung zu einer Zeile aus dem Text
/// (mit eingesetzter Skizze); ihr Fehler trifft `stueck`.
fn platzblock<'a>(
    bauer: &mut ModellBauer,
    name: &str,
    tabelle: AuswahlId,
    plaetze: &[(String, Vec<String>)],
    stueck: &'a str,
    je_zeile: &Zeilenleser<'_>,
) -> Result<BlockId, Roh<'a>> {
    let zeilen: Vec<String> = bauer
        .auswahl_von(tabelle)
        .map(|a| a.zeilen().to_vec())
        .unwrap_or_default();
    let mut faelle = Vec::with_capacity(zeilen.len());
    for (nr, zeile) in zeilen.iter().enumerate() {
        let (links, rechts) = je_zeile(nr, bauer)
            .map_err(|u| roh(stueck, skizzenpunkt_fehlt(&u, plaetze, nr).unwrap_or(u)))?;
        faelle.push(Fall::neu(
            format!(
                "if {} is {}",
                bauer.auswahl_von(tabelle).map_or("", |a| a.name()),
                zeilenname::geschrieben(zeile)
            ),
            Bedingung::Wenn {
                vergleiche: Vec::new(),
                ist: vec![Zeilenwahl {
                    auswahl: tabelle,
                    zeile: nr,
                }],
            },
            links,
            rechts,
        ));
    }
    let faelle = Faelle::neu(faelle).map_err(|_| {
        roh(
            stueck,
            ModellFehler::AuswahlOhneZeile {
                name: bauer
                    .auswahl_von(tabelle)
                    .map_or_else(String::new, |a| a.name().to_owned()),
            },
        )
    })?;
    let id = bauer
        .block(name, Inhalt::Faelle(faelle))
        .map_err(|f| roh(stueck, f))?;
    bauer.platzblock(tabelle, id);
    Ok(id)
}

/// Legt den Block einer Größe mit Formel an: `A = Formel` unter dem Namen der Größe. Er
/// ist ein gewöhnlicher ungerichteter Block; das Modell merkt sich nur, zu welcher Größe
/// er gehört.
fn lies_groessenformel<'a>(
    eintrag: &Groessenformel<'a>,
    bauer: &mut ModellBauer,
) -> Result<BlockId, Roh<'a>> {
    // Eine Formel über einen Skizzenplatz gilt je Zeile der Tabelle mit deren Skizze.
    if let Some((tabelle, plaetze)) = plaetze_in(bauer, eintrag.formel) {
        if let Some(fehler) = platz_mit_laufgroesse(bauer, eintrag.formel, &plaetze) {
            return Err(roh(
                eintrag.formel,
                LeseUrsache::Formel {
                    seite: Seite::Rechts,
                    fehler,
                },
            ));
        }
        let id = platzblock(
            bauer,
            eintrag.name,
            tabelle,
            &plaetze,
            eintrag.formel,
            &|zeile, bauer| {
                let finde = |name: &str| bauer.groesse_id(name);
                let text = skizze_einsetzen(eintrag.formel, &plaetze, zeile);
                let links = formel(&finde, eintrag.name, Seite::Links).map_err(|r| r.ursache)?;
                let rechts = formel(&finde, &text, Seite::Rechts).map_err(|r| r.ursache)?;
                Ok((links, rechts))
            },
        )?;
        bauer.formelblock(id, eintrag.groesse, eintrag.formel);
        return Ok(id);
    }
    let finde = |name: &str| bauer.groesse_id(name);
    let links = formel(&finde, eintrag.name, Seite::Links)?;
    let rechts = formel(&finde, eintrag.formel, Seite::Rechts)?;
    let id = bauer
        .block(eintrag.name, Inhalt::Gleichung { links, rechts })
        .map_err(|f| {
            let stueck = match &f {
                ModellFehler::DoppelterBlock { .. } => eintrag.name,
                _ => eintrag.formel,
            };
            roh(stueck, f)
        })?;
    bauer.formelblock(id, eintrag.groesse, eintrag.formel);
    Ok(id)
}

/// Die Größen, die der Kopf einer Tabelle der Zeilen nennt, gefaltet; `wahr`, wenn der
/// Kopf sie ganz erklärt (mit `[Einheit]`). Tabellen als Spalten und Anschlussglieder
/// (`m.E`) erklärt der Kopf nicht und fehlen hier.
fn kopfspalten(zeilen: &[Zeile<'_>]) -> HashMap<String, bool> {
    let tabellen: HashSet<String> = zeilen
        .iter()
        .filter(|z| z.wort == VARIANTEN)
        .map(|z| gefaltet(tabellenkopf(z.rest).0).into_owned())
        .collect();
    let mut aus = HashMap::new();
    for zeile in zeilen.iter().filter(|z| z.wort == VARIANTEN) {
        for eintrag in kopfeintraege(tabellenkopf(zeile.rest).1.unwrap_or_default()) {
            if skizzenplatz(eintrag).is_some() {
                continue;
            }
            let (name, einheit) = tabellenspalte(eintrag);
            let name = gefaltet(name);
            if name.contains('.') || tabellen.contains(name.as_ref()) {
                continue;
            }
            aus.insert(name.into_owned(), einheit.is_some());
        }
    }
    aus
}

/// Legt die Größen an, die der Kopf einer Tabelle erklärt: jede Spalte mit `[Einheit]` ist
/// eine Größe wie die einer `quantity`-Zeile, mit Beschreibung und Bereich.
fn lege_kopfgroessen_an<'a>(
    zeile: &Zeile<'a>,
    reihen: &[Zeile<'a>],
    bauer: &mut ModellBauer,
    sammler: &mut Sammler<'_, '_>,
    offen: &mut Vec<feld::Offen<'a>>,
) -> Result<(), Abbruch> {
    let Some(kopf) = tabellenkopf(zeile.rest).1 else {
        return Ok(());
    };
    // Eine Größe, die der Kopf zweimal nennt, ist ein Fehler der Tabelle, nicht der Größe.
    let mut gesehen = HashSet::new();
    for (nummer, eintrag) in kopfeintraege(kopf).into_iter().enumerate() {
        let (spaltenname, einheit) = tabellenspalte(eintrag);
        if skizzenplatz(eintrag).is_some()
            || einheit.is_none()
            || !gesehen.insert(gefaltet(spaltenname).into_owned())
        {
            continue;
        }
        let ergebnis = lies_groesse_teile(eintrag).and_then(|(groesse, teile)| {
            if let Some(formel) = teile.formel {
                return Err(roh(
                    formel,
                    LeseUrsache::UnerwarteterText {
                        text: formel.to_owned(),
                    },
                ));
            }
            let groesse = ganze_mit_zellengrenzen(groesse, nummer, reihen);
            bauer
                .groesse(groesse)
                .map_err(|f| roh(teile.stueck_fuer(&f), f))
                .map(|id| (id, teile.name, teile.lauf))
        });
        match ergebnis {
            Ok((id, name, lauf)) => {
                let mut fundort = sammler.fundort(name, zeile.nummer, zeile.nummer);
                // Der Name steht womöglich in einer Zeile des umbrochenen Kopfs.
                fundort.zeilen.letzte = fundort.zeilen.letzte.max(fundort.name.zeile);
                bauer.fundort(Element::Groesse(id), fundort);
                if let Some((lauf, stueck)) = lauf {
                    offen.push(feld::Offen::feld(id, lauf, stueck, *zeile));
                }
            }
            Err(fehler) => {
                let (name, _) = tabellenspalte(eintrag);
                sammler
                    .namen
                    .insert((Namensart::Groesse, gefaltet(name).into_owned()));
                sammler.melde(fehler)?;
            }
        }
    }
    Ok(())
}

/// Eine Spalte `integer` ohne Bereich im Kopf: Begrenzt jede Zeile die Größe (ein Wert, ein
/// beidseitig geschlossener Bereich `12..40` oder eine Reihe), ist der Bereich ihrer Zeilen
/// der Bereich der Größe. Sonst bleibt die Größe, wie sie ist (und meldet den fehlenden
/// Bereich).
fn ganze_mit_zellengrenzen(groesse: Groesse, spalte: usize, reihen: &[Zeile<'_>]) -> Groesse {
    if !matches!(groesse.wertemenge(), Wertemenge::Ganz) || groesse.bereich().is_some() {
        return groesse;
    }
    let mut huelle: Option<(f64, f64)> = None;
    for reihe in reihen {
        let Some(zellen) = tabellenzeile(reihe.ganz).1 else {
            return groesse;
        };
        let Some(zelle) = zellen_von(zellen).nth(spalte) else {
            return groesse;
        };
        let zahl = |t: &str| t.trim().parse::<f64>().ok().filter(|x| x.is_finite());
        let grenzen = if let Some((von, bis)) = zelle.split_once("..") {
            zahl(von).zip(zahl(bis))
        } else if let Some(liste) = zelle.strip_prefix("from") {
            let liste = liste.trim();
            let innen = liste
                .strip_prefix('(')
                .and_then(|l| l.strip_suffix(')'))
                .unwrap_or(liste);
            innen
                .split(',')
                .map(zahl)
                .collect::<Option<Vec<f64>>>()
                .and_then(|w| {
                    let kleinste = w.iter().copied().reduce(f64::min)?;
                    let hoechste = w.iter().copied().reduce(f64::max)?;
                    Some((kleinste, hoechste))
                })
        } else {
            zahl(zelle).map(|x| (x, x))
        };
        let Some((von, bis)) = grenzen else {
            return groesse;
        };
        huelle = Some(huelle.map_or((von, bis), |(v, b)| (v.min(von), b.max(bis))));
    }
    match huelle.and_then(|(von, bis)| Bereich::aus_grenzen(Some(von), Some(bis))) {
        Some(Ok(bereich)) => groesse.mit_bereich(bereich),
        _ => groesse,
    }
}

/// Erster Durchgang: Größen und Auswahlen, damit Blöcke sie unabhängig von der Reihenfolge
/// finden. Die Zeilen eines Katalogs folgen direkt auf ihn; gibt je Katalog Kopf und Zeilen
/// zurück.
#[expect(
    clippy::too_many_lines,
    reason = "die Zeilenarten der ersten Durchgangs in einem Gang"
)]
fn lies_groessen_und_auswahlen<'z, 'a>(
    zeilen: &'z [Zeile<'a>],
    im_baustein: bool,
    vorlagen: &Vorlagen,
    bauer: &mut ModellBauer,
    sammler: &mut Sammler<'_, '_>,
    offen: &mut Vec<feld::Offen<'a>>,
    formeln: &mut Vec<Groessenformel<'a>>,
) -> Result<Vec<RohKatalog<'z, 'a>>, Abbruch> {
    let mut kataloge = Vec::new();
    let mut naechste = 0;
    let spalten = kopfspalten(zeilen);
    while let Some(zeile) = zeilen.get(naechste) {
        naechste += 1;
        match zeile.wort {
            "port" if buendelzeile(zeile.rest).is_some() => {
                if !im_baustein {
                    sammler.melde(roh(zeile.wort, BausteinFehler::AnschlussAusserhalb))?;
                    sammler.fehlt(zeile);
                    continue;
                }
                let ergebnis = lies_buendel(zeile, vorlagen, bauer);
                if let Some((platz, name)) = sammler.element(zeile, ergebnis)? {
                    let fundort = sammler.fundort(name, zeile.nummer, zeile.nummer);
                    let glieder = bauer
                        .buendel_an(platz)
                        .map(|b| b.glieder().to_vec())
                        .unwrap_or_default();
                    for id in glieder {
                        bauer.fundort(Element::Groesse(id), fundort.clone());
                    }
                }
            }
            wort @ ("quantity" | "port") => {
                let anschluss = wort == "port";
                if anschluss && !im_baustein {
                    // Außerhalb eines Bausteins gibt es keine Anschlüsse; die Zeile zählt
                    // als Größe, damit ihr Name nicht auch noch fehlt.
                    sammler.melde(roh(zeile.wort, BausteinFehler::AnschlussAusserhalb))?;
                }
                // Ein Verlauf als Anschluss geht nur über eine geteilte Laufgröße; das prüft
                // `feld::setze_offene`, wenn die Laufgröße feststeht.
                // Eine Größe, die der Kopf einer Tabelle erklärt, erklärt keine eigene Zeile.
                let spaltenname = (!anschluss)
                    .then(|| erstes_wort(zeile.rest).0)
                    .map(|wort| feld::name_und_lauf(wort).map_or(wort, |(n, _)| n))
                    .filter(|wort| spalten.contains_key(gefaltet(wort).as_ref()));
                if let Some(wort) = spaltenname {
                    let nur_kopf = spalten
                        .get(gefaltet(wort).as_ref())
                        .copied()
                        .unwrap_or(false);
                    sammler.melde(roh(
                        wort,
                        LeseUrsache::GroesseImKopf {
                            name: wort.to_owned(),
                        },
                    ))?;
                    // Mit der Einheit im Kopf gilt der Kopf; ohne sie die Zeile (der Leser
                    // liest weiter, damit nicht auch noch die Größe fehlt).
                    if nur_kopf {
                        continue;
                    }
                }
                let ergebnis = lies_groesse_teile(zeile.rest).and_then(|(groesse, teile)| {
                    bauer
                        .groesse(groesse.mit_anschluss(anschluss && im_baustein))
                        .map_err(|f| roh(teile.stueck_fuer(&f), f))
                        .map(|id| (id, teile.name, teile.lauf, teile.formel))
                });
                if let Some((id, name, lauf, formel)) = sammler.element(zeile, ergebnis)? {
                    let fundort = sammler.fundort(name, zeile.nummer, zeile.nummer);
                    bauer.fundort(Element::Groesse(id), fundort);
                    if let Some((lauf, stueck)) = lauf {
                        offen.push(feld::Offen::feld(id, lauf, stueck, *zeile));
                    }
                    if let Some(formel) = formel {
                        formeln.push(Groessenformel {
                            zeile: *zeile,
                            groesse: id,
                            name,
                            formel,
                        });
                    }
                }
            }
            "domain" => {
                feld::lies_lauf(zeile, bauer, sammler, offen)?;
            }
            "variants" => {
                let anfang = naechste;
                while zeilen
                    .get(naechste)
                    .is_some_and(|z| ist_katalogzeile(z.wort))
                {
                    naechste += 1;
                }
                lege_kopfgroessen_an(
                    zeile,
                    zeilen.get(anfang..naechste).unwrap_or_default(),
                    bauer,
                    sammler,
                    offen,
                )?;
                kataloge.push((*zeile, zeilen.get(anfang..naechste).unwrap_or_default()));
            }
            "block" | "part" | "point" | "data" | "uncertainty" | "row" | "cases" | "steps"
            | "curve" | "import" => {}
            _ if Fallzeile::von(zeile.wort).is_some() || ist_stuetzpunkt(zeile.wort) => {}
            andere => sammler.melde(roh(
                zeile.wort,
                LeseUrsache::UnbekannteZeile {
                    wort: andere.to_owned(),
                },
            ))?,
        }
    }
    Ok(kataloge)
}

/// Liest einen Sichtbereich: das Modell selbst oder einen Baustein (dort sind Punkte und
/// Datenreihen schon ausgeschlossen).
#[expect(clippy::too_many_lines, reason = "die Durchgänge in ihrer Reihenfolge")]
fn lies_bereich(
    zeilen: &[Zeile<'_>],
    werkzeuge: &[RohWerkzeug<'_>],
    im_baustein: bool,
    bauer: &mut ModellBauer,
    vorlagen: &Vorlagen,
    sammler: &mut Sammler<'_, '_>,
) -> Result<(), Abbruch> {
    let mut offen = Vec::new();
    let mut formeln = Vec::new();
    if !im_baustein {
        // Die geteilten Laufgrößen, die die Datei anbietet oder importiert, gibt es im
        // Modell von Anfang an; Namen, die mit ihnen zusammenstoßen, meldet ihre Zeile.
        for (name, lauf, fundort) in vorlagen.laeufe_der_wurzel() {
            if let (Ok(id), Some(fundort)) = (bauer.geteilter_lauf(&lauf, &name), fundort) {
                bauer.fundort(Element::Groesse(id), fundort);
            }
        }
    }
    let kataloge = lies_groessen_und_auswahlen(
        zeilen,
        im_baustein,
        vorlagen,
        bauer,
        sammler,
        &mut offen,
        &mut formeln,
    )?;
    // Werkzeuge: ihre inneren Größen, damit Formeln `f(Name)` sie finden, auch die Grenzen
    // einer Laufgröße (`domain z 0..max_x(Welle)`).
    let mut gelesene_werkzeuge = Vec::with_capacity(werkzeuge.len());
    for werkzeug in werkzeuge {
        if let Some(gelesen) = crate::werkzeug::lies_groessen(werkzeug, bauer, sammler)? {
            gelesene_werkzeuge.push(gelesen);
        }
    }
    // Laufgrößen und Verläufe: ihre Rollen vor den Blöcken.
    feld::setze_offene(offen, bauer, vorlagen, sammler)?;
    // Kataloge: Ihre Spalten sind jetzt alle angelegt, ihre Auswahlen stehen vor den Teilen.
    // Spalten mit Formeln entstehen erst nach den Teilen: Formeln dürfen ihre Größen nennen.
    let mut offene_tabellen = Vec::new();
    let mut offene_ketten = Vec::new();
    let tabellen: HashSet<String> = kataloge
        .iter()
        .map(|(kopf, _)| gefaltet(tabellenkopf(kopf.rest).0).into_owned())
        .collect();
    for (kopf, reihen) in kataloge {
        let mut zeilenfehler = Vec::new();
        let ergebnis = lies_katalog(kopf.rest, reihen, &tabellen, bauer, &mut zeilenfehler);
        let katalog = tabellenkopf(kopf.rest).0;
        for (fehler, gemeint) in zeilenfehler {
            if let Some(zeile) = gemeint {
                sammler.zeile_fehlt(katalog, &zeile);
            }
            sammler.melde(fehler)?;
        }
        let gelesen = match sammler.element(&kopf, ergebnis)? {
            Some(None) => {
                sammler.fehlt(&kopf);
                None
            }
            andere => andere.flatten(),
        };
        if let Some(((id, name, reihen, offen), ketten)) = gelesen {
            offene_ketten.extend(ketten.into_iter().map(|k| (id, k)));
            let reihen = reihen.as_slice();
            let letzte = reihen.last().map_or(kopf.nummer, |z| z.nummer);
            let fundort = sammler.fundort(name, kopf.nummer, letzte);
            bauer.fundort(Element::Auswahl(id), fundort.clone());
            bauer.katalogstellen(id, katalogstellen(kopf.rest, reihen, sammler));
            if let Some(offen) = offen {
                offene_tabellen.push((id, name, fundort, offen));
                continue;
            }
            let spalten = bauer
                .katalog_spalten(id)
                .map(<[_]>::to_vec)
                .unwrap_or_default();
            for (_, block) in spalten {
                bauer.fundort(Element::Block(block), fundort.clone());
            }
        }
    }
    // Tabellen als Spalten: Jetzt sind alle Tabellen der Datei angelegt.
    for (aussen, kette) in &offene_ketten {
        let ergebnis = match kette.platz {
            Some(beschreibung) => lege_skizzenplatz_an(*aussen, kette, beschreibung, bauer),
            None => verkette(*aussen, kette, bauer),
        };
        if let Err(fehler) = ergebnis {
            sammler.melde(fehler)?;
        }
    }
    // Zweiter Durchgang: Teile in der Reihenfolge der Datei. Ein Teil darf beim
    // Gleichsetzen Größen früherer Teile nennen.
    let mut teile = HashSet::new();
    for zeile in zeilen {
        if zeile.wort == "part" {
            let mut verdorben = false;
            let ergebnis = baustein::lies_teil(
                zeile,
                bauer,
                vorlagen,
                &mut teile,
                sammler.karten,
                &mut verdorben,
            );
            sammler.verdorben |= verdorben;
            sammler.element(zeile, ergebnis)?;
        }
    }
    // Knoten aus den verbundenen Anschlüssen mit Art: Flusssummen als innere Blöcke.
    if let Err(fehler) = bauer.knoten_absenken()
        && let Some(zeile) = zeilen.iter().find(|z| z.wort == "part")
    {
        sammler.verdorben = true;
        sammler.melde(roh(zeile.rest, fehler))?;
    }
    // Werkzeuge: ihre Gleichungen, jetzt kennen sie alle Größen, auch die der Teile.
    for gelesen in gelesene_werkzeuge {
        crate::werkzeug::lies_gleichungen(gelesen, bauer, sammler)?;
    }
    // Tabellen mit Formeln: Jetzt sind alle Größen bekannt.
    for (id, name, fundort, offen) in offene_tabellen {
        spalten_mit_formeln(id, name, &fundort, &offen, bauer, sammler)?;
    }
    // Dritter Durchgang: Blöcke, Punkte und Datenreihen. Ein Fallblock nimmt die direkt
    // folgenden Fallzeilen mit. Zuerst die Blöcke der Größen mit Formel; ihr Fehler lässt
    // die Größe bestehen.
    for eintrag in &formeln {
        match lies_groessenformel(eintrag, bauer) {
            Ok(id) => {
                let fundort =
                    sammler.fundort(eintrag.name, eintrag.zeile.nummer, eintrag.zeile.nummer);
                bauer.fundort(Element::Block(id), fundort);
            }
            Err(fehler) => sammler.melde(fehler)?,
        }
    }
    let mut naechste = 0;
    while let Some(zeile) = zeilen.get(naechste) {
        naechste += 1;
        let art = match zeile.wort {
            "cases" => Some(Blockart::Faelle),
            "steps" => Some(Blockart::Stufen),
            _ => None,
        };
        if let Some(art) = art {
            let anfang = naechste;
            while let Some(z) = zeilen.get(naechste) {
                if !Fallzeile::von(z.wort).is_some_and(|f| f.passt_zu(art)) {
                    break;
                }
                naechste += 1;
            }
            let faelle = zeilen.get(anfang..naechste).unwrap_or_default();
            let ergebnis = {
                let finde = |name: &str| bauer.groesse_id(name);
                let auswahl = |name: &str| {
                    let id = bauer.auswahl_id(name)?;
                    Some((id, bauer.auswahl_von(id)?.clone()))
                };
                let namen = Namen {
                    groesse: &finde,
                    auswahl: &auswahl,
                };
                lies_fallblock(art, zeile, faelle, &namen)
            };
            let ergebnis = ergebnis.and_then(|(name, inhalt)| {
                bauer
                    .block(name, Inhalt::Faelle(inhalt))
                    .an(name)
                    .map(|id| (id, name))
            });
            if let Some((id, name)) = sammler.element(zeile, ergebnis)? {
                let letzte = faelle.last().map_or(zeile.nummer, |z| z.nummer);
                let fundort = sammler.fundort(name, zeile.nummer, letzte);
                bauer.fundort(Element::Block(id), fundort);
            }
            continue;
        }
        if zeile.wort == "variants" {
            // Seine Zeilen sind gelesen; auch `6204: 1` ist hier keine Zeile ohne Kennlinie.
            while zeilen
                .get(naechste)
                .is_some_and(|z| ist_katalogzeile(z.wort))
            {
                naechste += 1;
            }
            continue;
        }
        if zeile.wort == "curve" {
            let anfang = naechste;
            while zeilen
                .get(naechste)
                .is_some_and(|z| ist_stuetzpunkt(z.wort))
            {
                naechste += 1;
            }
            let punkte = zeilen.get(anfang..naechste).unwrap_or_default();
            let ergebnis = {
                let finde = |name: &str| bauer.groesse_id(name);
                lies_kennlinie(zeile.rest, punkte, &finde)
            };
            let ergebnis = ergebnis.and_then(|(name, inhalt)| {
                bauer
                    .block(name, Inhalt::Kennlinie(inhalt))
                    .an(name)
                    .map(|id| (id, name))
            });
            if let Some((id, name)) = sammler.element(zeile, ergebnis)? {
                let letzte = punkte.last().map_or(zeile.nummer, |z| z.nummer);
                let fundort = sammler.fundort(name, zeile.nummer, letzte);
                bauer.fundort(Element::Block(id), fundort);
            }
            continue;
        }
        let rest = zeile.rest;
        let einzeln = |sammler: &Sammler<'_, '_>, name: &str| {
            sammler.fundort(name, zeile.nummer, zeile.nummer)
        };
        match zeile.wort {
            "block" if zeile.ist_gruppenkopf() => lies_gruppe(zeile, bauer, sammler)?,
            "block" => {
                if let Some((id, name)) = sammler.element(zeile, lies_block(rest, bauer))? {
                    bauer.fundort(Element::Block(id), einzeln(sammler, name));
                }
            }
            "point" => {
                if let Some((nummer, name, paare)) =
                    sammler.element(zeile, lies_punkt(rest, bauer))?
                {
                    bauer.fundort(Element::Punkt(nummer), einzeln(sammler, name));
                    let paare = paare
                        .into_iter()
                        .map(|(eintrag, [paar, name, wert])| Punktpaar {
                            eintrag,
                            paar: sammler.karten.stelle(paar),
                            name: sammler.karten.stelle(name),
                            wert: sammler.karten.stelle(wert),
                        })
                        .collect();
                    bauer.punktpaare(nummer, paare);
                }
            }
            "data" => {
                if let Some((id, name)) = sammler.element(zeile, lies_daten(rest, bauer))? {
                    bauer.fundort(Element::Datenreihe(id), einzeln(sammler, name));
                }
            }
            "uncertainty" => {
                sammler.element(zeile, lies_unschaerfe(rest, bauer))?;
            }
            "row" => {
                sammler.element(zeile, lies_zeile(rest, bauer))?;
            }
            _ if Fallzeile::von(zeile.wort).is_some() => sammler.melde(roh(
                zeile.wort,
                LeseUrsache::FallzeileOhneBlock {
                    wort: zeile.wort.to_owned(),
                },
            ))?,
            _ if ist_stuetzpunkt(zeile.wort) => sammler.melde(roh(
                zeile.ganz,
                LeseUrsache::StuetzpunktOhneKennlinie {
                    text: zeile.ganz.to_owned(),
                },
            ))?,
            _ => {}
        }
    }
    Ok(())
}

/// Ob ein erstes Wort eine Zeile eigener Art beginnt (Schlüsselwort, Fallzeile oder
/// Stützpunkt); alle anderen Zeilen nach `variants` sind seine Zeilen.
pub(crate) fn ist_schluesselwort(wort: &str) -> bool {
    matches!(
        wort,
        "quantity"
            | "port"
            | "domain"
            | "variants"
            | "block"
            | "part"
            | "point"
            | "data"
            | "uncertainty"
            | "row"
            | "cases"
            | "steps"
            | "curve"
            | "component"
            | "connector"
            | "flow"
            | "question"
            | "end"
            | "import"
    ) || Fallzeile::von(wort).is_some()
        || ist_stuetzpunkt(wort)
        || crate::werkzeug::Werkzeugart::von(wort).is_some()
}

/// Ob eine Zeile mit diesem ersten Wort unter einem Katalog seine Zeile ist: jede, die
/// nicht mit einem Schlüsselwort oder einer Fallzeile beginnt. Auch `6204: 13500, 20`
/// gehört dazu (und meldet dort die fehlenden Anführungszeichen); ein Stützpunkt ist eine
/// solche Zeile nur unter einer Kennlinie.
pub(crate) fn ist_katalogzeile(wort: &str) -> bool {
    !ist_schluesselwort(wort) || (ist_stuetzpunkt(wort) && Fallzeile::von(wort).is_none())
}

/// Die Einträge einer Liste `a, b, c` als Stücke ohne Leerraum, leere ausgelassen. Ein
/// Komma in Anführungszeichen trennt nicht ([`crate::zeilenname`]).
fn eintraege(text: &str) -> impl Iterator<Item = &str> {
    teile(text, ',').map(str::trim).filter(|e| !e.is_empty())
}

/// Liest einen Zeilennamen, wie er im Text steht; ein Fehler trifft sein Stück.
fn zeilenname(stueck: &str) -> Result<Geschrieben<'_>, Roh<'_>> {
    zeilenname::lies(stueck).map_err(|f| roh(stueck.trim(), LeseUrsache::Zeilenname(f)))
}

/// Nummer der Zeile der Auswahl, die das Stück nennt.
fn zeile_von<'a>(a: &Auswahl, auswahl: &str, stueck: &'a str) -> Result<usize, Roh<'a>> {
    let zeile = zeilenname(stueck)?;
    a.zeile(zeile.name).ok_or_else(|| {
        roh(
            zeile.stueck,
            LeseUrsache::UnbekannteAuswahlzeile {
                auswahl: auswahl.to_owned(),
                zeile: zeile.name.to_owned(),
            },
        )
    })
}

/// Das `vorkommen`-te Wort (ab 0) in `text`, das gefaltet `name` ist. Wörter sind Folgen
/// aus Buchstaben, Ziffern, `_` und `.`.
fn wort_in<'a>(text: &'a str, name: &str, vorkommen: usize) -> Option<&'a str> {
    let name = gefaltet(name.trim());
    text.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.'))
        .filter(|w| !w.is_empty() && gefaltet(w) == name)
        .nth(vorkommen)
}

/// Der `vorkommen`-te Eintrag (ab 0) der Liste `text`, der gefaltet `name` ist, mit oder
/// ohne Anführungszeichen geschrieben.
fn eintrag_in<'a>(text: &'a str, name: &str, vorkommen: usize) -> Option<&'a str> {
    let name = gefaltet(name.trim());
    kopfeintraege(text)
        .into_iter()
        .filter(|e| zeilenname::ist_name(tabellenspalte(e).0, &name))
        .nth(vorkommen)
        .map(|e| tabellenspalte(e).0)
}

/// Der Kopf einer Tabelle `variants Name: spalte, …` ohne das Wort: der Name und der Text
/// der Spalten; ohne Doppelpunkt (`variants Name`) hat sie keine Spalten.
pub(crate) fn tabellenkopf(rest: &str) -> (&str, Option<&str>) {
    match rest.split_once(':') {
        Some((name, spalten)) => (name.trim(), Some(spalten.trim())),
        None => (rest.trim(), None),
    }
}

/// Ein Skizzenplatz im Kopf einer Tabelle (`sketch Profil "Beschreibung"`): sein Name und
/// der Rest (die Beschreibung mit Anführungszeichen).
pub(crate) fn skizzenplatz(eintrag: &str) -> Option<(&str, &str)> {
    let rest = eintrag.trim().strip_prefix("sketch")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let rest = rest.trim_start();
    let ende = rest.find(char::is_whitespace).unwrap_or(rest.len());
    let (name, nach) = rest.split_at(ende);
    (!name.is_empty()).then_some((name, nach.trim()))
}

/// Eine Spalte im Kopf einer Tabelle: der Name der Größe und, wenn dahinter eine steht,
/// die Einheit in eckigen Klammern (`Re [MPa]`), beide ohne Leerraum am Rand. Was dahinter
/// steht (Bereich, Beschreibung), gehört zur Größe ([`lies_groesse_teile`]).
pub(crate) fn tabellenspalte(eintrag: &str) -> (&str, Option<&str>) {
    let eintrag = eintrag.trim();
    // Ein Skizzenplatz heißt nach seinem Namen, ohne das Wort `sketch`.
    if let Some((platz, _)) = skizzenplatz(eintrag) {
        return (platz, None);
    }
    let ende = eintrag
        .find(|c: char| c.is_whitespace() || c == '[')
        .unwrap_or(eintrag.len());
    let (name, rest) = eintrag.split_at(ende);
    // Ein Verlauf `q(x)` heißt nach seinem Namen; die Laufgröße liest `lies_groesse_teile`.
    let name = feld::name_und_lauf(name).map_or(name, |(name, _)| name);
    if let Some(innen) = rest.trim_start().strip_prefix('[')
        && let Some((einheit, _)) = innen.split_once(']')
    {
        return (name, Some(einheit.trim()));
    }
    (name, None)
}

/// Eine Zeile einer Tabelle: ihr Name (vor dem ersten Doppelpunkt außerhalb von
/// Anführungszeichen) und der Text ihrer Zellen. Ohne Doppelpunkt ist die ganze Zeile der
/// Name und die Zeile hat keine Zellen.
pub(crate) fn tabellenzeile(ganz: &str) -> (&str, Option<&str>) {
    match teile_einmal(ganz, ':') {
        Some((name, zellen)) => (name.trim(), Some(zellen.trim())),
        None => (ganz.trim(), None),
    }
}

/// Eine Spalte einer gelesenen Tabelle: ihre Größe und die Einheit im Kopf.
#[derive(Clone, Copy)]
struct Kopfspalte<'a> {
    groesse: GroesseId,
    /// Die Einheit im Kopf, wie sie dasteht.
    einheit: Option<&'a str>,
}

/// Eine gelesene Zelle einer Tabelle.
#[derive(Debug, Clone, Copy)]
enum Zellwert<'a> {
    /// Eine Zahl in der Einheit der Spaltengröße, und wie sie dasteht.
    Zahl(f64, &'a str),
    /// Eine streuende Zahl `210±5` oder `210±2%`: der Wert in der Einheit der Spaltengröße,
    /// seine Streuung und der Teil vor dem `±`, wie er dasteht.
    Streuend(f64, Streuart, &'a str),
    /// Eine freie Zelle: `-`, `12..40`, `12..`, `..40` oder `from (1, 2)`, wie sie dasteht.
    /// Die Größe ist in dieser Zeile frei; was die Zelle ihr lässt, gibt [`lies_freigabe`].
    Frei(&'a str),
    /// Eine Formel über Größen des Modells, wie sie dasteht; sie wird gelesen, wenn alle
    /// Größen (auch die der Teile) angelegt sind.
    Formel(&'a str),
    /// Der Name einer Zeile einer anderen Tabelle (in einer Spalte, die eine Tabelle ist).
    Zeile(&'a str),
}

/// Ob ein Fehler beim Lesen einer Zahl heißt, dass dort eine Formel über Größen steht.
fn nennt_namen(fehler: &Roh<'_>) -> bool {
    matches!(
        &fehler.ursache,
        LeseUrsache::Formel {
            fehler: FormelFehler::GroesseImWert { .. } | FormelFehler::UnbekannteFunktion { .. },
            ..
        }
    )
}

/// Liest eine Zelle einer Spalte: eine Zahl (oder eine Rechnung mit Zahlen wie `2*pi`) in
/// der Einheit des Kopfs oder, ohne sie, in der der Größe, eine Zahl mit eigener Einheit
/// (`235[MPa]`), oder eine Formel über Größen (`b*h`, `area(Rohr)`).
fn lies_zelle<'a>(
    text: &'a str,
    spalte: &Kopfspalte<'_>,
    bauer: &ModellBauer,
) -> Result<Zellwert<'a>, Roh<'a>> {
    let groesse = bauer.groesse_von(spalte.groesse).ok_or_else(|| {
        roh(
            text,
            LeseUrsache::KatalogzeileUnlesbar {
                text: text.to_owned(),
            },
        )
    })?;
    let wertfehler = |f| {
        roh(
            text,
            LeseUrsache::Wert {
                groesse: groesse.name().to_owned(),
                fehler: Box::new(f),
            },
        )
    };
    if let Some(frei) = lies_freigabe(text, spalte.groesse, spalte.einheit, bauer) {
        return frei.map(|_| Zellwert::Frei(text));
    }
    if let Some((links, rechts, plusminus)) = trenne_streuung(text) {
        return lies_streuzelle(text, (links, rechts), plusminus, spalte, bauer);
    }
    let (zahl, einheit) = crate::wertangabe::teile(text);
    let x = match stuetzwert(zahl, Seite::Rechts) {
        Ok(x) => x,
        Err(fehler) if nennt_namen(&fehler) => return Ok(Zellwert::Formel(text)),
        Err(fehler) => return Err(fehler),
    };
    match einheit.or(spalte.einheit) {
        Some(einheit) => crate::wertangabe::umgerechnet(x, einheit, groesse)
            .map(|x| Zellwert::Zahl(x, text))
            .map_err(wertfehler),
        None => Ok(Zellwert::Zahl(x, text)),
    }
}

/// Liest eine freie Zelle einer Spalte: `-` (die Größe ist frei, wie ihr Kopf es sagt),
/// Grenzen `12..40`, `12..`, `..40` oder eine Reihe `from (1, 1.5, 2)`; die Zahlen in der
/// Einheit der Zelle, sonst des Kopfs. `None`, wenn die Zelle keine freie Zelle ist.
fn lies_freigabe<'a>(
    text: &'a str,
    groesse: GroesseId,
    kopfeinheit: Option<&str>,
    bauer: &ModellBauer,
) -> Option<Result<Freigabe, Roh<'a>>> {
    let text_trim = text.trim();
    let unlesbar = || {
        roh(
            text,
            LeseUrsache::ZelleUnlesbar {
                zelle: text.to_owned(),
            },
        )
    };
    if text_trim == "-" {
        return Some(Ok(Freigabe::default()));
    }
    let reihe = text_trim
        .strip_prefix("from")
        .filter(|r| r.starts_with(|c: char| c.is_whitespace() || c == '('));
    let bereich = text_trim.split_once("..");
    if reihe.is_none() && bereich.is_none() {
        return None;
    }
    let Some(g) = bauer.groesse_von(groesse) else {
        return Some(Err(unlesbar()));
    };
    // Eine Zahl der Zelle in der Einheit der Größe: eigene Einheit, sonst die des Kopfs.
    let zahl = |t: &str| -> Result<f64, Roh<'a>> {
        let (z, einheit) = crate::wertangabe::teile(t.trim());
        let x = stuetzwert(z, Seite::Rechts).map_err(|_| unlesbar())?;
        match einheit.or(kopfeinheit) {
            Some(e) => crate::wertangabe::umgerechnet(x, e, g).map_err(|_| unlesbar()),
            None => Ok(x),
        }
    };
    let ergebnis = if let Some(liste) = reihe {
        let liste = liste.trim();
        let innen = liste
            .strip_prefix('(')
            .and_then(|l| l.strip_suffix(')'))
            .unwrap_or(liste);
        innen
            .split(',')
            .map(zahl)
            .collect::<Result<Vec<f64>, _>>()
            .and_then(|r| {
                if r.is_empty() {
                    Err(unlesbar())
                } else {
                    Ok(Freigabe {
                        von: None,
                        bis: None,
                        reihe: r,
                    })
                }
            })
    } else {
        let (von, bis) = bereich?;
        let grenze = |t: &str| {
            if t.trim().is_empty() {
                Ok(None)
            } else {
                zahl(t).map(Some)
            }
        };
        grenze(von).and_then(|von| {
            let bis = grenze(bis)?;
            match (von, bis) {
                (None, None) => Err(unlesbar()),
                (Some(v), Some(b)) if v > b => Err(roh(
                    text,
                    LeseUrsache::ZelleGrenzenVertauscht {
                        zelle: text.to_owned(),
                    },
                )),
                _ => Ok(Freigabe {
                    von,
                    bis,
                    reihe: Vec::new(),
                }),
            }
        })
    };
    Some(ergebnis)
}

/// Teilt eine Zelle `210±5` (tippbar `210+-5`) in den Wert vor und die Abweichung nach dem
/// Zeichen; dazu, ob es das Zeichen `±` war (nur dann kann es nichts anderes sein als eine
/// Streuung; `+-` kann auch eine Formel wie `a+-b` sein).
fn trenne_streuung(text: &str) -> Option<(&str, &str, bool)> {
    if let Some(i) = text.find('±') {
        return Some((text[..i].trim(), text[i + '±'.len_utf8()..].trim(), true));
    }
    let i = text.find("+-")?;
    Some((text[..i].trim(), text[i + 2..].trim(), false))
}

/// Liest eine Zelle `Wert±Abweichung` oder `Wert±Prozent%` einer Zahlspalte: Die Abweichung
/// steht in der Einheit des Werts (sonst der des Kopfs) und ist nicht negativ.
fn lies_streuzelle<'a>(
    text: &'a str,
    (links, rechts): (&'a str, &'a str),
    plusminus: bool,
    spalte: &Kopfspalte<'_>,
    bauer: &ModellBauer,
) -> Result<Zellwert<'a>, Roh<'a>> {
    let formel = || Ok(Zellwert::Formel(text));
    let nennt_keine_zahl = |f: &Roh<'_>| nennt_namen(f);
    let (x, ltext) = match lies_zelle(links, spalte, bauer) {
        Ok(Zellwert::Zahl(x, ltext)) => (x, ltext),
        Ok(_) | Err(_) if !plusminus => return formel(),
        Ok(_) => {
            return Err(roh(
                text,
                LeseUrsache::StreuungInFormelzelle {
                    zelle: text.to_owned(),
                },
            ));
        }
        Err(fehler) => return Err(fehler),
    };
    let abweichung = rechts.strip_suffix('%').map(str::trim);
    let (zahl, einheit) = match abweichung {
        Some(p) => (p, None),
        None => crate::wertangabe::teile(rechts),
    };
    let d = match stuetzwert(zahl, Seite::Rechts) {
        Ok(d) => d,
        Err(fehler) if nennt_keine_zahl(&fehler) && !plusminus => return formel(),
        Err(fehler) if nennt_keine_zahl(&fehler) => {
            return Err(roh(
                text,
                LeseUrsache::StreuungInFormelzelle {
                    zelle: text.to_owned(),
                },
            ));
        }
        Err(fehler) => return Err(fehler),
    };
    if d < 0.0 {
        return Err(roh(
            text,
            LeseUrsache::StreuungNegativ {
                zelle: text.to_owned(),
            },
        ));
    }
    let art = if abweichung.is_some() {
        Streuart::Prozent(d)
    } else {
        // In der Einheit des Werts (eigene oder die des Kopfs), umgerechnet in die der Größe.
        let eigene = crate::wertangabe::teile(links).1;
        let groesse = bauer.groesse_von(spalte.groesse).ok_or_else(|| {
            roh(
                text,
                LeseUrsache::KatalogzeileUnlesbar {
                    text: text.to_owned(),
                },
            )
        })?;
        let d = match einheit.or(eigene).or(spalte.einheit) {
            Some(einheit) => crate::wertangabe::umgerechnet(d, einheit, groesse).map_err(|f| {
                roh(
                    text,
                    LeseUrsache::Wert {
                        groesse: groesse.name().to_owned(),
                        fehler: Box::new(f),
                    },
                )
            })?,
            None => d,
        };
        Streuart::Absolut(d)
    };
    Ok(Zellwert::Streuend(x, art, ltext))
}

/// Eine Zeile einer Tabelle: ihr Name und ihre Zellen, oder warum sie nicht zählt.
fn lies_katalogzeile<'a>(
    reihe: &Zeile<'a>,
    katalog: &str,
    spalten: &[Option<Kopfspalte<'_>>],
    bauer: &ModellBauer,
) -> Result<(Geschrieben<'a>, Vec<Zellwert<'a>>), Roh<'a>> {
    let ganz = reihe.ganz;
    // Ein offenes Anführungszeichen verschluckt den Doppelpunkt.
    if ganz.starts_with('"') && ganz.matches('"').count() % 2 == 1 {
        let ursache = if ganz.matches('"').count() == 1 {
            Zeilennamenfehler::Offen {
                text: ganz.to_owned(),
            }
        } else {
            Zeilennamenfehler::Unlesbar {
                text: ganz.to_owned(),
            }
        };
        return Err(roh(ganz, LeseUrsache::Zeilenname(ursache)));
    }
    let (vorn, zellen) = tabellenzeile(ganz);
    if zellen.is_none() && !spalten.is_empty() {
        return Err(roh(
            ganz,
            LeseUrsache::KatalogzeileUnlesbar {
                text: ganz.to_owned(),
            },
        ));
    }
    // Erst der Name: Sein Fehler ist die Ursache, auch wenn danach noch etwas nicht passt.
    let zeile = zeilenname(vorn)?;
    if !zeilenname::ist_zeilenname(zeile.name) {
        return Err(roh(
            zeile.stueck,
            ModellFehler::UngueltigeZeile {
                auswahl: katalog.to_owned(),
                zeile: zeile.name.to_owned(),
            },
        ));
    }
    let texte: Vec<&str> = zellen.map(|z| zellen_von(z).collect()).unwrap_or_default();
    if texte.len() != spalten.len() {
        return Err(roh(
            zeile.stueck,
            ModellFehler::KatalogzeileUnvollstaendig {
                katalog: katalog.to_owned(),
                zeile: zeile.name.to_owned(),
                erwartet: spalten.len(),
                gefunden: texte.len(),
            },
        ));
    }
    let werte = texte
        .iter()
        .zip(spalten)
        .map(|(text, spalte)| match spalte {
            Some(spalte) => {
                verlaufszelle_pruefen(text, spalte, bauer)?;
                lies_zelle(text, spalte, bauer)
            }
            None => Ok(Zellwert::Zeile(text)),
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((zeile, werte))
}

/// Eine Zelle einer Verlaufsspalte ist ein Wert oder eine Formel über der Laufgröße: Streuung
/// (`±`), freie Zellen (`-`, `a..b`, `from (…)`) gehen dort nicht.
fn verlaufszelle_pruefen<'a>(
    text: &'a str,
    spalte: &Kopfspalte<'_>,
    bauer: &ModellBauer,
) -> Result<(), Roh<'a>> {
    if bauer.feldrolle(spalte.groesse).is_none() {
        return Ok(());
    }
    let t = text.trim();
    let streut = t.contains('±')
        || trenne_streuung(t).is_some_and(|(links, _, _)| {
            crate::wertangabe::teile(links)
                .0
                .trim()
                .parse::<f64>()
                .is_ok()
        });
    let frei = t == "-"
        || t.contains("..")
        || t.strip_prefix("from")
            .is_some_and(|r| r.starts_with(|c: char| c.is_whitespace() || c == '('));
    if streut || frei {
        let groesse = bauer
            .groesse_von(spalte.groesse)
            .map(|g| g.name().to_owned())
            .unwrap_or_default();
        return Err(roh(
            text,
            LeseUrsache::ZelleBeiVerlauf {
                zelle: text.to_owned(),
                groesse,
            },
        ));
    }
    Ok(())
}

/// Die Zellen einer Zeile einer Tabelle als Stücke ohne Leerraum am Rand: Ein Komma
/// trennt nur außerhalb von Anführungszeichen, runden und eckigen Klammern.
pub(crate) fn zellen_von(text: &str) -> impl Iterator<Item = &str> {
    let mut stuecke = Vec::new();
    let mut tiefe = 0_usize;
    let mut in_text = false;
    let mut anfang = 0;
    for (i, z) in text.char_indices() {
        match z {
            '"' => in_text = !in_text,
            '(' | '[' if !in_text => tiefe += 1,
            ')' | ']' if !in_text => tiefe = tiefe.saturating_sub(1),
            ',' if !in_text && tiefe == 0 => {
                stuecke.push(&text[anfang..i]);
                anfang = i + 1;
            }
            _ => {}
        }
    }
    stuecke.push(&text[anfang..]);
    stuecke.into_iter().map(str::trim).filter(|e| !e.is_empty())
}

/// Eine gebaute Tabelle: die Kennung ihrer Auswahl, ihr Name, ihre guten Zeilen und,
/// wenn eine Spalte Formeln hat, die Spalten, die erst nach den Teilen entstehen.
type GebauteTabelle<'a> = (
    AuswahlId,
    &'a str,
    Vec<Zeile<'a>>,
    Option<OffeneSpalten<'a>>,
);

/// Ein gelesener Katalog: die gebaute Tabelle und ihre Spalten, die Tabellen sind; sie
/// werden verkettet, wenn alle Tabellen angelegt sind.
type GelesenerKatalog<'a> = (GebauteTabelle<'a>, Vec<OffeneKette<'a>>);

/// Eine Spalte einer Tabelle, die selbst eine Tabelle ist (`variants Ausführung: Form`):
/// Ihre Zellen nennen Zeilen der inneren Tabelle.
struct OffeneKette<'a> {
    /// Die Stelle der Spalte im Kopf, ab 0, unter allen Spalten.
    stelle: usize,
    /// Der Name der inneren Tabelle, wie er im Kopf steht; bei einem Skizzenplatz dessen Name.
    innen: &'a str,
    /// Bei einem Skizzenplatz (`sketch Profil "…"`) der Rest des Eintrags (die Beschreibung);
    /// ihre Zellen nennen dann Skizzen statt Zeilen.
    platz: Option<&'a str>,
    /// Je gute Zeile der äußeren Tabelle die Zelle dieser Spalte.
    zellen: Vec<&'a str>,
}

/// Legt einen Skizzenplatz an: Jede Zelle nennt eine Skizze der Datei; der Name des Platzes
/// darf nicht der einer Skizze oder Größe sein.
fn lege_skizzenplatz_an<'a>(
    auswahl: AuswahlId,
    platz: &OffeneKette<'a>,
    beschreibung: &str,
    bauer: &mut ModellBauer,
) -> Result<(), Roh<'a>> {
    let tabelle = bauer
        .auswahl_von(auswahl)
        .map(|a| a.name().to_owned())
        .unwrap_or_default();
    if bauer.groesse_id(platz.innen).is_some()
        || bauer.groesse_id(&format!("{}.area", platz.innen)).is_some()
    {
        return Err(roh(
            platz.innen,
            LeseUrsache::SkizzenplatzNameBelegt {
                platz: platz.innen.to_owned(),
            },
        ));
    }
    let mut skizzen = Vec::with_capacity(platz.zellen.len());
    for zelle in &platz.zellen {
        let skizze = zelle.trim();
        if bauer.groesse_id(&format!("{skizze}.area")).is_none() {
            return Err(roh(
                zelle,
                LeseUrsache::ZelleOhneSkizze {
                    zelle: skizze.to_owned(),
                    platz: platz.innen.to_owned(),
                    tabelle,
                },
            ));
        }
        skizzen.push(skizze.to_owned());
    }
    let beschreibung = beschreibung.trim().trim_matches('"');
    bauer.skizzenplatz(auswahl, platz.innen, beschreibung, platz.stelle, skizzen);
    Ok(())
}

/// Macht eine gelesene Tabellenspalte zur Kette: Jede Zelle muss eine Zeile der inneren
/// Tabelle nennen. Fehlt die innere Tabelle (sie hat dann ihren eigenen Fehler), bleibt
/// die Spalte ohne Wirkung.
fn verkette<'a>(
    aussen: AuswahlId,
    kette: &OffeneKette<'a>,
    bauer: &mut ModellBauer,
) -> Result<(), Roh<'a>> {
    let Some(innen) = bauer.auswahl_id(&gefaltet(kette.innen)) else {
        return Ok(());
    };
    let Some(tabelle) = bauer.auswahl_von(innen) else {
        return Ok(());
    };
    let mut zeilen = Vec::with_capacity(kette.zellen.len());
    for zelle in &kette.zellen {
        let name = zeilenname(zelle)?;
        let gesucht = gefaltet(name.name);
        let Some(nummer) = tabelle.zeilen().iter().position(|z| **z == *gesucht) else {
            return Err(roh(
                name.stueck,
                LeseUrsache::UnbekannteAuswahlzeile {
                    auswahl: tabelle.name().to_owned(),
                    zeile: gesucht.into_owned(),
                },
            ));
        };
        zeilen.push(nummer);
    }
    bauer
        .kette(aussen, innen, kette.stelle, zeilen)
        .map_err(|f| roh(kette.innen, f))
}

/// Die Spalten einer Tabelle mit Formeln: Ihre Auswahl ist angelegt, ihre Spalten
/// entstehen, wenn alle Größen bekannt sind ([`spalten_mit_formeln`]).
struct OffeneSpalten<'a> {
    /// Je Spalte die Größe und die Einheit im Kopf.
    spalten: Vec<(GroesseId, Option<&'a str>)>,
    /// Je Zeile ihre Zellen.
    zellen: Vec<Vec<Zellwert<'a>>>,
}

/// Eine Zahlenzelle einer Spalte mit Formeln als Ausdruck, so wie sie dasteht: mit eigener
/// Einheit oder der des Kopfs als Zahl mit Einheit, sonst als blanke Zahl `wert` (in der
/// Einheit der Spaltengröße).
fn zahl_der_zelle(wert: f64, text: &str, kopfeinheit: Option<&str>) -> Ausdruck {
    let mit_einheit = match (crate::wertangabe::teile(text), kopfeinheit) {
        ((_, Some(_)), _) => Some(text.to_owned()),
        ((zahl, None), Some(einheit)) => Some(format!("{}[{einheit}]", zahl.trim())),
        ((_, None), None) => None,
    };
    mit_einheit
        .and_then(|t| ausdruck::lies(&t, &|_| None).ok())
        .unwrap_or(Ausdruck::Zahl(wert))
}

/// Gibt einer Tabelle mit Formeln ihre Spalten: Eine Spalte nur aus Zahlen bleibt eine
/// Spalte von Zahlen, eine mit einer Formel wird ein Fallblock
/// ([`ModellBauer::spalten_zu_auswahl`]). Eine Formel, die sich nicht lesen lässt, ist ein
/// Fehler an ihrer Zelle; die Tabelle behält dann nur ihre Zeilen.
#[expect(
    clippy::too_many_lines,
    reason = "Zahlen-, Formel- und freie Spalten einer Tabelle in einem Gang"
)]
fn spalten_mit_formeln<'a>(
    id: AuswahlId,
    name: &'a str,
    fundort: &Fundort,
    offen: &OffeneSpalten<'a>,
    bauer: &mut ModellBauer,
    sammler: &mut Sammler<'_, '_>,
) -> Result<(), Abbruch> {
    let mut inhalte = Vec::with_capacity(offen.spalten.len());
    let mut streuungen: Vec<(GroesseId, Vec<Option<Streuart>>)> = Vec::new();
    let mut freigaben: Vec<(GroesseId, Vec<Option<Freigabe>>)> = Vec::new();
    let mut nennwerte_spalten: Vec<(GroesseId, Vec<Option<f64>>)> = Vec::new();
    let mut lesbar = true;
    for (k, (groesse, kopfeinheit)) in offen.spalten.iter().enumerate() {
        let zellen = offen.zellen.iter().filter_map(|z| z.get(k));
        if offen
            .zellen
            .iter()
            .all(|z| matches!(z.get(k), Some(Zellwert::Zahl(..) | Zellwert::Streuend(..))))
        {
            let mut streuung = Vec::new();
            let werte = zellen
                .map(|z| match z {
                    Zellwert::Zahl(x, _) => {
                        streuung.push(None);
                        *x
                    }
                    Zellwert::Streuend(x, art, _) => {
                        streuung.push(Some(*art));
                        *x
                    }
                    Zellwert::Formel(_) | Zellwert::Zeile(_) | Zellwert::Frei(_) => f64::NAN,
                })
                .collect();
            if streuung.iter().any(Option::is_some) {
                streuungen.push((*groesse, streuung));
            }
            inhalte.push((*groesse, crate::modell::Spalteninhalt::Werte(werte)));
            continue;
        }
        let mut formeln: Vec<Option<Ausdruck>> = Vec::with_capacity(offen.zellen.len());
        let mut frei: Vec<Option<Freigabe>> = Vec::with_capacity(offen.zellen.len());
        // Streuende Zellen sind in einer Spalte mit freien Zellen erlaubt, solange keine
        // Formel dabei ist: Dann ist die Zelle eine Zahl mit Abweichung, wie sonst auch.
        let mit_formel = offen
            .zellen
            .iter()
            .any(|z| matches!(z.get(k), Some(Zellwert::Formel(_) | Zellwert::Zeile(_))));
        let mut streuung: Vec<Option<Streuart>> = Vec::with_capacity(offen.zellen.len());
        let mut nennwerte: Vec<Option<f64>> = Vec::with_capacity(offen.zellen.len());
        for zelle in zellen {
            streuung.push(None);
            nennwerte.push(None);
            if let Zellwert::Frei(text) = zelle {
                formeln.push(None);
                frei.push(lies_freigabe(text, *groesse, *kopfeinheit, bauer).and_then(Result::ok));
                continue;
            }
            frei.push(None);
            // Eine Zahl bleibt, wie sie dasteht; ohne eigene Einheit trägt sie die des
            // Kopfs, ohne beide gilt sie gegenüber der Spaltengröße in deren Einheit.
            let gelesen = match zelle {
                Zellwert::Zahl(x, text) => Ok(zahl_der_zelle(*x, text, *kopfeinheit)),
                Zellwert::Streuend(x, art, text) if !mit_formel => {
                    if let Some(a) = streuung.last_mut() {
                        *a = Some(*art);
                    }
                    if let Some(n) = nennwerte.last_mut() {
                        *n = Some(*x);
                    }
                    Ok(zahl_der_zelle(*x, text, *kopfeinheit))
                }
                Zellwert::Streuend(x, _, text) => {
                    lesbar = false;
                    sammler.melde(roh(
                        text,
                        LeseUrsache::StreuungInFormelspalte {
                            zelle: (*text).to_owned(),
                            groesse: bauer
                                .groesse_von(*groesse)
                                .map(|g| g.name().to_owned())
                                .unwrap_or_default(),
                        },
                    ))?;
                    Ok(Ausdruck::Zahl(*x))
                }
                Zellwert::Formel(text) | Zellwert::Zeile(text) => {
                    formel(&|n| bauer.groesse_id(n), text, Seite::Rechts)
                }
                Zellwert::Frei(_) => continue,
            };
            match gelesen {
                Ok(f) => formeln.push(Some(f)),
                Err(fehler) => {
                    lesbar = false;
                    sammler.melde(fehler)?;
                }
            }
        }
        if frei.iter().any(Option::is_some) {
            if streuung.iter().any(Option::is_some) {
                streuungen.push((*groesse, streuung));
                nennwerte_spalten.push((*groesse, nennwerte));
            }
            freigaben.push((*groesse, frei));
            inhalte.push((*groesse, crate::modell::Spalteninhalt::MitLuecken(formeln)));
        } else {
            let formeln = formeln.into_iter().flatten().collect();
            inhalte.push((*groesse, crate::modell::Spalteninhalt::Formeln(formeln)));
        }
    }
    if !lesbar {
        return Ok(());
    }
    let einheiten = offen
        .spalten
        .iter()
        .map(|(_, e)| e.map(std::sync::Arc::from))
        .collect();
    match bauer.spalten_zu_auswahl(id, inhalte, einheiten) {
        Ok(()) => {
            for (groesse, streuung) in streuungen {
                if let Err(fehler) = bauer.katalog_streuung(id, groesse, streuung) {
                    return sammler.melde(roh(name, fehler));
                }
            }
            for (groesse, nenn) in nennwerte_spalten {
                if let Err(fehler) = bauer.katalog_nennwerte(id, groesse, nenn) {
                    return sammler.melde(roh(name, fehler));
                }
            }
            for (groesse, frei) in freigaben {
                if let Err(fehler) = bauer.katalog_freigaben(id, groesse, frei) {
                    return sammler.melde(roh(name, fehler));
                }
            }
            let bloecke: Vec<BlockId> = bauer
                .katalog_spalten(id)
                .map(|s| s.iter().map(|(_, b)| *b).collect())
                .unwrap_or_default();
            for block in bloecke {
                bauer.fundort(Element::Block(block), fundort.clone());
            }
            Ok(())
        }
        Err(fehler) => sammler.melde(roh(name, fehler)),
    }
}

/// Liest eine Tabelle: den Kopf `Name: spalte, ...` (oder nur `Name`) und ihre Zeilen
/// `zeile: wert, ...` (ohne Spalten nur `zeile`).
///
/// Eine Zeile, die nicht lesbar ist (Name, Werte, Zahl der Werte, doppelt), kommt mit
/// genau einem Fehler nach `zeilenfehler` und zählt nicht; die Tabelle besteht aus den
/// übrigen. `Ok(None)`, wenn so keine Zeile bleibt: Dann fehlt die Tabelle, ohne weiteren
/// Fehler.
#[expect(
    clippy::too_many_lines,
    reason = "Kopf, Zeilen und Fehler einer Tabelle in einem Gang"
)]
fn lies_katalog<'a>(
    kopf: &'a str,
    reihen: &[Zeile<'a>],
    tabellen: &HashSet<String>,
    bauer: &mut ModellBauer,
    zeilenfehler: &mut Vec<(Roh<'a>, Option<String>)>,
) -> Result<Option<GelesenerKatalog<'a>>, Roh<'a>> {
    let (name, text) = tabellenkopf(kopf);
    let text = text.unwrap_or_default();
    // Je Spalte des Kopfs: eine Größe oder (`None`) eine andere Tabelle.
    let mut spalten: Vec<Option<Kopfspalte<'a>>> = Vec::new();
    let mut tabellenspalten = Vec::new();
    for (stelle, eintrag) in kopfeintraege(text).into_iter().enumerate() {
        if let Some((platz, beschreibung)) = skizzenplatz(eintrag) {
            spalten.push(None);
            tabellenspalten.push((stelle, platz, Some(beschreibung)));
            continue;
        }
        let (groesse, einheit) = tabellenspalte(eintrag);
        if einheit.is_none()
            && bauer.groesse_id(groesse).is_none()
            && tabellen.contains(gefaltet(groesse).as_ref())
        {
            spalten.push(None);
            tabellenspalten.push((stelle, groesse, None));
            continue;
        }
        let id = bauer.groesse_id(groesse).ok_or_else(|| {
            roh(
                groesse,
                LeseUrsache::UnbekannteGroesse {
                    name: groesse.to_owned(),
                },
            )
        })?;
        if let Some(einheit) = einheit {
            // Die Einheit im Kopf muss zur Größe passen.
            let g = bauer.groesse_von(id).ok_or_else(|| {
                roh(
                    groesse,
                    LeseUrsache::UnbekannteGroesse {
                        name: groesse.to_owned(),
                    },
                )
            })?;
            crate::wertangabe::umgerechnet(1.0, einheit, g).map_err(|f| {
                roh(
                    einheit,
                    LeseUrsache::Wert {
                        groesse: g.name().to_owned(),
                        fehler: Box::new(f),
                    },
                )
            })?;
        }
        spalten.push(Some(Kopfspalte {
            groesse: id,
            einheit,
        }));
    }
    let katalog = gefaltet(name);
    let mut eintraege_: Vec<(String, Vec<Zellwert<'a>>)> = Vec::with_capacity(reihen.len());
    let mut gute = Vec::with_capacity(reihen.len());
    // Die Namen der guten Zeilen: Eine doppelte findet sich ohne Suche durch alle.
    let mut namen: HashSet<String> = HashSet::with_capacity(reihen.len());
    for reihe in reihen {
        // Der Name, den die Zeile wohl tragen sollte: Wer ihn wählt, meldet eine Folge.
        let gemeint = gefaltet(zeilenname::ohne_anfuehrungszeichen(
            tabellenzeile(reihe.ganz).0,
        ))
        .into_owned();
        let gelesen = lies_katalogzeile(reihe, &katalog, &spalten, bauer).and_then(|(z, werte)| {
            let gefalteter = gefaltet(z.name);
            if namen.contains(gefalteter.as_ref()) {
                return Err(roh(
                    z.stueck,
                    ModellFehler::DoppelteZeile {
                        auswahl: katalog.clone().into_owned(),
                        zeile: gefalteter.into_owned(),
                    },
                ));
            }
            Ok((gefalteter.into_owned(), werte))
        });
        match gelesen {
            Ok(eintrag) => {
                namen.insert(eintrag.0.clone());
                eintraege_.push(eintrag);
                gute.push(*reihe);
            }
            Err(fehler) => zeilenfehler.push((fehler, Some(gemeint))),
        }
    }
    if eintraege_.is_empty() && !zeilenfehler.is_empty() {
        return Ok(None);
    }
    // Was bleibt, gehört zum Kopf: doppelte Spalte, keine Zeile.
    let stueck = |fehler: &ModellFehler| -> &'a str {
        match fehler {
            ModellFehler::DoppelteKatalogspalte { groesse, .. } => {
                eintrag_in(text, groesse, 1).unwrap_or(name)
            }
            ModellFehler::GroesseSchonSpalte { groesse, .. } => {
                eintrag_in(text, groesse, 0).unwrap_or(name)
            }
            _ => name,
        }
    };
    let (eintraege_, ketten) = trenne_ketten(eintraege_, &tabellenspalten);
    let groessen: Vec<Kopfspalte<'a>> = spalten.into_iter().flatten().collect();
    baue_tabelle(name, gute, &groessen, eintraege_, bauer)
        .map_err(|f| roh(stueck(&f), f))
        .map(|t| Some((t, ketten)))
}

/// Die Zellen der Tabellenspalten (an `tabellenspalten`: Stelle und Name der inneren
/// Tabelle) gehen in ihre Ketten; der Rest jeder Zeile baut die Tabelle.
fn trenne_ketten<'a>(
    eintraege_: Vec<(String, Vec<Zellwert<'a>>)>,
    tabellenspalten: &[(usize, &'a str, Option<&'a str>)],
) -> (Vec<(String, Vec<Zellwert<'a>>)>, Vec<OffeneKette<'a>>) {
    let mut ketten: Vec<OffeneKette<'a>> = tabellenspalten
        .iter()
        .map(|&(stelle, innen, platz)| OffeneKette {
            stelle,
            innen,
            platz,
            zellen: Vec::with_capacity(eintraege_.len()),
        })
        .collect();
    let eintraege_ = eintraege_
        .into_iter()
        .map(|(n, zellen)| {
            let mut werte = Vec::with_capacity(zellen.len());
            for (stelle, zelle) in zellen.into_iter().enumerate() {
                match zelle {
                    Zellwert::Zeile(text) => {
                        if let Some(k) = ketten.iter_mut().find(|k| k.stelle == stelle) {
                            k.zellen.push(text);
                        }
                    }
                    andere => werte.push(andere),
                }
            }
            (n, werte)
        })
        .collect();
    (eintraege_, ketten)
}

/// Legt eine gelesene Tabelle an: ohne Spalten oder mit einer Formel nur ihre Auswahl
/// (die Spalten mit Formeln folgen nach den Teilen), sonst den Katalog aus Zahlen.
fn baue_tabelle<'a>(
    name: &'a str,
    gute: Vec<Zeile<'a>>,
    spalten: &[Kopfspalte<'a>],
    eintraege_: Vec<(String, Vec<Zellwert<'a>>)>,
    bauer: &mut ModellBauer,
) -> Result<GebauteTabelle<'a>, ModellFehler> {
    let mit_formeln = eintraege_.iter().any(|(_, z)| {
        z.iter()
            .any(|z| matches!(z, Zellwert::Formel(_) | Zellwert::Frei(_)))
    });
    if spalten.is_empty() || mit_formeln {
        let (namen, zellen): (Vec<String>, Vec<Vec<Zellwert<'a>>>) = eintraege_.into_iter().unzip();
        let id = bauer.auswahl(name, namen)?;
        let offen = mit_formeln.then(|| OffeneSpalten {
            spalten: spalten.iter().map(|s| (s.groesse, s.einheit)).collect(),
            zellen,
        });
        return Ok((id, name, gute, offen));
    }
    let ids: Vec<GroesseId> = spalten.iter().map(|s| s.groesse).collect();
    let einheiten = spalten
        .iter()
        .map(|s| s.einheit.map(std::sync::Arc::from))
        .collect();
    let mut streuungen: Vec<Vec<Option<Streuart>>> = vec![Vec::new(); ids.len()];
    let zeilen: Vec<(String, Vec<f64>)> = eintraege_
        .into_iter()
        .map(|(n, z)| {
            let werte = z
                .into_iter()
                .enumerate()
                .map(|(k, z)| {
                    let (x, art) = match z {
                        Zellwert::Zahl(x, _) => (x, None),
                        Zellwert::Streuend(x, art, _) => (x, Some(art)),
                        Zellwert::Formel(_) | Zellwert::Zeile(_) | Zellwert::Frei(_) => {
                            (f64::NAN, None)
                        }
                    };
                    if let Some(spalte) = streuungen.get_mut(k) {
                        spalte.push(art);
                    }
                    x
                })
                .collect();
            (n, werte)
        })
        .collect();
    let id = bauer.katalog_mit_einheiten(name, &ids, einheiten, &zeilen)?;
    for (g, streuung) in ids.iter().zip(streuungen) {
        if streuung.iter().any(Option::is_some) {
            bauer.katalog_streuung(id, *g, streuung)?;
        }
    }
    Ok((id, name, gute, None))
}

/// Die Stellen einer gelesenen Tabelle: die Spalten des Kopfs und je Zeile Name und Werte.
fn katalogstellen(kopf: &str, reihen: &[Zeile<'_>], sammler: &Sammler<'_, '_>) -> Katalogstellen {
    let stelle = |stueck: &str| sammler.karten.stelle(stueck);
    Katalogstellen {
        spalten: tabellenkopf(kopf)
            .1
            .map(|spalten| {
                kopfeintraege(spalten)
                    .into_iter()
                    .map(|e| stelle(tabellenspalte(e).0))
                    .collect()
            })
            .unwrap_or_default(),
        zeilen: reihen
            .iter()
            .map(|reihe| tabellenzeile(reihe.ganz))
            .map(|(name, werte)| Katalogzeilenstellen {
                name: stelle(name),
                werte: werte
                    .map(|w| zellen_von(w).map(stelle).collect())
                    .unwrap_or_default(),
            })
            .collect(),
    }
}

/// Ob eine Zeile mit diesem ersten Wort ein Stützpunkt `<stelle>: <wert>` ist: Sie beginnt
/// mit einer Ziffer, einem Vorzeichen oder einem Punkt.
pub(crate) fn ist_stuetzpunkt(wort: &str) -> bool {
    wort.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '+' | '.'))
}

/// Eine Zahl eines Stützpunkts: zuerst als einfache Zahl, sonst wie ein Wert in einem Punkt
/// (etwa `1e-3`, `2*pi`).
fn stuetzwert(text: &str, seite: Seite) -> Result<f64, Roh<'_>> {
    match text.trim().parse::<f64>() {
        Ok(zahl) if zahl.is_finite() => Ok(zahl),
        Ok(_) | Err(_) => stufenwert(text, seite),
    }
}

/// Liest eine Kennlinie: den Kopf `Name: y over x` und die Stützpunktzeilen. Gibt den
/// Namen und die Kennlinie.
fn lies_kennlinie<'a>(
    kopf: &'a str,
    zeilen: &[Zeile<'a>],
    finde: &dyn Fn(&str) -> Option<GroesseId>,
) -> Result<(&'a str, Kennlinie), Roh<'a>> {
    let (name, rest) = name_und_rest(kopf).an(kopf)?;
    let (y, x) = ueberkopf(rest, rest, finde)?;
    let mut punkte = Vec::with_capacity(zeilen.len());
    for zeile in zeilen {
        let (wort, rest) = (zeile.wort, zeile.rest);
        // `0.01: 120` oder `0.01 : 120`: Der Doppelpunkt hängt am Wort oder steht im Rest.
        let (x_text, y_text) = match wort.split_once(':') {
            Some((x_text, nach)) => {
                if !nach.is_empty() && !rest.is_empty() {
                    return Err(roh(
                        rest,
                        LeseUrsache::UnerwarteterText {
                            text: rest.to_owned(),
                        },
                    ));
                }
                (x_text, if nach.is_empty() { rest } else { nach })
            }
            None => (
                wort,
                rest.trim_start()
                    .strip_prefix(':')
                    .ok_or_else(|| roh(zeile.ganz, LeseUrsache::DoppelpunktFehlt))?,
            ),
        };
        punkte.push((
            stuetzwert(x_text, Seite::Links)?,
            stuetzwert(y_text, Seite::Rechts)?,
        ));
    }
    let kennlinie = Kennlinie::neu(y, x, &punkte).map_err(|fehler| {
        let stueck = match fehler {
            KennlinieFehler::NichtSteigend { punkt, .. }
            | KennlinieFehler::NichtEndlich { punkt } => zeilen.get(punkt).map(|z| z.ganz),
            KennlinieFehler::ZuWenigPunkte { .. } => None,
        };
        roh(stueck.unwrap_or(name), LeseUrsache::Kennlinie(fehler))
    })?;
    Ok((name, kennlinie))
}

/// Art eines Blocks mit Fallzeilen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Blockart {
    /// `cases`: Zeilen `if` und `else`.
    Faelle,
    /// `steps`: Zeilen `upto` und `else`.
    Stufen,
}

/// Eine Zeile unter einem Fallblock, nach ihrem ersten Wort.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fallzeile {
    Wenn,
    Bis,
    Je,
    Sonst,
}

impl Fallzeile {
    /// Art der Zeile nach dem ersten Wort; `else` darf den Doppelpunkt direkt tragen.
    pub(crate) fn von(wort: &str) -> Option<Self> {
        // `per` und `else` dürfen den Doppelpunkt direkt tragen.
        let (kopf, doppelpunkt) = match wort.split_once(':') {
            Some((kopf, _)) => (kopf, true),
            None => (wort, false),
        };
        match (kopf, doppelpunkt) {
            ("if", false) => Some(Self::Wenn),
            ("upto", false) => Some(Self::Bis),
            ("per", _) => Some(Self::Je),
            ("else", _) => Some(Self::Sonst),
            _ => None,
        }
    }

    pub(crate) fn passt_zu(self, art: Blockart) -> bool {
        match (self, art) {
            (Self::Sonst, _)
            | (Self::Wenn, Blockart::Faelle)
            | (Self::Bis | Self::Je, Blockart::Stufen) => true,
            (Self::Wenn, Blockart::Stufen) | (Self::Bis | Self::Je, Blockart::Faelle) => false,
        }
    }
}

/// Namen, die Fallzeilen kennen: Größen und Auswahlen.
pub(crate) struct Namen<'a> {
    /// Kennung einer Größe nach Namen.
    pub(crate) groesse: &'a dyn Fn(&str) -> Option<GroesseId>,
    /// Kennung und Auswahl nach Namen.
    pub(crate) auswahl: &'a dyn Fn(&str) -> Option<(AuswahlId, Auswahl)>,
}

/// Liest einen Fallblock oder eine Stufentabelle: die Kopfzeile und die Fallzeilen. Gibt
/// Name und Fälle zurück.
pub(crate) fn lies_fallblock<'a>(
    art: Blockart,
    kopf: &Zeile<'a>,
    zeilen: &[Zeile<'a>],
    namen: &Namen<'_>,
) -> Result<(&'a str, Faelle), Roh<'a>> {
    let (name, rest) = name_und_rest(kopf.rest).an(kopf.rest)?;
    let faelle = match art {
        Blockart::Faelle => {
            if !rest.is_empty() {
                return Err(roh(
                    rest,
                    LeseUrsache::UnerwarteterText {
                        text: rest.to_owned(),
                    },
                ));
            }
            faelle_aus_zeilen(name, zeilen, namen)?
        }
        Blockart::Stufen => lies_stufen(name, rest, kopf, zeilen, namen)?,
    };
    Ok((name, faelle))
}

/// Ein Fehler beim Bilden der Fälle an seinem Stück: der Name des Blocks oder die
/// Fallzeile.
fn fallfehler<'a>(name: &'a str, zeilen: &[Zeile<'a>], fehler: FallFehler) -> Roh<'a> {
    let zeile = |fall: usize| zeilen.get(fall).map_or(name, |z| z.ganz);
    match fehler {
        FallFehler::Leer => roh(
            name,
            LeseUrsache::FallblockLeer {
                name: name.to_owned(),
            },
        ),
        FallFehler::SonstNichtZuletzt { fall } => roh(
            zeilen.get(fall).map_or(name, |z| z.wort),
            LeseUrsache::SonstNichtZuletzt,
        ),
        FallFehler::BedingungLeer { fall } => roh(
            zeile(fall),
            LeseUrsache::BedingungUnlesbar {
                text: String::new(),
            },
        ),
    }
}

/// Die Zeilen `if` und `else` eines Fallblocks.
fn faelle_aus_zeilen<'a>(
    name: &'a str,
    zeilen: &[Zeile<'a>],
    namen: &Namen<'_>,
) -> Result<Faelle, Roh<'a>> {
    let mut faelle = Vec::with_capacity(zeilen.len());
    let mut sonst_in: Option<&'a str> = None;
    for zeile in zeilen {
        if let Some(s) = sonst_in {
            return Err(roh(s, LeseUrsache::SonstNichtZuletzt));
        }
        let fall = match Fallzeile::von(zeile.wort) {
            Some(Fallzeile::Sonst) => {
                sonst_in = Some(zeile.wort);
                sonst_fall(zeile, namen.groesse)?
            }
            Some(Fallzeile::Wenn) => wenn_fall(zeile, namen)?,
            Some(Fallzeile::Bis | Fallzeile::Je) | None => {
                return Err(roh(
                    zeile.wort,
                    LeseUrsache::FallzeileOhneBlock {
                        wort: zeile.wort.to_owned(),
                    },
                ));
            }
        };
        faelle.push(fall);
    }
    Faelle::neu(faelle).map_err(|f| fallfehler(name, zeilen, f))
}

/// Text nach einem Schlüsselwort, das den Doppelpunkt direkt tragen darf (`else:`, `per:`).
fn nach_doppelpunkt<'a>(zeile: &Zeile<'a>, schluessel: &str) -> Result<&'a str, Roh<'a>> {
    zeile
        .ganz
        .strip_prefix(schluessel)
        .and_then(|t| t.trim_start().strip_prefix(':'))
        .ok_or_else(|| roh(zeile.ganz, LeseUrsache::DoppelpunktFehlt))
}

/// Spalten einer Stufentabelle `per Auswahl`: die Auswahl, je Spalte die Zeile der Auswahl
/// und ihr Name.
type Spaltenkopf = (AuswahlId, Vec<usize>, Vec<String>);

/// Liest eine Stufentabelle: Kopf `goal over größe` oder `goal over größe per Auswahl`,
/// bei Spalten zuerst die Zeile `per:`, dann Zeilen `upto` mit steigenden Grenzen und
/// höchstens zuletzt `else`.
fn lies_stufen<'a>(
    name: &'a str,
    kopf: &'a str,
    kopfzeile: &Zeile<'a>,
    zeilen: &[Zeile<'a>],
    namen: &Namen<'_>,
) -> Result<Faelle, Roh<'a>> {
    let (ziel, ueber, je) = stufenkopf(kopf, namen)?;
    let mut erste = 0;
    let spalten: Option<Spaltenkopf> = match je {
        None => None,
        Some((auswahl_stueck, auswahl, a)) => {
            let je_zeile = zeilen
                .first()
                .filter(|z| Fallzeile::von(z.wort) == Some(Fallzeile::Je));
            let Some(je_zeile) = je_zeile else {
                let stueck = zeilen.first().map_or(kopfzeile.ganz, |z| z.ganz);
                return Err(roh(
                    stueck,
                    LeseUrsache::JeZeileFehlt {
                        auswahl: auswahl_stueck.to_owned(),
                    },
                ));
            };
            erste = 1;
            let text = nach_doppelpunkt(je_zeile, "per")?;
            Some(spaltenkopf(text, auswahl, auswahl_stueck, &a)?)
        }
    };
    let spaltenzahl = spalten.as_ref().map_or(1, |(_, z, _)| z.len());
    let mut stufen = Vec::with_capacity(zeilen.len());
    let mut zeilennamen = Vec::with_capacity(zeilen.len());
    let mut sonst_in: Option<&'a str> = None;
    let mut letzte_grenze: Option<f64> = None;
    for zeile in zeilen.iter().skip(erste) {
        if let Some(s) = sonst_in {
            return Err(roh(s, LeseUrsache::SonstNichtZuletzt));
        }
        let (zeilenname, stufe) = match Fallzeile::von(zeile.wort) {
            Some(Fallzeile::Sonst) => {
                sonst_in = Some(zeile.wort);
                let werte = nach_doppelpunkt(zeile, "else")?;
                (
                    "else".to_owned(),
                    Stufe {
                        grenze: Stufengrenze::Sonst,
                        werte: stufenwerte(werte, spaltenzahl, spalten.is_some())?,
                    },
                )
            }
            Some(Fallzeile::Bis) => {
                bis_stufe(zeile, spaltenzahl, spalten.is_some(), &mut letzte_grenze)?
            }
            Some(Fallzeile::Wenn | Fallzeile::Je) | None => {
                return Err(roh(
                    zeile.wort,
                    LeseUrsache::FallzeileOhneBlock {
                        wort: zeile.wort.to_owned(),
                    },
                ));
            }
        };
        zeilennamen.push(zeilenname);
        stufen.push(stufe);
    }
    let (spalten, spaltennamen) = match spalten {
        Some((auswahl, zeilen, namen)) => (Some(Stufenspalten { auswahl, zeilen }), namen),
        None => (None, Vec::new()),
    };
    Faelle::aus_stufen(
        Stufentabelle::neu(ziel, ueber, spalten, stufen),
        &zeilennamen,
        &spaltennamen,
    )
    .map_err(|f| fallfehler(name, zeilen.get(erste..).unwrap_or_default(), f))
}

/// Die Spalten der Zeile `per:`: genau die Zeilen der Auswahl, jede einmal.
fn spaltenkopf<'a>(
    text: &'a str,
    auswahl: AuswahlId,
    auswahl_name: &str,
    a: &Auswahl,
) -> Result<Spaltenkopf, Roh<'a>> {
    let ungleich = |stueck: &'a str| {
        roh(
            stueck,
            LeseUrsache::SpaltenUngleichAuswahl {
                auswahl: auswahl_name.to_owned(),
                spalten: text.trim().to_owned(),
            },
        )
    };
    let mut zeilen = Vec::with_capacity(a.zeilen().len());
    let mut namen = Vec::with_capacity(a.zeilen().len());
    for spalte in teile(text, ',').map(str::trim) {
        let zeile = zeile_von(a, auswahl_name, spalte)?;
        if zeilen.contains(&zeile) {
            return Err(ungleich(spalte));
        }
        zeilen.push(zeile);
        namen.push(a.zeilenname(zeile).unwrap_or_default().to_owned());
    }
    if zeilen.len() != a.zeilen().len() {
        return Err(ungleich(text.trim()));
    }
    Ok((auswahl, zeilen, namen))
}

/// Die Werte einer Zeile einer Stufentabelle: mit Spalten durch Komma getrennt, je Spalte
/// einer; ohne Spalten genau einer.
fn stufenwerte(
    text: &str,
    spaltenzahl: usize,
    mit_spalten: bool,
) -> Result<Vec<Ausdruck>, Roh<'_>> {
    if !mit_spalten {
        return Ok(vec![Ausdruck::Zahl(stufenwert(text, Seite::Rechts)?)]);
    }
    let werte = text
        .split(',')
        .map(|w| stufenwert(w, Seite::Rechts).map(Ausdruck::Zahl))
        .collect::<Result<Vec<_>, _>>()?;
    if werte.len() != spaltenzahl {
        return Err(roh(
            text.trim(),
            LeseUrsache::StufenzeileUnvollstaendig {
                erwartet: spaltenzahl,
                gelesen: werte.len(),
            },
        ));
    }
    Ok(werte)
}

/// Zeile `upto grenze: werte` einer Stufentabelle; die Grenzen steigen.
fn bis_stufe<'a>(
    zeile: &Zeile<'a>,
    spaltenzahl: usize,
    mit_spalten: bool,
    letzte_grenze: &mut Option<f64>,
) -> Result<(String, Stufe), Roh<'a>> {
    let (grenze_text, wert_text) = zeile
        .rest
        .split_once(':')
        .ok_or_else(|| roh(zeile.ganz, LeseUrsache::DoppelpunktFehlt))?;
    let grenze = stufenwert(grenze_text, Seite::Links)?;
    if let Some(vorher) = *letzte_grenze
        && grenze <= vorher
    {
        return Err(roh(
            grenze_text.trim(),
            LeseUrsache::StufenNichtSteigend { grenze, vorher },
        ));
    }
    *letzte_grenze = Some(grenze);
    Ok((
        format!("upto {}", grenze_text.trim()),
        Stufe {
            grenze: Stufengrenze::Bis(grenze),
            werte: stufenwerte(wert_text, spaltenzahl, mit_spalten)?,
        },
    ))
}

/// Fall `else: gleichung`.
fn sonst_fall<'a>(
    zeile: &Zeile<'a>,
    finde: &dyn Fn(&str) -> Option<GroesseId>,
) -> Result<Fall, Roh<'a>> {
    let nach = nach_doppelpunkt(zeile, "else")?;
    let (links, rechts) = gleichung(nach, finde)?;
    Ok(Fall::neu("else", Bedingung::Sonst, links, rechts))
}

/// Fall `if bedingung: gleichung`.
fn wenn_fall<'a>(zeile: &Zeile<'a>, namen: &Namen<'_>) -> Result<Fall, Roh<'a>> {
    let (bedingung, nach) = teile_einmal(zeile.rest, ':')
        .ok_or_else(|| roh(zeile.ganz, LeseUrsache::DoppelpunktFehlt))?;
    let (vergleiche, ist) = lies_bedingung(bedingung, namen)?;
    let (links, rechts) = gleichung(nach, namen.groesse)?;
    let text = zeilenname::bedingung_geschrieben(bedingung);
    Ok(Fall::neu(
        format!("if {text}"),
        Bedingung::Wenn { vergleiche, ist },
        links,
        rechts,
    ))
}

/// Liest eine Kennlinie aus einem Text `curve Name: y over x` mit den Stützpunkten
/// darunter, einer je Zeile. `None`, wenn der Text nicht mit `curve` beginnt.
pub(crate) fn lies_kennlinie_text<'a>(
    text: &'a str,
    finde: &dyn Fn(&str) -> Option<GroesseId>,
) -> Result<Option<(&'a str, Kennlinie)>, LeseUrsache> {
    let zeilen = zerlege(text, Datei::HAUPT);
    let Some((kopf, punkte)) = zeilen.split_first() else {
        return Ok(None);
    };
    if kopf.wort != "curve" {
        return Ok(None);
    }
    if let Some(z) = punkte.iter().find(|z| !ist_stuetzpunkt(z.wort)) {
        return Err(LeseUrsache::UnerwarteterText {
            text: z.ganz.to_owned(),
        });
    }
    lies_kennlinie(kopf.rest, punkte, finde)
        .map(Some)
        .map_err(|r| r.ursache)
}

/// Liest einen Fallblock aus einem Text mit einer Zeile je Fall, etwa für einen
/// Zusatzblock. `None`, wenn die erste Zeile nicht mit `cases` oder `steps` beginnt.
///
/// # Errors
/// [`LeseUrsache`] wie beim Lesen eines Modells.
pub(crate) fn lies_fallblock_text<'a>(
    text: &'a str,
    namen: &Namen<'_>,
) -> Result<Option<(&'a str, Faelle)>, LeseUrsache> {
    let zeilen = zerlege(text, Datei::HAUPT);
    let Some((kopf, rest)) = zeilen.split_first() else {
        return Ok(None);
    };
    let art = match kopf.wort {
        "cases" => Blockart::Faelle,
        "steps" => Blockart::Stufen,
        _ => return Ok(None),
    };
    lies_fallblock(art, kopf, rest, namen)
        .map(Some)
        .map_err(|r| r.ursache)
}

/// Die Auswahl nach `per` einer Stufentabelle: Name, Kennung und Auswahl.
type Je<'a> = (&'a str, AuswahlId, Auswahl);

/// Kopf einer Stufentabelle `goal over groesse` oder `goal over groesse per Auswahl`:
/// die Kennungen beider Größen und die Auswahl der Spalten.
fn stufenkopf<'a>(
    text: &'a str,
    namen: &Namen<'_>,
) -> Result<(GroesseId, GroesseId, Option<Je<'a>>), Roh<'a>> {
    let woerter: Vec<&str> = text.split_whitespace().collect();
    let (vorn, je) = match woerter.as_slice() {
        [vorn @ .., je, auswahl] if *je == "per" => (vorn, Some(*auswahl)),
        vorn => (vorn, None),
    };
    let vorn = match (vorn.first(), vorn.last()) {
        (Some(a), Some(e)) => umfasst(text, a, e),
        _ => "",
    };
    let (ziel, ueber) = ueberkopf(vorn, text, namen.groesse)?;
    let je = match je {
        None => None,
        Some(name) => {
            let (kennung, auswahl) = (namen.auswahl)(name).ok_or_else(|| {
                roh(
                    name,
                    LeseUrsache::KeineAuswahl {
                        name: name.to_owned(),
                    },
                )
            })?;
            Some((name, kennung, auswahl))
        }
    };
    Ok((ziel, ueber, je))
}

/// Kopf `y over x` einer Stufentabelle oder Kennlinie: die Kennungen beider Größen.
/// `integer` ist der ganze Kopf für die Meldung.
fn ueberkopf<'a>(
    text: &'a str,
    ganz: &'a str,
    finde: &dyn Fn(&str) -> Option<GroesseId>,
) -> Result<(GroesseId, GroesseId), Roh<'a>> {
    let unlesbar = || {
        roh(
            ganz,
            LeseUrsache::StufenKopfUnlesbar {
                text: ganz.to_owned(),
            },
        )
    };
    let mut woerter = text.split_whitespace();
    let (Some(ziel), Some(ueber), Some(groesse), None) = (
        woerter.next(),
        woerter.next(),
        woerter.next(),
        woerter.next(),
    ) else {
        return Err(unlesbar());
    };
    if ueber != "over" {
        return Err(unlesbar());
    }
    let id = |name: &'a str| {
        finde(name).ok_or_else(|| {
            roh(
                name,
                LeseUrsache::UnbekannteGroesse {
                    name: name.to_owned(),
                },
            )
        })
    };
    Ok((id(ziel)?, id(groesse)?))
}

/// Eine Zahl oder ein konstanter Ausdruck einer Stufentabelle.
fn stufenwert(text: &str, seite: Seite) -> Result<f64, Roh<'_>> {
    ausdruck::lies_zahl(text).map_err(|fehler| roh(text, LeseUrsache::Formel { seite, fehler }))
}

/// Die Gleichung eines Falls.
fn gleichung<'a>(
    text: &'a str,
    finde: &dyn Fn(&str) -> Option<GroesseId>,
) -> Result<(Ausdruck, Ausdruck), Roh<'a>> {
    match lies_vergleich(text, finde)? {
        Some(Inhalt::Gleichung { links, rechts }) => Ok((links, rechts)),
        Some(
            Inhalt::Ungleichung { .. }
            | Inhalt::Abhaengigkeit { .. }
            | Inhalt::Richtung { .. }
            | Inhalt::Staerke { .. }
            | Inhalt::Faelle(_)
            | Inhalt::Kennlinie(_)
            | Inhalt::Katalogspalte { .. },
        )
        | None => Err(roh(
            text.trim(),
            LeseUrsache::FallOhneGleichung {
                text: text.trim().to_owned(),
            },
        )),
    }
}

/// Liest eine Bedingung: Vergleiche `<`, `<=`, `>`, `>=` und Wahlen `Auswahl is Zeile`,
/// mit `and` verbunden. Kein `=`, kein `or`, je Vergleich genau ein Zeichen.
fn lies_bedingung<'a>(
    text: &'a str,
    namen: &Namen<'_>,
) -> Result<(Vec<Fallvergleich>, Vec<Zeilenwahl>), Roh<'a>> {
    let woerter: Vec<&'a str> = woerter(text);
    let normal = woerter.join(" ");
    let unlesbar = |stueck: &'a str| {
        roh(
            stueck,
            LeseUrsache::BedingungUnlesbar {
                text: normal.clone(),
            },
        )
    };
    if let Some(oder) = woerter.iter().find(|w| **w == "or") {
        return Err(unlesbar(oder));
    }
    let mut vergleiche = Vec::new();
    let mut ist = Vec::new();
    for teil in woerter.split(|w| *w == "and") {
        let (Some(erstes), Some(letztes)) = (teil.first(), teil.last()) else {
            return Err(unlesbar(text.trim()));
        };
        let stueck = umfasst(text, erstes, letztes);
        if teil.contains(&"is") {
            let [auswahl, "is", zeile] = teil else {
                return Err(unlesbar(stueck));
            };
            let (kennung, a) = (namen.auswahl)(auswahl).ok_or_else(|| {
                roh(
                    auswahl,
                    LeseUrsache::KeineAuswahl {
                        name: (*auswahl).to_owned(),
                    },
                )
            })?;
            let nummer = zeile_von(&a, auswahl, zeile)?;
            ist.push(Zeilenwahl {
                auswahl: kennung,
                zeile: nummer,
            });
            continue;
        }
        let mut zeichen = oben(stueck).filter(|(_, z)| matches!(z, '<' | '>' | '='));
        let (Some((stelle, erstes)), weiter) = (zeichen.next(), zeichen.next()) else {
            return Err(unlesbar(stueck));
        };
        let (art, laenge) = match (erstes, weiter) {
            ('<', Some((s, '='))) if s == stelle + 1 => (Vergleichsart::KleinerGleich, 2),
            ('>', Some((s, '='))) if s == stelle + 1 => (Vergleichsart::GroesserGleich, 2),
            ('<', None) => (Vergleichsart::Kleiner, 1),
            ('>', None) => (Vergleichsart::Groesser, 1),
            _ => return Err(unlesbar(stueck)),
        };
        if laenge == 2 && zeichen.next().is_some() {
            return Err(unlesbar(stueck));
        }
        let links = stueck.get(..stelle).ok_or_else(|| unlesbar(stueck))?;
        let rechts = stueck
            .get(stelle + laenge..)
            .ok_or_else(|| unlesbar(stueck))?;
        vergleiche.push(Fallvergleich {
            links: formel(namen.groesse, links, Seite::Links)?,
            art,
            rechts: formel(namen.groesse, rechts, Seite::Rechts)?,
        });
    }
    Ok((vergleiche, ist))
}

/// Schneidet einen Kommentar ab. Ein `#` innerhalb von Anführungszeichen zählt nicht.
pub(crate) fn ohne_kommentar(zeile: &str) -> &str {
    let mut in_text = false;
    for (stelle, zeichen) in zeile.char_indices() {
        match zeichen {
            '"' => in_text = !in_text,
            '#' if !in_text => return zeile.get(..stelle).unwrap_or(zeile),
            _ => {}
        }
    }
    zeile
}

/// Erstes Wort und Rest (ohne führenden Leerraum).
pub(crate) fn erstes_wort(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    // Eine offene Klammer hält das Wort zusammen: `T(X, Time) [K]` beginnt mit `T(X, Time)`.
    let mut tiefe = 0_usize;
    for (i, z) in text.char_indices() {
        match z {
            '(' => tiefe += 1,
            ')' => tiefe = tiefe.saturating_sub(1),
            z if z.is_whitespace() && tiefe == 0 => {
                let (wort, rest) = text.split_at(i);
                return (wort, rest.trim_start());
            }
            _ => {}
        }
    }
    if tiefe == 0 {
        // Der leere Rest ist das Ende von `text`, damit er eine Stelle hat.
        return (text, text.get(text.len()..).unwrap_or_default());
    }
    match text.split_once(char::is_whitespace) {
        Some((wort, rest)) => (wort, rest.trim_start()),
        // Der leere Rest ist das Ende von `text`, damit er eine Stelle hat.
        None => (text, text.get(text.len()..).unwrap_or_default()),
    }
}

/// Rest nach dem Schlüsselwort, wenn `text` mit ihm als eigenem Wort beginnt.
fn nach_schluesselwort<'a>(text: &'a str, wort: &str) -> Option<&'a str> {
    let (erstes, rest) = erstes_wort(text);
    (erstes == wort).then_some(rest)
}

/// Die Stücke einer `quantity`-Zeile, an denen Fehler des Modells hängen.
pub(crate) struct Groessenteile<'a> {
    /// Der Name.
    pub(crate) name: &'a str,
    /// Bei einem Verlauf `w(x)`: der Name der Laufgröße und das ganze Stück `w(x)`.
    pub(crate) lauf: Option<(&'a str, &'a str)>,
    /// Der Bereich `von..bis`.
    bereich: Option<&'a str>,
    /// `integer` oder `from` mit der Liste.
    menge: Option<&'a str>,
    /// Die Formel der Kurzform `quantity A [m^2] = pi*d^2/4` (ohne `=`).
    pub(crate) formel: Option<&'a str>,
}

impl<'a> Groessenteile<'a> {
    /// Der Bereich `von..bis`, wie er dasteht.
    pub(crate) fn bereich(&self) -> Option<&'a str> {
        self.bereich
    }

    /// Das Stück, das ein Fehler beim Anlegen der Größe trifft.
    pub(crate) fn stueck_fuer(&self, fehler: &ModellFehler) -> &'a str {
        let stueck = match fehler {
            ModellFehler::GanzOhneBereich { .. }
            | ModellFehler::MengeLeer { .. }
            | ModellFehler::ListeNichtSteigend { .. }
            | ModellFehler::ListeAusserhalbBereich { .. } => self.menge,
            ModellFehler::BereichVerkehrt { .. } | ModellFehler::NichtEndlich => self.bereich,
            _ => None,
        };
        stueck.unwrap_or(self.name)
    }
}

/// Die Formel der Kurzform `quantity A [m^2] = Formel "…"` im Rest einer `quantity`-Zeile
/// (ohne `=` und Leerraum am Rand), auch wenn die Zeile sonst Fehler hat. `None` ohne.
pub(crate) fn formel_der_groessenzeile(rest: &str) -> Option<&str> {
    let ende = crate::mehrsprachig::anfang(rest).unwrap_or(rest.len());
    let vorn = rest.get(..ende)?;
    let nach_einheit = vorn.find(']')? + 1;
    let (_, formel) = vorn.get(nach_einheit..)?.split_once('=')?;
    let formel = formel.trim();
    (!formel.is_empty()).then_some(formel)
}

/// Liest den Rest einer `quantity`-Zeile.
pub(crate) fn lies_groesse(rest: &str) -> Result<Groesse, Roh<'_>> {
    lies_groesse_teile(rest).map(|(groesse, _)| groesse)
}

/// Name und `[Einheit]` einer Größenzeile: die Größe und der Text hinter der Klammer. Eine
/// unlesbare Einheit wird an ihrer Stelle gemeldet.
fn groesse_mit_einheit<'a>(name: &str, rest: &'a str) -> Result<(Groesse, &'a str), Roh<'a>> {
    let einheit_fehlt = || roh(rest, LeseUrsache::EinheitFehlt);
    let nach_klammer = rest.strip_prefix('[').ok_or_else(einheit_fehlt)?;
    let (einheit_text, rest) = nach_klammer.split_once(']').ok_or_else(einheit_fehlt)?;
    let einheit = einheit_text.trim();
    if einheit.is_empty() {
        return Err(roh(einheit_text, LeseUrsache::EinheitLeer));
    }
    let groesse = Groesse::neu(name, einheit);
    crate::modell::pruefe_einheit(&groesse).map_err(|fehler| roh(einheit_text, fehler))?;
    Ok((groesse, rest))
}

/// Der Bereich `von..bis` einer Zeile `quantity`; eine Seite darf fehlen: `0..` ist nach
/// oben offen, `..50` nach unten. `..` ist dasselbe wie kein Bereich (`None`).
fn lies_groessenbereich<'a>(
    wort: &'a str,
    von: &str,
    bis: &str,
) -> Result<Option<Bereich>, Roh<'a>> {
    let unlesbar = || {
        roh(
            wort,
            LeseUrsache::BereichUnlesbar {
                text: wort.to_owned(),
            },
        )
    };
    let grenze = |text: &str| {
        if text.is_empty() {
            Ok(None)
        } else {
            text.parse().map(Some).map_err(|_| unlesbar())
        }
    };
    if von.is_empty() && bis.is_empty() {
        // `..`: beide Seiten offen, mit Vorzeichen wie ohne Bereich.
        return Ok(None);
    }
    Bereich::aus_grenzen(grenze(von)?, grenze(bis)?)
        .ok_or_else(unlesbar)?
        .an(wort)
        .map(Some)
}

/// Liest den Rest einer `quantity`-Zeile; gibt dazu ihre Stücke.
#[expect(
    clippy::too_many_lines,
    reason = "die Teile einer `quantity`-Zeile in der Reihenfolge, in der sie stehen"
)]
pub(crate) fn lies_groesse_teile(rest: &str) -> Result<(Groesse, Groessenteile<'_>), Roh<'_>> {
    let ganz = rest;
    let (wort, rest) = erstes_wort(rest);
    let (name, lauf) = match feld::name_und_lauf(wort) {
        Some((_, lauf)) if lauf.contains(',') => {
            return Err(roh(
                wort,
                LeseUrsache::MehrereLaufgroessen {
                    feld: wort.to_owned(),
                },
            ));
        }
        Some((name, lauf)) => (name, Some((lauf, wort))),
        None => (wort, None),
    };
    if name.is_empty() {
        return Err(roh(ganz, LeseUrsache::NameFehlt));
    }
    let mut teile = Groessenteile {
        name,
        lauf,
        bereich: None,
        menge: None,
        formel: None,
    };
    let (mut groesse, rest) = groesse_mit_einheit(name, rest)?;
    let mut rest = rest.trim_start();

    let (wort, danach) = erstes_wort(rest);
    if let Some((von, bis)) = wort.split_once("..") {
        if let Some(bereich) = lies_groessenbereich(wort, von, bis)? {
            groesse = groesse.mit_bereich(bereich);
        }
        teile.bereich = Some(wort);
        rest = danach;
    }

    let (wort, danach) = erstes_wort(rest);
    if wort == "integer" {
        groesse = groesse.mit_wertemenge(Wertemenge::Ganz);
        teile.menge = Some(wort);
        rest = danach;
    } else if wort == "from" {
        let ende = danach
            .find('=')
            .into_iter()
            .chain(crate::mehrsprachig::anfang(danach))
            .min()
            .unwrap_or(danach.len());
        let (liste, danach) = danach.split_at(ende);
        let liste = liste.trim_end();
        // In Klammern, wo ein Komma sonst Spalten trennt (Kopf einer Tabelle): `from (1, 2)`.
        let innen = liste
            .strip_prefix('(')
            .and_then(|l| l.strip_suffix(')'))
            .unwrap_or(liste);
        let werte = innen
            .split(',')
            .map(|w| lies_zahl(w.trim()).ok())
            .collect::<Option<Vec<f64>>>()
            .ok_or_else(|| {
                roh(
                    liste,
                    LeseUrsache::ListeUnlesbar {
                        text: liste.to_owned(),
                    },
                )
            })?;
        groesse = groesse.mit_wertemenge(Wertemenge::Liste(werte.into()));
        teile.menge = Some(liste);
        rest = danach.trim_start();
    }

    // Die Kurzform `= Formel`: ein gleichnamiger Block `A: A = Formel`.
    if let Some(nach) = rest.strip_prefix('=') {
        let ende = crate::mehrsprachig::anfang(nach).unwrap_or(nach.len());
        let (formel, danach) = nach.split_at(ende);
        let formel = formel.trim();
        if formel.is_empty() {
            return Err(roh(rest.get(..1).unwrap_or(rest), LeseUrsache::FormelFehlt));
        }
        teile.formel = Some(formel);
        rest = danach;
    }

    if let Some((beschreibung, danach)) = lies_beschreibung(rest)? {
        groesse = groesse.mit_beschreibung(beschreibung);
        rest = danach;
    }

    // Ein Wert hinter Einheit oder Art: eigene Meldung mit dem Weg, wie es richtig geht.
    let erstes = rest.split_whitespace().next().unwrap_or_default();
    if !erstes.is_empty()
        && !erstes.starts_with('"')
        && crate::ausdruck::lies_zahl(&erstes.replace(',', ".")).is_ok()
    {
        return Err(roh(
            erstes,
            LeseUrsache::WertInGroesse {
                wert: erstes.to_owned(),
            },
        ));
    }
    if rest.is_empty() {
        Ok((groesse, teile))
    } else {
        Err(roh(
            rest,
            LeseUrsache::UnerwarteterText {
                text: rest.to_owned(),
            },
        ))
    }
}

/// Eine Zeile `port a: Art "…"`: der Name und alles hinter dem Doppelpunkt; `None` für
/// einen gewöhnlichen Anschluss `port T [N*m] …`.
pub(crate) fn buendelzeile(rest: &str) -> Option<(&str, &str)> {
    let text = rest.trim_start();
    let ende = text
        .find(|c: char| c.is_whitespace() || matches!(c, ':' | '[' | '(' | '"' | '='))
        .unwrap_or(text.len());
    let (name, danach) = text.split_at(ende);
    let danach = danach.trim_start().strip_prefix(':')?;
    (!name.is_empty()).then_some((name, danach))
}

/// Liest `port a: Art "Beschreibung"` und legt den Anschluss mit Art an. Gibt seinen
/// Platz und den Namen, wie er dasteht.
fn lies_buendel<'a>(
    zeile: &Zeile<'a>,
    vorlagen: &Vorlagen,
    bauer: &mut ModellBauer,
) -> Result<(usize, &'a str), Roh<'a>> {
    let (name, danach) =
        buendelzeile(zeile.rest).ok_or_else(|| roh(zeile.rest, LeseUrsache::NameFehlt))?;
    let geprueft = crate::modell::pruefe_groessenname(name).an(name)?;
    let (art_name, rest) = erstes_wort(danach);
    if art_name.is_empty() {
        return Err(roh(zeile.rest, LeseUrsache::NameFehlt));
    }
    let art = vorlagen.finde_art(art_name, zeile.datei).an(art_name)?;
    let beschreibung = beschreibung_hinter(rest.trim())?;
    let art = std::sync::Arc::clone(art);
    let platz = bauer
        .buendel_anlegen(&geprueft, &art, beschreibung)
        .an(name)?;
    Ok((platz, name))
}

/// Die Beschreibung am Ende einer Zeile: `"Text"`, auch mehrsprachig mit Sprachkennung
/// (`de "Weg" en "position"`). Anderer Text ist ein Fehler.
fn beschreibung_hinter(rest: &str) -> Result<Option<crate::mehrsprachig::Beschreibung>, Roh<'_>> {
    fn unerwartet(text: &str) -> Roh<'_> {
        roh(
            text,
            LeseUrsache::UnerwarteterText {
                text: text.to_owned(),
            },
        )
    }
    let rest = rest.trim();
    if rest.is_empty() {
        return Ok(None);
    }
    let Some((beschreibung, danach)) = lies_beschreibung(rest)? else {
        return Err(unerwartet(rest));
    };
    let danach = danach.trim();
    if !danach.is_empty() {
        return Err(unerwartet(danach));
    }
    Ok(Some(beschreibung))
}

pub(crate) fn name_und_rest(rest: &str) -> Result<(&str, &str), LeseUrsache> {
    let (name, rest) = rest.split_once(':').ok_or(LeseUrsache::DoppelpunktFehlt)?;
    Ok((name.trim(), rest.trim()))
}

fn formel<'a>(
    finde: &dyn Fn(&str) -> Option<crate::id::GroesseId>,
    text: &'a str,
    seite: Seite,
) -> Result<ausdruck::Ausdruck, Roh<'a>> {
    ausdruck::lies(text, &|name| finde(name))
        .map_err(|fehler| roh(text, LeseUrsache::Formel { seite, fehler }))
}

/// Liest `a = b`, `a <= b` oder `a >= b` (als `b <= a`). `None`, wenn kein Vergleichszeichen
/// vorkommt.
/// Die Zeichen eines Texts außerhalb runder und eckiger Klammern: `first(w >= 0)` und
/// `9.81[m/s^2]` teilen keinen Vergleich.
fn oben(text: &str) -> impl Iterator<Item = (usize, char)> + '_ {
    let mut tiefe = 0_usize;
    text.char_indices().filter(move |&(_, z)| match z {
        '(' | '[' => {
            tiefe += 1;
            false
        }
        ')' | ']' => {
            tiefe = tiefe.saturating_sub(1);
            false
        }
        _ => tiefe == 0,
    })
}

/// Teilt am ersten `muster` außerhalb von Klammern.
fn teile_oben<'a>(text: &'a str, muster: &str) -> Option<(&'a str, &'a str)> {
    let stelle = oben(text)
        .map(|(i, _)| i)
        .find(|&i| text.get(i..).is_some_and(|r| r.starts_with(muster)))?;
    Some((text.get(..stelle)?, text.get(stelle + muster.len()..)?))
}

pub(crate) fn lies_vergleich<'a>(
    text: &'a str,
    finde: &dyn Fn(&str) -> Option<crate::id::GroesseId>,
) -> Result<Option<Inhalt>, Roh<'a>> {
    let inhalt = if let Some((links, rechts)) = teile_oben(text, ">=") {
        // a >= b ist b <= a.
        Inhalt::Ungleichung {
            links: formel(finde, rechts, Seite::Rechts)?,
            rechts: formel(finde, links, Seite::Links)?,
        }
    } else if let Some((links, rechts)) = teile_oben(text, "<=") {
        Inhalt::Ungleichung {
            links: formel(finde, links, Seite::Links)?,
            rechts: formel(finde, rechts, Seite::Rechts)?,
        }
    } else if let Some((links, rechts)) = teile_oben(text, "=") {
        Inhalt::Gleichung {
            links: formel(finde, links, Seite::Links)?,
            rechts: formel(finde, rechts, Seite::Rechts)?,
        }
    } else {
        return Ok(None);
    };
    Ok(Some(inhalt))
}

fn liste<'a>(
    finde: &dyn Fn(&str) -> Option<crate::id::GroesseId>,
    text: &'a str,
) -> Result<Vec<crate::id::GroesseId>, Roh<'a>> {
    eintraege(text)
        .map(|name| {
            finde(name).ok_or_else(|| {
                roh(
                    name,
                    LeseUrsache::UnbekannteGroesse {
                        name: name.to_owned(),
                    },
                )
            })
        })
        .collect()
}

fn staerke<'a>(
    finde: &dyn Fn(&str) -> Option<crate::id::GroesseId>,
    text: &'a str,
) -> Result<Vec<StaerkePort>, Roh<'a>> {
    text.split('*')
        .map(str::trim)
        .filter(|g| !g.is_empty())
        .map(|glied| {
            let (name, exponent) = match glied.split_once('^') {
                Some((name, exponent)) => {
                    let exponent: f64 = exponent.trim().parse().map_err(|_| {
                        roh(
                            glied,
                            LeseUrsache::StaerkeUnlesbar {
                                text: glied.to_owned(),
                            },
                        )
                    })?;
                    (name.trim(), exponent)
                }
                None => (glied, 1.0),
            };
            let groesse = finde(name).ok_or_else(|| {
                roh(
                    name,
                    LeseUrsache::UnbekannteGroesse {
                        name: name.to_owned(),
                    },
                )
            })?;
            Ok(StaerkePort { groesse, exponent })
        })
        .collect()
}

/// Liest den Inhalt einer `block`-Zeile nach dem Doppelpunkt: Gleichung, Ungleichung,
/// `depends`, `balance` oder `scaling`. `None` für einen anderen Text.
pub(crate) fn lies_inhalt<'a>(
    text: &'a str,
    finde: &dyn Fn(&str) -> Option<crate::id::GroesseId>,
) -> Result<Option<Inhalt>, Roh<'a>> {
    Ok(Some(if let Some(inhalt) = lies_vergleich(text, finde)? {
        inhalt
    } else if let Some(liste_text) = nach_schluesselwort(text, "depends") {
        Inhalt::Abhaengigkeit {
            ports: liste(finde, liste_text)?,
        }
    } else if let Some(seiten) = nach_schluesselwort(text, "balance") {
        let (links, rechts) = seiten
            .split_once('|')
            .ok_or_else(|| roh(seiten, LeseUrsache::WaageOhneTrenner))?;
        Inhalt::Richtung {
            links: liste(finde, links)?,
            rechts: liste(finde, rechts)?,
        }
    } else if let Some(glieder) = nach_schluesselwort(text, "scaling") {
        Inhalt::Staerke {
            ports: staerke(finde, glieder)?,
        }
    } else {
        return Ok(None);
    }))
}

fn lies_block<'a>(rest: &'a str, bauer: &mut ModellBauer) -> Result<(BlockId, &'a str), Roh<'a>> {
    let (name, text) = name_und_rest(rest).an(rest)?;
    if text.is_empty() {
        return Err(roh(
            rest,
            LeseUrsache::LeereGruppe {
                kopf: rest.to_owned(),
            },
        ));
    }
    if let Some((tabelle, plaetze)) = plaetze_in(bauer, text) {
        if let Some(fehler) = platz_mit_laufgroesse(bauer, text, &plaetze) {
            return Err(roh(
                text,
                LeseUrsache::Formel {
                    seite: Seite::Rechts,
                    fehler,
                },
            ));
        }
        let id = platzblock(bauer, name, tabelle, &plaetze, text, &|zeile, bauer| {
            let finde = |n: &str| bauer.groesse_id(n);
            let ersetzt = skizze_einsetzen(text, &plaetze, zeile);
            match lies_vergleich(&ersetzt, &finde).map_err(|r| r.ursache)? {
                Some(Inhalt::Gleichung { links, rechts }) => Ok((links, rechts)),
                _ => Err(LeseUrsache::UnbekannterInhalt {
                    text: text.to_owned(),
                }),
            }
        })?;
        return Ok((id, name));
    }
    let inhalt = lies_blockinhalt(text, bauer)?;
    let id = bauer
        .block(name, inhalt)
        .map_err(|f| blockfehler(f, text, name))?;
    Ok((id, name))
}

/// Liest den Inhalt hinter `block Name:` oder in einer Zeile eines Blocks mit mehreren
/// Zeilen.
fn lies_blockinhalt<'a>(text: &'a str, bauer: &ModellBauer) -> Result<Inhalt, Roh<'a>> {
    let finde = |name: &str| bauer.groesse_id(name);
    lies_inhalt(text, &finde)?.ok_or_else(|| {
        roh(
            text,
            LeseUrsache::UnbekannterInhalt {
                text: text.to_owned(),
            },
        )
    })
}

/// Der Fehler beim Anlegen eines Blocks mit dem Stück, das er trifft.
fn blockfehler<'a>(f: ModellFehler, text: &'a str, name: &'a str) -> Roh<'a> {
    let stueck = match &f {
        ModellFehler::DoppelterPort { groesse, .. } => wort_in(text, groesse, 1),
        ModellFehler::StaerkeMitVorzeichen { groesse, .. } => wort_in(text, groesse, 0),
        ModellFehler::LeererBlock { .. } => Some(text),
        _ => None,
    };
    roh(stueck.unwrap_or(name), f)
}

/// Ob ein Wort eine Zeile eigener Art beginnt, die in einem Block nichts zu suchen hat.
fn ist_elementwort(wort: &str) -> bool {
    matches!(
        wort,
        "quantity"
            | "port"
            | "domain"
            | "variants"
            | "block"
            | "part"
            | "point"
            | "data"
            | "uncertainty"
            | "row"
            | "cases"
            | "steps"
            | "curve"
            | "component"
            | "connector"
            | "flow"
            | "symbol"
            | "question"
            | "end"
            | "import"
    ) || Fallzeile::von(wort).is_some()
        || crate::werkzeug::Werkzeugart::von(wort).is_some()
}

/// Eine Zeile eines Blocks mit mehreren Zeilen, in ihre Stücke zerlegt.
pub(crate) struct Gruppenzeile<'a> {
    /// Der Zeilenname, wenn die Zeile einen trägt.
    pub(crate) zeilenname: Option<&'a str>,
    /// Der Inhalt: das, was einzeilig hinter `block Name:` stehen darf.
    pub(crate) text: &'a str,
    /// Das Stück, das Fehler der Zeile als Ganzes treffen: der Zeilenname, sonst der Inhalt.
    pub(crate) stueck: &'a str,
    /// Der Teil des Blocknamens hinter `Gruppe: `: der Zeilenname oder der Inhalt, mit
    /// einfachem Leerraum.
    pub(crate) anzeige: String,
}

/// Zerlegt eine Folgezeile von `block Name:`.
pub(crate) fn zerlege_gruppenzeile<'a>(zeile: &Zeile<'a>) -> Result<Gruppenzeile<'a>, Roh<'a>> {
    if ist_elementwort(zeile.wort) {
        return Err(roh(
            zeile.wort,
            LeseUrsache::ZeileNichtImBlock {
                wort: zeile.wort.to_owned(),
            },
        ));
    }
    let (zeilenname, text) = match teile_einmal(zeile.ganz, ':') {
        Some((n, t)) => (Some(n.trim()), t.trim()),
        None => (None, zeile.ganz),
    };
    if text.is_empty() || zeilenname.is_some_and(str::is_empty) {
        return Err(roh(
            zeile.ganz,
            LeseUrsache::GruppenzeileLeer {
                text: zeile.ganz.to_owned(),
            },
        ));
    }
    let stueck = zeilenname.unwrap_or(text);
    let anzeige = stueck.split_whitespace().collect::<Vec<_>>().join(" ");
    Ok(Gruppenzeile {
        zeilenname,
        text,
        stueck,
        anzeige,
    })
}

/// Liest einen Block mit mehreren Zeilen: Jede Zeile wird ein Block `Gruppe: Zeile`
/// ([`crate::gruppe`]).
fn lies_gruppe(
    kopf: &Zeile<'_>,
    bauer: &mut ModellBauer,
    sammler: &mut Sammler<'_, '_>,
) -> Result<(), Abbruch> {
    let angelegt = name_und_rest(kopf.rest)
        .an(kopf.rest)
        .and_then(|(name, _)| {
            bauer
                .gruppe(name)
                .map(|id| (id, name))
                .map_err(|f| roh(name, f))
        });
    let Some((gruppe, name)) = sammler.element(kopf, angelegt)? else {
        return Ok(());
    };
    let mut gesehen = HashSet::new();
    for zeile in kopf.folgezeilen() {
        let z = match zerlege_gruppenzeile(&zeile) {
            Ok(z) => z,
            Err(fehler) => {
                sammler.melde(fehler)?;
                continue;
            }
        };
        if !gesehen.insert(gefaltet(&z.anzeige).into_owned()) {
            sammler.melde(roh(
                z.stueck,
                ModellFehler::DoppelterBlock {
                    name: format!("{name}: {}", z.anzeige),
                },
            ))?;
            continue;
        }
        let ergebnis = lies_blockinhalt(z.text, bauer).and_then(|inhalt| {
            bauer
                .gruppenblock(
                    gruppe,
                    z.zeilenname.map(|_| z.anzeige.clone()),
                    &z.anzeige,
                    inhalt,
                )
                .map_err(|f| blockfehler(f, z.text, z.stueck))
        });
        if let Some(id) = sammler.element(&zeile, ergebnis)? {
            let fundort = sammler.fundort(z.stueck, zeile.nummer, zeile.nummer);
            bauer.fundort(Element::Block(id), fundort);
        }
    }
    let fundort = sammler.fundort(name, kopf.nummer, kopf.letzte_nummer());
    bauer.fundort(Element::Gruppe(gruppe), fundort);
    Ok(())
}

/// Ein Paar eines Punkts beim Lesen: was es setzt und seine Stücke (Paar, Name, Wert).
type RohPunktpaar<'a> = (Punkteintrag, [&'a str; 3]);

/// Ein gelesener Punkt: sein Platz unter den Punkten, sein Name und seine Paare.
type RohPunkt<'a> = (usize, &'a str, Vec<RohPunktpaar<'a>>);

/// Liest einen Punkt; gibt seinen Platz unter den Punkten, seinen Namen und seine Paare.
fn lies_punkt<'a>(rest: &'a str, bauer: &mut ModellBauer) -> Result<RohPunkt<'a>, Roh<'a>> {
    let (name, text) = name_und_rest(rest).an(rest)?;
    let mut werte = Vec::new();
    let mut wahlen = Vec::new();
    let mut paare = Vec::new();
    let mut ohne_einheit: Vec<(&str, String, &str)> = Vec::new();
    for eintrag in eintraege(text) {
        let unlesbar = || {
            roh(
                eintrag,
                LeseUrsache::PunktwertUnlesbar {
                    text: eintrag.to_owned(),
                },
            )
        };
        let (groesse, wert) = teile_einmal(eintrag, '=').ok_or_else(unlesbar)?;
        let (groesse, wert) = (groesse.trim(), wert.trim());
        if let Some(auswahl) = bauer.auswahl_id(groesse) {
            let zeile = match bauer.auswahl_von(auswahl) {
                Some(a) => zeile_von(a, groesse, wert)?,
                None => return Err(unlesbar()),
            };
            wahlen.push((auswahl, zeile));
            paare.push((Punkteintrag::Wahl(auswahl), [eintrag, groesse, wert]));
            continue;
        }
        // Ein Name in Anführungszeichen wählt eine Zeile; links steht dann keine Auswahl.
        if wert.starts_with('"') {
            return Err(roh(
                groesse,
                LeseUrsache::KeineAuswahl {
                    name: groesse.to_owned(),
                },
            ));
        }
        let id = bauer.groesse_id(groesse).ok_or_else(|| {
            roh(
                groesse,
                LeseUrsache::UnbekannteGroesseImPunkt {
                    name: groesse.to_owned(),
                },
            )
        })?;
        let Some(g) = bauer.groesse_von(id) else {
            return Err(unlesbar());
        };
        let zahl = match wertangabe::lies_wert(wert, g) {
            Ok(zahl) => zahl,
            Err(Wertfehler::EinheitFehlt { groesse: einheit }) => {
                // Weiterlesen: Alle Werte ohne Einheit kommen in einen Fehler.
                ohne_einheit.push((groesse, einheit, wert));
                0.0
            }
            Err(Wertfehler::KeineZahl { .. }) => {
                return Err(roh(
                    wert,
                    LeseUrsache::PunktwertUnlesbar {
                        text: eintrag.to_owned(),
                    },
                ));
            }
            Err(fehler) => {
                return Err(roh(
                    wert,
                    LeseUrsache::Wert {
                        groesse: groesse.to_owned(),
                        fehler: Box::new(fehler),
                    },
                ));
            }
        };
        werte.push((id, zahl));
        paare.push((Punkteintrag::Wert(id), [eintrag, groesse, wert]));
    }
    if let Some(fehler) = einheiten_fehlen(text, &ohne_einheit) {
        return Err(fehler);
    }
    bauer.punkt_mit_wahlen(name, werte, wahlen).map_err(|f| {
        let stueck = match &f {
            ModellFehler::DoppelterPunktwert { groesse, .. } => wort_in(text, groesse, 1),
            _ => None,
        };
        roh(stueck.unwrap_or(name), f)
    })?;
    Ok((bauer.punktzahl().saturating_sub(1), name, paare))
}

/// Der Fehler für Werte ohne Einheit in `text`: `ohne` nennt je Wert die Größe, ihre
/// Einheit und das Stück des Werts in `text`, in der Reihenfolge des Texts. Die Stelle reicht
/// vom ersten bis zum letzten Wert; der Ersatz ist ihr Text mit allen Einheiten. `None`,
/// wenn `ohne` leer ist.
pub(crate) fn einheiten_fehlen<'a>(
    text: &'a str,
    ohne: &[(&str, String, &'a str)],
) -> Option<Roh<'a>> {
    let anfang = text.as_ptr().addr();
    let von_bis = |stueck: &str| {
        let von = stueck.as_ptr().addr().checked_sub(anfang)?;
        Some((von, von + stueck.len()))
    };
    let (erstes, _) = von_bis(ohne.first()?.2)?;
    let (_, letztes) = von_bis(ohne.last()?.2)?;
    let mut ersatz = String::new();
    let mut bis_hier = erstes;
    for (_, einheit, wert) in ohne {
        let (von, bis) = von_bis(wert)?;
        ersatz.push_str(text.get(bis_hier..von)?);
        ersatz.push_str(&wertangabe::mit_einheit(wert, einheit));
        bis_hier = bis;
    }
    Some(roh(
        text.get(erstes..letztes)?,
        LeseUrsache::EinheitenFehlen {
            groessen: ohne
                .iter()
                .map(|(name, einheit, _)| ((*name).to_owned(), einheit.clone()))
                .collect(),
            ersatz,
        },
    ))
}

fn lies_daten<'a>(
    rest: &'a str,
    bauer: &mut ModellBauer,
) -> Result<(DatenreiheId, &'a str), Roh<'a>> {
    let (name, text) = name_und_rest(rest).an(rest)?;
    let spalten = liste(&|n| bauer.groesse_id(n), text)?;
    let id = bauer.datenreihe(name, spalten).map_err(|f| {
        let stueck = match &f {
            ModellFehler::DoppelteSpalte { groesse, .. } => eintrag_in(text, groesse, 1),
            _ => None,
        };
        roh(stueck.unwrap_or(name), f)
    })?;
    Ok((id, name))
}

/// Kennung der Datenreihe einer Zeile `uncertainty` oder `row`, ihre Werte als Stücke und
/// der Text nach dem Doppelpunkt.
type Reihe<'a> = (DatenreiheId, Vec<&'a str>, &'a str);

fn reihe<'a>(bauer: &ModellBauer, rest: &'a str) -> Result<Reihe<'a>, Roh<'a>> {
    let (name, text) = name_und_rest(rest).an(rest)?;
    let id = bauer.datenreihe_id(name).ok_or_else(|| {
        roh(
            name,
            LeseUrsache::UnbekannteDatenreihe {
                name: name.to_owned(),
            },
        )
    })?;
    let werte = text.split(',').map(str::trim).collect();
    Ok((id, werte, text))
}

fn zahl(text: &str) -> Result<f64, Roh<'_>> {
    let text = text.trim();
    text.parse().map_err(|_| {
        roh(
            text,
            LeseUrsache::DatenwertUnlesbar {
                text: text.to_owned(),
            },
        )
    })
}

/// Das Stück eines Fehlers der Daten: bei einem Wert außerhalb der Wertart der erste
/// solche Wert, sonst der ganze Text nach dem Doppelpunkt.
fn datenstueck<'a>(fehler: &ModellFehler, werte: &[&'a str], text: &'a str) -> &'a str {
    let gesucht = match fehler {
        ModellFehler::DatenNichtPositiv { wert, .. } => Some(*wert),
        _ => None,
    };
    gesucht
        .and_then(|g| {
            werte.iter().copied().find(|w| {
                let zahl = w.split_once('±').or_else(|| w.split_once("+-"));
                zahl.map_or(*w, |(z, _)| z)
                    .trim()
                    .parse::<f64>()
                    .is_ok_and(|z| z.to_bits() == g.to_bits())
            })
        })
        .unwrap_or(text)
}

fn lies_unschaerfe<'a>(rest: &'a str, bauer: &mut ModellBauer) -> Result<(), Roh<'a>> {
    let (id, werte, text) = reihe(bauer, rest)?;
    let unschaerfe = werte
        .iter()
        .map(|w| {
            if *w == "-" {
                Ok(None)
            } else {
                zahl(w).map(Some)
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    bauer
        .datenreihe_unschaerfe(id, unschaerfe)
        .map_err(|f| roh(datenstueck(&f, &werte, text), f))?;
    Ok(())
}

fn lies_zeile<'a>(rest: &'a str, bauer: &mut ModellBauer) -> Result<(), Roh<'a>> {
    let (id, werte, text) = reihe(bauer, rest)?;
    let zellen = werte
        .iter()
        .map(|w| {
            let geteilt = w.split_once('±').or_else(|| w.split_once("+-"));
            match geteilt {
                Some((wert, unschaerfe)) => Ok(Zelle::neu(zahl(wert)?, Some(zahl(unschaerfe)?))),
                None => Ok(Zelle::neu(zahl(w)?, None)),
            }
        })
        .collect::<Result<Vec<_>, Roh<'a>>>()?;
    bauer
        .datenreihe_zeile(id, zellen)
        .map_err(|f| roh(datenstueck(&f, &werte, text), f))?;
    Ok(())
}

/// Liest eine Beschreibung (`"…"` oder `de "…" en "…"`) am Anfang von `rest`:
/// `Ok(None)`, wenn dort keine beginnt, sonst sie und der Rest dahinter.
pub(crate) fn lies_beschreibung(
    rest: &str,
) -> Result<Option<(crate::mehrsprachig::Beschreibung, &str)>, Roh<'_>> {
    crate::mehrsprachig::lies(rest).map_err(|(stueck, fehler)| match fehler {
        crate::mehrsprachig::Beschreibungsfehler::Offen => {
            roh(stueck, LeseUrsache::BeschreibungOffen)
        }
        andere => roh(stueck, LeseUrsache::Beschreibung(andere)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fehler(text: &str) -> LeseFehler {
        lies_modell(text).unwrap_err()
    }

    const KOPF: &str = "quantity a [1] 0..\nquantity b [1] 0..\n";

    #[test]
    fn liest_groesse_mit_allen_teilen() {
        let modell = lies_modell(
            "# Kommentar\n\nquantity h_1 [mm] 2..30 \"Höhe # mit Raute\" # Rest\n\
             quantity S [N]\nquantity t [K] 1..2\nquantity u [N/mm^2] 0..\n",
        )
        .unwrap();
        let h = modell.groesse(modell.groesse_id("h_1").unwrap()).unwrap();
        assert_eq!(h.einheit(), "mm");
        assert_eq!(h.bereich().and_then(|b| b.geschlossen()), Some((2.0, 30.0)));
        assert_eq!(h.beschreibung(), Some("Höhe # mit Raute"));
        let s = modell.groesse(modell.groesse_id("S").unwrap()).unwrap();
        assert_eq!(s.bereich(), None);
        let u = modell.groesse(modell.groesse_id("u").unwrap()).unwrap();
        assert_eq!(u.einheit(), "N/mm^2");
    }

    #[test]
    fn liest_alle_fuenf_inhalte() {
        let text = format!(
            "{KOPF}quantity c [1] 0..\n\
             block Gleichung eins: a*b = c\n\
             block Ungleichung: a <= 2*b\n\
             block Abh: depends a, c\n\
             block Waage: balance a | b, c\n\
             block Stark: scaling a^1 * b^-0.75 * c\n"
        );
        let modell = lies_modell(&text).unwrap();
        let inhalt = |n: &str| {
            modell
                .block(modell.block_id(n).unwrap())
                .unwrap()
                .inhalt()
                .clone()
        };
        assert!(matches!(inhalt("Gleichung eins"), Inhalt::Gleichung { .. }));
        assert!(matches!(inhalt("Ungleichung"), Inhalt::Ungleichung { .. }));
        assert!(matches!(inhalt("Abh"), Inhalt::Abhaengigkeit { ports } if ports.len() == 2));
        assert!(
            matches!(inhalt("Waage"), Inhalt::Richtung { links, rechts } if links.len() == 1 && rechts.len() == 2)
        );
        let Inhalt::Staerke { ports } = inhalt("Stark") else {
            panic!("Stärke erwartet");
        };
        let exponenten: Vec<f64> = ports.iter().map(|p| p.exponent).collect();
        assert_eq!(exponenten, vec![1.0, -0.75, 1.0]);
    }

    #[test]
    fn groesser_gleich_wird_getauscht() {
        let modell = lies_modell(&format!("{KOPF}block U: a >= 2*b\n")).unwrap();
        let block = modell.block(modell.block_id("U").unwrap()).unwrap();
        let Inhalt::Ungleichung { links, rechts } = block.inhalt() else {
            panic!("Ungleichung erwartet");
        };
        let a = modell.groesse_id("a").unwrap();
        assert_eq!(rechts, &crate::Ausdruck::Groesse(a));
        assert_eq!(links.groessen(), vec![modell.groesse_id("b").unwrap()]);
    }

    #[test]
    fn fehler_formel_zu_tief_oder_unendlich() {
        let tief = format!(
            "{KOPF}block X: a = {}b{}\n",
            "(".repeat(100_000),
            ")".repeat(100_000)
        );
        let f = fehler(&tief);
        assert_eq!(f.stelle.zeile, 3);
        assert!(matches!(
            f.ursache,
            LeseUrsache::Formel {
                seite: Seite::Rechts,
                fehler: FormelFehler::ZuTief { .. }
            }
        ));
        let f = fehler(&format!("{KOPF}\nblock X: a = 1e400*b\n"));
        assert_eq!(f.stelle.zeile, 4);
        assert!(matches!(
            f.ursache,
            LeseUrsache::Formel {
                seite: Seite::Rechts,
                fehler: FormelFehler::ZahlNichtEndlich { stelle: 1, .. }
            }
        ));
    }

    #[test]
    fn groessen_duerfen_nach_den_bloecken_stehen() {
        let modell =
            lies_modell("block B: a = 2*b\nquantity a [m] 0..\nquantity b [m] 0..\n").unwrap();
        assert_eq!(modell.bloecke().len(), 1);
    }

    #[test]
    fn fehler_doppelte_groesse() {
        let f = fehler("quantity a [m] 0..\n\nquantity a [s] 0..\n");
        assert_eq!(f.stelle.zeile, 3);
        assert!(matches!(
            f.ursache,
            LeseUrsache::Modell(ModellFehler::DoppelteGroesse { .. })
        ));
        assert_eq!(
            f.to_string(),
            "Zeile 3, Spalte 10: Größe \"a\" ist doppelt angelegt; eine der beiden Zeilen löschen oder umbenennen"
        );
    }

    #[test]
    fn fehler_doppelter_block() {
        let f = fehler(&format!("{KOPF}block X: a = b\nblock X: a = 2*b\n"));
        assert_eq!(f.stelle.zeile, 4);
        assert!(matches!(
            f.ursache,
            LeseUrsache::Modell(ModellFehler::DoppelterBlock { .. })
        ));
    }

    #[test]
    fn punktwert_braucht_einheit_und_wird_umgerechnet() {
        let kopf = "quantity F [N] 0..\nquantity L [m] 0..\nquantity u [1] 0..\n";
        let m = lies_modell(&format!("{kopf}point P: F = 2[kN], L = 300[mm], u = 3\n"));
        let m = m.ok();
        let p = m.as_ref().and_then(|m| m.punkt("P"));
        let wert = |n: &str| p?.wert(m.as_ref()?.groesse_id(n)?);
        assert_eq!(wert("F"), Some(2000.0));
        assert!(wert("L").is_some_and(|l| (l - 0.3).abs() < 1e-12));
        assert_eq!(wert("u"), Some(3.0));
        // Ohne Einheit: ein Fehler für die ganze Zeile, der Ersatz ergänzt alle.
        let f = fehler(&format!("{kopf}point P: F = 2, u = 3, L = 0.3\n"));
        let LeseUrsache::EinheitenFehlen { groessen, ersatz } = f.ursache else {
            panic!("{f}");
        };
        assert_eq!(groessen.len(), 2);
        assert_eq!(ersatz, "2[N], u = 3, L = 0.3[m]");
    }

    #[test]
    fn fehler_doppelter_punkt() {
        let f = fehler(&format!("{KOPF}point P: a = 1\npoint P: b = 2\n"));
        assert_eq!(f.stelle.zeile, 4);
        assert!(matches!(
            f.ursache,
            LeseUrsache::Modell(ModellFehler::DoppelterPunkt { .. })
        ));
    }

    #[test]
    fn fehler_nicht_angelegte_groesse_in_formel() {
        let f = fehler(&format!("{KOPF}block X: a = b * q\n"));
        assert_eq!(f.stelle.zeile, 3);
        assert!(matches!(
            &f.ursache,
            LeseUrsache::Formel { seite: Seite::Rechts, fehler: FormelFehler::UnbekannteGroesse { name, .. } } if name == "q"
        ));
        assert_eq!(
            f.to_string(),
            "Zeile 3, Spalte 18: rechte Seite, Zeichen 6: Größe \"q\" ist nicht angelegt; anlegen mit quantity q [Einheit] \"Beschreibung\""
        );
    }

    #[test]
    fn fehler_nicht_angelegte_groesse_in_liste() {
        let f = fehler(&format!("{KOPF}block X: balance a | q\n"));
        assert_eq!(f.stelle.zeile, 3);
        assert!(matches!(&f.ursache, LeseUrsache::UnbekannteGroesse { name } if name == "q"));
        let f = fehler(&format!("{KOPF}block X: scaling a^2 * q^-1\n"));
        assert!(matches!(&f.ursache, LeseUrsache::UnbekannteGroesse { name } if name == "q"));
    }

    #[test]
    fn fehler_leerer_block() {
        // Eine leere Abhängigkeit ist ein frisch angelegter Block und kein Fehler.
        assert!(lies_modell(&format!("{KOPF}\nblock Leer: depends\n")).is_ok());
        let f = fehler(&format!("{KOPF}block Konstant: 1 = 1\n"));
        assert_eq!(f.stelle.zeile, 3);
        assert!(matches!(
            f.ursache,
            LeseUrsache::Modell(ModellFehler::LeererBlock { .. })
        ));
    }

    #[test]
    fn fehler_bereich_verkehrt() {
        let f = fehler("quantity a [m] 0..\nquantity b [m] 5..1\n");
        assert_eq!(f.stelle.zeile, 2);
        assert!(matches!(
            f.ursache,
            LeseUrsache::Modell(ModellFehler::BereichVerkehrt { .. })
        ));
    }

    #[test]
    fn fehler_punktwert_fuer_unbekannte_groesse() {
        let f = fehler(&format!("{KOPF}point P: a = 1, q = 2\n"));
        assert_eq!(f.stelle.zeile, 3);
        assert!(
            matches!(&f.ursache, LeseUrsache::UnbekannteGroesseImPunkt { name } if name == "q")
        );
    }

    #[test]
    fn fehler_der_schreibweise() {
        let zeile_und = |text: &str| {
            let f = fehler(text);
            (f.stelle.zeile, f.ursache)
        };
        assert!(matches!(
            zeile_und("gruesse a [m]"),
            (1, LeseUrsache::UnbekannteZeile { .. })
        ));
        assert!(matches!(
            zeile_und("quantity a m"),
            (1, LeseUrsache::EinheitFehlt)
        ));
        assert!(matches!(
            zeile_und("quantity a [ ] 0.."),
            (1, LeseUrsache::EinheitLeer)
        ));
        assert!(matches!(
            zeile_und("quantity a [m] 1..x"),
            (1, LeseUrsache::BereichUnlesbar { .. })
        ));
        assert!(matches!(
            zeile_und("quantity a [m] 0.. \"offen"),
            (1, LeseUrsache::BeschreibungOffen)
        ));
        assert!(matches!(
            zeile_und("quantity a [m] 0.. zuviel"),
            (1, LeseUrsache::UnerwarteterText { .. })
        ));
        assert!(matches!(
            zeile_und(&format!("{KOPF}block X a = b")),
            (3, LeseUrsache::DoppelpunktFehlt)
        ));
        assert!(matches!(
            zeile_und(&format!("{KOPF}block X: a > b")),
            (3, LeseUrsache::UnbekannterInhalt { .. })
        ));
        assert!(matches!(
            zeile_und(&format!("{KOPF}block X: balance a, b")),
            (3, LeseUrsache::WaageOhneTrenner)
        ));
        assert!(matches!(
            zeile_und(&format!("{KOPF}block X: scaling a^x")),
            (3, LeseUrsache::StaerkeUnlesbar { .. })
        ));
        assert!(matches!(
            zeile_und(&format!("{KOPF}point P: a 1")),
            (3, LeseUrsache::PunktwertUnlesbar { .. })
        ));
    }

    #[test]
    fn liest_datenreihe() {
        let modell = lies_modell(&format!(
            "{KOPF}data R: a, b\nuncertainty R: -, 0.5\nrow R: 1, 2\nrow R: 3, 4±0.1\nrow R: 5+-0.2, 6\n"
        ))
        .unwrap();
        let reihe = modell
            .datenreihe(modell.datenreihe_id("R").unwrap())
            .unwrap();
        assert_eq!(reihe.zeilenzahl(), 3);
        let zeilen: Vec<&[Zelle]> = reihe.zeilen().collect();
        let wirksam: Vec<(f64, Option<f64>)> = zeilen
            .iter()
            .flat_map(|z| z.iter().enumerate())
            .map(|(spalte, zelle)| (zelle.wert(), reihe.unschaerfe(spalte, zelle)))
            .collect();
        assert_eq!(
            wirksam,
            vec![
                (1.0, None),
                (2.0, Some(0.5)),
                (3.0, None),
                (4.0, Some(0.1)),
                (5.0, Some(0.2)),
                (6.0, Some(0.5)),
            ]
        );
    }

    #[test]
    fn fehler_in_datenreihen() {
        let zeile_und = |rest: &str| {
            let f = fehler(&format!("{KOPF}data R: a, b\n{rest}"));
            (f.stelle.zeile, f.ursache)
        };
        assert!(matches!(
            zeile_und("row Q: 1, 2"),
            (4, LeseUrsache::UnbekannteDatenreihe { .. })
        ));
        assert!(matches!(
            zeile_und("row R: 1, x"),
            (4, LeseUrsache::DatenwertUnlesbar { .. })
        ));
        assert!(matches!(
            zeile_und("row R: 1"),
            (
                4,
                LeseUrsache::Modell(ModellFehler::FalscheWertezahl { .. })
            )
        ));
        assert!(matches!(
            zeile_und("row R: 1, 0"),
            (
                4,
                LeseUrsache::Modell(ModellFehler::DatenNichtPositiv { .. })
            )
        ));
        assert!(matches!(
            zeile_und("uncertainty R: 1, 1\nuncertainty R: 1, 1"),
            (
                5,
                LeseUrsache::Modell(ModellFehler::DoppelteUnschaerfe { .. })
            )
        ));
        assert!(matches!(
            zeile_und("data S: a, a"),
            (4, LeseUrsache::Modell(ModellFehler::DoppelteSpalte { .. }))
        ));
    }
}
