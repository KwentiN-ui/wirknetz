//! Die geladenen Modelle des Servers.

use protokoll::{
    BlockInfo, FrageFehler, GroesseInfo, GroesseName, Kennung, LadeFehler, Liste, ModellEintrag,
    ModellName, ModellZustand, PunktInfo, PunktName, PunktWert, SuchAnfrage,
};
use wirknetz_kern::{BlockId, Inhalt, Modell, Struktur, lies_modell};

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
        let suchtext_groessen = modell
            .groessen()
            .iter()
            .map(|(_, g)| {
                suchform(&format!(
                    "{}\n{}",
                    g.name(),
                    g.beschreibung().unwrap_or_default()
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
                | Inhalt::Kennlinie(_) => false,
            })
            .map(|(id, b)| {
                let info = block_info(modell, b);
                (id, suchform(&format!("{}\n{}", info.name, info.formel)))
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
                        Err(fehler) => Stand::Fehlerhaft(LadeFehler::Lesen {
                            zeile: fehler.zeile,
                            text: fehler.ursache.to_string(),
                        }),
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
                .map(|((_, g), _)| groesse_info(g))
                .filter(|info| anfrage.art.is_none_or(|art| art == info.art))
                .filter(|info| !anfrage.ohne.contains(&info.name)),
        ))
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
                .filter_map(|(id, _)| geladen.modell.block(*id))
                .map(|b| block_info(geladen.modell, b)),
        ))
    }

    /// Punkte eines Modells mit ihren Werten (Anfrage 3).
    ///
    /// # Errors
    /// Unbekanntes oder nicht geladenes Modell.
    pub fn punkte(&self, modell: &ModellName) -> Result<Liste<PunktInfo>, FrageFehler> {
        let geladen = self.geladen(modell)?;
        let m = geladen.modell;
        Ok(Liste::aus(m.punkte().iter().map(|p| PunktInfo {
            name: PunktName::neu(p.name()),
            werte: Liste::aus(p.werte().iter().filter_map(|(g, wert)| {
                m.groesse(*g).map(|groesse| PunktWert {
                    groesse: groesse_info(groesse),
                    wert: *wert,
                })
            })),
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
                    .and_then(|id| geladen.modell.groesse(id))
                    .map(groesse_info)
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
                    .and_then(|id| geladen.modell.block(id))
                    .map(|b| block_info(geladen.modell, b))
                    .ok_or_else(|| FrageFehler::UnbekannteKennung(Kennung::Block(n.clone())))
            })
            .collect()
    }
}

/// Form eines Texts für die Suche: klein geschrieben, Doppelgänger gefaltet (µ wie μ).
fn suchform(text: &str) -> String {
    wirknetz_kern::gefaltet(&text.to_lowercase()).into_owned()
}
