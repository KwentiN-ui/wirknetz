//! Die Ebene eines Befehls und wo ihre Abschnitte beginnen.

use super::{Aenderungsfehler, Elementart, Quelltext};
use crate::ausdruck::gefaltet;

impl Quelltext {
    /// Prüft die Ebene eines Befehls: `None` ist die oberste Ebene der Datei, sonst der
    /// Baustein dieses Namens in dieser Datei. Gibt den gefalteten Namen und den Platz der
    /// Kopfzeile.
    pub(super) fn ebene(
        &self,
        ebene: Option<&str>,
    ) -> Result<Option<(String, usize)>, Aenderungsfehler> {
        let Some(name) = ebene else { return Ok(None) };
        let gefaltet = gefaltet(name.trim()).into_owned();
        if let Some(platz) = self.finde(Elementart::Baustein, name, None) {
            return Ok(Some((gefaltet, platz.0)));
        }
        Err(match self.datei_mit_baustein(&gefaltet) {
            Some(datei) => Aenderungsfehler::InAndererDatei {
                name: name.to_owned(),
                datei: datei.to_owned(),
            },
            None => Aenderungsfehler::UnbekannterBaustein {
                name: name.to_owned(),
            },
        })
    }

    /// Platz des Abschnitts `symbol` der Ebene: Davor stehen ihre Elemente.
    pub(super) fn abschnitt(&self, ebene: Option<&str>) -> Option<usize> {
        self.stuecke.iter().position(|s| {
            s.schluessel()
                .is_some_and(|k| k.art == Elementart::Symbol && k.baustein.as_deref() == ebene)
        })
    }
}
