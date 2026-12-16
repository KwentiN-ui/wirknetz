//! Stellen im Text einer `.wn`-Datei.
//!
//! Eine [`Stelle`] trifft ein Stück einer Zeile: Zeile und Spalte ab 1, Spalte und Länge in
//! Zeichen (Unicode-Skalarwerte, nicht Bytes; ein kombinierendes Zeichen zählt als eigenes
//! Zeichen). Eine [`Spanne`] umfasst die Zeilen eines mehrzeiligen Elements. Woher ein
//! Element des Modells stammt, sagt sein [`Fundort`], abgefragt über
//! [`crate::Modell::stelle`] mit einem [`Element`].
//!
//! Die Typen stehen in diesem Modul und nicht an der Wurzel des Crates, weil dort
//! [`crate::verlauf::Stelle`] und [`crate::verlauf::Spanne`] schon andere Dinge heißen.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use crate::ausdruck::gefaltet;

use crate::id::{
    AuswahlId, BlockId, DatenreiheId, Ebene, GroesseId, GruppenId, Kennung, Modellebene, TeilId,
};

/// Eine Datei, die ein Modell liest: die gelesene Datei selbst ([`Datei::HAUPT`]) oder eine
/// über `import` genutzte. Ihren Pfad nennen [`crate::Gelesen::dateien`] und
/// [`crate::Modell::dateien`] unter [`Datei::nummer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Datei(pub(crate) usize);

impl Datei {
    /// Die gelesene Datei selbst.
    pub const HAUPT: Self = Self(0);

    /// Platz in der Liste der Dateien.
    #[must_use]
    pub fn nummer(self) -> usize {
        self.0
    }
}

/// Ein Stück einer Zeile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Stelle {
    /// Die Datei, in der das Stück steht.
    pub datei: Datei,
    /// Zeile, ab 1.
    pub zeile: usize,
    /// Spalte des ersten Zeichens, ab 1, in Zeichen.
    pub spalte: usize,
    /// Länge in Zeichen; 0 für eine Stelle zwischen zwei Zeichen (etwa am Zeilenende).
    pub laenge: usize,
}

impl fmt::Display for Stelle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        schreibe!(
            f,
            "Zeile {}, Spalte {}",
            "line {}, column {}",
            self.zeile,
            self.spalte
        )
    }
}

/// Die Zeilen eines Elements, erste und letzte eingeschlossen, ab 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Spanne {
    /// Erste Zeile.
    pub erste: usize,
    /// Letzte Zeile.
    pub letzte: usize,
}

/// Ein Ort zwischen zwei Zeichen des Texts: vor dem Zeichen in dieser Zeile und Spalte.
/// Zeile und Spalte ab 1, die Spalte in Zeichen wie bei [`Stelle`]. Die Spalte nach dem
/// letzten Zeichen einer Zeile ist der Ort vor ihrem Zeilenende.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Textort {
    /// Zeile, ab 1.
    pub zeile: usize,
    /// Spalte, ab 1, in Zeichen.
    pub spalte: usize,
}

/// Ein Stück Text von einem Ort bis vor einen zweiten, auch über Zeilen hinweg. Sind beide
/// gleich, ist es die Stelle zwischen zwei Zeichen (zum Einfügen).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Textspanne {
    /// Ort des ersten Zeichens.
    pub von: Textort,
    /// Ort nach dem letzten Zeichen.
    pub bis: Textort,
}

impl From<Stelle> for Textspanne {
    fn from(stelle: Stelle) -> Self {
        Self {
            von: Textort {
                zeile: stelle.zeile,
                spalte: stelle.spalte,
            },
            bis: Textort {
                zeile: stelle.zeile,
                spalte: stelle.spalte + stelle.laenge,
            },
        }
    }
}

impl Stelle {
    /// Ob der Ort in dieser Zeile auf dem Stück oder direkt an seinem Rand liegt (die
    /// Schreibmarke hinter dem letzten Zeichen zählt dazu).
    #[must_use]
    pub fn trifft(&self, ort: Textort) -> bool {
        self.zeile == ort.zeile
            && self.spalte <= ort.spalte
            && ort.spalte <= self.spalte + self.laenge
    }
}

/// Herkunft eines Elements im Text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fundort {
    /// Der Name des Elements in seiner Kopfzeile.
    pub name: Stelle,
    /// Die Zeilen des Elements (Kopf und die Zeilen, die zu ihm gehören).
    pub zeilen: Spanne,
    /// Für ein Element aus einem Baustein die Namen der Teile, die ihn einsetzen, das
    /// innerste zuerst. `name` und `zeilen` liegen dann im Baustein. Leer für Elemente, die
    /// direkt im Modell stehen.
    pub teile: Box<[Stelle]>,
}

impl Fundort {
    /// Derselbe Fundort, eingesetzt durch ein weiteres (äußeres) Teil.
    pub(crate) fn durch(&self, teil: Stelle) -> Self {
        let mut teile = Vec::with_capacity(self.teile.len() + 1);
        teile.extend_from_slice(&self.teile);
        teile.push(teil);
        Self {
            name: self.name,
            zeilen: self.zeilen,
            teile: teile.into(),
        }
    }
}

/// Was ein Paar `name = wert` in der Zeile eines Punkts setzt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Punkteintrag {
    /// Den Wert einer Größe.
    Wert(GroesseId),
    /// Die gewählte Zeile einer Auswahl oder eines Katalogs.
    Wahl(AuswahlId),
}

/// Ein Paar `name = wert` in der Zeile eines Punkts mit seinen Stellen im Text
/// ([`crate::Modell::punktpaare`]): Von einer Zelle im Gitter der Punkte führt `wert` in
/// den Text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Punktpaar {
    /// Die Größe oder Auswahl, die das Paar setzt.
    pub eintrag: Punkteintrag,
    /// Das ganze Paar `name = wert`.
    pub paar: Stelle,
    /// Der Name der Größe oder Auswahl, wie er im Punkt steht (auch ein Pfad `s1.n`).
    pub name: Stelle,
    /// Der Wert (die Zahl, wie sie geschrieben ist) oder der Name der gewählten Zeile.
    pub wert: Stelle,
}

/// Die Stellen eines Katalogs im Text ([`crate::Modell::katalogstellen`]): Von einer Zelle
/// im Gitter der Kataloge führt das in den Text.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Katalogstellen {
    /// Je Spalte der Name ihrer Größe im Kopf, in der Reihenfolge der Spalten.
    pub spalten: Vec<Stelle>,
    /// Je Zeile ihre Stellen, in der Reihenfolge der Zeilen.
    pub zeilen: Vec<Katalogzeilenstellen>,
}

/// Die Stellen einer Zeile eines Katalogs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Katalogzeilenstellen {
    /// Der Name der Zeile.
    pub name: Stelle,
    /// Je Spalte der Wert, wie er geschrieben ist.
    pub werte: Vec<Stelle>,
}

/// Die Fundorte der Elemente eines Modells, je Art nach Nummer der Kennung.
#[derive(Debug, Default, Clone)]
pub(crate) struct Fundorte {
    groessen: Vec<Option<Fundort>>,
    bloecke: Vec<Option<Fundort>>,
    punkte: Vec<Option<Fundort>>,
    datenreihen: Vec<Option<Fundort>>,
    auswahlen: Vec<Option<Fundort>>,
    teile: Vec<Option<Fundort>>,
    gruppen: Vec<Option<Fundort>>,
    /// Je Teil (nach Nummer) die Übergaben seiner Zeile: gefalteter Name innen und die
    /// Stelle des Paars `innen = außen`.
    uebergaben: Vec<Vec<(Arc<str>, Stelle)>>,
    /// Je Punkt (nach seinem Platz) die Paare seiner Zeile in der Reihenfolge des Texts.
    punktpaare: Vec<Vec<Punktpaar>>,
    /// Je Auswahl (nach Nummer) die Stellen ihres Katalogs; `None` für eine Auswahl ohne
    /// Spalten.
    kataloge: Vec<Option<Katalogstellen>>,
    /// Nach gefaltetem Namen.
    bausteine: HashMap<String, Fundort>,
    /// Pfade der Dateien nach [`Datei::nummer`].
    pub(crate) dateien: Vec<String>,
}

impl Fundorte {
    /// Legt die Stellen der Übergaben des Teils mit dieser Nummer ab.
    pub(crate) fn setze_uebergaben(&mut self, teil: usize, stellen: Vec<(Arc<str>, Stelle)>) {
        if stellen.is_empty() {
            return;
        }
        if self.uebergaben.len() <= teil {
            self.uebergaben.resize(teil + 1, Vec::new());
        }
        if let Some(platz) = self.uebergaben.get_mut(teil) {
            *platz = stellen;
        }
    }

    /// Die Stellen der Übergaben des Teils mit dieser Nummer.
    pub(crate) fn uebergaben(&self, teil: usize) -> &[(Arc<str>, Stelle)] {
        self.uebergaben.get(teil).map_or(&[], Vec::as_slice)
    }

    /// Legt die Paare des Punkts an diesem Platz ab.
    pub(crate) fn setze_punktpaare(&mut self, punkt: usize, paare: Vec<Punktpaar>) {
        if self.punktpaare.len() <= punkt {
            self.punktpaare.resize(punkt + 1, Vec::new());
        }
        if let Some(platz) = self.punktpaare.get_mut(punkt) {
            *platz = paare;
        }
    }

    /// Legt die Stellen des Katalogs mit dieser Nummer seiner Auswahl ab.
    pub(crate) fn setze_katalog(&mut self, auswahl: usize, stellen: Katalogstellen) {
        if self.kataloge.len() <= auswahl {
            self.kataloge.resize(auswahl + 1, None);
        }
        if let Some(platz) = self.kataloge.get_mut(auswahl) {
            *platz = Some(stellen);
        }
    }

    /// Die Stellen des Katalogs mit dieser Nummer seiner Auswahl.
    pub(crate) fn katalog(&self, auswahl: usize) -> Option<&Katalogstellen> {
        self.kataloge.get(auswahl)?.as_ref()
    }

    /// Die Paare des Punkts an diesem Platz.
    pub(crate) fn punktpaare(&self, punkt: usize) -> &[Punktpaar] {
        self.punktpaare.get(punkt).map_or(&[], Vec::as_slice)
    }

    /// Legt den Fundort eines Elements ab.
    pub(crate) fn setze<E: Ebene>(&mut self, element: Element<'_, E>, fundort: Fundort) {
        let (liste, nummer) = match element {
            Element::Groesse(id) => (&mut self.groessen, id.nummer()),
            Element::Block(id) => (&mut self.bloecke, id.nummer()),
            Element::Punkt(i) => (&mut self.punkte, i),
            Element::Datenreihe(id) => (&mut self.datenreihen, id.nummer()),
            Element::Auswahl(id) => (&mut self.auswahlen, id.nummer()),
            Element::Teil(id) => (&mut self.teile, id.nummer()),
            Element::Gruppe(id) => (&mut self.gruppen, id.nummer()),
            Element::Baustein(name) => {
                self.bausteine
                    .insert(gefaltet(name.trim()).into_owned(), fundort);
                return;
            }
        };
        if liste.len() <= nummer {
            liste.resize(nummer + 1, None);
        }
        if let Some(platz) = liste.get_mut(nummer) {
            *platz = Some(fundort);
        }
    }

    /// Fundort eines Elements, wenn es aus einem Text stammt.
    pub(crate) fn von<E: Ebene>(&self, element: Element<'_, E>) -> Option<&Fundort> {
        let (liste, nummer) = match element {
            Element::Groesse(id) => (&self.groessen, id.nummer()),
            Element::Block(id) => (&self.bloecke, id.nummer()),
            Element::Punkt(i) => (&self.punkte, i),
            Element::Datenreihe(id) => (&self.datenreihen, id.nummer()),
            Element::Auswahl(id) => (&self.auswahlen, id.nummer()),
            Element::Teil(id) => (&self.teile, id.nummer()),
            Element::Gruppe(id) => (&self.gruppen, id.nummer()),
            Element::Baustein(name) => return self.bausteine.get(gefaltet(name.trim()).as_ref()),
        };
        liste.get(nummer).and_then(Option::as_ref)
    }
}

/// Ein Element des Modells oder der Beschreibung eines Bausteins (Ebene `E`, siehe
/// [`crate::id::Ebene`]), nach dessen Stelle gefragt wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Element<'a, E: Ebene = Modellebene> {
    /// Eine Größe.
    Groesse(GroesseId<E>),
    /// Ein Block jeder Wissensform (auch Fallblock, Stufentabelle, Kennlinie und die
    /// Spalten eines Katalogs, diese mit der Stelle des Katalogs).
    Block(BlockId<E>),
    /// Ein Punkt, nach seinem Platz in [`crate::Modell::punkte`].
    Punkt(usize),
    /// Eine Datenreihe (ihre Zeile `data`).
    Datenreihe(DatenreiheId),
    /// Eine Auswahl oder ein Katalog mit seinen Zeilen.
    Auswahl(AuswahlId<E>),
    /// Ein Teil (seine Zeile `part`).
    Teil(TeilId<E>),
    /// Ein Baustein nach Namen, von `component` bis `end`.
    Baustein(&'a str),
    /// Ein Block mit mehreren Zeilen: Kopf und Folgezeilen ([`crate::gruppe`]).
    Gruppe(GruppenId<E>),
}

/// Zeilenanfänge eines Texts: macht aus einem Stück des Texts eine [`Stelle`].
pub(crate) struct Karte<'a> {
    datei: Datei,
    text: &'a str,
    /// Byte, an dem jede Zeile beginnt.
    anfaenge: Vec<usize>,
}

impl<'a> Karte<'a> {
    pub(crate) fn neu(text: &'a str, datei: Datei) -> Self {
        let mut anfaenge = Vec::with_capacity(text.len() / 24 + 1);
        anfaenge.push(0);
        anfaenge.extend(
            text.bytes()
                .enumerate()
                .filter(|&(_, b)| b == b'\n')
                .map(|(i, _)| i + 1),
        );
        Self {
            datei,
            text,
            anfaenge,
        }
    }

    /// Byte, an dem `stueck` im Text beginnt; `None`, wenn es kein Stück dieses Texts ist.
    fn versatz(&self, stueck: &str) -> Option<usize> {
        let anfang = self.text.as_ptr().addr();
        let von = stueck.as_ptr().addr().checked_sub(anfang)?;
        (von + stueck.len() <= self.text.len()).then_some(von)
    }

    /// Stelle eines Stücks dieses Texts; `None` für ein Stück eines anderen Texts.
    fn stelle(&self, stueck: &str) -> Option<Stelle> {
        let von = self.versatz(stueck)?;
        let zeile = self.anfaenge.partition_point(|&a| a <= von);
        let anfang = self
            .anfaenge
            .get(zeile.saturating_sub(1))
            .copied()
            .unwrap_or(0);
        let spalte = self.text.get(anfang..von).map_or(0, |t| t.chars().count()) + 1;
        Some(Stelle {
            datei: self.datei,
            zeile,
            spalte,
            laenge: stueck.chars().count(),
        })
    }
}

/// Die Karten aller Dateien, die ein Modell liest.
pub(crate) struct Karten<'a>(Vec<Karte<'a>>);

impl<'a> Karten<'a> {
    /// Karten der Texte, je Text mit seiner Nummer als [`Datei`].
    pub(crate) fn neu(texte: impl IntoIterator<Item = &'a str>) -> Self {
        Self(
            texte
                .into_iter()
                .enumerate()
                .map(|(i, text)| Karte::neu(text, Datei(i)))
                .collect(),
        )
    }

    /// Stelle eines Stücks eines der Texte. Ein Stück eines anderen Texts gibt die erste
    /// Zeile der Hauptdatei (das kommt im Leser nicht vor).
    pub(crate) fn stelle(&self, stueck: &str) -> Stelle {
        if let Some(stelle) = self.0.iter().find_map(|k| k.stelle(stueck)) {
            return stelle;
        }
        debug_assert!(false, "Stück stammt aus keinem der Texte");
        Stelle {
            datei: Datei::HAUPT,
            zeile: 1,
            spalte: 1,
            laenge: 0,
        }
    }

    /// Stelle `zeichen` Zeichen nach dem Beginn von `stueck`, `laenge` Zeichen lang.
    pub(crate) fn stelle_in(&self, stueck: &str, zeichen: usize, laenge: usize) -> Stelle {
        let basis = self.stelle(stueck);
        Stelle {
            spalte: basis.spalte + zeichen,
            laenge,
            ..basis
        }
    }
}

/// Das Stück von `von` bis zum Ende von `upto` in `integer`; beide müssen Stücke von `integer` sein,
/// sonst `integer`.
pub(crate) fn umfasst<'a>(ganz: &'a str, von: &str, bis: &str) -> &'a str {
    let anfang = ganz.as_ptr().addr();
    let a = von.as_ptr().addr().checked_sub(anfang);
    let e = (bis.as_ptr().addr() + bis.len()).checked_sub(anfang);
    match (a, e) {
        (Some(a), Some(e)) if a <= e => ganz.get(a..e).unwrap_or(ganz),
        _ => ganz,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spalten_in_zeichen() {
        let text = "quantity a [1] 0..\r\nblock Größe: ä = b\n\tx";
        let karte = Karten::neu([text]);
        let ae = text.find('ä').unwrap();
        let s = karte.stelle(text.get(ae..ae + 'ä'.len_utf8()).unwrap());
        assert_eq!((s.zeile, s.spalte, s.laenge), (2, 14, 1));
        let x = text.rfind('x').unwrap();
        let s = karte.stelle(text.get(x..).unwrap());
        assert_eq!((s.zeile, s.spalte, s.laenge), (3, 2, 1));
    }
}
