//! Was die Codeansicht über den Text einer Datei weiß, als reine Werte: geladener und
//! getippter Text, Stand, Speicherzustand, Entwürfe. Keine Ansicht, kein Faden; die
//! Bauteile in [`super::ansicht`] verdrahten das nur.

use std::collections::BTreeMap;

use protokoll::{
    BausteinName, DateiPfad, Dateiuebersicht, Gesetzt, GroesseInfo, Meldung, Meldungsart,
    Ordnerstand,
};
use serde::Serialize;

/// Wie es um den Text im Editor steht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Speicherzustand {
    /// Der Text im Editor ist der gespeicherte.
    Gespeichert,
    /// Der Text hat eigene Fehler und ist nicht gespeichert.
    NichtGespeichert {
        /// Zahl der eigenen Fehler in dieser Datei.
        fehler: usize,
    },
    /// Seit dem Laden hat sich die Datei geändert; der Text im Editor ist nicht gespeichert.
    Veraltet,
    /// Der Ordner ist nur lesbar.
    NurLesen,
    /// Schreiben gescheitert.
    Fehler(String),
}

impl Speicherzustand {
    /// Text in der Kopfzeile.
    #[must_use]
    pub fn text(&self) -> String {
        match self {
            Self::Gespeichert => t!("gespeichert", "saved").to_owned(),
            Self::NichtGespeichert { fehler: 1 } => {
                t!("nicht gespeichert: 1 Fehler", "not saved: 1 error").to_owned()
            }
            Self::NichtGespeichert { fehler } => t!(
                format!("nicht gespeichert: {fehler} Fehler"),
                format!("not saved: {fehler} errors")
            ),
            Self::Veraltet => t!(
                "nicht gespeichert: die Datei wurde inzwischen geändert",
                "not saved: the file has changed meanwhile"
            )
            .to_owned(),
            Self::NurLesen => t!(
                "nicht gespeichert: der Ordner ist nur lesbar",
                "not saved: the folder is read-only"
            )
            .to_owned(),
            Self::Fehler(f) => t!(format!("nicht gespeichert: {f}"), format!("not saved: {f}")),
        }
    }

    /// Ob der Zustand gut ist (grün) oder nicht (rot).
    #[must_use]
    pub fn gut(&self) -> bool {
        matches!(self, Self::Gespeichert)
    }
}

/// Der Text einer Datei in der Codeansicht. Gibt es nur für eine geladene Datei.
#[derive(Debug, Clone, PartialEq)]
pub struct Sitzung {
    /// Die Datei.
    pub datei: DateiPfad,
    /// Stand des Ordners, zu dem `gespeichert` gehört.
    pub stand: Ordnerstand,
    /// Der Text auf der Platte (beim Laden oder letzten Speichern).
    pub gespeichert: String,
    /// Der Text im Editor.
    pub getippt: String,
    /// Wie es um `getippt` steht.
    pub zustand: Speicherzustand,
    /// Die Meldungen zu `getippt` (alle Dateien; der Editor zeigt die eigenen).
    pub meldungen: Vec<Meldung>,
    /// Hinweise beim Überfahren der Namen.
    pub woerter: BTreeMap<String, String>,
}

impl Sitzung {
    /// Eine frisch geladene Datei.
    #[must_use]
    pub fn geladen(
        datei: DateiPfad,
        stand: Ordnerstand,
        text: String,
        meldungen: Vec<Meldung>,
        woerter: BTreeMap<String, String>,
    ) -> Self {
        Self {
            datei,
            stand,
            gespeichert: text.clone(),
            getippt: text,
            zustand: Speicherzustand::Gespeichert,
            meldungen,
            woerter,
        }
    }

    /// Ob der Text im Editor vom gespeicherten abweicht.
    #[must_use]
    pub fn ungespeichert(&self) -> bool {
        self.gespeichert != self.getippt
    }

    /// Die Meldungen eines nicht gespeicherten Texts (für die Meldungsliste unten), sonst
    /// keine.
    #[must_use]
    pub fn entwurfsmeldungen(&self) -> Option<&[Meldung]> {
        (!self.zustand.gut()).then_some(self.meldungen.as_slice())
    }

    /// Trägt die Antwort auf das Speichern von `text` ein. Gibt `true`, wenn gespeichert.
    pub fn gesetzt(&mut self, text: &str, antwort: Result<Gesetzt, String>) -> bool {
        match antwort {
            Ok(Gesetzt::Gespeichert { stand, neu_gelesen }) => {
                self.stand = stand;
                text.clone_into(&mut self.gespeichert);
                self.zustand = Speicherzustand::Gespeichert;
                self.meldungen = neu_gelesen
                    .into_iter()
                    .filter(|n| n.datei == self.datei)
                    .flat_map(|n| n.meldungen)
                    .collect();
                true
            }
            Ok(Gesetzt::EigeneFehler { meldungen }) => {
                let fehler = meldungen
                    .iter()
                    .filter(|m| m.datei == self.datei && m.art == Meldungsart::Eigen)
                    .count();
                self.meldungen = meldungen;
                self.zustand = Speicherzustand::NichtGespeichert { fehler };
                false
            }
            Ok(Gesetzt::Veraltet { .. }) => {
                self.zustand = Speicherzustand::Veraltet;
                false
            }
            Ok(Gesetzt::NurLesen) => {
                self.zustand = Speicherzustand::NurLesen;
                false
            }
            Err(f) => {
                self.zustand = Speicherzustand::Fehler(f);
                false
            }
        }
    }
}

/// Was nach einem neuen Stand des Ordners mit der Sitzung geschieht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NachNeuemStand {
    /// Nichts: Der Stand ist nicht neuer oder gehört zu einer anderen Datei.
    Nichts,
    /// Nichts getippt: den Text der Platte übernehmen, Schreibmarke behalten.
    Neuladen,
    /// Getippter Text: nachsehen, ob sich die Datei selbst geändert hat.
    Nachsehen,
}

/// Entscheidet, was ein neuer Stand `neu` für die Sitzung bedeutet.
#[must_use]
pub fn nach_neuem_stand(sitzung: &Sitzung, datei: &DateiPfad, neu: Ordnerstand) -> NachNeuemStand {
    if neu <= sitzung.stand || &sitzung.datei != datei {
        NachNeuemStand::Nichts
    } else if sitzung.ungespeichert() {
        NachNeuemStand::Nachsehen
    } else {
        NachNeuemStand::Neuladen
    }
}

/// Ein ungespeicherter Text von vorhin: worauf er aufsetzte und was getippt war.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entwurf {
    /// Der gespeicherte Text, auf dem er aufsetzte.
    pub basis: String,
    /// Der getippte Text.
    pub text: String,
}

/// Was beim Laden mit einem Entwurf geschieht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entwurfsfund {
    /// Die Datei ist unverändert: Der Entwurf steht wieder im Editor.
    Wiederhergestellt,
    /// Die Datei hat sich seitdem geändert: Der Entwurf wird nur angeboten.
    Angeboten(String),
    /// Ein Entwurf aus einem früheren Lauf der App (von der Platte): nur angeboten.
    VonFrueher(String),
}

/// Was ein Entwurf beim Laden von `datei_text` bedeutet: `None`, wenn er nichts mehr
/// enthält (gleich der Datei); `Some(true)`, wenn er auf genau diesem Text aufsetzte
/// (wiederherstellen); `Some(false)`, wenn sich die Datei seitdem geändert hat (anbieten).
#[must_use]
pub fn entwurf_beim_laden(entwurf: &Entwurf, datei_text: &str) -> Option<bool> {
    if entwurf.text == datei_text {
        return None;
    }
    Some(entwurf.basis == datei_text)
}

/// Bereich im Dokument des Editors in UTF-16-Einheiten, wie `CodeMirror` zählt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Utf16Bereich {
    /// Anfang.
    pub von: usize,
    /// Ende (ausschließlich).
    pub bis: usize,
}

/// Rechnet eine Stelle des Kerns (Zeile ab 1, Spalte ab 1 und Länge in Zeichen) in einen
/// Bereich des Editors um (UTF-16-Einheiten ab Dokumentanfang). Ein Zeilenende zählt wie
/// im Editor als eine Einheit, auch `\r\n`. Liegt die Stelle hinter dem Text, endet der
/// Bereich am Textende.
#[must_use]
pub fn utf16_bereich(text: &str, zeile: usize, spalte: usize, laenge: usize) -> Utf16Bereich {
    let mut anfang = 0;
    for (i, z) in text.split('\n').enumerate() {
        let z = z.strip_suffix('\r').unwrap_or(z);
        if i + 1 == zeile {
            let einheiten =
                |zeichen: usize| -> usize { z.chars().take(zeichen).map(char::len_utf16).sum() };
            return Utf16Bereich {
                von: anfang + einheiten(spalte.saturating_sub(1)),
                bis: anfang + einheiten(spalte.saturating_sub(1) + laenge),
            };
        }
        anfang += z.encode_utf16().count() + 1;
    }
    let ende = anfang.saturating_sub(1);
    Utf16Bereich {
        von: ende,
        bis: ende,
    }
}

/// Eine Unterstreichung im Editor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Editormeldung {
    /// Anfang in UTF-16-Einheiten.
    pub von: usize,
    /// Ende in UTF-16-Einheiten.
    pub bis: usize,
    /// `eigen`, `folge` oder `hinweis`.
    pub art: &'static str,
    /// Der Satz der Meldung.
    pub satz: String,
}

/// Die Meldungen der Datei `datei` als Unterstreichungen im Text `text`. Die einzige
/// Quelle der Unterstreichungen: Der Editor erfindet keine eigenen, also steht alles, was er
/// zeigt, mit gleicher Art auch in der Meldungsliste. Nur Größen in einem Block (oft
/// gewollt) bleiben weg ([`protokoll::Bauhinweisart::im_editor`]).
#[must_use]
pub fn editormeldungen(text: &str, datei: &DateiPfad, meldungen: &[Meldung]) -> Vec<Editormeldung> {
    meldungen
        .iter()
        .filter(|m| &m.datei == datei)
        .filter(|m| m.bau.as_ref().is_none_or(|b| b.art.im_editor()))
        .map(|m| {
            let b = utf16_bereich(text, m.stelle.zeile, m.stelle.spalte, m.stelle.laenge);
            Editormeldung {
                von: b.von,
                bis: b.bis,
                art: match m.art {
                    Meldungsart::Eigen => "eigen",
                    Meldungsart::Folge => "folge",
                    Meldungsart::Hinweis => "hinweis",
                },
                satz: m.satz.clone(),
            }
        })
        .collect()
}

/// Hinweis beim Überfahren eines Größennamens: Beschreibung, Einheit, Art.
#[must_use]
pub fn hinweis(g: &GroesseInfo) -> String {
    let mut text = if g.beschreibung.is_empty() {
        format!("{} [{}]", g.name, g.einheit)
    } else {
        format!("{}: {} [{}]", g.name, g.beschreibung, g.einheit)
    };
    let art = match g.art {
        protokoll::Art::Waehlbar => t!("wählbar", "design"),
        protokoll::Art::Abzudecken => t!("abzudecken", "demand"),
        protokoll::Art::Unsicher => t!("unsicher", "uncertain"),
        protokoll::Art::Folgt => "",
    };
    if !art.is_empty() {
        text.push_str(", ");
        text.push_str(art);
    }
    text
}

/// Die Hinweise zu allen Größen der Übersicht.
#[must_use]
pub fn woerter(u: &Dateiuebersicht) -> BTreeMap<String, String> {
    u.groessen
        .iter()
        .map(|g| (g.name.als_str().to_owned(), hinweis(g)))
        .collect()
}

/// Die erste Zeile des Bausteins `ebene` in der Datei, wenn er dort steht.
#[must_use]
pub fn zeile_der_ebene(u: &Dateiuebersicht, ebene: &BausteinName) -> Option<usize> {
    u.bausteine
        .iter()
        .find(|b| &b.name == ebene)
        .map(|b| b.zeilen.erste)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Der Editor zeigt nur, was auch in der Meldungsliste steht, mit gleicher Art: Eine
    /// fehlende Beschreibung ist ein Hinweis, eine Größe in einem Block bleibt weg.
    #[test]
    fn editor_zeigt_meldungen_mit_gleicher_art() {
        use protokoll::{Bauhinweis, Bauhinweisart, Textstelle};
        let datei = DateiPfad::neu("a.wn").unwrap();
        let meldung = |zeile, art| Meldung {
            datei: datei.clone(),
            stelle: Textstelle {
                zeile,
                spalte: 10,
                laenge: 1,
            },
            art: Meldungsart::Hinweis,
            satz: format!("{zeile}"),
            bau: Some(Bauhinweis {
                element: "groesse:a".into(),
                baustein: None,
                art,
            }),
        };
        let text = "quantity a [m]\nquantity b [m]\n";
        let im_editor = editormeldungen(
            text,
            &datei,
            &[
                meldung(1, Bauhinweisart::BeschreibungFehlt),
                meldung(
                    2,
                    Bauhinweisart::GroesseInEinemBlock {
                        block: "B".into(),
                        katalog: None,
                    },
                ),
            ],
        );
        assert_eq!(im_editor.len(), 1);
        assert_eq!(
            (im_editor[0].art, im_editor[0].satz.as_str()),
            ("hinweis", "1")
        );
    }

    #[test]
    fn umrechnung_mit_umlaut_und_zeichen_ausserhalb_der_grundebene() {
        // Zeile 2 enthält ein Ä (1 Einheit) und ein 𝜎 (2 Einheiten, außerhalb der BMP).
        let text = "quantity a [m]\r\nblock Ä: 𝜎 = 2*a\nend";
        assert_eq!(
            utf16_bereich(text, 2, 1, 5),
            Utf16Bereich { von: 15, bis: 20 }
        );
        assert_eq!(
            utf16_bereich(text, 2, 10, 1),
            Utf16Bereich { von: 24, bis: 26 }
        );
        assert_eq!(
            utf16_bereich(text, 2, 12, 1),
            Utf16Bereich { von: 27, bis: 28 }
        );
        assert_eq!(
            utf16_bereich(text, 3, 1, 3),
            Utf16Bereich { von: 33, bis: 36 }
        );
        // Hinter dem Text: am Ende.
        assert_eq!(utf16_bereich(text, 9, 1, 1).von, 36);
    }

    #[test]
    fn entwurf_kommt_nur_auf_unveraendertem_stand_zurueck() {
        let e = Entwurf {
            basis: "alt".to_owned(),
            text: "alt und mehr".to_owned(),
        };
        assert_eq!(entwurf_beim_laden(&e, "alt"), Some(true));
        assert_eq!(entwurf_beim_laden(&e, "anders"), Some(false));
        assert_eq!(entwurf_beim_laden(&e, "alt und mehr"), None);
    }

    fn sitzung(getippt: &str) -> Sitzung {
        let mut s = Sitzung::geladen(
            DateiPfad::neu("a.wn").unwrap(),
            Ordnerstand::ANFANG,
            "alt".to_owned(),
            Vec::new(),
            BTreeMap::new(),
        );
        getippt.clone_into(&mut s.getippt);
        s
    }

    #[test]
    fn neuer_stand_laedt_nur_ohne_getippten_text_neu() {
        let s = sitzung("alt");
        let d = s.datei.clone();
        let neu = Ordnerstand::ANFANG.naechster();
        assert_eq!(
            nach_neuem_stand(&s, &d, Ordnerstand::ANFANG),
            NachNeuemStand::Nichts
        );
        assert_eq!(nach_neuem_stand(&s, &d, neu), NachNeuemStand::Neuladen);
        assert_eq!(
            nach_neuem_stand(&sitzung("neu"), &d, neu),
            NachNeuemStand::Nachsehen
        );
        let andere = DateiPfad::neu("b.wn").unwrap();
        assert_eq!(nach_neuem_stand(&s, &andere, neu), NachNeuemStand::Nichts);
    }

    #[test]
    fn eigene_fehler_halten_den_text_ungespeichert() {
        let mut s = sitzung("neu");
        assert!(!s.gesetzt(
            "neu",
            Ok(Gesetzt::EigeneFehler {
                meldungen: Vec::new()
            })
        ));
        assert_eq!(s.zustand, Speicherzustand::NichtGespeichert { fehler: 0 });
        assert!(s.ungespeichert());
        assert!(s.entwurfsmeldungen().is_some());
        let stand = Ordnerstand::ANFANG.naechster();
        assert!(s.gesetzt(
            "neu",
            Ok(Gesetzt::Gespeichert {
                stand,
                neu_gelesen: Vec::new()
            })
        ));
        assert!(!s.ungespeichert());
        assert_eq!(s.stand, stand);
        assert!(s.entwurfsmeldungen().is_none());
    }
}
