//! Die Elemente, die im Bild einer Ebene liegen ([`crate::bild`]).

use super::{Inhalt, Modell};
use crate::ausdruck::gefaltet;
use crate::bild::{Bildart, Bildelement};
use crate::id::{Ebene, GruppenId, Kennung, WerkzeugId};

impl<E: Ebene> Modell<E> {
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
                    && !self.gruppe_je_block.contains_key(id)
            })
            .map(|(id, _)| Bildelement::Block(id));
        let werkzeuge = (0..self.werkzeuge.len())
            .filter_map(WerkzeugId::aus_nummer)
            .map(Bildelement::Werkzeug);
        let gruppen = (0..self.gruppen.len())
            .filter_map(GruppenId::aus_nummer)
            .map(Bildelement::Gruppe);
        groessen
            .chain(auswahlen)
            .chain(teile)
            .chain(bloecke)
            .chain(gruppen)
            .chain(werkzeuge)
    }

    /// Art und Name eines Elements, wie sein Wort und sein Name im Text stehen; `None` für
    /// eine fremde Kennung.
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
            Bildelement::Gruppe(id) => Some((Bildart::Gruppe, self.gruppe(id)?.name())),
            Bildelement::Werkzeug(id) => {
                let w = self.werkzeuge.get(id.nummer())?;
                Some((Bildart::Werkzeug(w.kopf.art), w.kopf.name.as_str()))
            }
        }
    }

    /// Das Element dieser Ebene mit dieser Art und diesem Namen.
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
            Bildart::Gruppe => self.gruppe_id(name).map(Bildelement::Gruppe),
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
