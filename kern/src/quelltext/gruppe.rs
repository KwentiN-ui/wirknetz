//! Blöcke mit mehreren Zeilen schreiben ([`crate::gruppe`]): Zeilen anfügen, ändern,
//! entfernen und verschieben, einen Block mehrzeilig oder wieder einzeilig machen, Blöcke zu
//! einer Gruppe zusammenfassen und eine Gruppe oder eine Zeile wieder in einzelne Blöcke
//! lösen.
//!
//! Jede Änderung ersetzt nur das Stück der Gruppe (oder fügt Stücke ein und nimmt sie weg);
//! alles andere bleibt zeichengenau. Ändert sich dabei der Name eines Blocks (er heißt
//! `Gruppe: Zeile`), ziehen die Zeilen `checks` der gespeicherten Fragen mit.

use std::collections::HashSet;
use std::fmt::Write as _;

use super::{
    Aenderungsfehler, Einfuegeort, Elementart, Platz, Quelltext, Schluessel, ist_gruppenkopf,
    kopf_ohne_anhang, versatz,
};
use crate::ausdruck::gefaltet;
use crate::formatieren::EINRUECKUNG;
use crate::frage::{Fragewort, Fragezeile, zerlege_zeile};
use crate::lesen::{erstes_wort, ohne_kommentar};
use crate::zeilenname::teile_einmal;

/// Was Namen von Blöcken werden: der alte Name eines Blocks oder einer Gruppe und die neuen
/// Namen, die an seine Stelle in `checks` treten.
type Plan = Vec<(String, Vec<String>)>;

/// Die Zeichen, die in einem Namen nicht stehen können.
const VERBOTEN: [char; 5] = [':', '#', '"', '\n', '\r'];

/// Name und Inhalt einer Zeile einer Gruppe und der Rest der Zeile (Leerraum, Kommentar,
/// Zeilenende).
fn zerlege_zeile_der_gruppe(zeile: &str) -> (Option<&str>, &str, &str) {
    let roh = zeile.trim_end_matches(['\n', '\r']);
    let inhalt = ohne_kommentar(roh);
    let hinten = zeile.get(inhalt.trim_end().len()..).unwrap_or_default();
    let text = inhalt.trim();
    match teile_einmal(text, ':') {
        Some((name, rest)) => (Some(name.trim()), rest.trim(), hinten),
        None => (None, text, hinten),
    }
}

fn einzug(zeile: &str) -> &str {
    zeile
        .get(..zeile.len() - zeile.trim_start().len())
        .unwrap_or_default()
}

/// Der Name des Blocks einer Zeile: `Gruppe: Zeilenname` oder `Gruppe: Inhalt`.
fn blockname(gruppe: &str, name: Option<&str>, inhalt: &str) -> String {
    let anzeige = name.map_or_else(
        || inhalt.split_whitespace().collect::<Vec<_>>().join(" "),
        str::to_owned,
    );
    format!("{gruppe}: {anzeige}")
}

fn zeile_text(einzug: &str, name: Option<&str>, inhalt: &str, hinten: &str) -> String {
    let name = name.map(|n| format!("{n}: ")).unwrap_or_default();
    format!("{einzug}{name}{inhalt}{hinten}")
}

/// Ob `name` ein Name sein kann, wie ihn eine Zeile oder ein Block trägt.
fn pruefe_name(name: &str) -> Result<(), Aenderungsfehler> {
    if name.trim().is_empty() || name.contains(VERBOTEN) {
        return Err(Aenderungsfehler::UngueltigerName {
            name: name.to_owned(),
        });
    }
    Ok(())
}

fn pruefe_zeile(name: Option<&str>, inhalt: &str) -> Result<(), Aenderungsfehler> {
    if let Some(name) = name {
        pruefe_name(name)?;
    }
    if inhalt.contains(['\n', '\r']) {
        return Err(Aenderungsfehler::Zeilenumbruch {
            text: inhalt.to_owned(),
        });
    }
    if inhalt.trim().is_empty() {
        return Err(Aenderungsfehler::LeereGruppenzeile);
    }
    // Ohne Namen darf der Inhalt keinen Doppelpunkt tragen: Sonst läse er sich als Name.
    if name.is_none() && teile_einmal(inhalt.trim(), ':').is_some() {
        return Err(Aenderungsfehler::UngueltigerName {
            name: inhalt.to_owned(),
        });
    }
    Ok(())
}

/// Ein Stück `block Name:` mit seinen Zeilen, zerlegt.
struct Gruppentext {
    /// Der Name, wie er dasteht.
    name: String,
    /// Die Zeilen mit Zeilenenden.
    zeilen: Vec<String>,
    /// Die Nummern der Zeilen im Stück, die Zeilen der Gruppe sind (ohne Kommentare und
    /// Leerzeilen).
    folge: Vec<usize>,
    /// Das Zeilenende der Datei.
    ende: &'static str,
}

impl Gruppentext {
    fn kopf(&self) -> &str {
        self.zeilen.first().map_or("", String::as_str)
    }

    /// Der Rest der Kopfzeile hinter dem Kopf: Anhang, Kommentar und Zeilenende.
    fn kopfende(&self) -> &str {
        let kopf = self.kopf();
        let ende =
            versatz(kopf, kopf_ohne_anhang(kopf)).map_or(0, |v| v + kopf_ohne_anhang(kopf).len());
        kopf.get(ende..).unwrap_or_default()
    }

    /// Die Einrückung der Zeilen: die der ersten, sonst eine Stufe tiefer als der Kopf.
    fn einzug(&self) -> String {
        match self.folge.first().and_then(|i| self.zeilen.get(*i)) {
            Some(z) => einzug(z).to_owned(),
            None => format!("{}{EINRUECKUNG}", einzug(self.kopf())),
        }
    }

    /// Name, Inhalt und Rest der Zeile Nr. `nummer`.
    fn zeile(&self, nummer: usize) -> Option<(Option<&str>, &str, &str)> {
        let i = *self.folge.get(nummer)?;
        self.zeilen.get(i).map(|z| zerlege_zeile_der_gruppe(z))
    }

    /// Die Namen der Blöcke aller Zeilen, in der Reihenfolge.
    fn blocknamen(&self) -> Vec<String> {
        (0..self.folge.len())
            .filter_map(|n| self.zeile(n))
            .map(|(name, inhalt, _)| blockname(&self.name, name, inhalt))
            .collect()
    }

    /// Der Text mit Zeilenende am Ende jeder Zeile.
    fn text(&self) -> String {
        let mut aus = String::new();
        for zeile in &self.zeilen {
            aus.push_str(zeile);
            if !zeile.ends_with('\n') {
                aus.push_str(self.ende);
            }
        }
        aus
    }

    fn fehlt(&self, nummer: usize) -> Aenderungsfehler {
        Aenderungsfehler::KeineGruppenzeile {
            gruppe: self.name.clone(),
            nummer,
        }
    }
}

/// Wie `plan` einen Namen aus `checks` ersetzt: gefaltet und ohne Leerraum verglichen.
fn kompakt(name: &str) -> String {
    gefaltet(name)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect()
}

impl Quelltext {
    fn gruppentext(&self, platz: Platz) -> Result<Gruppentext, Aenderungsfehler> {
        let kein = || Aenderungsfehler::KeineGruppenzeile {
            gruppe: String::new(),
            nummer: 0,
        };
        let stueck = self.stuecke.get(platz.0).ok_or_else(kein)?;
        let art = stueck.schluessel().map(|s| s.art);
        let erste = stueck.text.lines().next().unwrap_or_default();
        let (wort, rest) = erstes_wort(kopf_ohne_anhang(erste));
        if art != Some(Elementart::Block) || wort != "block" || !ist_gruppenkopf(rest) {
            return Err(kein());
        }
        let name = rest.trim().trim_end_matches(':').trim().to_owned();
        let zeilen: Vec<String> = stueck
            .text
            .split_inclusive('\n')
            .map(str::to_owned)
            .collect();
        let folge = zeilen
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(_, z)| {
                !ohne_kommentar(z.trim_end_matches(['\n', '\r']))
                    .trim()
                    .is_empty()
            })
            .map(|(i, _)| i)
            .collect();
        Ok(Gruppentext {
            name,
            zeilen,
            folge,
            ende: self.zeilenende,
        })
    }

    /// Die Zeilen der Gruppe an `platz`: Name (wenn sie einen trägt) und Inhalt.
    ///
    /// # Errors
    /// [`Aenderungsfehler::KeineGruppenzeile`], wenn dort kein Block mit mehreren Zeilen steht.
    pub fn gruppenzeilen(
        &self,
        platz: Platz,
    ) -> Result<Vec<(Option<String>, String)>, Aenderungsfehler> {
        let g = self.gruppentext(platz)?;
        Ok((0..g.folge.len())
            .filter_map(|n| g.zeile(n))
            .map(|(name, inhalt, _)| (name.map(str::to_owned), inhalt.to_owned()))
            .collect())
    }

    /// Ersetzt das Stück der Gruppe und zieht `checks` nach `plan` nach; alles oder nichts.
    fn ersetze_gruppe(
        &mut self,
        platz: Platz,
        text: &str,
        plan: &Plan,
    ) -> Result<(), Aenderungsfehler> {
        let mut neu = self.clone();
        neu.ersetze(platz, text)?;
        neu.schreibe_checks(plan);
        *self = neu;
        Ok(())
    }

    /// Fügt vor der Zeile Nr. `an` (ab 0; die Zahl der Zeilen hängt an) eine Zeile an.
    ///
    /// # Errors
    /// [`Aenderungsfehler`]: keine Gruppe an `platz`, `an` zu groß, ungültiger Name oder
    /// Inhalt, oder der neue Text hat einen Fehler; der Quelltext bleibt dann unverändert.
    pub fn fuege_gruppenzeile_ein(
        &mut self,
        platz: Platz,
        an: usize,
        name: Option<&str>,
        inhalt: &str,
    ) -> Result<(), Aenderungsfehler> {
        let mut g = self.gruppentext(platz)?;
        pruefe_zeile(name, inhalt)?;
        if an > g.folge.len() {
            return Err(g.fehlt(an));
        }
        let zeile = zeile_text(&g.einzug(), name, inhalt.trim(), g.ende);
        let stelle = g
            .folge
            .get(an)
            .copied()
            .or_else(|| g.folge.last().map(|l| l + 1))
            .unwrap_or(1);
        g.zeilen.insert(stelle, zeile);
        self.ersetze_gruppe(platz, &g.text(), &Plan::new())
    }

    /// Setzt Name und Inhalt der Zeile Nr. `nummer` (ab 0); ein Kommentar hinter der Zeile
    /// bleibt. `checks`, die den alten Namen des Blocks nennen, ziehen mit.
    ///
    /// # Errors
    /// Wie [`Quelltext::fuege_gruppenzeile_ein`].
    pub fn setze_gruppenzeile(
        &mut self,
        platz: Platz,
        nummer: usize,
        name: Option<&str>,
        inhalt: &str,
    ) -> Result<(), Aenderungsfehler> {
        let mut g = self.gruppentext(platz)?;
        pruefe_zeile(name, inhalt)?;
        let (alt_name, alt_inhalt, hinten) = g.zeile(nummer).ok_or_else(|| g.fehlt(nummer))?;
        let plan = vec![(
            blockname(&g.name, alt_name, alt_inhalt),
            vec![blockname(&g.name, name, inhalt.trim())],
        )];
        let i = g.folge.get(nummer).copied().unwrap_or(1);
        let neu = zeile_text(
            einzug(g.zeilen.get(i).map_or("", String::as_str)),
            name,
            inhalt.trim(),
            hinten,
        );
        if let Some(z) = g.zeilen.get_mut(i) {
            *z = neu;
        }
        self.ersetze_gruppe(platz, &g.text(), &plan)
    }

    /// Nimmt die Zeile Nr. `nummer` weg. Die letzte Zeile lässt sich so nicht entfernen:
    /// Eine Gruppe ohne Zeile ist ein Lesefehler; dafür gibt es [`Quelltext::entferne`].
    ///
    /// # Errors
    /// Wie [`Quelltext::fuege_gruppenzeile_ein`].
    pub fn entferne_gruppenzeile(
        &mut self,
        platz: Platz,
        nummer: usize,
    ) -> Result<(), Aenderungsfehler> {
        let mut g = self.gruppentext(platz)?;
        let i = *g.folge.get(nummer).ok_or_else(|| g.fehlt(nummer))?;
        g.zeilen.remove(i);
        self.ersetze_gruppe(platz, &g.text(), &Plan::new())
    }

    /// Verschiebt die Zeile Nr. `von` so, dass sie danach Nr. `nach` ist.
    ///
    /// # Errors
    /// Wie [`Quelltext::fuege_gruppenzeile_ein`].
    pub fn verschiebe_gruppenzeile(
        &mut self,
        platz: Platz,
        von: usize,
        nach: usize,
    ) -> Result<(), Aenderungsfehler> {
        let mut g = self.gruppentext(platz)?;
        let i = *g.folge.get(von).ok_or_else(|| g.fehlt(von))?;
        if nach >= g.folge.len() {
            return Err(g.fehlt(nach));
        }
        let zeile = g.zeilen.remove(i);
        let rest: Vec<usize> = g
            .folge
            .iter()
            .enumerate()
            .filter(|(n, _)| *n != von)
            .map(|(_, z)| if *z > i { z - 1 } else { *z })
            .collect();
        let stelle = rest
            .get(nach)
            .copied()
            .or_else(|| rest.last().map(|l| l + 1))
            .unwrap_or(1);
        g.zeilen.insert(stelle, zeile);
        self.ersetze_gruppe(platz, &g.text(), &Plan::new())
    }

    /// Macht aus dem einzeiligen Block `block X: a = b` den Block `block X:` mit der einen
    /// Zeile `a = b` (ohne Zeilennamen). Anhang und Kommentar bleiben an der Kopfzeile.
    ///
    /// # Errors
    /// [`Aenderungsfehler::KeinPlatz`], wenn dort kein einzeiliger Block steht;
    /// [`Aenderungsfehler::NichtUmwandelbar`], wenn sein Inhalt einen Doppelpunkt trägt (er
    /// läse sich als Zeilenname); sonst wie [`Quelltext::ersetze`].
    pub fn block_mehrzeilig(&mut self, platz: Platz) -> Result<(), Aenderungsfehler> {
        let stueck = self
            .stuecke
            .get(platz.0)
            .filter(|s| s.schluessel().is_some_and(|k| k.art == Elementart::Block))
            .ok_or(Aenderungsfehler::KeinPlatz { platz })?;
        let erste = stueck.text.lines().next().unwrap_or_default();
        let kopf = kopf_ohne_anhang(erste);
        let (wort, rest) = erstes_wort(kopf);
        if wort != "block" || stueck.text.lines().count() != 1 {
            return Err(Aenderungsfehler::KeinPlatz { platz });
        }
        let (name, inhalt) =
            teile_einmal(rest, ':').ok_or(Aenderungsfehler::KeinPlatz { platz })?;
        let (name, inhalt) = (name.trim(), inhalt.trim());
        let nicht = || Aenderungsfehler::NichtUmwandelbar {
            name: name.to_owned(),
        };
        if inhalt.is_empty() || teile_einmal(inhalt, ':').is_some() {
            return Err(nicht());
        }
        let von = versatz(erste, inhalt).ok_or_else(nicht)?;
        let bis = von + inhalt.len();
        let kopfzeile = erste.get(..von).unwrap_or_default().trim_end();
        let hinten = erste.get(bis..).unwrap_or_default();
        let ende = self.zeilenende;
        let text = format!(
            "{kopfzeile}{hinten}{ende}{}{EINRUECKUNG}{inhalt}{ende}",
            einzug(erste)
        );
        self.ersetze(platz, &text)
    }

    /// Macht aus einer Gruppe mit genau einer Zeile den einzeiligen Block `block X: a = b`.
    /// Der Zeilenname entfällt; `checks`, die `X: Zeile` nannten, nennen danach `X`.
    ///
    /// # Errors
    /// [`Aenderungsfehler::KeineGruppenzeile`], wenn dort keine Gruppe steht;
    /// [`Aenderungsfehler::NichtUmwandelbar`], wenn sie nicht genau eine Zeile hat (oder
    /// Kommentare oder Leerzeilen darin stehen); sonst wie [`Quelltext::ersetze`].
    pub fn gruppe_einzeilig(&mut self, platz: Platz) -> Result<(), Aenderungsfehler> {
        let g = self.gruppentext(platz)?;
        let nicht = || Aenderungsfehler::NichtUmwandelbar {
            name: g.name.clone(),
        };
        let (name, inhalt, hinten) = g.zeile(0).ok_or_else(nicht)?;
        if g.folge.len() != 1 || g.zeilen.len() != 2 || hinten.contains('#') {
            return Err(nicht());
        }
        let plan = vec![(blockname(&g.name, name, inhalt), vec![g.name.clone()])];
        let kopf = g.kopf();
        let kopf_ende = kopf_ohne_anhang(kopf);
        let ende = versatz(kopf, kopf_ende).ok_or_else(nicht)? + kopf_ende.len();
        let text = format!(
            "{} {inhalt}{}",
            kopf.get(..ende).unwrap_or_default(),
            kopf.get(ende..).unwrap_or_default()
        );
        self.ersetze_gruppe(platz, &text, &plan)
    }

    /// Fasst Blöcke und Gruppen derselben Ebene zu einer Gruppe `name` zusammen, an der
    /// Stelle des ersten. Ein einzeiliger Block bringt seinen Namen als Zeilennamen mit,
    /// Zeilen einer Gruppe behalten ihre. Anhang und Kommentar der Kopfzeile des ersten
    /// bleiben, die der anderen entfallen. `checks` der Fragen ziehen mit.
    ///
    /// # Errors
    /// [`Aenderungsfehler::NichtZusammenfassbar`] für `cases`, `steps`, `curve`, die
    /// Kurzform einer Größe und alles andere als einen Block; ungültiger oder vergebener
    /// Name; sonst wie [`Quelltext::ersetze`]. Der Quelltext bleibt dann unverändert.
    #[expect(clippy::too_many_lines, reason = "ein Zweig je Art von Element")]
    pub fn fasse_bloecke_zusammen(
        &mut self,
        plaetze: &[Platz],
        name: &str,
    ) -> Result<(), Aenderungsfehler> {
        pruefe_name(name)?;
        let name = name.trim();
        let mut plaetze: Vec<Platz> = plaetze.to_vec();
        plaetze.sort_unstable();
        plaetze.dedup();
        let erster = *plaetze.first().ok_or(Aenderungsfehler::KeineGruppenzeile {
            gruppe: String::new(),
            nummer: 0,
        })?;
        let mut baustein: Option<Option<String>> = None;
        let mut belegt: HashSet<String> = HashSet::new();
        let mut text = String::new();
        let mut plan: Plan = Vec::new();
        let ende = self.zeilenende;
        let mut kopfende = String::new();
        let mut kopf_einzug = String::new();
        for platz in &plaetze {
            let stueck = self
                .stuecke
                .get(platz.0)
                .ok_or(Aenderungsfehler::KeinPlatz { platz: *platz })?;
            let Some(Schluessel {
                art: Elementart::Block,
                name: alt,
                baustein: bau,
            }) = stueck.schluessel()
            else {
                return Err(Aenderungsfehler::NichtZusammenfassbar {
                    name: stueck
                        .schluessel()
                        .map(|s| s.name.clone())
                        .unwrap_or_default(),
                });
            };
            if *baustein.get_or_insert_with(|| bau.clone()) != *bau {
                return Err(Aenderungsfehler::NichtZusammenfassbar { name: alt.clone() });
            }
            belegt.insert(alt.clone());
            let erste = stueck.text.lines().next().unwrap_or_default();
            if *platz == erster {
                einzug(erste).clone_into(&mut kopf_einzug);
            }
            let nicht = || Aenderungsfehler::NichtZusammenfassbar { name: alt.clone() };
            if let Ok(g) = self.gruppentext(*platz) {
                // Eine Gruppe: ihre Zeilen, neu eingerückt; ihre Namen stehen unter dem neuen.
                if *platz == erster {
                    g.kopfende().clone_into(&mut kopfende);
                }
                let neu_einzug = format!("{kopf_einzug}{EINRUECKUNG}");
                let alle_neu: Vec<String> = g
                    .blocknamen()
                    .iter()
                    .map(|b| b.replacen(&g.name, name, 1))
                    .collect();
                for (alt_name, neu_name) in g.blocknamen().into_iter().zip(&alle_neu) {
                    plan.push((alt_name, vec![neu_name.clone()]));
                }
                plan.push((g.name.clone(), alle_neu));
                for zeile in g.zeilen.iter().skip(1) {
                    let blank = zeile.trim().is_empty();
                    if blank {
                        text.push_str(zeile);
                    } else {
                        text.push_str(&neu_einzug);
                        text.push_str(zeile.trim_start());
                    }
                    if !zeile.ends_with('\n') {
                        text.push_str(ende);
                    }
                }
            } else {
                let kopf = kopf_ohne_anhang(erste);
                let (wort, rest) = erstes_wort(kopf);
                if wort != "block" {
                    return Err(nicht());
                }
                let (zeilenname, inhalt) = teile_einmal(rest, ':').ok_or_else(nicht)?;
                let (zeilenname, inhalt) = (zeilenname.trim(), inhalt.trim());
                if inhalt.is_empty() || stueck.text.lines().count() != 1 {
                    return Err(nicht());
                }
                let hinten = erste.get(versatz(erste, kopf).map_or(0, |v| v + kopf.len())..);
                let hinten = hinten.unwrap_or_default();
                if *platz == erster {
                    hinten.clone_into(&mut kopfende);
                }
                let kommentar = hinten.find('#').and_then(|i| hinten.get(i..)).unwrap_or("");
                let kommentar = if kommentar.is_empty() {
                    String::new()
                } else {
                    format!("  {}", kommentar.trim_end())
                };
                let _ = write!(
                    text,
                    "{kopf_einzug}{EINRUECKUNG}{zeilenname}: {inhalt}{kommentar}{ende}"
                );
                plan.push((
                    zeilenname.to_owned(),
                    vec![blockname(name, Some(zeilenname), inhalt)],
                ));
            }
        }
        // Der Name darf nur vergeben sein, wenn das, was ihn trägt, in der Menge aufgeht.
        let g = gefaltet(name).into_owned();
        let baustein = baustein.flatten();
        let vergeben = self.stuecke.iter().filter_map(|s| s.schluessel()).any(|k| {
            k.art == Elementart::Block
                && k.baustein == baustein
                && k.name == g
                && !belegt.contains(&k.name)
        });
        if vergeben {
            return Err(Aenderungsfehler::NameVergeben {
                name: name.to_owned(),
            });
        }
        let kopfende = if kopfende.trim().is_empty() {
            ende.to_owned()
        } else {
            kopfende.trim_end_matches(['\n', '\r']).to_owned() + ende
        };
        let kopf = format!("{kopf_einzug}block {name}:{kopfende}");
        let mut neu = self.clone();
        neu.ersetze(erster, &format!("{kopf}{text}"))?;
        for platz in plaetze.iter().skip(1).rev() {
            neu.entferne(*platz)?;
        }
        neu.schreibe_checks(&plan);
        *self = neu;
        Ok(())
    }

    /// Die Namen der Blöcke und Gruppen einer Ebene (gefaltet), ohne die Gruppe an `ohne`.
    fn blocknamen_der_ebene(&self, baustein: Option<&String>, ohne: Platz) -> HashSet<String> {
        self.stuecke
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != ohne.0)
            .filter_map(|(_, s)| s.schluessel())
            .filter(|k| k.art == Elementart::Block && k.baustein.as_ref() == baustein)
            .map(|k| k.name.clone())
            .collect()
    }

    /// Die Blöcke, in die eine Zeile oder alle Zeilen der Gruppe auseinandergehen: Name,
    /// Text der Zeile als Block (ohne Zeilenende) und Kommentar.
    fn loese_zeilen(
        g: &Gruppentext,
        zeilen: &[usize],
        belegt: &mut HashSet<String>,
        einzug: &str,
    ) -> Result<Vec<(String, String)>, Aenderungsfehler> {
        let mut aus = Vec::new();
        let mut zaehler = 1;
        for n in zeilen {
            let (name, inhalt, hinten) = g.zeile(*n).ok_or_else(|| g.fehlt(*n))?;
            let neu = match name {
                Some(name) => name.to_owned(),
                None => loop {
                    let kandidat = format!("{} {zaehler}", g.name);
                    zaehler += 1;
                    if !belegt.contains(gefaltet(&kandidat).as_ref()) {
                        break kandidat;
                    }
                },
            };
            if !belegt.insert(gefaltet(&neu).into_owned()) {
                return Err(Aenderungsfehler::NameVergeben { name: neu });
            }
            let kommentar = hinten.find('#').and_then(|i| hinten.get(i..)).unwrap_or("");
            let mut text = format!("{einzug}block {neu}: {inhalt}");
            if !kommentar.is_empty() {
                text.push_str("  ");
                text.push_str(kommentar.trim_end());
            }
            aus.push((neu, text));
        }
        Ok(aus)
    }

    /// Teilt die Gruppe an `platz` auf: Jede Zeile wird ein einzeiliger Block an der Stelle
    /// der Gruppe. Der Name ist der Zeilenname, ohne Zeilennamen `Gruppe 1`, `Gruppe 2`, …
    /// (mit dem Namen der Gruppe; bei Namensgleichheit zählt es weiter). Anhang und
    /// Kommentar der Kopfzeile gehen an den ersten Block, Kommentarzeilen zwischen den
    /// Zeilen entfallen. `checks` der Fragen ziehen mit.
    ///
    /// # Errors
    /// [`Aenderungsfehler::KeineGruppenzeile`] ohne Gruppe; [`Aenderungsfehler::NameVergeben`],
    /// wenn ein Zeilenname schon einen Block benennt; sonst wie [`Quelltext::ersetze`].
    pub fn teile_gruppe_auf(&mut self, platz: Platz) -> Result<(), Aenderungsfehler> {
        let g = self.gruppentext(platz)?;
        let baustein = self
            .stuecke
            .get(platz.0)
            .and_then(|s| s.schluessel())
            .and_then(|k| k.baustein.clone());
        let mut belegt = self.blocknamen_der_ebene(baustein.as_ref(), platz);
        let alle: Vec<usize> = (0..g.folge.len()).collect();
        let bloecke = Self::loese_zeilen(&g, &alle, &mut belegt, einzug(g.kopf()))?;
        let alt = g.blocknamen();
        let mut plan: Plan = alt
            .into_iter()
            .zip(&bloecke)
            .map(|(a, (n, _))| (a, vec![n.clone()]))
            .collect();
        plan.push((
            g.name.clone(),
            bloecke.iter().map(|(n, _)| n.clone()).collect(),
        ));
        let ende = self.zeilenende;
        let mut neu = self.clone();
        for (i, (_, text)) in bloecke.iter().enumerate() {
            let mut text = text.clone();
            if i == 0 {
                let hinten = g.kopfende().trim_end_matches(['\n', '\r']);
                if !hinten.trim().is_empty() {
                    // Der Anhang der Gruppe steht jetzt hinter dem ersten Block.
                    let (inhalt, kommentar) = match text.find("  #") {
                        Some(k) => (
                            text.get(..k).unwrap_or_default().to_owned(),
                            text.get(k..).unwrap_or_default().to_owned(),
                        ),
                        None => (text.clone(), String::new()),
                    };
                    text = format!("{inhalt}{hinten}{kommentar}");
                }
            }
            text.push_str(ende);
            if i == 0 {
                neu.ersetze(platz, &text)?;
            } else {
                neu.fuege_ein(Einfuegeort::Nach(Platz(platz.0 + i - 1)), &text)?;
            }
        }
        neu.schreibe_checks(&plan);
        *self = neu;
        Ok(())
    }

    /// Löst die Zeile Nr. `nummer` aus der Gruppe: Sie wird ein einzeiliger Block direkt
    /// hinter der Gruppe, mit ihrem Zeilennamen oder `Gruppe k`. `checks`, die die Zeile
    /// oder die ganze Gruppe nannten, ziehen mit.
    ///
    /// # Errors
    /// [`Aenderungsfehler::NichtUmwandelbar`], wenn die Gruppe nur diese Zeile hat (dann
    /// [`Quelltext::teile_gruppe_auf`]); sonst wie [`Quelltext::teile_gruppe_auf`].
    pub fn loese_zeile_heraus(
        &mut self,
        platz: Platz,
        nummer: usize,
    ) -> Result<(), Aenderungsfehler> {
        let mut g = self.gruppentext(platz)?;
        if g.folge.len() < 2 {
            return Err(Aenderungsfehler::NichtUmwandelbar {
                name: g.name.clone(),
            });
        }
        let baustein = self
            .stuecke
            .get(platz.0)
            .and_then(|s| s.schluessel())
            .and_then(|k| k.baustein.clone());
        let mut belegt = self.blocknamen_der_ebene(baustein.as_ref(), Platz(usize::MAX));
        let alt_name = {
            let (name, inhalt, _) = g.zeile(nummer).ok_or_else(|| g.fehlt(nummer))?;
            blockname(&g.name, name, inhalt)
        };
        let bloecke = Self::loese_zeilen(&g, &[nummer], &mut belegt, einzug(g.kopf()))?;
        let (neu_name, block) = bloecke.into_iter().next().ok_or_else(|| g.fehlt(nummer))?;
        let i = *g.folge.get(nummer).ok_or_else(|| g.fehlt(nummer))?;
        g.zeilen.remove(i);
        let plan: Plan = vec![
            (alt_name, vec![neu_name.clone()]),
            (g.name.clone(), vec![g.name.clone(), neu_name]),
        ];
        let ende = self.zeilenende;
        let mut neu = self.clone();
        neu.ersetze(platz, &g.text())?;
        neu.fuege_ein(Einfuegeort::Nach(platz), &format!("{block}{ende}"))?;
        neu.schreibe_checks(&plan);
        *self = neu;
        Ok(())
    }

    /// Schreibt die Zeilen `checks` aller gespeicherten Fragen nach `plan` um: Ein Name,
    /// der zum alten Namen eines Blocks passt (gefaltet, ohne Leerraum verglichen), wird
    /// durch die neuen Namen ersetzt.
    fn schreibe_checks(&mut self, plan: &Plan) {
        if plan.is_empty() {
            return;
        }
        let alt: Vec<(String, &Vec<String>)> = plan.iter().map(|(a, n)| (kompakt(a), n)).collect();
        for stueck in &mut self.stuecke {
            if !stueck
                .schluessel()
                .is_some_and(|k| k.art == Elementart::Frage)
            {
                continue;
            }
            let mut aus = String::with_capacity(stueck.text.len());
            for zeile in stueck.text.split_inclusive('\n') {
                aus.push_str(&checks_umschreiben(zeile, &alt));
            }
            stueck.text = aus;
        }
    }
}

/// Eine Zeile einer Frage; ist es `checks …`, sind die Namen nach `alt` ersetzt.
fn checks_umschreiben(zeile: &str, alt: &[(String, &Vec<String>)]) -> String {
    let inhalt = ohne_kommentar(zeile.trim_end_matches(['\n', '\r'])).trim();
    let (wort, rest) = erstes_wort(inhalt);
    if Fragewort::von(wort) != Some(Fragewort::Nachweise) {
        return zeile.to_owned();
    }
    let Ok(Fragezeile::Nachweise(namen)) = zerlege_zeile(Fragewort::Nachweise, rest) else {
        return zeile.to_owned();
    };
    let mut aus = String::with_capacity(zeile.len());
    let mut bisher = 0;
    for name in namen {
        let Some(von) = versatz(zeile, name) else {
            continue;
        };
        let k = kompakt(name);
        if let Some((_, neu)) = alt.iter().find(|(a, _)| *a == k) {
            aus.push_str(zeile.get(bisher..von).unwrap_or_default());
            aus.push_str(&neu.join(", "));
            bisher = von + name.len();
        }
    }
    aus.push_str(zeile.get(bisher..).unwrap_or_default());
    aus
}
