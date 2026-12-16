//! Bausteine als Beschreibung: jeder gelesene Baustein mit seinem Inhalt auf seiner eigenen
//! Ebene, mit oder ohne Verwendung.
//!
//! Der Leser liest jeden Baustein einmal als kleines Netz (Vorlage) und setzt dieses Netz
//! für jedes Teil ein. Dasselbe Netz ist die Beschreibung des Bausteins: ein
//! [`Modell<Bausteinebene>`], abgefragt mit denselben Methoden wie das aufgelöste Modell
//! (`quantity`, `block`, `ports`, `stelle`, `schreibe`, …). Seine Kennungen tragen die
//! [`Bausteinebene`] im Typ und lassen sich nicht im Modell verwenden; die Übersetzung
//! zwischen beiden Ebenen geben [`Modell::groesse_in_beschreibung`],
//! [`Modell::groesse_im_teil`] und ihre Geschwister für Blöcke und Teile.
//!
//! Auf seiner eigenen Ebene stehen die Elemente, die der Baustein selbst anlegt
//! ([`Baustein::groessen`], [`Baustein::bloecke`], [`Baustein::auswahlen`]), und seine
//! Teile als Verweise ([`Baustein::teile`]: Name, Baustein, Übergaben). Was in diesen Teilen
//! steckt, liegt ebenfalls in der Beschreibung, unter dem Pfad des Teils (`innen.x`) und mit
//! [`Modell::herkunft`] im Teil, damit ein Port eines eigenen Blocks auf eine Größe eines
//! Teils (`innen.x`) eine Kennung hat; es gehört aber nicht zur eigenen Ebene. Die
//! Beschreibung wird einmal je Baustein gehalten und von allen Teilen geteilt.

use std::sync::Arc;

use super::{
    Abtastung, Auswahl, Block, Groesse, Katalog, Kette, Modell, Skizzenplatz, TeilKnoten, Ursprung,
    Vorlage,
};
use crate::id::{
    AuswahlId, BausteinId, Bausteinebene, BlockId, GroesseId, Kennung, TeilId, TypVec,
};
use crate::symbol::Symbol;
use crate::textstelle::{Datei, Fundort};

/// Ein gelesener Baustein: Name, Stelle im Text, seine Beschreibung und seine Verwendungen
/// im aufgelösten Modell. Abgefragt über [`Modell::bausteine`].
#[derive(Debug, Clone)]
pub struct Baustein {
    vorlage: Arc<Vorlage>,
    fundort: Fundort,
    sichtbar: bool,
    verwendungen: Vec<TeilId>,
    eingesetzt_in: Vec<(BausteinId, TeilId<Bausteinebene>)>,
    symbol: Arc<Symbol>,
    beispiele: Arc<[Beispielpunkt]>,
}

/// Ein Beispielpunkt eines Bausteins (`point` im Baustein): eine Vorlage für Werte, kein
/// Punkt des Modells. Die App übernimmt ihn beim Einsetzen mit dem Namen des Teils davor
/// ([`crate::quelltext::Quelltext::uebernimm_beispiel`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Beispielpunkt {
    /// Name des Punkts im Baustein.
    pub name: String,
    /// Die Paare in der Reihenfolge des Texts.
    pub werte: Vec<Beispielwert>,
}

/// Ein Paar eines Beispielpunkts, beide Seiten so, wie sie im Baustein stehen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Beispielwert {
    /// Name oder Pfad im Baustein (`c`, `w.d`), eine Größe, eine Auswahl oder ein Katalog.
    pub name: String,
    /// Der Wert mit Einheit (`12[N/mm]`) oder die gewählte Zeile (`S355`, `"6204"`).
    pub wert: String,
}

impl Baustein {
    /// Ob der Baustein ein Speicher ist: Ein Block in ihm (auch in seinen Teilen) leitet
    /// einen Verlauf über eine geteilte Laufgröße ohne Spanne ab (`m*der(a.s, 2) = a.F`
    /// über `Time`). Die App zeigt daran ein Uhrzeichen.
    #[must_use]
    pub fn speicher(&self) -> bool {
        let m = self.beschreibung();
        m.bloecke().iter().any(|(_, block)| {
            let formeln: Vec<&crate::ausdruck::Ausdruck<Bausteinebene>> = match block.inhalt() {
                super::Inhalt::Gleichung { links, rechts }
                | super::Inhalt::Ungleichung { links, rechts } => vec![links, rechts],
                _ => Vec::new(),
            };
            formeln.into_iter().any(|f| {
                f.abgeleitete().into_iter().any(|feld| {
                    m.laeufe
                        .rolle(feld)
                        .and_then(|r| m.laeufe.lauf(r.lauf()))
                        .is_some_and(crate::feld::Lauf::ohne_spanne)
                })
            })
        })
    }

    pub(crate) fn neu(
        vorlage: Arc<Vorlage>,
        fundort: Fundort,
        sichtbar: bool,
        symbol: Symbol,
        beispiele: Vec<Beispielpunkt>,
    ) -> Self {
        Self {
            vorlage,
            fundort,
            sichtbar,
            verwendungen: Vec::new(),
            eingesetzt_in: Vec::new(),
            symbol: Arc::new(symbol),
            beispiele: beispiele.into(),
        }
    }

    /// Die Beispielpunkte des Bausteins in der Reihenfolge des Texts; leer ohne `point`.
    #[must_use]
    pub fn beispiele(&self) -> &[Beispielpunkt] {
        &self.beispiele
    }

    /// Das Symbol des Bausteins aus seinem Abschnitt `symbol` ([`crate::symbol`]): die
    /// Formen und die Plätze der Anschlüsse. Alle Teile des Bausteins teilen es; ein
    /// Baustein aus einer genutzten Datei bringt seines mit. Leer ohne Abschnitt.
    #[must_use]
    pub fn symbol(&self) -> &Symbol {
        &self.symbol
    }

    /// Kennung des Bausteins im Modell.
    #[must_use]
    pub fn id(&self) -> BausteinId {
        self.vorlage.id()
    }

    /// Name des Bausteins.
    #[must_use]
    pub fn name(&self) -> &str {
        self.vorlage.name()
    }

    /// Die Datei, in der der Baustein steht ([`Modell::dateien`] nennt ihren Pfad).
    #[must_use]
    pub fn datei(&self) -> Datei {
        self.fundort.name.datei
    }

    /// Stelle des Bausteins: sein Name in der Zeile `component`, die Zeilen bis `end`.
    /// Dieselbe wie [`Modell::stelle`] mit [`crate::textstelle::Element::Baustein`].
    #[must_use]
    pub fn stelle(&self) -> &Fundort {
        &self.fundort
    }

    /// Ob die gelesene Datei den Baustein sieht: er steht in ihr oder in einer Datei, die
    /// sie selbst mit `import` nennt (nicht mittelbar, wie beim Lesen).
    #[must_use]
    pub fn sichtbar(&self) -> bool {
        self.sichtbar
    }

    /// Die Beschreibung: das Netz des Bausteins auf der [`Bausteinebene`], abgefragt wie
    /// ein Modell. Stellen ([`Modell::stelle`]) liegen im Baustein; Elemente aus Teilen
    /// nennen dazu die Stelle der Teile in ihm.
    ///
    /// Das Netz enthält auch das Innere der Teile des Bausteins unter ihrem Pfad (`i.y`),
    /// weil eigene Blöcke Ports darauf haben können; [`Modell::herkunft`] nennt dafür das
    /// Teil. Die eigene Ebene, etwa zum Zeichnen, geben [`Baustein::groessen`],
    /// [`Baustein::bloecke`], [`Baustein::auswahlen`] und [`Baustein::teile`], nicht
    /// `beschreibung().groessen()`.
    #[must_use]
    pub fn beschreibung(&self) -> &Modell<Bausteinebene> {
        self.vorlage.modell()
    }

    /// Die Größen, die der Baustein selbst anlegt, in der Reihenfolge des Texts.
    pub fn groessen(&self) -> impl Iterator<Item = (GroesseId<Bausteinebene>, &Groesse)> + '_ {
        let netz = self.beschreibung();
        netz.groessen
            .iter()
            .zip(&netz.groesse_ursprung)
            .filter(|(_, u)| u.is_none())
            .map(|(eintrag, _)| eintrag)
    }

    /// Die Blöcke des Bausteins selbst, jeder Wissensform, in der Reihenfolge, in der der
    /// Leser sie anlegt (wie im Modell).
    pub fn bloecke(
        &self,
    ) -> impl Iterator<Item = (BlockId<Bausteinebene>, &Block<Bausteinebene>)> + '_ {
        let netz = self.beschreibung();
        netz.bloecke
            .iter()
            .zip(&netz.block_ursprung)
            .filter(|(_, u)| u.is_none())
            .map(|(eintrag, _)| eintrag)
    }

    /// Die Auswahlen des Bausteins selbst (ohne die seiner Teile).
    pub fn auswahlen(&self) -> impl Iterator<Item = (AuswahlId<Bausteinebene>, &Auswahl)> + '_ {
        let netz = self.beschreibung();
        // Auswahlen aus Teilen heißen nach ihrem Pfad (`innen.Werkstoff`).
        netz.auswahlen.iter().filter(|(_, a)| !a.name.contains('.'))
    }

    /// Die Kataloge des Bausteins selbst.
    pub fn kataloge(&self) -> impl Iterator<Item = &Katalog<Bausteinebene>> + '_ {
        let netz = self.beschreibung();
        netz.kataloge.iter().filter(|k| {
            k.spalten
                .first()
                .and_then(|(_, b)| netz.block_ursprung.get(b.nummer()))
                .is_some_and(Option::is_none)
        })
    }

    /// Die Teile des Bausteins als Verweise, in der Reihenfolge des Texts: Name, Baustein
    /// ([`TeilKnoten::baustein_id`]) und Übergaben ([`TeilKnoten::gleichgesetzt`]). Ihr
    /// Inneres steht in der Beschreibung des genutzten Bausteins.
    pub fn teile(
        &self,
    ) -> impl Iterator<Item = (TeilId<Bausteinebene>, &TeilKnoten<Bausteinebene>)> + '_ {
        self.beschreibung()
            .teile
            .iter()
            .filter(|(_, t)| t.pfad.len() == 1)
    }

    /// Die Verwendungen im aufgelösten Modell, in der Reihenfolge des Baums der Teile
    /// (Eltern vor Kindern, Geschwister in der Reihenfolge des Texts); leer ohne
    /// Verwendung.
    #[must_use]
    pub fn verwendungen(&self) -> &[TeilId] {
        &self.verwendungen
    }

    /// Die Teile anderer Bausteine, die diesen einsetzen (direkt, nicht tiefer
    /// geschachtelt): je der äußere Baustein und das Teil in seiner Beschreibung, in der
    /// Reihenfolge der Bausteine. Unabhängig davon, ob das Modell den Baustein verwendet.
    #[must_use]
    pub fn eingesetzt_in(&self) -> &[(BausteinId, TeilId<Bausteinebene>)] {
        &self.eingesetzt_in
    }
}

impl Modell {
    /// Alle gelesenen Bausteine, auch die ohne Verwendung und die genutzter Dateien, in der
    /// Reihenfolge, in der der Leser sie liest: die Dateien so, dass jede genutzte vor der
    /// nutzenden steht, darin in der Reihenfolge des Texts. Ein fehlerhafter Baustein fehlt
    /// (sein Fehler steht in [`crate::Gelesen::fehler`]). Leer für ein Modell aus dem
    /// [`super::ModellBauer`].
    #[must_use]
    pub fn bausteine(&self) -> &TypVec<BausteinId, Baustein> {
        &self.bausteine
    }

    /// Baustein zur Kennung.
    #[must_use]
    pub fn baustein(&self, id: BausteinId) -> Option<&Baustein> {
        self.bausteine.get(id)
    }

    /// Kennung des Bausteins mit diesem Namen.
    #[must_use]
    pub fn baustein_id(&self, name: &str) -> Option<BausteinId> {
        let name = crate::ausdruck::gefaltet(name.trim());
        self.bausteine
            .iter()
            .find(|(_, b)| b.name() == name)
            .map(|(id, _)| id)
    }

    /// Legt die Bausteine ab und trägt ihre Verwendungen aus dem Baum der Teile ein.
    pub(crate) fn setze_bausteine(&mut self, mut bausteine: TypVec<BausteinId, Baustein>) {
        for (id, teil) in self.teile.iter() {
            if let Some(b) = bausteine.get_mut(teil.baustein_id) {
                b.verwendungen.push(id);
            }
        }
        let eingesetzt: Vec<(BausteinId, BausteinId, TeilId<Bausteinebene>)> = bausteine
            .iter()
            .flat_map(|(aussen, b)| b.teile().map(move |(t, k)| (k.baustein_id, aussen, t)))
            .collect();
        for (innen, aussen, teil) in eingesetzt {
            if let Some(b) = bausteine.get_mut(innen) {
                b.eingesetzt_in.push((aussen, teil));
            }
        }
        self.bausteine = bausteine;
    }

    /// Element der Beschreibung zu einer Größe, die aus einem Teil stammt: der Baustein des
    /// innersten Teils und die Größe in seiner Beschreibung. `None` für eine Größe direkt im
    /// Modell (auch eine, die einem Teil übergeben ist).
    #[must_use]
    pub fn groesse_in_beschreibung(
        &self,
        id: GroesseId,
    ) -> Option<(BausteinId, GroesseId<Bausteinebene>)> {
        let ursprung = self.groesse_ursprung.get(id.nummer())?.as_ref()?;
        let (baustein, netz) = self.netz_von(ursprung)?;
        Some((baustein, netz.groesse_id(&ursprung.name)?))
    }

    /// Element der Beschreibung zu einem Block, der aus einem Teil stammt, wie
    /// [`Modell::groesse_in_beschreibung`].
    #[must_use]
    pub fn block_in_beschreibung(
        &self,
        id: BlockId,
    ) -> Option<(BausteinId, BlockId<Bausteinebene>)> {
        let ursprung = self.block_ursprung.get(id.nummer())?.as_ref()?;
        let (baustein, netz) = self.netz_von(ursprung)?;
        Some((baustein, netz.block_id(&ursprung.name)?))
    }

    /// Element der Beschreibung zu einem Teil, das in einem anderen Teil steckt: der
    /// Baustein des umgebenden Teils und das Teil in seiner Beschreibung. `None` für ein
    /// Teil direkt im Modell.
    #[must_use]
    pub fn teil_in_beschreibung(&self, id: TeilId) -> Option<(BausteinId, TeilId<Bausteinebene>)> {
        let knoten = self.teile.get(id)?;
        let eltern = self.teile.get(knoten.eltern()?)?;
        let netz = self.baustein(eltern.baustein_id)?.beschreibung();
        let (innen, _) = netz
            .teile
            .iter()
            .find(|(_, t)| t.pfad.len() == 1 && t.name == knoten.name)?;
        Some((eltern.baustein_id, innen))
    }

    /// Größe im Modell zu einer Größe der Beschreibung im Teil `part`: die Größe, die das
    /// Teil angelegt hat, oder die Größe außen, der sie übergeben ist. `innen` stammt aus
    /// der Beschreibung des Bausteins dieses Teils (eine Größe eines inneren Teils, etwa
    /// `innen.x`, ist dabei die Größe in dessen Verwendung unter `part`).
    #[must_use]
    pub fn groesse_im_teil(
        &self,
        teil: TeilId,
        innen: GroesseId<Bausteinebene>,
    ) -> Option<GroesseId> {
        let name = self.beschreibung_von(teil)?.name(innen)?;
        self.groesse_id(&self.pfad_in(teil, name)?)
    }

    /// Block im Modell zu einem Block der Beschreibung im Teil `part`, wie
    /// [`Modell::groesse_im_teil`].
    #[must_use]
    pub fn block_im_teil(&self, teil: TeilId, innen: BlockId<Bausteinebene>) -> Option<BlockId> {
        let name = self.beschreibung_von(teil)?.block(innen)?.name();
        self.block_id(&self.pfad_in(teil, name)?)
    }

    /// Teil im Modell zu einem Teil der Beschreibung im Teil `part`: seine Verwendung unter
    /// `part` (auch tiefer geschachtelt).
    #[must_use]
    pub fn teil_im_teil(&self, teil: TeilId, innen: TeilId<Bausteinebene>) -> Option<TeilId> {
        let netz = self.beschreibung_von(teil)?;
        let mut ziel = teil;
        for schritt in &netz.teil(innen)?.pfad {
            let name = &netz.teile.get(*schritt)?.name;
            ziel = self
                .teile
                .get(ziel)?
                .kinder
                .iter()
                .copied()
                .find(|k| self.teile.get(*k).is_some_and(|t| &t.name == name))?;
        }
        Some(ziel)
    }

    /// Baustein und Beschreibung des innersten Teils eines Ursprungs.
    fn netz_von(&self, ursprung: &Ursprung) -> Option<(BausteinId, &Modell<Bausteinebene>)> {
        let id = self.teile.get(ursprung.teil)?.baustein_id;
        Some((id, self.baustein(id)?.beschreibung()))
    }

    fn beschreibung_von(&self, teil: TeilId) -> Option<&Modell<Bausteinebene>> {
        Some(
            self.baustein(self.teile.get(teil)?.baustein_id)?
                .beschreibung(),
        )
    }

    /// `teil.name` mit dem ganzen Pfad des Teils, etwa `s1.innen.x`.
    fn pfad_in(&self, teil: TeilId, name: &str) -> Option<String> {
        let mut pfad = String::new();
        for schritt in &self.teile.get(teil)?.pfad {
            pfad.push_str(&self.teile.get(*schritt)?.name);
            pfad.push('.');
        }
        pfad.push_str(name);
        Some(pfad)
    }

    /// Dasselbe Netz als Beschreibung eines Bausteins: dieselben Einträge mit denselben
    /// Nummern unter Kennungen der [`Bausteinebene`]. Punkte und Datenreihen gibt es in
    /// einem Baustein nicht (der Leser lehnt sie dort ab); sie fallen weg. `None` kommt
    /// nicht vor, jede Kennung hat auf der anderen Ebene dieselbe Nummer.
    #[expect(
        clippy::too_many_lines,
        reason = "ein Feld des Modells je Zeile, jedes für sich einfach"
    )]
    pub(crate) fn als_beschreibung(self) -> Option<Modell<Bausteinebene>> {
        let g = |id: GroesseId| Some(id.auf::<Bausteinebene>());
        let a = |id: AuswahlId| Some(id.auf::<Bausteinebene>());
        let ursprung = |u: Option<Ursprung>| {
            u.map(|u| Ursprung {
                teil: u.teil.auf(),
                name: u.name,
            })
        };
        let auf_teile = |l: Vec<TeilId>| l.into_iter().map(TeilId::auf).collect();
        Some(Modell {
            groessen: self.groessen.umgewandelt(Some)?,
            bloecke: self.bloecke.umgewandelt(|b| {
                Some(Block {
                    inhalt: b.inhalt.umbenannt(&g, &a)?,
                    name: b.name,
                })
            })?,
            punkte: Vec::new(),
            datenreihen: TypVec::neu(),
            groesse_namen: auf_karte(self.groesse_namen),
            block_namen: auf_karte(self.block_namen),
            block_kompakt: auf_karte(self.block_kompakt),
            datenreihe_namen: std::collections::HashMap::new(),
            groesse_ursprung: self.groesse_ursprung.into_iter().map(ursprung).collect(),
            block_ursprung: self.block_ursprung.into_iter().map(ursprung).collect(),
            teile: self.teile.umgewandelt(|t| {
                Some(TeilKnoten {
                    name: t.name,
                    baustein: t.baustein,
                    baustein_id: t.baustein_id,
                    pfad: auf_teile(t.pfad),
                    kinder: auf_teile(t.kinder),
                    groessen: t.groessen.into_iter().map(GroesseId::auf).collect(),
                    bloecke: t.bloecke.into_iter().map(BlockId::auf).collect(),
                    gleichgesetzt: t
                        .gleichgesetzt
                        .into_iter()
                        .map(|(n, id)| (n, id.auf()))
                        .collect(),
                    gleichgesetzte_wahlen: t
                        .gleichgesetzte_wahlen
                        .into_iter()
                        .map(|(n, id)| (n, id.auf()))
                        .collect(),
                })
            })?,
            auswahlen: self.auswahlen.umgewandelt(Some)?,
            auswahl_namen: auf_karte(self.auswahl_namen),
            kataloge: self
                .kataloge
                .into_iter()
                .map(|k| Katalog {
                    auswahl: k.auswahl.auf(),
                    spalten: k
                        .spalten
                        .into_iter()
                        .map(|(g, b)| (g.auf(), b.auf()))
                        .collect(),
                    einheiten: k.einheiten,
                    streuungen: k.streuungen,
                    freigaben: k.freigaben,
                    nennwerte: k.nennwerte,
                })
                .collect(),
            ketten: self
                .ketten
                .into_iter()
                .map(|k| Kette {
                    aussen: k.aussen.auf(),
                    innen: k.innen.auf(),
                    stelle: k.stelle,
                    zeilen: k.zeilen,
                })
                .collect(),
            skizzenplaetze: self
                .skizzenplaetze
                .into_iter()
                .map(|p| Skizzenplatz {
                    auswahl: p.auswahl.auf(),
                    name: p.name,
                    beschreibung: p.beschreibung,
                    stelle: p.stelle,
                    skizzen: p.skizzen,
                    bloecke: p.bloecke.into_iter().map(BlockId::auf).collect(),
                })
                .collect(),
            fundorte: self.fundorte,
            fragen: Vec::new(),
            bausteine: TypVec::neu(),
            laeufe: self.laeufe.umbenannt(&g)?,
            feldsystem: crate::feld::Feldsystem::default(),
            zeit: None,
            ruhend: std::collections::HashSet::new(),
            nur_mit_spanne: Vec::new(),
            anfangswerte: Vec::new(),
            speicher: false,
            werkzeuge: self
                .werkzeuge
                .into_iter()
                .map(|w| crate::werkzeug::Werkzeugeintrag {
                    kopf: w.kopf,
                    block: w.block,
                    groessen: w.groessen.into_iter().map(GroesseId::auf).collect(),
                    bloecke: w.bloecke.into_iter().map(BlockId::auf).collect(),
                    blockzeilen: w.blockzeilen,
                })
                .collect(),
            werkzeug_je_groesse: self
                .werkzeug_je_groesse
                .into_iter()
                .map(|(g, nr)| (GroesseId::auf(g), nr))
                .collect(),
            werkzeug_je_block: self
                .werkzeug_je_block
                .into_iter()
                .map(|(b, nr)| (BlockId::auf(b), nr))
                .collect(),
            abgesenkt: self.abgesenkt.into_iter().map(BlockId::auf).collect(),
            abtastungen: self.abtastungen.into_iter().map(Abtastung::auf).collect(),
            formelableitungen: Vec::new(),
            abtastbloecke: self
                .abtastbloecke
                .into_iter()
                .map(|(b, a)| (BlockId::auf(b), a))
                .collect(),
            gruppen: self
                .gruppen
                .into_iter()
                .map(crate::gruppe::Gruppe::auf)
                .collect(),
            gruppe_je_block: self
                .gruppe_je_block
                .into_iter()
                .map(|(b, nr)| (BlockId::auf(b), nr))
                .collect(),
            gruppen_namen: self.gruppen_namen,
            formelbloecke: self
                .formelbloecke
                .into_iter()
                .map(|(b, (g, f))| (BlockId::auf(b), (GroesseId::auf(g), f)))
                .collect(),
            buendel: self
                .buendel
                .iter()
                .map(|b| b.umbenannt(b.name.clone(), &g, b.teil.map(TeilId::auf)))
                .collect::<Option<_>>()?,
            buendel_namen: self.buendel_namen,
            knoten: crate::anschlussart::knoten_auf(&self.knoten),
            anschlussarten: Vec::new(),
            verbindungen: Vec::new(),
        })
    }
}

/// Eine Namenskarte auf der anderen Ebene.
fn auf_karte<I: Kennung, J: Kennung>(
    karte: std::collections::HashMap<String, I>,
) -> std::collections::HashMap<String, J> {
    karte
        .into_iter()
        .filter_map(|(name, id)| Some((name, J::aus_nummer(id.nummer())?)))
        .collect()
}
