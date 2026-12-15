//! Hinweise beim Bauen: wo ein Modell noch nicht zusammenhängt, ohne dass eine Frage
//! gestellt ist.
//!
//! Das Lesen gibt dazu vier Hinweise ([`crate::Gelesen::hinweise`]), nie Fehler:
//! - [`Hinweisursache::GroesseOhneVerwendung`]: Kein Block (auch kein Nachweis) und kein
//!   Teil der Ebene nennt die Größe. Punkte, Fragen und die Lage zählen nicht. Ein Anschluss
//!   zählt nur als verwendet, wenn der Baustein ihn innen verwendet.
//! - [`Hinweisursache::GroesseInEinemBlock`]: Genau ein Block nennt die Größe, sie ist
//!   kein Anschluss und keinem Teil übergeben. Sie hat keine Gegenwirkung. Das ist oft richtig, für einen Eingang wie
//!   die Last oder ein Ergebnis wie die Masse; darum eine eigene, leise Ursache.
//! - [`Hinweisursache::BausteinOhneVerwendung`]: Ein Baustein der gelesenen Datei, den
//!   weder ein Teil des Modells noch ein anderer Baustein einsetzt. Eine Datei, die nur
//!   Bausteine trägt (eine Bibliothek), bekommt ihn nicht. Ob eine andere Datei den
//!   Baustein nutzt, sieht das Lesen einer Datei nicht.
//! - [`Hinweisursache::BeschreibungFehlt`]: Eine Größe oder ein Anschluss hat keine
//!   Beschreibung in Anführungszeichen. Leise: Das Modell ist heil, nur Listen und Bild
//!   zeigen dann allein das Formelzeichen.
//!
//! Die Hinweise gelten der gelesenen Datei: ihrer obersten Ebene und ihren Bausteinen, nicht
//! den Bausteinen genutzter Dateien.
//!
//! Dazu die Bilanz der Freiheiten je Ebene ([`Modell::freiheiten`],
//! [`Modell::freiheiten_im_baustein`]): die Zahl der Größen und der Gleichungen, und
//! daraus die Zahl der Werte, die man vorgeben muss, damit alles bestimmt ist. Gezählt wird
//! wie in der [`crate::Struktur`]: Jeder Block außer einem Nachweis ist eine Gleichung,
//! gleich welcher Wissensform; die Bilanz nennt sie nach Wissensform getrennt.

use super::{Baustein, Inhalt, Modell, TypVec, Wissensform};
use crate::bild::{Hinweis, Hinweisursache};
use crate::id::{BausteinId, Bausteinebene, Ebene, GruppenId, Kennung, Modellebene, TeilId};
use crate::textstelle::{Datei, Element};
use std::collections::{BTreeMap, BTreeSet};

/// Die Zahl der Gleichungen nach Wissensform. Ein Nachweis ist keine Gleichung.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Gleichungszahl {
    /// Blöcke `depends`.
    pub abhaengigkeit: usize,
    /// Blöcke `balance`.
    pub richtung: usize,
    /// Blöcke `scaling`.
    pub staerke: usize,
    /// Formeln, Fallblöcke, Stufentabellen, Kennlinien und Spalten von Katalogen.
    pub verlauf: usize,
}

impl Gleichungszahl {
    /// Alle Gleichungen zusammen: So zählt die [`crate::Struktur`].
    #[must_use]
    pub fn summe(&self) -> usize {
        self.abhaengigkeit + self.richtung + self.staerke + self.verlauf
    }

    fn zaehle(&mut self, form: Wissensform) {
        match form {
            Wissensform::Abhaengigkeit => self.abhaengigkeit += 1,
            Wissensform::Richtung => self.richtung += 1,
            Wissensform::Staerke => self.staerke += 1,
            Wissensform::Verlauf => self.verlauf += 1,
        }
    }
}

/// Was ein Teil zur Bilanz seiner Ebene beiträgt, mit allem, was in ihm steckt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Teilbilanz<E: Ebene = Modellebene> {
    /// Das Teil.
    pub teil: TeilId<E>,
    /// Zahl der Anschlüsse seines Bausteins.
    pub anschluesse: usize,
    /// Zahl der Größen seines Bausteins, die einer Größe der Ebene gleichgesetzt sind
    /// (Übergaben); sie zählen bei der Ebene, nicht hier.
    pub uebergeben: usize,
    /// Zahl der Größen, die das Teil der Ebene hinzufügt: die seines Bausteins und der
    /// Teile darin, ohne die übergebenen.
    pub groessen: usize,
    /// Die Gleichungen im Teil.
    pub gleichungen: Gleichungszahl,
    /// Zahl der Nachweise im Teil.
    pub nachweise: usize,
}

/// Die Bilanz einer Ebene: der obersten ([`Modell::freiheiten`]) oder eines Bausteins
/// ([`Modell::freiheiten_im_baustein`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Freiheiten<E: Ebene = Modellebene> {
    /// Zahl der Größen der Ebene selbst.
    pub groessen: usize,
    /// Die Gleichungen der Ebene selbst.
    pub gleichungen: Gleichungszahl,
    /// Zahl der Nachweise der Ebene selbst. Sie bestimmen nichts.
    pub nachweise: usize,
    /// Zahl der Auswahlen und Kataloge der Ebene mit denen ihrer Teile: Für jede ist eine
    /// Zeile zu wählen, zusätzlich zu den Werten.
    pub wahlen: usize,
    /// Die Teile der Ebene in der Reihenfolge des Texts, jedes mit seinem Inneren.
    pub teile: Vec<Teilbilanz<E>>,
}

impl<E: Ebene> Freiheiten<E> {
    /// Alle Größen: die der Ebene und die ihrer Teile.
    #[must_use]
    pub fn groessen_gesamt(&self) -> usize {
        self.groessen + self.teile.iter().map(|t| t.groessen).sum::<usize>()
    }

    /// Alle Gleichungen: die der Ebene und die ihrer Teile.
    #[must_use]
    pub fn gleichungen_gesamt(&self) -> usize {
        self.gleichungen.summe()
            + self
                .teile
                .iter()
                .map(|t| t.gleichungen.summe())
                .sum::<usize>()
    }

    /// Die Zahl der Werte, die man vorgeben muss, damit alles bestimmt ist: Größen minus
    /// Gleichungen. Negativ, wenn es mehr Gleichungen als Größen gibt. Das ist eine
    /// Zählung, keine Prüfung: Ob eine bestimmte Wahl von Vorgaben aufgeht, sagt die
    /// [`crate::Struktur`] zu einer Frage.
    #[must_use]
    pub fn vorzugeben(&self) -> isize {
        self.groessen_gesamt().cast_signed() - self.gleichungen_gesamt().cast_signed()
    }
}

impl<E: Ebene> Modell<E> {
    /// Die Bilanz dieses Netzes; `bausteine` sind die des gelesenen Modells.
    fn bilanz(&self, bausteine: &TypVec<BausteinId, Baustein>) -> Freiheiten<E> {
        let mut bilanz = Freiheiten {
            groessen: 0,
            gleichungen: Gleichungszahl::default(),
            nachweise: 0,
            wahlen: self.auswahlen.len(),
            teile: Vec::new(),
        };
        // Je Teil (nach Nummer) der Platz seines äußersten Teils in `bilanz.teile`.
        let mut platz: Vec<Option<usize>> = vec![None; self.teile.len()];
        for (id, teil) in self.teile.iter() {
            if teil.pfad.len() == 1 {
                if let Some(p) = platz.get_mut(id.nummer()) {
                    *p = Some(bilanz.teile.len());
                }
                bilanz.teile.push(Teilbilanz {
                    teil: id,
                    anschluesse: bausteine
                        .get(teil.baustein_id)
                        .map_or(0, |b| b.anschluesse().count()),
                    uebergeben: teil.gleichgesetzt.len(),
                    groessen: 0,
                    gleichungen: Gleichungszahl::default(),
                    nachweise: 0,
                });
            }
        }
        for (id, teil) in self.teile.iter() {
            let aussen = teil
                .pfad
                .first()
                .and_then(|a| platz.get(a.nummer()).copied().flatten());
            if let Some(p) = platz.get_mut(id.nummer()) {
                *p = aussen;
            }
        }
        let im_teil = |ursprung: Option<&Option<super::Ursprung<E>>>| {
            let teil = ursprung?.as_ref()?.teil;
            platz.get(teil.nummer()).copied().flatten()
        };
        for nummer in 0..self.groessen.len() {
            match im_teil(self.groesse_ursprung.get(nummer)).and_then(|p| bilanz.teile.get_mut(p)) {
                Some(teil) => teil.groessen += 1,
                None => bilanz.groessen += 1,
            }
        }
        for (id, block) in self.bloecke.iter() {
            let teil =
                im_teil(self.block_ursprung.get(id.nummer())).and_then(|p| bilanz.teile.get_mut(p));
            let (gleichungen, nachweise) = match teil {
                Some(teil) => (&mut teil.gleichungen, &mut teil.nachweise),
                None => (&mut bilanz.gleichungen, &mut bilanz.nachweise),
            };
            if matches!(block.inhalt, Inhalt::Ungleichung { .. }) {
                *nachweise += 1;
            } else {
                gleichungen.zaehle(block.wissensform());
            }
        }
        bilanz
    }

    /// Die Hinweise an den Gruppen dieser Ebene: überbestimmt (mehr Gleichungen als
    /// Größen in ihnen) und zerfallen (mehr als ein Zusammenhang unter den Zeilen).
    fn hinweise_an_gruppen(&self, hinweise: &mut Vec<Hinweis>) {
        for (nummer, gruppe) in self.gruppen.iter().enumerate() {
            let Some(fundort) = GruppenId::<E>::aus_nummer(nummer)
                .and_then(|id| self.fundorte.von(Element::Gruppe(id)))
            else {
                continue;
            };
            let mut gleichungen = 0_usize;
            let mut groessen = BTreeSet::new();
            // Je Zeile ihre Größen, für den Zusammenhang.
            let mut je_zeile: Vec<Vec<usize>> = Vec::new();
            for block in gruppe.bloecke().filter_map(|b| self.block(b)) {
                let ports: Vec<usize> = block
                    .inhalt
                    .alle_ports()
                    .iter()
                    .map(|g| g.nummer())
                    .collect();
                if matches!(
                    block.inhalt,
                    Inhalt::Gleichung { .. } | Inhalt::Faelle(_) | Inhalt::Kennlinie(_)
                ) {
                    gleichungen += 1;
                    groessen.extend(ports.iter().copied());
                }
                je_zeile.push(ports);
            }
            if gleichungen > groessen.len() {
                hinweise.push(Hinweis {
                    stelle: fundort.name,
                    ursache: Hinweisursache::GruppeUeberbestimmt {
                        gruppe: gruppe.name().to_owned(),
                        gleichungen,
                        groessen: groessen.len(),
                    },
                });
            }
            let teile = zusammenhangskomponenten(&je_zeile);
            if teile > 1 {
                hinweise.push(Hinweis {
                    stelle: fundort.name,
                    ursache: Hinweisursache::GruppeZerfaellt {
                        gruppe: gruppe.name().to_owned(),
                        teile,
                    },
                });
            }
        }
    }

    /// Die Hinweise an den Größen, die diese Ebene selbst anlegt: ohne Verwendung, in nur
    /// einem Block oder ohne Beschreibung. `component` ist der Name des Bausteins, dessen Beschreibung das
    /// Netz ist.
    fn hinweise_an_groessen(&self, baustein: Option<&str>, hinweise: &mut Vec<Hinweis>) {
        let anzahl = self.groessen.len();
        // Je Größe die Zahl der Blöcke, die sie nennen, und der letzte davon.
        let mut zahl = vec![0_u32; anzahl];
        let mut letzter = vec![usize::MAX; anzahl];
        for (id, block) in self.bloecke.iter() {
            for groesse in block.inhalt.alle_ports() {
                let g = groesse.nummer();
                if let (Some(z), Some(l)) = (zahl.get_mut(g), letzter.get_mut(g))
                    && *l != id.nummer()
                {
                    *z += 1;
                    *l = id.nummer();
                }
            }
        }
        // Die Grenzen einer Laufgröße (`domain t [s] 0..t_end`) nennen ihre Größen wie ein
        // Block.
        for (id, lauf) in self.laeufe.alle().iter() {
            for groesse in lauf.grenzgroessen() {
                let g = groesse.nummer();
                let kennung = usize::MAX - 1 - id.nummer();
                if let (Some(z), Some(l)) = (zahl.get_mut(g), letzter.get_mut(g))
                    && *l != kennung
                {
                    *z += 1;
                    *l = kennung;
                }
            }
        }
        // Die Glieder der Anschlüsse mit Art beschreibt die Art; ob er verwendet ist, sagt
        // der Hinweis auf offene Anschlüsse.
        let mut glied = vec![false; anzahl];
        for b in &self.buendel {
            for g in &b.glieder {
                if let Some(platz) = glied.get_mut(g.nummer()) {
                    *platz = true;
                }
            }
        }
        let mut uebergeben = vec![false; anzahl];
        for (_, teil) in self.teile.iter() {
            for (_, aussen) in &teil.gleichgesetzt {
                if let Some(u) = uebergeben.get_mut(aussen.nummer()) {
                    *u = true;
                }
            }
        }
        for (id, groesse) in self.groessen.iter() {
            let g = id.nummer();
            let eigen = self.groesse_ursprung.get(g).is_none_or(Option::is_none);
            // Eine Laufgröße nennen ihre Verläufe, auch ohne Block. Die inneren Größen eines
            // Werkzeugs zeigt das Werkzeug, nicht die Ebene.
            let laufgroesse = matches!(
                self.laeufe.rolle(id),
                Some(crate::feld::Feldrolle::Laufgroesse(_))
            );
            let glied = glied.get(g).copied().unwrap_or(false);
            if !eigen || laufgroesse || groesse.ist_innen() || glied {
                continue;
            }
            if groesse.beschreibung().is_none_or(|b| b.trim().is_empty())
                && let Some(fundort) = self.fundorte.von(Element::Groesse(id))
            {
                hinweise.push(Hinweis {
                    stelle: fundort.name,
                    ursache: Hinweisursache::BeschreibungFehlt {
                        groesse: groesse.name.clone(),
                        baustein: baustein.map(str::to_owned),
                    },
                });
            }
            if uebergeben.get(g).copied().unwrap_or(true) {
                continue;
            }
            let ursache = match zahl.get(g) {
                Some(0) => Hinweisursache::GroesseOhneVerwendung {
                    groesse: groesse.name.clone(),
                    baustein: baustein.map(str::to_owned),
                },
                Some(1) if !groesse.anschluss => {
                    let Some(block) = letzter
                        .get(g)
                        .and_then(|&b| self.bloecke.iter().nth(b))
                        .map(|(_, b)| b.name.clone())
                    else {
                        continue;
                    };
                    Hinweisursache::GroesseInEinemBlock {
                        groesse: groesse.name.clone(),
                        block,
                        baustein: baustein.map(str::to_owned),
                    }
                }
                _ => continue,
            };
            if let Some(fundort) = self.fundorte.von(Element::Groesse(id)) {
                hinweise.push(Hinweis {
                    stelle: fundort.name,
                    ursache,
                });
            }
        }
    }
}

/// Die Wurzel von `i` in einer Union-Find-Liste.
fn finde(wurzel: &[usize], mut i: usize) -> usize {
    while let Some(&p) = wurzel.get(i) {
        if p == i {
            break;
        }
        i = p;
    }
    i
}

/// Zahl der Zusammenhangskomponenten von Zeilen, die über gemeinsame Größen verbunden sind.
fn zusammenhangskomponenten(zeilen: &[Vec<usize>]) -> usize {
    let mut wurzel: Vec<usize> = (0..zeilen.len()).collect();
    let mut besitzer: BTreeMap<usize, usize> = BTreeMap::new();
    for (i, ports) in zeilen.iter().enumerate() {
        for &g in ports {
            if let Some(&andere) = besitzer.get(&g) {
                let (a, b) = (finde(&wurzel, i), finde(&wurzel, andere));
                if let Some(platz) = wurzel.get_mut(a) {
                    *platz = b;
                }
            } else {
                besitzer.insert(g, i);
            }
        }
    }
    (0..zeilen.len())
        .filter(|&i| finde(&wurzel, i) == i)
        .count()
}

impl Modell {
    /// Je offenen Anschluss mit Fluss eines Teils der obersten Ebene ein Hinweis am Namen des
    /// Teils ([`Hinweisursache::AnschlussOffen`]). Nicht offen ist ein Fluss, den ein Block
    /// der obersten Ebene nennt oder den eine gespeicherte Frage vorgibt (dort ist er die
    /// Last); darum erst nach dem Lesen der Fragen.
    pub(crate) fn offene_anschluesse(&self) -> Vec<Hinweis> {
        let mut hinweise = Vec::new();
        if self.buendel.is_empty() {
            return hinweise;
        }
        // Flüsse, die ein Block der obersten Ebene nennt (etwa `f2.b.F = 0` oder eine Last):
        // Sie haben eine Gleichung, der Anschluss ist nicht mehr offen.
        let mut genannt = vec![false; self.groessen.len()];
        for (id, block) in self.bloecke.iter() {
            if self
                .block_ursprung
                .get(id.nummer())
                .is_some_and(Option::is_some)
            {
                continue;
            }
            for g in block.inhalt.alle_ports() {
                if let Some(platz) = genannt.get_mut(g.nummer()) {
                    *platz = true;
                }
            }
        }
        for frage in &self.fragen {
            for eintrag in frage.eintraege() {
                let g = match &eintrag.inhalt {
                    crate::frage::Frageinhalt::Bekannt { groesse, .. }
                    | crate::frage::Frageinhalt::Konstant(groesse) => *groesse,
                    crate::frage::Frageinhalt::Bereich(k)
                    | crate::frage::Frageinhalt::Streuung(k) => k.groesse(),
                    _ => continue,
                };
                if let Some(platz) = genannt.get_mut(g.nummer()) {
                    *platz = true;
                }
            }
        }
        for b in &self.buendel {
            let Some(teil) = b.teil else { continue };
            let oben = self.teile.get(teil).is_some_and(|t| t.pfad.len() == 1);
            let frei = b
                .fluesse()
                .any(|g| !genannt.get(g.nummer()).copied().unwrap_or(false));
            if !oben || !b.ist_offen() || !frei {
                continue;
            }
            let Some(fundort) = self.fundorte.von(Element::Teil(teil)) else {
                continue;
            };
            if fundort.name.datei != Datei::HAUPT {
                continue;
            }
            let fluesse = b
                .fluesse()
                .filter_map(|g| self.groessen.get(g).map(|g| g.name.clone()))
                .collect();
            hinweise.push(Hinweis {
                stelle: fundort.name,
                ursache: Hinweisursache::AnschlussOffen {
                    anschluss: b.name.clone(),
                    fluesse,
                },
            });
        }
        hinweise
    }

    /// Die Bilanz der obersten Ebene: ihre Größen und Gleichungen, die ihrer Teile und
    /// daraus die Zahl der Werte, die vorzugeben sind ([`Freiheiten::vorzugeben`]).
    /// Aufwand linear in der Größe des Modells.
    #[must_use]
    pub fn freiheiten(&self) -> Freiheiten {
        self.bilanz(&self.bausteine)
    }

    /// Die Bilanz eines Bausteins für sich, ohne Blick auf seine Verwendung: Seine
    /// Anschlüsse sind Größen wie die anderen. `None` für eine unbekannte Kennung.
    #[must_use]
    pub fn freiheiten_im_baustein(
        &self,
        baustein: BausteinId,
    ) -> Option<Freiheiten<Bausteinebene>> {
        Some(
            self.bausteine
                .get(baustein)?
                .beschreibung()
                .bilanz(&self.bausteine),
        )
    }

    /// Die Hinweise beim Bauen für die gelesene Datei, siehe [`self`].
    pub(crate) fn hinweise_beim_bauen(&self) -> Vec<Hinweis> {
        let mut hinweise = Vec::new();
        self.hinweise_an_groessen(None, &mut hinweise);
        self.hinweise_an_gruppen(&mut hinweise);
        // Eine Datei, die nur Bausteine trägt, ist eine Bibliothek.
        let bibliothek = self.groessen.is_empty()
            && self.bloecke.is_empty()
            && self.teile.is_empty()
            && self.auswahlen.is_empty()
            && self.punkte.is_empty()
            && self.datenreihen.is_empty();
        for (_, baustein) in self.bausteine.iter() {
            if baustein.datei() != Datei::HAUPT {
                continue;
            }
            baustein
                .beschreibung()
                .hinweise_an_groessen(Some(baustein.name()), &mut hinweise);
            baustein.beschreibung().hinweise_an_gruppen(&mut hinweise);
            if !bibliothek
                && baustein.verwendungen().is_empty()
                && baustein.eingesetzt_in().is_empty()
            {
                hinweise.push(Hinweis {
                    stelle: baustein.stelle().name,
                    ursache: Hinweisursache::BausteinOhneVerwendung {
                        baustein: baustein.name().to_owned(),
                    },
                });
            }
        }
        hinweise
    }
}

#[cfg(test)]
mod tests {
    use crate::lies_modell;
    use std::fmt::Write as _;
    use std::time::{Duration, Instant};

    fn median(mut zeiten: Vec<Duration>) -> Duration {
        zeiten.sort();
        zeiten[zeiten.len() / 2]
    }

    /// Die Hinweise beim Bauen dürfen beim Lesen der großen Kette nur wenige Prozent kosten.
    #[test]
    fn hinweise_kosten_an_der_grossen_kette_wenig() {
        // Im Debug-Bau nur ein Zehntel, dort wird die Zeit nicht verglichen.
        const ANZAHL: usize = if cfg!(debug_assertions) {
            10_000
        } else {
            100_000
        };
        // Mit Beschreibungen: Nur die beiden Enden der Kette bekommen einen Hinweis.
        let mut flach = String::from("quantity y0 [1] 0.. \"y\"\n");
        for i in 1..=ANZAHL {
            let _ = writeln!(
                flach,
                "quantity y{i} [1] \"y\"\nblock R{i}: y{i}^2 = y{}",
                i - 1
            );
        }
        let mut teile = String::from(
            "component Glied\nport x [1] 0.. \"x\"\nport y [1] 0.. \"y\"\nblock R: y^2 = x\nend\n\
             quantity x0 [1] 0.. \"x\"\npart g1: Glied (x = x0)\n",
        );
        for i in 2..=ANZAHL {
            let _ = writeln!(teile, "part g{i}: Glied (x = g{}.y)", i - 1);
        }
        // In den Teilen sind x und y Anschlüsse: Sie bekommen keinen Hinweis.
        for (art, text, erwartet) in [("flach", &flach, 2), ("Teile", &teile, 0)] {
            let lesen = median(
                (0..5)
                    .map(|_| {
                        let beginn = Instant::now();
                        let modell = lies_modell(text);
                        let zeit = beginn.elapsed();
                        assert!(modell.is_ok());
                        zeit
                    })
                    .collect(),
            );
            let Ok(modell) = lies_modell(text) else {
                panic!("Kette nicht lesbar");
            };
            let hinweise = median(
                (0..5)
                    .map(|_| {
                        let beginn = Instant::now();
                        let liste = modell.hinweise_beim_bauen();
                        let zeit = beginn.elapsed();
                        assert_eq!(liste.len(), erwartet, "{art}");
                        zeit
                    })
                    .collect(),
            );
            println!("{ANZAHL} Glieder {art}: Lesen {lesen:.2?}, davon Hinweise {hinweise:.2?}");
            if !cfg!(debug_assertions) {
                assert!(hinweise * 10 <= lesen, "{art}: {hinweise:?} von {lesen:?}");
            }
        }
    }
}
