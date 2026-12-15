//! Die Frage erklärt sich: was einer gesuchten Größe fehlt, was überzählig ist und was
//! ein Punkt festlegt.
//!
//! Alle drei Auskünfte kommen aus der Strukturanalyse, ohne zu rechnen, und kosten nichts,
//! solange niemand sie ruft:
//!
//! - [`Fehlend`] hängt an [`StrukturFehler::Unbestimmt`] und entsteht nur im Fehlerfall.
//! - [`Ueberschuss`] gibt [`Struktur::ueberschuss`] zu einer geprüften Frage.
//! - [`Punktrollen`] gibt [`Struktur::rollen`] zu einem Punkt.
//!
//! Gemeinsamer Kern ist die [`Paarung`]: eine größte Zuordnung Block zu Größe, aus der
//! Größen einzeln als bekannt herausgenommen werden. Das gelingt genau dann, wenn danach
//! noch jeder zugeordnete Block eine eigene Größe findet, also nichts überbestimmt wird.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt;

use super::{
    Frage, GepruefteFrage, Komponente, Sicht, Struktur, StrukturFehler, Teil, Unterbestimmt, hol,
    name_oder_kurz, setz,
};
use crate::ausdruck::Ausdruck;
use crate::id::{AuswahlId, GroesseId, TypVec};
use crate::modell::{Inhalt, Punkt};
use crate::zusatz::Blockkennung;

/// Höchstens so viele Vorschläge je unbestimmter Größe.
const GRENZE_VORSCHLAEGE: usize = 3;

/// Was einer unbestimmten gesuchten Größe fehlt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fehlend {
    gesucht: GroesseId,
    name: String,
    vorschlaege: Vec<Vorschlag>,
    zeile_waehlen: Vec<(AuswahlId, String)>,
}

impl Fehlend {
    /// Auskunft ohne Vorschlag.
    pub(super) fn ohne_vorschlag(gesucht: GroesseId, name: String) -> Self {
        Self {
            gesucht,
            name,
            vorschlaege: Vec::new(),
            zeile_waehlen: Vec::new(),
        }
    }

    /// Variantentabellen, deren Zeile zu wählen ist, mit ihrem Namen: Die Größe hängt an
    /// einer Spalte, und die Frage wählt keine Zeile. Dann ist das die Abhilfe statt einer
    /// bekannten Größe; ihre Vorschläge fehlen dafür.
    #[must_use]
    pub fn zeile_waehlen(&self) -> &[(AuswahlId, String)] {
        &self.zeile_waehlen
    }

    /// Die unbestimmte Größe: eine gesuchte, ein unbekannter Port eines Nachweises oder
    /// eine Größe in der Bedingung eines Fallblocks.
    #[must_use]
    pub fn gesucht(&self) -> GroesseId {
        self.gesucht
    }

    /// Ihr Name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Bis zu drei Vorschläge, der kleinste zuerst; bei gleicher Größe zuerst der mit weniger
    /// Größen, die allein links in einer Formel stehen (die eher folgen), danach der nähere. Leer, wenn kein Block die Größe
    /// bestimmen kann (sie steht etwa nur in Ungleichungen).
    #[must_use]
    pub fn vorschlaege(&self) -> &[Vorschlag] {
        &self.vorschlaege
    }
}

impl fmt::Display for Fehlend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        schreibe!(f, "unbestimmt: {}; ", "underdetermined: {}; ", self.name)?;
        if !self.zeile_waehlen.is_empty() {
            let namen: Vec<&str> = self.zeile_waehlen.iter().map(|(_, n)| n.as_str()).collect();
            schreibe!(
                f,
                "eine Zeile von {} wählen",
                "choose a row of {}",
                namen.join(", ")
            )?;
            if self.vorschlaege.is_empty() {
                return Ok(());
            }
            schreibe!(f, "; oder ", "; or ")?;
        }
        let mut vorschlaege = self.vorschlaege.iter();
        let Some(erster) = vorschlaege.next() else {
            return schreibe!(
                f,
                "keine Gleichung legt die Größe fest",
                "no equation fixes the quantity"
            );
        };
        let n = erster.groessen.len();
        if n == 1 {
            schreibe!(
                f,
                "es fehlt 1 Gleichung oder bekannte Größe, z. B.: ",
                "1 equation or known quantity is missing, e.g.: "
            )?;
        } else {
            schreibe!(
                f,
                "es fehlen {n} Gleichungen oder bekannte Größen, z. B.: ",
                "{n} equations or known quantities are missing, e.g.: "
            )?;
        }
        write!(f, "{}", erster.namen.join(", "))?;
        for weiterer in vorschlaege {
            schreibe!(f, "; oder {}: ", "; or {}: ", weiterer.groessen.len())?;
            write!(f, "{}", weiterer.namen.join(", "))?;
        }
        Ok(())
    }
}

/// Ein Vorschlag: Größen, die zusammen als bekannt genügen, damit die Größe bestimmt ist.
///
/// Geprüft mit der Strukturanalyse selbst: Mit ihnen als bekannt ist die Größe bestimmt,
/// und keine von ihnen liegt an einer überbestimmten Stelle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vorschlag {
    groessen: Vec<GroesseId>,
    namen: Vec<String>,
}

impl Vorschlag {
    /// Die Größen in der Reihenfolge des Modells. Mindestens eine.
    #[must_use]
    pub fn groessen(&self) -> &[GroesseId] {
        &self.groessen
    }

    /// Ihre Namen in derselben Reihenfolge.
    #[must_use]
    pub fn namen(&self) -> &[String] {
        &self.namen
    }
}

/// Was an einer geprüften Frage überzählig ist. Ein Hinweis, kein Fehler: Die Antwort
/// kommt trotzdem.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Ueberschuss {
    nicht_gebraucht: Vec<GroesseId>,
    stellen: Vec<UeberbestimmteStelle>,
}

impl Ueberschuss {
    /// Bekannte Größen ohne Wirkung auf eine gesuchte Größe oder einen gewählten Nachweis,
    /// in der Reihenfolge der Frage.
    #[must_use]
    pub fn nicht_gebraucht(&self) -> &[GroesseId] {
        &self.nicht_gebraucht
    }

    /// Überbestimmte Stellen außerhalb des Ausschnitts, aufsteigend nach Block.
    #[must_use]
    pub fn stellen(&self) -> &[UeberbestimmteStelle] {
        &self.stellen
    }

    /// Nichts ist überzählig.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nicht_gebraucht.is_empty() && self.stellen.is_empty()
    }
}

/// Eine überbestimmte Stelle: ein Block, dessen Größen alle schon durch Bekannte
/// festliegen. Er legt eine davon ein zweites Mal fest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UeberbestimmteStelle {
    block: Blockkennung,
    bekannte: Vec<GroesseId>,
    nicht_gebraucht: Vec<GroesseId>,
    lauter_bekannte: bool,
}

impl UeberbestimmteStelle {
    /// Der Block, an dem die Stelle liegt.
    #[must_use]
    pub fn block(&self) -> Blockkennung {
        self.block
    }

    /// Alle bekannten Größen, die an der Stelle beteiligt sind, aufsteigend: die des
    /// Blocks selbst und die, aus denen seine übrigen Größen folgen.
    #[must_use]
    pub fn bekannte(&self) -> &[GroesseId] {
        &self.bekannte
    }

    /// Die beteiligten Bekannten, die die Frage sonst nicht braucht
    /// ([`Ueberschuss::nicht_gebraucht`]), aufsteigend.
    #[must_use]
    pub fn nicht_gebraucht(&self) -> &[GroesseId] {
        &self.nicht_gebraucht
    }

    /// Alle Größen des Blocks sind selbst bekannt. Nur dann lässt sich der Widerspruch
    /// beziffern ([`crate::Loesung::widerspruch`]).
    #[must_use]
    pub fn lauter_bekannte(&self) -> bool {
        self.lauter_bekannte
    }
}

/// Rolle eines Werts in einem Punkt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Punktrolle {
    /// Der Wert wird bekannt.
    Eingang,
    /// Der Wert ist durch die Eingänge des Punkts schon bestimmt oder gesucht; er taugt
    /// als Startwert, nicht als bekannt.
    Folge,
}

/// Die Rollen der Werte eines Punkts, siehe [`Struktur::rollen`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Punktrollen {
    rollen: Vec<(GroesseId, Punktrolle)>,
}

impl Punktrollen {
    /// Jede Größe des Punkts mit ihrer Rolle, in der Reihenfolge des Punkts.
    #[must_use]
    pub fn alle(&self) -> &[(GroesseId, Punktrolle)] {
        &self.rollen
    }

    /// Rolle einer Größe; `None`, wenn der Punkt sie nicht belegt.
    #[must_use]
    pub fn rolle(&self, groesse: GroesseId) -> Option<Punktrolle> {
        self.rollen
            .iter()
            .find(|(g, _)| *g == groesse)
            .map(|(_, r)| *r)
    }

    /// Die Eingänge in der Reihenfolge des Punkts. Mit ihnen als bekannt ist nichts
    /// überbestimmt.
    pub fn eingaenge(&self) -> impl Iterator<Item = GroesseId> + '_ {
        self.mit_rolle(Punktrolle::Eingang)
    }

    /// Die Folgen in der Reihenfolge des Punkts.
    pub fn folgen(&self) -> impl Iterator<Item = GroesseId> + '_ {
        self.mit_rolle(Punktrolle::Folge)
    }

    fn mit_rolle(&self, rolle: Punktrolle) -> impl Iterator<Item = GroesseId> + '_ {
        self.rollen
            .iter()
            .filter(move |(_, r)| *r == rolle)
            .map(|(g, _)| *g)
    }
}

/// Die Größen der Komponente (lokale Indizes), die in einem ihrer Blöcke allein links
/// einer Gleichung stehen (`m = rho*V`). Das Netz bleibt ungerichtet; so geschrieben nennt
/// der Autor die Größe aber meist als Ergebnis. Die Erklärungen nehmen solche Größen
/// darum zuletzt als Eingang oder Vorschlag.
fn formelziele(modell: &crate::Modell, komponente: &Komponente) -> HashSet<usize> {
    komponente
        .bloecke
        .iter()
        .filter_map(|kennung| match kennung {
            Blockkennung::Modell(id) => modell.block(*id),
            Blockkennung::Zusatz(_) => None,
        })
        .filter_map(|block| match block.inhalt() {
            Inhalt::Gleichung {
                links: Ausdruck::Groesse(g),
                ..
            } => komponente.groesse_index.get(g).copied(),
            _ => None,
        })
        .collect()
}

/// Größte Zuordnung auf einer Komponente, aus der Größen als bekannt herausgenommen werden.
#[derive(Clone)]
struct Paarung {
    /// Je Block seine Größen (lokale Indizes der Komponente).
    je_block: Vec<Vec<usize>>,
    groesse_zu: Vec<Option<usize>>,
    block_zu: Vec<Option<usize>>,
    entnommen: Vec<bool>,
}

impl Paarung {
    fn neu(
        komponente: &Komponente,
        groesse_zu: Vec<Option<usize>>,
        block_zu: Vec<Option<usize>>,
    ) -> Self {
        Self {
            je_block: komponente.groessen_je_block(),
            entnommen: vec![false; groesse_zu.len()],
            groesse_zu,
            block_zu,
        }
    }

    /// Nimmt die Größe `v` als bekannt heraus. Gelingt (`true`), wenn ihr Block eine andere
    /// Größe findet (über einen erweiternden Pfad) oder sie keinem Block zugeordnet war;
    /// sonst bleibt alles, wie es war: Mit `v` als bekannt wäre ein Block überbestimmt.
    fn entnimm(&mut self, v: usize) -> Result<bool, StrukturFehler> {
        if hol(&self.entnommen, v)? {
            return Ok(true);
        }
        setz(&mut self.entnommen, v, true)?;
        let Some(start) = hol(&self.groesse_zu, v)? else {
            return Ok(true);
        };
        setz(&mut self.groesse_zu, v, None)?;
        setz(&mut self.block_zu, start, None)?;
        // Breitensuche über Blöcke: Block, eine seiner Größen, deren Block.
        let mut vorgaenger: HashMap<usize, (usize, usize)> = HashMap::new();
        let mut erreicht: HashSet<usize> = HashSet::from([start]);
        let mut schlange = VecDeque::from([start]);
        let mut ende: Option<(usize, usize)> = None;
        'suche: while let Some(e) = schlange.pop_front() {
            for &w in self.je_block.get(e).ok_or(StrukturFehler::intern())? {
                if hol(&self.entnommen, w)? {
                    continue;
                }
                match hol(&self.groesse_zu, w)? {
                    None => {
                        ende = Some((e, w));
                        break 'suche;
                    }
                    Some(naechster) => {
                        if erreicht.insert(naechster) {
                            vorgaenger.insert(naechster, (e, w));
                            schlange.push_back(naechster);
                        }
                    }
                }
            }
        }
        let Some((mut block, mut groesse)) = ende else {
            setz(&mut self.entnommen, v, false)?;
            setz(&mut self.groesse_zu, v, Some(start))?;
            setz(&mut self.block_zu, start, Some(v))?;
            return Ok(false);
        };
        loop {
            setz(&mut self.block_zu, block, Some(groesse))?;
            setz(&mut self.groesse_zu, groesse, Some(block))?;
            if block == start {
                break;
            }
            (block, groesse) = *vorgaenger.get(&block).ok_or(StrukturFehler::intern())?;
        }
        Ok(true)
    }
}

/// Die Blätter des Baums, der `wurzel` bestimmt: Jede Größe des Baums bekommt einen
/// eigenen Block, dessen übrige unterbestimmte Größen in den Baum kommen. Ein Blatt ist
/// eine Größe in der Tiefe `tiefe` und eine Größe, für die kein Block
/// mehr frei ist. Die Blätter als bekannt bestimmen die Wurzel. `None`, wenn kein Block
/// die Wurzel bestimmen kann. Liest nur, was der Baum erreicht.
fn blaetter(
    lage: &Unterbestimmt,
    je_block: &[Vec<usize>],
    wurzel: usize,
    tiefe: Option<usize>,
) -> Result<Option<Vec<usize>>, StrukturFehler> {
    let mut im_baum: HashSet<usize> = HashSet::from([wurzel]);
    let mut benutzt: HashSet<usize> = HashSet::new();
    let mut schlange = VecDeque::from([(wurzel, 0_usize)]);
    let mut blaetter = Vec::new();
    while let Some((v, t)) = schlange.pop_front() {
        let ist_wurzel = v == wurzel;
        if !ist_wurzel && tiefe.is_some_and(|grenze| t >= grenze) {
            blaetter.push(v);
            continue;
        }
        // Der freie Block mit den wenigsten neuen unterbestimmten Größen.
        let mut bester: Option<(usize, usize)> = None;
        for &e in lage.komponente.nachbarn_von(v)? {
            if benutzt.contains(&e) {
                continue;
            }
            let mut neue = 0;
            for &w in je_block.get(e).ok_or(StrukturFehler::intern())? {
                if hol(&lage.unter, w)? && !im_baum.contains(&w) {
                    neue += 1;
                }
            }
            if bester.is_none_or(|(k, _)| neue < k) {
                bester = Some((neue, e));
            }
        }
        match bester {
            None if ist_wurzel => return Ok(None),
            None => blaetter.push(v),
            Some((_, e)) => {
                benutzt.insert(e);
                for &w in je_block.get(e).ok_or(StrukturFehler::intern())? {
                    if hol(&lage.unter, w)? && im_baum.insert(w) {
                        schlange.push_back((w, t + 1));
                    }
                }
            }
        }
    }
    Ok(Some(blaetter))
}

/// Was den unbestimmten Größen `unbestimmt` fehlt: je Größe bis zu drei geprüfte
/// Vorschläge, der kleinste zuerst.
///
/// Der nahe Vorschlag nimmt die übrigen Größen eines Blocks der gesuchten als bekannt, der
/// nächste geht einen Block weiter, der weite geht bis zu Größen mit Art oder ohne
/// weiteren bestimmenden Block. Aus jedem fallen Größen heraus, die mit den übrigen etwas
/// überbestimmen würden; dann prüft [`Struktur::pruefe`] ihn als Frage.
pub(super) fn fehlende(
    struktur: &Struktur<'_>,
    frage: &Frage,
    lage: &Unterbestimmt,
    unbestimmt: &[GroesseId],
) -> Result<Vec<Fehlend>, StrukturFehler> {
    let modell = struktur.modell;
    let name = |g: GroesseId| name_oder_kurz(modell, g);
    let komponente = &lage.komponente;
    let lokal = |v: usize| hol(&komponente.groessen, v);
    let paarung = Paarung::neu(komponente, lage.groesse_zu.clone(), lage.block_zu.clone());
    let formelziel = formelziele(modell, komponente);
    let ziel = |v: usize| formelziel.contains(&v);

    let mut fehlt = Vec::with_capacity(unbestimmt.len());
    for &gesucht in unbestimmt {
        let wurzel = *komponente
            .groesse_index
            .get(&gesucht)
            .ok_or(StrukturFehler::intern())?;
        let mut vorschlaege: Vec<Vec<GroesseId>> = Vec::new();
        for tiefe in [Some(1), Some(2), None] {
            let Some(mut kandidaten) = blaetter(lage, &paarung.je_block, wurzel, tiefe)? else {
                break;
            };
            // Was nicht allein links in einer Formel steht, zuerst herausnehmen (eher
            // Eingang); was danach etwas überbestimmen würde, fällt weg (es folgt).
            kandidaten.sort_by_key(|&v| ziel(v));
            let mut probe = paarung.clone();
            let mut groessen = Vec::with_capacity(kandidaten.len());
            for v in kandidaten {
                if probe.entnimm(v)? {
                    groessen.push(lokal(v)?);
                }
            }
            groessen.sort_unstable();
            if groessen.is_empty() || vorschlaege.contains(&groessen) {
                continue;
            }
            if geprueft(struktur, frage, gesucht, &groessen) {
                vorschlaege.push(groessen);
            }
        }
        // Spalten von Tabellen und Größen von Werkzeugen sind keine Angaben: durch die Zelle
        // der gewählten Zeile und das Werkzeug zu Größen der Ebene aufgelöst; ohne
        // gewählte Zeile ist die Abhilfe, eine zu wählen.
        let mut zeile_waehlen: Vec<AuswahlId> = Vec::new();
        let mut aufgeloest: Vec<Vec<GroesseId>> = Vec::new();
        for vorschlag in vorschlaege {
            match aufloesen(modell, frage, &vorschlag) {
                Aufgeloest::Gleich => {
                    if !aufgeloest.contains(&vorschlag) {
                        aufgeloest.push(vorschlag);
                    }
                }
                Aufgeloest::Groessen(neu) => {
                    if !neu.is_empty()
                        && !aufgeloest.contains(&neu)
                        && geprueft(struktur, frage, gesucht, &neu)
                    {
                        aufgeloest.push(neu);
                    }
                }
                Aufgeloest::Waehlen(tabellen) => {
                    for t in tabellen {
                        if !zeile_waehlen.contains(&t) {
                            zeile_waehlen.push(t);
                        }
                    }
                }
            }
        }
        let mut vorschlaege = aufgeloest;
        // Kleinere zuerst (der erste Vorschlag wird zum Knopf "als bekannt aufnehmen"),
        // bei gleicher Größe der mit weniger Formelzielen, danach nah vor weit.
        vorschlaege.sort_by_cached_key(|v| {
            let ziele = v
                .iter()
                .filter(|g| komponente.groesse_index.get(g).is_some_and(|&i| ziel(i)))
                .count();
            (v.len(), ziele)
        });
        vorschlaege.truncate(GRENZE_VORSCHLAEGE);
        fehlt.push(Fehlend {
            gesucht,
            name: name(gesucht),
            vorschlaege: vorschlaege
                .into_iter()
                .map(|groessen| Vorschlag {
                    namen: groessen.iter().map(|&g| name(g)).collect(),
                    groessen,
                })
                .collect(),
            zeile_waehlen: zeile_waehlen
                .into_iter()
                .map(|t| (t, modell.auswahlname_oder_kennung(t)))
                .collect(),
        });
    }
    Ok(fehlt)
}

/// Ein Vorschlag nach dem Auflösen von Tabellenspalten und Werkzeuggrößen.
enum Aufgeloest {
    /// Nichts aufzulösen.
    Gleich,
    /// Die Größen der Ebene, die an die Stelle treten.
    Groessen(Vec<GroesseId>),
    /// Der Vorschlag nennt Spalten von Tabellen ohne gewählte Zeile: erst eine wählen.
    Waehlen(Vec<AuswahlId>),
}

/// Löst einen Vorschlag auf: Eine Spaltengröße einer Tabelle wird zu den Eingaben der
/// Zelle der gewählten Zeile ([`crate::Modell::zeilengroessen`], durch Werkzeuge hindurch),
/// eine Größe eines Werkzeugs zu den Größen der Ebene, von denen sie abhängt.
fn aufloesen(modell: &crate::Modell, frage: &Frage, vorschlag: &[GroesseId]) -> Aufgeloest {
    let feste = modell.mit_abgeleiteten(&frage.feste_wahlen);
    let mut geaendert = false;
    let mut groessen = BTreeSet::new();
    let mut waehlen = Vec::new();
    for &g in vorschlag {
        if let Some(tabelle) = modell
            .kataloge()
            .iter()
            .find(|k| k.spalten().iter().any(|(s, _)| *s == g))
            .map(crate::Katalog::auswahl)
            .or_else(|| modell.platz_tabelle(g))
        {
            geaendert = true;
            if let Some(&(_, zeile)) = feste.iter().find(|(a, _)| *a == tabelle) {
                let start = modell
                    .zeilengroessen(tabelle)
                    .into_iter()
                    .nth(zeile)
                    .unwrap_or_default();
                groessen.extend(modell.eingaben_von(start));
            } else {
                let wurzel = modell.wurzel(tabelle);
                if !waehlen.contains(&wurzel) {
                    waehlen.push(wurzel);
                }
            }
        } else if modell.werkzeug_von_groesse(g).is_some() {
            geaendert = true;
            groessen.extend(modell.eingaben_von(vec![g]));
        } else {
            groessen.insert(g);
        }
    }
    if !waehlen.is_empty() {
        Aufgeloest::Waehlen(waehlen)
    } else if geaendert {
        // Was die Frage schon kennt, braucht sie nicht noch einmal.
        Aufgeloest::Groessen(
            groessen
                .into_iter()
                .filter(|g| !frage.bekannt.contains(g))
                .collect(),
        )
    } else {
        Aufgeloest::Gleich
    }
}

/// Prüft einen Vorschlag mit der Strukturanalyse selbst: Mit `vorschlag` zusätzlich bekannt
/// ist `find` bestimmt, und keine Größe des Vorschlags liegt an einer überbestimmten
/// Stelle.
fn geprueft(
    struktur: &Struktur<'_>,
    frage: &Frage,
    gesucht: GroesseId,
    vorschlag: &[GroesseId],
) -> bool {
    let mut probe = frage.clone();
    probe.bekannt.extend_from_slice(vorschlag);
    probe.gesucht = vec![gesucht];
    probe.nachweise = Vec::new();
    let Ok(geprueft) = struktur.pruefe_mit(&probe, false) else {
        return false;
    };
    ueberschuss(struktur, &geprueft)
        .stellen
        .iter()
        .all(|stelle| !stelle.bekannte.iter().any(|g| vorschlag.contains(g)))
}

/// Was an der geprüften Frage überzählig ist, siehe [`Struktur::ueberschuss`].
fn ueberschuss(struktur: &Struktur<'_>, frage: &GepruefteFrage<'_>) -> Ueberschuss {
    let im_ausschnitt: HashSet<GroesseId> = frage.bekannt_im_ausschnitt.iter().copied().collect();
    let nicht_gebraucht: Vec<GroesseId> = frage
        .bekannt
        .iter()
        .copied()
        .filter(|g| !im_ausschnitt.contains(g))
        .collect();

    let sicht = Sicht::neu(struktur, &frage.zusatz, &frage.feste_wahlen);
    let bekannt: HashSet<GroesseId> = frage.bekannt.iter().copied().collect();
    let bloecke: HashSet<Blockkennung> = frage.teile.iter().flat_map(Teil::bloecke).collect();
    let geloest: HashSet<GroesseId> = frage.teile.iter().flat_map(Teil::groessen).collect();
    // Weiterschließen ab den Bekannten: Ein Block mit genau einer freien Größe legt sie
    // fest, ein Block ohne freie Größe ist eine überbestimmte Stelle.
    let mut durch: HashMap<GroesseId, Blockkennung> = HashMap::new();
    let mut erledigt: HashSet<Blockkennung> = HashSet::new();
    let mut schlange: VecDeque<Blockkennung> = frage
        .bekannt
        .iter()
        .flat_map(|&g| sicht.bloecke_von(g))
        .chain(sicht.zusatz_gleichungen())
        .collect();
    let mut gefunden = Vec::new();
    while let Some(block) = schlange.pop_front() {
        if bloecke.contains(&block) || erledigt.contains(&block) {
            continue;
        }
        let mut frei = sicht
            .groessen_von(block)
            .iter()
            .filter(|g| !bekannt.contains(g) && !geloest.contains(g) && !durch.contains_key(g));
        match (frei.next(), frei.next()) {
            (None, _) => {
                erledigt.insert(block);
                gefunden.push(block);
            }
            (Some(&g), None) => {
                erledigt.insert(block);
                durch.insert(g, block);
                schlange.extend(sicht.bloecke_von(g));
            }
            (Some(_), Some(_)) => {}
        }
    }
    gefunden.sort_unstable();

    let stellen = gefunden
        .into_iter()
        .map(|block| {
            // Zurück zu den Bekannten, aus denen die Größen des Blocks folgen.
            let mut beteiligt: HashSet<GroesseId> = HashSet::new();
            let mut gesehen: HashSet<GroesseId> = HashSet::new();
            let mut offen: Vec<GroesseId> = sicht.abhaengig_von(block).collect();
            let lauter_bekannte = offen.iter().all(|g| bekannt.contains(g));
            while let Some(g) = offen.pop() {
                if !gesehen.insert(g) {
                    continue;
                }
                if bekannt.contains(&g) {
                    beteiligt.insert(g);
                } else if let Some(&b) = durch.get(&g) {
                    offen.extend(sicht.abhaengig_von(b));
                } else if let Some(weg) = frage.bloecke_auf_dem_weg(g) {
                    offen.extend(weg.into_iter().flat_map(|b| frage.ports(b)));
                }
            }
            let mut bekannte: Vec<GroesseId> = beteiligt.into_iter().collect();
            bekannte.sort_unstable();
            UeberbestimmteStelle {
                block,
                nicht_gebraucht: bekannte
                    .iter()
                    .copied()
                    .filter(|g| !im_ausschnitt.contains(g))
                    .collect(),
                bekannte,
                lauter_bekannte,
            }
        })
        .collect();
    Ueberschuss {
        nicht_gebraucht,
        stellen,
    }
}

impl<'m> Struktur<'m> {
    /// Was an einer geprüften Frage überzählig ist: bekannte Größen, die für die Frage
    /// nichts beitragen, und überbestimmte Stellen außerhalb des Ausschnitts (Blöcke, deren
    /// Größen alle schon durch Bekannte festliegen). Überbestimmtes im Ausschnitt ist
    /// dagegen ein Fehler von [`Struktur::pruefe`].
    ///
    /// Gerechnet wird nur auf Anfrage; die Prüfung der Frage kostet dadurch nichts.
    /// Aufwand: die Nachbarschaft der Bekannten und was aus ihnen Block für Block folgt.
    /// Grenze: Eine Stelle, die nur über einen Ring gemeinsam zu lösender Blöcke festliegt,
    /// wird nicht gefunden.
    ///
    /// `None`, wenn die Frage nicht an diesem Modell geprüft ist.
    #[must_use]
    pub fn ueberschuss(&self, frage: &GepruefteFrage<'m>) -> Option<Ueberschuss> {
        std::ptr::eq(self.modell, frage.modell).then(|| ueberschuss(self, frage))
    }

    /// Die Rollen der Werte eines Punkts: [`Punktrolle::Eingang`] (wird bekannt) oder
    /// [`Punktrolle::Folge`] (durch die Eingänge schon bestimmt).
    ///
    /// Die Eingänge sind eine größte Menge von Größen des Punkts, mit der nichts
    /// überbestimmt ist. Sind mehrere Teilungen möglich, wird eine Größe, die allein links
    /// in einer Formel steht (`m = rho*V`), zuletzt Eingang; sonst gilt die Reihenfolge des
    /// Punkts. Eine Größe aus `find`, die im Punkt steht, ist immer Folge. Die
    /// Spalte eines Katalogs ist immer Folge (sie folgt aus der gewählten Zeile).
    ///
    /// Gerechnet wird nur auf Anfrage. Aufwand: die Zusammenhangskomponenten der Größen
    /// des Punkts, je Wert höchstens ein Durchgang.
    ///
    /// # Errors
    /// [`StrukturFehler::FremdeKennung`], wenn der Punkt oder `find` eine Größe nennt,
    /// die nicht zum Modell gehört.
    pub fn rollen(
        &self,
        punkt: &Punkt,
        gesucht: &[GroesseId],
    ) -> Result<Punktrollen, StrukturFehler> {
        let modell = self.modell;
        let groessen: Vec<GroesseId> = punkt.werte().iter().map(|(g, _)| *g).collect();
        if let Some(&groesse) = groessen.iter().chain(gesucht).find(|&&g| !modell.kennt(g)) {
            return Err(StrukturFehler::FremdeKennung { groesse });
        }
        let ohne_zusatz = TypVec::neu();
        let sicht = Sicht::neu(self, &ohne_zusatz, &[]);
        let nichts_bekannt = HashSet::new();
        let mut besucht = 0;
        let komponente = Komponente::sammle(&sicht, &nichts_bekannt, &groessen, &mut besucht);
        let (groesse_zu, block_zu) = komponente.groesste_zuordnung(&mut besucht)?;
        let mut paarung = Paarung::neu(&komponente, groesse_zu, block_zu);

        // Was allein links in einer Formel steht (`m = rho*V`), ist eher Folge.
        let formelziel = formelziele(modell, &komponente);
        let mut reihenfolge: Vec<(bool, usize, usize)> = Vec::with_capacity(groessen.len());
        for (i, g) in groessen.iter().enumerate() {
            if gesucht.contains(g) {
                continue;
            }
            let v = *komponente
                .groesse_index
                .get(g)
                .ok_or(StrukturFehler::intern())?;
            reihenfolge.push((formelziel.contains(&v), i, v));
        }
        reihenfolge.sort_unstable();
        let mut eingang: HashSet<GroesseId> = HashSet::new();
        for (_, i, v) in reihenfolge {
            let g = *groessen.get(i).ok_or(StrukturFehler::intern())?;
            if paarung.entnimm(v)? {
                eingang.insert(g);
            }
        }
        Ok(Punktrollen {
            rollen: groessen
                .into_iter()
                .map(|g| {
                    let rolle = if eingang.contains(&g) {
                        Punktrolle::Eingang
                    } else {
                        Punktrolle::Folge
                    };
                    (g, rolle)
                })
                .collect(),
        })
    }
}
