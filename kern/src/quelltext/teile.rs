//! Teile verbinden, trennen und über Dateien einsetzen: Befehle an den Übergaben einer
//! Zeile `part x: B (innen = aussen)`.
//!
//! Im Bild ist eine Übergabe die Linie von einem Anschluss eines Teils zu einer Größe der
//! Ebene, und eine Linie zwischen zwei Anschlüssen ist eine Größe der Ebene, an der beide
//! Teile hängen (das "Netz"). Die Befehle hier machen aus so einer Geste eine Änderung am
//! Text:
//! - [`Quelltext::verbinde`] setzt eine Größe oder Auswahl eines Teils einer Größe der
//!   Ebene gleich,
//! - [`Quelltext::verbinde_teile`] verbindet zwei Teile über eine Größe der Ebene und legt
//!   sie an, wenn noch keine da ist,
//! - [`Quelltext::trenne`] nimmt eine Übergabe weg,
//! - [`Quelltext::fuege_teil_ein`] setzt ein Teil ein, dessen Baustein in einer anderen
//!   Datei liegt, und schreibt die `import`-Zeile dazu.
//!
//! Verbinden und Trennen lesen kein Modell und sind linear in der Länge des Texts. Sie
//! prüfen, dass die Ebene, das Teil und beide Namen da sind, dass Größe zu Größe und
//! Auswahl zu Auswahl kommt und dass zwei Größen dieselbe Einheit haben (der Vergleich des
//! Lesers; eine Geste im Bild soll kein Modell mit Lesefehler hinterlassen). Die Einheit
//! bleibt nur ungeprüft, wenn die Zeile einer der beiden Größen selbst nicht lesbar ist.
//! Arten, Bereiche, Wertemengen und die Zeilen zweier Auswahlen prüfen die Befehle nicht;
//! einen Widerspruch dort meldet das Lesen wie bei jedem Text
//! ([`crate::BausteinFehler`]). Sie ändern nur die
//! Zeile des Teils (und für eine neue Größe deren Zeile und ihre Lagezeile); alles andere
//! bleibt zeichengenau. Bei einem Fehler ist der Quelltext unverändert.
//!
//! Was im Modell wo hängt, sagt [`crate::Modell::uebergaben`].

use std::collections::HashMap;

use super::{
    Aenderungsfehler, Elementart, Platz, Quelltext, Stueck, Stueckart, Umbenennung, Ziel, gliedere,
    kopfname_stueck, nennungen_der_zeile, rohzeilen,
};
use crate::ausdruck::gefaltet;
use crate::baustein::lies_teil_kopf;
use crate::bibliothek::{
    Fehlend, Namen, NutzeFehler, Quelle, Verbund, lade_in, loese_auf, ordner_von, relativ,
    zerlege_import,
};
use crate::entwurf::Entwurf;
use crate::lesen::{Fehlerart, LeseFehler, LeseUrsache, erstes_wort, lies_groesse, ohne_kommentar};
use crate::modell::Groesse;
use crate::textstelle::{Datei, Stelle};

/// Eine Größe (oder Auswahl) eines Teils: der Name des Teils auf seiner Ebene und der Name
/// in seinem Baustein.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Teilgroesse<'a> {
    /// Name des Teils.
    pub teil: &'a str,
    /// Name der Größe im Baustein des Teils.
    pub groesse: &'a str,
}

/// Ergebnis von [`Quelltext::verbinde`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verbunden {
    /// Was vorher an dieser Größe des Teils übergeben war, wie es im Text stand; `None`,
    /// wenn sie noch nicht übergeben war.
    pub vorher: Option<String>,
}

/// Ergebnis von [`Quelltext::verbinde_teile`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verbindung {
    /// Die Größe der Ebene, an der jetzt beide hängen, wie sie im Text steht.
    pub groesse: String,
    /// Der Platz der Größe, wenn der Befehl sie angelegt hat.
    pub angelegt: Option<Platz>,
    /// Hingen beide schon an verschiedenen Größen, hängt die zweite jetzt an der Größe
    /// der ersten: was vorher an der zweiten übergeben war.
    pub ersetzt: Option<String>,
}

/// Ergebnis von [`Quelltext::trenne`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Getrennt {
    /// Was übergeben war, wie es im Text stand.
    pub aussen: String,
    /// Ob das eine Größe der Ebene ist, die jetzt nirgends mehr verwendet wird (kein
    /// Block, kein Teil, kein Punkt, keine Datenreihe nennt sie). Der Befehl entfernt sie
    /// nicht; die Oberfläche bietet es an ([`Quelltext::entferne`]).
    pub ohne_verwendung: bool,
}

/// Ergebnis von [`Quelltext::fuege_teil_ein`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Eingesetzt {
    /// Platz des neuen Teils.
    pub platz: Platz,
    /// Der Pfad der `import`-Zeile, die neu ist oder den Baustein dazubekam, wie er im
    /// Text steht; `None`, wenn die Datei den Baustein schon sah.
    pub nutze: Option<String>,
}

/// Ein Paar `innen = aussen` in der Zeile eines Teils, als Bytes der Zeile.
pub(super) struct Paar {
    ganz: (usize, usize),
    /// Name innen, gefaltet.
    pub(super) innen: String,
    pub(super) aussen: (usize, usize),
}

/// Die Zeile eines Teils, zerlegt.
pub(super) struct Teilzeile {
    /// Name des Bausteins, gefaltet.
    pub(super) baustein: String,
    /// Byte hinter dem Namen des Bausteins.
    nach_baustein: usize,
    /// Bytes der Klammern `(` und `)`.
    klammer: Option<(usize, usize)>,
    pub(super) paare: Vec<Paar>,
}

/// Byte, an dem `part` in `integer` beginnt.
fn versatz(ganz: &str, teil: &str) -> usize {
    teil.as_ptr().addr().saturating_sub(ganz.as_ptr().addr())
}

fn spanne(ganz: &str, teil: &str) -> (usize, usize) {
    let von = versatz(ganz, teil);
    (von, von + teil.len())
}

impl Teilzeile {
    /// Zerlegt den Text eines Stücks `part`. `None`, wenn die Zeile nicht lesbar ist.
    pub(super) fn lies(text: &str) -> Option<Self> {
        // Ohne Kommentar und ohne den Anhang `@ x, y {…}` am Ende der Zeile.
        let inhalt = crate::metadaten::teile(text).into_iter().next()?.kopf;
        let (_, rest) = erstes_wort(inhalt);
        let kopf = lies_teil_kopf(rest).ok()?;
        let (_, nach_baustein) = spanne(text, kopf.baustein);
        let ende = versatz(text, inhalt) + inhalt.len();
        let klammer = text
            .get(nach_baustein..ende)
            .and_then(|t| t.find('('))
            .map(|auf| (nach_baustein + auf, ende.saturating_sub(1)));
        let mut paare = Vec::new();
        for bindung in kopf.bindungen() {
            let (ganz, innen, aussen) = bindung.ok()?;
            paare.push(Paar {
                ganz: spanne(text, ganz),
                innen: gefaltet(innen).into_owned(),
                aussen: spanne(text, aussen),
            });
        }
        Some(Self {
            baustein: gefaltet(kopf.baustein).into_owned(),
            nach_baustein,
            klammer,
            paare,
        })
    }

    /// Was an `innen` (gefaltet) übergeben ist.
    pub(super) fn aussen<'t>(&self, text: &'t str, innen: &str) -> Option<&'t str> {
        let paar = self.paare.iter().find(|p| p.innen == innen)?;
        text.get(paar.aussen.0..paar.aussen.1)
    }

    /// Der Text der Zeile mit der Übergabe `innen = aussen`: ersetzt, wenn `innen` schon
    /// übergeben ist, sonst als letztes Paar.
    pub(super) fn mit(&self, text: &str, innen: &str, aussen: &str) -> String {
        let innen_gefaltet = gefaltet(innen);
        let (von, bis, neu) = match (
            self.paare
                .iter()
                .find(|p| p.innen == innen_gefaltet.as_ref()),
            self.paare.last(),
            self.klammer,
        ) {
            (Some(paar), _, _) => (paar.aussen.0, paar.aussen.1, aussen.to_owned()),
            (None, Some(letztes), _) => (
                letztes.ganz.1,
                letztes.ganz.1,
                format!(", {innen} = {aussen}"),
            ),
            (None, None, Some((auf, zu))) => (auf + 1, zu, format!("{innen} = {aussen}")),
            (None, None, None) => (
                self.nach_baustein,
                self.nach_baustein,
                format!(" ({innen} = {aussen})"),
            ),
        };
        ersetzt(text, von, bis, &neu)
    }

    /// Der Text der Zeile ohne die Übergabe von `innen` (gefaltet); mit der letzten gehen
    /// die Klammern.
    pub(super) fn ohne(&self, text: &str, innen: &str) -> Option<String> {
        let k = self.paare.iter().position(|p| p.innen == innen)?;
        let paar = self.paare.get(k)?;
        let davor = k.checked_sub(1).and_then(|i| self.paare.get(i));
        let (von, bis) = match (davor, self.paare.get(k + 1), self.klammer) {
            (Some(davor), _, _) => (davor.ganz.1, paar.ganz.1),
            (None, Some(danach), _) => (paar.ganz.0, danach.ganz.0),
            (None, None, Some((_, zu))) => (self.nach_baustein, zu + 1),
            (None, None, None) => paar.ganz,
        };
        Some(ersetzt(text, von, bis, ""))
    }
}

/// `text` mit `neu` an der Stelle der Bytes `von..bis`.
pub(super) fn ersetzt(text: &str, von: usize, bis: usize, neu: &str) -> String {
    let mut aus = String::with_capacity(text.len() + neu.len());
    aus.push_str(text.get(..von).unwrap_or_default());
    aus.push_str(neu);
    aus.push_str(text.get(bis..).unwrap_or_default());
    aus
}

/// Ein Name einer Ebene: seine Art und seine Zeile.
pub(super) struct Fund {
    pub(super) art: Elementart,
    pub(super) text: String,
}

impl Fund {
    /// Die Größe, aus ihrer Zeile gelesen; `None` für eine Auswahl, einen Katalog, ein
    /// Teil oder eine unlesbare Zeile.
    pub(super) fn groesse(&self) -> Option<Groesse> {
        if self.art != Elementart::Groesse {
            return None;
        }
        let inhalt = ohne_kommentar(self.text.trim_end_matches(['\n', '\r'])).trim();
        lies_groesse(erstes_wort(inhalt).1).ok()
    }

    /// Die Art eines Anschlusses mit Art (`port a: Flange`), wie sie dasteht; `None` für
    /// alles andere.
    pub(super) fn anschlussart(&self) -> Option<String> {
        if self.art != Elementart::Groesse {
            return None;
        }
        let inhalt = ohne_kommentar(self.text.trim_end_matches(['\n', '\r'])).trim();
        let (wort, rest) = erstes_wort(inhalt);
        if wort != "port" {
            return None;
        }
        let (_, art) = crate::lesen::buendelzeile(rest)?;
        let art = art.split_whitespace().next()?;
        Some(art.to_owned())
    }
}

/// Prüft, dass zwei Enden dieselbe Anschlussart haben oder beide keine. Gibt zurück, ob
/// es Anschlüsse mit Art sind.
fn pruefe_anschlussart(
    (innen, von_innen): (&str, &Fund),
    (aussen, von_aussen): (&str, &Fund),
) -> Result<bool, Aenderungsfehler> {
    match (von_innen.anschlussart(), von_aussen.anschlussart()) {
        (None, None) => Ok(false),
        (Some(a), Some(b)) if gefaltet(&a) == gefaltet(&b) => Ok(true),
        (a, b) => Err(Aenderungsfehler::AnschlussartUngleich {
            innen: innen.trim().to_owned(),
            aussen: aussen.trim().to_owned(),
            arten: Box::new([a, b]),
        }),
    }
}

/// Prüft, dass zwei Größen dieselbe Einheit haben, wie der Leser an einer Übergabe.
fn pruefe_einheit(
    (innen, von_innen): (&str, &Groesse),
    (aussen, von_aussen): (&str, &Groesse),
) -> Result<(), Aenderungsfehler> {
    if von_innen.umrechnung_nach(von_aussen).is_some() {
        return Ok(());
    }
    Err(Aenderungsfehler::EinheitUngleich {
        innen: innen.trim().to_owned(),
        aussen: aussen.trim().to_owned(),
        einheiten: Box::new([
            von_innen.einheit().to_owned(),
            von_aussen.einheit().to_owned(),
        ]),
    })
}

/// Die Arten, die sich die Namen einer Ebene teilen.
pub(super) const BENANNT: [Elementart; 4] = [
    Elementart::Groesse,
    Elementart::Auswahl,
    Elementart::Katalog,
    Elementart::Teil,
];

fn finde_in(stuecke: &[Stueck], ebene: Option<&str>, name: &str) -> Option<Fund> {
    stuecke.iter().find_map(|s| {
        let k = s.schluessel()?;
        (BENANNT.contains(&k.art) && k.name == name && k.baustein.as_deref() == ebene).then(|| {
            Fund {
                art: k.art,
                text: s.text.clone(),
            }
        })
    })
}

fn unbekannt(name: &str) -> Aenderungsfehler {
    Aenderungsfehler::UnbekannterName {
        name: name.trim().to_owned(),
    }
}

impl Quelltext {
    /// Die Größe, die Auswahl, der Katalog oder das Teil mit dem gefalteten Namen `name`
    /// auf der Ebene `ebene` (gefaltet), in dieser Datei oder, für einen Baustein, in
    /// einer genutzten.
    fn suche(&self, ebene: Option<&str>, name: &str) -> Option<Fund> {
        finde_in(&self.stuecke, ebene, name).or_else(|| {
            ebene?;
            self.bibliothek
                .values()
                .find_map(|text| finde_in(&gliedere(&rohzeilen(text), None), ebene, name))
        })
    }

    /// Löst einen Namen oder Pfad (`s1.n`) von der Ebene `ebene` aus auf: Teile führen in
    /// ihren Baustein, das letzte Glied ist eine Größe, eine Auswahl oder ein Katalog.
    pub(super) fn loese(&self, ebene: Option<&str>, pfad: &str) -> Option<Fund> {
        let mut sicht = ebene.map(str::to_owned);
        let mut glieder = pfad.trim().split('.').peekable();
        while let Some(glied) = glieder.next() {
            let fund = self.suche(sicht.as_deref(), &gefaltet(glied.trim()))?;
            if glieder.peek().is_none() {
                return (fund.art != Elementart::Teil).then_some(fund);
            }
            if fund.art != Elementart::Teil {
                return None;
            }
            sicht = Some(Teilzeile::lies(&fund.text)?.baustein);
        }
        None
    }

    /// Platz und zerlegte Zeile des Teils `part` auf der Ebene `ebene` (gefaltet).
    pub(super) fn teilzeile(
        &self,
        ebene: Option<&str>,
        teil: &str,
    ) -> Result<(usize, Teilzeile), Aenderungsfehler> {
        let platz = self
            .finde(Elementart::Teil, teil, ebene)
            .ok_or_else(|| unbekannt(teil))?;
        let zeile = self
            .stuecke
            .get(platz.0)
            .and_then(|s| Teilzeile::lies(&s.text))
            .ok_or_else(|| Aenderungsfehler::TeilUnlesbar {
                name: teil.trim().to_owned(),
            })?;
        Ok((platz.0, zeile))
    }

    /// Setzt die Größe oder Auswahl `innen` des Teils `part` der Größe oder Auswahl
    /// `aussen` der Ebene gleich: schreibt die Übergabe `innen = aussen` in die Zeile des
    /// Teils oder ersetzt, was dort an `innen` übergeben war (das Ergebnis nennt es).
    /// `ebene` ist der Name des Bausteins, in dem das Teil steht, oder `None` für die
    /// oberste Ebene der Datei. `aussen` ist ein Name der Ebene oder ein Pfad in ein
    /// anderes Teil (`s1.n`). Nur die Zeile des Teils ändert sich.
    ///
    /// # Errors
    /// [`Aenderungsfehler::InAndererDatei`] und [`Aenderungsfehler::UnbekannterBaustein`]
    /// für die Ebene; [`Aenderungsfehler::UnbekannterName`] für ein Teil, das nicht auf
    /// der Ebene steht, eine Größe, die sein Baustein nicht hat, oder einen Namen, den die
    /// Ebene nicht hat; [`Aenderungsfehler::TeilUnlesbar`];
    /// [`Aenderungsfehler::UngleicheArt`] für Größe gegen Auswahl;
    /// [`Aenderungsfehler::EinheitUngleich`] für zwei Größen verschiedener Einheit.
    pub fn verbinde(
        &mut self,
        ebene: Option<&str>,
        teil: &str,
        innen: &str,
        aussen: &str,
    ) -> Result<Verbunden, Aenderungsfehler> {
        let ebene = self.ebene(ebene)?.map(|(name, _)| name);
        self.verbinde_in(ebene.as_deref(), teil, innen, aussen)
    }

    /// [`Quelltext::verbinde`] auf der geprüften Ebene `ebene` (gefaltet).
    fn verbinde_in(
        &mut self,
        ebene: Option<&str>,
        teil: &str,
        innen: &str,
        aussen: &str,
    ) -> Result<Verbunden, Aenderungsfehler> {
        let (platz, zeile) = self.teilzeile(ebene, teil)?;
        let (innen, aussen) = (innen.trim(), aussen.trim());
        let fund_innen = self
            .loese(Some(&zeile.baustein), innen)
            .ok_or_else(|| unbekannt(innen))?;
        let fund_aussen = self.loese(ebene, aussen).ok_or_else(|| unbekannt(aussen))?;
        let mit_art = pruefe_anschlussart((innen, &fund_innen), (aussen, &fund_aussen))?;
        if !mit_art
            && (fund_innen.art == Elementart::Groesse) != (fund_aussen.art == Elementart::Groesse)
        {
            return Err(Aenderungsfehler::UngleicheArt {
                innen: innen.to_owned(),
                aussen: aussen.to_owned(),
            });
        }
        if let (false, Some(von_innen), Some(von_aussen)) =
            (mit_art, fund_innen.groesse(), fund_aussen.groesse())
        {
            pruefe_einheit((innen, &von_innen), (aussen, &von_aussen))?;
        }
        let stueck = self
            .stuecke
            .get_mut(platz)
            .ok_or(Aenderungsfehler::KeinPlatz {
                platz: Platz(platz),
            })?;
        let vorher = zeile
            .aussen(&stueck.text, &gefaltet(innen))
            .map(str::to_owned);
        stueck.text = zeile.mit(&stueck.text, innen, aussen);
        Ok(Verbunden { vorher })
    }

    /// Verbindet die Größe `a.groesse` des Teils `a.teil` mit der Größe `b.groesse` des
    /// Teils `b.teil` derselben Ebene: Beide hängen danach an derselben Größe der Ebene.
    /// - Hängt eine der beiden schon an einer Größe, hängt die andere dazu.
    /// - Hängen beide schon an verschiedenen, hängt `b` danach an der Größe von `a`
    ///   ([`Verbindung::ersetzt`] nennt, was dort stand).
    /// - Sonst legt der Befehl eine neue Größe der Ebene an und übergibt sie an beide: ihr
    ///   Name ist der nächste freie nach dem Namen der Größe von `a`
    ///   ([`Quelltext::freier_name`]), Einheit und Beschreibung kommen von dort, ebenso
    ///   die Art, wenn die Größe von `b` ihr nicht widerspricht. Sie steht bei den Größen
    ///   der Ebene.
    ///
    /// Zwei Anschlüsse mit Art (`port a: Flange`) verbinden sich ohne Größe der Ebene, denn
    /// der Knoten fasst alle so verbundenen Anschlüsse zusammen: Das spätere der beiden
    /// Teile bekommt den Pfad des früheren übergeben (`f2 (a = f1.b)`; ein Teil nennt nur
    /// Teile vor ihm). Hängt das spätere schon und das frühe nicht, hängt sich das frühe an
    /// dasselbe, wenn das vor ihm steht; sonst wird die Übergabe des späteren ersetzt.
    /// [`Verbindung::groesse`] nennt den übergebenen Pfad.
    ///
    /// Ein Zug, ein Stand.
    ///
    /// # Errors
    /// Wie [`Quelltext::verbinde`]; dazu [`Aenderungsfehler::NurGroessen`], wenn eine neue
    /// Größe nötig wäre und eine der beiden eine Auswahl ist;
    /// [`Aenderungsfehler::AnschlussartUngleich`] für zwei Anschlüsse verschiedener Art
    /// oder einen Anschluss mit Art gegen eine Größe.
    pub fn verbinde_teile(
        &mut self,
        ebene: Option<&str>,
        a: Teilgroesse<'_>,
        b: Teilgroesse<'_>,
    ) -> Result<Verbindung, Aenderungsfehler> {
        let name = self.ebene(ebene)?.map(|(name, _)| name);
        let name = name.as_deref();
        let fund = |q: &Self, an: Teilgroesse<'_>| -> Result<Fund, Aenderungsfehler> {
            let (_, zeile) = q.teilzeile(name, an.teil)?;
            q.loese(Some(&zeile.baustein), an.groesse)
                .ok_or_else(|| unbekannt(an.groesse))
        };
        let (fund_a, fund_b) = (fund(self, a)?, fund(self, b)?);
        if pruefe_anschlussart((a.groesse, &fund_a), (b.groesse, &fund_b))? {
            return self.verbinde_anschluesse(name, a, b);
        }
        let haengt = |q: &Self, an: Teilgroesse<'_>| -> Result<Option<String>, Aenderungsfehler> {
            let (platz, zeile) = q.teilzeile(name, an.teil)?;
            q.loese(Some(&zeile.baustein), an.groesse)
                .ok_or_else(|| unbekannt(an.groesse))?;
            Ok(q.stuecke.get(platz).and_then(|s| {
                zeile
                    .aussen(&s.text, &gefaltet(an.groesse.trim()))
                    .map(str::to_owned)
            }))
        };
        match (haengt(self, a)?, haengt(self, b)?) {
            (Some(x), Some(y)) if gefaltet(&x) == gefaltet(&y) => Ok(Verbindung {
                groesse: x,
                angelegt: None,
                ersetzt: None,
            }),
            (Some(x), _) => {
                let ersetzt = self.verbinde_in(name, b.teil, b.groesse, &x)?.vorher;
                Ok(Verbindung {
                    groesse: x,
                    angelegt: None,
                    ersetzt,
                })
            }
            (None, Some(y)) => {
                self.verbinde_in(name, a.teil, a.groesse, &y)?;
                Ok(Verbindung {
                    groesse: y,
                    angelegt: None,
                    ersetzt: None,
                })
            }
            (None, None) => {
                // Teile und Größen sind geprüft: Nach dem Anlegen kann nichts mehr scheitern,
                // der Stand bleibt ganz oder gar nicht.
                let neue = self.netzgroesse(name, a, b)?;
                let groesse = neue.name().to_owned();
                let platz = self.fuege_entwurf_ein_aus(ebene, &Entwurf::Groesse(neue), false)?;
                self.verbinde_in(name, a.teil, a.groesse, &groesse)?;
                self.verbinde_in(name, b.teil, b.groesse, &groesse)?;
                Ok(Verbindung {
                    groesse,
                    angelegt: Some(platz),
                    ersetzt: None,
                })
            }
        }
    }

    /// [`Quelltext::verbinde_teile`] für zwei Anschlüsse mit Art derselben Art auf der
    /// geprüften Ebene `ebene` (gefaltet).
    fn verbinde_anschluesse(
        &mut self,
        ebene: Option<&str>,
        a: Teilgroesse<'_>,
        b: Teilgroesse<'_>,
    ) -> Result<Verbindung, Aenderungsfehler> {
        // Ein Teil kann nur Teile nennen, die vor ihm stehen: Geschrieben wird in die
        // Zeile des späteren.
        let platz_a = self.teilzeile(ebene, a.teil)?.0;
        let platz_b = self.teilzeile(ebene, b.teil)?.0;
        let (frueh, spaet) = if platz_b < platz_a { (b, a) } else { (a, b) };
        let pfad = |an: Teilgroesse<'_>| format!("{}.{}", an.teil.trim(), an.groesse.trim());
        let (pfad_frueh, pfad_spaet) = (pfad(frueh), pfad(spaet));
        let haengt = |an: Teilgroesse<'_>| -> Result<(usize, Option<String>), Aenderungsfehler> {
            let (platz, zeile) = self.teilzeile(ebene, an.teil)?;
            let aussen = self.stuecke.get(platz).and_then(|s| {
                zeile
                    .aussen(&s.text, &gefaltet(an.groesse.trim()))
                    .map(str::to_owned)
            });
            Ok((platz, aussen))
        };
        let ((platz_frueh, an_frueh), (_, an_spaet)) = (haengt(frueh)?, haengt(spaet)?);
        let gleich =
            |x: &Option<String>, y: &str| x.as_deref().is_some_and(|x| gefaltet(x) == gefaltet(y));
        let schon = if gleich(&an_spaet, &pfad_frueh) {
            Some(pfad_frueh.clone())
        } else if gleich(&an_frueh, &pfad_spaet) {
            Some(pfad_spaet.clone())
        } else {
            an_frueh.clone().filter(|x| gleich(&an_spaet, x))
        };
        if let Some(groesse) = schon {
            return Ok(Verbindung {
                groesse,
                angelegt: None,
                ersetzt: None,
            });
        }
        // Hängt das spätere schon und das frühe nicht, hängt sich das frühe an dasselbe,
        // wenn das vor ihm steht (ein eigener Anschluss der Ebene oder ein früheres Teil).
        if let (None, Some(x)) = (&an_frueh, &an_spaet) {
            let davor = match x.split_once('.') {
                None => true,
                Some((teil, _)) => self
                    .teilzeile(ebene, teil)
                    .is_ok_and(|(platz, _)| platz < platz_frueh),
            };
            if davor {
                let x = x.clone();
                self.verbinde_in(ebene, frueh.teil, frueh.groesse, &x)?;
                return Ok(Verbindung {
                    groesse: x,
                    angelegt: None,
                    ersetzt: None,
                });
            }
        }
        let ersetzt = self
            .verbinde_in(ebene, spaet.teil, spaet.groesse, &pfad_frueh)?
            .vorher;
        Ok(Verbindung {
            groesse: pfad_frueh,
            angelegt: None,
            ersetzt,
        })
    }

    /// Die neue Größe der Ebene `ebene` (gefaltet) zwischen den Größen `a` und `b` zweier
    /// Teile.
    fn netzgroesse(
        &self,
        ebene: Option<&str>,
        a: Teilgroesse<'_>,
        b: Teilgroesse<'_>,
    ) -> Result<Groesse, Aenderungsfehler> {
        let innere = |an: Teilgroesse<'_>| -> Result<Groesse, Aenderungsfehler> {
            let (_, zeile) = self.teilzeile(ebene, an.teil)?;
            let fund = self
                .loese(Some(&zeile.baustein), an.groesse)
                .ok_or_else(|| unbekannt(an.groesse))?;
            if fund.art != Elementart::Groesse {
                return Err(Aenderungsfehler::NurGroessen {
                    name: an.groesse.trim().to_owned(),
                });
            }
            fund.groesse().ok_or_else(|| unbekannt(an.groesse))
        };
        let (von_a, von_b) = (innere(a)?, innere(b)?);
        pruefe_einheit((a.groesse, &von_a), (b.groesse, &von_b))?;
        let name = self
            .freier_name(ebene, Elementart::Groesse, von_a.name())
            .ok_or_else(|| Aenderungsfehler::UngueltigerName {
                name: von_a.name().to_owned(),
            })?;
        let mut neue = Groesse::neu(name, von_a.einheit());
        if let Some(beschreibung) = von_a.beschreibungen().cloned() {
            neue = neue.mit_beschreibung(beschreibung);
        }
        Ok(neue)
    }

    /// Entfernt die Übergabe der Größe oder Auswahl `innen` aus der Zeile des Teils
    /// `part`; mit der letzten Übergabe gehen die Klammern. Das Ergebnis nennt, was
    /// übergeben war, und ob das eine Größe der Ebene ist, die jetzt keine Verwendung
    /// mehr hat. Nur die Zeile des Teils ändert sich.
    ///
    /// # Errors
    /// Für Ebene und Teil wie [`Quelltext::verbinde`];
    /// [`Aenderungsfehler::KeineUebergabe`], wenn das Teil `innen` nicht übergibt.
    pub fn trenne(
        &mut self,
        ebene: Option<&str>,
        teil: &str,
        innen: &str,
    ) -> Result<Getrennt, Aenderungsfehler> {
        let ebene = self.ebene(ebene)?.map(|(name, _)| name);
        let ebene = ebene.as_deref();
        let (platz, zeile) = self.teilzeile(ebene, teil)?;
        let innen_gefaltet = gefaltet(innen.trim());
        let keine = || Aenderungsfehler::KeineUebergabe {
            teil: teil.trim().to_owned(),
            name: innen.trim().to_owned(),
        };
        let stueck = self.stuecke.get_mut(platz).ok_or_else(keine)?;
        let aussen = zeile
            .aussen(&stueck.text, &innen_gefaltet)
            .ok_or_else(keine)?
            .to_owned();
        stueck.text = zeile
            .ohne(&stueck.text, &innen_gefaltet)
            .ok_or_else(keine)?;
        let name = gefaltet(&aussen).into_owned();
        let ohne_verwendung = self
            .suche(ebene, &name)
            .is_some_and(|f| f.art == Elementart::Groesse)
            && !self.groesse_genannt(ebene, &name);
        Ok(Getrennt {
            aussen,
            ohne_verwendung,
        })
    }

    /// Ob irgendetwas auf der Ebene `ebene` die Größe `name` (beide gefaltet) nennt,
    /// außer ihrer eigenen Zeile und ihrer Lagezeile.
    pub(super) fn groesse_genannt(&self, ebene: Option<&str>, name: &str) -> bool {
        let bereich = ebene.map(str::to_owned);
        let ziel = Ziel {
            was: Umbenennung::Groesse(ebene),
            bereich: bereich.clone(),
            alt: name.to_owned(),
        };
        // Nur die Teile dieser Ebene führen von ihr weg.
        let mut teile = HashMap::new();
        teile.insert(
            bereich.clone(),
            self.stuecke
                .iter()
                .filter_map(|s| {
                    let k = s.schluessel()?;
                    (k.art == Elementart::Teil && k.baustein == bereich)
                        .then(|| Teilzeile::lies(&s.text))
                        .flatten()
                        .map(|z| (k.name.clone(), z.baustein))
                })
                .collect::<HashMap<_, _>>(),
        );
        self.stuecke.iter().any(|stueck| {
            let Some(k) = stueck.schluessel() else {
                return false;
            };
            if k.baustein != bereich
                || k.art == Elementart::Metadaten
                || (k.art == Elementart::Groesse && k.name == name)
            {
                return false;
            }
            let mut kopf: Option<&str> = None;
            stueck.text.split_inclusive('\n').any(|zeile| {
                let inhalt = ohne_kommentar(zeile.trim_end_matches(['\n', '\r'])).trim();
                if inhalt.is_empty() {
                    return false;
                }
                let kopfzeile = *kopf.get_or_insert(inhalt);
                !nennungen_der_zeile(zeile, inhalt, kopfzeile, bereich.as_ref(), &ziel, &teile)
                    .is_empty()
            })
        })
    }

    /// Fügt ein Teil aus einem Entwurf ein wie [`Quelltext::fuege_entwurf_ein`], für einen
    /// Baustein, der in der Datei `datei` liegt (Pfad ab der Wurzel von `quelle`, wie der
    /// eigene Pfad aus [`Quelltext::lies_in`]): Holt diese Datei den Baustein noch nicht,
    /// kommt sein Name an ihre `import`-Zeile für `datei` oder eine neue Zeile
    /// `import "…": Baustein` dazu, mit dem Pfad relativ zum Ordner dieser Datei
    /// (`../bibliothek/stufe.wn`). Sie steht hinter der letzten `import`-Zeile; gibt es
    /// keine, am Dateianfang hinter dem Kopfkommentar (Kommentarzeilen, denen eine
    /// Leerzeile folgt), von beidem durch eine Leerzeile getrennt. Beides ist eine
    /// Änderung, ein Stand. Liegt der Baustein in dieser Datei selbst, ist es
    /// [`Quelltext::fuege_entwurf_ein`]. Ebenso für einen Anschluss mit Art
    /// ([`Entwurf::Anschluss`]): Dann holt die Zeile die Anschlussart.
    ///
    /// # Errors
    /// Wie [`Quelltext::fuege_entwurf_ein`]; dazu [`Aenderungsfehler::Lesen`] mit
    /// [`NutzeFehler`] an der neuen Zeile, wenn es die Datei nicht gibt, ihr Pfad ungültig
    /// ist oder sie diese Datei selbst (mittelbar) nutzt ([`NutzeFehler::Kreis`]; erkannt
    /// nur, wenn der Quelltext seinen Pfad kennt).
    pub fn fuege_teil_ein(
        &mut self,
        ebene: Option<&str>,
        entwurf: &Entwurf,
        datei: &str,
        quelle: &dyn Quelle,
    ) -> Result<Eingesetzt, Aenderungsfehler> {
        let mut neu = self.clone();
        let mut nutze = None;
        let geholt = match entwurf {
            Entwurf::Teil { baustein, .. } => Some(baustein),
            Entwurf::Anschluss { art, .. } => Some(art),
            _ => None,
        };
        if let Some(baustein) = geholt
            && !datei.is_empty()
            && datei != self.pfad
            && !self.importiert(datei, baustein)
        {
            nutze = Some(neu.importiere(datei, baustein, quelle)?);
        }
        let platz = neu.fuege_entwurf_ein(ebene, entwurf)?;
        *self = neu;
        Ok(Eingesetzt { platz, nutze })
    }

    /// Holt `name` (Baustein, Anschlussart oder geteilte Laufgröße wie `Time`) aus der
    /// Datei `datei` (Pfad ab der Wurzel oder `@std/…`), wenn noch keine `import`-Zeile
    /// ihn holt. Gibt den Pfad, wie er in der Zeile steht, wenn sich etwas änderte.
    ///
    /// # Errors
    /// Die Datei lässt sich nicht holen ([`Aenderungsfehler`]).
    pub fn hole_import(
        &mut self,
        datei: &str,
        name: &str,
        quelle: &dyn Quelle,
    ) -> Result<Option<String>, Aenderungsfehler> {
        if datei == self.pfad || self.importiert(datei, name) {
            return Ok(None);
        }
        let mut neu = self.clone();
        let pfad = neu.importiere(datei, name, quelle)?;
        *self = neu;
        Ok(Some(pfad))
    }

    /// Ob eine `import`-Zeile dieser Datei den Baustein `baustein` aus der Datei `datei`
    /// (Pfad ab der Wurzel) holt, mit Namen oder mit `*`.
    pub(super) fn importiert(&self, datei: &str, baustein: &str) -> bool {
        let gesucht = gefaltet(baustein);
        self.importzeilen(datei).any(|(_, stueck)| {
            let inhalt = ohne_kommentar(stueck.text.trim_end_matches(['\n', '\r'])).trim();
            zerlege_import(erstes_wort(inhalt).1).is_ok_and(|z| match z.namen {
                Ok(Namen::Alle) => true,
                Ok(Namen::Liste(namen)) => namen
                    .iter()
                    .any(|n| n.alias.is_none() && gefaltet(n.name) == gesucht),
                Err(_) => false,
            })
        })
    }

    /// Die `import`-Zeilen außerhalb von Bausteinen, die die Datei `datei` (Pfad ab der
    /// Wurzel) nennen, mit ihrem Platz.
    fn importzeilen<'s>(&'s self, datei: &'s str) -> impl Iterator<Item = (usize, &'s Stueck)> {
        let ordner = ordner_von(&self.pfad);
        self.nutze_zeilen().filter(move |(_, stueck)| {
            let inhalt = ohne_kommentar(stueck.text.trim_end_matches(['\n', '\r'])).trim();
            let pfad = kopfname_stueck(Elementart::Nutze, erstes_wort(inhalt).1);
            loese_auf(&ordner, pfad).is_ok_and(|p| p == datei)
        })
    }

    /// Holt den Baustein `baustein` aus der Datei `datei` (Pfad ab der Wurzel von
    /// `quelle`): Hat die Datei schon eine `import`-Zeile mit Namen für sie, kommt der
    /// Name hinten dazu, sonst eine neue Zeile `import "…": Baustein`
    /// ([`Quelltext::fuege_import_ein`]). Gibt den Pfad, wie er in der Zeile steht.
    pub(super) fn importiere(
        &mut self,
        datei: &str,
        baustein: &str,
        quelle: &dyn Quelle,
    ) -> Result<String, Aenderungsfehler> {
        let pfad = relativ(&ordner_von(&self.pfad), datei);
        let zeile = self.importzeilen(datei).find_map(|(platz, stueck)| {
            let roh = stueck.text.trim_end_matches(['\n', '\r']);
            let inhalt = ohne_kommentar(roh).trim_end();
            let z = zerlege_import(erstes_wort(inhalt.trim_start()).1).ok()?;
            matches!(z.namen, Ok(Namen::Liste(_))).then(|| {
                let ende = roh.get(inhalt.len()..).unwrap_or_default();
                let zeilenende = stueck.text.get(roh.len()..).unwrap_or_default();
                (platz, format!("{inhalt}, {baustein}{ende}{zeilenende}"))
            })
        });
        if let Some((platz, text)) = zeile {
            let stuecke = gliedere(&rohzeilen(&text), None);
            self.setze(platz, platz + 1, stuecke, Some(quelle))?;
        } else {
            self.fuege_import_ein(&pfad, baustein, quelle)?;
        }
        Ok(pfad)
    }

    /// Die `import`-Zeilen außerhalb von Bausteinen mit ihrem Platz.
    fn nutze_zeilen(&self) -> impl DoubleEndedIterator<Item = (usize, &Stueck)> {
        self.stuecke.iter().enumerate().filter(|(_, s)| {
            s.schluessel()
                .is_some_and(|k| k.art == Elementart::Nutze && k.baustein.is_none())
        })
    }

    /// Fügt die Zeile `import "pfad": baustein` ein und lädt die Datei aus `quelle`.
    pub(super) fn fuege_import_ein(
        &mut self,
        pfad: &str,
        baustein: &str,
        quelle: &dyn Quelle,
    ) -> Result<(), Aenderungsfehler> {
        let zeilenende = self.zeilenende;
        let zeile = format!("import \"{pfad}\": {baustein}{zeilenende}");
        let leer = |i: usize| {
            self.stuecke
                .get(i)
                .is_none_or(|s| s.art == Stueckart::Leerzeile)
        };
        // Hinter die letzte `import`-Zeile; sonst hinter den Kopfkommentar.
        let (stelle, davor, danach) = if let Some((letzte, _)) = self.nutze_zeilen().next_back() {
            (letzte + 1, false, false)
        } else {
            let kommentare = self
                .stuecke
                .iter()
                .take_while(|s| s.art == Stueckart::Kommentar)
                .count();
            if kommentare > 0 && leer(kommentare) {
                let stelle = (kommentare + 1).min(self.stuecke.len());
                (stelle, stelle == kommentare, !leer(stelle))
            } else {
                (0, false, !leer(0))
            }
        };
        let text = format!(
            "{}{zeile}{}",
            if davor { zeilenende } else { "" },
            if danach { zeilenende } else { "" }
        );
        let stuecke = gliedere(&rohzeilen(&text), None);
        if let Some(davor) = stelle.checked_sub(1).and_then(|i| self.stuecke.get(i))
            && !davor.text.ends_with('\n')
        {
            // Der Kopfkommentar ist die letzte Zeile der Datei, ohne Zeilenende.
            let mut neu = self.clone();
            if let Some(davor) = neu.stuecke.get_mut(stelle - 1) {
                davor.text.push_str(zeilenende);
            }
            neu.fuege_import_ein(pfad, baustein, quelle)?;
            *self = neu;
            return Ok(());
        }
        // Ein Kreis über diese Datei steht als Fehler in der genutzten Datei; hier gehört
        // er an die neue Zeile.
        let mut kandidat = self.stuecke.clone();
        kandidat.splice(stelle..stelle, stuecke.iter().cloned());
        let ganz: String = kandidat.iter().map(|s| s.text.as_str()).collect();
        let verbund = Verbund(&self.bibliothek, quelle);
        let kreis = lade_in(&ganz, &self.pfad, &verbund, Fehlend::Fehlt)
            .fehler
            .into_iter()
            .find_map(|f| match f.ursache {
                NutzeFehler::Kreis { dateien }
                    if f.datei != 0 && dateien.iter().any(String::is_empty) =>
                {
                    Some(dateien)
                }
                _ => None,
            });
        if let Some(dateien) = kreis {
            return Err(Aenderungsfehler::Lesen(LeseFehler {
                stelle: Stelle {
                    datei: Datei::HAUPT,
                    zeile: 1,
                    spalte: 8,
                    laenge: pfad.chars().count(),
                },
                ursache: LeseUrsache::Nutze(NutzeFehler::Kreis { dateien }),
                art: Fehlerart::Eigen,
            }));
        }
        self.setze(stelle, stelle, stuecke, Some(quelle))
            .map_err(|fehler| match fehler {
                // Die Stelle zählt in der neuen Zeile, nicht in der Leerzeile davor.
                Aenderungsfehler::Lesen(f) if davor => Aenderungsfehler::Lesen(LeseFehler {
                    stelle: Stelle {
                        zeile: f.stelle.zeile.saturating_sub(1).max(1),
                        ..f.stelle
                    },
                    ..f
                }),
                anderer => anderer,
            })?;
        Ok(())
    }
}
