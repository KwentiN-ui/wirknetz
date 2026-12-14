//! Bausteine: benannte Teilnetze, die als Teile verwendet werden.
//!
//! ```text
//! component Stufe
//! quantity T1 [N*m]
//! block Verhaeltnis: u = z2/z1
//! part innen: Anderer (x = T1)
//! end
//!
//! part s1: Stufe (alpha = alpha)
//! part s2: Stufe (alpha = alpha, n = s1.n2)
//! ```
//! Der Leser löst Bausteine beim Lesen in das flache [`Modell`] auf. Jeder Baustein wird
//! einmal gelesen und geprüft (auch ein nie verwendeter) und als Vorlage, selbst ein
//! kleines Modell mit eigenen Kennungen, aufbewahrt. Ein Teil setzt die Vorlage ein: Seine
//! Größen und Blöcke entstehen unter dem Pfadnamen `teil.name`, gleichgesetzte Größen sind
//! die Größen außerhalb. Formeln werden je Teil nur umbenannt, nicht neu gelesen.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::fmt;
use std::sync::Arc;

use crate::anschlussart::{Anschlussart, CONNECTOR, FLOW, Glied, gleiche_art};
use crate::ausdruck::gefaltet;
use crate::bibliothek::Sicht;
use crate::bild::RohBild;
use crate::feld::GeteilterLauf;
use crate::frage::{FRAGE, FragenFehler, RohFrage};
use crate::id::{AuswahlId, BausteinId, Bausteinebene, GroesseId, Kennung, TypVec};
use crate::lesen::{Abbruch, An, LeseUrsache, Roh, Sammler, Zeile, name_und_rest, roh};
use crate::modell::{
    Baustein, Bereich, Groesse, Modell, ModellBauer, Vorlage, Wertart, Wertemenge,
    pruefe_groessenname,
};
use crate::modell::{Beispielpunkt, Beispielwert};
use crate::symbol::{SYMBOL, Symbol, SymbolFehler};
use crate::textstelle::{Datei, Element, Fundort, Karten, Spanne, umfasst};
use crate::werkzeug::{Rahmenfehler, RohWerkzeug, Werkzeugart};

/// Fehler an Bausteinen und Teilen, als [`LeseUrsache::Baustein`] gemeldet.
#[derive(Debug, Clone, PartialEq)]
pub enum BausteinFehler {
    /// Ein Teil nennt einen Baustein, den es in der Datei nicht gibt.
    UnbekannterBaustein {
        /// Der Name.
        name: String,
    },
    /// Ein Teil nennt einen Baustein, der erst nach ihm steht.
    BausteinSpaeter {
        /// Der Name.
        name: String,
        /// Zeile, in der der Baustein beginnt.
        zeile: usize,
    },
    /// Ein Baustein ist zweimal angelegt.
    BausteinDoppelt {
        /// Der Name.
        name: String,
    },
    /// Ein Baustein endet nicht mit `end`.
    EndeFehlt {
        /// Der Baustein.
        baustein: String,
    },
    /// `end` steht außerhalb eines Bausteins.
    EndeAllein,
    /// In einem Baustein steht, was dort nicht erlaubt ist: `point`, `data`,
    /// `uncertainty`, `row` oder ein weiterer `component`.
    VerbotenImBaustein {
        /// Das Schlüsselwort.
        wort: String,
        /// Der Baustein.
        baustein: String,
    },
    /// `port` steht außerhalb eines Bausteins; dort heißt die Zeile `quantity`.
    AnschlussAusserhalb,
    /// Ein Baustein enthält sich selbst mittelbar oder unmittelbar.
    BausteinKreis {
        /// Die Bausteine des Kreises, der erste steht auch am Ende.
        kreis: Vec<String>,
    },
    /// Gleichsetzen nennt innen eine Größe, die der Baustein nicht hat.
    GleichsetzenInnenUnbekannt {
        /// Das Teil.
        teil: Box<str>,
        /// Der Name im Baustein.
        name: String,
    },
    /// Gleichsetzen nennt außen eine Größe, die im umgebenden Sichtbereich nicht angelegt ist.
    GleichsetzenAussenUnbekannt {
        /// Das Teil.
        teil: Box<str>,
        /// Der Name außen.
        name: String,
    },
    /// Gleichgesetzte Größen haben verschiedene Dimensionen (gleiche Dimension wird
    /// umgerechnet).
    EinheitUngleich {
        /// Das Teil.
        teil: Box<str>,
        /// Größe im Baustein.
        innen: String,
        /// Größe außen.
        aussen: String,
        /// Die Einheiten innen und außen.
        einheiten: Box<[String; 2]>,
    },
    /// Die Bereiche gleichgesetzter Größen haben keinen gemeinsamen Wert.
    BereichLeer {
        /// Das Teil.
        teil: Box<str>,
        /// Größe im Baustein.
        innen: String,
        /// Größe außen.
        aussen: String,
    },
    /// Die Bereiche der Größe im Baustein und der Größe außen haben verschiedene Wertarten:
    /// einer ist positiv, der andere mit Vorzeichen. Hat nur eine Seite einen Bereich, gilt
    /// er für die Größe außen.
    WertartUngleich {
        /// Das Teil.
        teil: Box<str>,
        /// Größe im Baustein.
        innen: String,
        /// Größe außen.
        aussen: String,
        /// Die Wertarten innen und außen.
        wertarten: [Wertart; 2],
    },
    /// Dieselbe Größe im Baustein ist zweimal gleichgesetzt.
    InnenDoppelt {
        /// Das Teil.
        teil: Box<str>,
        /// Die Größe im Baustein.
        name: String,
    },
    /// Eine geteilte Laufgröße des Bausteins ist gleichgesetzt; sie ist für alle Teile
    /// dieselbe.
    LaufGleichgesetzt {
        /// Das Teil.
        teil: Box<str>,
        /// Die Laufgröße im Baustein.
        name: String,
    },
    /// Gleichgesetzte Größen sind nicht beide Zahlen oder beide Verläufe über derselben
    /// geteilten Laufgröße.
    VerlaufUngleich {
        /// Das Teil.
        teil: Box<str>,
        /// Größe im Baustein.
        innen: String,
        /// Größe außen.
        aussen: String,
        /// Je Seite die Laufgröße, über der sie verläuft; `None` für eine Zahl.
        laeufe: Box<[Option<String>; 2]>,
    },
    /// Ein Teil heißt wie eine Größe im selben Sichtbereich.
    TeilWieGroesse {
        /// Der Name.
        name: String,
    },
    /// Zwei Teile im selben Sichtbereich heißen gleich.
    TeilDoppelt {
        /// Der Name.
        name: String,
    },
    /// Eine `part`-Zeile ist nicht von der Form `name: Baustein (innen = außen, ...)`.
    TeilUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
    /// Eine Auswahl wird an eine Auswahl mit anderen Zeilen (oder anderer Reihenfolge)
    /// übergeben, oder an etwas, das keine Auswahl ist.
    AuswahlUngleich {
        /// Name des Teils.
        teil: Box<str>,
        /// Name der Auswahl im Baustein.
        innen: String,
        /// Name außen.
        aussen: String,
    },
    /// Gleichgesetzte Größen haben verschiedene Wertemengen (ganz, Liste).
    WertemengeUngleich {
        /// Name des Teils.
        teil: Box<str>,
        /// Name der Größe im Baustein.
        innen: String,
        /// Name der Größe außen.
        aussen: String,
    },
    /// In einer Anschlussart steht etwas anderes als `quantity` und `flow`.
    VerbotenInArt {
        /// Das Schlüsselwort.
        wort: String,
        /// Die Art.
        art: String,
    },
    /// `flow` steht außerhalb einer Anschlussart.
    FlussAusserhalbArt,
    /// `port a: Art` nennt eine Art, die es nicht gibt (oder die die Datei nicht sieht).
    UnbekannteArt {
        /// Der Name der Art.
        name: String,
    },
    /// Ein Fluss hat einen positiven Bereich; Flüsse haben immer ein Vorzeichen.
    FlussPositiv {
        /// Das Glied.
        name: String,
    },
    /// Eine Übergabe verbindet zwei Anschlüsse verschiedener Art.
    ArtUngleich {
        /// Das Teil.
        teil: Box<str>,
        /// Anschluss im Baustein.
        innen: Box<str>,
        /// Anschluss außen.
        aussen: Box<str>,
        /// Die Arten innen und außen.
        arten: Box<[String; 2]>,
    },
    /// Eine Übergabe verbindet einen Anschluss mit Art und etwas ohne diese Art (eine
    /// Größe oder einen tieferen Pfad).
    KeinBuendel {
        /// Das Teil.
        teil: Box<str>,
        /// Anschluss im Baustein.
        innen: Box<str>,
        /// Was außen steht.
        aussen: Box<str>,
        /// Die Art des Anschlusses innen.
        art: Box<str>,
    },
}

impl fmt::Display for BausteinFehler {
    #[expect(
        clippy::too_many_lines,
        reason = "eine Meldung je Variante, jede für sich kurz"
    )]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnbekannterBaustein { name } => {
                schreibe!(
                    f,
                    "Baustein \"{name}\" gibt es nicht; anlegen mit component {name} … end oder holen mit import \"datei.wn\": {name}",
                    "component \"{name}\" does not exist; define it with component {name} … end or get it with import \"file.wn\": {name}"
                )
            }
            Self::BausteinSpaeter { name, zeile } => schreibe!(
                f,
                "Baustein \"{name}\" steht erst in Zeile {zeile}, er muss vor seiner Verwendung stehen",
                "component \"{name}\" only appears in line {zeile}, it must come before its use"
            ),
            Self::BausteinDoppelt { name } => {
                schreibe!(
                    f,
                    "Baustein \"{name}\" ist doppelt angelegt; einen der beiden umbenennen",
                    "component \"{name}\" is defined twice; rename one of the two"
                )
            }
            Self::EndeFehlt { baustein } => {
                schreibe!(
                    f,
                    "Baustein \"{baustein}\" endet nicht mit `end`; die Zeile end hinter seine letzte Zeile setzen",
                    "component \"{baustein}\" does not end with `end`; put the line end after its last line"
                )
            }
            Self::EndeAllein => schreibe!(
                f,
                "`end` steht außerhalb eines Bausteins; die Zeile löschen oder davor component Name schreiben",
                "`end` is outside a component; delete the line or write component Name before it"
            ),
            Self::VerbotenImBaustein { wort, baustein } => schreibe!(
                f,
                "\"{wort}\" ist im Baustein \"{baustein}\" nicht erlaubt, dort stehen nur `quantity`, `port`, `block` und `part`",
                "\"{wort}\" is not allowed in component \"{baustein}\", only `quantity`, `port`, `block` and `part` go there"
            ),
            Self::AnschlussAusserhalb => schreibe!(
                f,
                "`port` gibt es nur in einem Baustein; außerhalb heißt die Zeile `quantity`",
                "`port` only exists in a component; outside, the line is called `quantity`"
            ),
            Self::BausteinKreis { kreis } => {
                schreibe!(
                    f,
                    "Baustein enthält sich selbst: {}",
                    "component contains itself: {}",
                    kreis.join(" > ")
                )
            }
            Self::GleichsetzenInnenUnbekannt { teil, name } => schreibe!(
                f,
                "Teil \"{teil}\": Baustein hat keine Größe \"{name}\" zum Gleichsetzen",
                "part \"{teil}\": component has no quantity \"{name}\" to equate"
            ),
            Self::GleichsetzenAussenUnbekannt { teil, name } => schreibe!(
                f,
                "Teil \"{teil}\": Größe \"{name}\" zum Gleichsetzen ist nicht angelegt",
                "part \"{teil}\": quantity \"{name}\" to equate is not defined"
            ),
            Self::EinheitUngleich {
                teil,
                innen,
                aussen,
                einheiten,
            } => {
                let [einheit_innen, einheit_aussen] = einheiten.as_ref();
                schreibe!(
                    f,
                    "Teil \"{teil}\": {teil}.{innen} [{einheit_innen}] und {aussen} [{einheit_aussen}] haben verschiedene Dimensionen und lassen sich nicht ineinander umrechnen",
                    "part \"{teil}\": {teil}.{innen} [{einheit_innen}] and {aussen} [{einheit_aussen}] have different dimensions and cannot be converted into each other"
                )
            }
            Self::BereichLeer {
                teil,
                innen,
                aussen,
            } => schreibe!(
                f,
                "Teil \"{teil}\": Bereiche von {teil}.{innen} und {aussen} haben keinen gemeinsamen Wert",
                "part \"{teil}\": ranges of {teil}.{innen} and {aussen} have no common value"
            ),
            Self::WertartUngleich {
                teil,
                innen,
                aussen,
                wertarten: [wertart_innen, wertart_aussen],
            } => schreibe!(
                f,
                "Teil \"{teil}\": {teil}.{innen} ist {} und {aussen} ist {}; gleichgesetzte Größen brauchen dieselbe Wertart",
                "part \"{teil}\": {teil}.{innen} is {} and {aussen} is {}; equated quantities need the same value kind",
                wertart_wort(*wertart_innen),
                wertart_wort(*wertart_aussen)
            ),
            Self::InnenDoppelt { teil, name } => schreibe!(
                f,
                "Teil \"{teil}\": {teil}.{name} ist zweimal gleichgesetzt",
                "part \"{teil}\": {teil}.{name} is equated twice"
            ),
            Self::LaufGleichgesetzt { teil, name } => schreibe!(
                f,
                "Teil \"{teil}\": {name} ist eine geteilte Laufgröße und für alle Teile dieselbe; nicht gleichsetzen",
                "part \"{teil}\": {name} is a shared domain and the same for all parts; do not equate it"
            ),
            Self::VerlaufUngleich {
                teil,
                innen,
                aussen,
                laeufe,
            } => {
                let art = |lauf: &Option<String>| match lauf {
                    None => t!("eine Zahl", "a number").to_owned(),
                    Some(l) => formatiere!("ein Verlauf über {}", "a field over {}", l),
                };
                let [i, a] = laeufe.as_ref();
                let (i, a) = (art(i), art(a));
                schreibe!(
                    f,
                    "Teil \"{teil}\": {teil}.{innen} ist {i}, \"{aussen}\" ist {a}; gleichsetzen lassen sich nur Zahlen oder Verläufe über derselben Laufgröße",
                    "part \"{teil}\": {teil}.{innen} is {i}, \"{aussen}\" is {a}; only numbers or fields over the same domain can be equated"
                )
            }
            Self::TeilWieGroesse { name } => {
                schreibe!(
                    f,
                    "Teil \"{name}\" heißt wie eine Größe; Teil oder Größe umbenennen",
                    "part \"{name}\" is named like a quantity; rename the part or the quantity"
                )
            }
            Self::TeilDoppelt { name } => schreibe!(
                f,
                "Teil \"{name}\" ist doppelt angelegt; eines der beiden umbenennen",
                "part \"{name}\" is defined twice; rename one of the two"
            ),
            Self::TeilUnlesbar { text } => schreibe!(
                f,
                "\"{text}\" ist nicht von der Form name: Baustein (innen = außen, ...)",
                "\"{text}\" is not of the form name: component (inner = outer, ...)"
            ),
            Self::AuswahlUngleich {
                teil,
                innen,
                aussen,
            } => paar(
                f,
                teil,
                innen,
                aussen,
                t!(
                    "haben nicht dieselben Zeilen in derselben Reihenfolge",
                    "do not have the same rows in the same order"
                ),
            ),
            Self::WertemengeUngleich {
                teil,
                innen,
                aussen,
            } => paar(
                f,
                teil,
                innen,
                aussen,
                t!(
                    "haben verschiedene Wertemengen",
                    "have different value sets"
                ),
            ),
            Self::VerbotenInArt { wort, art } => schreibe!(
                f,
                "\"{wort}\" ist in der Anschlussart \"{art}\" nicht erlaubt, dort stehen nur `quantity` und `flow`",
                "\"{wort}\" is not allowed in connector \"{art}\", only `quantity` and `flow` go there"
            ),
            Self::FlussAusserhalbArt => schreibe!(
                f,
                "`flow` gibt es nur in einer Anschlussart (connector … end); im Baustein heißt die Zeile `port` oder `quantity`",
                "`flow` only exists in a connector (connector … end); in a component the line is called `port` or `quantity`"
            ),
            Self::UnbekannteArt { name } => schreibe!(
                f,
                "Anschlussart \"{name}\" gibt es nicht; anlegen mit connector {name} … end oder holen mit import \"datei.wn\": {name}",
                "connector \"{name}\" does not exist; define it with connector {name} … end or get it with import \"file.wn\": {name}"
            ),
            Self::FlussPositiv { name } => schreibe!(
                f,
                "Fluss \"{name}\" hat einen positiven Bereich; ein Fluss hat immer ein Vorzeichen, ohne Bereich gilt ..",
                "flow \"{name}\" has a positive range; a flow is always signed, without a range .. applies"
            ),
            Self::ArtUngleich {
                teil,
                innen,
                aussen,
                arten,
            } => {
                let [art_innen, art_aussen] = arten.as_ref();
                schreibe!(
                    f,
                    "Teil \"{teil}\": {teil}.{innen} ist ein {art_innen}, {aussen} ein {art_aussen}; verbinden lassen sich nur Anschlüsse gleicher Art",
                    "part \"{teil}\": {teil}.{innen} is a {art_innen}, {aussen} a {art_aussen}; only connectors of the same kind can be connected"
                )
            }
            Self::KeinBuendel {
                teil,
                innen,
                aussen,
                art,
            } => schreibe!(
                f,
                "Teil \"{teil}\": {teil}.{innen} ist ein Anschluss der Art {art}, {aussen} ist keiner; einzelne Glieder verbindet {innen}.Glied = …",
                "part \"{teil}\": {teil}.{innen} is a connector of kind {art}, {aussen} is not; single members are connected with {innen}.member = …"
            ),
        }
    }
}

impl Error for BausteinFehler {}

/// Farbe eines Bausteins bei der Suche nach Kreisen.
#[derive(Clone, Copy, PartialEq)]
enum Farbe {
    Neu,
    Offen,
    Fertig,
}

/// Ein Baustein, wie er in der Datei steht, noch ungelesen.
#[derive(Clone)]
pub(crate) struct RohBaustein<'a> {
    /// Name, gefaltet.
    pub(crate) name: String,
    /// Der Name im Text.
    pub(crate) name_stueck: &'a str,
    /// Datei des Bausteins.
    pub(crate) datei: Datei,
    /// Zeile von `component`.
    pub(crate) zeile: usize,
    /// Zeile von `end` (fehlt sie, die letzte Zeile des Bausteins).
    pub(crate) ende: usize,
    /// Die Zeilen zwischen `component` und `end`.
    pub(crate) zeilen: Vec<Zeile<'a>>,
    /// Sein Abschnitt `symbol`.
    pub(crate) symbol: RohBild<'a>,
    /// Seine Werkzeugabschnitte.
    pub(crate) werkzeuge: Vec<RohWerkzeug<'a>>,
    /// Der Baustein hat einen Fehler in seiner Gliederung (Kopf, `end`, Verbotenes, Kreis)
    /// und wird nicht verwendet.
    pub(crate) kaputt: bool,
    /// Baustein (`component`) oder Anschlussart (`connector`).
    pub(crate) art: Rohart,
}

/// Was zwischen Kopf und `end` steht: ein Baustein oder eine Anschlussart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rohart {
    /// `component … end`.
    Baustein,
    /// `connector … end` ([`crate::anschlussart`]).
    Anschlussart,
    /// `domain Time [s]` ohne Spanne auf oberster Ebene: eine geteilte Laufgröße
    /// ([`crate::feld::GeteilterLauf`]), eine einzige Zeile.
    Laufgroesse,
}

impl Rohart {
    /// Die Art zum Schlüsselwort der Kopfzeile.
    pub(crate) fn von(wort: &str) -> Option<Self> {
        match wort {
            "component" => Some(Self::Baustein),
            CONNECTOR => Some(Self::Anschlussart),
            _ => None,
        }
    }
}

/// Die Datei, aufgeteilt in Bausteine und die Zeilen des Modells selbst.
pub(crate) struct Gliederung<'a> {
    /// Bausteine in der Reihenfolge der Datei.
    pub(crate) bausteine: Vec<RohBaustein<'a>>,
    /// Zeilen außerhalb aller Bausteine.
    pub(crate) wurzel: Vec<Zeile<'a>>,
    /// Die Abschnitte `question` außerhalb aller Bausteine, in der Reihenfolge der Datei.
    pub(crate) fragen: Vec<RohFrage<'a>>,
    /// Die Werkzeugabschnitte außerhalb aller Bausteine, in der Reihenfolge der Datei.
    pub(crate) werkzeuge: Vec<RohWerkzeug<'a>>,
}

/// Was in einem Baustein nicht stehen darf.
pub(crate) const VERBOTEN_IM_BAUSTEIN: [&str; 6] = [
    "component",
    CONNECTOR,
    "data",
    "uncertainty",
    "row",
    "import",
];

/// Was in einer Anschlussart stehen darf.
pub(crate) const ERLAUBT_IN_ART: [&str; 2] = ["quantity", FLOW];

/// Die Abschnitte, die bis zu ihrem `end` reichen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Abschnittsart {
    /// `symbol`: das Symbol eines Bausteins.
    Symbol,
}

impl Abschnittsart {
    fn von(wort_normal: &str) -> Option<Self> {
        match wort_normal {
            SYMBOL => Some(Self::Symbol),
            _ => None,
        }
    }

    fn zweiter(self) -> LeseUrsache {
        match self {
            Self::Symbol => SymbolFehler::ZweiterAbschnitt.into(),
        }
    }

    fn ende_fehlt(self) -> LeseUrsache {
        match self {
            Self::Symbol => SymbolFehler::EndeFehlt.into(),
        }
    }

    fn als_name(self) -> LeseUrsache {
        match self {
            Self::Symbol => SymbolFehler::AlsName.into(),
        }
    }
}

/// Der offene Abschnitt: seine Kopfzeile, ob seine Zeilen zählen (ein zweiter Abschnitt
/// derselben Art und ein `symbol` außerhalb eines Bausteins zählen nicht) und seine Art.
type Offen<'a> = (Zeile<'a>, bool, Abschnittsart);

/// Nimmt eine Zeile, die zu einem Abschnitt `symbol` gehört: seine Kopfzeile,
/// seine Zeilen und sein `end`. `offen` ist der offene Abschnitt, `goal` der Abschnitt
/// dieser Art an der Ebene (`None`: Die Ebene hat keinen solchen, das ist `symbol`
/// außerhalb eines Bausteins). `false`, wenn die Zeile nicht dazugehört: Vor `component`
/// endet ein Abschnitt ohne `end` mit einem Fehler.
fn nimm_abschnittszeile<'a>(
    zeile: &Zeile<'a>,
    wort_normal: &str,
    offen: &mut Option<Offen<'a>>,
    ziel: Option<&mut RohBild<'a>>,
    sammler: &mut Sammler<'_, '_>,
) -> Result<bool, Abbruch> {
    let unerwartet = |sammler: &mut Sammler<'_, '_>| {
        if zeile.rest.is_empty() {
            return Ok(());
        }
        sammler.melde(roh(
            zeile.rest,
            LeseUrsache::UnerwarteterText {
                text: zeile.rest.to_owned(),
            },
        ))
    };
    let Some((kopf, zaehlt, art)) = *offen else {
        let Some(art) = Abschnittsart::von(wort_normal) else {
            return Ok(false);
        };
        let zaehlt = ziel.as_ref().is_some_and(|z| z.kopf.is_none());
        let fehler = match &ziel {
            None => Some(SymbolFehler::AusserhalbBaustein.into()),
            Some(_) if !zaehlt => Some(art.zweiter()),
            Some(_) => None,
        };
        if let (true, Some(ziel)) = (zaehlt, ziel) {
            ziel.kopf = Some(*zeile);
            ziel.ende = zeile.nummer;
        }
        *offen = Some((*zeile, zaehlt, art));
        if let Some(fehler) = fehler {
            sammler.melde(roh(zeile.wort, fehler))?;
        }
        unerwartet(sammler)?;
        return Ok(true);
    };
    if Rohart::von(wort_normal).is_some() {
        *offen = None;
        sammler.melde(roh(kopf.wort, art.ende_fehlt()))?;
        return Ok(false);
    }
    let ziel = ziel.filter(|_| zaehlt);
    if wort_normal == "end" {
        *offen = None;
        if let Some(ziel) = ziel {
            ziel.ende = zeile.nummer;
        }
        unerwartet(sammler)?;
    } else if let Some(ziel) = ziel {
        ziel.ende = zeile.nummer;
        ziel.zeilen.push(*zeile);
    }
    Ok(true)
}

/// Teilt die Zeilen in Bausteine und den Rest. Prüft `component` und `end`, doppelte
/// Bausteine und Verbotenes im Baustein. Ein Baustein mit Fehler wird als `kaputt`
/// vermerkt, ein zweiter gleichen Namens fällt weg.
#[expect(clippy::too_many_lines, reason = "ein Zweig je Zustand der Gliederung")]
pub(crate) fn gliedere<'a>(
    zeilen: &[Zeile<'a>],
    sammler: &mut Sammler<'_, '_>,
) -> Result<Gliederung<'a>, Abbruch> {
    let mut gliederung = Gliederung {
        bausteine: Vec::new(),
        wurzel: Vec::new(),
        fragen: Vec::new(),
        werkzeuge: Vec::new(),
    };
    // Der offene Werkzeugabschnitt.
    let mut offenes_werkzeug: Option<RohWerkzeug<'a>> = None;
    // Der offene Baustein und ob er ein zweiter gleichen Namens ist.
    let mut offen: Option<(RohBaustein<'a>, bool)> = None;
    let mut namen = HashSet::new();
    // Der offene Abschnitt `symbol`, siehe `nimm_abschnittszeile`.
    let mut im_abschnitt: Option<Offen<'a>> = None;
    // Die offene Frage und ob sie zählt (in einem Baustein zählt sie nicht).
    let mut offene_frage: Option<(RohFrage<'a>, bool)> = None;
    for zeile in zeilen {
        let wort_normal = zeile.wort;
        // Eine Frage reicht bis zu ihrem `ende`; vor `baustein` und der nächsten `frage`
        // endet sie ohne `ende` mit einem Fehler.
        if let Some((mut frage, zaehlt)) = offene_frage.take() {
            if let Some((baustein, _)) = &mut offen {
                baustein.ende = zeile.nummer;
            }
            if Rohart::von(wort_normal).is_some() || wort_normal == FRAGE {
                sammler.melde(roh(frage.kopf.wort, FragenFehler::EndeFehlt))?;
                frage.kaputt = true;
                if zaehlt {
                    gliederung.fragen.push(frage);
                }
            } else {
                frage.ende = zeile.nummer;
                if wort_normal == "end" {
                    if !zeile.rest.is_empty() {
                        frage.kaputt = true;
                        sammler.melde(roh(
                            zeile.rest,
                            LeseUrsache::UnerwarteterText {
                                text: zeile.rest.to_owned(),
                            },
                        ))?;
                    }
                    if zaehlt {
                        gliederung.fragen.push(frage);
                    }
                } else {
                    frage.zeilen.push(*zeile);
                    offene_frage = Some((frage, zaehlt));
                }
                continue;
            }
        }
        if let Some(mut werkzeug) = offenes_werkzeug.take() {
            if let Some((baustein, _)) = &mut offen {
                baustein.ende = zeile.nummer;
            }
            if Rohart::von(wort_normal).is_some() {
                // Ohne `end` endet der Abschnitt vor dem nächsten Baustein.
                werkzeug.kaputt = true;
                sammler.melde(roh(
                    werkzeug.kopf.wort,
                    Rahmenfehler::EndeFehlt {
                        wort: werkzeug.art.wort(),
                    },
                ))?;
                lege_werkzeug_ab(werkzeug, &mut offen, &mut gliederung);
            } else {
                werkzeug.ende = zeile.nummer;
                if wort_normal == "end" {
                    if !zeile.rest.is_empty() {
                        werkzeug.kaputt = true;
                        sammler.melde(roh(
                            zeile.rest,
                            LeseUrsache::UnerwarteterText {
                                text: zeile.rest.to_owned(),
                            },
                        ))?;
                    }
                    lege_werkzeug_ab(werkzeug, &mut offen, &mut gliederung);
                } else {
                    werkzeug.zeilen.push(*zeile);
                    offenes_werkzeug = Some(werkzeug);
                }
                continue;
            }
        }
        if im_abschnitt.is_none()
            && let Some(art) = Werkzeugart::von(wort_normal)
        {
            if zeile.rest.starts_with(':') {
                // Gemeint ist eine Zeile dieses Namens, kein Abschnitt.
                sammler.melde(roh(zeile.wort, Rahmenfehler::AlsName { wort: art.wort() }))?;
                continue;
            }
            if let Some((baustein, _)) = &mut offen {
                baustein.ende = zeile.nummer;
            }
            offenes_werkzeug = Some(RohWerkzeug {
                art,
                kopf: *zeile,
                zeilen: Vec::new(),
                ende: zeile.nummer,
                kaputt: false,
            });
            continue;
        }
        if im_abschnitt.is_none() && wort_normal == FRAGE {
            if zeile.rest.starts_with(':') {
                // Gemeint ist eine Zeile namens `frage`, kein Abschnitt.
                sammler.melde(roh(zeile.wort, FragenFehler::AlsName))?;
                continue;
            }
            let zaehlt = match &mut offen {
                Some((baustein, _)) => {
                    baustein.ende = zeile.nummer;
                    baustein.kaputt = true;
                    sammler.melde(roh(
                        zeile.wort,
                        FragenFehler::ImBaustein {
                            baustein: baustein.name.clone(),
                        },
                    ))?;
                    false
                }
                None => true,
            };
            offene_frage = Some((
                RohFrage {
                    kopf: *zeile,
                    zeilen: Vec::new(),
                    ende: zeile.nummer,
                    kaputt: false,
                },
                zaehlt,
            ));
            continue;
        }
        if im_abschnitt.is_none()
            && zeile.rest.starts_with(':')
            && let Some(art) = Abschnittsart::von(wort_normal)
        {
            // Gemeint ist eine Zeile namens `symbol` (etwa in einem Katalog), kein Abschnitt:
            // ein Fehler an der Zeile, und was folgt, wird gelesen wie ohne sie.
            sammler.melde(roh(zeile.wort, art.als_name()))?;
            continue;
        }
        let art = im_abschnitt
            .map(|(_, _, art)| art)
            .or_else(|| Abschnittsart::von(wort_normal));
        if let Some(art) = art {
            let ziel = match (&mut offen, art) {
                (Some((baustein, _)), Abschnittsart::Symbol) => {
                    baustein.ende = zeile.nummer;
                    Some(&mut baustein.symbol)
                }
                (None, Abschnittsart::Symbol) => None,
            };
            if nimm_abschnittszeile(zeile, wort_normal, &mut im_abschnitt, ziel, sammler)? {
                continue;
            }
        }
        match (wort_normal, offen.take()) {
            ("end", None) => sammler.melde(roh(zeile.wort, BausteinFehler::EndeAllein))?,
            ("end", Some((mut baustein, doppelt))) => {
                baustein.ende = zeile.nummer;
                if !zeile.rest.is_empty() {
                    baustein.kaputt = true;
                    sammler.melde(roh(
                        zeile.rest,
                        LeseUrsache::UnerwarteterText {
                            text: zeile.rest.to_owned(),
                        },
                    ))?;
                }
                if !doppelt {
                    gliederung.bausteine.push(baustein);
                }
            }
            (kopfwort, None) if Rohart::von(kopfwort).is_some() => {
                let art = Rohart::von(kopfwort).unwrap_or(Rohart::Baustein);
                let (name, name_stueck, mut kaputt) = match baustein_name(zeile) {
                    Ok((name, stueck)) => (name, stueck, false),
                    Err(fehler) => {
                        let stueck = zeile.rest.split_whitespace().next().unwrap_or(zeile.wort);
                        sammler.melde(fehler)?;
                        (gefaltet(stueck).into_owned(), stueck, true)
                    }
                };
                let doppelt = !kaputt && !namen.insert(name.clone());
                if doppelt {
                    kaputt = true;
                    sammler.melde(roh(
                        name_stueck,
                        BausteinFehler::BausteinDoppelt { name: name.clone() },
                    ))?;
                }
                offen = Some((
                    RohBaustein {
                        name,
                        name_stueck,
                        datei: zeile.datei,
                        zeile: zeile.nummer,
                        ende: zeile.nummer,
                        zeilen: Vec::new(),
                        symbol: RohBild::default(),
                        werkzeuge: Vec::new(),
                        kaputt,
                        art,
                    },
                    doppelt,
                ));
            }
            (_, Some((mut baustein, doppelt))) => {
                baustein.ende = zeile.nummer;
                if baustein.art == Rohart::Anschlussart && !ERLAUBT_IN_ART.contains(&wort_normal) {
                    baustein.kaputt = true;
                    sammler.melde(roh(
                        zeile.wort,
                        BausteinFehler::VerbotenInArt {
                            wort: zeile.wort.to_owned(),
                            art: baustein.name.clone(),
                        },
                    ))?;
                } else if baustein.art == Rohart::Baustein && wort_normal == FLOW {
                    baustein.kaputt = true;
                    sammler.melde(roh(zeile.wort, BausteinFehler::FlussAusserhalbArt))?;
                } else if VERBOTEN_IM_BAUSTEIN.contains(&wort_normal) {
                    baustein.kaputt = true;
                    sammler.melde(roh(
                        zeile.wort,
                        BausteinFehler::VerbotenImBaustein {
                            wort: zeile.wort.to_owned(),
                            baustein: baustein.name.clone(),
                        },
                    ))?;
                } else {
                    baustein.zeilen.push(*zeile);
                }
                offen = Some((baustein, doppelt));
            }
            (FLOW, None) => sammler.melde(roh(zeile.wort, BausteinFehler::FlussAusserhalbArt))?,
            ("domain", None) if crate::lesen::feld::ohne_spanne(zeile.rest).is_some() => {
                let stueck = crate::lesen::feld::ohne_spanne(zeile.rest).unwrap_or(zeile.rest);
                let name = gefaltet(stueck).into_owned();
                let doppelt = !namen.insert(name.clone());
                if doppelt {
                    sammler.melde(roh(
                        stueck,
                        BausteinFehler::BausteinDoppelt { name: name.clone() },
                    ))?;
                } else {
                    gliederung.bausteine.push(RohBaustein {
                        name,
                        name_stueck: stueck,
                        datei: zeile.datei,
                        zeile: zeile.nummer,
                        ende: zeile.nummer,
                        zeilen: vec![*zeile],
                        symbol: RohBild::default(),
                        werkzeuge: Vec::new(),
                        kaputt: false,
                        art: Rohart::Laufgroesse,
                    });
                }
            }
            (_, None) => gliederung.wurzel.push(*zeile),
        }
    }
    if let Some((kopf, _, art)) = im_abschnitt {
        sammler.melde(roh(kopf.wort, art.ende_fehlt()))?;
    }
    if let Some(mut werkzeug) = offenes_werkzeug {
        werkzeug.kaputt = true;
        sammler.melde(roh(
            werkzeug.kopf.wort,
            Rahmenfehler::EndeFehlt {
                wort: werkzeug.art.wort(),
            },
        ))?;
        lege_werkzeug_ab(werkzeug, &mut offen, &mut gliederung);
    }
    if let Some((mut frage, zaehlt)) = offene_frage {
        sammler.melde(roh(frage.kopf.wort, FragenFehler::EndeFehlt))?;
        frage.kaputt = true;
        if zaehlt {
            gliederung.fragen.push(frage);
        }
    }
    if let Some((mut baustein, doppelt)) = offen {
        baustein.kaputt = true;
        sammler.melde(roh(
            baustein.name_stueck,
            BausteinFehler::EndeFehlt {
                baustein: baustein.name.clone(),
            },
        ))?;
        if !doppelt {
            gliederung.bausteine.push(baustein);
        }
    }
    Ok(gliederung)
}

/// Liest eine Anschlussart: Zeilen `quantity` und `flow`. Ein Fluss ohne Bereich bekommt
/// `..`, einer mit positivem Bereich ist ein Fehler. `None`, wenn eine Zeile fehlerhaft ist
/// (gemeldet).
pub(crate) fn lies_art(
    roh: &RohBaustein<'_>,
    vorlagen: &Vorlagen,
    sammler: &mut Sammler<'_, '_>,
) -> Result<Option<Anschlussart>, Abbruch> {
    if let Some(kopf) = roh.symbol.kopf {
        sammler.melde(crate::lesen::roh(
            kopf.wort,
            BausteinFehler::VerbotenInArt {
                wort: kopf.wort.to_owned(),
                art: roh.name.clone(),
            },
        ))?;
        return Ok(None);
    }
    if let Some(w) = roh.werkzeuge.first() {
        sammler.melde(crate::lesen::roh(
            w.kopf.wort,
            BausteinFehler::VerbotenInArt {
                wort: w.kopf.wort.to_owned(),
                art: roh.name.clone(),
            },
        ))?;
        return Ok(None);
    }
    // Ein eigener Bauer prüft Namen, Einheiten und Doppelte wie bei Größen.
    let mut pruefer = ModellBauer::neu();
    let mut glieder = Vec::new();
    let mut heil = true;
    for zeile in &roh.zeilen {
        let fluss = zeile.wort == FLOW;
        let ergebnis = crate::lesen::lies_groesse_teile(zeile.rest).and_then(|(groesse, teile)| {
            // Ein Glied darf über einer geteilten Laufgröße verlaufen, die die Datei sieht.
            let lauf = match teile.lauf {
                None => None,
                Some((lauf, stueck)) => Some(Arc::clone(
                    vorlagen.finde_lauf(lauf, roh.datei).ok_or_else(|| {
                        crate::lesen::roh(
                            stueck,
                            crate::modell::ModellFehler::Feld(Box::new(
                                crate::feld::FeldFehler::KeineLaufgroesse {
                                    feld: teile.name.to_owned(),
                                    name: lauf.to_owned(),
                                },
                            )),
                        )
                    })?,
                )),
            };
            if let Some(formel) = teile.formel {
                return Err(crate::lesen::roh(
                    formel,
                    LeseUrsache::UnerwarteterText {
                        text: formel.to_owned(),
                    },
                ));
            }
            let groesse = match (fluss, groesse.bereich()) {
                (true, None) => groesse.mit_bereich(Bereich::frei()),
                (true, Some(b)) if b.wertart() == Wertart::Positiv => {
                    return Err(crate::lesen::roh(
                        teile.bereich().unwrap_or(teile.name),
                        BausteinFehler::FlussPositiv {
                            name: teile.name.to_owned(),
                        },
                    ));
                }
                _ => groesse,
            };
            let id = pruefer
                .groesse(groesse)
                .map_err(|f| crate::lesen::roh(teile.stueck_fuer(&f), f))?;
            Ok((id, lauf))
        });
        match sammler.element(zeile, ergebnis)? {
            Some((id, lauf)) => {
                if let Some(g) = pruefer.groesse_von(id) {
                    glieder.push(Glied::neu(g.clone(), fluss, lauf));
                }
            }
            None => heil = false,
        }
    }
    let fundort = sammler.fundort(roh.name_stueck, roh.zeile, roh.ende);
    Ok(heil.then(|| Anschlussart::neu(&roh.name, glieder, fundort)))
}

/// Legt einen geschlossenen Werkzeugabschnitt in den offenen Baustein oder ins Modell.
fn lege_werkzeug_ab<'a>(
    werkzeug: RohWerkzeug<'a>,
    offen: &mut Option<(RohBaustein<'a>, bool)>,
    gliederung: &mut Gliederung<'a>,
) {
    match offen {
        Some((baustein, _)) => baustein.werkzeuge.push(werkzeug),
        None => gliederung.werkzeuge.push(werkzeug),
    }
}

/// Name nach `component`: ein gültiger Name ohne weiteren Text. Gibt ihn gefaltet und als
/// Stück.
fn baustein_name<'a>(zeile: &Zeile<'a>) -> Result<(String, &'a str), Roh<'a>> {
    let rest = zeile.rest;
    let mut woerter = rest.split_whitespace();
    let name = woerter
        .next()
        .ok_or_else(|| roh(zeile.ganz, LeseUrsache::NameFehlt))?;
    if let Some(mehr) = woerter.next() {
        let text = umfasst(rest, mehr, rest);
        return Err(roh(
            text,
            LeseUrsache::UnerwarteterText {
                text: text.to_owned(),
            },
        ));
    }
    let gefaltet = pruefe_groessenname(name).an(name)?.into_owned();
    Ok((gefaltet, name))
}

/// Kopf einer `part`-Zeile: `name: Baustein (innen = außen, ...)`.
pub(crate) struct TeilKopf<'a> {
    ganz: &'a str,
    pub(crate) name: &'a str,
    pub(crate) baustein: &'a str,
    bindungen: &'a str,
}

/// Ein Paar `innen = außen` eines Teils: das ganze Paar, innen und außen als Stücke.
pub(crate) type Bindung<'a> = (&'a str, &'a str, &'a str);

impl<'a> TeilKopf<'a> {
    /// Die Paare `innen = außen` in der Klammer.
    pub(crate) fn bindungen(&self) -> impl Iterator<Item = Result<Bindung<'a>, Roh<'a>>> {
        let ganz = self.ganz;
        self.bindungen
            .split(',')
            .map(str::trim)
            .filter(|b| !b.is_empty())
            .map(move |bindung| {
                let unlesbar = || {
                    roh(
                        bindung,
                        BausteinFehler::TeilUnlesbar {
                            text: ganz.trim().to_owned(),
                        },
                    )
                };
                let (innen, aussen) = bindung.split_once('=').ok_or_else(unlesbar)?;
                let (innen, aussen) = (innen.trim(), aussen.trim());
                if innen.is_empty() || aussen.is_empty() {
                    return Err(unlesbar());
                }
                Ok((bindung, innen, aussen))
            })
    }
}

/// Liest den Kopf einer `part`-Zeile, ohne Namen nachzuschlagen.
pub(crate) fn lies_teil_kopf(rest: &str) -> Result<TeilKopf<'_>, Roh<'_>> {
    let (name, text) = name_und_rest(rest).an(rest)?;
    let unlesbar = |stueck| {
        roh(
            stueck,
            BausteinFehler::TeilUnlesbar {
                text: rest.trim().to_owned(),
            },
        )
    };
    let (baustein, klammer) = match text.split_once('(') {
        Some((baustein, klammer)) => {
            let innen = klammer
                .trim_end()
                .strip_suffix(')')
                .ok_or_else(|| unlesbar(klammer))?;
            (baustein.trim(), innen)
        }
        None => (text, ""),
    };
    if name.is_empty() || baustein.is_empty() || baustein.contains(char::is_whitespace) {
        return Err(unlesbar(rest));
    }
    Ok(TeilKopf {
        ganz: rest,
        name,
        baustein,
        bindungen: klammer,
    })
}

/// Prüft, dass kein Baustein sich selbst mittelbar oder unmittelbar enthält. Unbekannte
/// Bausteine und unlesbare `part`-Zeilen übergeht die Prüfung, sie meldet das Lesen. Jeder
/// Kreis wird einmal gemeldet (an der `part`-Zeile, die ihn schließt), seine Bausteine
/// werden `kaputt`.
pub(crate) fn pruefe_kreise(
    bausteine: &mut [RohBaustein<'_>],
    sicht: &Sicht,
    sammler: &mut Sammler<'_, '_>,
) -> Result<(), Abbruch> {
    while let Some((kreis, stueck)) = finde_kreis(bausteine, sicht) {
        let namen = kreis
            .iter()
            .filter_map(|k| bausteine.get(*k).map(|b| b.name.clone()))
            .collect();
        for k in &kreis {
            if let Some(b) = bausteine.get_mut(*k) {
                b.kaputt = true;
            }
        }
        sammler.melde(roh(stueck, BausteinFehler::BausteinKreis { kreis: namen }))?;
    }
    Ok(())
}

/// Ein Kreis unter den heilen Bausteinen: die Bausteine (der erste zuletzt noch einmal)
/// und der Name des Bausteins in der `part`-Zeile, die ihn schließt.
fn finde_kreis<'a>(bausteine: &[RohBaustein<'a>], sicht: &Sicht) -> Option<(Vec<usize>, &'a str)> {
    let index: HashMap<&str, usize> = bausteine
        .iter()
        .enumerate()
        .filter(|(_, b)| !b.kaputt)
        .map(|(i, b)| (b.name.as_str(), i))
        .collect();
    // Je Baustein die verwendeten Bausteine mit dem Namen in der `teil`-Zeile.
    let kanten: Vec<Vec<(usize, &'a str)>> = bausteine
        .iter()
        .map(|b| {
            if b.kaputt {
                return Vec::new();
            }
            b.zeilen
                .iter()
                .filter(|z| z.wort == "part")
                .filter_map(|z| {
                    let kopf = lies_teil_kopf(z.rest).ok()?;
                    let name = gefaltet(kopf.baustein);
                    let ziel = *index.get(name.as_ref())?;
                    let datei = bausteine.get(ziel)?.datei;
                    sicht
                        .sieht(b.datei, datei, &name)
                        .then_some((ziel, kopf.baustein))
                })
                .collect()
        })
        .collect();
    let mut farbe = vec![Farbe::Neu; bausteine.len()];
    for start in 0..bausteine.len() {
        if farbe.get(start) != Some(&Farbe::Neu) {
            continue;
        }
        // Tiefensuche ohne Rekursion: Knoten und nächste Kante.
        let mut stapel: Vec<(usize, usize)> = vec![(start, 0)];
        if let Some(f) = farbe.get_mut(start) {
            *f = Farbe::Offen;
        }
        while let Some(&mut (knoten, ref mut naechste)) = stapel.last_mut() {
            let kante = kanten.get(knoten).and_then(|k| k.get(*naechste)).copied();
            *naechste += 1;
            let Some((ziel, stueck)) = kante else {
                if let Some(f) = farbe.get_mut(knoten) {
                    *f = Farbe::Fertig;
                }
                stapel.pop();
                continue;
            };
            match farbe.get(ziel).copied() {
                Some(Farbe::Neu) => {
                    if let Some(f) = farbe.get_mut(ziel) {
                        *f = Farbe::Offen;
                    }
                    stapel.push((ziel, 0));
                }
                Some(Farbe::Offen) => {
                    let ab = stapel.iter().position(|(k, _)| *k == ziel).unwrap_or(0);
                    let mut kreis: Vec<usize> = stapel
                        .get(ab..)
                        .unwrap_or_default()
                        .iter()
                        .map(|(k, _)| *k)
                        .collect();
                    kreis.push(ziel);
                    return Some((kreis, stueck));
                }
                Some(Farbe::Fertig) | None => {}
            }
        }
    }
    None
}

/// Die gelesenen Bausteine als Vorlagen, dazu die Zeilen aller Bausteine der Datei.
#[derive(Default)]
pub(crate) struct Vorlagen {
    /// Je Baustein seine Datei, seine Zeile und, sobald fehlerfrei gelesen, seine Vorlage.
    bausteine: HashMap<String, (Datei, usize, Option<Arc<Vorlage>>)>,
    /// Die fehlerfrei gelesenen Bausteine in der Reihenfolge des Lesens.
    liste: TypVec<BausteinId, Baustein>,
    sicht: Sicht,
    /// Die fehlerfrei gelesenen Anschlussarten, nach Namen.
    arten: HashMap<String, Arc<Anschlussart>>,
    /// Dieselben in der Reihenfolge des Lesens.
    arten_liste: Vec<Arc<Anschlussart>>,
    /// Die fehlerfrei gelesenen geteilten Laufgrößen nach Datei und Namen (gefaltet, wie das
    /// Modell sie liest), mit ihrer Stelle.
    laeufe: HashMap<(Datei, String), (Arc<GeteilterLauf>, Fundort)>,
}

impl Vorlagen {
    /// Kennt die Namen und Zeilen aller Bausteine, noch ohne Vorlage.
    pub(crate) fn neu(bausteine: &[RohBaustein<'_>], sicht: Sicht) -> Self {
        Self {
            bausteine: bausteine
                .iter()
                .filter(|b| b.art != Rohart::Laufgroesse)
                .map(|b| (b.name.clone(), (b.datei, b.zeile, None)))
                .collect(),
            liste: TypVec::neu(),
            sicht,
            arten: HashMap::new(),
            arten_liste: Vec::new(),
            laeufe: HashMap::new(),
        }
    }

    /// Legt eine fehlerfrei gelesene geteilte Laufgröße der Datei `datei` unter dem Namen
    /// `name` (gefaltet) ab.
    pub(crate) fn lauf_ablegen(
        &mut self,
        datei: Datei,
        name: &str,
        lauf: GeteilterLauf,
        fundort: Fundort,
    ) {
        self.laeufe
            .insert((datei, name.to_owned()), (Arc::new(lauf), fundort));
    }

    /// Die geteilte Laufgröße `name`, wie die Datei `datei` sie sieht: eine eigene oder eine
    /// importierte. Eine fehlerhafte gilt als unbekannt.
    pub(crate) fn finde_lauf(&self, name: &str, datei: Datei) -> Option<&Arc<GeteilterLauf>> {
        let name = gefaltet(name.trim()).into_owned();
        let eigen = self.laeufe.get(&(datei, name.clone()));
        let ort = || {
            let ort = self.sicht.ort(datei, &name)?;
            self.laeufe.get(&(ort, name.clone()))
        };
        eigen.or_else(ort).map(|(l, _)| l)
    }

    /// Die geteilten Laufgrößen, die die gelesene Datei selbst anbietet oder importiert,
    /// je mit dem Namen dort und, für eine eigene, ihrer Stelle; nach Namen geordnet.
    pub(crate) fn laeufe_der_wurzel(&self) -> Vec<(String, Arc<GeteilterLauf>, Option<Fundort>)> {
        let mut liste: Vec<_> = self
            .laeufe
            .iter()
            .filter_map(|((datei, name), (lauf, fundort))| {
                let eigen = *datei == Datei::HAUPT;
                (eigen || self.sicht.ort(Datei::HAUPT, name) == Some(*datei)).then(|| {
                    (
                        name.clone(),
                        Arc::clone(lauf),
                        eigen.then(|| fundort.clone()),
                    )
                })
            })
            .collect();
        liste.sort_by(|a, b| a.0.cmp(&b.0));
        liste
    }

    /// Legt eine fehlerfrei gelesene Anschlussart ab.
    pub(crate) fn art_ablegen(&mut self, art: Anschlussart) {
        let art = Arc::new(art);
        self.arten.insert(art.name().to_owned(), Arc::clone(&art));
        self.arten_liste.push(art);
    }

    /// Die Anschlussart `name`, wie die Datei `datei` sie sieht: eine eigene (an jeder
    /// Stelle der Datei) oder eine importierte. Eine fehlerhafte gilt als unbekannt.
    pub(crate) fn finde_art(
        &self,
        name: &str,
        datei: Datei,
    ) -> Result<&Arc<Anschlussart>, BausteinFehler> {
        let name = gefaltet(name.trim());
        let unbekannt = || BausteinFehler::UnbekannteArt {
            name: name.to_string(),
        };
        let (ort, _, _) = self.bausteine.get(name.as_ref()).ok_or_else(unbekannt)?;
        if !self.sicht.sieht(datei, *ort, &name) {
            return Err(unbekannt());
        }
        self.arten.get(name.as_ref()).ok_or_else(unbekannt)
    }

    /// Die gelesenen Anschlussarten in der Reihenfolge des Lesens.
    pub(crate) fn arten(&self) -> Vec<Arc<Anschlussart>> {
        self.arten_liste.clone()
    }

    /// Legt die gelesene Vorlage eines Bausteins mit seiner Stelle ab und gibt ihm die
    /// nächste Kennung. `false`, wenn das nicht geht (zu viele Bausteine).
    pub(crate) fn ablegen(
        &mut self,
        name: &str,
        vorlage: Modell,
        fundort: Fundort,
        symbol: Symbol,
        beispiele: Vec<Beispielpunkt>,
    ) -> bool {
        let Some((datei, _, platz)) = self.bausteine.get_mut(name) else {
            return false;
        };
        let Some(id) = BausteinId::aus_nummer(self.liste.len()) else {
            return false;
        };
        let Some(vorlage) = Vorlage::neu(id, name, vorlage).map(Arc::new) else {
            return false;
        };
        let sichtbar = self.sicht.sieht(Datei::HAUPT, *datei, name);
        *platz = Some(Arc::clone(&vorlage));
        self.liste
            .anhaengen(Baustein::neu(vorlage, fundort, sichtbar, symbol, beispiele))
            .is_some()
    }

    /// Die abgelegten Bausteine, nach Kennung.
    pub(crate) fn in_bausteine(self) -> TypVec<BausteinId, Baustein> {
        self.liste
    }

    /// Vorlage für ein Teil in Zeile `row` der Datei `datei`. Ein Baustein derselben
    /// Datei muss vorher stehen, einer aus einer anderen Datei muss in einer Datei stehen,
    /// die diese nutzt; ein fehlerhafter Baustein hat keine Vorlage und gilt als unbekannt.
    fn finde(&self, name: &str, datei: Datei, zeile: usize) -> Result<&Vorlage, BausteinFehler> {
        let name = gefaltet(name);
        match self.bausteine.get(name.as_ref()) {
            Some((d, steht, _)) if *d == datei && *steht >= zeile => {
                Err(BausteinFehler::BausteinSpaeter {
                    name: name.into_owned(),
                    zeile: *steht,
                })
            }
            Some((d, _, Some(vorlage))) if self.sicht.sieht(datei, *d, &name) => {
                Ok(vorlage.as_ref())
            }
            Some(_) | None => Err(BausteinFehler::UnbekannterBaustein {
                name: name.into_owned(),
            }),
        }
    }
}

/// Liest eine `part`-Zeile und setzt die Vorlage in `bauer` ein. `teile` sind die Namen
/// der schon angelegten Teile dieses Sichtbereichs. Schlägt das Einsetzen fehl, nachdem das
/// Teil angelegt ist, ist `verdorben` danach wahr.
#[expect(
    clippy::too_many_lines,
    reason = "eine Prüfung je gleichgesetztem Paar"
)]
pub(crate) fn lies_teil<'a>(
    zeile: &Zeile<'a>,
    bauer: &mut ModellBauer,
    vorlagen: &Vorlagen,
    teile: &mut HashSet<Cow<'a, str>>,
    karten: &Karten<'_>,
    verdorben: &mut bool,
) -> Result<(), Roh<'a>> {
    let kopf = lies_teil_kopf(zeile.rest)?;
    let name = pruefe_groessenname(kopf.name).an(kopf.name)?;
    let am_namen = |f: BausteinFehler| roh(kopf.name, f);
    if bauer.groesse_id(&name).is_some() {
        return Err(am_namen(BausteinFehler::TeilWieGroesse {
            name: name.into_owned(),
        }));
    }
    if !teile.insert(name.clone()) {
        return Err(am_namen(BausteinFehler::TeilDoppelt {
            name: name.into_owned(),
        }));
    }
    let vorlage = vorlagen
        .finde(kopf.baustein, zeile.datei, zeile.nummer)
        .an(kopf.baustein)?;
    let netz = vorlage.modell();

    let mut gebunden: Vec<Option<GroesseId>> = vec![None; netz.groessen().len()];
    let mut gebunden_wahl: Vec<Option<AuswahlId>> = vec![None; netz.auswahlen().len()];
    let mut stellen = Vec::new();
    // Verbundene Anschlüsse mit Art: Platz außen, Platz des eigenen Bündels der Vorlage.
    let mut verbunden: Vec<(usize, usize)> = Vec::new();
    for bindung in kopf.bindungen() {
        let (paar, innen, aussen) = bindung?;
        stellen.push((Arc::from(gefaltet(innen).as_ref()), karten.stelle(paar)));
        if let Some(innen_platz) = eigenes_buendel(netz, innen) {
            let platz = binde_buendel(&name, innen_platz, aussen, netz, bauer, &mut gebunden)
                .map_err(|f| roh(paar, f))?;
            verbunden.push((platz, innen_platz));
            continue;
        }
        if let Some(innen_id) = netz.auswahl_id(innen) {
            binde_auswahl(&name, innen_id, aussen, netz, bauer, &mut gebunden_wahl).map_err(
                |f| {
                    let stueck = match &f {
                        BausteinFehler::GleichsetzenAussenUnbekannt { .. } => aussen,
                        _ => paar,
                    };
                    roh(stueck, f)
                },
            )?;
            continue;
        }
        let innen_id = netz.groesse_id(innen).ok_or_else(|| {
            roh(
                innen,
                BausteinFehler::GleichsetzenInnenUnbekannt {
                    teil: name.to_string().into(),
                    name: innen.to_owned(),
                },
            )
        })?;
        let aussen_id = bauer.groesse_id(aussen).ok_or_else(|| {
            roh(
                aussen,
                BausteinFehler::GleichsetzenAussenUnbekannt {
                    teil: name.to_string().into(),
                    name: aussen.to_owned(),
                },
            )
        })?;
        let am_paar = |f: BausteinFehler| roh(paar, f);
        let (Some(platz), Some(i), Some(a)) = (
            gebunden.get_mut(innen_id.nummer()),
            netz.groesse(innen_id),
            bauer.groesse_von(aussen_id),
        ) else {
            return Err(roh(
                innen,
                BausteinFehler::GleichsetzenInnenUnbekannt {
                    teil: name.into_owned().into(),
                    name: innen.to_owned(),
                },
            ));
        };
        if platz.is_some() {
            return Err(roh(
                innen,
                BausteinFehler::InnenDoppelt {
                    teil: name.into_owned().into(),
                    name: i.name().to_owned(),
                },
            ));
        }
        *platz = Some(aussen_id);
        // Gleiche Dimension genügt: Werte innen werden in die Einheit außen umgerechnet.
        let Some(umrechnung) = i.umrechnung_nach(a) else {
            return Err(am_paar(BausteinFehler::EinheitUngleich {
                teil: name.into_owned().into(),
                innen: i.name().to_owned(),
                aussen: a.name().to_owned(),
                einheiten: Box::new([i.einheit().to_owned(), a.einheit().to_owned()]),
            }));
        };
        let innen_umgerechnet = innen_in(i, umrechnung).map_err(|f| roh(paar, f))?;
        let i = &innen_umgerechnet;
        let schnitt = schnitt(&name, i, a).an(paar)?;
        // Die Wertemenge kommt von innen, wenn außen stetig ist.
        let menge = match (i.wertemenge(), a.wertemenge()) {
            (innen_menge, aussen_menge) if innen_menge == aussen_menge => None,
            (innen_menge, Wertemenge::Stetig) => Some(innen_menge.clone()),
            (Wertemenge::Stetig, _) => None,
            (Wertemenge::Ganz | Wertemenge::Liste(_), Wertemenge::Ganz | Wertemenge::Liste(_)) => {
                return Err(am_paar(BausteinFehler::WertemengeUngleich {
                    teil: name.into_owned().into(),
                    innen: i.name().to_owned(),
                    aussen: a.name().to_owned(),
                }));
            }
        };
        if let Some(bereich) = schnitt {
            bauer.setze_bereich(aussen_id, bereich);
        }
        if let Some(menge) = menge {
            bauer.setze_wertemenge(aussen_id, menge);
        }
    }

    // Geteilte Laufgrößen des Bausteins sind die des Modells (gleiche Herkunft).
    for (_, lauf) in netz.laeufe().alle().iter() {
        let Some(geteilt) = lauf.geteilt() else {
            continue;
        };
        let aussen = bauer
            .geteilter_lauf(geteilt, geteilt.groesse().name())
            .map_err(|f| roh(kopf.name, f))?;
        match gebunden.get_mut(lauf.groesse().nummer()) {
            Some(platz @ None) => *platz = Some(aussen),
            Some(Some(_)) => {
                return Err(am_namen(BausteinFehler::LaufGleichgesetzt {
                    teil: name.to_string().into(),
                    name: geteilt.groesse().name().to_owned(),
                }));
            }
            None => {}
        }
    }
    pruefe_verlaeufe(&name, netz, bauer, &gebunden).map_err(am_namen)?;
    let teil = bauer
        .teil(
            name.to_string(),
            (Arc::clone(vorlage.name()), vorlage.id()),
            None,
        )
        .an(kopf.name)?;
    bauer.fundort(
        Element::Teil(teil),
        Fundort {
            name: karten.stelle(kopf.name),
            zeilen: Spanne {
                erste: zeile.nummer,
                letzte: zeile.nummer,
            },
            teile: Box::default(),
        },
    );
    bauer.uebergabestellen(teil, stellen);
    let erster = bauer
        .setze_ein(vorlage, teil, &name, &gebunden, &gebunden_wahl)
        .map_err(|f| {
            *verdorben = true;
            roh(kopf.name, f)
        })?;
    for (aussen, innen) in verbunden {
        bauer.verbinde(aussen, erster + innen);
    }
    Ok(())
}

/// Gleichgesetzte Größen sind beide Zahlen oder beide Verläufe über derselben geteilten
/// Laufgröße (oder diese selbst).
fn pruefe_verlaeufe(
    teil: &str,
    netz: &Modell<Bausteinebene>,
    bauer: &ModellBauer,
    gebunden: &[Option<GroesseId>],
) -> Result<(), BausteinFehler> {
    use crate::feld::Feldrolle;
    for (nummer, aussen) in gebunden.iter().enumerate() {
        let Some(aussen) = *aussen else { continue };
        let Some(innen) = GroesseId::<Bausteinebene>::aus_nummer(nummer) else {
            continue;
        };
        let lauf_innen = netz.laeufe().rolle(innen).and_then(|r| {
            let l = netz.laeufe().lauf(r.lauf())?;
            Some((
                matches!(r, Feldrolle::Feld(_)),
                l.geteilt().map(|g| g.herkunft().clone()),
                l.groesse(),
            ))
        });
        let lauf_aussen = bauer.feldrolle(aussen).and_then(|r| {
            let l = bauer.lauf_von(r.lauf())?;
            Some((
                matches!(r, Feldrolle::Feld(_)),
                l.geteilt().map(|g| g.herkunft().clone()),
                l.groesse(),
            ))
        });
        let passt = match (&lauf_innen, &lauf_aussen) {
            (None, None) => true,
            (Some((fi, Some(hi), _)), Some((fa, Some(ha), _))) => fi == fa && hi == ha,
            _ => false,
        };
        if !passt {
            let name = |g: Option<&Groesse>| g.map(|g| g.name().to_owned());
            return Err(BausteinFehler::VerlaufUngleich {
                teil: teil.into(),
                innen: name(netz.groesse(innen)).unwrap_or_default(),
                aussen: name(bauer.groesse_von(aussen)).unwrap_or_default(),
                laeufe: Box::new([
                    lauf_innen.and_then(|(_, _, g)| name(netz.groesse(g))),
                    lauf_aussen.and_then(|(_, _, g)| name(bauer.groesse_von(g))),
                ]),
            });
        }
    }
    Ok(())
}

/// Der Platz des eigenen Anschlusses mit Art `name` in der Vorlage (nicht eines ihrer
/// Teile).
fn eigenes_buendel(netz: &Modell<Bausteinebene>, name: &str) -> Option<usize> {
    let name = gefaltet(name.trim());
    netz.buendel()
        .iter()
        .position(|b| b.teil().is_none() && b.name() == name.as_ref())
}

/// Bindet den eigenen Anschluss mit Art am Platz `innen` der Vorlage an den Anschluss
/// `aussen` derselben Art: einen eigenen der Ebene (`a`) oder den eines Teils (`f1.b`).
/// Die Glieder ohne Fluss werden gleichgesetzt; gibt den Platz außen.
fn binde_buendel(
    teil: &str,
    innen: usize,
    aussen: &str,
    netz: &Modell<Bausteinebene>,
    bauer: &ModellBauer,
    gebunden: &mut [Option<GroesseId>],
) -> Result<usize, BausteinFehler> {
    let Some(ib) = netz.buendel().get(innen) else {
        return Err(BausteinFehler::GleichsetzenInnenUnbekannt {
            teil: teil.into(),
            name: aussen.to_owned(),
        });
    };
    let aussen_name = gefaltet(aussen.trim());
    // Von außen nur eine Ebene tief: ein eigener Anschluss oder der eines Teils.
    let platz = (aussen_name.matches('.').count() <= 1)
        .then(|| bauer.buendel_platz(&aussen_name))
        .flatten();
    let Some((platz, ab)) = platz.and_then(|p| Some((p, bauer.buendel_an(p)?))) else {
        if bauer.groesse_id(&aussen_name).is_none() && bauer.buendel_platz(&aussen_name).is_none() {
            return Err(BausteinFehler::GleichsetzenAussenUnbekannt {
                teil: teil.into(),
                name: aussen.trim().to_owned(),
            });
        }
        return Err(BausteinFehler::KeinBuendel {
            teil: teil.into(),
            innen: ib.name().into(),
            aussen: aussen.trim().into(),
            art: ib.art().name().into(),
        });
    };
    if !gleiche_art(ib.art(), ab.art()) {
        return Err(BausteinFehler::ArtUngleich {
            teil: teil.into(),
            innen: ib.name().into(),
            aussen: aussen.trim().into(),
            arten: Box::new([ib.art().name().to_owned(), ab.art().name().to_owned()]),
        });
    }
    for ((glied, innen_id), aussen_id) in ib
        .art()
        .glieder()
        .iter()
        .zip(ib.glieder())
        .zip(ab.glieder())
    {
        if glied.ist_fluss() {
            continue;
        }
        let Some(platz) = gebunden.get_mut(innen_id.nummer()) else {
            continue;
        };
        if platz.is_some() {
            return Err(BausteinFehler::InnenDoppelt {
                teil: teil.into(),
                name: ib.name().to_owned(),
            });
        }
        *platz = Some(*aussen_id);
    }
    Ok(platz)
}

/// Bindet die Auswahl `innen` des Bausteins an die Auswahl `aussen`: Beide brauchen
/// dieselben Zeilen in derselben Reihenfolge.
fn binde_auswahl(
    teil: &str,
    innen: AuswahlId<Bausteinebene>,
    aussen: &str,
    netz: &Modell<Bausteinebene>,
    bauer: &ModellBauer,
    gebunden: &mut [Option<AuswahlId>],
) -> Result<(), BausteinFehler> {
    let innen_name = netz.auswahl(innen).map_or("", |a| a.name()).to_owned();
    let ungleich = || BausteinFehler::AuswahlUngleich {
        teil: teil.to_owned().into(),
        innen: innen_name.clone(),
        aussen: aussen.to_owned(),
    };
    let aussen_id = bauer.auswahl_id(aussen).ok_or_else(|| {
        if bauer.groesse_id(aussen).is_some() {
            ungleich()
        } else {
            BausteinFehler::GleichsetzenAussenUnbekannt {
                teil: teil.to_owned().into(),
                name: aussen.to_owned(),
            }
        }
    })?;
    let gleich = matches!(
        (netz.auswahl(innen), bauer.auswahl_von(aussen_id)),
        (Some(i), Some(a)) if i.zeilen() == a.zeilen()
    );
    if !gleich {
        return Err(ungleich());
    }
    let platz = gebunden.get_mut(innen.nummer()).ok_or_else(ungleich)?;
    if platz.is_some() {
        return Err(BausteinFehler::InnenDoppelt {
            teil: teil.to_owned().into(),
            name: innen_name,
        });
    }
    *platz = Some(aussen_id);
    Ok(())
}

/// Die Größe innen mit Bereich und Werteliste in der Einheit außen.
fn innen_in(i: &Groesse, u: crate::einheit::Umrechnung) -> Result<Groesse, LeseUrsache> {
    if u.ist_gleich() {
        return Ok(i.clone());
    }
    let mut neu = i.clone();
    if let Some(b) = i.bereich() {
        let umgerechnet =
            Bereich::aus_grenzen(b.untere().map(|w| u.wert(w)), b.obere().map(|w| u.wert(w)));
        if let Some(bereich) = umgerechnet {
            neu.setze_bereich(bereich?);
        }
    }
    if let Wertemenge::Liste(werte) = i.wertemenge() {
        neu.setze_wertemenge(Wertemenge::Liste(
            werte.iter().map(|w| u.wert(*w)).collect(),
        ));
    }
    Ok(neu)
}

/// Bereich der gleichgesetzten Größe außen: Schnitt der Bereiche innen und außen; hat nur
/// eine Seite einen Bereich, dieser. Zwei Bereiche brauchen dieselbe Wertart.
fn schnitt(teil: &str, i: &Groesse, a: &Groesse) -> Result<Option<Bereich>, LeseUrsache> {
    Ok(match (i.bereich(), a.bereich()) {
        (Some(bi), Some(ba)) => {
            if bi.wertart() != ba.wertart() {
                return Err(BausteinFehler::WertartUngleich {
                    teil: teil.to_owned().into(),
                    innen: i.name().to_owned(),
                    aussen: a.name().to_owned(),
                    wertarten: [bi.wertart(), ba.wertart()],
                }
                .into());
            }
            let untere = bi.untere_oder_unendlich().max(ba.untere_oder_unendlich());
            let obere = bi.obere_oder_unendlich().min(ba.obere_oder_unendlich());
            // Mit Vorzeichen braucht der Schnitt eine Breite, sonst gibt er keinen Maßstab.
            let leer = match bi.wertart() {
                Wertart::Positiv => untere > obere,
                Wertart::MitVorzeichen => untere >= obere,
            };
            if leer {
                return Err(BausteinFehler::BereichLeer {
                    teil: teil.to_owned().into(),
                    innen: i.name().to_owned(),
                    aussen: a.name().to_owned(),
                }
                .into());
            }
            let endlich = |w: f64| w.is_finite().then_some(w);
            Bereich::aus_grenzen(endlich(untere), endlich(obere)).transpose()?
        }
        (Some(bi), None) => Some(bi),
        (None, Some(_) | None) => None,
    })
}

/// Meldung über ein gleichgesetztes Paar `teil.innen` und `aussen`.
fn paar(
    f: &mut fmt::Formatter<'_>,
    teil: &str,
    innen: &str,
    aussen: &str,
    was: &str,
) -> fmt::Result {
    schreibe!(
        f,
        "Teil \"{teil}\": {teil}.{innen} und {aussen} {was}",
        "part \"{teil}\": {teil}.{innen} and {aussen} {was}"
    )
}

/// Für Meldungen: eine Wertart in Worten.
fn wertart_wort(wertart: Wertart) -> &'static str {
    match wertart {
        Wertart::Positiv => t!("positiv", "positive"),
        Wertart::MitVorzeichen => t!("mit Vorzeichen", "signed"),
    }
}

/// Die Beispielpunkte eines Bausteins aus seinen Zeilen `point Name: a = 1[N], W = S355`:
/// je Paar der Name, wie er dasteht, und der Wert, wie er dasteht (mit Einheit). Nur für
/// einen fehlerfrei gelesenen Baustein, dessen Punkte der Leser schon geprüft hat.
pub(crate) fn beispielpunkte(zeilen: &[Zeile<'_>]) -> Vec<Beispielpunkt> {
    zeilen
        .iter()
        .filter(|z| z.wort == "point")
        .filter_map(|z| {
            let (name, nach) = z.rest.split_once(':')?;
            let werte = crate::zeilenname::teile(nach, ',')
                .map(str::trim)
                .filter(|e| !e.is_empty())
                .filter_map(|e| {
                    let (n, w) = crate::zeilenname::teile_einmal(e, '=')?;
                    Some(Beispielwert {
                        name: n.trim().to_owned(),
                        wert: w.trim().to_owned(),
                    })
                })
                .collect();
            Some(Beispielpunkt {
                name: name.trim().to_owned(),
                werte,
            })
        })
        .collect()
}
