//! Strukturanalyse: Zuordnung, Ringe, Ausschnitt.
//!
//! [`Struktur`] hält den zweiteiligen Graphen Gleichungs-Blöcke zu Größen als dünn
//! besetzte Nachbarschaft (CSR) in beide Richtungen. Sie wird einmal je Modell gebaut.
//!
//! Eine [`Frage`] (bekannt, gesucht) wird mit [`Struktur::pruefe`] geprüft. Die Prüfung
//! arbeitet nur lokal um die gesuchten Größen:
//!
//! 1. **Zuordnung über erweiternde Pfade.** Jede noch nicht zugeordnete unbekannte Größe
//!    sucht einen erweiternden Pfad durch die schon zugeordneten Blöcke. Der Pfad endet an
//!    einem neuen Block; unter allen erreichbaren neuen Blöcken wird der genommen, der die
//!    wenigsten neuen Unbekannten mitbringt. Neue Unbekannte kommen in die Warteschlange.
//!    So wächst ein geschlossenes, quadratisches Teilsystem, bis jede seiner Unbekannten
//!    einen Block hat. Der Rest des Modells wird nicht angefasst.
//! 2. **Ringe.** Aus der Zuordnung folgt ein gerichteter Graph (Block braucht Block).
//!    Seine stark zusammenhängenden Teile (Tarjan, ohne Rekursion) sind die Ringe, die
//!    gemeinsam gelöst werden müssen; Tarjan liefert sie schon in Lösungsreihenfolge.
//! 3. **Ausschnitt.** Nur die Teile, von denen die gesuchten Größen abhängen.
//!
//! Die Kosten wachsen mit der Größe des Teilsystems, nicht mit der des Modells.
//! Grenze: Die Wahl des neuen Blocks ist gierig. Sie findet in Ketten und Bäumen von
//! Ringen das kleinste Teilsystem, ist aber nicht in jedem Graphen minimal. Das Ergebnis
//! ist auch dann ein gültiges, lösbar aufgebautes Teilsystem.

use std::collections::{HashMap, HashSet, VecDeque};
use std::error::Error;
use std::fmt;

use crate::id::{BlockId, GroesseId, Kennung};
use crate::modell::{Inhalt, Modell};

/// Dünn besetzte Nachbarschaft: zu jeder Kennung `V` eine Liste von `N`.
#[derive(Debug, Clone)]
struct Csr<V, N> {
    anfang: Vec<usize>,
    daten: Vec<N>,
    von: std::marker::PhantomData<fn(V)>,
}

impl<V: Kennung, N: Copy> Csr<V, N> {
    /// Baut die Nachbarschaft aus Paaren `(von, nach)`; `anzahl` ist die Zahl der Kennungen `V`.
    fn aus_paaren(anzahl: usize, paare: &[(V, N)]) -> Self {
        let mut zaehler = vec![0_usize; anzahl + 1];
        for (von, _) in paare {
            if let Some(z) = zaehler.get_mut(von.nummer() + 1) {
                *z += 1;
            }
        }
        let mut summe = 0;
        for z in &mut zaehler {
            summe += *z;
            *z = summe;
        }
        let mut frei = zaehler.clone();
        let mut daten: Vec<Option<N>> = vec![None; paare.len()];
        for (von, nach) in paare {
            if let Some(stelle) = frei.get_mut(von.nummer())
                && let Some(platz) = daten.get_mut(*stelle)
            {
                *platz = Some(*nach);
                *stelle += 1;
            }
        }
        Self {
            anfang: zaehler,
            daten: daten.into_iter().flatten().collect(),
            von: std::marker::PhantomData,
        }
    }

    /// Nachbarn von `von`; leer für eine fremde Kennung.
    fn nachbarn(&self, von: V) -> &[N] {
        let i = von.nummer();
        match (self.anfang.get(i), self.anfang.get(i + 1)) {
            (Some(&a), Some(&b)) => self.daten.get(a..b).unwrap_or(&[]),
            _ => &[],
        }
    }
}

/// Strukturgraph eines Modells: Gleichungs-Blöcke und ihre Größen.
///
/// Nur Blöcke mit Inhalt `Gleichung` gehen ein. Abhängigkeit, Waage, Stärke und
/// Ungleichung legen keinen Wert fest und bleiben in der Strukturanalyse unberücksichtigt.
#[derive(Debug, Clone)]
pub struct Struktur<'m> {
    modell: &'m Modell,
    groesse_zu_bloecken: Csr<GroesseId, BlockId>,
    block_zu_groessen: Csr<BlockId, GroesseId>,
}

impl<'m> Struktur<'m> {
    /// Baut den Strukturgraphen eines Modells. Aufwand linear in der Modellgröße.
    #[must_use]
    pub fn neu(modell: &'m Modell) -> Self {
        let mut paare_b: Vec<(BlockId, GroesseId)> = Vec::new();
        for (id, block) in modell.bloecke().iter() {
            match block.inhalt() {
                Inhalt::Gleichung { .. } => {
                    paare_b.extend(block.ports().into_iter().map(|g| (id, g)));
                }
                Inhalt::Abhaengigkeit { .. }
                | Inhalt::Richtung { .. }
                | Inhalt::Staerke { .. }
                | Inhalt::Ungleichung { .. } => {}
            }
        }
        let paare_g: Vec<(GroesseId, BlockId)> = paare_b.iter().map(|&(b, g)| (g, b)).collect();
        Self {
            modell,
            groesse_zu_bloecken: Csr::aus_paaren(modell.groessen().len(), &paare_g),
            block_zu_groessen: Csr::aus_paaren(modell.bloecke().len(), &paare_b),
        }
    }

    /// Das Modell dieser Struktur.
    #[must_use]
    pub fn modell(&self) -> &'m Modell {
        self.modell
    }

    /// Gleichungs-Blöcke, in denen die Größe vorkommt, aufsteigend.
    #[must_use]
    pub fn bloecke_von(&self, groesse: GroesseId) -> &[BlockId] {
        self.groesse_zu_bloecken.nachbarn(groesse)
    }

    /// Größen eines Gleichungs-Blocks, aufsteigend; leer für andere Blöcke.
    #[must_use]
    pub fn groessen_von(&self, block: BlockId) -> &[GroesseId] {
        self.block_zu_groessen.nachbarn(block)
    }

    /// Prüft eine Frage und bestimmt ihren Ausschnitt.
    ///
    /// # Errors
    /// [`StrukturFehler`], wenn die Frage fremde Kennungen enthält, nichts sucht,
    /// eine gesuchte Größe zugleich bekannt ist, Größen unbestimmt bleiben oder
    /// Blöcke im Ausschnitt überzählig sind.
    pub fn pruefe(&self, frage: &Frage) -> Result<GepruefteFrage<'m>, StrukturFehler> {
        let modell = self.modell;
        for &g in frage.bekannt.iter().chain(&frage.gesucht) {
            if !modell.kennt(g) {
                return Err(StrukturFehler::FremdeKennung { groesse: g });
            }
        }
        if frage.gesucht.is_empty() {
            return Err(StrukturFehler::NichtsGesucht);
        }
        let bekannt: HashSet<GroesseId> = frage.bekannt.iter().copied().collect();
        if let Some(&g) = frage.gesucht.iter().find(|g| bekannt.contains(g)) {
            return Err(StrukturFehler::GesuchtIstBekannt {
                name: modell.name_oder_kennung(g),
            });
        }

        let mut zuordnung = Zuordnung::neu(self, &bekannt);
        for &g in &frage.gesucht {
            zuordnung.neue_unbekannte(g);
        }
        let unbestimmt = zuordnung.ordne_zu()?;
        if !unbestimmt.is_empty() {
            return Err(StrukturFehler::Unbestimmt {
                groessen: zuordnung
                    .kuerze_unbestimmte(&frage.gesucht)?
                    .into_iter()
                    .map(|g| modell.name_oder_kennung(g))
                    .collect(),
            });
        }

        let ringe = zuordnung.ringe()?;
        let (teile, bekannt_im_ausschnitt) = zuordnung.ausschnitt(&ringe, &frage.gesucht)?;

        let frage = GepruefteFrage {
            modell,
            bekannt: frage.bekannt.clone(),
            gesucht: frage.gesucht.clone(),
            teile,
            bekannt_im_ausschnitt,
            besuchte_nachbarn: zuordnung.besuchte_nachbarn,
        };
        let ueberzaehlig = self.ueberzaehlige(&frage, &bekannt);
        if !ueberzaehlig.is_empty() {
            return Err(StrukturFehler::Ueberzaehlig {
                bloecke: ueberzaehlig
                    .into_iter()
                    .map(|b| modell.blockname_oder_kennung(b))
                    .collect(),
            });
        }
        Ok(frage)
    }

    /// Überzählige Blöcke außerhalb des Ausschnitts.
    ///
    /// Ausgehend von den im Ausschnitt bestimmten Größen wird weitergeschlossen: Ein Block
    /// mit genau einer noch freien Größe legt diese fest, ein Block ohne freie Größe legt
    /// bereits Festgelegtes erneut fest und ist überzählig. Gelesen wird nur, was aus dem
    /// Ausschnitt folgt; Blöcke mit zwei oder mehr freien Größen beenden die Suche.
    fn ueberzaehlige(
        &self,
        frage: &GepruefteFrage<'_>,
        bekannt: &HashSet<GroesseId>,
    ) -> Vec<BlockId> {
        let im_ausschnitt: HashSet<BlockId> = frage.teile.iter().flat_map(Teil::bloecke).collect();
        let mut bestimmt: HashSet<GroesseId> =
            frage.teile.iter().flat_map(Teil::groessen).collect();
        let mut erledigt: HashSet<BlockId> = HashSet::new();
        let mut schlange: VecDeque<BlockId> = bestimmt
            .iter()
            .flat_map(|&g| self.bloecke_von(g).iter().copied())
            .collect();
        let mut gefunden = Vec::new();
        while let Some(block) = schlange.pop_front() {
            if im_ausschnitt.contains(&block) || erledigt.contains(&block) {
                continue;
            }
            let mut frei = self
                .groessen_von(block)
                .iter()
                .filter(|g| !bekannt.contains(g) && !bestimmt.contains(g));
            match (frei.next(), frei.next()) {
                (None, _) => {
                    erledigt.insert(block);
                    gefunden.push(block);
                }
                (Some(&g), None) => {
                    erledigt.insert(block);
                    bestimmt.insert(g);
                    schlange.extend(self.bloecke_von(g).iter().copied());
                }
                (Some(_), Some(_)) => {}
            }
        }
        gefunden.sort_unstable();
        gefunden
    }
}

/// Eine ungeprüfte Frage: welche Größen bekannt und welche gesucht sind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frage {
    bekannt: Vec<GroesseId>,
    gesucht: Vec<GroesseId>,
}

impl Frage {
    /// Frage aus Kennungen. Doppelte werden entfernt.
    #[must_use]
    pub fn neu(bekannt: Vec<GroesseId>, gesucht: Vec<GroesseId>) -> Self {
        let ohne_doppelte = |mut v: Vec<GroesseId>| {
            let mut gesehen = HashSet::new();
            v.retain(|g| gesehen.insert(*g));
            v
        };
        Self {
            bekannt: ohne_doppelte(bekannt),
            gesucht: ohne_doppelte(gesucht),
        }
    }

    /// Frage aus Namen.
    ///
    /// # Errors
    /// [`StrukturFehler::UnbekannterName`], wenn ein Name nicht im Modell ist.
    pub fn aus_namen(
        modell: &Modell,
        bekannt: &[&str],
        gesucht: &[&str],
    ) -> Result<Self, StrukturFehler> {
        let ids = |namen: &[&str]| {
            namen
                .iter()
                .map(|n| {
                    modell
                        .groesse_id(n)
                        .ok_or_else(|| StrukturFehler::UnbekannterName {
                            name: (*n).to_owned(),
                        })
                })
                .collect::<Result<Vec<_>, _>>()
        };
        Ok(Self::neu(ids(bekannt)?, ids(gesucht)?))
    }

    /// Bekannte Größen.
    #[must_use]
    pub fn bekannt(&self) -> &[GroesseId] {
        &self.bekannt
    }

    /// Gesuchte Größen.
    #[must_use]
    pub fn gesucht(&self) -> &[GroesseId] {
        &self.gesucht
    }
}

/// Ein Teil des Ausschnitts: Blöcke, die gemeinsam gelöst werden, jeder einer Größe zugeordnet.
///
/// Ein Teil mit mehr als einem Block ist ein Ring.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Teil {
    paare: Vec<(BlockId, GroesseId)>,
}

impl Teil {
    /// Paare aus Block und zugeordneter Größe.
    #[must_use]
    pub fn paare(&self) -> &[(BlockId, GroesseId)] {
        &self.paare
    }

    /// Blöcke des Teils.
    pub fn bloecke(&self) -> impl Iterator<Item = BlockId> + '_ {
        self.paare.iter().map(|(b, _)| *b)
    }

    /// Größen, die der Teil bestimmt.
    pub fn groessen(&self) -> impl Iterator<Item = GroesseId> + '_ {
        self.paare.iter().map(|(_, g)| *g)
    }

    /// Anzahl der Blöcke (gleich der Anzahl der Größen).
    #[must_use]
    pub fn len(&self) -> usize {
        self.paare.len()
    }

    /// Immer `false`: ein Teil hat mindestens einen Block.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.paare.is_empty()
    }
}

/// Eine geprüfte Frage. Garantiert ein lösbar aufgebautes Teilsystem:
/// jede Unbekannte des Ausschnitts ist genau einem Block zugeordnet, jeder Block genau
/// einer Unbekannten, und die Teile stehen in Lösungsreihenfolge (jeder Teil braucht nur
/// bekannte Größen und Größen früherer Teile).
#[derive(Debug, Clone)]
pub struct GepruefteFrage<'m> {
    modell: &'m Modell,
    bekannt: Vec<GroesseId>,
    gesucht: Vec<GroesseId>,
    teile: Vec<Teil>,
    bekannt_im_ausschnitt: Vec<GroesseId>,
    besuchte_nachbarn: usize,
}

impl<'m> GepruefteFrage<'m> {
    /// Das Modell der Frage.
    #[must_use]
    pub fn modell(&self) -> &'m Modell {
        self.modell
    }

    /// Bekannte Größen der Frage.
    #[must_use]
    pub fn bekannt(&self) -> &[GroesseId] {
        &self.bekannt
    }

    /// Gesuchte Größen der Frage.
    #[must_use]
    pub fn gesucht(&self) -> &[GroesseId] {
        &self.gesucht
    }

    /// Teile des Ausschnitts in Lösungsreihenfolge.
    #[must_use]
    pub fn teile(&self) -> &[Teil] {
        &self.teile
    }

    /// Bekannte Größen, die im Ausschnitt vorkommen.
    #[must_use]
    pub fn bekannt_im_ausschnitt(&self) -> &[GroesseId] {
        &self.bekannt_im_ausschnitt
    }

    /// Unbekannte Größen des Ausschnitts in Lösungsreihenfolge.
    pub fn unbekannte(&self) -> impl Iterator<Item = GroesseId> + '_ {
        self.teile.iter().flat_map(Teil::groessen)
    }

    /// Alle Größen, die im Ausschnitt einen Wert brauchen: bekannte und unbekannte.
    pub fn groessen_im_ausschnitt(&self) -> impl Iterator<Item = GroesseId> + '_ {
        self.bekannt_im_ausschnitt
            .iter()
            .copied()
            .chain(self.unbekannte())
    }

    /// Anzahl der Blöcke im Ausschnitt.
    #[must_use]
    pub fn anzahl_bloecke(&self) -> usize {
        self.teile.iter().map(Teil::len).sum()
    }

    /// Wie viele Nachbarschaften die Zuordnung gelesen hat. Maß für den Aufwand der Prüfung.
    #[must_use]
    pub fn besuchte_nachbarn(&self) -> usize {
        self.besuchte_nachbarn
    }
}

/// Fehler der Strukturanalyse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StrukturFehler {
    /// Ein Name ist nicht im Modell.
    UnbekannterName {
        /// Der Name.
        name: String,
    },
    /// Eine Kennung gehört nicht zum Modell der Struktur.
    FremdeKennung {
        /// Die Kennung.
        groesse: GroesseId,
    },
    /// Die Frage sucht keine Größe.
    NichtsGesucht,
    /// Eine gesuchte Größe ist zugleich bekannt.
    GesuchtIstBekannt {
        /// Name der Größe.
        name: String,
    },
    /// Für diese Größen findet sich kein Block, der sie festlegt.
    Unbestimmt {
        /// Namen der Größen.
        groessen: Vec<String>,
    },
    /// Diese Blöcke legen Größen fest, die schon festliegen.
    Ueberzaehlig {
        /// Namen der Blöcke.
        bloecke: Vec<String>,
    },
    /// Eine innere Annahme der Analyse ist verletzt (Fehler im Kern, nicht im Modell).
    Intern,
}

impl fmt::Display for StrukturFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnbekannterName { name } => write!(f, "Größe \"{name}\" ist nicht angelegt"),
            Self::FremdeKennung { groesse } => {
                write!(f, "Kennung {groesse:?} gehört nicht zu diesem Modell")
            }
            Self::NichtsGesucht => write!(f, "die Frage sucht keine Größe"),
            Self::GesuchtIstBekannt { name } => {
                write!(f, "Größe \"{name}\" ist zugleich gesucht und bekannt")
            }
            Self::Unbestimmt { groessen } => write!(
                f,
                "unbestimmt, es fehlt je eine Gleichung für: {}",
                groessen.join(", ")
            ),
            Self::Ueberzaehlig { bloecke } => write!(
                f,
                "überzählig, diese Blöcke legen bereits bestimmte Größen erneut fest: {}",
                bloecke.join(", ")
            ),
            Self::Intern => write!(f, "innerer Fehler der Strukturanalyse"),
        }
    }
}

impl Error for StrukturFehler {}

fn hol<T: Copy>(v: &[T], i: usize) -> Result<T, StrukturFehler> {
    v.get(i).copied().ok_or(StrukturFehler::Intern)
}

fn setz<T>(v: &mut [T], i: usize, wert: T) -> Result<(), StrukturFehler> {
    *v.get_mut(i).ok_or(StrukturFehler::Intern)? = wert;
    Ok(())
}

/// Lokales Teilsystem mit Zuordnung. Indizes sind lokal und verlassen das Modul nicht.
struct Zuordnung<'s, 'm> {
    struktur: &'s Struktur<'m>,
    bekannt: &'s HashSet<GroesseId>,
    groessen: Vec<GroesseId>,
    groesse_index: HashMap<GroesseId, usize>,
    groesse_zu: Vec<Option<usize>>,
    bloecke: Vec<BlockId>,
    block_index: HashMap<BlockId, usize>,
    block_zu: Vec<usize>,
    offen: VecDeque<usize>,
    besuchte_nachbarn: usize,
}

impl<'s, 'm> Zuordnung<'s, 'm> {
    fn neu(struktur: &'s Struktur<'m>, bekannt: &'s HashSet<GroesseId>) -> Self {
        Self {
            struktur,
            bekannt,
            groessen: Vec::new(),
            groesse_index: HashMap::new(),
            groesse_zu: Vec::new(),
            bloecke: Vec::new(),
            block_index: HashMap::new(),
            block_zu: Vec::new(),
            offen: VecDeque::new(),
            besuchte_nachbarn: 0,
        }
    }

    fn neue_unbekannte(&mut self, g: GroesseId) {
        if self.bekannt.contains(&g) || self.groesse_index.contains_key(&g) {
            return;
        }
        let i = self.groessen.len();
        self.groessen.push(g);
        self.groesse_index.insert(g, i);
        self.groesse_zu.push(None);
        self.offen.push_back(i);
    }

    /// Zahl der Unbekannten eines Blocks, die noch nicht im Teilsystem sind.
    fn neue_in(&self, block: BlockId) -> usize {
        self.struktur
            .groessen_von(block)
            .iter()
            .filter(|g| !self.bekannt.contains(g) && !self.groesse_index.contains_key(g))
            .count()
    }

    /// Ordnet jeder offenen Unbekannten einen Block zu. Gibt die unbestimmten zurück.
    fn ordne_zu(&mut self) -> Result<Vec<GroesseId>, StrukturFehler> {
        let mut unbestimmt = Vec::new();
        while let Some(start) = self.offen.pop_front() {
            if hol(&self.groesse_zu, start)?.is_some() {
                continue;
            }
            match self.suche_pfad(start)? {
                Some((ende, block, vorgaenger)) => {
                    self.erweitere(start, ende, block, &vorgaenger)?;
                }
                None => unbestimmt.push(hol(&self.groessen, start)?),
            }
        }
        Ok(unbestimmt)
    }

    /// Breitensuche über abwechselnde Pfade ab `start`. Liefert die lokale Größe am Ende
    /// des besten Pfads, den neuen Block, der sie aufnimmt, und die Vorgänger auf dem Pfad.
    #[expect(
        clippy::type_complexity,
        reason = "inneres Zwischenergebnis, kein eigener Typ nötig"
    )]
    fn suche_pfad(
        &mut self,
        start: usize,
    ) -> Result<Option<(usize, BlockId, HashMap<usize, usize>)>, StrukturFehler> {
        let mut vorgaenger: HashMap<usize, usize> = HashMap::new();
        let mut erreicht: HashSet<usize> = HashSet::from([start]);
        let mut schlange = VecDeque::from([start]);
        // (neue Unbekannte, Ende des Pfads, neuer Block)
        let mut bester: Option<(usize, usize, BlockId)> = None;
        'suche: while let Some(v) = schlange.pop_front() {
            let g = hol(&self.groessen, v)?;
            for &block in self.struktur.bloecke_von(g) {
                self.besuchte_nachbarn += 1;
                if let Some(&e) = self.block_index.get(&block) {
                    let w = hol(&self.block_zu, e)?;
                    if erreicht.insert(w) {
                        vorgaenger.insert(w, v);
                        schlange.push_back(w);
                    }
                } else {
                    let kosten = self.neue_in(block);
                    if bester.is_none_or(|(k, _, _)| kosten < k) {
                        bester = Some((kosten, v, block));
                        if kosten == 0 {
                            break 'suche;
                        }
                    }
                }
            }
        }
        Ok(bester.map(|(_, ende, block)| (ende, block, vorgaenger)))
    }

    /// Nimmt `block` auf, ordnet ihn `ende` zu und dreht die Zuordnung entlang des Pfads
    /// zurück bis `start`. Neue Unbekannte des Blocks kommen in die Warteschlange.
    fn erweitere(
        &mut self,
        start: usize,
        ende: usize,
        block: BlockId,
        vorgaenger: &HashMap<usize, usize>,
    ) -> Result<(), StrukturFehler> {
        let neu = self.bloecke.len();
        self.bloecke.push(block);
        self.block_index.insert(block, neu);
        self.block_zu.push(ende);
        let mut groesse = ende;
        let mut zu = neu;
        loop {
            let alt = hol(&self.groesse_zu, groesse)?;
            setz(&mut self.groesse_zu, groesse, Some(zu))?;
            setz(&mut self.block_zu, zu, groesse)?;
            if groesse == start {
                break;
            }
            zu = alt.ok_or(StrukturFehler::Intern)?;
            groesse = *vorgaenger.get(&groesse).ok_or(StrukturFehler::Intern)?;
        }
        let neue: Vec<GroesseId> = self.struktur.groessen_von(block).to_vec();
        for g in neue {
            self.neue_unbekannte(g);
        }
        Ok(())
    }

    /// Nach einer gescheiterten Zuordnung: Blöcke, die mehrere sonst nirgends gebrauchte
    /// unbestimmte Größen mitgebracht haben, wieder entfernen. Ihre zugeordnete Größe ist
    /// dann die eine unbestimmte. So nennt der Fehler die wirklich fehlenden Freiheitsgrade
    /// (etwa die Höhe statt Dichte und Masse, wenn der Masse-Block die Höhe aufnehmen sollte).
    fn kuerze_unbestimmte(&self, gesucht: &[GroesseId]) -> Result<Vec<GroesseId>, StrukturFehler> {
        let mut aktiv = vec![true; self.bloecke.len()];
        let mut zu = self.groesse_zu.clone();
        let gesucht: HashSet<GroesseId> = gesucht.iter().copied().collect();
        let mut geaendert = true;
        while geaendert {
            geaendert = false;
            // Wie oft jede lokale Größe in aktiven Blöcken vorkommt.
            let mut vorkommen = vec![0_usize; self.groessen.len()];
            for (e, &block) in self.bloecke.iter().enumerate() {
                if hol(&aktiv, e)? {
                    for g in self.struktur.groessen_von(block) {
                        if let Some(&v) = self.groesse_index.get(g) {
                            *vorkommen.get_mut(v).ok_or(StrukturFehler::Intern)? += 1;
                        }
                    }
                }
            }
            for (e, &block) in self.bloecke.iter().enumerate() {
                if !hol(&aktiv, e)? {
                    continue;
                }
                let mut haengend = 0;
                for g in self.struktur.groessen_von(block) {
                    if let Some(&v) = self.groesse_index.get(g)
                        && hol(&zu, v)?.is_none()
                        && hol(&vorkommen, v)? == 1
                        && !gesucht.contains(g)
                    {
                        haengend += 1;
                    }
                }
                if haengend >= 2 {
                    setz(&mut aktiv, e, false)?;
                    setz(&mut zu, hol(&self.block_zu, e)?, None)?;
                    geaendert = true;
                    break;
                }
            }
        }
        // Offen bleiben die unzugeordneten Größen, die noch in aktiven Blöcken vorkommen
        // oder gesucht sind.
        let mut offen = Vec::new();
        for (v, &g) in self.groessen.iter().enumerate() {
            if hol(&zu, v)?.is_some() {
                continue;
            }
            let kommt_vor = self.struktur.bloecke_von(g).iter().any(|b| {
                self.block_index
                    .get(b)
                    .is_some_and(|&e| aktiv.get(e).copied().unwrap_or(false))
            });
            if kommt_vor || gesucht.contains(&g) {
                offen.push(g);
            }
        }
        Ok(offen)
    }

    /// Gerichteter Graph: Block braucht den Block, dem eine seiner anderen Größen zugeordnet ist.
    fn braucht(&self) -> Result<Vec<Vec<usize>>, StrukturFehler> {
        let mut kanten = Vec::with_capacity(self.bloecke.len());
        for (e, &block) in self.bloecke.iter().enumerate() {
            let eigene = hol(&self.block_zu, e)?;
            let mut ziele = Vec::new();
            for g in self.struktur.groessen_von(block) {
                if let Some(&v) = self.groesse_index.get(g)
                    && v != eigene
                {
                    ziele.push(hol(&self.groesse_zu, v)?.ok_or(StrukturFehler::Intern)?);
                }
            }
            kanten.push(ziele);
        }
        Ok(kanten)
    }

    /// Stark zusammenhängende Teile (Tarjan ohne Rekursion), in Lösungsreihenfolge:
    /// jeder Teil braucht nur frühere Teile.
    fn ringe(&self) -> Result<Vec<Vec<usize>>, StrukturFehler> {
        let kanten = self.braucht()?;
        let n = kanten.len();
        let mut nummer: Vec<Option<usize>> = vec![None; n];
        let mut tief: Vec<usize> = vec![0; n];
        let mut auf_stapel = vec![false; n];
        let mut stapel: Vec<usize> = Vec::new();
        let mut aufrufe: Vec<(usize, usize)> = Vec::new();
        let mut zaehler = 0;
        let mut ringe = Vec::new();
        for wurzel in 0..n {
            if hol(&nummer, wurzel)?.is_some() {
                continue;
            }
            aufrufe.push((wurzel, 0));
            setz(&mut nummer, wurzel, Some(zaehler))?;
            setz(&mut tief, wurzel, zaehler)?;
            zaehler += 1;
            stapel.push(wurzel);
            setz(&mut auf_stapel, wurzel, true)?;
            while let Some(&(v, kante)) = aufrufe.last() {
                let ziele = kanten.get(v).ok_or(StrukturFehler::Intern)?;
                if let Some(&w) = ziele.get(kante) {
                    if let Some(oben) = aufrufe.last_mut() {
                        oben.1 += 1;
                    }
                    match hol(&nummer, w)? {
                        None => {
                            setz(&mut nummer, w, Some(zaehler))?;
                            setz(&mut tief, w, zaehler)?;
                            zaehler += 1;
                            stapel.push(w);
                            setz(&mut auf_stapel, w, true)?;
                            aufrufe.push((w, 0));
                        }
                        Some(nw) => {
                            if hol(&auf_stapel, w)? {
                                let t = hol(&tief, v)?.min(nw);
                                setz(&mut tief, v, t)?;
                            }
                        }
                    }
                } else {
                    aufrufe.pop();
                    let tv = hol(&tief, v)?;
                    if let Some(&(eltern, _)) = aufrufe.last() {
                        let t = hol(&tief, eltern)?.min(tv);
                        setz(&mut tief, eltern, t)?;
                    }
                    if Some(tv) == hol(&nummer, v)? {
                        let mut ring = Vec::new();
                        loop {
                            let w = stapel.pop().ok_or(StrukturFehler::Intern)?;
                            setz(&mut auf_stapel, w, false)?;
                            ring.push(w);
                            if w == v {
                                break;
                            }
                        }
                        ring.sort_unstable();
                        ringe.push(ring);
                    }
                }
            }
        }
        Ok(ringe)
    }

    /// Teile, von denen die gesuchten Größen abhängen, in Lösungsreihenfolge, und die
    /// bekannten Größen, die darin vorkommen.
    fn ausschnitt(
        &self,
        ringe: &[Vec<usize>],
        gesucht: &[GroesseId],
    ) -> Result<(Vec<Teil>, Vec<GroesseId>), StrukturFehler> {
        let kanten = self.braucht()?;
        let mut ring_von = vec![0_usize; self.bloecke.len()];
        for (r, ring) in ringe.iter().enumerate() {
            for &e in ring {
                setz(&mut ring_von, e, r)?;
            }
        }
        let mut noetig = vec![false; ringe.len()];
        let mut offen: Vec<usize> = Vec::new();
        for g in gesucht {
            let v = *self.groesse_index.get(g).ok_or(StrukturFehler::Intern)?;
            let e = hol(&self.groesse_zu, v)?.ok_or(StrukturFehler::Intern)?;
            offen.push(hol(&ring_von, e)?);
        }
        while let Some(r) = offen.pop() {
            if hol(&noetig, r)? {
                continue;
            }
            setz(&mut noetig, r, true)?;
            for &e in ringe.get(r).ok_or(StrukturFehler::Intern)? {
                for &ziel in kanten.get(e).ok_or(StrukturFehler::Intern)? {
                    offen.push(hol(&ring_von, ziel)?);
                }
            }
        }
        let mut teile = Vec::new();
        let mut bekannt_im_ausschnitt = Vec::new();
        let mut gesehen = HashSet::new();
        for (ring, &n) in ringe.iter().zip(&noetig) {
            if !n {
                continue;
            }
            let mut paare = Vec::with_capacity(ring.len());
            for &e in ring {
                let block = hol(&self.bloecke, e)?;
                let groesse = hol(&self.groessen, hol(&self.block_zu, e)?)?;
                paare.push((block, groesse));
                for g in self.struktur.groessen_von(block) {
                    if self.bekannt.contains(g) && gesehen.insert(*g) {
                        bekannt_im_ausschnitt.push(*g);
                    }
                }
            }
            teile.push(Teil { paare });
        }
        Ok((teile, bekannt_im_ausschnitt))
    }
}
