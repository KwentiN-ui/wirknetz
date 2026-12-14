//! Verweise auf ein Element, das entfernt wird: Was nur auf es zeigt (eine Übergabe an
//! ein anderes Teil, ein Wert in einem Punkt, ein Eintrag einer gespeicherten Frage), geht
//! mit ([`Quelltext::entferne_verweise`]); was es rechnend braucht (eine Formel, die es
//! nennt), sagt [`Quelltext::nennende_formeln`], damit der Befehl es ablehnen und zeigen
//! kann.

use super::punkte::Punktzeile;
use super::teile::Teilzeile;
use super::{Elementart, Quelltext, Stueck};
use crate::ausdruck::gefaltet;
use crate::frage::Frageentwurf;

/// Was [`Quelltext::entferne_verweise`] mitgenommen hat, je als kurzer Text für die
/// Rückmeldung (`spring (a = force.a)`, `Punkt Beispiel: force.F`, `Frage Netz: force.F`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mitgenommen {
    /// Gelöste Übergaben anderer Teile: Teil und Name innen.
    pub uebergaben: Vec<(String, String)>,
    /// Werte und Wahlen aus Punkten: Punkt und Name.
    pub punktwerte: Vec<(String, String)>,
    /// Einträge aus gespeicherten Fragen: Frage und Name.
    pub frageeintraege: Vec<(String, String)>,
}

impl Mitgenommen {
    /// Ob nichts mitging.
    #[must_use]
    pub fn ist_leer(&self) -> bool {
        self.uebergaben.is_empty() && self.punktwerte.is_empty() && self.frageeintraege.is_empty()
    }
}

/// Ob `name` (gefaltet) das Element `ziel` (gefaltet) ist oder darin liegt (`ziel.x`).
fn trifft(name: &str, ziel: &str) -> bool {
    name.strip_prefix(ziel)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// Ob `text` (gefaltet) den Namen `ziel` als eigenes Wort nennt, allein oder als Anfang
/// eines Pfads (`ziel.x`), nicht als Ende eines Pfads (`a.ziel`) oder Teil eines Worts.
fn nennt(text: &str, ziel: &str) -> bool {
    let ist_wort = |c: char| c.is_alphanumeric() || c == '_';
    let mut ab = 0;
    while let Some(i) = text.get(ab..).and_then(|t| t.find(ziel)) {
        let von = ab + i;
        let bis = von + ziel.len();
        let davor = text.get(..von).and_then(|t| t.chars().next_back());
        let danach = text.get(bis..).and_then(|t| t.chars().next());
        if !davor.is_some_and(|c| ist_wort(c) || c == '.') && !danach.is_some_and(ist_wort) {
            return true;
        }
        ab = bis;
    }
    false
}

fn auf_ebene(s: &Stueck, art: Elementart, ebene: Option<&str>) -> Option<String> {
    let k = s.schluessel()?;
    (k.art == art && k.baustein.as_deref() == ebene).then(|| k.name.clone())
}

impl Quelltext {
    /// Nimmt aus dem Text, was nur auf das Element `name` der Ebene `ebene` zeigt (eine
    /// Größe, ein Teil, eine Auswahl): Übergaben anderer Teile dieser Ebene an es oder in
    /// es (`a = force.a`), und auf der obersten Ebene Werte und Wahlen der Punkte und
    /// Einträge gespeicherter Fragen, die es oder etwas darin nennen. Das Element selbst
    /// bleibt; Formeln, die es nennen, auch ([`Self::nennende_formeln`]).
    pub fn entferne_verweise(&mut self, ebene: Option<&str>, name: &str) -> Mitgenommen {
        let ebene = ebene.map(|e| gefaltet(e).into_owned());
        let ebene = ebene.as_deref();
        let ziel = gefaltet(name.trim()).into_owned();
        let mut mit = Mitgenommen::default();
        let fragen: Vec<String> = self
            .stuecke
            .iter()
            .filter_map(|s| auf_ebene(s, Elementart::Frage, None))
            .collect();
        for s in &mut self.stuecke {
            if let Some(teil) = auf_ebene(s, Elementart::Teil, ebene) {
                if trifft(&teil, &ziel) {
                    continue;
                }
                while let Some(z) = Teilzeile::lies(&s.text) {
                    let Some(paar) = z.paare.iter().find(|p| {
                        s.text
                            .get(p.aussen.0..p.aussen.1)
                            .is_some_and(|a| trifft(&gefaltet(a.trim()), &ziel))
                    }) else {
                        break;
                    };
                    let innen = paar.innen.clone();
                    let Some(neu) = z.ohne(&s.text, &innen) else {
                        break;
                    };
                    s.text = neu;
                    mit.uebergaben.push((teil.clone(), innen));
                }
            } else if ebene.is_none()
                && let Some(punkt) = auf_ebene(s, Elementart::Punkt, None)
            {
                while let Some(z) = Punktzeile::lies(&s.text) {
                    let Some(k) = z.paare.iter().position(|p| trifft(p.name(), &ziel)) else {
                        break;
                    };
                    let genannt = z.paare.get(k).map(|p| p.name().to_owned());
                    let Some((von, bis)) = z.bytes_ohne(k) else {
                        break;
                    };
                    s.text = super::teile::ersetzt(&s.text, von, bis, "");
                    mit.punktwerte
                        .push((punkt.clone(), genannt.unwrap_or_default()));
                }
            }
        }
        if ebene.is_none() {
            for frage in fragen {
                let Some(alt) = self.frage_entwurf(&frage) else {
                    continue;
                };
                let (neu, weg) = ohne_ziel(&alt, &ziel);
                if weg.is_empty() || self.setze_frage(&neu).is_err() {
                    continue;
                }
                mit.frageeintraege
                    .extend(weg.into_iter().map(|n| (frage.clone(), n)));
            }
        }
        mit
    }

    /// Die Blöcke und Größen mit Formel der Ebene `ebene`, deren Text das Element `name`
    /// oder etwas darin (`name.x`) nennt, außer seiner eigenen Zeile: Sie würden ohne es
    /// einen Fehler haben.
    #[must_use]
    pub fn nennende_formeln(&self, ebene: Option<&str>, name: &str) -> Vec<(Elementart, String)> {
        let ebene = ebene.map(|e| gefaltet(e).into_owned());
        let ziel = gefaltet(name.trim()).into_owned();
        self.stuecke
            .iter()
            .filter_map(|s| {
                let k = s.schluessel()?;
                if k.baustein != ebene || !matches!(k.art, Elementart::Block | Elementart::Groesse)
                {
                    return None;
                }
                if k.name == ziel {
                    return None;
                }
                // Bei einer Größe zählt nur, was hinter `=` steht (ihre Formel).
                let text = ohne_texte(&gefaltet(&s.text));
                let formel = match k.art {
                    Elementart::Groesse => text.split_once('=')?.1.to_owned(),
                    _ => text
                        .split_once(':')
                        .map_or(text.clone(), |(_, r)| r.to_owned()),
                };
                nennt(&formel, &ziel).then(|| (k.art, k.name.clone()))
            })
            .collect()
    }
}

/// `text` ohne Kommentare und ohne das, was in Anführungszeichen steht (Beschreibungen).
fn ohne_texte(text: &str) -> String {
    let mut aus = String::with_capacity(text.len());
    for zeile in text.lines() {
        let mut drin = false;
        for c in zeile.chars() {
            match c {
                '"' => drin = !drin,
                '#' if !drin => break,
                _ if !drin => aus.push(c),
                _ => {}
            }
        }
        aus.push('\n');
    }
    aus
}

/// Der Entwurf ohne jeden Eintrag, der `ziel` oder etwas darin nennt, und die Namen der
/// weggenommenen Einträge.
fn ohne_ziel(e: &Frageentwurf, ziel: &str) -> (Frageentwurf, Vec<String>) {
    let mut weg = Vec::new();
    let mut behalte = |n: &str| {
        let t = trifft(&gefaltet(n.trim()), ziel);
        if t {
            weg.push(n.trim().to_owned());
        }
        !t
    };
    let neu = Frageentwurf {
        bekannt: e
            .bekannt
            .iter()
            .filter(|(n, _)| behalte(n))
            .cloned()
            .collect(),
        bereiche: e
            .bereiche
            .iter()
            .filter(|(n, _)| behalte(n))
            .cloned()
            .collect(),
        streuungen: e
            .streuungen
            .iter()
            .filter(|(n, _)| behalte(n))
            .cloned()
            .collect(),
        konstanten: e
            .konstanten
            .iter()
            .filter(|n| behalte(n))
            .cloned()
            .collect(),
        gesucht: e.gesucht.iter().filter(|n| behalte(n)).cloned().collect(),
        nachweise: e.nachweise.iter().filter(|n| behalte(n)).cloned().collect(),
        wahlen: e
            .wahlen
            .iter()
            .filter(|(n, _)| behalte(n))
            .cloned()
            .collect(),
        ziel: e.ziel.clone().filter(|(n, _)| behalte(n)),
        optimiert: e
            .optimiert
            .iter()
            .filter(|(n, _)| behalte(n))
            .cloned()
            .collect(),
        auslegungsfaelle: e
            .auslegungsfaelle
            .iter()
            .map(|(f, werte)| {
                (
                    f.clone(),
                    werte.iter().filter(|(n, _)| behalte(n)).cloned().collect(),
                )
            })
            .collect(),
        ..e.clone()
    };
    (neu, weg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nennt_nur_ganze_namen() {
        assert!(nennt("a = force.f * 2", "force"));
        assert!(nennt("force + 1", "force"));
        assert!(!nennt("a = myforce.f", "force"));
        assert!(!nennt("a = x.force", "force"));
        assert!(!nennt("forces", "force"));
        assert!(trifft("force.f", "force") && trifft("force", "force"));
        assert!(!trifft("forces.f", "force"));
    }
}
