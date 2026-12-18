//! Teilnetze und Stufen der Verläufe (K9-Nachzug).
//!
//! **Teilnetz.** Die Verläufe einer Laufgröße zerfallen in unabhängige Teilnetze: Zwei
//! Verläufe gehören zusammen, wenn ein Feldblock (Gleichung, Fallblock, Kennlinie oder
//! Nachweis für alle Stellen) beide nennt oder ein Formelteil (`max(a - b)`, `first(a > b)`,
//! `(a - b)(0)`) beide liest. Gewöhnliche Größen verbinden nicht: Sie sind Eingänge der
//! Verläufe, über die die Strukturanalyse wie bei Zahlen entscheidet. Ein Block, der zwei
//! Teilnetze nur über getrennte Formelteile liest (`max(a) = max(b)`), ist eine gewöhnliche
//! Gleichung zwischen zwei Zahlen und verbindet ebenfalls nicht.
//!
//! **Netzstufe.** Innerhalb eines Teilnetzes ordnet die Zuordnung jedem Feldblock den Verlauf
//! zu, dessen höchste Ableitung er bestimmt. Ein Block hängt von den Blöcken der Verläufe ab,
//! die er nennt; die starken Zusammenhangskomponenten dieses Graphen sind die Stufen (die
//! feine Zerlegung nach Dulmage-Mendelsohn, unabhängig von der gewählten Zuordnung). Wer
//! einen Verlauf braucht, braucht seine Netzstufe und alle Stufen davor, nicht die dahinter:
//! Im Netz aus Quelle, RC-Glied und RL-Glied an derselben Klemme hängt die Spannung am
//! Kondensator nicht von der Spule ab, nur der Strom aus der Quelle von beiden.
//!
//! Was eine Frage braucht, ist ein [`Feldbedarf`]: je Teilnetz eine vorne geschlossene
//! Menge von Stufen. Sie bestimmt die freien Werte und gewöhnlichen Größen, die die
//! Strukturanalyse sieht, und die Pläne des Lösers (einer je Teilnetz).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::{Blockart, Feldrolle, Laeufe, blockart, formeln, ordnungen, spruenge};
use crate::ausdruck::Ausdruck;
use crate::id::{BlockId, GroesseId, Kennung, LaufId, TypVec};
use crate::modell::{Block, Groesse, Inhalt};

/// Kennung eines Teilnetzes im [`Feldsystem`] eines Modells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Teilnetz(u32);

impl Teilnetz {
    /// Die laufende Nummer im Feldsystem.
    #[must_use]
    pub fn nummer(self) -> usize {
        // u32 passt auf allen Zielen in usize.
        usize::try_from(self.0).unwrap_or(usize::MAX)
    }

    fn aus_nummer(n: usize) -> Option<Self> {
        u32::try_from(n).ok().map(Self)
    }
}

/// Ein freier Wert eines Feldsystems: was die Bedingungen festlegen müssen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feldfreiheit {
    /// Ein Zustand: der Verlauf `feld` in der Ableitung `ableitung` (unter seiner Ordnung).
    Zustand {
        /// Das Teilnetz des Verlaufs.
        netz: Teilnetz,
        /// Der Verlauf.
        feld: GroesseId,
        /// Die Ableitung, `0..ordnung`.
        ableitung: u8,
    },
    /// Die Höhe eines Sprungs `jump(feld, a)` in einem Block.
    Sprung {
        /// Das Teilnetz des Verlaufs.
        netz: Teilnetz,
        /// Der springende Verlauf.
        feld: GroesseId,
        /// Der Block mit dem Sprung.
        block: BlockId,
    },
}

impl Feldfreiheit {
    /// Das Teilnetz.
    #[must_use]
    pub fn netz(self) -> Teilnetz {
        match self {
            Self::Zustand { netz, .. } | Self::Sprung { netz, .. } => netz,
        }
    }

    /// Der Verlauf.
    #[must_use]
    pub fn feld(self) -> GroesseId {
        match self {
            Self::Zustand { feld, .. } | Self::Sprung { feld, .. } => feld,
        }
    }
}

/// Was an den Feldblöcken eines Teilnetzes nicht stimmt; gemeldet, wenn eine Frage das
/// Teilnetz braucht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Systemfehler {
    /// Verläufe ohne eigene Gleichung: weniger Feldblöcke als Verläufe, oder Verläufe,
    /// die keine Gleichung bestimmen kann.
    FelderOhneGleichung {
        /// Die Verläufe, von denen `fehlen` ohne Gleichung bleiben: alle, die eine andere
        /// Zuordnung freilassen könnte (welcher frei bleibt, sagt das Modell nicht).
        felder: Vec<GroesseId>,
        /// Wie viele Gleichungen fehlen.
        fehlen: usize,
    },
    /// Mehr Feldblöcke als Verläufe.
    ZuVieleGleichungen {
        /// Feldblöcke ohne eigenen Verlauf.
        bloecke: Vec<BlockId>,
    },
    /// Die Feldblöcke legen die höchsten Ableitungen nicht fest (Index über 1): Ein
    /// Verlauf ist nur über eine Bindung bestimmt, die man ableiten müsste.
    IndexHoeher {
        /// Die Verläufe, deren höchste Ableitung kein Block festlegt.
        felder: Vec<GroesseId>,
        /// Die Blöcke, die stattdessen einen Verlauf ohne Ableitung festlegen.
        bloecke: Vec<BlockId>,
        /// Die Verläufe, die diese Blöcke ohne Ableitung festlegen.
        festgelegt: Vec<GroesseId>,
    },
    /// `jump` an einem Verlauf ohne Ableitung: Er hat keinen Zustand, der springen kann.
    SprungOhneZustand {
        /// Der Verlauf.
        feld: GroesseId,
        /// Der Block mit dem Sprung.
        block: BlockId,
    },
}

/// Eine Netzstufe eines Teilnetzes: Verläufe, die nur gemeinsam bestimmt sind.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Netzstufe {
    felder: Vec<GroesseId>,
    feldbloecke: Vec<BlockId>,
    freiheiten: Vec<GroesseId>,
    skalare: Vec<GroesseId>,
    /// Diese Netzstufe und alle davor, aufsteigend.
    vorlauf: Vec<usize>,
}

impl Netzstufe {
    /// Die Verläufe der Netzstufe.
    #[must_use]
    pub fn felder(&self) -> &[GroesseId] {
        &self.felder
    }

    /// Die Feldblöcke der Netzstufe.
    #[must_use]
    pub fn feldbloecke(&self) -> &[BlockId] {
        &self.feldbloecke
    }

    /// Die Netzstufe selbst und alle, von denen sie abhängt, aufsteigend.
    #[must_use]
    pub fn vorlauf(&self) -> &[usize] {
        &self.vorlauf
    }
}

/// Die Feldblöcke und Bedingungen eines Teilnetzes.
#[derive(Debug, Clone, PartialEq)]
pub struct Netzsystem {
    lauf: LaufId,
    /// Verläufe mit ihrer Ordnung (höchste Ableitung in den Feldblöcken).
    felder: Vec<(GroesseId, u8)>,
    /// Feldblöcke (Gleichungen, Fallblöcke, Kennlinien) für alle Stellen.
    feldbloecke: Vec<BlockId>,
    /// Ungleichungen für alle Stellen: Nachweise.
    nachweise: Vec<BlockId>,
    /// Gewöhnliche Blöcke, die Verläufe dieses Teilnetzes lesen.
    bezuege: Vec<BlockId>,
    /// Gewöhnliche Größen in den Feldblöcken und den Grenzen.
    skalare: Vec<GroesseId>,
    /// Die freien Werte als Kennungen hinter den Größen des Modells.
    freiheiten: Vec<GroesseId>,
    /// Was nicht stimmt, wenn etwas nicht stimmt.
    fehler: Option<Systemfehler>,
    /// Die Stufen, jede nach allen, von denen sie abhängt.
    stufen: Vec<Netzstufe>,
}

impl Netzsystem {
    /// Die Laufgröße.
    #[must_use]
    pub fn lauf(&self) -> LaufId {
        self.lauf
    }

    /// Verläufe mit ihrer Ordnung.
    #[must_use]
    pub fn felder(&self) -> &[(GroesseId, u8)] {
        &self.felder
    }

    /// Feldblöcke.
    #[must_use]
    pub fn feldbloecke(&self) -> &[BlockId] {
        &self.feldbloecke
    }

    /// Nachweise für alle Stellen.
    #[must_use]
    pub fn nachweise(&self) -> &[BlockId] {
        &self.nachweise
    }

    /// Gewöhnliche Blöcke, die Verläufe des Teilnetzes lesen.
    #[must_use]
    pub fn bezuege(&self) -> &[BlockId] {
        &self.bezuege
    }

    /// Gewöhnliche Größen, von denen die Verläufe abhängen.
    #[must_use]
    pub fn skalare(&self) -> &[GroesseId] {
        &self.skalare
    }

    /// Kennungen der freien Werte.
    #[must_use]
    pub fn freiheiten(&self) -> &[GroesseId] {
        &self.freiheiten
    }

    /// Anzahl der nötigen Bedingungen.
    #[must_use]
    pub fn braucht(&self) -> usize {
        self.freiheiten.len()
    }

    /// Was an den Feldblöcken nicht stimmt.
    #[must_use]
    pub fn fehler(&self) -> Option<&Systemfehler> {
        self.fehler.as_ref()
    }

    /// Die Stufen.
    #[must_use]
    pub fn stufen(&self) -> &[Netzstufe] {
        &self.stufen
    }

    /// Alle Stufen: der ganze Bedarf an diesem Teilnetz.
    fn alle_stufen(&self) -> BTreeSet<usize> {
        (0..self.stufen.len()).collect()
    }
}

/// Was eine Frage oder ein Block an Verläufen braucht: je Teilnetz die Stufen, vorne
/// geschlossen (mit jeder Netzstufe alle, von denen sie abhängt).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Feldbedarf {
    netze: BTreeMap<Teilnetz, BTreeSet<usize>>,
    /// Die Stufen, die unmittelbar gebraucht werden (ohne ihre Vorläufer): Von ihnen aus
    /// beschneidet eine feste Zeilenwahl den Bedarf ([`Feldsystem::beschnitten`]).
    direkt: BTreeMap<Teilnetz, BTreeSet<usize>>,
}

impl Feldbedarf {
    /// `true`, wenn nichts gebraucht wird.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.netze.is_empty()
    }

    /// Die gebrauchten Teilnetze mit ihren Stufen, aufsteigend.
    pub fn netze(&self) -> impl Iterator<Item = (Teilnetz, &BTreeSet<usize>)> {
        self.netze.iter().map(|(n, s)| (*n, s))
    }

    /// `true`, wenn das Teilnetz gebraucht wird.
    #[must_use]
    pub fn enthaelt(&self, netz: Teilnetz) -> bool {
        self.netze.contains_key(&netz)
    }

    /// Nimmt alles aus `anderer` dazu.
    pub fn vereine(&mut self, anderer: &Self) {
        for (n, stufen) in &anderer.netze {
            self.netze.entry(*n).or_default().extend(stufen);
        }
        for (n, stufen) in &anderer.direkt {
            self.direkt.entry(*n).or_default().extend(stufen);
        }
    }

    fn stufen_dazu(&mut self, netz: Teilnetz, direkt: usize, stufen: &[usize]) {
        self.netze.entry(netz).or_default().extend(stufen);
        self.direkt.entry(netz).or_default().insert(direkt);
    }
}

/// Verläufe und Feldblöcke einiger Stufen eines Teilnetzes ([`Feldsystem::ausschnitt`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Netzausschnitt {
    felder: Vec<(GroesseId, u8)>,
    feldbloecke: Vec<BlockId>,
}

impl Netzausschnitt {
    /// Verläufe mit ihrer Ordnung, in der Reihenfolge des Teilnetzes.
    #[must_use]
    pub fn felder(&self) -> &[(GroesseId, u8)] {
        &self.felder
    }

    /// Feldblöcke, in der Reihenfolge des Teilnetzes.
    #[must_use]
    pub fn feldbloecke(&self) -> &[BlockId] {
        &self.feldbloecke
    }
}

/// Die Teilnetze aller Laufgrößen eines Modells, mit den freien Werten als Kennungen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Feldsystem {
    netze: Vec<Netzsystem>,
    /// Die erste Kennung hinter den Größen des Modells.
    erste: usize,
    freiheiten: Vec<Feldfreiheit>,
    blockarten: HashMap<BlockId, Blockart>,
    /// Teilnetz und Netzstufe jedes Verlaufs.
    feld_ort: HashMap<GroesseId, (Teilnetz, usize)>,
    /// Je Laufgröße das Teilnetz ohne Verlauf, wenn ein Block nur die Laufgröße liest.
    leer: HashMap<LaufId, Teilnetz>,
    /// Was ein Block mit Bezug oder ein Feldblock an Verläufen braucht.
    block_bedarf: HashMap<BlockId, Feldbedarf>,
}

impl Feldsystem {
    /// Ein Teilnetz.
    #[must_use]
    pub fn netz(&self, netz: Teilnetz) -> Option<&Netzsystem> {
        self.netze.get(netz.nummer())
    }

    /// Alle Teilnetze.
    pub fn netze(&self) -> impl Iterator<Item = (Teilnetz, &Netzsystem)> {
        self.netze
            .iter()
            .enumerate()
            .filter_map(|(n, s)| Some((Teilnetz::aus_nummer(n)?, s)))
    }

    /// Die Teilnetze einer Laufgröße.
    pub fn netze_von_lauf(&self, lauf: LaufId) -> impl Iterator<Item = (Teilnetz, &Netzsystem)> {
        self.netze().filter(move |(_, s)| s.lauf == lauf)
    }

    /// Das Teilnetz ohne Verlauf einer Laufgröße, wenn ein Block nur die Laufgröße liest
    /// oder ein Feldblock keinen Verlauf nennt.
    #[must_use]
    pub fn leeres_netz(&self, lauf: LaufId) -> Option<Teilnetz> {
        self.leer.get(&lauf).copied()
    }

    /// Das Teilnetz eines Verlaufs.
    #[must_use]
    pub fn netz_von(&self, feld: GroesseId) -> Option<Teilnetz> {
        self.feld_ort.get(&feld).map(|(n, _)| *n)
    }

    /// Das Teilnetz der Verläufe in einem Ausdruck: das des ersten Verlaufs, ohne Verlauf
    /// das Teilnetz der gelesenen Laufgröße ohne Verlauf.
    #[must_use]
    pub fn netz_in(&self, laeufe: &Laeufe, a: &Ausdruck) -> Option<Teilnetz> {
        let groessen = a.groessen();
        groessen.iter().find_map(|g| self.netz_von(*g)).or_else(|| {
            groessen.iter().find_map(|g| match laeufe.rolle(*g) {
                Some(Feldrolle::Laufgroesse(l)) => self.leer.get(&l).copied(),
                _ => None,
            })
        })
    }

    /// Was Verläufe brauchen: ihre Stufen und alle davor.
    #[must_use]
    pub fn bedarf_von_feldern(&self, felder: impl IntoIterator<Item = GroesseId>) -> Feldbedarf {
        let mut bedarf = Feldbedarf::default();
        for f in felder {
            self.feld_dazu(&mut bedarf, f);
        }
        bedarf
    }

    fn feld_dazu(&self, bedarf: &mut Feldbedarf, feld: GroesseId) {
        if let Some(&(netz, stufe)) = self.feld_ort.get(&feld)
            && let Some(s) = self.netz(netz).and_then(|n| n.stufen.get(stufe))
        {
            bedarf.stufen_dazu(netz, stufe, &s.vorlauf);
        }
    }

    /// Was ein Block an Verläufen braucht: ein Block mit Bezug die Stufen der Verläufe,
    /// die er liest; ein Feldblock die seiner Verläufe. Leer für gewöhnliche Blöcke.
    #[must_use]
    pub fn bedarf_von_block(&self, block: BlockId) -> Feldbedarf {
        self.block_bedarf.get(&block).cloned().unwrap_or_default()
    }

    /// Der ganze Bedarf an einem Teilnetz: alle Stufen.
    #[must_use]
    pub fn ganzes_netz(&self, netz: Teilnetz) -> Feldbedarf {
        let mut bedarf = Feldbedarf::default();
        if let Some(s) = self.netz(netz) {
            bedarf.netze.insert(netz, s.alle_stufen());
            bedarf.direkt.insert(netz, s.alle_stufen());
        }
        bedarf
    }

    /// Der Bedarf ohne die Stufen, die nur über Fälle gebraucht werden, die eine feste
    /// Zeilenwahl ausschließt: Von den unmittelbar gebrauchten Stufen aus zählen nur die
    /// Verläufe, die `ports` je Feldblock nennt (bei einem Fallblock die der möglichen
    /// Fälle). Ein Bedarf ohne unmittelbare Stufen bleibt, wie er ist.
    #[must_use]
    pub fn beschnitten(
        &self,
        bedarf: &Feldbedarf,
        ports: &dyn Fn(BlockId) -> Vec<GroesseId>,
    ) -> Feldbedarf {
        let mut aus = bedarf.clone();
        for (&netz, drin) in &bedarf.netze {
            let (Some(system), Some(direkt)) = (self.netz(netz), bedarf.direkt.get(&netz)) else {
                continue;
            };
            let mut gebraucht: BTreeSet<usize> = BTreeSet::new();
            let mut offen: Vec<usize> = direkt.iter().copied().collect();
            while let Some(stufe) = offen.pop() {
                if !drin.contains(&stufe) || !gebraucht.insert(stufe) {
                    continue;
                }
                let Some(s) = system.stufen.get(stufe) else {
                    continue;
                };
                for &b in &s.feldbloecke {
                    for g in ports(b) {
                        if let Some(&(n, t)) = self.feld_ort.get(&g)
                            && n == netz
                            && t != stufe
                        {
                            offen.push(t);
                        }
                    }
                }
            }
            if !gebraucht.is_empty() {
                aus.netze.insert(netz, gebraucht);
            }
        }
        aus
    }

    /// Die Blöcke, die Verläufe lesen, ohne Feldblock zu sein.
    pub fn bezug_bloecke(&self) -> impl Iterator<Item = BlockId> + '_ {
        self.blockarten
            .iter()
            .filter(|(_, a)| matches!(a, Blockart::Bezug(_)))
            .map(|(b, _)| *b)
    }

    /// Die freien Werte eines Bedarfs.
    #[must_use]
    pub fn freiheiten_von(&self, bedarf: &Feldbedarf) -> Vec<GroesseId> {
        self.aus_stufen(bedarf, |s| &s.freiheiten)
    }

    /// Die freien Werte der Stufen `stufen` eines Teilnetzes.
    #[must_use]
    pub fn freiheiten_in(&self, netz: Teilnetz, stufen: &BTreeSet<usize>) -> Vec<GroesseId> {
        let mut bedarf = Feldbedarf::default();
        bedarf.netze.insert(netz, stufen.clone());
        self.freiheiten_von(&bedarf)
    }

    /// Die gewöhnlichen Größen in den Feldblöcken und Grenzen eines Bedarfs.
    #[must_use]
    pub fn skalare_von(&self, bedarf: &Feldbedarf) -> Vec<GroesseId> {
        self.aus_stufen(bedarf, |s| &s.skalare)
    }

    fn aus_stufen(
        &self,
        bedarf: &Feldbedarf,
        teil: impl Fn(&Netzstufe) -> &[GroesseId],
    ) -> Vec<GroesseId> {
        let mut menge = BTreeSet::new();
        for (netz, stufen) in bedarf.netze() {
            let Some(s) = self.netz(netz) else {
                continue;
            };
            for stufe in stufen.iter().filter_map(|i| s.stufen.get(*i)) {
                menge.extend(teil(stufe));
            }
        }
        menge.into_iter().collect()
    }

    /// Verläufe (mit Ordnung) und Feldblöcke eines Teilnetzes in den Stufen `stufen`, in
    /// der Reihenfolge des Teilnetzes.
    #[must_use]
    pub fn ausschnitt(&self, netz: Teilnetz, stufen: &BTreeSet<usize>) -> Option<Netzausschnitt> {
        let s = self.netz(netz)?;
        let mut felder = BTreeSet::new();
        let mut bloecke = BTreeSet::new();
        for stufe in stufen.iter().filter_map(|i| s.stufen.get(*i)) {
            felder.extend(stufe.felder.iter().copied());
            bloecke.extend(stufe.feldbloecke.iter().copied());
        }
        Some(Netzausschnitt {
            felder: s
                .felder
                .iter()
                .copied()
                .filter(|(g, _)| felder.contains(g))
                .collect(),
            feldbloecke: s
                .feldbloecke
                .iter()
                .copied()
                .filter(|b| bloecke.contains(b))
                .collect(),
        })
    }

    /// Die freien Werte, nach Kennung.
    #[must_use]
    pub fn freiheit(&self, id: GroesseId) -> Option<Feldfreiheit> {
        self.freiheiten
            .get(id.nummer().checked_sub(self.erste)?)
            .copied()
    }

    /// Anzahl der freien Werte.
    #[must_use]
    pub fn anzahl_freiheiten(&self) -> usize {
        self.freiheiten.len()
    }

    /// Die erste Kennung hinter Größen und freien Werten.
    #[must_use]
    pub fn naechste_kennung(&self) -> usize {
        self.erste + self.freiheiten.len()
    }

    /// Wie ein Block zu den Verläufen steht.
    #[must_use]
    pub fn blockart(&self, block: BlockId) -> Blockart {
        self.blockarten
            .get(&block)
            .cloned()
            .unwrap_or(Blockart::Gewoehnlich)
    }

    /// `true`, wenn das Modell keine Laufgröße hat.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.netze.is_empty() && self.blockarten.is_empty()
    }

    /// Baut die Teilnetze eines fertigen Modells.
    pub(crate) fn neu(
        laeufe: &Laeufe,
        groessen: &TypVec<GroesseId, Groesse>,
        bloecke: &TypVec<BlockId, Block>,
    ) -> Self {
        let mut aus = Self {
            erste: groessen.len(),
            ..Self::default()
        };
        if laeufe.is_empty() {
            return aus;
        }
        let mut bau = Netzbau::neu(laeufe, groessen, bloecke, &mut aus.blockarten);
        bau.verbinde();
        let netze = bau.teilnetze();
        aus.netze = netze.systeme;
        aus.leer = netze.leer;
        aus.feld_ort = netze.feld_ort;
        aus.freiheiten_vergeben(laeufe, bloecke, &bau);
        aus.block_bedarf_bauen(&bau);
        aus
    }

    /// Freie Werte: je Zustand einer, dazu einer je Sprung; je Teilnetz der Reihe nach.
    fn freiheiten_vergeben(
        &mut self,
        laeufe: &Laeufe,
        bloecke: &TypVec<BlockId, Block>,
        bau: &Netzbau<'_>,
    ) {
        let erste = self.erste;
        let feld_ort = &self.feld_ort;
        for (nummer, system) in self.netze.iter_mut().enumerate() {
            let Some(netz) = Teilnetz::aus_nummer(nummer) else {
                continue;
            };
            let mut neu: Vec<(usize, Feldfreiheit)> = Vec::new();
            for &(feld, n) in &system.felder {
                let stufe = feld_ort.get(&feld).map_or(0, |(_, s)| *s);
                for ableitung in 0..n {
                    neu.push((
                        stufe,
                        Feldfreiheit::Zustand {
                            netz,
                            feld,
                            ableitung,
                        },
                    ));
                }
            }
            for &block in &bau.bezug_reihe {
                let mut gefunden = Vec::new();
                if let Some(b) = bloecke.get(block) {
                    for f in formeln(b.inhalt()) {
                        spruenge(f, &mut gefunden);
                    }
                }
                for feld in gefunden {
                    let Some(&(n, stufe)) = feld_ort.get(&feld) else {
                        continue;
                    };
                    if n != netz || !matches!(laeufe.rolle(feld), Some(Feldrolle::Feld(_))) {
                        continue;
                    }
                    let zustand = system.felder.iter().any(|&(g, o)| g == feld && o > 0);
                    if !zustand && system.fehler.is_none() {
                        system.fehler = Some(Systemfehler::SprungOhneZustand { feld, block });
                    }
                    neu.push((stufe, Feldfreiheit::Sprung { netz, feld, block }));
                }
            }
            for (stufe, freiheit) in neu {
                if let Some(id) = GroesseId::aus_nummer(erste + self.freiheiten.len()) {
                    system.freiheiten.push(id);
                    if let Some(s) = system.stufen.get_mut(stufe) {
                        s.freiheiten.push(id);
                    }
                    self.freiheiten.push(freiheit);
                }
            }
        }
    }

    /// Was jeder Block mit Bezug und jeder Feldblock braucht; dazu die Bezüge je Teilnetz.
    fn block_bedarf_bauen(&mut self, bau: &Netzbau<'_>) {
        let mut bedarf_je_block: HashMap<BlockId, Feldbedarf> = HashMap::new();
        for (&block, gruppen) in &bau.gruppen {
            let mut bedarf = Feldbedarf::default();
            for gruppe in gruppen {
                match gruppe {
                    Gruppe::Felder(felder) => {
                        for f in felder {
                            self.feld_dazu(&mut bedarf, *f);
                        }
                    }
                    Gruppe::NurLauf(l) => {
                        if let Some(&netz) = self.leer.get(l) {
                            bedarf.stufen_dazu(netz, 0, &[0]);
                        }
                    }
                }
            }
            bedarf_je_block.insert(block, bedarf);
        }
        for &block in &bau.bezug_reihe {
            if let Some(bedarf) = bedarf_je_block.get(&block) {
                for (netz, _) in bedarf.netze() {
                    if let Some(s) = self.netze.get_mut(netz.nummer()) {
                        s.bezuege.push(block);
                    }
                }
            }
        }
        self.block_bedarf = bedarf_je_block;
    }
}

/// Was ein Block an Verläufen zusammen liest.
#[derive(Debug, Clone)]
enum Gruppe {
    /// Verläufe, die nur zusammen gerechnet werden können (ein Feldblock, ein Formelteil).
    Felder(Vec<GroesseId>),
    /// Ein Formelteil liest nur die Laufgröße selbst (`max(x)`).
    NurLauf(LaufId),
}

/// Zwischenstand beim Bauen der Teilnetze.
struct Netzbau<'m> {
    laeufe: &'m Laeufe,
    bloecke: &'m TypVec<BlockId, Block>,
    /// Höchste Ordnung je Verlauf in den Feldblöcken.
    ordnung: HashMap<GroesseId, u8>,
    /// Je Feldblock (Gleichung): Verläufe und Ordnungen darin.
    vorkommen: HashMap<BlockId, HashMap<GroesseId, u8>>,
    /// Feldblöcke (Gleichungen) in Reihenfolge, mit Laufgröße.
    feld_reihe: Vec<(BlockId, LaufId)>,
    /// Nachweise für alle Stellen in Reihenfolge, mit Laufgröße.
    nachweis_reihe: Vec<(BlockId, LaufId)>,
    /// Blöcke mit Bezug in Reihenfolge.
    bezug_reihe: Vec<BlockId>,
    /// Was jeder Feldblock, Nachweis und Block mit Bezug zusammen liest.
    gruppen: HashMap<BlockId, Vec<Gruppe>>,
    /// Union-Find über die Verläufe.
    eltern: HashMap<GroesseId, GroesseId>,
}

/// Die fertigen Teilnetze.
struct Netze {
    systeme: Vec<Netzsystem>,
    leer: HashMap<LaufId, Teilnetz>,
    feld_ort: HashMap<GroesseId, (Teilnetz, usize)>,
}

impl<'m> Netzbau<'m> {
    fn neu(
        laeufe: &'m Laeufe,
        groessen: &'m TypVec<GroesseId, Groesse>,
        bloecke: &'m TypVec<BlockId, Block>,
        blockarten: &mut HashMap<BlockId, Blockart>,
    ) -> Self {
        let mut bau = Self {
            laeufe,
            bloecke,
            ordnung: HashMap::new(),
            vorkommen: HashMap::new(),
            feld_reihe: Vec::new(),
            nachweis_reihe: Vec::new(),
            bezug_reihe: Vec::new(),
            gruppen: HashMap::new(),
            eltern: HashMap::new(),
        };
        let rolle = |g: GroesseId| laeufe.rolle(g);
        let name = |g: GroesseId| {
            groessen
                .get(g)
                .map_or_else(|| format!("{g:?}"), |gr| gr.name().to_owned())
        };
        for (id, block) in bloecke.iter() {
            // Fehler der Typen meldet der Bauer beim Anlegen; hier kommen nur gültige an.
            let Ok(art) = blockart(block.inhalt(), &rolle, &name) else {
                continue;
            };
            match &art {
                Blockart::Gewoehnlich => continue,
                Blockart::Feldblock(l) => {
                    let felder = bau.felder_in(&block.ports());
                    bau.gruppen.insert(id, vec![Gruppe::Felder(felder)]);
                    if matches!(block.inhalt(), Inhalt::Ungleichung { .. }) {
                        bau.nachweis_reihe.push((id, *l));
                    } else {
                        let mut hier = HashMap::new();
                        for f in formeln(block.inhalt()) {
                            ordnungen(f, &mut hier);
                        }
                        if let Inhalt::Kennlinie(k) = block.inhalt() {
                            hier.insert(k.x(), 0);
                            hier.insert(k.y(), 0);
                        }
                        hier.retain(|g, _| matches!(rolle(*g), Some(Feldrolle::Feld(_))));
                        for (g, n) in &hier {
                            let e = bau.ordnung.entry(*g).or_insert(0);
                            *e = (*e).max(*n);
                        }
                        bau.vorkommen.insert(id, hier);
                        bau.feld_reihe.push((id, *l));
                    }
                }
                Blockart::Bezug(_) => {
                    let mut gruppen = Vec::new();
                    for f in formeln(block.inhalt()) {
                        bau.formelteile(f, &mut gruppen);
                    }
                    bau.gruppen.insert(id, gruppen);
                    bau.bezug_reihe.push(id);
                }
            }
            blockarten.insert(id, art);
        }
        bau
    }

    /// Die Verläufe unter `groessen`, aufsteigend.
    fn felder_in(&self, groessen: &[GroesseId]) -> Vec<GroesseId> {
        groessen
            .iter()
            .copied()
            .filter(|g| matches!(self.laeufe.rolle(*g), Some(Feldrolle::Feld(_))))
            .collect()
    }

    /// Die Formelteile über Verläufe in einem Ausdruck eines Blocks mit Bezug: je Teil die
    /// Verläufe, die er zusammen liest.
    fn formelteile(&self, a: &Ausdruck, aus: &mut Vec<Gruppe>) {
        match a {
            Ausdruck::Zahl(_)
            | Ausdruck::Pi
            | Ausdruck::ZahlMitEinheit { .. }
            | Ausdruck::Groesse(_) => {}
            Ausdruck::Neg(x) | Ausdruck::Fkt(_, x) | Ausdruck::Umgerechnet { innen: x, .. } => {
                self.formelteile(x, aus);
            }
            Ausdruck::Add(x, y)
            | Ausdruck::Sub(x, y)
            | Ausdruck::Mul(x, y)
            | Ausdruck::Div(x, y)
            | Ausdruck::Pot(x, y)
            | Ausdruck::Extrem(_, x, y) => {
                self.formelteile(x, aus);
                self.formelteile(y, aus);
            }
            Ausdruck::Zweig {
                links,
                rechts,
                dann,
                sonst,
            } => {
                for t in [links, rechts, dann, sonst] {
                    self.formelteile(t, aus);
                }
            }
            Ausdruck::Feld(_) => {
                let groessen = a.groessen();
                let felder = self.felder_in(&groessen);
                if felder.is_empty() {
                    if let Some(l) = groessen.iter().find_map(|g| match self.laeufe.rolle(*g) {
                        Some(Feldrolle::Laufgroesse(l)) => Some(l),
                        _ => None,
                    }) {
                        aus.push(Gruppe::NurLauf(l));
                    }
                } else {
                    aus.push(Gruppe::Felder(felder));
                }
            }
        }
    }

    fn wurzel(&mut self, g: GroesseId) -> GroesseId {
        let mut w = g;
        // Höchstens so viele Schritte wie Verläufe.
        for _ in 0..=self.eltern.len() {
            match self.eltern.get(&w) {
                Some(&e) if e != w => w = e,
                _ => break,
            }
        }
        // Pfad verkürzen.
        let mut x = g;
        for _ in 0..=self.eltern.len() {
            match self.eltern.get(&x).copied() {
                Some(e) if e != x => {
                    self.eltern.insert(x, w);
                    x = e;
                }
                _ => break,
            }
        }
        w
    }

    fn vereine(&mut self, a: GroesseId, b: GroesseId) {
        let (wa, wb) = (self.wurzel(a), self.wurzel(b));
        if wa != wb {
            // Die kleinere Kennung bleibt Wurzel: gleiche Reihenfolge bei jedem Bau.
            let (oben, unten) = if wa < wb { (wa, wb) } else { (wb, wa) };
            self.eltern.insert(unten, oben);
        }
    }

    /// Verbindet die Verläufe, die ein Feldblock oder ein Formelteil zusammen nennt.
    fn verbinde(&mut self) {
        for (l, _) in self.laeufe.alle().iter() {
            for f in self.laeufe.felder(l) {
                self.eltern.entry(f).or_insert(f);
            }
        }
        let paare: Vec<(GroesseId, GroesseId)> = self
            .gruppen
            .values()
            .flatten()
            .filter_map(|g| match g {
                Gruppe::Felder(f) => Some(f),
                Gruppe::NurLauf(_) => None,
            })
            .flat_map(|f| {
                let erster = f.first().copied();
                f.iter().skip(1).filter_map(move |g| Some((erster?, *g)))
            })
            .collect();
        for (a, b) in paare {
            self.vereine(a, b);
        }
    }

    /// Teilt die Verläufe in Teilnetze und jedes Teilnetz in Stufen.
    fn teilnetze(&mut self) -> Netze {
        let mut aus = Netze {
            systeme: Vec::new(),
            leer: HashMap::new(),
            feld_ort: HashMap::new(),
        };
        // Teilnetze je Laufgröße in der Reihenfolge ihrer kleinsten Verläufe.
        let mut nummer_je_wurzel: HashMap<GroesseId, usize> = HashMap::new();
        let mut felder_je_netz: Vec<Vec<GroesseId>> = Vec::new();
        let mut lauf_je_netz: Vec<LaufId> = Vec::new();
        let laeufe: Vec<LaufId> = self.laeufe.alle().iter().map(|(l, _)| l).collect();
        for &l in &laeufe {
            for f in self.laeufe.felder(l) {
                let w = self.wurzel(f);
                let nr = *nummer_je_wurzel.entry(w).or_insert_with(|| {
                    felder_je_netz.push(Vec::new());
                    lauf_je_netz.push(l);
                    felder_je_netz.len() - 1
                });
                if let Some(liste) = felder_je_netz.get_mut(nr) {
                    liste.push(f);
                }
            }
        }
        // Feldblöcke und Nachweise ohne Verlauf, Formelteile nur über der Laufgröße: ein
        // Teilnetz ohne Verlauf je Laufgröße.
        let mut braucht_leer: BTreeSet<LaufId> = BTreeSet::new();
        for (b, l) in self.feld_reihe.iter().chain(&self.nachweis_reihe) {
            let ohne = self.vorkommen.get(b).is_none_or(HashMap::is_empty)
                && self.gruppen.get(b).is_none_or(|gs| {
                    gs.iter()
                        .all(|g| matches!(g, Gruppe::Felder(f) if f.is_empty()))
                });
            if ohne {
                braucht_leer.insert(*l);
            }
        }
        for gruppe in self.gruppen.values().flatten() {
            if let Gruppe::NurLauf(l) = gruppe {
                braucht_leer.insert(*l);
            }
        }
        let mut leer_nummer: HashMap<LaufId, usize> = HashMap::new();
        for l in braucht_leer {
            felder_je_netz.push(Vec::new());
            lauf_je_netz.push(l);
            leer_nummer.insert(l, felder_je_netz.len() - 1);
        }
        let netz_von_block = |bau: &mut Self, b: BlockId, l: LaufId| -> Option<usize> {
            let erster = bau.gruppen.get(&b).and_then(|gs| {
                gs.iter().find_map(|g| match g {
                    Gruppe::Felder(f) => f.first().copied(),
                    Gruppe::NurLauf(_) => None,
                })
            });
            match erster {
                Some(f) => {
                    let w = bau.wurzel(f);
                    nummer_je_wurzel.get(&w).copied()
                }
                None => leer_nummer.get(&l).copied(),
            }
        };
        let mut feldbloecke_je_netz: Vec<Vec<BlockId>> = vec![Vec::new(); felder_je_netz.len()];
        let mut nachweise_je_netz: Vec<Vec<BlockId>> = vec![Vec::new(); felder_je_netz.len()];
        let feld_reihe = self.feld_reihe.clone();
        for (b, l) in feld_reihe {
            if let Some(liste) =
                netz_von_block(self, b, l).and_then(|nr| feldbloecke_je_netz.get_mut(nr))
            {
                liste.push(b);
            }
        }
        let nachweis_reihe = self.nachweis_reihe.clone();
        for (b, l) in nachweis_reihe {
            if let Some(liste) =
                netz_von_block(self, b, l).and_then(|nr| nachweise_je_netz.get_mut(nr))
            {
                liste.push(b);
            }
        }
        for (nr, ((felder, lauf), (feldbloecke, nachweise))) in felder_je_netz
            .into_iter()
            .zip(lauf_je_netz)
            .zip(feldbloecke_je_netz.into_iter().zip(nachweise_je_netz))
            .enumerate()
        {
            let Some(netz) = Teilnetz::aus_nummer(nr) else {
                continue;
            };
            let system = self.netzsystem(lauf, &felder, feldbloecke, nachweise);
            for (i, stufe) in system.stufen.iter().enumerate() {
                for f in &stufe.felder {
                    aus.feld_ort.insert(*f, (netz, i));
                }
            }
            if felder.is_empty() {
                aus.leer.insert(lauf, netz);
            }
            aus.systeme.push(system);
        }
        aus
    }

    /// Ein Teilnetz mit Ordnungen, Prüfung und Stufen.
    fn netzsystem(
        &self,
        lauf: LaufId,
        felder: &[GroesseId],
        feldbloecke: Vec<BlockId>,
        nachweise: Vec<BlockId>,
    ) -> Netzsystem {
        let felder: Vec<(GroesseId, u8)> = felder
            .iter()
            .map(|g| (*g, self.ordnung.get(g).copied().unwrap_or(0)))
            .collect();
        let grenzen = self
            .laeufe
            .lauf(lauf)
            .map(super::Lauf::grenzgroessen)
            .unwrap_or_default();
        let skalare_von = |bloecke: &[BlockId]| -> Vec<GroesseId> {
            let mut menge: BTreeSet<GroesseId> = grenzen.iter().copied().collect();
            for b in bloecke {
                if let Some(block) = self.bloecke.get(*b) {
                    menge.extend(
                        block
                            .ports()
                            .into_iter()
                            .filter(|g| self.laeufe.rolle(*g).is_none()),
                    );
                }
            }
            menge.into_iter().collect()
        };
        let pruefung = pruefe_index(&felder, &feldbloecke, &self.vorkommen);
        let stufen = match &pruefung {
            Ok(zuordnung) => self.stufen(&felder, &feldbloecke, zuordnung),
            Err(_) => vec![Netzstufe {
                felder: felder.iter().map(|(g, _)| *g).collect(),
                feldbloecke: feldbloecke.clone(),
                freiheiten: Vec::new(),
                skalare: Vec::new(),
                vorlauf: vec![0],
            }],
        };
        let mut stufen = stufen;
        if stufen.is_empty() {
            // Ein Teilnetz ohne Verlauf hat eine leere Netzstufe: die Grenzen der Laufgröße.
            stufen.push(Netzstufe {
                vorlauf: vec![0],
                ..Netzstufe::default()
            });
        }
        let stufen = stufen
            .into_iter()
            .map(|mut s| {
                s.skalare = skalare_von(&s.feldbloecke);
                s
            })
            .collect();
        Netzsystem {
            lauf,
            skalare: skalare_von(&feldbloecke),
            felder,
            feldbloecke,
            nachweise,
            bezuege: Vec::new(),
            freiheiten: Vec::new(),
            fehler: pruefung.err(),
            stufen,
        }
    }

    /// Die Stufen eines geprüften Teilnetzes: starke Zusammenhangskomponenten des Graphen
    /// „Block hängt vom Block jedes Verlaufs ab, den er nennt“, jede mit allen davor.
    fn stufen(
        &self,
        felder: &[(GroesseId, u8)],
        feldbloecke: &[BlockId],
        zuordnung: &[usize],
    ) -> Vec<Netzstufe> {
        // Block des Verlaufs: Umkehrung der Zuordnung Block → Verlauf.
        let mut block_von: HashMap<GroesseId, usize> = HashMap::new();
        for (b, f) in zuordnung.iter().enumerate() {
            if let Some((g, _)) = felder.get(*f) {
                block_von.insert(*g, b);
            }
        }
        let nachbarn: Vec<Vec<usize>> = feldbloecke
            .iter()
            .map(|b| {
                let mut n: Vec<usize> = self
                    .vorkommen
                    .get(b)
                    .map(|v| v.keys().filter_map(|g| block_von.get(g).copied()).collect())
                    .unwrap_or_default();
                n.sort_unstable();
                n.dedup();
                n
            })
            .collect();
        let komponenten = tarjan(&nachbarn);
        // Tarjan liefert jede Komponente nach allen, von denen sie abhängt.
        let mut stufe_von = vec![0; feldbloecke.len()];
        for (k, bloecke) in komponenten.iter().enumerate() {
            for &b in bloecke {
                if let Some(platz) = stufe_von.get_mut(b) {
                    *platz = k;
                }
            }
        }
        let mut stufen: Vec<Netzstufe> = Vec::with_capacity(komponenten.len());
        for (k, bloecke) in komponenten.iter().enumerate() {
            let mut vorlauf: BTreeSet<usize> = BTreeSet::from([k]);
            for &b in bloecke {
                for &n in nachbarn.get(b).map_or(&[][..], Vec::as_slice) {
                    let s = stufe_von.get(n).copied().unwrap_or(k);
                    if s != k {
                        // Frühere Stufen sind schon fertig.
                        if let Some(vor) = stufen.get(s) {
                            vorlauf.extend(vor.vorlauf.iter().copied());
                        }
                    }
                }
            }
            let mut eigene: Vec<usize> = bloecke.clone();
            eigene.sort_unstable();
            stufen.push(Netzstufe {
                felder: eigene
                    .iter()
                    .filter_map(|b| zuordnung.get(*b))
                    .filter_map(|f| felder.get(*f).map(|(g, _)| *g))
                    .collect(),
                feldbloecke: eigene
                    .iter()
                    .filter_map(|b| feldbloecke.get(*b).copied())
                    .collect(),
                freiheiten: Vec::new(),
                skalare: Vec::new(),
                vorlauf: vorlauf.into_iter().collect(),
            });
        }
        stufen
    }
}

/// Prüft, ob die Feldblöcke ihre Verläufe bestimmen (Index höchstens 1): Jeder Feldblock
/// muss einem eigenen Verlauf so zugeordnet sein, dass er dessen höchste Ableitung (oder,
/// ohne Ableitung, den Verlauf selbst) enthält.
///
/// Gibt die Zuordnung Block → Verlauf (Index in `felder`) oder den Fehler.
fn pruefe_index(
    system_felder: &[(GroesseId, u8)],
    feldbloecke: &[BlockId],
    vorkommen: &HashMap<BlockId, HashMap<GroesseId, u8>>,
) -> Result<Vec<usize>, Systemfehler> {
    let felder: Vec<GroesseId> = system_felder.iter().map(|(g, _)| *g).collect();
    let ordnung: HashMap<GroesseId, u8> = system_felder.iter().copied().collect();
    let kanten = |nur_hoechste: bool| -> Vec<Vec<usize>> {
        feldbloecke
            .iter()
            .map(|b| {
                felder
                    .iter()
                    .enumerate()
                    .filter(|(_, g)| {
                        vorkommen
                            .get(b)
                            .and_then(|v| v.get(g))
                            .is_some_and(|n| !nur_hoechste || Some(n) == ordnung.get(g))
                    })
                    .map(|(i, _)| i)
                    .collect()
            })
            .collect()
    };
    let hoechste = zuordnung(&kanten(true), felder.len());
    if hoechste.iter().all(Option::is_some) && feldbloecke.len() == felder.len() {
        return Ok(hoechste.into_iter().flatten().collect());
    }
    let alle = zuordnung(&kanten(false), felder.len());
    let ohne_block: Vec<GroesseId> = felder
        .iter()
        .enumerate()
        .filter(|(i, _)| !alle.contains(&Some(*i)))
        .map(|(_, g)| *g)
        .collect();
    if !ohne_block.is_empty() {
        // Jeder Verlauf, den ein Tausch entlang der Zuordnung freimachen kann, kommt in
        // Frage: von einem freien Verlauf über einen Block, der ihn nennt, zu dem Verlauf,
        // dem dieser Block zugeordnet ist.
        let kanten = kanten(false);
        let mut kandidat = vec![false; felder.len()];
        let mut offen: Vec<usize> = felder
            .iter()
            .enumerate()
            .filter(|(i, _)| !alle.contains(&Some(*i)))
            .map(|(i, _)| i)
            .collect();
        while let Some(f) = offen.pop() {
            if kandidat.get(f).copied().unwrap_or(true) {
                continue;
            }
            if let Some(k) = kandidat.get_mut(f) {
                *k = true;
            }
            for (b, nennt) in kanten.iter().enumerate() {
                if nennt.contains(&f)
                    && let Some(Some(g)) = alle.get(b)
                {
                    offen.push(*g);
                }
            }
        }
        return Err(Systemfehler::FelderOhneGleichung {
            felder: felder
                .iter()
                .zip(&kandidat)
                .filter(|(_, k)| **k)
                .map(|(g, _)| *g)
                .collect(),
            fehlen: ohne_block.len(),
        });
    }
    let ohne_feld: Vec<BlockId> = feldbloecke
        .iter()
        .zip(&alle)
        .filter(|(_, z)| z.is_none())
        .map(|(b, _)| *b)
        .collect();
    if !ohne_feld.is_empty() {
        return Err(Systemfehler::ZuVieleGleichungen { bloecke: ohne_feld });
    }
    let felder_hoeher: Vec<GroesseId> = felder
        .iter()
        .enumerate()
        .filter(|(i, _)| !hoechste.contains(&Some(*i)))
        .map(|(_, g)| *g)
        .collect();
    Err(index_fehler(
        felder_hoeher,
        &hoechste,
        &kanten(false),
        feldbloecke,
        &felder,
    ))
}

/// Der Indexfehler: die Blöcke, die keine höchste Ableitung festlegen, und die Verläufe,
/// die sie ohne Ableitung festlegen.
fn index_fehler(
    felder_hoeher: Vec<GroesseId>,
    hoechste: &[Option<usize>],
    kanten: &[Vec<usize>],
    feldbloecke: &[BlockId],
    felder: &[GroesseId],
) -> Systemfehler {
    let mut bloecke = Vec::new();
    let mut festgelegt: Vec<GroesseId> = Vec::new();
    for (b, block) in feldbloecke.iter().enumerate() {
        if hoechste.contains(&Some(b)) {
            continue;
        }
        bloecke.push(*block);
        for f in kanten.get(b).map_or(&[][..], Vec::as_slice) {
            if let Some(g) = felder.get(*f)
                && !festgelegt.contains(g)
            {
                festgelegt.push(*g);
            }
        }
    }
    Systemfehler::IndexHoeher {
        felder: felder_hoeher,
        bloecke,
        festgelegt,
    }
}

/// Größte Zuordnung Block → Verlauf über erweiternde Pfade (klein, je Laufgröße).
fn zuordnung(kanten: &[Vec<usize>], felder: usize) -> Vec<Option<usize>> {
    fn erweitere(
        b: usize,
        kanten: &[Vec<usize>],
        feld_zu: &mut [Option<usize>],
        besucht: &mut [bool],
    ) -> bool {
        for &f in kanten.get(b).map_or(&[][..], Vec::as_slice) {
            if besucht.get(f).copied().unwrap_or(true) {
                continue;
            }
            if let Some(platz) = besucht.get_mut(f) {
                *platz = true;
            }
            let frei = match feld_zu.get(f).copied().flatten() {
                None => true,
                Some(anderer) => erweitere(anderer, kanten, feld_zu, besucht),
            };
            if frei {
                if let Some(platz) = feld_zu.get_mut(f) {
                    *platz = Some(b);
                }
                return true;
            }
        }
        false
    }
    let mut feld_zu: Vec<Option<usize>> = vec![None; felder];
    for b in 0..kanten.len() {
        let mut besucht = vec![false; felder];
        erweitere(b, kanten, &mut feld_zu, &mut besucht);
    }
    let mut block_zu = vec![None; kanten.len()];
    for (f, b) in feld_zu.iter().enumerate() {
        if let Some(platz) = b.and_then(|b| block_zu.get_mut(b)) {
            *platz = Some(f);
        }
    }
    block_zu
}

/// Starke Zusammenhangskomponenten nach Tarjan, ohne Rekursion. Jede Komponente kommt nach
/// allen, die sie über Kanten erreicht.
fn tarjan(nachbarn: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let n = nachbarn.len();
    let mut nummer: Vec<Option<usize>> = vec![None; n];
    let mut tief = vec![0; n];
    let mut auf_stapel = vec![false; n];
    let mut stapel: Vec<usize> = Vec::new();
    let mut zaehler = 0;
    let mut aus = Vec::new();
    for start in 0..n {
        if nummer.get(start).copied().flatten().is_some() {
            continue;
        }
        let mut aufrufe: Vec<(usize, usize)> = vec![(start, 0)];
        betrete(
            start,
            &mut nummer,
            &mut tief,
            &mut auf_stapel,
            &mut stapel,
            &mut zaehler,
        );
        while let Some(&(v, pos)) = aufrufe.last() {
            let kanten = nachbarn.get(v).map_or(&[][..], Vec::as_slice);
            if let Some(&w) = kanten.get(pos) {
                if let Some(oben) = aufrufe.last_mut() {
                    oben.1 += 1;
                }
                match nummer.get(w).copied().flatten() {
                    None => {
                        betrete(
                            w,
                            &mut nummer,
                            &mut tief,
                            &mut auf_stapel,
                            &mut stapel,
                            &mut zaehler,
                        );
                        aufrufe.push((w, 0));
                    }
                    Some(nw) if auf_stapel.get(w).copied().unwrap_or(false) => {
                        if let Some(t) = tief.get_mut(v) {
                            *t = (*t).min(nw);
                        }
                    }
                    Some(_) => {}
                }
                continue;
            }
            aufrufe.pop();
            let tv = tief.get(v).copied().unwrap_or(0);
            if let Some(&(u, _)) = aufrufe.last()
                && let Some(t) = tief.get_mut(u)
            {
                *t = (*t).min(tv);
            }
            if Some(tv) == nummer.get(v).copied().flatten() {
                let mut komponente = Vec::new();
                while let Some(w) = stapel.pop() {
                    if let Some(a) = auf_stapel.get_mut(w) {
                        *a = false;
                    }
                    komponente.push(w);
                    if w == v {
                        break;
                    }
                }
                aus.push(komponente);
            }
        }
    }
    aus
}

fn betrete(
    v: usize,
    nummer: &mut [Option<usize>],
    tief: &mut [usize],
    auf_stapel: &mut [bool],
    stapel: &mut Vec<usize>,
    zaehler: &mut usize,
) {
    if let Some(x) = nummer.get_mut(v) {
        *x = Some(*zaehler);
    }
    if let Some(t) = tief.get_mut(v) {
        *t = *zaehler;
    }
    if let Some(a) = auf_stapel.get_mut(v) {
        *a = true;
    }
    stapel.push(v);
    *zaehler += 1;
}
