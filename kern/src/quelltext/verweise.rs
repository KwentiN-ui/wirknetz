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

/// Ein Name, den eine gespeicherte Frage nennt, mit der Rolle, in der er dasteht.
#[derive(Debug, Clone, Copy)]
enum Fragename<'a> {
    /// Eine Größe (`known`, `find`, `range`, `goal`, …).
    Groesse(&'a str),
    /// Ein Block unter `checks`.
    Nachweis(&'a str),
    /// Eine Wahl unter `known`: Auswahl und Zeile.
    Wahl(&'a str, &'a str),
}

impl Fragename<'_> {
    /// Der Name, wie er in der Rückmeldung steht.
    fn text(self) -> String {
        match self {
            Self::Groesse(n) | Self::Nachweis(n) => n.trim().to_owned(),
            Self::Wahl(a, z) => format!("{} {}", a.trim(), z.trim()),
        }
    }
}

/// Der Entwurf ohne jeden Eintrag, den `behalte` verwirft, und die Namen der
/// weggenommenen Einträge (ein Name, der in mehreren Zeilen steht, einmal).
fn filtere(
    e: &Frageentwurf,
    mut behalte: impl FnMut(Fragename<'_>) -> bool,
) -> (Frageentwurf, Vec<String>) {
    let mut weg: Vec<String> = Vec::new();
    let mut pruefe = |n: Fragename<'_>| {
        let ja = behalte(n);
        if !ja {
            let t = n.text();
            if !weg.contains(&t) {
                weg.push(t);
            }
        }
        ja
    };
    let mut g = |n: &str| pruefe(Fragename::Groesse(n));
    let bekannt = e.bekannt.iter().filter(|(n, _)| g(n)).cloned().collect();
    let bereiche = e.bereiche.iter().filter(|(n, _)| g(n)).cloned().collect();
    let streuungen = e.streuungen.iter().filter(|(n, _)| g(n)).cloned().collect();
    let konstanten = e.konstanten.iter().filter(|n| g(n)).cloned().collect();
    let gesucht = e.gesucht.iter().filter(|n| g(n)).cloned().collect();
    let ziel = e.ziel.clone().filter(|(n, _)| g(n));
    let optimiert = e.optimiert.iter().filter(|(n, _)| g(n)).cloned().collect();
    let auslegungsfaelle = e
        .auslegungsfaelle
        .iter()
        .map(|(f, werte)| {
            (
                f.clone(),
                werte.iter().filter(|(n, _)| g(n)).cloned().collect(),
            )
        })
        .collect();
    let nachweise = e
        .nachweise
        .iter()
        .filter(|n| pruefe(Fragename::Nachweis(n)))
        .cloned()
        .collect();
    let wahlen = e
        .wahlen
        .iter()
        .filter(|(a, z)| pruefe(Fragename::Wahl(a, z)))
        .cloned()
        .collect();
    let neu = Frageentwurf {
        bekannt,
        bereiche,
        streuungen,
        konstanten,
        gesucht,
        nachweise,
        wahlen,
        ziel,
        optimiert,
        auslegungsfaelle,
        ..e.clone()
    };
    (neu, weg)
}

/// Der Entwurf ohne jeden Eintrag, der `ziel` oder etwas darin nennt, und die Namen der
/// weggenommenen Einträge.
fn ohne_ziel(e: &Frageentwurf, ziel: &str) -> (Frageentwurf, Vec<String>) {
    filtere(e, |n| match n {
        Fragename::Groesse(n) | Fragename::Nachweis(n) | Fragename::Wahl(n, _) => {
            !trifft(&gefaltet(n.trim()), ziel)
        }
    })
}

/// Was eine gespeicherte Frage nennt, das es im Modell nicht gibt, nach ihren Hindernissen.
#[derive(Default)]
struct Fehlend {
    groessen: Vec<String>,
    nachweise: Vec<String>,
    punkt: bool,
    auswahlen: Vec<String>,
    zeilen: Vec<(String, String)>,
}

impl Fehlend {
    fn von(f: &crate::GespeicherteFrage) -> Self {
        use crate::bild::Hinweisursache;
        use crate::frage::Fragehindernis as H;
        let gf = |n: &str| gefaltet(n.trim()).into_owned();
        let zeile = |z: &str| gefaltet(z.trim().trim_matches('"')).into_owned();
        let mut aus = Self::default();
        for h in f.hindernisse() {
            let Hinweisursache::Frage { hindernis, .. } = &h.ursache else {
                continue;
            };
            match hindernis {
                H::UnbekannteGroesse { name } => aus.groessen.push(gf(name)),
                H::UnbekannterNachweis { name } => aus.nachweise.push(gf(name)),
                H::UnbekannterPunkt { .. } => aus.punkt = true,
                H::UnbekannteAuswahl { name } | H::UnbekannterName { name } => {
                    aus.auswahlen.push(gf(name));
                }
                H::UnbekannteZeile { auswahl, zeile: z } => {
                    aus.zeilen.push((gf(auswahl), zeile(z)));
                }
                _ => {}
            }
        }
        aus
    }

    fn ist_leer(&self) -> bool {
        self.groessen.is_empty()
            && self.nachweise.is_empty()
            && !self.punkt
            && self.auswahlen.is_empty()
            && self.zeilen.is_empty()
    }

    fn behalte(&self, n: Fragename<'_>) -> bool {
        let gf = |n: &str| gefaltet(n.trim()).into_owned();
        match n {
            Fragename::Groesse(n) => !self.groessen.contains(&gf(n)),
            Fragename::Nachweis(n) => !self.nachweise.contains(&gf(n)),
            Fragename::Wahl(a, z) => {
                let (a, z) = (gf(a), gefaltet(z.trim().trim_matches('"')).into_owned());
                !self.auswahlen.contains(&a) && !self.zeilen.iter().any(|w| w.0 == a && w.1 == z)
            }
        }
    }
}

impl Quelltext {
    /// Nimmt aus den gespeicherten Fragen der Datei, was es im Modell nicht (mehr) gibt:
    /// Größen, Nachweise, den Startpunkt, Auswahlen und Zeilen, etwa nach dem Löschen oder
    /// Umbenennen in der Codeansicht. Gibt je weggenommenem Eintrag Frage und Name. Nur
    /// bei einem Text ohne Lesefehler (sonst fehlen Elemente nur, weil sie fehlerhaft sind).
    pub fn raeume_fragen(&mut self) -> Vec<(String, String)> {
        let mut weg: Vec<(String, String)> = Vec::new();
        // Ein Hindernis kann ein anderes verdecken: bis nichts mehr geht, höchstens ein paar
        // Runden.
        for _ in 0..4 {
            let gelesen = self.modell();
            if !gelesen.fehler.is_empty() {
                break;
            }
            let Some(modell) = gelesen.modell else {
                break;
            };
            let mut weiter = false;
            for f in modell.fragen() {
                if f.stelle().name.datei != crate::textstelle::Datei::HAUPT {
                    continue;
                }
                let fehlt = Fehlend::von(f);
                if fehlt.ist_leer() {
                    continue;
                }
                let Some(alt) = self.frage_entwurf(f.name()) else {
                    continue;
                };
                let (mut neu, mut namen) = filtere(&alt, |n| fehlt.behalte(n));
                if fehlt.punkt
                    && let Some(p) = neu.start.take()
                {
                    namen.push(p.trim().to_owned());
                }
                if namen.is_empty() || self.setze_frage(&neu).is_err() {
                    continue;
                }
                weiter = true;
                weg.extend(namen.into_iter().map(|n| (f.name().to_owned(), n)));
            }
            if !weiter {
                break;
            }
        }
        weg
    }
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
