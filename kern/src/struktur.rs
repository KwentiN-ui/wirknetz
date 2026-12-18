//! Strukturanalyse: Zuordnung, Ringe, Ausschnitt.
//!
//! [`Struktur`] hält den zweiteiligen Graphen Gleichungs-Blöcke zu Größen als dünn
//! besetzte Nachbarschaft (CSR) in beide Richtungen. Sie wird einmal je Modell gebaut.
//!
//! Eine [`Frage`] (bekannt, gesucht) wird mit [`Struktur::pruefe`] geprüft:
//!
//! 1. **Zuordnung, zuerst lokal.** Ab den gesuchten Größen wächst ein Teilsystem über
//!    erweiternde Pfade. Jede offene Unbekannte sucht per Breitensuche durch das schon
//!    zugeordnete Teilsystem einen neuen Block; die Suche hält auf der ersten Stufe an,
//!    auf der überhaupt ein neuer Block erreichbar ist, und nimmt dort den mit den
//!    wenigsten neuen Unbekannten. In Ketten und Bäumen liest jede Größe so nur ihre
//!    eigenen Nachbarn, der Aufwand ist linear im Teilsystem und unabhängig vom Modell.
//! 2. **Genau, falls die lokale Suche in eine Sackgasse läuft.** Findet eine Unbekannte
//!    keinen Block mehr, wird nicht sofort "unbestimmt" gemeldet. Stattdessen wird auf der
//!    Zusammenhangskomponente der gesuchten Größen (über unbekannte Größen) eine größte
//!    Zuordnung bestimmt und nach Dulmage-Mendelsohn geprüft: Unbestimmt ist eine gesuchte
//!    Größe nur, wenn sie über abwechselnde Pfade von einer unzugeordneten Größe aus
//!    erreichbar ist. Alle anderen Alternativen sind damit ausgeschöpft.
//! 3. **Ringe.** Aus der Zuordnung folgt ein gerichteter Graph (Block braucht Block).
//!    Seine stark zusammenhängenden Teile (Tarjan, ohne Rekursion) sind die Ringe, die
//!    gemeinsam gelöst werden müssen; Tarjan liefert sie schon in Lösungsreihenfolge.
//! 4. **Ausschnitt.** Nur die Teile, von denen die gesuchten Größen abhängen.
//!
//! Grenze: Die lokale Wahl ist gierig und kann ein größeres Teilsystem als nötig bilden
//! (gültig bleibt es, der Ausschnitt wird danach beschnitten). Der genaue Weg kostet so
//! viel wie die Zusammenhangskomponente, im schlimmsten Fall das ganze Modell.

use crate::innen::Innen;
use std::collections::{HashMap, HashSet, VecDeque};
use std::error::Error;
use std::fmt;

use crate::ausdruck::Ausdruck;
use crate::fall::Faelle;
use crate::id::{AuswahlId, BlockId, GroesseId, Kennung, TypVec, ZusatzId};
use crate::kasten::Kastengroesse;
use crate::kennlinie::Kennlinie;
use crate::modell::{Block, Groesse, Inhalt, Modell, Punkt, StaerkePort, Wissensform};
use crate::zusatz::{Blockkennung, Blockname, ZusatzFehler, Zusatzblock, Zusatzinhalt};

mod erklaeren;
mod feld;

pub use erklaeren::{
    Fehlend, Punktrolle, Punktrollen, UeberbestimmteStelle, Ueberschuss, Vorschlag,
};
pub use feld::Verlaufsfehler;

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
        if let (Some(&a), Some(&b)) = (self.anfang.get(i), self.anfang.get(i + 1)) {
            self.daten.get(a..b).unwrap_or(&[])
        } else {
            &[]
        }
    }
}

/// Strukturgraph eines Modells: Gleichungs-Blöcke und ihre Größen.
///
/// Alle Blöcke außer Ungleichungen gehen ein, jede Wissensform: Ein Block bestimmt seine
/// zugeordnete Größe aus seinen anderen, ob mit Zahl (Gleichung, Fallblock, Kennlinie,
/// Stärke) oder nur der Richtung nach (Waage, Abhängigkeit). Ungleichungen legen keinen
/// Wert fest und bleiben in der Strukturanalyse unberücksichtigt. Von einem Fallblock gehen nur die Größen seiner Gleichungen in die
/// Nachbarschaft ein; Größen, die nur in seinen Bedingungen stehen, werden nie ihm
/// zugeordnet, gehören aber zum Ausschnitt.
#[derive(Debug, Clone)]
pub struct Struktur<'m> {
    modell: &'m Modell,
    groesse_zu_bloecken: Csr<GroesseId, BlockId>,
    block_zu_groessen: Csr<BlockId, GroesseId>,
    /// Je Fallblock die Größen, die nur in seinen Bedingungen stehen (nur nicht leere).
    nur_bedingung: HashMap<BlockId, Vec<GroesseId>>,
    /// Je Auswahl die Fallblöcke, deren Bedingungen sie mit `is` nennen.
    faelle_je_auswahl: HashMap<AuswahlId, Vec<BlockId>>,
}

/// Name einer Größe des Modells; bei fremder Kennung deren Kurzform.
fn name_oder_kurz(modell: &Modell, g: GroesseId) -> String {
    feld::freiheitsname(modell, g).unwrap_or_else(|| modell.name_oder_kennung(g))
}

impl<'m> Struktur<'m> {
    /// Baut den Strukturgraphen eines Modells. Aufwand linear in der Modellgröße.
    #[must_use]
    pub fn neu(modell: &'m Modell) -> Self {
        let mut paare_b: Vec<(BlockId, GroesseId)> = Vec::new();
        let mut nur_bedingung = HashMap::new();
        let mut faelle_je_auswahl: HashMap<AuswahlId, Vec<BlockId>> = HashMap::new();
        let mit_feldern = !modell.feldsystem().is_empty();
        let ports = |id: BlockId, block: &Block, eigene: Vec<GroesseId>| {
            if mit_feldern {
                feld::ports(modell, id, block, eigene, &|_| None)
            } else {
                eigene
            }
        };
        for (id, block) in modell.bloecke().iter() {
            // Im stationären Modell ruhen Blöcke mit Stellen- und Kennwerten.
            if modell.ruht(id) {
                continue;
            }
            match block.inhalt() {
                Inhalt::Gleichung { .. }
                | Inhalt::Kennlinie(_)
                | Inhalt::Katalogspalte { .. }
                | Inhalt::Staerke { .. }
                | Inhalt::Richtung { .. }
                | Inhalt::Abhaengigkeit { .. } => {
                    paare_b.extend(ports(id, block, block.ports()).into_iter().map(|g| (id, g)));
                }
                Inhalt::Faelle(faelle) => {
                    for a in faelle.auswahlen() {
                        faelle_je_auswahl.entry(a).or_default().push(id);
                    }
                    let eigene = ports(id, block, faelle.gleichungsgroessen());
                    paare_b.extend(eigene.into_iter().map(|g| (id, g)));
                    let nur = faelle.nur_in_bedingungen();
                    if !nur.is_empty() {
                        nur_bedingung.insert(id, nur);
                    }
                }
                Inhalt::Ungleichung { .. } => {}
            }
        }
        let paare_g: Vec<(GroesseId, BlockId)> = paare_b.iter().map(|&(b, g)| (g, b)).collect();
        let knoten = modell
            .feldsystem()
            .naechste_kennung()
            .max(modell.groessen().len());
        Self {
            modell,
            groesse_zu_bloecken: Csr::aus_paaren(knoten, &paare_g),
            block_zu_groessen: Csr::aus_paaren(modell.bloecke().len(), &paare_b),
            nur_bedingung,
            faelle_je_auswahl,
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

    /// Größen eines Gleichungs-Blocks, aufsteigend; leer für andere Blöcke. Für einen
    /// Fallblock die Größen seiner Gleichungen.
    #[must_use]
    pub fn groessen_von(&self, block: BlockId) -> &[GroesseId] {
        self.block_zu_groessen.nachbarn(block)
    }

    /// Größen, die nur in den Bedingungen eines Fallblocks stehen, aufsteigend; leer für
    /// andere Blöcke.
    #[must_use]
    pub fn nur_in_bedingungen(&self, block: BlockId) -> &[GroesseId] {
        self.nur_bedingung.get(&block).map_or(&[], Vec::as_slice)
    }

    /// Eine bekannte Spaltengröße eines Katalogs ist doppelt festgelegt: durch die Frage und
    /// durch die gewählte Zeile. Der Fehler nennt die Blöcke `Katalog (spalte)`.
    fn pruefe_katalogspalten(&self, frage: &Frage) -> Result<(), StrukturFehler> {
        let modell = self.modell;
        if modell.kataloge().is_empty() {
            return Ok(());
        }
        let bloecke: Vec<Blockname> = frage
            .bekannt
            .iter()
            .flat_map(|&g| self.bloecke_von(g))
            .filter(|&&b| {
                matches!(
                    modell.block(b).map(Block::inhalt),
                    Some(Inhalt::Katalogspalte { .. })
                )
            })
            .map(|&b| Blockname::Modell(modell.blockname_oder_kennung(b)))
            .collect();
        // Eine Spalte mit Formeln: Wählt die Frage die Zeile fest und ist ihre Zelle eine
        // Konstante, legt sie die bekannte Größe schon fest.
        let mut bloecke = bloecke;
        for &(tabelle, zeile) in &frage.feste_wahlen {
            for k in modell.kataloge().iter().filter(|k| k.auswahl() == tabelle) {
                for &(g, b) in k.spalten() {
                    if frage.bekannt.contains(&g)
                        && matches!(modell.block(b).map(Block::inhalt), Some(Inhalt::Faelle(_)))
                        && modell.zelle_ist_konstant(g, zeile) == Some(true)
                    {
                        bloecke.push(Blockname::Modell(modell.blockname_oder_kennung(b)));
                    }
                }
            }
        }
        if bloecke.is_empty() {
            Ok(())
        } else {
            Err(StrukturFehler::Ueberzaehlig { bloecke })
        }
    }

    /// Ordnet den Zielen Blöcke zu: erst lokal, in der Sackgasse genau. Mit `erklaere`
    /// nennt der Fehler, was den unbestimmten Zielen fehlt.
    fn ordne_zu<'s>(
        &self,
        frage: &Frage,
        sicht: &'s Sicht<'s, 'm>,
        bekannt: &'s HashSet<GroesseId>,
        ziele: &[GroesseId],
        erklaere: bool,
    ) -> Result<Zuordnung<'s, 'm>, StrukturFehler> {
        let mut lokal = Zuordnung::neu(sicht, bekannt);
        for &g in ziele {
            lokal.neue_unbekannte(g);
        }
        if lokal.ordne_zu()? {
            return Ok(lokal);
        }
        let bisher = lokal.besuchte_nachbarn;
        match Zuordnung::genau(sicht, bekannt, ziele, bisher)? {
            Genau::Bestimmt(zuordnung) => Ok(zuordnung),
            Genau::Unbestimmt {
                gesucht,
                frei,
                lage,
            } => {
                if let Some(fehler) = feld::unbestimmt(self.modell, &gesucht, &frei, &lage) {
                    return Err(StrukturFehler::Verlauf(Box::new(fehler)));
                }
                let fehlt = if erklaere {
                    erklaeren::fehlende(self, frage, &lage, &gesucht)?
                } else {
                    Vec::new()
                };
                let name = |g| name_oder_kurz(self.modell, g);
                Err(StrukturFehler::Unbestimmt {
                    gesucht: gesucht.into_iter().map(name).collect(),
                    frei: frei.into_iter().map(name).collect(),
                    fehlt,
                })
            }
        }
    }

    /// Eine Runde der Zuordnung: Teile, bekannte Größen im Ausschnitt und besuchte
    /// Nachbarn.
    fn runde(
        &self,
        frage: &Frage,
        sicht: &Sicht<'_, 'm>,
        bekannt: &HashSet<GroesseId>,
        ziele: &[GroesseId],
        erklaere: bool,
    ) -> Result<(Vec<Teil>, Vec<GroesseId>, usize), StrukturFehler> {
        let zuordnung = self.ordne_zu(frage, sicht, bekannt, ziele, erklaere)?;
        let ringe = self.ringe_von(frage, &zuordnung, erklaere)?;
        let (teile, bekannt_im_ausschnitt) = zuordnung.ausschnitt(&ringe, ziele)?;
        Ok((teile, bekannt_im_ausschnitt, zuordnung.besuchte_nachbarn))
    }

    /// Die Ringe der Zuordnung. Bleibt eine Größe nur in Bedingungen ohne Block, nennt der
    /// Fehler mit `erklaere` dieselbe Auskunft wie für eine gesuchte Größe.
    fn ringe_von(
        &self,
        frage: &Frage,
        zuordnung: &Zuordnung<'_, 'm>,
        erklaere: bool,
    ) -> Result<Vec<Vec<usize>>, StrukturFehler> {
        match zuordnung.ringe() {
            Err(StrukturFehler::Unbestimmt {
                gesucht,
                frei,
                fehlt,
            }) if erklaere => {
                let offen: Vec<GroesseId> = fehlt.iter().map(Fehlend::gesucht).collect();
                let fehlt = match Zuordnung::genau(zuordnung.sicht, zuordnung.bekannt, &offen, 0)? {
                    Genau::Unbestimmt { gesucht, lage, .. } => {
                        erklaeren::fehlende(self, frage, &lage, &gesucht)?
                    }
                    Genau::Bestimmt(_) => fehlt,
                };
                Err(StrukturFehler::Unbestimmt {
                    gesucht,
                    frei,
                    fehlt,
                })
            }
            andere => andere,
        }
    }

    /// Prüft eine Frage und bestimmt ihren Ausschnitt.
    ///
    /// Zusatz-Gleichungen der Frage gehen wie Gleichungen des Modells ein, ohne dass die
    /// Struktur neu gebaut wird. Zusatz-Ungleichungen gehen nur als genannte Nachweise ein.
    ///
    /// # Errors
    /// [`StrukturFehler`], wenn die Frage fremde Kennungen enthält, nichts sucht,
    /// eine gesuchte Größe zugleich bekannt ist, Größen unbestimmt bleiben oder
    /// Blöcke im Ausschnitt überzählig sind. [`StrukturFehler::Unbestimmt`] nennt je
    /// unbestimmter Größe geprüfte Vorschläge ([`Fehlend`]); sie werden nur im Fehlerfall
    /// gebaut.
    pub fn pruefe(&self, frage: &Frage) -> Result<GepruefteFrage<'m>, StrukturFehler> {
        self.pruefe_mit(frage, true)
    }

    /// Wie [`Struktur::pruefe`]; ohne `erklaere` bleibt [`StrukturFehler::Unbestimmt`] ohne
    /// Vorschläge. So prüft die Auskunft ihre eigenen Vorschläge, ohne sich selbst zu rufen.
    #[expect(
        clippy::too_many_lines,
        reason = "Ausschnitt, Verläufe und Zuordnung in einem Gang über die Frage"
    )]
    fn pruefe_mit(
        &self,
        frage: &Frage,
        erklaere: bool,
    ) -> Result<GepruefteFrage<'m>, StrukturFehler> {
        let modell = self.modell;
        let kennt = |g: GroesseId| modell.kennt(g);
        let name_oder_kennung = |g| name_oder_kurz(modell, g);
        let fremd = frage
            .bekannt
            .iter()
            .chain(&frage.gesucht)
            .chain(frage.zusatz.iter().flat_map(|(_, z)| z.ports()))
            .find(|&&g| !kennt(g));
        if let Some(&groesse) = fremd {
            return Err(StrukturFehler::FremdeKennung { groesse });
        }
        if frage.gesucht.is_empty() && frage.nachweise.is_empty() {
            return Err(StrukturFehler::NichtsGesucht);
        }
        let bekannt: HashSet<GroesseId> = frage.bekannt.iter().copied().collect();
        if let Some(&g) = frage.gesucht.iter().find(|g| bekannt.contains(g)) {
            return Err(StrukturFehler::GesuchtIstBekannt {
                name: name_oder_kennung(g),
            });
        }
        self.pruefe_katalogspalten(frage)?;
        // Ziele: gesuchte Größen und unbekannte Ports der Nachweise. Bekannte Ports der
        // Nachweise brauchen einen Wert am Ort. Ein gesuchter Verlauf bringt die freien
        // Werte und unbekannten Größen seiner Laufgröße mit.
        let mit_feldern = !modell.feldsystem().is_empty();
        // Feste Zeilen legen über Tabellenspalten auch die Zeilen innerer Tabellen fest.
        let feste_wahlen = modell.mit_abgeleiteten(&frage.feste_wahlen);
        let fest = |a: AuswahlId| feste_wahlen.iter().find(|(f, _)| *f == a).map(|(_, z)| *z);
        let (mut ziele, mut bedarf) = if mit_feldern {
            feld::ziele(modell, &bekannt, &frage.gesucht, &fest).map_err(StrukturFehler::Verlauf)?
        } else {
            (frage.gesucht.clone(), crate::feld::Feldbedarf::default())
        };
        let mut ist_ziel: HashSet<GroesseId> = ziele.iter().copied().collect();
        let mut bekannte_ports = Vec::new();
        let mut ist_bekannter_port: HashSet<GroesseId> = HashSet::new();
        for &block in &frage.nachweise {
            let mut ports = nachweis_ports(modell, &frage.zusatz, block)?;
            if mit_feldern {
                let hier = feld::bedarf_von_fest(modell, block, &fest);
                ports.extend(feld::bedarf_ziele(modell, &bekannt, &hier));
                ports.extend(
                    modell
                        .feldsystem()
                        .skalare_von(&hier)
                        .into_iter()
                        .filter(|g| bekannt.contains(g)),
                );
                bedarf.vereine(&hier);
                ports.retain(|g| modell.feldrolle(*g).is_none());
            }
            for g in ports {
                if bekannt.contains(&g) {
                    if ist_bekannter_port.insert(g) {
                        bekannte_ports.push(g);
                    }
                } else if ist_ziel.insert(g) {
                    ziele.push(g);
                }
            }
        }

        let mut sicht = Sicht::neu(self, &frage.zusatz, &feste_wahlen);
        let bedarf_der_ziele = bedarf.clone();
        let (mut teile, mut bekannt_im_ausschnitt, mut besuchte_nachbarn) =
            self.runde(frage, &sicht, &bekannt, &ziele, erklaere)?;
        if mit_feldern {
            // Ein Teilnetz rechnet der Löser in einem Plan. Verteilt die Zuordnung die
            // freien Werte seiner gebrauchten Stufen auf mehrere Teile, koppelt eine weitere
            // Runde die Bedingungen dieser Stufen (höchstens so oft, wie Stufen dazukommen).
            for _ in 0..=modell.feldsystem().netze().count() {
                bedarf = bedarf_der_ziele.clone();
                for block in teile.iter().flat_map(Teil::bloecke) {
                    bedarf.vereine(&feld::bedarf_von_fest(modell, block, &fest));
                }
                if !feld::verteilt(modell, &bedarf, &teile) {
                    break;
                }
                sicht.koppeln(&bedarf);
                let runde = self.runde(frage, &sicht, &bekannt, &ziele, erklaere)?;
                teile = runde.0;
                bekannt_im_ausschnitt = runde.1;
                besuchte_nachbarn += runde.2;
            }
            feld::pruefe_systeme(modell, &bedarf).map_err(StrukturFehler::Verlauf)?;
            // Bekannte Größen der Feldblöcke und Grenzen braucht der Verlauf am Ort.
            let schon: HashSet<GroesseId> = bekannt_im_ausschnitt.iter().copied().collect();
            let mut dazu: Vec<GroesseId> = modell
                .feldsystem()
                .skalare_von(&bedarf)
                .into_iter()
                .filter(|g| bekannt.contains(g) && !schon.contains(g))
                .collect();
            dazu.sort_unstable();
            dazu.dedup();
            bekannt_im_ausschnitt.extend(dazu);
        }
        // Unbekannte Größen in Bedingungen von Fallblöcken werden Ziele, damit ihre Vergleiche
        // Grenzabstände über die bekannten Größen haben.
        for block in teile.iter().flat_map(Teil::bloecke) {
            for g in sicht.bedingungsgroessen(block) {
                if !bekannt.contains(&g) && ist_ziel.insert(g) {
                    ziele.push(g);
                }
            }
        }
        let schon: HashSet<GroesseId> = bekannt_im_ausschnitt.iter().copied().collect();
        bekannt_im_ausschnitt.extend(bekannte_ports.into_iter().filter(|g| !schon.contains(g)));

        let ueberzaehlig = ueberzaehlige(&sicht, &teile, &bekannt);
        if !ueberzaehlig.is_empty() {
            return Err(StrukturFehler::Ueberzaehlig {
                bloecke: ueberzaehlig
                    .into_iter()
                    .map(|b| blockname(modell, &frage.zusatz, b))
                    .collect(),
            });
        }
        let ungenutzt = ungenutzte_zusatzbloecke(frage, &teile);
        let beschneidende =
            sicht.beschneidende(&feste_wahlen, &teile, &bekannt_im_ausschnitt, &bedarf);
        Ok(GepruefteFrage {
            modell,
            bekannt: frage.bekannt.clone(),
            gesucht: frage.gesucht.clone(),
            nachweise: frage.nachweise.clone(),
            zusatz: frage.zusatz.clone(),
            bezug: frage.bezug.clone(),
            feste_wahlen,
            streuung: frage.streuung.clone(),
            feste_tabellen: frage.feste_tabellen.clone(),
            beschneidende,
            ungenutzt,
            ziele,
            teile,
            bekannt_im_ausschnitt,
            besuchte_nachbarn,
            bedarf,
        })
    }
}

/// Zusatzblöcke, die weder im Ausschnitt liegen noch als Nachweis genannt sind.
fn ungenutzte_zusatzbloecke(frage: &Frage, teile: &[Teil]) -> Vec<ZusatzId> {
    let im_ausschnitt: HashSet<Blockkennung> = teile.iter().flat_map(Teil::bloecke).collect();
    let genannt: HashSet<Blockkennung> = frage.nachweise.iter().copied().collect();
    frage
        .zusatz
        .ids()
        .filter(|&z| {
            let b = Blockkennung::Zusatz(z);
            !im_ausschnitt.contains(&b) && !genannt.contains(&b)
        })
        .collect()
}

/// Ports eines Nachweises; prüft, dass der Block eine Ungleichung ist.
fn nachweis_ports(
    modell: &Modell,
    zusatz: &TypVec<ZusatzId, Zusatzblock>,
    block: Blockkennung,
) -> Result<Vec<GroesseId>, StrukturFehler> {
    match block {
        Blockkennung::Modell(b) => {
            let eintrag = modell
                .block(b)
                .ok_or(StrukturFehler::FremderBlock { block: b })?;
            match eintrag.inhalt() {
                Inhalt::Ungleichung { .. } => Ok(eintrag.ports()),
                Inhalt::Gleichung { .. }
                | Inhalt::Abhaengigkeit { .. }
                | Inhalt::Richtung { .. }
                | Inhalt::Staerke { .. }
                | Inhalt::Faelle(_)
                | Inhalt::Kennlinie(_)
                | Inhalt::Katalogspalte { .. } => Err(StrukturFehler::KeineUngleichung {
                    block: Blockname::Modell(eintrag.name().to_owned()),
                }),
            }
        }
        Blockkennung::Zusatz(z) => {
            let eintrag = zusatz
                .get(z)
                .ok_or(StrukturFehler::FremderZusatzblock { zusatz: z })?;
            match eintrag.inhalt() {
                Zusatzinhalt::Ungleichung { .. } => Ok(eintrag.ports().to_vec()),
                Zusatzinhalt::Gleichung { .. }
                | Zusatzinhalt::Faelle(_)
                | Zusatzinhalt::Kennlinie(_)
                | Zusatzinhalt::Abhaengigkeit { .. }
                | Zusatzinhalt::Richtung { .. }
                | Zusatzinhalt::Staerke { .. } => Err(StrukturFehler::KeineUngleichung {
                    block: Blockname::Zusatz(eintrag.name().to_owned()),
                }),
            }
        }
    }
}

/// Name eines Blocks der Frage für Meldungen; bei fremder Kennung deren Kurzform.
fn blockname(
    modell: &Modell,
    zusatz: &TypVec<ZusatzId, Zusatzblock>,
    block: Blockkennung,
) -> Blockname {
    match block {
        Blockkennung::Modell(b) => Blockname::Modell(modell.blockname_oder_kennung(b)),
        Blockkennung::Zusatz(z) => Blockname::Zusatz(
            zusatz
                .get(z)
                .map_or_else(|| format!("{z:?}"), |b| b.name().to_owned()),
        ),
    }
}

/// Größen in den Bedingungen eines Fallblocks der Frage; leer für andere Blöcke.
fn bedingungsgroessen(
    modell: &Modell,
    zusatz: &TypVec<ZusatzId, Zusatzblock>,
    block: Blockkennung,
) -> Vec<GroesseId> {
    match block {
        Blockkennung::Modell(b) => match modell.block(b).map(Block::inhalt) {
            Some(Inhalt::Faelle(faelle)) => faelle.bedingungsgroessen(),
            Some(
                Inhalt::Gleichung { .. }
                | Inhalt::Ungleichung { .. }
                | Inhalt::Abhaengigkeit { .. }
                | Inhalt::Richtung { .. }
                | Inhalt::Staerke { .. }
                | Inhalt::Kennlinie(_)
                | Inhalt::Katalogspalte { .. },
            )
            | None => Vec::new(),
        },
        Blockkennung::Zusatz(z) => match zusatz.get(z).map(Zusatzblock::inhalt) {
            Some(Zusatzinhalt::Faelle(faelle)) => faelle.bedingungsgroessen(),
            Some(
                Zusatzinhalt::Gleichung { .. }
                | Zusatzinhalt::Ungleichung { .. }
                | Zusatzinhalt::Kennlinie(_)
                | Zusatzinhalt::Abhaengigkeit { .. }
                | Zusatzinhalt::Richtung { .. }
                | Zusatzinhalt::Staerke { .. },
            )
            | None => Vec::new(),
        },
    }
}

/// Auswahlen in den Bedingungen eines Fallblocks der Frage; leer für andere Blöcke.
fn auswahlen_des_blocks(
    modell: &Modell,
    zusatz: &TypVec<ZusatzId, Zusatzblock>,
    block: Blockkennung,
) -> Vec<AuswahlId> {
    match block {
        Blockkennung::Modell(b) => match modell.block(b).map(Block::inhalt) {
            Some(Inhalt::Faelle(faelle)) => faelle.auswahlen(),
            _ => Vec::new(),
        },
        Blockkennung::Zusatz(z) => match zusatz.get(z).map(Zusatzblock::inhalt) {
            Some(Zusatzinhalt::Faelle(faelle)) => faelle.auswahlen(),
            _ => Vec::new(),
        },
    }
}

/// Überzählige Blöcke außerhalb des Ausschnitts.
///
/// Ausgehend von den im Ausschnitt bestimmten Größen und den Zusatz-Gleichungen wird
/// weitergeschlossen: Ein Block mit genau einer noch freien Größe legt diese fest, ein
/// Block ohne freie Größe legt bereits Festgelegtes erneut fest und ist überzählig.
/// Gelesen wird nur, was aus dem Ausschnitt und den Zusatzblöcken folgt; Blöcke mit zwei
/// oder mehr freien Größen beenden die Suche.
fn ueberzaehlige(
    sicht: &Sicht<'_, '_>,
    teile: &[Teil],
    bekannt: &HashSet<GroesseId>,
) -> Vec<Blockkennung> {
    let im_ausschnitt: HashSet<Blockkennung> = teile.iter().flat_map(Teil::bloecke).collect();
    let mut bestimmt: HashSet<GroesseId> = teile.iter().flat_map(Teil::groessen).collect();
    let mut erledigt: HashSet<Blockkennung> = HashSet::new();
    let mut schlange: VecDeque<Blockkennung> = bestimmt
        .iter()
        .flat_map(|&g| sicht.bloecke_von(g))
        .chain(sicht.zusatz_gleichungen())
        .collect();
    let mut gefunden = Vec::new();
    while let Some(block) = schlange.pop_front() {
        if im_ausschnitt.contains(&block) || erledigt.contains(&block) {
            continue;
        }
        let mut frei = sicht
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
                schlange.extend(sicht.bloecke_von(g));
            }
            (Some(_), Some(_)) => {}
        }
    }
    gefunden.sort_unstable();
    gefunden
}

/// Die Struktur des Modells mit den Zusatz-Gleichungen einer Frage als dünne Schicht
/// darüber. Kostet so viel wie die Zusatzblöcke, die Struktur wird nicht kopiert.
struct Sicht<'s, 'm> {
    struktur: &'s Struktur<'m>,
    zusatz: &'s TypVec<ZusatzId, Zusatzblock>,
    /// Zusatz-Gleichungen je Größe.
    zusatz_von: HashMap<GroesseId, Vec<ZusatzId>>,
    /// Je Zusatz-Fallblock die Größen nur in Bedingungen (nur nicht leere).
    zusatz_bedingung: HashMap<ZusatzId, Vec<GroesseId>>,
    /// Fallblöcke, von denen bei den festen Wahlen nur einige Fälle gelten können.
    beschnitten: HashMap<Blockkennung, Beschnitten>,
    /// Blöcke mit Bezug, die alle freien Werte der Stufen eines Teilnetzes sehen, die die
    /// Frage braucht ([`Sicht::koppeln`]): ihre Größen mit diesen freien Werten.
    kopplung: HashMap<BlockId, Vec<GroesseId>>,
    /// Je freiem Wert die Blöcke, die ihn nur über die Kopplung sehen.
    kopplung_von: HashMap<GroesseId, Vec<BlockId>>,
    /// Die fest gewählten Zeilen: Sie beschneiden, was ein Block an Verläufen braucht.
    fest: Vec<(AuswahlId, usize)>,
}

/// Ein Fallblock, eingeschränkt auf die Fälle, die bei den festen Wahlen gelten können.
#[derive(Debug)]
struct Beschnitten {
    /// Paarbare Größen dieser Fälle.
    paarbar: Vec<GroesseId>,
    /// Größen nur in Bedingungen dieser Fälle.
    nur_bedingung: Vec<GroesseId>,
    /// Alle Größen in Bedingungen dieser Fälle.
    bedingung: Vec<GroesseId>,
}

impl Beschnitten {
    fn aus<E>(
        faelle: &Faelle,
        fest: &E,
        ports: impl FnOnce(Vec<GroesseId>) -> Vec<GroesseId>,
    ) -> Option<Self>
    where
        E: Fn(AuswahlId) -> Option<usize>,
    {
        let nummern = faelle.moegliche(fest)?;
        let (gleichung, nur_bedingung) = faelle.groessen_der_faelle(&nummern);
        let mut bedingung: Vec<GroesseId> = nummern
            .iter()
            .filter_map(|&n| faelle.fall(n))
            .flat_map(|f| f.bedingung().vergleiche())
            .flat_map(|v| v.links.groessen().into_iter().chain(v.rechts.groessen()))
            .collect();
        bedingung.sort_unstable();
        bedingung.dedup();
        Some(Self {
            paarbar: ports(gleichung),
            nur_bedingung,
            bedingung,
        })
    }
}

impl<'s, 'm> Sicht<'s, 'm> {
    fn neu(
        struktur: &'s Struktur<'m>,
        zusatz: &'s TypVec<ZusatzId, Zusatzblock>,
        feste_wahlen: &[(AuswahlId, usize)],
    ) -> Self {
        let mut zusatz_von: HashMap<GroesseId, Vec<ZusatzId>> = HashMap::new();
        let mut zusatz_bedingung = HashMap::new();
        let mut beschnitten = HashMap::new();
        let fest = |a: AuswahlId| feste_wahlen.iter().find(|(f, _)| *f == a).map(|(_, z)| *z);
        for (id, block) in zusatz.iter() {
            if let Zusatzinhalt::Faelle(faelle) = block.inhalt() {
                let nur = faelle.nur_in_bedingungen();
                if !nur.is_empty() {
                    zusatz_bedingung.insert(id, nur);
                }
                if let Some(b) = Beschnitten::aus(faelle, &fest, |g| g) {
                    beschnitten.insert(Blockkennung::Zusatz(id), b);
                }
            }
            if block.ist_gleichung() {
                for &g in block.paarbare_ports() {
                    zusatz_von.entry(g).or_default().push(id);
                }
            }
        }
        // Nur die Fallblöcke, die eine fest gewählte Auswahl nennen: Aufwand wie diese.
        let modell = struktur.modell;
        let mit_feldern = !modell.feldsystem().is_empty();
        for (auswahl, _) in feste_wahlen {
            for &id in struktur
                .faelle_je_auswahl
                .get(auswahl)
                .into_iter()
                .flatten()
            {
                let kennung = Blockkennung::Modell(id);
                if beschnitten.contains_key(&kennung) {
                    continue;
                }
                let Some(block) = modell.block(id) else {
                    continue;
                };
                let Inhalt::Faelle(faelle) = block.inhalt() else {
                    continue;
                };
                let ports = |eigene: Vec<GroesseId>| {
                    if mit_feldern {
                        feld::ports(modell, id, block, eigene, &fest)
                    } else {
                        eigene
                    }
                };
                if let Some(b) = Beschnitten::aus(faelle, &fest, ports) {
                    beschnitten.insert(kennung, b);
                }
            }
        }
        // Ein Block, der Verläufe liest, nennt bei fester Wahl nur die freien Werte und
        // Größen der Stufen, die seine möglichen Fälle brauchen.
        if mit_feldern && !feste_wahlen.is_empty() {
            for id in modell.feldsystem().bezug_bloecke() {
                let kennung = Blockkennung::Modell(id);
                let Some(block) = modell.block(id) else {
                    continue;
                };
                if beschnitten.contains_key(&kennung)
                    || !matches!(
                        block.inhalt(),
                        Inhalt::Gleichung { .. }
                            | Inhalt::Kennlinie(_)
                            | Inhalt::Katalogspalte { .. }
                            | Inhalt::Staerke { .. }
                            | Inhalt::Richtung { .. }
                            | Inhalt::Abhaengigkeit { .. }
                    )
                {
                    continue;
                }
                let enger = feld::ports(modell, id, block, block.ports(), &fest);
                if enger != struktur.groessen_von(id) {
                    beschnitten.insert(
                        kennung,
                        Beschnitten {
                            paarbar: enger,
                            nur_bedingung: Vec::new(),
                            bedingung: Vec::new(),
                        },
                    );
                }
            }
        }
        Self {
            struktur,
            zusatz,
            zusatz_von,
            zusatz_bedingung,
            beschnitten,
            kopplung: HashMap::new(),
            kopplung_von: HashMap::new(),
            fest: feste_wahlen.to_vec(),
        }
    }

    /// Koppelt die Bedingungen je Teilnetz: Jeder Block mit Bezug, dessen Verläufe in den
    /// gebrauchten Stufen eines Teilnetzes liegen, hängt von allen freien Werten dieser
    /// Stufen ab. Der Löser rechnet ein Teilnetz in einem Plan; so legt ein Teil alle
    /// seine freien Werte zusammen fest (wie vor den Stufen je Laufgröße), und die Stufen,
    /// die die Frage nicht braucht, bleiben draußen.
    fn koppeln(&mut self, bedarf: &crate::feld::Feldbedarf) {
        let system = self.struktur.modell.feldsystem();
        for (netz, hier) in bedarf.netze() {
            let Some(netzsystem) = system.netz(netz) else {
                continue;
            };
            let freie = system.freiheiten_in(netz, hier);
            if freie.len() < 2 {
                continue;
            }
            for &b in netzsystem.bezuege() {
                let fest = |a: AuswahlId| self.fest.iter().find(|(f, _)| *f == a).map(|(_, z)| *z);
                let liest =
                    feld::bedarf_von_fest(self.struktur.modell, Blockkennung::Modell(b), &fest);
                let drin = liest
                    .netze()
                    .filter(|(n, _)| *n == netz)
                    .all(|(_, st)| st.is_subset(hier));
                if !drin {
                    continue;
                }
                let eintrag = self.kopplung.entry(b).or_insert_with(|| {
                    self.beschnitten.get(&Blockkennung::Modell(b)).map_or_else(
                        || self.struktur.groessen_von(b).to_vec(),
                        |e| e.paarbar.clone(),
                    )
                });
                let schon: HashSet<GroesseId> = eintrag.iter().copied().collect();
                for &f in &freie {
                    if !schon.contains(&f) {
                        eintrag.push(f);
                        self.kopplung_von.entry(f).or_default().push(b);
                    }
                }
                eintrag.sort_unstable();
            }
        }
    }

    /// Gleichungs-Blöcke, in denen die Größe vorkommt: die des Modells, dann Zusatzblöcke.
    /// Ein beschnittener Fallblock nur, wenn die Größe in einem seiner möglichen Fälle steht.
    fn bloecke_von(&self, groesse: GroesseId) -> impl Iterator<Item = Blockkennung> + '_ {
        self.struktur
            .bloecke_von(groesse)
            .iter()
            .map(|&b| Blockkennung::Modell(b))
            .chain(
                self.zusatz_von
                    .get(&groesse)
                    .into_iter()
                    .flatten()
                    .map(|&z| Blockkennung::Zusatz(z)),
            )
            .filter(move |b| {
                self.beschnitten.is_empty()
                    || self
                        .beschnitten
                        .get(b)
                        .is_none_or(|e| e.paarbar.binary_search(&groesse).is_ok())
            })
            .chain(
                self.kopplung_von
                    .get(&groesse)
                    .into_iter()
                    .flatten()
                    .map(|&b| Blockkennung::Modell(b)),
            )
    }

    /// Paarbare Größen eines Gleichungs-Blocks; leer für andere Blöcke.
    fn groessen_von(&self, block: Blockkennung) -> &[GroesseId] {
        if let Blockkennung::Modell(b) = block
            && let Some(gekoppelt) = self.kopplung.get(&b)
        {
            return gekoppelt;
        }
        if let Some(b) = self.beschnitten.get(&block) {
            return &b.paarbar;
        }
        match block {
            Blockkennung::Modell(b) => self.struktur.groessen_von(b),
            Blockkennung::Zusatz(z) => match self.zusatz.get(z) {
                Some(eintrag) if eintrag.ist_gleichung() => eintrag.paarbare_ports(),
                Some(_) | None => &[],
            },
        }
    }

    /// Größen, die nur in den Bedingungen eines Fallblocks stehen: Sie brauchen einen Wert,
    /// werden aber nie diesem Block zugeordnet. Leer für andere Blöcke.
    fn nur_bedingung(&self, block: Blockkennung) -> &[GroesseId] {
        if let Some(b) = self.beschnitten.get(&block) {
            return &b.nur_bedingung;
        }
        match block {
            Blockkennung::Modell(b) => self.struktur.nur_in_bedingungen(b),
            Blockkennung::Zusatz(z) => self.zusatz_bedingung.get(&z).map_or(&[], Vec::as_slice),
        }
    }

    /// Alle Größen in Bedingungen eines Fallblocks der Frage; leer für andere Blöcke.
    fn bedingungsgroessen(&self, block: Blockkennung) -> Vec<GroesseId> {
        match self.beschnitten.get(&block) {
            Some(b) => b.bedingung.clone(),
            None => bedingungsgroessen(self.struktur.modell, self.zusatz, block),
        }
    }

    /// Die fest gewählten Auswahlen, die Fälle eines Blocks ausschließen, der im Ausschnitt
    /// liegt oder mit einer anderen Zeile eine seiner Größen nennt, aufsteigend.
    fn beschneidende(
        &self,
        feste_wahlen: &[(AuswahlId, usize)],
        teile: &[Teil],
        bekannt_im_ausschnitt: &[GroesseId],
        bedarf: &crate::feld::Feldbedarf,
    ) -> Vec<AuswahlId> {
        if self.beschnitten.is_empty() {
            return Vec::new();
        }
        let mut bloecke: HashSet<Blockkennung> = teile.iter().flat_map(Teil::bloecke).collect();
        // Auch die Feldblöcke der gebrauchten Stufen: Eine andere Zeile ändert, welche
        // Stufen die Frage braucht.
        let system = self.struktur.modell.feldsystem();
        for (netz, stufen) in bedarf.netze() {
            if let Some(ausschnitt) = system.ausschnitt(netz, stufen) {
                bloecke.extend(
                    ausschnitt
                        .feldbloecke()
                        .iter()
                        .map(|&b| Blockkennung::Modell(b)),
                );
            }
        }
        let groessen: HashSet<GroesseId> = teile
            .iter()
            .flat_map(Teil::groessen)
            .chain(bekannt_im_ausschnitt.iter().copied())
            .collect();
        let alle_groessen = |b: Blockkennung| -> Vec<GroesseId> {
            match b {
                Blockkennung::Modell(m) => {
                    let mut alle = self.struktur.groessen_von(m).to_vec();
                    alle.extend(self.struktur.nur_in_bedingungen(m));
                    alle
                }
                Blockkennung::Zusatz(z) => self
                    .zusatz
                    .get(z)
                    .map(|e| e.ports().to_vec())
                    .unwrap_or_default(),
            }
        };
        let mut auswahlen: Vec<AuswahlId> = self
            .beschnitten
            .keys()
            .filter(|&&b| {
                bloecke.contains(&b) || alle_groessen(b).iter().any(|g| groessen.contains(g))
            })
            .flat_map(|&b| auswahlen_des_blocks(self.struktur.modell, self.zusatz, b))
            .filter(|a| feste_wahlen.iter().any(|(f, _)| f == a))
            .collect();
        auswahlen.sort_unstable();
        auswahlen.dedup();
        auswahlen
    }

    /// Alle Größen, von denen ein Block abhängt: paarbare und nur in Bedingungen.
    fn abhaengig_von(&self, block: Blockkennung) -> impl Iterator<Item = GroesseId> + '_ {
        self.groessen_von(block)
            .iter()
            .chain(self.nur_bedingung(block))
            .copied()
    }

    /// Alle Zusatz-Gleichungen.
    fn zusatz_gleichungen(&self) -> impl Iterator<Item = Blockkennung> + '_ {
        self.zusatz
            .iter()
            .filter(|(_, b)| b.ist_gleichung())
            .map(|(z, _)| Blockkennung::Zusatz(z))
    }
}

/// Eine ungeprüfte Frage: welche Größen bekannt und welche gesucht sind, dazu
/// Zusatzblöcke, die nur für diese Frage gelten, und Ungleichungen (des Modells oder
/// Zusatzblöcke), die als Nachweise ausgewertet werden sollen.
#[derive(Debug, Clone, PartialEq)]
pub struct Frage {
    bekannt: Vec<GroesseId>,
    gesucht: Vec<GroesseId>,
    nachweise: Vec<Blockkennung>,
    zusatz: TypVec<ZusatzId, Zusatzblock>,
    bezug: Option<Punkt>,
    /// Feste Wahlen: Fälle, die mit ihnen nicht gelten können, gehören nicht zur Frage.
    feste_wahlen: Vec<(AuswahlId, usize)>,
    /// Bekannte Größen, die um ihren Wert streuen (`uncertain` in der Frage), mit der
    /// Spanne, in der der wahre Wert liegen kann.
    streuung: Vec<Kastengroesse>,
    /// Tabellen, deren Zellstreuung die Frage abschaltet (`fixed Werkstoff`).
    feste_tabellen: Vec<AuswahlId>,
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
            nachweise: Vec::new(),
            zusatz: TypVec::neu(),
            bezug: None,
            feste_wahlen: Vec::new(),
            streuung: Vec::new(),
            feste_tabellen: Vec::new(),
        }
    }

    /// Dieselbe Frage über eine Spanne der geteilten Laufgröße (`span Time = 0..t_end`,
    /// K9 A3), zu stellen an [`Modell::zeitlich`]: Grenzen mit Zahl werden bekannt und
    /// bekommen ihren Wert in `belegung`, Grenzen mit Formel kommen als Zusatzblöcke
    /// hinter die vorhandenen.
    ///
    /// # Errors
    /// [`ZusatzFehler::Doppelt`], wenn ein Zusatzblock schon so heißt,
    /// [`ZusatzFehler::ZuViele`], wenn die Kennungen nicht reichen.
    pub fn mit_spanne(
        mut self,
        spanne: &crate::Zeitspanne,
        belegung: &mut crate::Belegung,
    ) -> Result<Self, ZusatzFehler> {
        for &(g, wert) in spanne.werte() {
            if !self.bekannt.contains(&g) {
                self.bekannt.push(g);
            }
            belegung.setze(g, wert);
        }
        for block in spanne.zusatzbloecke() {
            if self.zusatz.iter().any(|(_, b)| b.name() == block.name()) {
                return Err(ZusatzFehler::Doppelt {
                    name: block.name().to_owned(),
                });
            }
            self.zusatz
                .anhaengen(block.clone())
                .ok_or(ZusatzFehler::ZuViele)?;
        }
        Ok(self)
    }

    /// Dieselbe Frage mit diesen streuenden Größen; ersetzt frühere. Je Größe gilt die
    /// erste Spanne. Die Antwort selbst rechnet am Wert der Frage; die Spannen nutzt
    /// [`crate::Unsichere::der_frage`] für das Unschärfe-Band.
    #[must_use]
    pub fn mit_streuung(mut self, streuung: impl IntoIterator<Item = Kastengroesse>) -> Self {
        let mut gesehen = HashSet::new();
        self.streuung = streuung
            .into_iter()
            .filter(|k| gesehen.insert(k.groesse()))
            .collect();
        self
    }

    /// Die streuenden Größen der Frage mit ihren Spannen.
    #[must_use]
    pub fn streuung(&self) -> &[Kastengroesse] {
        &self.streuung
    }

    /// Dieselbe Frage, in der die Zellen dieser Tabellen nicht streuen (`fixed Tabelle`):
    /// Sie rechnet mit den Nennwerten der gewählten Zeile.
    #[must_use]
    pub fn mit_festen_tabellen(mut self, tabellen: impl IntoIterator<Item = AuswahlId>) -> Self {
        let mut gesehen = HashSet::new();
        self.feste_tabellen = tabellen
            .into_iter()
            .filter(|t| gesehen.insert(*t))
            .collect();
        self
    }

    /// Dieselbe Frage mit festen Wahlen; ersetzt frühere. Ein Fall, dessen Bedingung eine
    /// andere Zeile einer fest gewählten Auswahl nennt, gehört dann nicht zur Frage, ebenso
    /// alles, was nur er braucht (etwa eine Skizze, deren Ergebnis nur in ihm steht). Ihre
    /// Größen braucht die Frage dann nicht zu kennen. Die Belegung am Ort muss dieselben
    /// Zeilen wählen; für eine andere Zeile prüft [`GepruefteFrage::mit_wahl`] neu.
    #[must_use]
    pub fn mit_festen_wahlen(
        mut self,
        wahlen: impl IntoIterator<Item = (AuswahlId, usize)>,
    ) -> Self {
        let mut wahlen: Vec<(AuswahlId, usize)> = wahlen.into_iter().collect();
        wahlen.sort_unstable();
        wahlen.dedup_by_key(|(a, _)| *a);
        self.feste_wahlen = wahlen;
        self
    }

    /// Die festen Wahlen der Frage, nach Auswahl aufsteigend.
    #[must_use]
    pub fn feste_wahlen(&self) -> &[(AuswahlId, usize)] {
        &self.feste_wahlen
    }

    /// Dieselbe Frage, die dazu diese Größen sucht. Doppelte werden entfernt.
    #[must_use]
    pub fn sucht_auch(mut self, gesucht: &[GroesseId]) -> Self {
        for &g in gesucht {
            if !self.gesucht.contains(&g) {
                self.gesucht.push(g);
            }
        }
        self
    }

    /// Dieselbe Frage mit dem Punkt, von dem sie ausgeht. Er ist der Bezug der
    /// Stärke-Blöcke: Ein Block `scaling Π x_i^e_i` hält das Produkt der Potenzen auf dem
    /// Wert, den es an diesem Punkt hat. Ersetzt einen früheren Bezug.
    #[must_use]
    pub fn mit_bezug(mut self, punkt: &Punkt) -> Self {
        self.bezug = Some(punkt.clone());
        self
    }

    /// Der Punkt, von dem die Frage ausgeht, falls angegeben.
    #[must_use]
    pub fn bezug(&self) -> Option<&Punkt> {
        self.bezug.as_ref()
    }

    /// Dieselbe Frage mit diesen Zusatzblöcken, die ersten bekommen die ersten Kennungen.
    /// Ersetzt frühere Zusatzblöcke; Nachweise auf Zusatzblöcke werden dabei verworfen.
    ///
    /// # Errors
    /// [`ZusatzFehler::Doppelt`], wenn zwei Zusatzblöcke denselben Namen tragen,
    /// [`ZusatzFehler::ZuViele`], wenn die Kennungen nicht reichen.
    pub fn mit_zusatzbloecken(mut self, bloecke: Vec<Zusatzblock>) -> Result<Self, ZusatzFehler> {
        let mut namen = HashSet::new();
        let mut zusatz = TypVec::neu();
        for block in bloecke {
            if !namen.insert(block.name().to_owned()) {
                return Err(ZusatzFehler::Doppelt {
                    name: block.name().to_owned(),
                });
            }
            zusatz.anhaengen(block).ok_or(ZusatzFehler::ZuViele)?;
        }
        self.zusatz = zusatz;
        self.nachweise.retain(|b| match b {
            Blockkennung::Modell(_) => true,
            Blockkennung::Zusatz(_) => false,
        });
        Ok(self)
    }

    /// Dieselbe Frage mit diesen Ungleichungen als Nachweisen. Doppelte werden entfernt.
    /// Ihre unbekannten Ports werden bei der Prüfung wie gesuchte Größen behandelt, damit
    /// sie im Ausschnitt liegen.
    #[must_use]
    pub fn mit_nachweisen<B: Into<Blockkennung>>(mut self, nachweise: Vec<B>) -> Self {
        let mut gesehen = HashSet::new();
        self.nachweise = nachweise
            .into_iter()
            .map(Into::into)
            .filter(|b| gesehen.insert(*b))
            .collect();
        self
    }

    /// Wie [`Frage::mit_nachweisen`], Blöcke per Name: zuerst Blöcke des Modells, dann
    /// Zusatzblöcke dieser Frage. Zusatzblöcke müssen also vorher gesetzt sein.
    ///
    /// # Errors
    /// [`StrukturFehler::UnbekannterBlock`], wenn ein Name weder im Modell noch unter den
    /// Zusatzblöcken ist.
    pub fn mit_nachweisen_aus_namen(
        self,
        modell: &Modell,
        namen: &[&str],
    ) -> Result<Self, StrukturFehler> {
        let ids = namen
            .iter()
            .map(|n| {
                modell
                    .block_id(n)
                    .map(Blockkennung::Modell)
                    .or_else(|| self.zusatz_id(n).map(Blockkennung::Zusatz))
                    .ok_or_else(|| StrukturFehler::UnbekannterBlock {
                        name: (*n).to_owned(),
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(self.mit_nachweisen(ids))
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

    /// Ungleichungen, die als Nachweise ausgewertet werden.
    #[must_use]
    pub fn nachweise(&self) -> &[Blockkennung] {
        &self.nachweise
    }

    /// Zusatzblöcke der Frage.
    #[must_use]
    pub fn zusatzbloecke(&self) -> &TypVec<ZusatzId, Zusatzblock> {
        &self.zusatz
    }

    /// Kennung des Zusatzblocks mit diesem Namen. Der Name wird gefaltet wie beim Anlegen
    /// ([`crate::ausdruck::gefaltet`]).
    #[must_use]
    pub fn zusatz_id(&self, name: &str) -> Option<ZusatzId> {
        let name = crate::ausdruck::gefaltet(name);
        self.zusatz
            .iter()
            .find(|(_, b)| b.name() == name)
            .map(|(z, _)| z)
    }
}

/// Ein Teil des Ausschnitts: Blöcke, die gemeinsam gelöst werden, jeder einer Größe zugeordnet.
///
/// Ein Teil mit mehr als einem Block ist ein Ring.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Teil {
    paare: Vec<(Blockkennung, GroesseId)>,
}

impl Teil {
    /// Paare aus Block und zugeordneter Größe.
    #[must_use]
    pub fn paare(&self) -> &[(Blockkennung, GroesseId)] {
        &self.paare
    }

    /// Blöcke des Teils.
    pub fn bloecke(&self) -> impl Iterator<Item = Blockkennung> + '_ {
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

/// Die beiden Seiten eines Blocks der Frage.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Seiten<'a> {
    /// `links = rechts`.
    Gleichung(&'a Ausdruck, &'a Ausdruck),
    /// `links <= rechts`.
    Ungleichung(&'a Ausdruck, &'a Ausdruck),
    /// Ein Fallblock.
    Faelle(&'a Faelle),
    /// Eine Kennlinie.
    Kennlinie(&'a Kennlinie),
    /// Ein Stärke-Block: Größen mit Exponenten, bezogen auf den Punkt der Frage.
    Staerke(&'a [StaerkePort]),
    /// Eine Katalogspalte: `quantity` ist der Wert der gewählten Zeile.
    Katalogspalte {
        /// Die Auswahl.
        auswahl: AuswahlId,
        /// Die Spaltengröße.
        groesse: GroesseId,
        /// Wert je Zeile.
        werte: &'a [f64],
    },
    /// Ein Block des Modells ohne Seiten (Abhängigkeit, Waage).
    Keine,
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
    nachweise: Vec<Blockkennung>,
    zusatz: TypVec<ZusatzId, Zusatzblock>,
    bezug: Option<Punkt>,
    /// Die festen Wahlen der Frage, nach Auswahl aufsteigend.
    feste_wahlen: Vec<(AuswahlId, usize)>,
    /// Die fest gewählten Auswahlen, die Fälle ausschließen: Mit einer anderen Zeile ist es
    /// eine andere Frage ([`GepruefteFrage::mit_wahl`]).
    beschneidende: Vec<AuswahlId>,
    ungenutzt: Vec<ZusatzId>,
    ziele: Vec<GroesseId>,
    teile: Vec<Teil>,
    bekannt_im_ausschnitt: Vec<GroesseId>,
    besuchte_nachbarn: usize,
    /// Was die Frage an Verläufen braucht: Teilnetze mit ihren Stufen.
    bedarf: crate::feld::Feldbedarf,
    streuung: Vec<Kastengroesse>,
    feste_tabellen: Vec<AuswahlId>,
}

impl<'m> GepruefteFrage<'m> {
    /// Das Modell der Frage.
    #[must_use]
    pub fn modell(&self) -> &'m Modell {
        self.modell
    }

    /// Eine Größe des Modells.
    #[must_use]
    pub fn groesse(&self, id: GroesseId) -> Option<&Groesse> {
        self.modell.groesse(id)
    }

    /// Kennung einer Größe des Modells nach ihrem Namen.
    #[must_use]
    pub fn groesse_id(&self, name: &str) -> Option<GroesseId> {
        self.modell.groesse_id(name)
    }

    /// Name einer Größe des Modells.
    #[must_use]
    pub fn name(&self, id: GroesseId) -> Option<&str> {
        self.groesse(id).map(Groesse::name)
    }

    /// Name für Meldungen; bei fremder Kennung deren Kurzform.
    pub(crate) fn name_oder_kennung(&self, id: GroesseId) -> String {
        self.name(id).map_or_else(
            || feld::freiheitsname(self.modell, id).unwrap_or_else(|| format!("{id:?}")),
            ToOwned::to_owned,
        )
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

    /// Die streuenden Größen der Frage mit ihren Spannen ([`Frage::mit_streuung`]).
    #[must_use]
    pub fn streuung(&self) -> &[Kastengroesse] {
        &self.streuung
    }

    /// Die Tabellen, deren Zellen nicht streuen ([`Frage::mit_festen_tabellen`]).
    #[must_use]
    pub fn feste_tabellen(&self) -> &[AuswahlId] {
        &self.feste_tabellen
    }

    /// Gesuchte Größen mit einem einzelnen Wert: ohne gesuchte Verläufe (`w(x)`), deren
    /// Werte nur als Kurven in den Laufbildern stehen. Für alles, was je gesuchte Größe
    /// eine Zahl braucht (Verlauf über einer Größe, Wahlverlauf).
    #[must_use]
    pub fn gesucht_einzeln(&self) -> Vec<GroesseId> {
        self.gesucht
            .iter()
            .copied()
            .filter(|&g| self.modell.feldrolle(g).is_none())
            .collect()
    }

    /// Ungleichungen der Frage, die als Nachweise ausgewertet werden. Jede ist garantiert
    /// eine Ungleichung des Modells oder eine Zusatz-Ungleichung dieser Frage.
    #[must_use]
    pub fn nachweise(&self) -> &[Blockkennung] {
        &self.nachweise
    }

    /// Zusatzblöcke der Frage.
    #[must_use]
    pub fn zusatzbloecke(&self) -> &TypVec<ZusatzId, Zusatzblock> {
        &self.zusatz
    }

    /// Zusatzblöcke, die in die Antwort nicht eingehen: Ungleichungen, die nicht als
    /// Nachweis genannt sind, und Gleichungen außerhalb des Ausschnitts.
    #[must_use]
    pub fn ungenutzte_zusatzbloecke(&self) -> &[ZusatzId] {
        &self.ungenutzt
    }

    /// Name eines Blocks der Frage mit seiner Herkunft.
    #[must_use]
    pub fn blockname(&self, block: Blockkennung) -> Blockname {
        blockname(self.modell, &self.zusatz, block)
    }

    /// Ports eines Blocks der Frage, aufsteigend; leer für eine fremde Kennung. Von einem
    /// Fallblock nur die Größen der Fälle, die bei den festen Wahlen gelten können.
    #[must_use]
    pub fn ports(&self, block: Blockkennung) -> Vec<GroesseId> {
        if let Some((faelle, nummern)) = self.moegliche_faelle(block) {
            let (mut alle, nur) = faelle.groessen_der_faelle(&nummern);
            alle.extend(nur);
            alle.sort_unstable();
            return alle;
        }
        match block {
            Blockkennung::Modell(b) => self.modell.block(b).map(Block::ports).unwrap_or_default(),
            Blockkennung::Zusatz(z) => self
                .zusatz
                .get(z)
                .map(|b| b.ports().to_vec())
                .unwrap_or_default(),
        }
    }

    /// Die Größen, von denen ein Block abhängt, für Wege durch die Struktur: seine Ports,
    /// und liest er Verläufe (Stellen- oder Kennwert), dazu die freien Werte und die
    /// gewöhnlichen Größen ihrer Feldsysteme. So führt der Weg von `s_max = max(s)` zu
    /// den Größen der Feldblöcke, die `s` bestimmen.
    #[must_use]
    pub fn wegports(&self, block: Blockkennung) -> Vec<GroesseId> {
        let mut ports = self.ports(block);
        if let Blockkennung::Modell(b) = block
            && let crate::feld::Blockart::Bezug(_) = self.modell.feldsystem().blockart(b)
        {
            let system = self.modell.feldsystem();
            let fest = |a: AuswahlId| {
                self.feste_wahlen
                    .iter()
                    .find(|(f, _)| *f == a)
                    .map(|(_, z)| *z)
            };
            let bedarf = feld::bedarf_von_fest(self.modell, Blockkennung::Modell(b), &fest);
            ports.extend(system.freiheiten_von(&bedarf));
            ports.extend(system.skalare_von(&bedarf));
            ports.sort_unstable();
            ports.dedup();
        }
        ports
    }

    /// Der Punkt, von dem die Frage ausgeht: Bezug der Stärke-Blöcke.
    #[must_use]
    pub fn bezug(&self) -> Option<&Punkt> {
        self.bezug.as_ref()
    }

    /// Die schwächste Wissensform der Blöcke, von denen `goal` abhängt, und die Blöcke
    /// dieser Form in Lösungsreihenfolge. Dieselbe Menge wie der Weg im Rechengang
    /// ([`crate::Rechengang::fuer`]). Bei [`Wissensform::Verlauf`] bleibt die Liste leer:
    /// Der volle Verlauf schränkt nichts ein. `None`, wenn `goal` keine Unbekannte ist.
    ///
    /// Aufwand: Ohne Block unterhalb von Verlauf im Ausschnitt ein Durchgang über dessen
    /// Blöcke, sonst zusätzlich linear im Weg.
    #[must_use]
    pub fn schwaechste_form(&self, ziel: GroesseId) -> Option<(Wissensform, Vec<Blockkennung>)> {
        if self.schwaechste_im_ausschnitt() == Wissensform::Verlauf {
            return self
                .unbekannte()
                .any(|g| g == ziel)
                .then(|| (Wissensform::Verlauf, Vec::new()));
        }
        let mut form = Wissensform::Verlauf;
        let mut bloecke = Vec::new();
        for block in self.bloecke_auf_dem_weg(ziel)? {
            let f = self.wissensform(block)?;
            if f < form {
                form = f;
                bloecke.clear();
            }
            if f == form && f < Wissensform::Verlauf {
                bloecke.push(block);
            }
        }
        Some((form, bloecke))
    }

    /// Die schwächste Wissensform aller Blöcke im Ausschnitt; [`Wissensform::Verlauf`] für
    /// einen leeren Ausschnitt.
    #[must_use]
    pub fn schwaechste_im_ausschnitt(&self) -> Wissensform {
        self.teile
            .iter()
            .flat_map(Teil::bloecke)
            .filter_map(|b| self.wissensform(b))
            .min()
            .unwrap_or(Wissensform::Verlauf)
    }

    /// Die Blöcke, von denen `goal` abhängt, in Lösungsreihenfolge; `None`, wenn `goal`
    /// keine Unbekannte ist. Linear im Ausschnitt.
    #[must_use]
    pub fn bloecke_auf_dem_weg(&self, ziel: GroesseId) -> Option<Vec<Blockkennung>> {
        self.bloecke_auf_den_wegen(&[ziel])
    }

    /// Je Teil, ob eines der `ziele` von ihm abhängt; `None`, wenn ein Ziel keine
    /// Unbekannte ist.
    fn teile_auf_dem_weg(&self, ziele: &[GroesseId]) -> Option<Vec<bool>> {
        let teil_von: HashMap<GroesseId, usize> = self
            .teile
            .iter()
            .enumerate()
            .flat_map(|(i, t)| t.groessen().map(move |g| (g, i)))
            .collect();
        let mut besucht = vec![false; self.teile.len()];
        let mut offen = Vec::new();
        for ziel in ziele {
            let start = *teil_von.get(ziel)?;
            if let Some(b) = besucht.get_mut(start)
                && !*b
            {
                *b = true;
                offen.push(start);
            }
        }
        while let Some(i) = offen.pop() {
            for block in self.teile.get(i).into_iter().flat_map(Teil::bloecke) {
                for g in self.wegports(block) {
                    if let Some(&j) = teil_von.get(&g)
                        && let Some(b) = besucht.get_mut(j)
                        && !*b
                    {
                        *b = true;
                        offen.push(j);
                    }
                }
            }
        }
        Some(besucht)
    }

    /// Die Blöcke, von denen eines der `ziele` abhängt, in Lösungsreihenfolge; `None`, wenn
    /// ein Ziel keine Unbekannte ist.
    pub(crate) fn bloecke_auf_den_wegen(&self, ziele: &[GroesseId]) -> Option<Vec<Blockkennung>> {
        let besucht = self.teile_auf_dem_weg(ziele)?;
        Some(
            self.teile
                .iter()
                .zip(&besucht)
                .filter(|(_, b)| **b)
                .flat_map(|(t, _)| t.bloecke())
                .collect(),
        )
    }

    /// Die Ports eines Nachweises, geteilt in bekannte und unbekannte (die Ziele der Frage
    /// sind); `None` für einen Block, der kein Nachweis der Frage ist.
    pub(crate) fn nachweisports(
        &self,
        block: Blockkennung,
    ) -> Option<(Vec<GroesseId>, Vec<GroesseId>)> {
        if !self.nachweise.contains(&block) {
            return None;
        }
        let ports = nachweis_ports(self.modell, &self.zusatz, block).ok()?;
        Some(ports.into_iter().partition(|g| self.bekannt.contains(g)))
    }

    /// Dieselbe Frage mit denselben Zuordnungen, beschränkt auf die Teile, von denen
    /// `find` und die Nachweise `checks` abhängen. So bekommen gesuchte Größen eine
    /// Zahl und Nachweise eine Bewertung, deren Weg ohne Waage und Abhängigkeit auskommt,
    /// auch wenn andere einen solchen Block brauchen. `None`, wenn eine Größe keine
    /// Unbekannte oder ein Block kein Nachweis der Frage ist.
    pub(crate) fn eingeschraenkt(
        &self,
        gesucht: &[GroesseId],
        nachweise: &[Blockkennung],
    ) -> Option<Self> {
        let mut ziele = gesucht.to_vec();
        let mut bekannte_ports = Vec::new();
        for &block in nachweise {
            let (bekannt, unbekannt) = self.nachweisports(block)?;
            bekannte_ports.extend(bekannt);
            for g in unbekannt {
                if !ziele.contains(&g) {
                    ziele.push(g);
                }
            }
        }
        let besucht = self.teile_auf_dem_weg(&ziele)?;
        let teile: Vec<Teil> = self
            .teile
            .iter()
            .zip(&besucht)
            .filter(|(_, b)| **b)
            .map(|(t, _)| t.clone())
            .collect();
        let bekannt: HashSet<GroesseId> = self.bekannt.iter().copied().collect();
        let mut ports: HashSet<GroesseId> = bekannte_ports.into_iter().collect();
        for block in teile.iter().flat_map(Teil::bloecke) {
            ports.extend(self.ports(block));
            for g in self.bedingungsgroessen(block) {
                if !bekannt.contains(&g) && !ziele.contains(&g) {
                    ziele.push(g);
                }
            }
        }
        // Verläufe: Ihre bekannten Größen bleiben, solange die Teilfrage die Stufen braucht.
        let system = self.modell.feldsystem();
        let fest = |a: AuswahlId| {
            self.feste_wahlen
                .iter()
                .find(|(f, _)| *f == a)
                .map(|(_, z)| *z)
        };
        let mut bedarf = feld::beschnitten(
            self.modell,
            &system.bedarf_von_feldern(gesucht.iter().copied().filter(|g| {
                matches!(
                    self.modell.feldrolle(*g),
                    Some(crate::feld::Feldrolle::Feld(_))
                )
            })),
            &fest,
        );
        for b in teile
            .iter()
            .flat_map(Teil::bloecke)
            .chain(nachweise.iter().copied())
        {
            bedarf.vereine(&feld::bedarf_von_fest(self.modell, b, &fest));
        }
        ports.extend(system.skalare_von(&bedarf));
        Some(Self {
            modell: self.modell,
            bekannt: self.bekannt.clone(),
            gesucht: gesucht.to_vec(),
            nachweise: nachweise.to_vec(),
            zusatz: self.zusatz.clone(),
            bezug: self.bezug.clone(),
            feste_wahlen: self.feste_wahlen.clone(),
            streuung: self.streuung.clone(),
            feste_tabellen: self.feste_tabellen.clone(),
            beschneidende: self.beschneidende.clone(),
            ungenutzt: self.ungenutzt.clone(),
            ziele,
            bekannt_im_ausschnitt: self
                .bekannt_im_ausschnitt
                .iter()
                .copied()
                .filter(|g| ports.contains(g))
                .collect(),
            teile,
            besuchte_nachbarn: self.besuchte_nachbarn,
            bedarf,
        })
    }

    /// Die Auswahlen, von denen Blöcke des Ausschnitts abhängen, aufsteigend und ohne
    /// Doppelte. Ohne Auswahl im Modell sofort leer, sonst linear im Ausschnitt.
    #[must_use]
    pub fn auswahlen_im_ausschnitt(&self) -> Vec<AuswahlId> {
        if self.modell.auswahlen().is_empty() {
            return Vec::new();
        }
        // Eine Tabelle, die Spalte einer anderen ist, wählt man über die äußere.
        let mut auswahlen: Vec<AuswahlId> = self
            .teile
            .iter()
            .flat_map(Teil::bloecke)
            .flat_map(|b| self.auswahlen_von(b))
            .map(|a| self.modell.wurzel(a))
            .collect();
        // Fallblöcke der Verläufe (etwa Spalten einer Tabelle, deren Größe ein Verlauf ist).
        let system = self.modell.feldsystem();
        for (netz, stufen) in self.bedarf.netze() {
            let Some(ausschnitt) = system.ausschnitt(netz, stufen) else {
                continue;
            };
            for &b in ausschnitt.feldbloecke() {
                auswahlen.extend(
                    self.auswahlen_von(Blockkennung::Modell(b))
                        .into_iter()
                        .map(|a| self.modell.wurzel(a)),
                );
            }
        }
        auswahlen.sort_unstable();
        auswahlen.dedup();
        auswahlen
    }

    /// Die Auswahlen, von denen ein Block abhängt: die Auswahl einer Katalogspalte und die
    /// Auswahlen der Bedingungen `is` eines Fallblocks. Leer für eine fremde Kennung.
    #[must_use]
    pub fn auswahlen_von(&self, block: Blockkennung) -> Vec<AuswahlId> {
        match block {
            Blockkennung::Modell(b) => self
                .modell
                .block(b)
                .map(|b| b.inhalt().auswahlen())
                .unwrap_or_default(),
            Blockkennung::Zusatz(z) => match self.zusatz.get(z).map(Zusatzblock::inhalt) {
                Some(Zusatzinhalt::Faelle(faelle)) => faelle.auswahlen(),
                Some(
                    Zusatzinhalt::Abhaengigkeit { .. }
                    | Zusatzinhalt::Richtung { .. }
                    | Zusatzinhalt::Staerke { .. }
                    | Zusatzinhalt::Gleichung { .. }
                    | Zusatzinhalt::Ungleichung { .. }
                    | Zusatzinhalt::Kennlinie(_),
                )
                | None => Vec::new(),
            },
        }
    }

    /// Die festen Wahlen der Frage ([`Frage::mit_festen_wahlen`]), nach Auswahl aufsteigend.
    #[must_use]
    pub fn feste_wahlen(&self) -> &[(AuswahlId, usize)] {
        &self.feste_wahlen
    }

    /// Ob die Frage mit dieser Zeile der Auswahl dieselbe ist: Sonst schließt die feste Wahl
    /// Fälle aus, die mit der Zeile gälten, und [`GepruefteFrage::mit_wahl`] prüft neu.
    #[must_use]
    pub fn gilt_mit_wahl(&self, auswahl: AuswahlId, zeile: usize) -> bool {
        // Mit der Zeile ändern sich auch die Zeilen ihrer Tabellenspalten.
        self.modell
            .mit_abgeleiteten(&[(auswahl, zeile)])
            .iter()
            .all(|w| !self.beschneidende.contains(&w.0) || self.feste_wahlen.contains(w))
    }

    /// Dieselbe Frage mit einer anderen festen Zeile der Auswahl, neu geprüft; ändert die
    /// Zeile nichts am Aufbau ([`GepruefteFrage::gilt_mit_wahl`]), eine Kopie mit der neuen
    /// Wahl. Aufwand: der Strukturgraph des Modells und eine Prüfung.
    ///
    /// # Errors
    /// [`StrukturFehler`], wenn die Frage mit der Zeile nicht bestimmt ist, etwa weil eine
    /// Skizze, die nur diese Zeile braucht, Maße ohne Wert hat.
    pub fn mit_wahl(&self, auswahl: AuswahlId, zeile: usize) -> Result<Self, StrukturFehler> {
        self.mit_wahlen_in(None, &[(auswahl, zeile)], &[])
    }

    /// Dieselbe Frage mit diesen festen Zeilen (sie ersetzen die Wahl derselben Auswahl),
    /// mit `struktur` neu geprüft, wenn eine davon Fälle anders ausschließt; sonst eine
    /// Kopie mit den neuen Wahlen. Ohne `struktur` wird der Strukturgraph gebaut.
    pub(crate) fn mit_wahlen_in(
        &self,
        struktur: Option<&Struktur<'m>>,
        wahlen: &[(AuswahlId, usize)],
        ohne_bekannte: &[GroesseId],
    ) -> Result<Self, StrukturFehler> {
        let mut feste_wahlen = self.feste_wahlen.clone();
        for &(auswahl, zeile) in wahlen {
            match feste_wahlen.iter_mut().find(|(a, _)| *a == auswahl) {
                Some(w) => w.1 = zeile,
                None => feste_wahlen.push((auswahl, zeile)),
            }
        }
        let mut feste_wahlen = self.modell.mit_abgeleiteten(&feste_wahlen);
        if ohne_bekannte.is_empty() && wahlen.iter().all(|&(a, z)| self.gilt_mit_wahl(a, z)) {
            let mut kopie = self.clone();
            feste_wahlen.sort_unstable();
            kopie.feste_wahlen = feste_wahlen;
            return Ok(kopie);
        }
        let frage = Frage {
            bekannt: self
                .bekannt
                .iter()
                .filter(|g| !ohne_bekannte.contains(g))
                .copied()
                .collect(),
            gesucht: self.gesucht.clone(),
            nachweise: self.nachweise.clone(),
            zusatz: self.zusatz.clone(),
            bezug: self.bezug.clone(),
            feste_wahlen: Vec::new(),
            streuung: self.streuung.clone(),
            feste_tabellen: self.feste_tabellen.clone(),
        }
        .mit_festen_wahlen(feste_wahlen);
        match struktur {
            Some(s) => s.pruefe(&frage),
            None => Struktur::neu(self.modell).pruefe(&frage),
        }
    }

    /// Die Frage für die Wahlen einer Belegung: sie selbst, wenn keine abweichende Wahl Fälle
    /// ausschließt, sonst mit diesen Wahlen neu geprüft ([`GepruefteFrage::mit_wahl`]).
    ///
    /// # Errors
    /// [`StrukturFehler`], wenn die Frage mit diesen Wahlen nicht bestimmt ist; dazu die
    /// erste abweichende Wahl.
    pub fn fuer_wahlen(
        &self,
        wahlen: impl IntoIterator<Item = (AuswahlId, usize)>,
    ) -> Result<std::borrow::Cow<'_, Self>, (AuswahlId, usize, StrukturFehler)> {
        let mut frage = std::borrow::Cow::Borrowed(self);
        for (auswahl, zeile) in wahlen {
            // Die Zeile einer festgelegten Tabelle folgt aus der Wahl ihrer äußeren.
            if self.modell.bestimmt_durch(auswahl).is_some() {
                continue;
            }
            if !frage.gilt_mit_wahl(auswahl, zeile) {
                let neu = frage
                    .mit_wahl(auswahl, zeile)
                    .map_err(|f| (auswahl, zeile, f))?;
                frage = std::borrow::Cow::Owned(neu);
            }
        }
        Ok(frage)
    }

    /// Der Fallblock und die Nummern seiner Fälle, die bei den festen Wahlen gelten können;
    /// `None` für andere Blöcke und wenn alle Fälle gelten können.
    pub(crate) fn moegliche_faelle(&self, block: Blockkennung) -> Option<(&Faelle, Vec<usize>)> {
        if self.beschneidende.is_empty() {
            return None;
        }
        let faelle = match block {
            Blockkennung::Modell(b) => match self.modell.block(b)?.inhalt() {
                Inhalt::Faelle(faelle) => faelle,
                _ => return None,
            },
            Blockkennung::Zusatz(z) => match self.zusatz.get(z)?.inhalt() {
                Zusatzinhalt::Faelle(faelle) => faelle,
                _ => return None,
            },
        };
        let fest = |a: AuswahlId| {
            self.feste_wahlen
                .iter()
                .find(|(f, _)| *f == a)
                .map(|(_, z)| *z)
        };
        Some((faelle, faelle.moegliche(&fest)?))
    }

    /// Größen in den Bedingungen eines Fallblocks der Frage, die bei den festen Wahlen
    /// gelten können; leer für andere Blöcke.
    fn bedingungsgroessen(&self, block: Blockkennung) -> Vec<GroesseId> {
        match self.moegliche_faelle(block) {
            Some((faelle, nummern)) => {
                let mut alle: Vec<GroesseId> = nummern
                    .iter()
                    .filter_map(|&n| faelle.fall(n))
                    .flat_map(|f| f.bedingung().vergleiche())
                    .flat_map(|v| v.links.groessen().into_iter().chain(v.rechts.groessen()))
                    .collect();
                alle.sort_unstable();
                alle.dedup();
                alle
            }
            None => bedingungsgroessen(self.modell, &self.zusatz, block),
        }
    }

    /// Wissensform eines Blocks der Frage, `None` für eine fremde Kennung.
    #[must_use]
    pub fn wissensform(&self, block: Blockkennung) -> Option<Wissensform> {
        match block {
            Blockkennung::Modell(b) => self.modell.block(b).map(Block::wissensform),
            Blockkennung::Zusatz(z) => self.zusatz.get(z).map(Zusatzblock::wissensform),
        }
    }

    /// Seiten eines Blocks der Frage, `None` für eine fremde Kennung.
    pub(crate) fn seiten(&self, block: Blockkennung) -> Option<Seiten<'_>> {
        match block {
            Blockkennung::Modell(b) => Some(match self.modell.block(b)?.inhalt() {
                Inhalt::Gleichung { links, rechts } => Seiten::Gleichung(links, rechts),
                Inhalt::Ungleichung { links, rechts } => Seiten::Ungleichung(links, rechts),
                Inhalt::Faelle(faelle) => Seiten::Faelle(faelle),
                Inhalt::Kennlinie(kennlinie) => Seiten::Kennlinie(kennlinie),
                Inhalt::Staerke { ports } => Seiten::Staerke(ports),
                Inhalt::Katalogspalte {
                    auswahl,
                    groesse,
                    werte,
                } => Seiten::Katalogspalte {
                    auswahl: *auswahl,
                    groesse: *groesse,
                    werte,
                },
                Inhalt::Abhaengigkeit { .. } | Inhalt::Richtung { .. } => Seiten::Keine,
            }),
            Blockkennung::Zusatz(z) => Some(match self.zusatz.get(z)?.inhalt() {
                Zusatzinhalt::Gleichung { links, rechts } => Seiten::Gleichung(links, rechts),
                Zusatzinhalt::Ungleichung { links, rechts } => Seiten::Ungleichung(links, rechts),
                Zusatzinhalt::Faelle(faelle) => Seiten::Faelle(faelle),
                Zusatzinhalt::Kennlinie(kennlinie) => Seiten::Kennlinie(kennlinie),
                Zusatzinhalt::Staerke { ports } => Seiten::Staerke(ports),
                Zusatzinhalt::Abhaengigkeit { .. } | Zusatzinhalt::Richtung { .. } => Seiten::Keine,
            }),
        }
    }

    /// Größen, deren Exponenten die Lösung bestimmt: die gesuchten, danach die unbekannten
    /// Ports der Nachweise.
    #[must_use]
    pub fn ziele(&self) -> &[GroesseId] {
        &self.ziele
    }

    /// Was die Frage an Verläufen braucht (Teilnetze mit ihren Stufen): für gesuchte
    /// Verläufe, Nachweise für alle Stellen und Blöcke mit Bezug im Ausschnitt.
    #[must_use]
    pub fn bedarf(&self) -> &crate::feld::Feldbedarf {
        &self.bedarf
    }

    /// Teile des Ausschnitts in Lösungsreihenfolge.
    #[must_use]
    pub fn teile(&self) -> &[Teil] {
        &self.teile
    }

    /// Bekannte Größen, die im Ausschnitt oder als Port eines Nachweises vorkommen.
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
    /// Ein Blockname ist weder im Modell noch unter den Zusatzblöcken der Frage.
    UnbekannterBlock {
        /// Der Name.
        name: String,
    },
    /// Eine Blockkennung gehört nicht zum Modell der Struktur.
    FremderBlock {
        /// Die Kennung.
        block: BlockId,
    },
    /// Eine Zusatzkennung gehört zu keinem Zusatzblock der Frage.
    FremderZusatzblock {
        /// Die Kennung.
        zusatz: ZusatzId,
    },
    /// Ein als Nachweis genannter Block ist keine Ungleichung.
    KeineUngleichung {
        /// Name des Blocks.
        block: Blockname,
    },
    /// Die Frage sucht keine Größe und nennt keinen Nachweis.
    NichtsGesucht,
    /// Eine gesuchte Größe ist zugleich bekannt.
    GesuchtIstBekannt {
        /// Name der Größe.
        name: String,
    },
    /// Gesuchte Größen, die das Modell bei diesen bekannten Größen nicht festlegt.
    Unbestimmt {
        /// Namen der unbestimmten gesuchten Größen.
        gesucht: Vec<String>,
        /// Größen, die nach einer größten Zuordnung ohne Block bleiben. Ihre Zahl ist die
        /// Zahl der fehlenden Gleichungen oder bekannten Größen; welche es genau sind, ist
        /// eine von mehreren gleichwertigen Möglichkeiten.
        frei: Vec<String>,
        /// Je unbestimmter Größe, was ihr fehlt: geprüfte Vorschläge, welche Größen als
        /// bekannt genügen. Für die Oberfläche die Auskunft der Wahl; `frei` zählt nur.
        fehlt: Vec<Fehlend>,
    },
    /// Diese Blöcke legen Größen fest, die schon festliegen.
    Ueberzaehlig {
        /// Namen der Blöcke, Zusatzblöcke als solche gekennzeichnet.
        bloecke: Vec<Blockname>,
    },
    /// Etwas an den Verläufen über einer Laufgröße stimmt nicht.
    Verlauf(Box<Verlaufsfehler>),
    /// Eine innere Annahme der Analyse ist verletzt (Fehler im Kern, nicht im Modell).
    Intern(crate::innen::Innen),
}

impl StrukturFehler {
    /// Ein innerer Fehler an der Stelle des Aufrufs.
    #[must_use]
    #[track_caller]
    pub fn intern() -> Self {
        Self::Intern(Innen::hier())
    }
}

impl fmt::Display for StrukturFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnbekannterName { name } => schreibe!(
                f,
                "Größe \"{name}\" ist nicht angelegt",
                "quantity \"{name}\" is not defined"
            ),
            Self::FremdeKennung { groesse } => {
                schreibe!(
                    f,
                    "Kennung {groesse:?} gehört nicht zu diesem Modell",
                    "id {groesse:?} does not belong to this model"
                )
            }
            Self::UnbekannterBlock { name } => schreibe!(
                f,
                "Block \"{name}\" ist nicht angelegt",
                "block \"{name}\" is not defined"
            ),
            Self::FremderBlock { block } => {
                schreibe!(
                    f,
                    "Kennung {block:?} gehört zu keinem Block dieses Modells",
                    "id {block:?} belongs to no block of this model"
                )
            }
            Self::FremderZusatzblock { zusatz } => {
                schreibe!(
                    f,
                    "Kennung {zusatz:?} gehört zu keinem Zusatzblock der Frage",
                    "id {zusatz:?} belongs to no extra block of the question"
                )
            }
            Self::KeineUngleichung { block } => schreibe!(
                f,
                "{block} ist keine Ungleichung und kann kein Nachweis sein",
                "{block} is not an inequality and cannot be a check"
            ),
            Self::NichtsGesucht => {
                schreibe!(
                    f,
                    "die Frage sucht keine Größe und nennt keinen Nachweis; z. B. find a oder checks N ergänzen",
                    "the question looks for no quantity and names no check; add e.g. find a or checks N"
                )
            }
            Self::GesuchtIstBekannt { name } => {
                schreibe!(
                    f,
                    "Größe \"{name}\" ist zugleich gesucht und bekannt; unter known oder unter find streichen",
                    "quantity \"{name}\" is both sought and known; remove it from known or from find"
                )
            }
            Self::Unbestimmt {
                gesucht,
                frei,
                fehlt,
            } => {
                if fehlt.is_empty() {
                    let gesucht = gesucht.join(", ");
                    let n = frei.len();
                    return if n == 1 {
                        schreibe!(
                            f,
                            "unbestimmt: {gesucht}; es fehlt 1 Gleichung oder bekannte Größe",
                            "underdetermined: {gesucht}; 1 equation or known quantity is missing"
                        )
                    } else {
                        schreibe!(
                            f,
                            "unbestimmt: {gesucht}; es fehlen {n} Gleichungen oder bekannte Größen",
                            "underdetermined: {gesucht}; {n} equations or known quantities are missing"
                        )
                    };
                }
                for (i, eintrag) in fehlt.iter().enumerate() {
                    if i > 0 {
                        write!(f, ". ")?;
                    }
                    write!(f, "{eintrag}")?;
                }
                Ok(())
            }
            Self::Ueberzaehlig { bloecke } => schreibe!(
                f,
                "überzählig: {} legt Größen noch einmal fest, die die übrigen Gleichungen schon bestimmen (z. B. ein Start- oder Randwert wie a_x(0) für eine Größe, die ihre Gleichungen schon festlegen). Streiche den zugehörigen bekannten Wert oder den Block",
                "overdetermined: {} fixes quantities again that the other equations already determine (e.g. a start or boundary value such as a_x(0) for a quantity its equations already fix). Remove the corresponding known value or the block",
                bloecke
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::Verlauf(fehler) => write!(f, "{fehler}"),
            Self::Intern(stelle) => schreibe!(
                f,
                "innerer Fehler der Strukturanalyse: eine Annahme im Programm hielt nicht (an {stelle}). Das liegt an wirknetz, nicht am Modell; bitte mit dem Modell melden",
                "internal error of the structure analysis: an assumption in the program did not hold (at {stelle}). This is a bug in wirknetz, not in the model; please report it with the model"
            ),
        }
    }
}

impl Error for StrukturFehler {}

fn hol<T: Copy>(v: &[T], i: usize) -> Result<T, StrukturFehler> {
    v.get(i).copied().ok_or(StrukturFehler::intern())
}

fn setz<T>(v: &mut [T], i: usize, wert: T) -> Result<(), StrukturFehler> {
    *v.get_mut(i).ok_or(StrukturFehler::intern())? = wert;
    Ok(())
}

/// Ergebnis der genauen Zuordnung.
enum Genau<'s, 'm> {
    /// Die gesuchten Größen sind bestimmt; die Zuordnung umfasst den bestimmten Teil.
    Bestimmt(Zuordnung<'s, 'm>),
    /// Mindestens eine gesuchte Größe ist unbestimmt.
    Unbestimmt {
        gesucht: Vec<GroesseId>,
        frei: Vec<GroesseId>,
        lage: Unterbestimmt,
    },
}

/// Die Komponente einer unbestimmten Frage mit größter Zuordnung und unterbestimmtem Teil:
/// daraus entsteht die Auskunft, was fehlt.
struct Unterbestimmt {
    komponente: Komponente,
    groesse_zu: Vec<Option<usize>>,
    block_zu: Vec<Option<usize>>,
    /// Je Größe der Komponente, ob sie im unterbestimmten Teil liegt.
    unter: Vec<bool>,
}

/// Zusammenhangskomponente der gesuchten Größen für die genaue Zuordnung.
struct Komponente {
    groessen: Vec<GroesseId>,
    groesse_index: HashMap<GroesseId, usize>,
    bloecke: Vec<Blockkennung>,
    /// Zu jeder Größe ihre Blöcke als lokale Indizes.
    nachbarn: Vec<Vec<usize>>,
}

impl Komponente {
    fn sammle(
        sicht: &Sicht<'_, '_>,
        bekannt: &HashSet<GroesseId>,
        gesucht: &[GroesseId],
        besucht: &mut usize,
    ) -> Self {
        let mut groessen: Vec<GroesseId> = Vec::new();
        let mut groesse_index: HashMap<GroesseId, usize> = HashMap::new();
        let mut bloecke: Vec<Blockkennung> = Vec::new();
        let mut block_index: HashMap<Blockkennung, usize> = HashMap::new();
        let mut neu = |g: GroesseId, groessen: &mut Vec<GroesseId>| {
            if let std::collections::hash_map::Entry::Vacant(platz) = groesse_index.entry(g) {
                platz.insert(groessen.len());
                groessen.push(g);
            }
        };
        for &g in gesucht {
            neu(g, &mut groessen);
        }
        let mut naechste = 0;
        while let Some(&g) = groessen.get(naechste) {
            naechste += 1;
            for block in sicht.bloecke_von(g) {
                *besucht += 1;
                if let std::collections::hash_map::Entry::Vacant(platz) = block_index.entry(block) {
                    platz.insert(bloecke.len());
                    bloecke.push(block);
                    for w in sicht.abhaengig_von(block) {
                        if !bekannt.contains(&w) {
                            neu(w, &mut groessen);
                        }
                    }
                }
            }
        }
        let nachbarn = groessen
            .iter()
            .map(|&g| {
                let liste: Vec<usize> = sicht
                    .bloecke_von(g)
                    .filter_map(|b| block_index.get(&b).copied())
                    .collect();
                *besucht += liste.len();
                liste
            })
            .collect();
        Self {
            groessen,
            groesse_index,
            bloecke,
            nachbarn,
        }
    }

    /// Je Block seine Größen als lokale Indizes: die Umkehrung von `nachbarn`.
    fn groessen_je_block(&self) -> Vec<Vec<usize>> {
        let mut je_block = vec![Vec::new(); self.bloecke.len()];
        for (v, liste) in self.nachbarn.iter().enumerate() {
            for &e in liste {
                if let Some(groessen) = je_block.get_mut(e) {
                    groessen.push(v);
                }
            }
        }
        je_block
    }

    fn nachbarn_von(&self, v: usize) -> Result<&[usize], StrukturFehler> {
        self.nachbarn
            .get(v)
            .map(Vec::as_slice)
            .ok_or(StrukturFehler::intern())
    }

    /// Größte Zuordnung: erst gierig, dann erweiternde Pfade per Breitensuche.
    #[expect(
        clippy::type_complexity,
        reason = "Zuordnung in beide Richtungen, nur innerhalb des Moduls"
    )]
    fn groesste_zuordnung(
        &self,
        besucht: &mut usize,
    ) -> Result<(Vec<Option<usize>>, Vec<Option<usize>>), StrukturFehler> {
        let mut groesse_zu: Vec<Option<usize>> = vec![None; self.groessen.len()];
        let mut block_zu: Vec<Option<usize>> = vec![None; self.bloecke.len()];
        for (v, liste) in self.nachbarn.iter().enumerate() {
            for &e in liste {
                if hol(&block_zu, e)?.is_none() {
                    setz(&mut block_zu, e, Some(v))?;
                    setz(&mut groesse_zu, v, Some(e))?;
                    break;
                }
            }
        }
        for start in 0..self.groessen.len() {
            if hol(&groesse_zu, start)?.is_some() {
                continue;
            }
            let mut vorgaenger: HashMap<usize, usize> = HashMap::new();
            let mut erreicht: HashSet<usize> = HashSet::from([start]);
            let mut schlange = VecDeque::from([start]);
            let mut ende: Option<(usize, usize)> = None;
            'suche: while let Some(v) = schlange.pop_front() {
                for &e in self.nachbarn_von(v)? {
                    *besucht += 1;
                    match hol(&block_zu, e)? {
                        None => {
                            ende = Some((v, e));
                            break 'suche;
                        }
                        Some(w) => {
                            if erreicht.insert(w) {
                                vorgaenger.insert(w, v);
                                schlange.push_back(w);
                            }
                        }
                    }
                }
            }
            let Some((mut groesse, mut zu)) = ende else {
                continue;
            };
            loop {
                let alt = hol(&groesse_zu, groesse)?;
                setz(&mut groesse_zu, groesse, Some(zu))?;
                setz(&mut block_zu, zu, Some(groesse))?;
                if groesse == start {
                    break;
                }
                zu = alt.ok_or(StrukturFehler::intern())?;
                groesse = *vorgaenger.get(&groesse).ok_or(StrukturFehler::intern())?;
            }
        }
        Ok((groesse_zu, block_zu))
    }

    /// Unterbestimmter Teil: Größen, die von einer unzugeordneten Größe über abwechselnde
    /// Pfade (Block des Nachbarn, dessen zugeordnete Größe) erreichbar sind.
    fn unterbestimmt(
        &self,
        groesse_zu: &[Option<usize>],
        block_zu: &[Option<usize>],
        besucht: &mut usize,
    ) -> Result<Vec<bool>, StrukturFehler> {
        let mut unter: Vec<bool> = groesse_zu.iter().map(Option::is_none).collect();
        let mut stapel: Vec<usize> = (0..unter.len())
            .filter(|&v| unter.get(v).copied().unwrap_or(false))
            .collect();
        while let Some(v) = stapel.pop() {
            for &e in self.nachbarn_von(v)? {
                *besucht += 1;
                if let Some(w) = hol(block_zu, e)?
                    && !hol(&unter, w)?
                {
                    setz(&mut unter, w, true)?;
                    stapel.push(w);
                }
            }
        }
        Ok(unter)
    }
}

/// Lokales Teilsystem mit Zuordnung. Indizes sind lokal und verlassen das Modul nicht.
struct Zuordnung<'s, 'm> {
    sicht: &'s Sicht<'s, 'm>,
    bekannt: &'s HashSet<GroesseId>,
    groessen: Vec<GroesseId>,
    groesse_index: HashMap<GroesseId, usize>,
    groesse_zu: Vec<Option<usize>>,
    bloecke: Vec<Blockkennung>,
    block_index: HashMap<Blockkennung, usize>,
    block_zu: Vec<usize>,
    offen: VecDeque<usize>,
    besuchte_nachbarn: usize,
}

impl<'s, 'm> Zuordnung<'s, 'm> {
    fn neu(sicht: &'s Sicht<'s, 'm>, bekannt: &'s HashSet<GroesseId>) -> Self {
        Self {
            sicht,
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
    fn neue_in(&self, block: Blockkennung) -> usize {
        self.sicht
            .groessen_von(block)
            .iter()
            .filter(|g| !self.bekannt.contains(g) && !self.groesse_index.contains_key(g))
            .count()
    }

    /// Ordnet jeder offenen Unbekannten einen Block zu. `false`, sobald eine Unbekannte
    /// keinen Block mehr findet (dann entscheidet die genaue Zuordnung).
    fn ordne_zu(&mut self) -> Result<bool, StrukturFehler> {
        while let Some(start) = self.offen.pop_front() {
            if hol(&self.groesse_zu, start)?.is_some() {
                continue;
            }
            match self.suche_pfad(start)? {
                Some((ende, block, vorgaenger)) => {
                    self.erweitere(start, ende, block, &vorgaenger)?;
                }
                None => return Ok(false),
            }
        }
        Ok(true)
    }

    /// Breitensuche über abwechselnde Pfade ab `start`, Stufe für Stufe. Auf der ersten
    /// Stufe, auf der ein neuer Block erreichbar ist, wird der mit den wenigsten neuen
    /// Unbekannten genommen. Liefert die lokale Größe am Ende des Pfads, den neuen Block
    /// und die Vorgänger auf dem Pfad.
    #[expect(
        clippy::type_complexity,
        reason = "inneres Zwischenergebnis, kein eigener Typ nötig"
    )]
    fn suche_pfad(
        &mut self,
        start: usize,
    ) -> Result<Option<(usize, Blockkennung, HashMap<usize, usize>)>, StrukturFehler> {
        let mut vorgaenger: HashMap<usize, usize> = HashMap::new();
        let mut erreicht: HashSet<usize> = HashSet::from([start]);
        let mut stufe = vec![start];
        while !stufe.is_empty() {
            // (neue Unbekannte, Ende des Pfads, neuer Block)
            let mut bester: Option<(usize, usize, Blockkennung)> = None;
            let mut naechste = Vec::new();
            for &v in &stufe {
                let g = hol(&self.groessen, v)?;
                for block in self.sicht.bloecke_von(g) {
                    self.besuchte_nachbarn += 1;
                    if let Some(&e) = self.block_index.get(&block) {
                        let w = hol(&self.block_zu, e)?;
                        if erreicht.insert(w) {
                            vorgaenger.insert(w, v);
                            naechste.push(w);
                        }
                    } else {
                        let kosten = self.neue_in(block);
                        if bester.is_none_or(|(k, _, _)| kosten < k) {
                            bester = Some((kosten, v, block));
                        }
                    }
                }
            }
            if let Some((_, ende, block)) = bester {
                return Ok(Some((ende, block, vorgaenger)));
            }
            stufe = naechste;
        }
        Ok(None)
    }

    /// Nimmt `block` auf, ordnet ihn `end` zu und dreht die Zuordnung entlang des Pfads
    /// zurück bis `start`. Neue Unbekannte des Blocks kommen in die Warteschlange.
    fn erweitere(
        &mut self,
        start: usize,
        ende: usize,
        block: Blockkennung,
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
            zu = alt.ok_or(StrukturFehler::intern())?;
            groesse = *vorgaenger.get(&groesse).ok_or(StrukturFehler::intern())?;
        }
        let neue: Vec<GroesseId> = self.sicht.abhaengig_von(block).collect();
        for g in neue {
            self.neue_unbekannte(g);
        }
        Ok(())
    }

    /// Genaue Zuordnung auf der Zusammenhangskomponente der gesuchten Größen
    /// (Blöcke und unbekannte Größen) mit Prüfung nach Dulmage-Mendelsohn.
    fn genau(
        sicht: &'s Sicht<'s, 'm>,
        bekannt: &'s HashSet<GroesseId>,
        gesucht: &[GroesseId],
        bisher: usize,
    ) -> Result<Genau<'s, 'm>, StrukturFehler> {
        let mut besucht = bisher;
        let komponente = Komponente::sammle(sicht, bekannt, gesucht, &mut besucht);
        let (groesse_zu, block_zu) = komponente.groesste_zuordnung(&mut besucht)?;
        let unter = komponente.unterbestimmt(&groesse_zu, &block_zu, &mut besucht)?;

        let unbestimmt: Vec<GroesseId> = gesucht
            .iter()
            .copied()
            .filter(|g| {
                komponente
                    .groesse_index
                    .get(g)
                    .is_some_and(|&v| unter.get(v).copied().unwrap_or(true))
            })
            .collect();
        if !unbestimmt.is_empty() {
            let mut frei = Vec::new();
            for (v, zu) in groesse_zu.iter().enumerate() {
                if zu.is_none() {
                    frei.push(hol(&komponente.groessen, v)?);
                }
            }
            return Ok(Genau::Unbestimmt {
                gesucht: unbestimmt,
                frei,
                lage: Unterbestimmt {
                    komponente,
                    groesse_zu,
                    block_zu,
                    unter,
                },
            });
        }

        // Bestimmter Teil als Zuordnung; seine Blöcke enthalten keine unterbestimmten Größen.
        let mut zuordnung = Self::neu(sicht, bekannt);
        zuordnung.besuchte_nachbarn = besucht;
        for (v, &g) in komponente.groessen.iter().enumerate() {
            if hol(&unter, v)? {
                continue;
            }
            let e = hol(&groesse_zu, v)?.ok_or(StrukturFehler::intern())?;
            let lokal_v = zuordnung.groessen.len();
            let lokal_e = zuordnung.bloecke.len();
            zuordnung.groessen.push(g);
            zuordnung.groesse_index.insert(g, lokal_v);
            zuordnung.groesse_zu.push(Some(lokal_e));
            let block = hol(&komponente.bloecke, e)?;
            zuordnung.bloecke.push(block);
            zuordnung.block_index.insert(block, lokal_e);
            zuordnung.block_zu.push(lokal_v);
        }
        Ok(Genau::Bestimmt(zuordnung))
    }

    /// Gerichteter Graph: Block braucht den Block, dem eine seiner anderen Größen zugeordnet ist.
    fn braucht(&self) -> Result<Vec<Vec<usize>>, StrukturFehler> {
        let mut kanten = Vec::with_capacity(self.bloecke.len());
        for (e, &block) in self.bloecke.iter().enumerate() {
            let eigene = hol(&self.block_zu, e)?;
            let mut ziele = Vec::new();
            for g in self.sicht.groessen_von(block) {
                if let Some(&v) = self.groesse_index.get(g)
                    && v != eigene
                {
                    ziele.push(hol(&self.groesse_zu, v)?.ok_or(StrukturFehler::intern())?);
                }
            }
            // Größen nur in Bedingungen: Sie brauchen einen Block, der sie bestimmt. Nach der
            // genauen Zuordnung kann eine davon unterbestimmt geblieben sein.
            for &g in self.sicht.nur_bedingung(block) {
                if self.bekannt.contains(&g) {
                    continue;
                }
                let Some(&v) = self.groesse_index.get(&g) else {
                    let name = self.sicht.struktur.modell.name_oder_kennung(g);
                    return Err(StrukturFehler::Unbestimmt {
                        gesucht: vec![name.clone()],
                        frei: vec![name.clone()],
                        fehlt: vec![Fehlend::ohne_vorschlag(g, name)],
                    });
                };
                ziele.push(hol(&self.groesse_zu, v)?.ok_or(StrukturFehler::intern())?);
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
                let ziele = kanten.get(v).ok_or(StrukturFehler::intern())?;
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
                            let w = stapel.pop().ok_or(StrukturFehler::intern())?;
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
            let v = *self.groesse_index.get(g).ok_or(StrukturFehler::intern())?;
            let e = hol(&self.groesse_zu, v)?.ok_or(StrukturFehler::intern())?;
            offen.push(hol(&ring_von, e)?);
        }
        while let Some(r) = offen.pop() {
            if hol(&noetig, r)? {
                continue;
            }
            setz(&mut noetig, r, true)?;
            for &e in ringe.get(r).ok_or(StrukturFehler::intern())? {
                for &ziel in kanten.get(e).ok_or(StrukturFehler::intern())? {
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
                for g in self.sicht.abhaengig_von(block) {
                    if self.bekannt.contains(&g) && gesehen.insert(g) {
                        bekannt_im_ausschnitt.push(g);
                    }
                }
            }
            teile.push(Teil { paare });
        }
        Ok((teile, bekannt_im_ausschnitt))
    }
}
