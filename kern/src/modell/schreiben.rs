//! Elemente eines Modells als Text in der kanonischen Schreibweise.
//!
//! [`Modell::schreibe`] erzeugt den Text eines Elements aus seinen Werten: englische
//! Schlüsselwörter, ein Leerzeichen zwischen den Teilen, Zeilen unter einem Kopf um zwei
//! Leerzeichen eingerückt, Formeln mit so wenig Klammern wie nötig. Lesen des Texts gibt
//! dasselbe Element; Zahlen stehen in der kürzesten Form, die beim Lesen denselben Wert
//! gibt ([`zahl`]). Elemente, die ein Teil aus einem Baustein angelegt hat, stehen im
//! Baustein und haben hier keinen eigenen Text. Dasselbe gilt in der Beschreibung eines
//! Bausteins ([`crate::Baustein::beschreibung`]): Ihre eigenen Größen, Blöcke, Auswahlen und
//! Teile haben ihren Text im Baustein, die Elemente ihrer Teile nicht.

use std::borrow::Cow;
use std::fmt::Write;

use super::{Groesse, Inhalt, Katalog, Kette, Modell, Skizzenplatz, Streuart, Wertemenge};
use crate::ausdruck::Ausdruck;
use crate::fall::{Bedingung, Faelle, Stufengrenze};
use crate::id::{AuswahlId, Ebene, GroesseId, GruppenId, Kennung};
use crate::textstelle::Element;
use crate::zeilenname::geschrieben;

/// Eine Zahl in der kürzesten Form, die gelesen denselben Wert gibt: wie `{}`, in
/// Exponentenschreibweise, wenn diese um mindestens drei Zeichen kürzer ist (`1e-9`).
#[must_use]
pub fn zahl(x: f64) -> String {
    let fest = format!("{x}");
    let exp = format!("{x:e}");
    if exp.len() + 3 <= fest.len() {
        exp
    } else {
        fest
    }
}

/// Eine gerechnete Zahl für den Text, auf `stellen` gültige Stellen gerundet (mindestens
/// eine, höchstens 17) und in der kürzesten Form wie [`zahl`]: `1.25e8` statt
/// `1.2499999999999966e8`, `0.3333` statt `0.3333333333333333`. Nur für gerechnete Werte;
/// was der Nutzer eingibt, bleibt, wie er es schreibt. `None` für eine nicht endliche Zahl.
#[must_use]
pub fn zahl_gekuerzt(x: f64, stellen: usize) -> Option<String> {
    if !x.is_finite() {
        return None;
    }
    let nachkomma = stellen.clamp(1, 17) - 1;
    // Über die Exponentenschreibweise runden: Sie zählt gültige Stellen.
    let gerundet: f64 = format!("{x:.nachkomma$e}").parse().ok()?;
    Some(zahl(gerundet))
}

/// Die Zeile einer Größe in der kanonischen Schreibweise; ein Anschluss beginnt mit
/// `port`.
pub(crate) fn groesse_text(g: &Groesse) -> String {
    let wort = if g.anschluss { "port" } else { "quantity" };
    let mut text = format!("{wort} {} [{}]", g.name, g.einheit);
    if let Some(b) = g.bereich {
        let _ = write!(text, " {}", b.text(zahl));
    }
    match &g.wertemenge {
        Wertemenge::Stetig => {}
        Wertemenge::Ganz => text.push_str(" integer"),
        Wertemenge::Liste(werte) => {
            let werte: Vec<String> = werte.iter().map(|w| zahl(*w)).collect();
            let _ = write!(text, " from {}", werte.join(", "));
        }
    }
    if let Some(beschreibung) = &g.beschreibung {
        let _ = write!(text, " {}", beschreibung.geschrieben());
    }
    text
}

/// Die Zeile einer Laufgröße (`domain t [s] 0..T "…"`) oder eines Verlaufs
/// (`quantity x(t) [m] "…"`). Eine Laufgröße hat keine Art und keinen Bereich außer ihren
/// Grenzen; ein Verlauf schreibt sich wie eine Größe mit `(lauf)` hinter dem Namen.
pub(crate) fn lauf_text(g: &Groesse, angabe: &crate::entwurf::Laufangabe) -> String {
    match angabe {
        crate::entwurf::Laufangabe::Laufgroesse { von, bis } => {
            let mut text = format!(
                "domain {} [{}] {}..{}",
                g.name,
                g.einheit,
                von.trim(),
                bis.trim()
            );
            if let Some(beschreibung) = &g.beschreibung {
                let _ = write!(text, " {}", beschreibung.geschrieben());
            }
            text
        }
        crate::entwurf::Laufangabe::Geteilt => {
            let mut text = format!("domain {} [{}]", g.name, g.einheit);
            if let Some(beschreibung) = &g.beschreibung {
                let _ = write!(text, " {}", beschreibung.geschrieben());
            }
            text
        }
        crate::entwurf::Laufangabe::Feld { lauf } => {
            let mut feld = g.clone();
            feld.name = format!("{}({})", g.name, lauf.trim());
            groesse_text(&feld)
        }
    }
}

impl<E: Ebene> Modell<E> {
    /// Name einer Größe für Text; eine fremde Kennung als `?`.
    fn groessenname(&self, id: GroesseId<E>) -> &str {
        self.groessen.get(id).map_or("?", |g| g.name.as_str())
    }

    fn auswahlname(&self, id: AuswahlId<E>) -> &str {
        self.auswahlen.get(id).map_or("?", |a| a.name.as_str())
    }

    fn formel(&self, a: &Ausdruck<E>) -> String {
        let name = |id: GroesseId<E>| self.groessen.get(id).map(|g| g.name.as_str());
        a.schreibe(&name).to_string()
    }

    fn namen(&self, ids: &[GroesseId<E>]) -> String {
        ids.iter()
            .map(|id| self.groessenname(*id))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Das Element als Text in der kanonischen Schreibweise, ohne Zeilenende am Schluss;
    /// mehrzeilige Elemente mit `\n` zwischen den Zeilen. `None` für Elemente aus Teilen,
    /// Spalten eines Katalogs (sie stehen im Katalog, [`Element::Auswahl`]), Bausteine, die
    /// inneren Größen und Blöcke eines Werkzeugs (sie stehen im Werkzeugabschnitt) und
    /// unbekannte Kennungen.
    #[must_use]
    pub fn schreibe(&self, element: Element<'_, E>) -> Option<String> {
        match element {
            Element::Groesse(id) => {
                if self
                    .groesse_ursprung
                    .get(id.nummer())
                    .is_some_and(Option::is_some)
                    || self.werkzeug_je_groesse.contains_key(&id)
                    || self.groessen.get(id).is_some_and(Groesse::ist_innen)
                {
                    return None;
                }
                // Der Kopf einer Variantentabelle erklärt ihre Spalten.
                if self.ist_spalte(id) {
                    return None;
                }
                self.schreibe_groesse(id)
            }
            Element::Block(id) => {
                let block = self
                    .bloecke
                    .get(id)
                    .filter(|_| self.eigene_blockzeile(id))?;
                // Die Spalte einer Variantentabelle steht in der Tabelle.
                if self.katalog_von(id).is_some() {
                    return None;
                }
                self.schreibe_block(&block.name, &block.inhalt)
            }
            Element::Auswahl(id) => self.schreibe_auswahl(id),
            Element::Punkt(i) => self.schreibe_punkt(i),
            Element::Datenreihe(id) => {
                let reihe = self.datenreihen.get(id)?;
                let mut text = format!("data {}: {}", reihe.name, self.namen(&reihe.spalten));
                if reihe.unschaerfe_gesetzt {
                    let werte: Vec<String> = reihe
                        .unschaerfe
                        .iter()
                        .map(|u| u.map_or_else(|| "-".to_owned(), zahl))
                        .collect();
                    let _ = write!(text, "\nuncertainty {}: {}", reihe.name, werte.join(", "));
                }
                for zeile in reihe.zeilen() {
                    let werte: Vec<String> = zeile
                        .iter()
                        .map(|z| match z.eigene_unschaerfe() {
                            Some(u) => format!("{}±{}", zahl(z.wert()), zahl(u)),
                            None => zahl(z.wert()),
                        })
                        .collect();
                    let _ = write!(text, "\nrow {}: {}", reihe.name, werte.join(", "));
                }
                Some(text)
            }
            Element::Teil(id) => {
                let teil = self.teile.get(id)?;
                if teil.pfad.len() != 1 {
                    return None;
                }
                let mut paare: Vec<String> = teil
                    .gleichgesetzt
                    .iter()
                    .map(|(innen, g)| format!("{innen} = {}", self.groessenname(*g)))
                    .collect();
                paare.extend(
                    teil.gleichgesetzte_wahlen
                        .iter()
                        .map(|(innen, a)| format!("{innen} = {}", self.auswahlname(*a))),
                );
                let klammer = if paare.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", paare.join(", "))
                };
                Some(format!("part {}: {}{klammer}", teil.name, teil.baustein))
            }
            Element::Gruppe(id) => self.schreibe_gruppe(id),
            Element::Baustein(_) => None,
        }
    }

    /// Der Punkt `i` als Zeile `point Name: Größe = Wert, …`.
    fn schreibe_punkt(&self, i: usize) -> Option<String> {
        let punkt = self.punkte.get(i)?;
        let mut eintraege: Vec<String> = punkt
            .werte
            .iter()
            .map(|(g, w)| {
                let wert = zahl(*w);
                let wert = match self.groessen.get(*g) {
                    Some(groesse) => crate::wertangabe::mit_einheit(&wert, groesse.einheit()),
                    None => wert,
                };
                format!("{} = {wert}", self.groessenname(*g))
            })
            .collect();
        for (a, zeile) in &punkt.wahlen {
            let auswahl = self.auswahlen.get(*a)?;
            eintraege.push(format!(
                "{} = {}",
                auswahl.name,
                geschrieben(auswahl.zeilen.get(*zeile)?)
            ));
        }
        Some(format!("point {}: {}", punkt.name, eintraege.join(", ")))
    }

    /// Ein Block mit mehreren Zeilen: der Kopf und je Zeile ihr Name und ihr Inhalt.
    fn schreibe_gruppe(&self, id: GruppenId<E>) -> Option<String> {
        let gruppe = self.gruppe(id)?;
        let mut text = format!("block {}:", gruppe.name());
        for zeile in gruppe.zeilen() {
            let block = self.bloecke.get(zeile.block)?;
            let voll = self.schreibe_block(&block.name, &block.inhalt)?;
            let inhalt = voll.strip_prefix(&format!("block {}: ", block.name))?;
            match &zeile.name {
                Some(name) => {
                    let _ = write!(text, "\n    {name}: {inhalt}");
                }
                None => {
                    let _ = write!(text, "\n    {inhalt}");
                }
            }
        }
        Some(text)
    }

    /// Ob ein Block eine eigene Zeile hat: nicht aus einem Teil, kein Block eines
    /// Werkzeugs, nicht abgesenkt und nicht die Formel einer Größe.
    fn eigene_blockzeile(&self, id: crate::BlockId<E>) -> bool {
        self.block_ursprung
            .get(id.nummer())
            .is_none_or(Option::is_none)
            && !self.werkzeug_je_block.contains_key(&id)
            && !self.abgesenkt.contains(&id)
            && !self.formelbloecke.contains_key(&id)
            && !self.gruppe_je_block.contains_key(&id)
    }

    fn schreibe_groesse(&self, id: GroesseId<E>) -> Option<String> {
        let groesse = self.groessen.get(id)?;
        let mut text = match self.laufangabe(id) {
            Some(angabe) => lauf_text(groesse, &angabe),
            None => groesse_text(groesse),
        };
        // Die Kurzform `= Formel` steht vor der Beschreibung.
        if let Some(rechts) = self.formeltext(id).map(str::to_owned) {
            let ende = text.find(" \"").unwrap_or(text.len());
            text.insert_str(ende, &format!(" = {rechts}"));
        }
        Some(text)
    }

    /// Die rechte Seite der Formel einer Größe mit der Kurzform `quantity A [m^2] = Formel`,
    /// wie sie im Text steht (`area(Profil)`, nicht die innere Größe des Werkzeugs).
    #[must_use]
    pub fn formeltext(&self, id: GroesseId<E>) -> Option<&str> {
        let block = self.formel_der_groesse(id)?;
        self.formelbloecke.get(&block).map(|(_, f)| f.as_str())
    }

    /// Die Rolle einer Größe für Verläufe in Namen und Texten: Laufgröße mit den Grenzen,
    /// wie sie im Text stehen, oder Verlauf über einer Laufgröße. `None` für eine
    /// gewöhnliche Größe und eine fremde Kennung.
    #[must_use]
    pub fn laufangabe(&self, id: GroesseId<E>) -> Option<crate::entwurf::Laufangabe> {
        let rolle = self.laeufe.rolle(id)?;
        let lauf = self.laeufe.lauf(rolle.lauf())?;
        Some(match rolle {
            crate::feld::Feldrolle::Laufgroesse(_) => match lauf.spanne() {
                Some(spanne) => {
                    let [von, bis] = spanne.grenztexte();
                    crate::entwurf::Laufangabe::Laufgroesse {
                        von: von.to_owned(),
                        bis: bis.to_owned(),
                    }
                }
                None => crate::entwurf::Laufangabe::Geteilt,
            },
            crate::feld::Feldrolle::Feld(_) => crate::entwurf::Laufangabe::Feld {
                lauf: self.groessenname(lauf.groesse()).to_owned(),
            },
        })
    }

    fn schreibe_block(&self, name: &str, inhalt: &Inhalt<E>) -> Option<String> {
        let kopf = |rest: String| format!("block {name}: {rest}");
        Some(match inhalt {
            Inhalt::Gleichung { links, rechts } => {
                kopf(format!("{} = {}", self.formel(links), self.formel(rechts)))
            }
            Inhalt::Ungleichung { links, rechts } => {
                kopf(format!("{} <= {}", self.formel(links), self.formel(rechts)))
            }
            Inhalt::Abhaengigkeit { ports } => kopf(format!("depends {}", self.namen(ports))),
            Inhalt::Richtung { links, rechts } => kopf(format!(
                "balance {} | {}",
                self.namen(links),
                self.namen(rechts)
            )),
            Inhalt::Staerke { ports } => {
                let glieder: Vec<String> = ports
                    .iter()
                    .map(|p| format!("{}^{}", self.groessenname(p.groesse), zahl(p.exponent)))
                    .collect();
                kopf(format!("scaling {}", glieder.join(" * ")))
            }
            Inhalt::Kennlinie(k) => {
                let mut text = format!(
                    "curve {name}: {} over {}",
                    self.groessenname(k.y()),
                    self.groessenname(k.x())
                );
                for (x, y) in k.stellen().iter().zip(k.werte()) {
                    let _ = write!(text, "\n  {}: {}", zahl(*x), zahl(*y));
                }
                text
            }
            Inhalt::Faelle(faelle) => self.schreibe_faelle(name, faelle)?,
            Inhalt::Katalogspalte { .. } => return None,
        })
    }

    fn schreibe_faelle(&self, name: &str, faelle: &Faelle<E>) -> Option<String> {
        if let Some(tabelle) = faelle.stufentabelle() {
            let mut text = format!(
                "steps {name}: {} over {}",
                self.groessenname(tabelle.ziel()),
                self.groessenname(tabelle.ueber())
            );
            if let Some(spalten) = tabelle.spalten() {
                let auswahl = self.auswahlen.get(spalten.auswahl)?;
                let namen: Vec<Cow<'_, str>> = spalten
                    .zeilen
                    .iter()
                    .map(|z| {
                        auswahl
                            .zeilen
                            .get(*z)
                            .map_or("?".into(), |z| geschrieben(z))
                    })
                    .collect();
                let _ = write!(text, " per {}\n  per: {}", auswahl.name, namen.join(", "));
            }
            for stufe in tabelle.zeilen() {
                let werte: Vec<String> = stufe.werte.iter().map(|w| self.formel(w)).collect();
                let werte = werte.join(", ");
                match stufe.grenze {
                    Stufengrenze::Bis(g) => {
                        let _ = write!(text, "\n  upto {}: {werte}", zahl(g));
                    }
                    Stufengrenze::Sonst => {
                        let _ = write!(text, "\n  else: {werte}");
                    }
                }
            }
            return Some(text);
        }
        let mut text = format!("cases {name}:");
        for fall in faelle.faelle() {
            let gleichung = format!(
                "{} = {}",
                self.formel(fall.links()),
                self.formel(fall.rechts())
            );
            match fall.bedingung() {
                Bedingung::Sonst => {
                    let _ = write!(text, "\n  else: {gleichung}");
                }
                Bedingung::Wenn { vergleiche, ist } => {
                    let mut teile: Vec<String> = vergleiche
                        .iter()
                        .map(|v| {
                            format!(
                                "{} {} {}",
                                self.formel(&v.links),
                                v.art.zeichen(),
                                self.formel(&v.rechts)
                            )
                        })
                        .collect();
                    for wahl in ist {
                        let auswahl = self.auswahlen.get(wahl.auswahl)?;
                        teile.push(format!(
                            "{} is {}",
                            auswahl.name,
                            geschrieben(auswahl.zeilen.get(wahl.zeile)?)
                        ));
                    }
                    let _ = write!(text, "\n  if {}: {gleichung}", teile.join(" and "));
                }
            }
        }
        Some(text)
    }

    /// Ob die Größe Spalte einer Variantentabelle ist.
    pub(crate) fn ist_spalte(&self, id: GroesseId<E>) -> bool {
        self.kataloge
            .iter()
            .any(|k| k.spalten.iter().any(|(g, _)| *g == id))
    }

    fn schreibe_auswahl(&self, id: AuswahlId<E>) -> Option<String> {
        let auswahl = self.auswahlen.get(id)?;
        if auswahl.name.contains('.') {
            return None;
        }
        let katalog = self.kataloge.iter().find(|k| k.auswahl == id);
        let mut ketten: Vec<&Kette<E>> = self.ketten.iter().filter(|k| k.aussen == id).collect();
        ketten.sort_by_key(|k| k.stelle);
        let plaetze: Vec<&Skizzenplatz<E>> = self
            .skizzenplaetze
            .iter()
            .filter(|p| p.auswahl == id)
            .collect();
        let groessenspalten = katalog.map_or(0, |k| k.spalten.len());
        if groessenspalten == 0 && ketten.is_empty() && plaetze.is_empty() {
            let mut text = format!("variants {}", auswahl.name);
            for zeile in auswahl.zeilen.iter() {
                let _ = write!(text, "\n  {}", geschrieben(zeile));
            }
            return Some(text);
        }
        // Die Reihenfolge der Spalten: Tabellen an ihrer Stelle, Größen in die Lücken.
        let anzahl = groessenspalten + ketten.len() + plaetze.len();
        let mut reihenfolge: Vec<Option<Spaltenart<'_, E>>> = vec![None; anzahl];
        for kette in &ketten {
            if let Some(platz) = reihenfolge.get_mut(kette.stelle) {
                *platz = Some(Spaltenart::Tabelle(kette));
            }
        }
        for p in &plaetze {
            if let Some(platz) = reihenfolge.get_mut(p.stelle)
                && platz.is_none()
            {
                *platz = Some(Spaltenart::Platz(p));
            }
        }
        let mut groessen = 0..groessenspalten;
        for platz in &mut reihenfolge {
            if platz.is_none() {
                *platz = groessen.next().map(Spaltenart::Groesse);
            }
        }
        // Was keinen Platz fand (Stellen außerhalb), kommt hinten an.
        let mut spalten: Vec<Spaltenart<'_, E>> = reihenfolge.into_iter().flatten().collect();
        spalten.extend(groessen.map(Spaltenart::Groesse));
        for kette in &ketten {
            if !spalten
                .iter()
                .any(|s| matches!(s, Spaltenart::Tabelle(k) if std::ptr::eq(*k, *kette)))
            {
                spalten.push(Spaltenart::Tabelle(kette));
            }
        }
        for p in &plaetze {
            if !spalten
                .iter()
                .any(|s| matches!(s, Spaltenart::Platz(q) if std::ptr::eq(*q, *p)))
            {
                spalten.push(Spaltenart::Platz(p));
            }
        }
        // Der Kopf mit der Einheit je Spalte, wie sie dastand; die Werte stehen im Modell
        // in der Einheit der Größe und werden in die des Kopfs zurückgerechnet.
        let mut kopf = Vec::with_capacity(spalten.len());
        for spalte in &spalten {
            kopf.push(match spalte {
                Spaltenart::Groesse(k) => {
                    // Der Kopf erklärt die Größe wie eine `quantity`-Zeile, in der Einheit,
                    // in der die Zellen stehen.
                    let katalog = katalog?;
                    let mut groesse = self.groessen.get(katalog.spalten.get(*k)?.0)?.clone();
                    if let Some(einheit) = katalog.spalteneinheit(*k) {
                        einheit.clone_into(&mut groesse.einheit);
                    }
                    groesse_text(&groesse)
                        .split_once(' ')
                        .map(|(_, rest)| rest.to_owned())?
                }
                Spaltenart::Tabelle(kette) => self.auswahlen.get(kette.innen)?.name.clone(),
                Spaltenart::Platz(p) if p.beschreibung.is_empty() => format!("sketch {}", p.name),
                Spaltenart::Platz(p) => format!("sketch {} \"{}\"", p.name, p.beschreibung),
            });
        }
        let mut text = format!("variants {}: {}", auswahl.name, kopf.join(", "));
        for (nummer, zeile) in auswahl.zeilen.iter().enumerate() {
            let werte: Vec<String> = spalten
                .iter()
                .filter_map(|spalte| match spalte {
                    Spaltenart::Groesse(k) => self.katalogzelle(katalog?, *k, nummer),
                    Spaltenart::Tabelle(kette) => {
                        let innen = self.auswahlen.get(kette.innen)?;
                        let z = innen.zeilen.get(*kette.zeilen.get(nummer)?)?;
                        Some(geschrieben(z).into_owned())
                    }
                    Spaltenart::Platz(p) => p.skizzen.get(nummer).cloned(),
                })
                .collect();
            let _ = write!(text, "\n  {}: {}", geschrieben(zeile), werte.join(", "));
        }
        Some(text)
    }

    /// Die Zelle der Größenspalte `k` eines Katalogs in Zeile `nummer`, in der Einheit des
    /// Kopfs.
    pub(crate) fn katalogzelle(
        &self,
        katalog: &Katalog<E>,
        spalte: usize,
        nummer: usize,
    ) -> Option<String> {
        let (groesse, block) = katalog.spalten.get(spalte)?;
        let kopfeinheit = katalog.spalteneinheit(spalte);
        let umrechnung = kopfeinheit.and_then(|e| {
            let von = crate::einheit::lies(e).ok()?;
            self.groessen.get(*groesse)?.gelesene_einheit()?.nach(&von)
        });
        let in_kopfeinheit = |w: f64| zahl(umrechnung.map_or(w, |u| u.wert(w)));
        match &self.bloecke.get(*block)?.inhalt {
            Inhalt::Katalogspalte { werte, .. } => {
                let wert = in_kopfeinheit(*werte.get(nummer)?);
                Some(match katalog.streuung(spalte, nummer) {
                    None => wert,
                    // Eine Abweichung ist ein Unterschied: sie rechnet ohne Verschiebung um.
                    Some(Streuart::Absolut(d)) => {
                        let d = umrechnung.map_or(d, |u| u.wert(d) - u.wert(0.0));
                        format!("{wert}±{}", zahl(d))
                    }
                    Some(Streuart::Prozent(p)) => format!("{wert}±{}%", zahl(p)),
                })
            }
            // Eine Spalte mit Formeln: der Fall dieser Zeile.
            Inhalt::Faelle(faelle) => {
                let fall = faelle.faelle().iter().find(|f| {
                    matches!(f.bedingung(), Bedingung::Wenn { ist, .. }
                        if ist.iter().any(|w| w.zeile == nummer))
                });
                // Ohne Fall lässt die Zelle die Größe frei: `-`, Grenzen oder Reihe.
                let Some(fall) = fall else {
                    let f = katalog.freigabe(spalte, nummer)?;
                    let in_kopf = |w: f64| zahl(umrechnung.map_or(w, |u| u.wert(w)));
                    return Some(if !f.reihe.is_empty() {
                        let liste: Vec<String> = f.reihe.iter().map(|w| in_kopf(*w)).collect();
                        format!("from ({})", liste.join(", "))
                    } else if f.von.is_none() && f.bis.is_none() {
                        "-".to_owned()
                    } else {
                        format!(
                            "{}..{}",
                            f.von.map(in_kopf).unwrap_or_default(),
                            f.bis.map(in_kopf).unwrap_or_default()
                        )
                    });
                };
                // Eine Zahl in der Einheit des Kopfs steht ohne sie da.
                Some(match (fall.rechts(), kopfeinheit) {
                    (
                        Ausdruck::ZahlMitEinheit {
                            zahl: wert,
                            einheit,
                            ..
                        },
                        Some(kopf),
                    ) if **einheit == *kopf => zahl(*wert),
                    (formel, _) => self.formel(formel),
                })
            }
            _ => None,
        }
    }
}

/// Eine Spalte einer geschriebenen Tabelle: die Nummer einer Größenspalte des Katalogs oder
/// eine Tabelle als Spalte.
#[derive(Clone, Copy)]
enum Spaltenart<'a, E: Ebene> {
    Groesse(usize),
    Tabelle(&'a Kette<E>),
    Platz(&'a Skizzenplatz<E>),
}
