//! Korrekturvorschläge zu einem Lesefehler.
//!
//! [`Verzeichnis::korrekturen`] gibt zu einem [`LeseFehler`] der gelesenen Datei, was ihn
//! beheben kann: eine Ersetzung im Text (Stelle und neuer Text) oder das Anlegen einer
//! fehlenden Größe. Der Kern schlägt nur vor; der Editor zeigt die Vorschläge und wendet
//! den gewählten an.
//!
//! - Ein unbekannter Name (Größe, Auswahl, Wert, Baustein, Datenreihe, Funktion, auch als
//!   Glied eines Pfads `s1.n` und in den Klammern eines Teils), ein unbekannter
//!   Zeilenanfang und eine unbekannte Datei hinter `import`: höchstens
//!   [`HOECHSTENS_AEHNLICHE`] ähnliche unter dem, was an der Stelle gültig ist
//!   ([`Verzeichnis::vorschlaege`]), die ähnlichsten zuerst.
//! - Ein Komma zwischen zwei Ziffern, wo eine Zahl steht: der Dezimalpunkt.
//! - Ein Baustein ohne `end`: die Zeile `end`.
//! - Werte ohne Einheit in einer Zeile: dieselben Werte mit der Einheit ihrer Größe.
//! - `port` außerhalb eines Bausteins: `quantity`.
//! - Ein Zugriff von außen auf eine Größe, die kein Anschluss ist: `port` statt `quantity`
//!   in ihrer Zeile im Baustein, wenn er in der gelesenen Datei steht.
//! - Eine unbekannte Größe auf der Ebene der Datei oder in einem ihrer Bausteine: die
//!   Größe anlegen ([`Korrektur::Anlegen`]), mit Einheit `[1]` und leerer Beschreibung,
//!   hinter der letzten Größe des Sichtbereichs.
//!
//! - Aus der Zeile des Fehlers ([`weitere`]): `[]` wird `[1]`; das fehlende `"` einer
//!   Beschreibung, die fehlende `)` einer Formel, der fehlende Doppelpunkt nach einem
//!   Namen; eine zweite Art oder unerwarteten Text entfernen (Text am Ende einer
//!   `quantity`-Zeile auch als Beschreibung in Anführungszeichen); `end` außerhalb eines
//!   Bausteins entfernen; Formelzeichen aus dem Formelsatz (`×`, `·`, `−`, `≤`, `²`, …)
//!   umschreiben; Buchstabe und kombinierendes Zeichen zusammensetzen; die Grenzen eines
//!   verkehrten Bereichs tauschen; `\` im Pfad hinter `import` als `/`; ein altes deutsches
//!   Schlüsselwort am Zeilenanfang durch das englische; das fehlende `end` eines
//!   Abschnitts `symbol`, `question` oder eines Werkzeugs.
//!
//! [`Verzeichnis::korrekturen_zu_hinweis`] gibt dasselbe zu einem Hinweis: ähnliche Namen
//! für einen Namen, den eine gespeicherte Frage nennt und den es nicht gibt; die Zeile
//! entfernen für einen zweiten Platz in `symbol` (der erste gilt) und für einen Platz,
//! der kein Anschluss ist; für einen Punktwert von null oder darunter einer
//! Größe ohne Bereich den Bereich `0..` hinter ihrer Einheit.
//!
//! Zu einem Folgefehler ([`Fehlerart::Folge`]) gibt es nichts anzulegen: Das Element steht
//! im Text und hat einen eigenen Fehler.

use std::fmt::Write as _;

use crate::BausteinFehler;
use crate::ausdruck::{FormelFehler, KONSTANTEN, gefaltet};
use crate::baustein::VERBOTEN_IM_BAUSTEIN;
use crate::bibliothek::{NutzeFehler, Quelle};
use crate::bild::{Hinweis, Hinweisursache};
use crate::formatieren::EINRUECKUNG;
use crate::frage::{Fragehindernis, FragenFehler};
use crate::lesen::{Fehlerart, LeseFehler, LeseUrsache, erstes_wort, ohne_kommentar};
use crate::quelltext::{Einfuegeort, Elementart, FUNKTIONEN, Quelltext, RESERVIERT};
use crate::textstelle::{Datei, Stelle, Textort};
use crate::verzeichnis::{Info, Verzeichnis};
use crate::vorschlag::{Vorschlagsart, Vorschlagsort, ist_wortzeichen};
use crate::zeilenname::{Zeilennamenfehler, ist_zeilenname, ohne_anfuehrungszeichen};

mod weitere;

/// So viele ähnliche Namen nennt [`Verzeichnis::korrekturen`] höchstens.
pub const HOECHSTENS_AEHNLICHE: usize = 3;

/// Was eine Ersetzung behebt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ersetzungsart {
    /// Ein ähnlicher Name, der an der Stelle gültig ist.
    AehnlicherName,
    /// Ein ähnliches Schlüsselwort am Anfang der Zeile.
    Zeilenanfang,
    /// Eine ähnliche Datei hinter `import`.
    Datei,
    /// Dezimalpunkt statt Komma.
    Dezimalpunkt,
    /// Die fehlende Zeile `end` eines Bausteins.
    EndeErgaenzen,
    /// Ein Zeilenname, der Anführungszeichen braucht, in Anführungszeichen
    /// ([`crate::zeilenname`]): `6204` wird `"6204"`.
    Anfuehrungszeichen,
    /// Die Einheit der Größe an Werten ohne Einheit ([`crate::wertangabe`]): `20e3` wird
    /// `20e3[N]`, für alle solchen Werte einer Zeile auf einmal; `[]` wird `[1]`.
    Einheit,
    /// Eine `quantity`-Zeile, die eine Spalte einer Variantentabelle erklärt, geht in den
    /// Kopf der Tabelle ([`Verzeichnis::spalte_in_den_kopf`]).
    SpalteInKopf,
    /// Den Bereich ab null hinter der Einheit einer Größe entfernen, damit sie null und
    /// negative Werte annehmen darf: Ohne Bereich ist eine Größe frei.
    BereichEntfernen,
    /// Ein fehlendes schließendes Zeichen: `"` am Ende einer Beschreibung, `)` in einer
    /// Formel.
    Schliessen,
    /// Der fehlende Doppelpunkt nach dem Namen eines Blocks, Punkts oder Eintrags.
    Doppelpunkt,
    /// Einen leeren Block `block Name:` zu `block Name: depends` machen.
    ZuAbhaengigkeit,
    /// Überzähliges entfernen: eine zweite Art, unerwarteten Text.
    Entfernen,
    /// Eine Schreibweise, die der Kern nicht liest, in eine, die er liest: Formelzeichen
    /// aus dem Formelsatz (`×` wird `*`, `²` wird `^2`, `≤` wird `<=`), `\` im Pfad wird
    /// `/`.
    Schreibweise,
    /// Buchstabe und kombinierendes Zeichen als ein fertiges Zeichen (`u` mit Trema wird
    /// `ü`).
    Zusammensetzen,
    /// Die Grenzen eines verkehrten Bereichs tauschen: `5..1` wird `1..5`.
    GrenzenTauschen,
    /// Ein Glied einer Zeile mit seinem Komma entfernen: den Wert einer Spaltengröße im
    /// Punkt oder in der Frage.
    GliedEntfernen,
    /// Statt des Werts einer Spaltengröße die Zeile der Tabelle wählen: `Werkstoff = S235`.
    ZeileWaehlen,
    /// Statt des Namens in der Zelle eines Skizzenplatzes eine Skizze der Datei nennen.
    SkizzeWaehlen,
    /// Die Streuung einer Zelle weglassen: `210±5` wird `210`.
    StreuungWeglassen,
    /// Die Abweichung einer streuenden Zelle ohne Vorzeichen: `210±-5` wird `210±5`.
    StreuungOhneVorzeichen,
    /// Statt einer Spaltengröße des Bausteins seine Tabelle binden: `Werkstoff = Werkstoff`.
    TabelleBinden,
    /// Die fehlenden Namen hinter dem Pfad einer `import`-Zeile: `: *` oder `: Baustein`.
    Importnamen,
    /// Eine Sprachkennung einer Beschreibung setzen ([`crate::mehrsprachig`]): eine
    /// unbekannte oder doppelte ersetzen, vor einem Text ohne Kennung eine einfügen.
    Sprachkennung,
    /// Den Fluss eines offenen Anschlusses null setzen: ein Block hinter der Zeile des
    /// Teils ([`crate::anschlussart`]).
    FlussNull,
    /// Die Spanne einer Laufgröße im Baustein hinter ihrer Einheit: ` 0..L`
    /// ([`crate::feld`]).
    SpanneErgaenzen,
    /// Eine neue Achse, die hinter einer Teilmenge als Zeile gelesen wurde, in eine eigene
    /// Zeile desselben Worts: `range Werkstoff = S235, S355, Form` wird `range Werkstoff =
    /// S235, S355` und darunter `range Form`.
    NeueAchsenzeile,
    /// Platz und Metadaten einer Zeile ([`crate::metadaten`]): einen kaputten Teil entfernen,
    /// den Platz aufs Raster runden, eine Klammer schließen.
    Metadaten,
}

/// Wo eine neue Größe angelegt wird.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Anlegeort {
    /// Hinter dieser Größe, der letzten ihres Sichtbereichs.
    NachGroesse {
        /// Name der Größe.
        name: String,
        /// Ihr Baustein; `None` für die Ebene der Datei.
        baustein: Option<String>,
    },
    /// Als letztes Element dieses Bausteins, der noch keine Größe hat.
    EndeVon(String),
    /// Am Ende der Datei, die noch keine Größe hat.
    Dateiende,
}

/// Ein Vorschlag, einen Lesefehler zu beheben.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Korrektur {
    /// Den Text an einer Stelle ersetzen. Eine Stelle der Länge 0 fügt ein.
    Ersetze {
        /// Was die Ersetzung behebt.
        art: Ersetzungsart,
        /// Die Stelle in der gelesenen Datei.
        stelle: Stelle,
        /// Der neue Text.
        text: String,
    },
    /// Denselben Text an mehreren Stellen der gelesenen Datei ersetzen, alle oder keine:
    /// Erst zusammen beheben sie den Fehler, eine allein ließe einen neuen entstehen. Die
    /// Stellen stehen in der Reihenfolge des Texts und überschneiden sich nicht.
    ErsetzeAlle {
        /// Was die Ersetzung behebt.
        art: Ersetzungsart,
        /// Die Stellen, darunter die des Fehlers.
        stellen: Vec<Stelle>,
        /// Der neue Text jeder Stelle.
        text: String,
    },
    /// Eine Größe anlegen: `text` an [`Quelltext::einfuegeort`] mit
    /// [`Quelltext::fuege_ein`] einfügen.
    Anlegen {
        /// Wo die Zeile hinkommt.
        ort: Anlegeort,
        /// Die Zeile `quantity <name> [1] ""`, im Baustein eingerückt.
        text: String,
    },
    /// Eine ganze Zeile der gelesenen Datei entfernen, mit ihrem Zeilenumbruch.
    ZeileEntfernen {
        /// Die Zeile, ab 1.
        zeile: usize,
    },
    /// Mehrere Änderungen auf einmal, alle oder keine: Stellen ersetzen und ganze Zeilen
    /// entfernen. Die Stellen und Zeilen beziehen sich auf die gelesene Datei, wie sie ist.
    Aendere {
        /// Was die Änderungen beheben.
        art: Ersetzungsart,
        /// Die Änderungen.
        aenderungen: Vec<crate::metadaten::Aenderung>,
    },
}

impl Quelltext {
    /// Der Ort für [`Quelltext::fuege_ein`] zu einem [`Anlegeort`]; `None`, wenn es die
    /// Größe des Orts nicht mehr gibt.
    #[must_use]
    pub fn einfuegeort<'a>(&self, ort: &'a Anlegeort) -> Option<Einfuegeort<'a>> {
        match ort {
            Anlegeort::NachGroesse { name, baustein } => self
                .finde(Elementart::Groesse, name, baustein.as_deref())
                .or_else(|| self.tabelle_der_groesse(name, baustein.as_deref()))
                .map(Einfuegeort::Nach),
            Anlegeort::EndeVon(baustein) => Some(Einfuegeort::EndeVon(baustein)),
            Anlegeort::Dateiende => Some(Einfuegeort::Dateiende),
        }
    }
}

/// Abstand zweier Namen: Zahl der eingefügten, gelöschten, ersetzten und mit dem Nachbarn
/// vertauschten Zeichen.
fn abstand(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut vorletzte: Vec<usize> = Vec::new();
    let mut letzte: Vec<usize> = (0..=b.len()).collect();
    for (i, za) in a.iter().enumerate() {
        let mut zeile = Vec::with_capacity(b.len() + 1);
        zeile.push(i + 1);
        for (j, zb) in b.iter().enumerate() {
            let links = zeile.last().copied().unwrap_or(usize::MAX);
            let oben = letzte.get(j + 1).copied().unwrap_or(usize::MAX);
            let schraeg = letzte.get(j).copied().unwrap_or(usize::MAX);
            let mut wert = (links.min(oben).saturating_add(1))
                .min(schraeg.saturating_add(usize::from(za != zb)));
            let vertauscht = i
                .checked_sub(1)
                .zip(j.checked_sub(1))
                .filter(|(i0, j0)| a.get(*i0) == Some(zb) && b.get(*j0) == Some(za))
                .and_then(|(_, j0)| vorletzte.get(j0));
            if let Some(v) = vertauscht {
                wert = wert.min(v.saturating_add(1));
            }
            zeile.push(wert);
        }
        vorletzte = std::mem::replace(&mut letzte, zeile);
    }
    letzte.last().copied().unwrap_or(a.len())
}

/// Wie weit ein Name von einem geschriebenen der Länge `laenge` entfernt sein darf, um
/// als ähnlich zu gelten: bis 3 Zeichen Abstand 1, bis 8 Zeichen Abstand 2, darüber 3, und
/// nie alle Zeichen.
fn grenze(laenge: usize) -> usize {
    let abstand = match laenge {
        0..=3 => 1,
        4..=8 => 2,
        _ => 3,
    };
    abstand.min(laenge.saturating_sub(1))
}

/// Ob die Ursache einen Namen nennt, den es an der Stelle nicht gibt.
fn nennt_unbekanntes(ursache: &LeseUrsache) -> bool {
    matches!(
        ursache,
        LeseUrsache::UnbekannteZeile { .. }
            | LeseUrsache::UnbekannteGroesse { .. }
            | LeseUrsache::UnbekannteGroesseImPunkt { .. }
            | LeseUrsache::UnbekannteDatenreihe { .. }
            | LeseUrsache::UnbekannteAuswahlzeile { .. }
            | LeseUrsache::KeineAuswahl { .. }
            | LeseUrsache::Formel {
                fehler: FormelFehler::UnbekannteGroesse { .. }
                    | FormelFehler::UnbekannteFunktion { .. },
                ..
            }
            | LeseUrsache::Baustein(
                BausteinFehler::UnbekannterBaustein { .. }
                    | BausteinFehler::GleichsetzenInnenUnbekannt { .. }
                    | BausteinFehler::GleichsetzenAussenUnbekannt { .. },
            )
            | LeseUrsache::Nutze(
                NutzeFehler::DateiFehlt { .. }
                    | NutzeFehler::UnbekannterBaustein { .. }
                    | NutzeFehler::BibliothekUnbekannt { .. }
            )
            | LeseUrsache::Frage(FragenFehler::UnbekanntesWort { .. })
    )
}

/// Ob die Ursache eine Größe nennt, die im Sichtbereich der Zeile fehlt.
fn groesse_fehlt(ursache: &LeseUrsache) -> bool {
    matches!(
        ursache,
        LeseUrsache::UnbekannteGroesse { .. }
            | LeseUrsache::UnbekannteGroesseImPunkt { .. }
            | LeseUrsache::Formel {
                fehler: FormelFehler::UnbekannteGroesse { .. },
                ..
            }
            | LeseUrsache::Baustein(BausteinFehler::GleichsetzenAussenUnbekannt { .. })
    )
}

/// Ob an der Stelle der Ursache eine Zahl erwartet wird.
fn zahl_erwartet(ursache: &LeseUrsache) -> bool {
    matches!(
        ursache,
        LeseUrsache::Formel { .. }
            | LeseUrsache::BereichUnlesbar { .. }
            | LeseUrsache::PunktwertUnlesbar { .. }
            | LeseUrsache::FallOhneGleichung { .. }
    )
}

impl Verzeichnis {
    /// Das Stück der Zeile an einer Stelle und die Bytes davor.
    fn stueck(&self, stelle: Stelle) -> Option<(&str, &str)> {
        let zeile = self.zeile(stelle.zeile)?;
        let mut grenzen = zeile
            .char_indices()
            .map(|(i, _)| i)
            .chain(std::iter::once(zeile.len()));
        let von = grenzen.nth(stelle.spalte.checked_sub(1)?)?;
        let bis = match stelle.laenge.checked_sub(1) {
            None => von,
            Some(weiter) => grenzen.nth(weiter)?,
        };
        Some((zeile.get(von..bis)?, zeile.get(..von)?))
    }

    /// Ähnliche Namen zu dem unbekannten an der Stelle: Glied für Glied des Pfads, was
    /// dort gültig ist; am ersten Glied, das es nicht gibt, die ähnlichsten.
    fn aehnliche(&self, fehler: &LeseFehler, quelle: &dyn Quelle) -> Vec<Korrektur> {
        let datei = matches!(fehler.ursache, LeseUrsache::Nutze(_));
        let funktion = matches!(
            fehler.ursache,
            LeseUrsache::Formel {
                fehler: FormelFehler::UnbekannteFunktion { .. },
                ..
            }
        );
        self.aehnliche_an(fehler.stelle, datei, funktion, quelle)
    }

    /// Wie [`Self::aehnliche`] für eine Stelle. `integer`: Das Stück ist ein Name im Ganzen
    /// (eine Datei, ein Nachweis, ein Punkt), kein Pfad aus Gliedern.
    fn aehnliche_an(
        &self,
        fehlerstelle: Stelle,
        ganz: bool,
        funktion: bool,
        quelle: &dyn Quelle,
    ) -> Vec<Korrektur> {
        let Some((stueck, _)) = self.stueck(fehlerstelle) else {
            return Vec::new();
        };
        if stueck.starts_with('"') {
            return self.aehnliche_zeilen(fehlerstelle, stueck, quelle);
        }
        let glieder: Vec<&str> = if ganz {
            vec![stueck]
        } else {
            stueck.split('.').collect()
        };
        let mut spalte = fehlerstelle.spalte;
        let zahl = glieder.len();
        for (nummer, glied) in glieder.into_iter().enumerate() {
            // Ein Teil steht nie allein, und vor einem Punkt steht nur ein Teil.
            let letztes = nummer + 1 == zahl;
            let zeichen = glied.chars().count();
            spalte += zeichen;
            let ort = Textort {
                zeile: fehlerstelle.zeile,
                spalte,
            };
            // Hinter dem Glied steht der Punkt zum nächsten.
            spalte += 1;
            let v = self.vorschlaege(ort, quelle);
            let art = match v.ort {
                Vorschlagsort::Nichts => return Vec::new(),
                Vorschlagsort::Zeilenanfang => Ersetzungsart::Zeilenanfang,
                Vorschlagsort::Dateien => Ersetzungsart::Datei,
                _ => Ersetzungsart::AehnlicherName,
            };
            let gesucht = gefaltet(glied);
            if !funktion && v.liste.iter().any(|k| gefaltet(&k.text) == gesucht) {
                continue;
            }
            let hoechstens = grenze(zeichen);
            let mut nahe: Vec<(usize, &str)> = v
                .liste
                .iter()
                .filter(|k| (k.art == Vorschlagsart::Funktion) == funktion)
                .filter(|k| k.art != Vorschlagsart::Wort)
                .filter(|k| (k.art == Vorschlagsart::Teil) != letztes)
                .map(|k| (abstand(&gesucht, &gefaltet(&k.text)), k.text.as_str()))
                .filter(|(a, _)| (1..=hoechstens).contains(a))
                .collect();
            // Stabil: bei gleichem Abstand die Reihenfolge des Texts.
            nahe.sort_by_key(|(a, _)| *a);
            return nahe
                .into_iter()
                .take(HOECHSTENS_AEHNLICHE)
                .map(|(_, text)| Korrektur::Ersetze {
                    art,
                    stelle: v.ersetzt,
                    text: text.to_owned(),
                })
                .collect();
        }
        Vec::new()
    }

    /// Zu einem Pfad in eine Bibliothek, die das Projekt nicht nennt: derselbe Pfad in
    /// jeder bekannten Bibliothek, die die Datei hat.
    fn andere_bibliothek(
        &self,
        stelle: Stelle,
        pfad: &str,
        bekannte: &[String],
        quelle: &dyn Quelle,
    ) -> Vec<Korrektur> {
        let Some((stueck, _)) = self.stueck(stelle) else {
            return Vec::new();
        };
        let Some(rest) = pfad
            .strip_prefix('@')
            .and_then(|p| p.split_once('/'))
            .map(|(_, r)| r)
        else {
            return Vec::new();
        };
        let pfade = quelle.pfade();
        bekannte
            .iter()
            .map(|b| format!("@{b}/{rest}"))
            .filter(|neu| pfade.contains(neu))
            .map(|neu| Korrektur::Ersetze {
                art: Ersetzungsart::Datei,
                stelle,
                text: stueck.replace(pfad, &neu),
            })
            .collect()
    }

    /// Ähnliche Zeilen zu einem unbekannten Zeilennamen in Anführungszeichen: unter den
    /// Zeilen der Auswahl, die an der Stelle gelten. Die Ersetzung trifft den ganzen Namen
    /// mit seinen Anführungszeichen und setzt den neuen so ein, wie er im Text steht.
    fn aehnliche_zeilen(
        &self,
        stelle: Stelle,
        stueck: &str,
        quelle: &dyn Quelle,
    ) -> Vec<Korrektur> {
        let v = self.vorschlaege(
            Textort {
                zeile: stelle.zeile,
                spalte: stelle.spalte,
            },
            quelle,
        );
        if !matches!(v.ort, Vorschlagsort::Werte) {
            return Vec::new();
        }
        let gesucht = gefaltet(ohne_anfuehrungszeichen(stueck));
        let hoechstens = grenze(gesucht.chars().count());
        let mut nahe: Vec<(usize, &str)> = v
            .liste
            .iter()
            .map(|k| {
                let name = gefaltet(ohne_anfuehrungszeichen(&k.text));
                (abstand(&gesucht, &name), k.text.as_str())
            })
            .filter(|(a, _)| (1..=hoechstens).contains(a))
            .collect();
        nahe.sort_by_key(|(a, _)| *a);
        nahe.into_iter()
            .take(HOECHSTENS_AEHNLICHE)
            .map(|(_, text)| Korrektur::Ersetze {
                art: Ersetzungsart::AehnlicherName,
                stelle,
                text: text.to_owned(),
            })
            .collect()
    }

    /// Das Komma zwischen zwei Ziffern in oder direkt an der Stelle.
    fn dezimalpunkt(&self, stelle: Stelle) -> Option<Korrektur> {
        let zeile: Vec<char> = self.zeile(stelle.zeile)?.chars().collect();
        // Nullbasiert: von einem Zeichen vor der Stelle bis eines dahinter.
        let von = stelle.spalte.saturating_sub(2);
        let bis = stelle.spalte + stelle.laenge;
        let ziffer = |i: usize| zeile.get(i).is_some_and(char::is_ascii_digit);
        (von..bis)
            .find(|i| {
                zeile.get(*i) == Some(&',') && i.checked_sub(1).is_some_and(ziffer) && ziffer(i + 1)
            })
            .map(|i| Korrektur::Ersetze {
                art: Ersetzungsart::Dezimalpunkt,
                stelle: Stelle {
                    spalte: i + 1,
                    laenge: 1,
                    ..stelle
                },
                text: ".".to_owned(),
            })
    }

    /// Anführungszeichen um den Zeilennamen an `stelle` und um jede weitere Nennung
    /// derselben Zeile ohne Anführungszeichen: die Katalogzeile (oder der Wert der
    /// `variants`), Punkte, `known` in Fragen, Bedingungen und Köpfe `per:`. `None`, wenn die
    /// Zeile nur an `stelle` so steht.
    fn alle_nennungen(&self, stelle: Stelle, name: &str) -> Option<Korrektur> {
        let ort = Textort {
            zeile: stelle.zeile,
            spalte: stelle.spalte,
        };
        let eintrag = self.vorkommen_an(ort)?.eintrag;
        let Info::Wert { .. } = self.eintraege.get(eintrag)?.info else {
            return None;
        };
        let steht_so = |s: &Stelle| {
            self.zeile(s.zeile).is_some_and(|zeile| {
                zeile
                    .chars()
                    .skip(s.spalte.saturating_sub(1))
                    .take(s.laenge)
                    .eq(name.chars())
            })
        };
        let stellen: Vec<Stelle> = self
            .vorkommen_von(eintrag)
            .iter()
            .filter_map(|i| self.vorkommen.get(*i))
            .map(|v| v.stelle)
            .filter(|s| s.datei == Datei::HAUPT && steht_so(s))
            .collect();
        (stellen.len() > 1 && stellen.contains(&stelle)).then(|| Korrektur::ErsetzeAlle {
            art: Ersetzungsart::Anfuehrungszeichen,
            stellen,
            text: format!("\"{name}\""),
        })
    }

    /// Die Zeile `end` für den Baustein, dessen Kopf in `kopf` steht. Sind seine Zeilen
    /// eingerückt, kommt sie hinter die letzte eingerückte; sonst vor die erste Zeile, die
    /// im Baustein nicht stehen darf, oder ans Ende der Datei.
    fn ende(&self, kopf: usize) -> Option<Korrektur> {
        let inhalt = |nummer: usize| {
            self.zeile(nummer)
                .map(ohne_kommentar)
                .filter(|z| !z.trim().is_empty())
        };
        let mut letzte = kopf;
        let mut nummer = kopf + 1;
        let erste = (nummer..)
            .map_while(|n| self.zeile(n).map(|_| n))
            .find_map(inhalt);
        let eingerueckt = erste.is_some_and(|z| z.starts_with(char::is_whitespace));
        while self.zeile(nummer).is_some() {
            if let Some(zeile) = inhalt(nummer) {
                let draussen = if eingerueckt {
                    !zeile.starts_with(char::is_whitespace)
                } else {
                    VERBOTEN_IM_BAUSTEIN.contains(&erstes_wort(zeile).0)
                };
                if draussen {
                    break;
                }
                letzte = nummer;
            }
            nummer += 1;
        }
        let stelle = |zeile, spalte| Stelle {
            datei: Datei::HAUPT,
            zeile,
            spalte,
            laenge: 0,
        };
        let (stelle, text) = if self.zeile(letzte + 1).is_some() {
            (stelle(letzte + 1, 1), "end\n".to_owned())
        } else {
            let zeichen = self.zeile(letzte)?.chars().count();
            (stelle(letzte, zeichen + 1), "\nend".to_owned())
        };
        Some(Korrektur::Ersetze {
            art: Ersetzungsart::EndeErgaenzen,
            stelle,
            text,
        })
    }

    /// Das Anlegen der Größe, die an der Stelle fehlt.
    fn anlegen(&self, stelle: Stelle, quelle: &dyn Quelle) -> Option<Korrektur> {
        let (name, _) = self.stueck(stelle)?;
        let gueltig = name.chars().all(ist_wortzeichen)
            && name.chars().next().is_some_and(|z| !z.is_numeric())
            && !RESERVIERT.contains(&name)
            && !FUNKTIONEN.contains(&gefaltet(name).as_ref())
            && !KONSTANTEN.contains(&name);
        if !gueltig {
            return None;
        }
        // Im Kopf einer Tabelle erklärt der Eintrag mit Einheit die Größe; eine `quantity`-Zeile
        // dazu wäre ein Fehler.
        if self
            .zeile(stelle.zeile)
            .is_some_and(|z| z.starts_with("variants "))
        {
            return None;
        }
        // Der Name ist an der Stelle auch nichts anderes (Auswahl, Teil).
        let hier = self.vorschlaege(
            Textort {
                zeile: stelle.zeile,
                spalte: stelle.spalte + stelle.laenge,
            },
            quelle,
        );
        let nummer = self.bereich_der_zeile(stelle.zeile);
        let bereich = self.bereiche.get(nummer)?;
        if bereich.namen.contains_key(gefaltet(name).as_ref())
            || hier
                .liste
                .iter()
                .any(|k| gefaltet(&k.text) == gefaltet(name))
        {
            return None;
        }
        let baustein = bereich.sicht.baustein.clone();
        let letzte = bereich
            .folge
            .iter()
            .rev()
            .filter_map(|e| self.eintraege.get(*e))
            .find(|e| matches!(e.info, Info::Groesse) && e.stelle.datei == Datei::HAUPT);
        let ort = match (letzte, &baustein) {
            (Some(letzte), _) => Anlegeort::NachGroesse {
                name: letzte.name.clone(),
                baustein: baustein.clone(),
            },
            (None, Some(baustein)) => Anlegeort::EndeVon(baustein.clone()),
            (None, None) => Anlegeort::Dateiende,
        };
        let einzug = if baustein.is_some() { EINRUECKUNG } else { "" };
        Some(Korrektur::Anlegen {
            ort,
            text: format!("{einzug}quantity {name} [1] \"\""),
        })
    }

    /// Korrekturen, die nur aus der Art des Fehlers und dem Text seiner Zeile folgen
    /// ([`weitere`]).
    fn aus_der_zeile(&self, fehler: &LeseFehler) -> Vec<Korrektur> {
        use crate::ModellFehler;
        use crate::frage::Fragewort;
        use crate::lesen::ZEILENANFAENGE;
        use crate::werkzeug::{Rahmenfehler, WerkzeugFehler};
        let s = fehler.stelle;
        let mut liste = Vec::new();
        match &fehler.ursache {
            LeseUrsache::Beschreibung(f) => liste.extend(self.sprachkennungen(s, f)),
            LeseUrsache::EinheitLeer => liste.extend(self.einheit_eins(s.zeile)),
            LeseUrsache::GroesseImKopf { name } => {
                liste.extend(self.spalte_in_den_kopf(Some(name)));
                liste.extend(self.spalte_in_den_kopf(None));
            }
            LeseUrsache::Baustein(BausteinFehler::SpaltengroesseGebunden { tabelle, .. }) => {
                liste.extend(self.tabelle_binden(s, tabelle));
            }
            LeseUrsache::ZelleOhneSkizze { .. } => {
                liste.extend(self.skizze_waehlen(s));
            }
            LeseUrsache::StreuungNegativ { .. } => {
                liste.extend(self.streuung_ohne_vorzeichen(s));
                liste.extend(self.streuung_weglassen(s));
            }
            LeseUrsache::StreuungInFormelzelle { .. }
            | LeseUrsache::StreuungInFormelspalte { .. } => {
                liste.extend(self.streuung_weglassen(s));
            }
            LeseUrsache::SpaltengroesseImPunkt { .. } => {
                liste.extend(self.glied_entfernen(s, false));
            }
            LeseUrsache::LaufOhneBereich { .. } => liste.extend(self.spanne_ergaenzen(s.zeile)),
            LeseUrsache::BeschreibungOffen => liste.push(Self::schliessen(s, "\"")),
            LeseUrsache::Baustein(BausteinFehler::EndeAllein) => {
                liste.push(Korrektur::ZeileEntfernen { zeile: s.zeile });
            }
            LeseUrsache::UnerwarteterText { .. } => {
                liste.extend(self.als_beschreibung(s));
                liste.extend(self.entfernen(s));
            }
            LeseUrsache::DoppelpunktFehlt => liste.extend(self.doppelpunkt(s)),
            LeseUrsache::Formel {
                fehler: FormelFehler::KlammerFehlt { .. },
                ..
            } => liste.push(Self::schliessen(s, ")")),
            LeseUrsache::Formel {
                fehler: FormelFehler::ZusammengesetztesZeichen { .. },
                ..
            }
            | LeseUrsache::Modell(ModellFehler::ZusammengesetztesZeichen { .. }) => {
                liste.extend(self.zusammensetzen(s.zeile));
            }
            LeseUrsache::Modell(ModellFehler::BereichVerkehrt { .. }) => {
                liste.extend(self.grenzen_tauschen(s));
            }
            LeseUrsache::Nutze(NutzeFehler::UngueltigerPfad { .. }) => {
                liste.extend(self.schraegstriche(s));
            }
            LeseUrsache::Nutze(NutzeFehler::NamenFehlen { .. }) => {
                liste.extend(self.importnamen(s));
            }
            LeseUrsache::UnbekannteZeile { wort } => {
                liste.extend(
                    self.alte_auswahl(s, wort)
                        .or_else(|| self.englisch(s, wort, &ZEILENANFAENGE)),
                );
            }
            LeseUrsache::Frage(FragenFehler::UnbekanntesWort { wort }) => {
                let erlaubt = Fragewort::ALLE.map(Fragewort::wort);
                liste.extend(self.englisch(s, wort, &erlaubt));
            }
            LeseUrsache::Frage(FragenFehler::EndeFehlt)
            | LeseUrsache::Werkzeug(WerkzeugFehler::Rahmen(Rahmenfehler::EndeFehlt { .. })) => {
                liste.extend(self.abschnittsende(s.zeile));
            }
            _ => {}
        }
        if weitere::formelartig(&fehler.ursache) {
            liste.extend(self.schreibweise(s.zeile));
        }
        liste
    }

    /// Die Zeilen `quantity` der Datei, deren Größe der Kopf einer Variantentabelle als
    /// Spalte nennt, gehen in den Kopf: Der Eintrag dort wird zur Zeile ohne das Wort
    /// `quantity` (Einheit, Bereich, Beschreibung), die Zeile entfällt. Mit `Some(name)`
    /// nur für diese Größe, mit `None` für alle der Datei auf einmal (nur, wenn es mehr als
    /// eine gibt). Eine Größe, deren Einheit im Kopf eine andere ist, bleibt: Dort stehen
    /// die Zellen in der Einheit des Kopfs.
    fn spalte_in_den_kopf(&self, nur: Option<&str>) -> Option<Korrektur> {
        use crate::metadaten::Aenderung;
        // Die Einträge aller Köpfe: Name (gefaltet), Stelle, Einheit und ob sie nur Name sind.
        let mut koepfe: Vec<(String, Stelle, Option<String>)> = Vec::new();
        let anzahl = self.anzahl_zeilen();
        let mut kopf_offen = false;
        for nr in 1..=anzahl {
            let zeile = self.zeile(nr).unwrap_or_default();
            let inhalt = ohne_kommentar(zeile);
            if inhalt.trim().is_empty() {
                continue;
            }
            let text = if kopf_offen {
                Some(inhalt)
            } else {
                let (wort, rest) = erstes_wort(inhalt.trim_start());
                if wort == crate::lesen::VARIANTEN {
                    crate::lesen::tabellenkopf(rest).1
                } else {
                    None
                }
            };
            let Some(text) = text else {
                kopf_offen = false;
                continue;
            };
            for eintrag in crate::lesen::kopfeintraege(text) {
                let (name, einheit) = crate::lesen::tabellenspalte(eintrag);
                if name.contains('.') {
                    continue;
                }
                let vorn = eintrag
                    .as_ptr()
                    .addr()
                    .saturating_sub(zeile.as_ptr().addr());
                koepfe.push((
                    gefaltet(name).into_owned(),
                    Stelle {
                        datei: Datei::HAUPT,
                        zeile: nr,
                        spalte: zeile.get(..vorn).map_or(0, |v| v.chars().count()) + 1,
                        laenge: eintrag.chars().count(),
                    },
                    einheit.map(ToOwned::to_owned),
                ));
            }
            kopf_offen = inhalt.trim_end().ends_with(',');
        }
        let mut aenderungen = Vec::new();
        let mut gezaehlt = 0;
        for nr in 1..=anzahl {
            let zeile = self.zeile(nr)?;
            let (wort, rest) = erstes_wort(ohne_kommentar(zeile).trim());
            if wort != "quantity" {
                continue;
            }
            let (name, einheit) = crate::lesen::tabellenspalte(rest);
            let gefaltet_name = gefaltet(name).into_owned();
            let Some((_, stelle, kopfeinheit)) = koepfe.iter().find(|(n, ..)| *n == gefaltet_name)
            else {
                continue;
            };
            if kopfeinheit.is_some() && kopfeinheit.as_deref() != einheit {
                continue;
            }
            gezaehlt += 1;
            if nur.is_some_and(|n| gefaltet(n) != gefaltet_name) {
                continue;
            }
            aenderungen.push(Aenderung::Ersetze {
                stelle: *stelle,
                text: crate::formatieren::kopfeintrag(rest),
            });
            aenderungen.push(Aenderung::ZeileEntfernen { zeile: nr });
        }
        if aenderungen.is_empty() || (nur.is_none() && gezaehlt < 2) {
            return None;
        }
        Some(Korrektur::Aendere {
            art: Ersetzungsart::SpalteInKopf,
            aenderungen,
        })
    }

    /// Die Korrekturvorschläge zu einem Hinweis der gelesenen Datei: Nennt eine Frage
    /// einen Namen, den es nicht gibt (Größe, Nachweis, Punkt, Auswahl, Zeile einer
    /// Auswahl), höchstens [`HOECHSTENS_AEHNLICHE`] ähnliche unter dem, was an der Stelle
    /// gültig ist, die ähnlichsten zuerst. Zu jedem anderen Hinweis nichts.
    #[must_use]
    pub fn korrekturen_zu_hinweis(&self, hinweis: &Hinweis, quelle: &dyn Quelle) -> Vec<Korrektur> {
        if hinweis.stelle.datei != Datei::HAUPT {
            return Vec::new();
        }
        let hindernis = match &hinweis.ursache {
            Hinweisursache::Frage { hindernis, .. } => hindernis,
            Hinweisursache::PunktwertNichtPositiv {
                name: Some(name), ..
            } => return self.bereich_entfernen(*name).into_iter().collect(),
            Hinweisursache::Metadaten { aenderung, .. } => {
                return aenderung
                    .iter()
                    .map(|a| match a {
                        crate::metadaten::Aenderung::Ersetze { stelle, text } => {
                            Korrektur::Ersetze {
                                art: Ersetzungsart::Metadaten,
                                stelle: *stelle,
                                text: text.clone(),
                            }
                        }
                        crate::metadaten::Aenderung::ZeileEntfernen { zeile } => {
                            Korrektur::ZeileEntfernen { zeile: *zeile }
                        }
                    })
                    .collect();
            }
            Hinweisursache::AnschlussOffen { anschluss, fluesse } => {
                return self
                    .fluss_null(hinweis.stelle.zeile, anschluss, fluesse)
                    .into_iter()
                    .collect();
            }
            _ => return Vec::new(),
        };
        if let Fragehindernis::Spaltengroesse {
            tabelle,
            zeilen,
            wort,
            ..
        } = hindernis
        {
            let mut liste = Vec::new();
            if *wort == crate::frage::Fragewort::Bekannt
                && let [zeile] = zeilen.as_slice()
            {
                liste.extend(self.glied_ersetzen(
                    hinweis.stelle,
                    format!("{tabelle} = {}", crate::zeilenname::geschrieben(zeile)),
                ));
            }
            liste.extend(self.glied_entfernen(hinweis.stelle, true));
            return liste;
        }
        if let Fragehindernis::NeueAchseNachTeilmenge { .. } = hindernis {
            return self.neue_achsenzeile(hinweis.stelle).into_iter().collect();
        }
        let ganz = match hindernis {
            Fragehindernis::UnbekannteGroesse { .. }
            | Fragehindernis::UnbekannteAuswahl { .. }
            | Fragehindernis::UnbekannterName { .. }
            | Fragehindernis::UnbekannteZeile { .. } => false,
            Fragehindernis::UnbekannterNachweis { .. }
            | Fragehindernis::UnbekannterPunkt { .. } => true,
            _ => return Vec::new(),
        };
        self.aehnliche_an(hinweis.stelle, ganz, false, quelle)
    }

    /// Schneidet die Zeile ab dem Komma vor dem Glied an `glied` ab und setzt den Rest in
    /// eine neue Zeile darunter, mit demselben Einzug und Wort. `None`, wenn vor dem Glied
    /// kein Komma steht.
    fn neue_achsenzeile(&self, glied: Stelle) -> Option<Korrektur> {
        let zeile = self.zeile(glied.zeile)?;
        let inhalt: Vec<char> = ohne_kommentar(zeile).trim_end().chars().collect();
        let ab = glied.spalte.checked_sub(1)?;
        let komma = inhalt.get(..ab)?.iter().rposition(|&c| c == ',')?;
        let einzug: String = zeile.chars().take_while(|c| c.is_whitespace()).collect();
        let nach_einzug: String = inhalt.iter().skip(einzug.chars().count()).collect();
        let wort = nach_einzug.split_whitespace().next()?;
        // Der Abstand hinter dem Wort wie in der Zeile, damit die Glieder untereinander stehen.
        let abstand: String = nach_einzug
            .get(wort.len()..)?
            .chars()
            .take_while(|c| c.is_whitespace())
            .collect();
        let rest: String = inhalt.get(ab..)?.iter().collect();
        Some(Korrektur::Ersetze {
            art: Ersetzungsart::NeueAchsenzeile,
            stelle: Stelle {
                datei: Datei::HAUPT,
                zeile: glied.zeile,
                spalte: komma + 1,
                laenge: inhalt.len() - komma,
            },
            text: format!("\n{einzug}{wort}{abstand}{rest}"),
        })
    }

    /// ` 0..L` hinter die Einheit einer Laufgröße ohne Spanne im Baustein.
    fn spanne_ergaenzen(&self, nummer: usize) -> Option<Korrektur> {
        let zeile = ohne_kommentar(self.zeile(nummer)?);
        let klammer = zeile.find(']')?;
        let spalte = zeile.get(..=klammer)?.chars().count() + 1;
        let folgt = zeile
            .get(klammer + 1..)
            .and_then(|r| r.chars().next())
            .is_some_and(|c| !c.is_whitespace());
        Some(Korrektur::Ersetze {
            art: Ersetzungsart::SpanneErgaenzen,
            stelle: Stelle {
                datei: Datei::HAUPT,
                zeile: nummer,
                spalte,
                laenge: 0,
            },
            text: format!(" 0..L{}", if folgt { " " } else { "" }),
        })
    }

    /// Entfernt den Bereich hinter der Einheit in der Zeile `quantity`, deren Name an `name`
    /// steht, samt dem Leerzeichen davor; `None`, wenn die Zeile keinen Bereich hat oder
    /// keine Einheit in eckigen Klammern trägt.
    fn bereich_entfernen(&self, name: Stelle) -> Option<Korrektur> {
        let zeile = ohne_kommentar(self.zeile(name.zeile)?);
        let ab_name: String = zeile.chars().skip(name.spalte - 1).collect();
        let bis_klammer = ab_name.find(']')?;
        let dahinter = ab_name.get(bis_klammer + 1..)?;
        let vor_beschreibung = dahinter.split('"').next().unwrap_or_default();
        let wort = vor_beschreibung
            .split_whitespace()
            .find(|w| w.contains(".."))?;
        let im_dahinter = vor_beschreibung.find(wort)?;
        // Ab dem Ende der Einheit bis zum Ende des Bereichs: die Leerzeichen und das Wort.
        let spalte = name.spalte + ab_name.get(..=bis_klammer)?.chars().count();
        let laenge = dahinter.get(..im_dahinter + wort.len())?.chars().count();
        Some(Korrektur::Ersetze {
            art: Ersetzungsart::BereichEntfernen,
            stelle: Stelle {
                datei: Datei::HAUPT,
                zeile: name.zeile,
                spalte,
                laenge,
            },
            text: String::new(),
        })
    }

    /// Hinter der Zeile `nummer` (der Zeile des Teils) je Fluss des offenen Anschlusses ein
    /// Block, der ihn null setzt: `block f2_b_frei: f2.b.F = 0`. Ein gewöhnlicher Block,
    /// kein neues Wort: Er steht im Bild und im Rechenweg wie jeder andere und lässt sich
    /// durch eine Last ersetzen. `None`, wenn es die Zeile nicht gibt.
    fn fluss_null(&self, nummer: usize, anschluss: &str, fluesse: &[String]) -> Option<Korrektur> {
        let zeile = self.zeile(nummer)?;
        let einzug: String = zeile.chars().take_while(|c| c.is_whitespace()).collect();
        let stamm = anschluss.replace('.', "_");
        let mut text = String::new();
        for fluss in fluesse {
            let glied = fluss.rsplit('.').next().unwrap_or(fluss);
            let name = if fluesse.len() == 1 {
                format!("{stamm}_{}", t!("frei", "free"))
            } else {
                format!("{stamm}_{glied}_{}", t!("frei", "free"))
            };
            let _ = write!(text, "\n{einzug}block {name}: {fluss} = 0");
        }
        Some(Korrektur::Ersetze {
            art: Ersetzungsart::FlussNull,
            stelle: Stelle {
                datei: Datei::HAUPT,
                zeile: nummer,
                spalte: zeile.chars().count() + 1,
                laenge: 0,
            },
            text,
        })
    }

    /// Die Korrekturvorschläge zu einem Lesefehler der gelesenen Datei, siehe
    /// [`crate::korrektur`]: erst die Ersetzungen, die ähnlichste zuerst, dann das
    /// Anlegen. Leer, wenn der Kern nichts vorschlagen kann oder der Fehler in einer
    /// genutzten Datei steht. `quelle` nennt die Dateien für `import`.
    #[must_use]
    pub fn korrekturen(&self, fehler: &LeseFehler, quelle: &dyn Quelle) -> Vec<Korrektur> {
        if fehler.stelle.datei != Datei::HAUPT {
            return Vec::new();
        }
        let mut liste = Vec::new();
        if zahl_erwartet(&fehler.ursache) {
            liste.extend(self.dezimalpunkt(fehler.stelle));
        }
        if let LeseUrsache::AnhangOhneKnoten {
            entfernbar: true, ..
        } = fehler.ursache
        {
            liste.push(Korrektur::Ersetze {
                art: Ersetzungsart::Metadaten,
                stelle: fehler.stelle,
                text: String::new(),
            });
        }
        if let LeseUrsache::Baustein(BausteinFehler::EndeFehlt { .. }) = fehler.ursache {
            liste.extend(self.ende(fehler.stelle.zeile));
        }
        if let LeseUrsache::Baustein(BausteinFehler::AnschlussAusserhalb) = fehler.ursache {
            liste.push(Korrektur::Ersetze {
                art: Ersetzungsart::Zeilenanfang,
                stelle: fehler.stelle,
                text: "quantity".to_owned(),
            });
        }
        if let LeseUrsache::Zeilenname(Zeilennamenfehler::OhneAnfuehrungszeichen { name }) =
            &fehler.ursache
            && ist_zeilenname(name)
        {
            liste.extend(self.alle_nennungen(fehler.stelle, name));
            liste.push(Korrektur::Ersetze {
                art: Ersetzungsart::Anfuehrungszeichen,
                stelle: fehler.stelle,
                text: format!("\"{name}\""),
            });
        }
        if let LeseUrsache::LeereGruppe { kopf } = &fehler.ursache {
            liste.push(Korrektur::Ersetze {
                art: Ersetzungsart::ZuAbhaengigkeit,
                stelle: fehler.stelle,
                text: format!("{kopf} depends"),
            });
        }
        if let LeseUrsache::EinheitenFehlen { ersatz, .. } = &fehler.ursache {
            liste.push(Korrektur::Ersetze {
                art: Ersetzungsart::Einheit,
                stelle: fehler.stelle,
                text: ersatz.clone(),
            });
        }
        if let LeseUrsache::Nutze(NutzeFehler::BibliothekUnbekannt { pfad, bekannte }) =
            &fehler.ursache
        {
            liste.extend(self.andere_bibliothek(fehler.stelle, pfad, bekannte, quelle));
        }
        liste.extend(self.aus_der_zeile(fehler));
        if nennt_unbekanntes(&fehler.ursache) {
            liste.extend(self.aehnliche(fehler, quelle));
        }
        if groesse_fehlt(&fehler.ursache) && fehler.art == Fehlerart::Eigen {
            liste.extend(self.anlegen(fehler.stelle, quelle));
        }
        // Dieselbe Korrektur aus zwei Quellen (altes Schlüsselwort und ähnlicher Name) nur
        // einmal.
        let mut einmal = Vec::with_capacity(liste.len());
        for k in liste {
            if !einmal.contains(&k) {
                einmal.push(k);
            }
        }
        einmal
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abstaende() {
        assert_eq!(abstand("sigHzull", "sigHzul"), 1);
        assert_eq!(abstand("quantiy", "quantity"), 1);
        assert_eq!(abstand("bolck", "block"), 1);
        assert_eq!(abstand("abc", "abc"), 0);
        assert_eq!(abstand("", "abc"), 3);
        assert_eq!(abstand("z1", "d2"), 2);
        assert_eq!(grenze(1), 0);
        assert_eq!(grenze(2), 1);
        assert_eq!(grenze(3), 1);
        assert_eq!(grenze(4), 2);
        assert_eq!(grenze(8), 2);
        assert_eq!(grenze(9), 3);
    }
}
