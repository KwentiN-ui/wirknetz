//! Die letzte Sitzung je Projektordner: offene Datei, Vorwahl, Ebene und gespeicherte Frage.
//!
//! Gemerkt in den Einstellungen, sobald sich etwas davon ändert ([`use_sitzung_merken`]);
//! beim Öffnen eines Ordners ohne genannte Datei wiederhergestellt ([`pruefe`], aus
//! `projekt.rs`). Was es nicht mehr gibt (Datei, Baustein der Ebene, gespeicherte Frage),
//! fällt still weg. Text und Prüfung sind reine Funktionen.

use std::path::{Path, PathBuf};

use dienst::Ordner;
use dioxus::prelude::*;
use protokoll::{BausteinName, DateiPfad, EbenenAnfrage, FragenAnfrage, TeilName};

use crate::ebene::{Ebenenort, Glied};
use crate::einstellungen;
use crate::fenster::{Fensterzustand, Vorwahl};

/// Die letzte Sitzung in einem Projektordner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sitzung {
    /// Der Projektordner (absolut).
    pub ordner: PathBuf,
    /// Die offene Datei.
    pub datei: DateiPfad,
    /// Bauen oder Fragen.
    pub vorwahl: Vorwahl,
    /// Die offene Ebene.
    pub ebene: Ebenenort,
    /// Die gespeicherte Frage, aus der die offene hervorging.
    pub frage: Option<String>,
}

/// Ob ein Name sich in einer Zeile der Einstellungen hin und zurück lesen lässt.
fn schreibbar(name: &str) -> bool {
    !name.is_empty() && !name.contains(['\t', '\n', '\r', '/', ':', '@'])
}

impl Sitzung {
    /// Der Wert für die Einstellungen: `datei⇥vorwahl⇥ebene⇥frage⇥ordner` (der Ordner zuletzt,
    /// er darf alles außer Zeilenumbrüchen enthalten). `None`, wenn sich der Ordner nicht
    /// schreiben lässt. Lässt sich die Ebene oder Frage nicht schreiben, steht dort die oberste
    /// Ebene oder keine Frage.
    #[must_use]
    pub fn als_text(&self) -> Option<String> {
        let ordner = self.ordner.to_str().filter(|o| !o.contains(['\n', '\r']))?;
        let vorwahl = match self.vorwahl {
            Vorwahl::Bauen => "bauen",
            Vorwahl::Fragen => "fragen",
            Vorwahl::Code => "code",
        };
        let ebene = match &self.ebene {
            Ebenenort::Baustein(b) if schreibbar(b.als_str()) => format!("@{b}"),
            Ebenenort::Oberste | Ebenenort::Baustein(_) => String::new(),
            Ebenenort::Teil { .. } => {
                let glieder = self.ebene.glieder();
                if glieder
                    .iter()
                    .all(|g| schreibbar(g.teil.als_str()) && schreibbar(g.baustein.als_str()))
                {
                    glieder
                        .iter()
                        .map(|g| format!("{}:{}", g.teil, g.baustein))
                        .collect::<Vec<_>>()
                        .join("/")
                } else {
                    String::new()
                }
            }
        };
        let frage = self
            .frage
            .as_deref()
            .filter(|f| schreibbar(f))
            .unwrap_or("");
        Some(format!(
            "{}\t{vorwahl}\t{ebene}\t{frage}\t{ordner}",
            self.datei
        ))
    }

    /// Liest den Wert aus den Einstellungen; `None` bei unlesbarem Wert.
    #[must_use]
    pub fn aus_text(text: &str) -> Option<Self> {
        let mut teile = text.splitn(5, '\t');
        let datei = DateiPfad::neu(teile.next()?).ok()?;
        let vorwahl = match teile.next()? {
            "bauen" => Vorwahl::Bauen,
            "fragen" => Vorwahl::Fragen,
            "code" => Vorwahl::Code,
            _ => return None,
        };
        let ebene = ebene_aus_text(teile.next()?)?;
        let frage = Some(teile.next()?)
            .filter(|f| !f.is_empty())
            .map(str::to_owned);
        let ordner = PathBuf::from(teile.next().filter(|o| !o.is_empty())?);
        Some(Self {
            ordner,
            datei,
            vorwahl,
            ebene,
            frage,
        })
    }
}

fn ebene_aus_text(text: &str) -> Option<Ebenenort> {
    if text.is_empty() {
        return Some(Ebenenort::Oberste);
    }
    if let Some(b) = text.strip_prefix('@') {
        return schreibbar(b).then(|| Ebenenort::Baustein(BausteinName::neu(b)));
    }
    let glieder = text
        .split('/')
        .map(|g| {
            let (teil, baustein) = g.split_once(':')?;
            (schreibbar(teil) && schreibbar(baustein)).then(|| Glied {
                teil: TeilName::neu(teil),
                baustein: BausteinName::neu(baustein),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Ebenenort::teil(glieder)
}

/// Was beim Öffnen eines Ordners von seiner letzten Sitzung noch gilt.
#[derive(Debug, Clone, PartialEq)]
pub struct Wiederherstellung {
    /// Die Datei.
    pub datei: DateiPfad,
    /// Bauen oder Fragen.
    pub vorwahl: Vorwahl,
    /// Die Ebene (die oberste, wenn es die gemerkte nicht mehr gibt).
    pub ebene: Ebenenort,
    /// Die gespeicherte Frage mit ihren Paaren, wenn es sie noch gibt.
    pub frage: Option<(String, Vec<(String, String)>)>,
}

/// Prüft die gemerkte Sitzung gegen den eben gelesenen Ordner (Arbeitsfaden: rechnet
/// höchstens das Bild einer Bausteinebene). `None`, wenn es die Datei nicht mehr gibt.
#[must_use]
pub fn pruefe(sitzung: Sitzung, ordner: &Ordner) -> Option<Wiederherstellung> {
    let bestand = ordner.bestand();
    if !bestand.pfade().contains(&sitzung.datei) {
        return None;
    }
    let ebene = match sitzung.ebene {
        Ebenenort::Oberste => Ebenenort::Oberste,
        ort => {
            let gibt_es = bestand
                .ebene_ganz(&EbenenAnfrage {
                    datei: sitzung.datei.clone(),
                    ebene: ort.wahl(),
                    fenster: None,
                    frage: None,
                    um: None,
                    punkt: None,
                    eingeklappt: Vec::new(),
                })
                .is_ok();
            if gibt_es { ort } else { Ebenenort::Oberste }
        }
    };
    let frage = sitzung.frage.and_then(|name| {
        let fragen = bestand
            .gespeicherte_fragen(&FragenAnfrage {
                datei: sitzung.datei.clone(),
            })
            .ok()?;
        let paare = fragen.into_iter().find(|f| f.name == name)?.abfrage;
        Some((name, paare))
    });
    Some(Wiederherstellung {
        datei: sitzung.datei,
        vorwahl: sitzung.vorwahl,
        ebene,
        frage,
    })
}

/// Setzt Vorwahl, Ebene und Frage einer Wiederherstellung ins Fenster. Erst nach dem
/// Zurücksetzen beim Projektwechsel rufen.
pub fn setze(fenster: Fensterzustand, w: Wiederherstellung) {
    let Fensterzustand {
        mut vorwahl,
        mut ebene,
        fragen,
        ..
    } = fenster;
    vorwahl.set(w.vorwahl);
    ebene.with_mut(|e| e.ort = w.ebene);
    if let Some((name, paare)) = w.frage {
        let mut f = fragen.fragen;
        let datei = w.datei;
        f.with_mut(|f| {
            *f.fuer(&datei) =
                crate::fragen::Fragestand::aus_paaren(datei.modell(), &paare, Some(name));
        });
    }
}

/// Im Fenster: merkt die Sitzung in den Einstellungen, sobald sich Datei, Vorwahl, Ebene
/// oder gespeicherte Frage ändern.
pub fn use_sitzung_merken(zustand: Fensterzustand) {
    // Memos: Das Ebenensignal ändert sich oft (Fläche, Menüs), der Ort selten.
    let ort = use_memo(move || zustand.ebene.read().ort.clone());
    let offen = use_memo(move || {
        let projekt = zustand.projekt.read();
        let o = projekt.offen()?;
        Some((o.projekt.wurzel.clone(), o.datei.clone()?))
    });
    let frage = use_memo(move || {
        let (_, datei) = offen()?;
        zustand.fragen.fragen.read().von(&datei).gespeichert
    });
    use_effect(move || {
        let Some((ordner, datei)) = offen() else {
            return;
        };
        let sitzung = Sitzung {
            ordner,
            datei,
            vorwahl: (zustand.vorwahl)(),
            ebene: ort(),
            frage: frage(),
        };
        if einstellungen::lies().sitzung(&sitzung.ordner) != Some(&sitzung) {
            einstellungen::aendere(|e| e.merke_sitzung(sitzung));
        }
    });
}

/// Die gemerkte Sitzung für `ordner`.
#[must_use]
pub fn gemerkt(ordner: &Path) -> Option<Sitzung> {
    einstellungen::lies().sitzung(ordner).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sitzung(ebene: Ebenenort, frage: Option<&str>) -> Sitzung {
        Sitzung {
            ordner: PathBuf::from("C:\\Modelle\tmit Tab "),
            datei: DateiPfad::neu("unter/kran.wn").unwrap(),
            vorwahl: Vorwahl::Fragen,
            ebene,
            frage: frage.map(str::to_owned),
        }
    }

    #[test]
    fn text_hin_und_zurueck() {
        let s1 = Ebenenort::Oberste.betreten(TeilName::neu("s1"), BausteinName::neu("Stufe"));
        let lager = s1.betreten(TeilName::neu("lager"), BausteinName::neu("Lager"));
        for ebene in [
            Ebenenort::Oberste,
            Ebenenort::Baustein(BausteinName::neu("Stufe")),
            lager,
        ] {
            let s = sitzung(ebene, Some("leichtester"));
            assert_eq!(Sitzung::aus_text(&s.als_text().unwrap()), Some(s));
        }
        let ohne = sitzung(Ebenenort::Oberste, None);
        assert_eq!(Sitzung::aus_text(&ohne.als_text().unwrap()), Some(ohne));
    }

    #[test]
    fn unschreibbare_namen_fallen_auf_vorgaben() {
        let s = sitzung(
            Ebenenort::Baustein(BausteinName::neu("a/b")),
            Some("mit\tTab"),
        );
        let zurueck = Sitzung::aus_text(&s.als_text().unwrap()).unwrap();
        assert_eq!(zurueck.ebene, Ebenenort::Oberste);
        assert_eq!(zurueck.frage, None);
    }

    #[test]
    fn kaputter_text_gibt_nichts() {
        assert_eq!(Sitzung::aus_text(""), None);
        assert_eq!(Sitzung::aus_text("kran.wn\tbauen\t\t"), None);
        assert_eq!(Sitzung::aus_text("kran.wn\tmalen\t\t\t/m"), None);
        assert_eq!(Sitzung::aus_text("/abs.wn\tbauen\t\t\t/m"), None);
        assert_eq!(
            Sitzung::aus_text("kran.wn\tbauen\tohne_doppelpunkt\t\t/m"),
            None
        );
    }
}
