//! Fragen im Text setzen und als Entwurf zurücklesen ([`crate::frage`]).

use super::{
    Aenderungsfehler, Elementart, Platz, Quelltext, Stueck, Stueckart, gliedere, rohzeilen,
};
use crate::ausdruck::gefaltet;
use crate::frage::Frageentwurf;
use crate::lesen::lies_groesse_teile;
use crate::wertangabe;

impl Quelltext {
    /// Die Einheit der Größe `name` für die Frage `entwurf`: eine Größe der Datei (auch als
    /// Pfad `s1.n`) oder eine Zusatzgröße der Frage. `None`, wenn es keine solche gibt.
    fn einheit_in_frage(&self, entwurf: &Frageentwurf, name: &str) -> Option<String> {
        let gefaltet_name = gefaltet(name.trim());
        let zusatz = entwurf.zusatzgroessen.iter().find_map(|z| {
            let (g, _) = lies_groesse_teile(z.trim()).ok()?;
            (gefaltet(g.name()) == gefaltet_name).then(|| g.einheit().to_owned())
        });
        zusatz.or_else(|| Some(self.loese(None, name)?.groesse()?.einheit().to_owned()))
    }

    /// Der Entwurf mit der Einheit der Größe an jedem Wert, der eine braucht und keine
    /// trägt ([`crate::wertangabe`]): `known`, `range`, `optimize`, `designcase`.
    fn frage_mit_einheiten(&self, entwurf: &Frageentwurf) -> Frageentwurf {
        let einheit = |name: &str| self.einheit_in_frage(entwurf, name);
        let wert = |(name, w): &(String, String)| {
            let w = einheit(name).map_or_else(|| w.clone(), |e| wertangabe::mit_einheit(w, &e));
            (name.clone(), w)
        };
        let spanne = |(name, bereich): &(String, Option<(String, String)>)| {
            let bereich = bereich.as_ref().map(|(von, bis)| {
                match (
                    einheit(name),
                    wertangabe::teile(von).1,
                    wertangabe::teile(bis).1,
                ) {
                    (Some(e), None, None) => (von.clone(), wertangabe::mit_einheit(bis, &e)),
                    _ => (von.clone(), bis.clone()),
                }
            });
            (name.clone(), bereich)
        };
        Frageentwurf {
            bekannt: entwurf.bekannt.iter().map(wert).collect(),
            bereiche: entwurf.bereiche.iter().map(spanne).collect(),
            optimiert: entwurf.optimiert.iter().map(spanne).collect(),
            auslegungsfaelle: entwurf
                .auslegungsfaelle
                .iter()
                .map(|(name, werte)| (name.clone(), werte.iter().map(wert).collect()))
                .collect(),
            ..entwurf.clone()
        }
    }

    /// Schreibt eine Frage als Abschnitt `question` in den Text und gibt ihren Platz. Gibt es
    /// eine Frage dieses Namens, wird ihr Abschnitt ersetzt; Kommentare über ihrer
    /// Kopfzeile bleiben, Kommentare im Abschnitt gehen. Eine neue Frage kommt hinter die
    /// letzte Frage, sonst hinter den letzten Punkt, sonst ans Ende der obersten Ebene vor
    /// den Abschnitt `layout`, durch eine Leerzeile abgesetzt. Der Text ist der des Entwurfs
    /// ([`Frageentwurf::text`]), wie der Formatierer ihn schreibt.
    ///
    /// Was die Frage nicht stellbar macht (ein unbekannter Name, bekannt und gesucht
    /// zugleich, …), verhindert das Setzen nicht: Es steht danach als Hinweis am Modell
    /// ([`crate::GespeicherteFrage::hindernisse`]).
    ///
    /// # Errors
    /// [`Aenderungsfehler::Zeilenumbruch`] für einen Namen oder Wert mit Zeilenumbruch,
    /// [`Aenderungsfehler::KeinElement`], wenn der Entwurf nicht genau einen Abschnitt
    /// ergibt (etwa `end` oder `question` in einem Zusatzblock), [`Aenderungsfehler::Lesen`]
    /// für einen Schreibfehler im Abschnitt (ungültiger Name der Frage, unlesbarer Wert,
    /// unlesbare Zusatzgröße, …). Der Quelltext ist dann unverändert.
    pub fn setze_frage(&mut self, entwurf: &Frageentwurf) -> Result<Platz, Aenderungsfehler> {
        if let Some(text) = entwurf
            .einzeilige()
            .into_iter()
            .find(|t| t.contains(['\n', '\r']))
        {
            return Err(Aenderungsfehler::Zeilenumbruch {
                text: text.to_owned(),
            });
        }
        // Durch den Formatierer: Die Zeilen unter einem Fallblock, einer Stufentabelle oder
        // einer Kennlinie stehen dann in ihren Spalten.
        let zeilenende = match self.zeilenende {
            "" => "\n",
            ende => ende,
        };
        let entwurf = &self.frage_mit_einheiten(entwurf);
        let roh = Self::lies(&entwurf.text(zeilenende));
        let text = roh.formatiert_bei(&[]).text;
        let stuecke = gliedere(&rohzeilen(&text), None);
        let passt = matches!(
            stuecke.as_slice(),
            [einziges] if einziges.schluessel().is_some_and(|k| k.art == Elementart::Frage)
        );
        if !passt {
            return Err(Aenderungsfehler::KeinElement {
                stuecke: stuecke.len(),
            });
        }
        let mut neu = self.clone();
        if let Some(platz) = self.finde(Elementart::Frage, &entwurf.name, None) {
            neu.setze(platz.0, platz.0 + 1, stuecke, None)?;
            *self = neu;
            return Ok(platz);
        }
        let oben = |s: &Stueck, art: Elementart| {
            s.schluessel()
                .is_some_and(|k| k.art == art && k.baustein.is_none())
        };
        let letztes = |art: Elementart| neu.stuecke.iter().rposition(|s| oben(s, art));
        let stelle = match (
            letztes(Elementart::Frage).or_else(|| letztes(Elementart::Punkt)),
            neu.abschnitt(None),
        ) {
            (Some(letztes), _) => letztes + 1,
            // Vor den Abschnitt und die Leerzeile, die ihn vom Rest trennt.
            (None, Some(bild)) => {
                let davor_leer = bild > 0
                    && neu
                        .stuecke
                        .get(bild - 1)
                        .is_some_and(|s| s.art == Stueckart::Leerzeile);
                bild - usize::from(davor_leer)
            }
            (None, None) => neu
                .stuecke
                .iter()
                .rposition(|s| s.art != Stueckart::Leerzeile)
                .map_or(0, |i| i + 1),
        };
        if let Some(davor) = stelle.checked_sub(1).and_then(|i| neu.stuecke.get_mut(i))
            && !davor.text.ends_with('\n')
        {
            davor.text.push_str(neu.zeilenende);
        }
        let leerzeile = || Stueck {
            art: Stueckart::Leerzeile,
            text: neu.zeilenende.to_owned(),
        };
        let leer = |i: Option<usize>| {
            i.and_then(|i| neu.stuecke.get(i))
                .is_none_or(|s| s.art == Stueckart::Leerzeile)
        };
        // Eine Leerzeile davor (außer am Anfang der Datei) und eine danach, wenn etwas
        // folgt.
        let mut einsatz = Vec::with_capacity(3);
        let mut versatz = 0;
        if stelle > 0 && !leer(stelle.checked_sub(1)) {
            einsatz.push(leerzeile());
            versatz = 1;
        }
        einsatz.extend(stuecke);
        if stelle < neu.stuecke.len() && !leer(Some(stelle)) {
            einsatz.push(leerzeile());
        }
        neu.setze(stelle, stelle, einsatz, None)?;
        *self = neu;
        Ok(Platz(stelle + versatz))
    }

    /// Die Frage dieses Namens als Entwurf, aus ihrem Abschnitt gelesen; die Angaben
    /// stehen darin, wie sie im Text stehen. `None`, wenn es sie nicht gibt oder ihr
    /// Abschnitt einen Schreibfehler hat. Kommentare im Abschnitt trägt der Entwurf nicht.
    #[must_use]
    pub fn frage_entwurf(&self, name: &str) -> Option<Frageentwurf> {
        let platz = self.finde(Elementart::Frage, name, None)?;
        Frageentwurf::aus_text(self.stuecke.get(platz.0)?.text())
    }
}
