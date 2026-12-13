//! Die Lage im Bild als Teil des Modells: die Elemente einer Ebene und ihr Ort aus dem
//! Abschnitt `layout` ([`crate::bild`]).

use super::{Inhalt, Modell};
use crate::ausdruck::gefaltet;
use crate::bild::{Bildart, Bildelement, Lage};
use crate::id::{Ebene, Kennung, WerkzeugId};

impl<E: Ebene> Modell<E> {
    /// Die Lage der Elemente dieser Ebene, wie sie im Abschnitt `layout` steht: für das
    /// Modell die oberste Ebene der gelesenen Datei, für die Beschreibung eines Bausteins
    /// ([`crate::Baustein::beschreibung`]) dessen Ebene, auch wenn er aus einer genutzten
    /// Datei stammt. Leer ohne Abschnitt und für ein Modell aus dem
    /// [`super::ModellBauer`].
    #[must_use]
    pub fn lage(&self) -> &Lage<E> {
        &self.lage
    }

    pub(crate) fn setze_lage(&mut self, lage: Lage<E>) {
        self.lage = lage;
    }

    /// Die Elemente, die im Bild dieser Ebene liegen: die Größen, Auswahlen und Kataloge,
    /// Teile und Blöcke, die die Ebene selbst anlegt, in dieser Folge und je Art in der
    /// Reihenfolge der Kennungen. Was in Teilen steckt, gehört zur Ebene ihres Bausteins;
    /// die Spalten eines Katalogs liegen mit dem Katalog; die inneren Größen und Blöcke eines
    /// Werkzeugs zeigt das Werkzeug selbst.
    pub fn bildelemente(&self) -> impl Iterator<Item = Bildelement<E>> + '_ {
        let eigen = |ursprung: &[Option<_>], nummer: usize| {
            ursprung.get(nummer).is_none_or(Option::is_none)
        };
        let groessen = self
            .groessen
            .iter()
            .filter(move |(id, g)| eigen(&self.groesse_ursprung, id.nummer()) && !g.ist_innen())
            .map(|(id, _)| Bildelement::Groesse(id));
        let auswahlen = self
            .auswahlen
            .iter()
            .filter(|(_, a)| !a.name.contains('.'))
            .map(|(id, _)| Bildelement::Auswahl(id));
        let teile = self.oberste_teile().map(Bildelement::Teil);
        let bloecke = self
            .bloecke
            .iter()
            .filter(move |(id, b)| {
                eigen(&self.block_ursprung, id.nummer())
                    && !matches!(b.inhalt, Inhalt::Katalogspalte { .. })
                    && !self.werkzeug_je_block.contains_key(id)
                    && !self.abgesenkt.contains(id)
                    && !self.formelbloecke.contains_key(id)
            })
            .map(|(id, _)| Bildelement::Block(id));
        let werkzeuge = (0..self.werkzeuge.len())
            .filter_map(WerkzeugId::aus_nummer)
            .map(Bildelement::Werkzeug);
        groessen
            .chain(auswahlen)
            .chain(teile)
            .chain(bloecke)
            .chain(werkzeuge)
    }

    /// Die Elemente dieser Ebene, für die der Text keinen Ort nennt, in der Folge von
    /// [`Modell::bildelemente`]. Für sie ordnet die Oberfläche selbst an.
    #[must_use]
    pub fn ohne_ort(&self) -> Vec<Bildelement<E>> {
        self.bildelemente()
            .filter(|e| self.lage.ort(*e).is_none())
            .collect()
    }

    /// Art und Name, unter denen ein Element im Abschnitt `layout` steht; `None` für eine
    /// fremde Kennung.
    #[must_use]
    pub fn bildname(&self, element: Bildelement<E>) -> Option<(Bildart, &str)> {
        match element {
            Bildelement::Groesse(id) => Some((Bildart::Groesse, self.name(id)?)),
            Bildelement::Block(id) => Some((Bildart::Block, self.block(id)?.name())),
            Bildelement::Teil(id) => Some((Bildart::Teil, self.teil(id)?.name())),
            Bildelement::Auswahl(id) => {
                let art = if self.kataloge.iter().any(|k| k.auswahl == id) {
                    Bildart::Katalog
                } else {
                    Bildart::Auswahl
                };
                Some((art, self.auswahl(id)?.name.as_str()))
            }
            Bildelement::Werkzeug(id) => {
                let w = self.werkzeuge.get(id.nummer())?;
                Some((Bildart::Werkzeug(w.kopf.art), w.kopf.name.as_str()))
            }
        }
    }

    /// Das Element dieser Ebene mit dieser Art und diesem Namen (für Teile siehe
    /// [`crate::bild::lies_lage`], das ihre Namen einmal sammelt).
    pub(crate) fn bildelement(&self, art: Bildart, name: &str) -> Option<Bildelement<E>> {
        match art {
            Bildart::Groesse => {
                let id = self.groesse_id(name)?;
                self.groesse_ursprung
                    .get(id.nummer())
                    .is_none_or(Option::is_none)
                    .then_some(Bildelement::Groesse(id))
            }
            Bildart::Block => {
                let id = self.block_id(name)?;
                let eigen = self
                    .block_ursprung
                    .get(id.nummer())
                    .is_none_or(Option::is_none);
                let spalte = matches!(self.block(id)?.inhalt, Inhalt::Katalogspalte { .. });
                (eigen && !spalte).then_some(Bildelement::Block(id))
            }
            Bildart::Auswahl | Bildart::Katalog => {
                let id = self.auswahl_id(name)?;
                let katalog = self.kataloge.iter().any(|k| k.auswahl == id);
                let eigen = !self.auswahl(id)?.name.contains('.');
                (eigen && katalog == (art == Bildart::Katalog)).then_some(Bildelement::Auswahl(id))
            }
            Bildart::Werkzeug(werkzeugart) => {
                let name = gefaltet(name.trim());
                self.werkzeuge
                    .iter()
                    .position(|w| w.kopf.art == werkzeugart && w.kopf.name == name)
                    .and_then(WerkzeugId::aus_nummer)
                    .map(Bildelement::Werkzeug)
            }
            Bildart::Teil => {
                let name = gefaltet(name.trim());
                self.oberste_teile()
                    .find(|id| self.teil(*id).is_some_and(|t| gefaltet(t.name()) == name))
                    .map(Bildelement::Teil)
            }
        }
    }
}
