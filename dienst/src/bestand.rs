//! Die geladenen Modelle des Servers.

use protokoll::{
    AuswahlInfo, BlockInfo, BlockName, FrageFehler, Gleichsetzung, GroesseInfo, GroesseName,
    Kennung, LadeFehler, Liste, ModellEintrag, ModellName, ModellZustand, PunktInfo, PunktName,
    PunktWert, Stuetzpunkt, StuetzpunktAnfrage, SuchAnfrage, TeilInfo, TeilName,
};
use std::collections::HashMap;

use wirknetz_kern::{BlockId, GroesseId, Inhalt, Modell, Struktur, TeilId, lies_modell};

use crate::bild::teil_pfad;
use crate::text::{block_info, groesse_info};

/// Inhalt einer Modelldatei, wie der Server sie vorfindet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Quelle {
    /// Der Text der Datei.
    Text(String),
    /// Die Datei war nicht lesbar; Meldung des Betriebssystems.
    Unlesbar(String),
}

/// Ein geladenes Modell mit seinem Strukturgraphen und dem Suchtext je Größe.
pub(crate) struct Geladen {
    pub(crate) modell: &'static Modell,
    pub(crate) struktur: Struktur<'static>,
    /// Name und Beschreibung je Größe in Kleinbuchstaben, in der Reihenfolge der Größen.
    suchtext_groessen: Vec<String>,
    /// Ungleichungs-Blöcke mit Name und Formel in Kleinbuchstaben.
    suchtext_nachweise: Vec<(BlockId, String)>,
}

impl Geladen {
    fn neu(modell: Modell) -> Self {
        // Das Modell lebt bis zum Ende des Prozesses: Modelle ändern sich in diesem
        // Meilenstein nicht zur Laufzeit. So kann die `Struktur` das Modell ohne
        // Selbstreferenz und ohne `unsafe` leihen.
        let modell: &'static Modell = Box::leak(Box::new(modell));
        // Gleichgesetzte Größen sind auch unter ihren Namen in den Teilen zu finden.
        let mut innen: HashMap<GroesseId, String> = HashMap::new();
        for (t, teil) in modell.teile().iter() {
            let pfad = teil_pfad(modell, t);
            for (name, aussen) in teil.gleichgesetzt() {
                let text = innen.entry(aussen).or_default();
                text.push('\n');
                text.push_str(pfad.als_str());
                text.push(protokoll::PFAD_TRENNER);
                text.push_str(name);
            }
        }
        let suchtext_groessen = modell
            .groessen()
            .iter()
            .map(|(id, g)| {
                suchform(&format!(
                    "{}\n{}{}",
                    g.name(),
                    g.beschreibung().unwrap_or_default(),
                    innen.get(&id).map_or("", String::as_str)
                ))
            })
            .collect();
        let suchtext_nachweise = modell
            .bloecke()
            .iter()
            .filter(|(_, b)| match b.inhalt() {
                Inhalt::Ungleichung { .. } => true,
                Inhalt::Abhaengigkeit { .. }
                | Inhalt::Richtung { .. }
                | Inhalt::Staerke { .. }
                | Inhalt::Gleichung { .. }
                | Inhalt::Faelle(_)
                | Inhalt::Kennlinie(_)
                | Inhalt::Katalogspalte { .. } => false,
            })
            .filter_map(|(id, _)| {
                let info = block_info(modell, id)?;
                Some((id, suchform(&format!("{}\n{}", info.name, info.formel))))
            })
            .collect();
        Self {
            modell,
            struktur: Struktur::neu(modell),
            suchtext_groessen,
            suchtext_nachweise,
        }
    }
}

/// Zustand eines Modells.
enum Stand {
    Geladen(Box<Geladen>),
    Fehlerhaft(LadeFehler),
}

struct Eintrag {
    name: ModellName,
    stand: Stand,
}

/// Alle Modelle des Servers, unveränderlich nach dem Start.
pub struct Bestand {
    /// Nach Name sortiert.
    modelle: Vec<Eintrag>,
}

impl Bestand {
    /// Baut den Bestand aus den gefundenen Dateien. Eine fehlerhafte Datei verhindert den
    /// Start nicht, sie erscheint mit ihrer Meldung in der Modellliste.
    pub fn aus_quellen(quellen: impl IntoIterator<Item = (ModellName, Quelle)>) -> Self {
        let mut modelle: Vec<Eintrag> = quellen
            .into_iter()
            .map(|(name, quelle)| {
                let stand = match quelle {
                    Quelle::Unlesbar(text) => Stand::Fehlerhaft(LadeFehler::Datei { text }),
                    Quelle::Text(text) => match lies_modell(&text) {
                        Ok(modell) => Stand::Geladen(Box::new(Geladen::neu(modell))),
                        Err(fehler) => Stand::Fehlerhaft(lade_fehler(&fehler)),
                    },
                };
                Eintrag { name, stand }
            })
            .collect();
        modelle.sort_by(|a, b| a.name.cmp(&b.name));
        Self { modelle }
    }

    /// Modellliste (Anfrage 1).
    #[must_use]
    pub fn modellliste(&self) -> Liste<ModellEintrag> {
        Liste::aus(self.modelle.iter().map(|e| ModellEintrag {
            name: e.name.clone(),
            zustand: match &e.stand {
                Stand::Geladen(g) => ModellZustand::Geladen {
                    groessen: g.modell.groessen().len(),
                    bloecke: g.modell.bloecke().len(),
                    punkte: g.modell.punkte().len(),
                },
                Stand::Fehlerhaft(f) => ModellZustand::Fehlerhaft(f.clone()),
            },
        }))
    }

    /// `true`, wenn der Bestand ein Modell dieses Namens führt, geladen oder fehlerhaft.
    #[must_use]
    pub fn kennt(&self, name: &ModellName) -> bool {
        self.modelle.binary_search_by(|e| e.name.cmp(name)).is_ok()
    }

    /// Das geladene Modell zu einem Namen.
    pub(crate) fn geladen(&self, name: &ModellName) -> Result<&Geladen, FrageFehler> {
        let eintrag = self
            .modelle
            .binary_search_by(|e| e.name.cmp(name))
            .ok()
            .and_then(|i| self.modelle.get(i))
            .ok_or_else(|| FrageFehler::UnbekannteKennung(Kennung::Modell(name.clone())))?;
        match &eintrag.stand {
            Stand::Geladen(g) => Ok(g),
            Stand::Fehlerhaft(f) => Err(FrageFehler::ModellNichtGeladen {
                modell: name.clone(),
                text: match f {
                    LadeFehler::Datei { text } => text.clone(),
                    LadeFehler::Lesen { zeile, text } => format!("Zeile {zeile}: {text}"),
                    LadeFehler::StaerkeMitVorzeichen {
                        zeile,
                        block,
                        groesse,
                    } => format!("Zeile {zeile}: {}", staerke_mit_vorzeichen(block, groesse)),
                },
            }),
        }
    }

    /// Größen suchen (Anfrage 2): höchstens [`protokoll::HOECHSTENS`] Treffer und ihre
    /// Gesamtzahl. Ein Durchlauf über die Größen, ohne Kopie des Modells. Größen aus
    /// [`SuchAnfrage::ohne`] stehen schon in der Auflistung und zählen nicht mit.
    ///
    /// # Errors
    /// Unbekanntes oder nicht geladenes Modell.
    pub fn suche_groessen(&self, anfrage: &SuchAnfrage) -> Result<Liste<GroesseInfo>, FrageFehler> {
        let geladen = self.geladen(&anfrage.modell)?;
        let nadel = suchform(anfrage.text.trim());
        Ok(Liste::aus(
            geladen
                .modell
                .groessen()
                .iter()
                .zip(&geladen.suchtext_groessen)
                .filter(|(_, text)| text.contains(&nadel))
                .filter_map(|((id, _), _)| groesse_info(geladen.modell, id))
                .filter(|info| anfrage.art.is_none_or(|art| art == info.art))
                .filter(|info| !anfrage.ohne.contains(&info.name)),
        ))
    }

    /// Stützpunkte einer Kennlinie ab einer Nummer, höchstens [`protokoll::HOECHSTENS`];
    /// die Gesamtzahl zählt ab dieser Nummer.
    ///
    /// # Errors
    /// Unbekanntes oder nicht geladenes Modell, unbekannter Block oder keine Kennlinie.
    pub fn stuetzpunkte(
        &self,
        anfrage: &StuetzpunktAnfrage,
    ) -> Result<Liste<Stuetzpunkt>, FrageFehler> {
        let geladen = self.geladen(&anfrage.modell)?;
        let unbekannt = || FrageFehler::UnbekannteKennung(Kennung::Block(anfrage.block.clone()));
        let block = geladen
            .modell
            .block_id(anfrage.block.als_str())
            .and_then(|id| geladen.modell.block(id))
            .ok_or_else(unbekannt)?;
        let Inhalt::Kennlinie(k) = block.inhalt() else {
            return Err(unbekannt());
        };
        let n = k.stellen().len();
        let ab = anfrage.ab.min(n);
        let punkte = k
            .stellen()
            .iter()
            .zip(k.werte())
            .skip(ab)
            .take(protokoll::HOECHSTENS)
            .map(|(x, y)| Stuetzpunkt { x: *x, y: *y })
            .collect();
        Ok(Liste::begrenzt(punkte, n - ab))
    }

    /// Ungleichungs-Blöcke suchen, die als Nachweis gewählt werden können.
    ///
    /// # Errors
    /// Unbekanntes oder nicht geladenes Modell.
    pub fn suche_nachweise(&self, anfrage: &SuchAnfrage) -> Result<Liste<BlockInfo>, FrageFehler> {
        let geladen = self.geladen(&anfrage.modell)?;
        let nadel = suchform(anfrage.text.trim());
        Ok(Liste::aus(
            geladen
                .suchtext_nachweise
                .iter()
                .filter(|(_, text)| text.contains(&nadel))
                .filter_map(|(id, _)| block_info(geladen.modell, *id)),
        ))
    }

    /// Baum der Teile eines Modells, die obersten in der Reihenfolge der Datei.
    ///
    /// # Errors
    /// Unbekanntes oder nicht geladenes Modell.
    pub fn teile(&self, modell: &ModellName) -> Result<Vec<TeilInfo>, FrageFehler> {
        let m = self.geladen(modell)?.modell;
        Ok(m.oberste_teile().filter_map(|t| teil_info(m, t)).collect())
    }

    /// Auswahlen und Kataloge eines Modells mit ihren Zeilen, für die Eingabe der Wahl.
    ///
    /// # Errors
    /// Unbekanntes oder nicht geladenes Modell.
    pub fn auswahlen(&self, modell: &ModellName) -> Result<Vec<AuswahlInfo>, FrageFehler> {
        let m = self.geladen(modell)?.modell;
        Ok(m.auswahlen()
            .iter()
            .filter_map(|(id, _)| crate::text::auswahl_info(m, id))
            .collect())
    }

    /// Punkte eines Modells mit ihren Werten (Anfrage 3).
    ///
    /// # Errors
    /// Unbekanntes oder nicht geladenes Modell.
    pub fn punkte(&self, modell: &ModellName) -> Result<Liste<PunktInfo>, FrageFehler> {
        let geladen = self.geladen(modell)?;
        let m = geladen.modell;
        Ok(Liste::aus(m.punkte().iter().map(|p| {
            PunktInfo {
                name: PunktName::neu(p.name()),
                werte: Liste::aus(p.werte().iter().filter_map(|(g, wert)| {
                    groesse_info(m, *g).map(|groesse| PunktWert {
                        groesse,
                        wert: *wert,
                    })
                })),
                wahlen: p
                    .wahlen()
                    .iter()
                    .filter_map(|&(auswahl, zeile)| {
                        crate::text::wahl(m, wirknetz_kern::Zeilenwahl { auswahl, zeile })
                    })
                    .collect(),
            }
        })))
    }

    /// Angaben zu genannten Größen, etwa denen aus der Adresse.
    ///
    /// # Errors
    /// Unbekanntes Modell oder unbekannte Größe.
    pub fn beschreibe_groessen(
        &self,
        modell: &ModellName,
        namen: &[GroesseName],
    ) -> Result<Vec<GroesseInfo>, FrageFehler> {
        let geladen = self.geladen(modell)?;
        namen
            .iter()
            .map(|n| {
                geladen
                    .modell
                    .groesse_id(n.als_str())
                    .and_then(|id| groesse_info(geladen.modell, id))
                    .ok_or_else(|| FrageFehler::UnbekannteKennung(Kennung::Groesse(n.clone())))
            })
            .collect()
    }

    /// Angaben zu genannten Größen einer Frage mit ihren Zusatzgrößen (Text wie eine
    /// `groesse`-Zeile ohne Schlüsselwort): Größen des Modells, sonst Zusatzgrößen.
    ///
    /// # Errors
    /// Unbekanntes Modell, unlesbare Zusatzgröße oder unbekannte Größe.
    pub fn beschreibe_groessen_der_frage(
        &self,
        modell: &ModellName,
        namen: &[GroesseName],
        zusatzgroessen: &[String],
    ) -> Result<Vec<GroesseInfo>, FrageFehler> {
        let geladen = self.geladen(modell)?;
        let mut zusatz = wirknetz_kern::Zusatzgroessen::neu(geladen.modell);
        for text in zusatzgroessen {
            zusatz
                .lies(geladen.modell, text)
                .map_err(|f| FrageFehler::Zusatzblock {
                    eingabe: text.clone(),
                    text: f.to_string(),
                })?;
        }
        namen
            .iter()
            .map(|n| {
                geladen
                    .modell
                    .groesse_id(n.als_str())
                    .and_then(|id| groesse_info(geladen.modell, id))
                    .or_else(|| {
                        let id = zusatz.id(n.als_str())?;
                        Some(crate::text::zusatzgroesse_info(zusatz.groesse(id)?))
                    })
                    .ok_or_else(|| FrageFehler::UnbekannteKennung(Kennung::Groesse(n.clone())))
            })
            .collect()
    }

    /// Angaben zu genannten Blöcken.
    ///
    /// # Errors
    /// Unbekanntes Modell oder unbekannter Block.
    pub fn beschreibe_bloecke(
        &self,
        modell: &ModellName,
        namen: &[protokoll::BlockName],
    ) -> Result<Vec<BlockInfo>, FrageFehler> {
        let geladen = self.geladen(modell)?;
        namen
            .iter()
            .map(|n| {
                geladen
                    .modell
                    .block_id(n.als_str())
                    .and_then(|id| block_info(geladen.modell, id))
                    .ok_or_else(|| FrageFehler::UnbekannteKennung(Kennung::Block(n.clone())))
            })
            .collect()
    }
}

/// Ein Teil mit seinen Kindern.
fn teil_info(modell: &Modell, t: TeilId) -> Option<TeilInfo> {
    let teil = modell.teil(t)?;
    Some(TeilInfo {
        pfad: teil_pfad(modell, t),
        name: TeilName::neu(teil.name()),
        baustein: teil.baustein().to_owned(),
        groessen: teil.groessen().len(),
        bloecke: teil.bloecke().len(),
        gleichgesetzt: teil
            .gleichgesetzt()
            .filter_map(|(innen, aussen)| {
                Some(Gleichsetzung {
                    innen: innen.to_owned(),
                    aussen: GroesseName::neu(modell.name(aussen)?),
                })
            })
            .collect(),
        kinder: teil
            .kinder()
            .iter()
            .filter_map(|k| teil_info(modell, *k))
            .collect(),
    })
}

/// Form eines Texts für die Suche: klein geschrieben, Doppelgänger gefaltet (µ wie μ).
fn suchform(text: &str) -> String {
    wirknetz_kern::gefaltet(&text.to_lowercase()).into_owned()
}

/// Ladefehler auf der Leitung; die Stärke mit Vorzeichen als eigene Variante.
fn lade_fehler(fehler: &wirknetz_kern::LeseFehler) -> LadeFehler {
    match &fehler.ursache {
        wirknetz_kern::LeseUrsache::Modell(wirknetz_kern::ModellFehler::StaerkeMitVorzeichen {
            block,
            groesse,
        }) => LadeFehler::StaerkeMitVorzeichen {
            zeile: fehler.stelle.zeile,
            block: BlockName::neu(block.as_str()),
            groesse: GroesseName::neu(groesse.as_str()),
        },
        ursache => LadeFehler::Lesen {
            zeile: fehler.stelle.zeile,
            text: ursache.to_string(),
        },
    }
}

/// Satz zu einer Stärke mit einer Größe mit Vorzeichen.
pub(crate) fn staerke_mit_vorzeichen(block: &BlockName, groesse: &GroesseName) -> String {
    format!(
        "Der Stärke-Block {block} enthält {groesse}, eine Größe mit Vorzeichen; ein Potenzgesetz verbindet nur positive Größen"
    )
}
