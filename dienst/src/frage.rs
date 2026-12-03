//! Frage stellen (Anfrage 4): Protokoll-Frage prüfen, rechnen, Antwort übersetzen.

use std::collections::BTreeSet;

use protokoll::{
    Abstand, AbstandErsterOrdnung, Antwort, Ausschnitt, Beitrag, Belegt, Betroffen, BildAnfrage,
    BlockName, Blockbild, Einfluss, Ergebnis, FallName, Fallpruefung, Fallstand, Frage,
    FrageFehler, GroesseName, Kennung, Liste, Nachweis, NachweisStand, Reichweite, Richtung, Rolle,
    Segmentstand, Spielraum, Startauskunft, Stuetze, Stuetzen, Stuetzpunkt, Verzeichnis, Wirkform,
    Wirkung, Zustand,
};
use wirknetz_kern::{
    Belegung, BlockId, Blockkennung, Blockname, Faelle, GepruefteFrage, GroesseId, Inhalt,
    Kennlinie, Modell, Ort, RechenFehler, Start, StrukturFehler, TypVec, ZusatzFehler, ZusatzId,
    Zusatzblock, Zusatzinhalt, lies_zahl,
};

use crate::bestand::{Bestand, Geladen};
use crate::bild;
use crate::text::{block_info, fallgleichung, fallvergleich, groesse_info, zusatz_info};

impl Bestand {
    /// Stellt eine Frage. Jede Kennung wird gegen das Modell geprüft, jede Zahl mit der
    /// Zahlenregel des Kerns gelesen. Startwerte wählt der Kern; die Antwort sagt, woher sie kamen.
    ///
    /// # Errors
    /// [`FrageFehler`] nach Ursache: Modell, Kennung, Eingabe, Struktur, Rechnen.
    pub fn frage(&self, frage: &Frage) -> Result<Antwort, FrageFehler> {
        let Vorbereitet {
            geladen,
            geprueft,
            belegung,
        } = self.bereite_vor(frage)?;

        let loesung = Ort::neu(&geprueft, &belegung)
            .and_then(Ort::loese)
            .map_err(|f| rechen_fehler(&f, geladen.modell, Some(geprueft.zusatzbloecke())))?;
        let antwort = wirknetz_kern::Antwort::aus(&loesung).map_err(|f| FrageFehler::Intern {
            text: f.to_string(),
        })?;
        Uebersetzer::neu(geladen, geprueft.zusatzbloecke())
            .antwort(frage, &geprueft, &loesung, &antwort)
    }

    /// Blockbild des Ausschnitts einer Frage mit den aufgeklappten Teilen. Gerechnet wird
    /// nicht; das Bild folgt aus der Struktur.
    ///
    /// # Errors
    /// [`FrageFehler`] wie bei [`Bestand::frage`], ohne Rechenfehler.
    pub fn blockbild(&self, anfrage: &BildAnfrage) -> Result<Blockbild, FrageFehler> {
        let Vorbereitet {
            geladen, geprueft, ..
        } = self.bereite_vor(&anfrage.frage)?;
        bild::blockbild(&geprueft, &geladen.struktur, &anfrage.offen).ok_or_else(|| {
            FrageFehler::Intern {
                text: "Blockbild nicht berechenbar".to_owned(),
            }
        })
    }

    /// Prüft die Frage gegen das Modell und baut die Belegung des Orts: Werte des
    /// Startpunkts, darüber die eingegebenen Werte.
    pub(crate) fn bereite_vor(&self, frage: &Frage) -> Result<Vorbereitet<'_>, FrageFehler> {
        let geladen = self.geladen(&frage.modell)?;
        let modell = geladen.modell;
        let groesse = |name: &GroesseName| {
            modell
                .groesse_id(name.als_str())
                .ok_or_else(|| FrageFehler::UnbekannteKennung(Kennung::Groesse(name.clone())))
        };

        let mut bekannt = Vec::new();
        let mut gesucht = Vec::new();
        let mut werte = Belegung::neu();
        for eintrag in &frage.groessen {
            let id = groesse(&eintrag.groesse)?;
            match &eintrag.rolle {
                Rolle::Bekannt(text) => {
                    let wert = lies_zahl(text).map_err(|f| unlesbar(modell, eintrag, text, &f))?;
                    bekannt.push(id);
                    werte.setze(id, wert);
                }
                Rolle::Gesucht => gesucht.push(id),
                Rolle::Frei => {}
            }
        }
        let kern_frage = wirknetz_kern::Frage::neu(bekannt, gesucht)
            .mit_zusatzbloecken(zusatzbloecke(modell, &frage.zusatz)?)
            .map_err(|f| zusatz_fehler(frage.zusatz.last().map_or("", String::as_str), &f))?;
        // Zusatzblöcke tragen keinen Namen eines Modellblocks; der Name ist also eindeutig.
        let nachweise = frage
            .nachweise
            .iter()
            .map(|name| {
                kern_frage
                    .zusatz_id(name.als_str())
                    .map(Blockkennung::Zusatz)
                    .or_else(|| modell.block_id(name.als_str()).map(Blockkennung::Modell))
                    .ok_or_else(|| FrageFehler::UnbekannteKennung(Kennung::Block(name.clone())))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut belegung = match &frage.start {
            Some(name) => Belegung::aus_punkt(
                modell
                    .punkt(name.als_str())
                    .ok_or_else(|| FrageFehler::UnbekannteKennung(Kennung::Punkt(name.clone())))?,
            ),
            None => Belegung::neu(),
        };
        for (g, w) in werte.iter() {
            belegung.setze(g, w);
        }

        let kern_frage = kern_frage.mit_nachweisen(nachweise);
        let geprueft = geladen
            .struktur
            .pruefe(&kern_frage)
            .map_err(|f| struktur_fehler(&f))?;
        Ok(Vorbereitet {
            geladen,
            geprueft,
            belegung,
        })
    }
}

/// Fehler einer unlesbaren Eingabe. Ist sie eine Formel über Größen des Modells, schlägt der
/// Fehler den Zusatzblock vor, der sie übernimmt.
fn unlesbar(
    modell: &Modell,
    eintrag: &protokoll::Eintrag,
    text: &str,
    f: &impl std::fmt::Display,
) -> FrageFehler {
    let zusatz = protokoll::zusatz_aus_wertfeld(&eintrag.groesse, text);
    match Zusatzblock::lies(modell, &zusatz) {
        Ok(_) => FrageFehler::EingabeIstFormel {
            groesse: eintrag.groesse.clone(),
            eingabe: text.to_owned(),
            zusatz,
        },
        Err(_) => FrageFehler::EingabeUnlesbar {
            groesse: eintrag.groesse.clone(),
            eingabe: text.to_owned(),
            text: f.to_string(),
        },
    }
}

/// Liest die Zusatzblöcke der Frage. Ein doppelter Name wird an seiner zweiten Eingabe
/// gemeldet.
fn zusatzbloecke(modell: &Modell, texte: &[String]) -> Result<Vec<Zusatzblock>, FrageFehler> {
    let mut bloecke: Vec<Zusatzblock> = Vec::with_capacity(texte.len());
    for text in texte {
        let block = Zusatzblock::lies(modell, text).map_err(|f| zusatz_fehler(text, &f))?;
        if bloecke.iter().any(|b| b.name() == block.name()) {
            let f = ZusatzFehler::Doppelt {
                name: block.name().to_owned(),
            };
            return Err(zusatz_fehler(text, &f));
        }
        bloecke.push(block);
    }
    Ok(bloecke)
}

fn zusatz_fehler(eingabe: &str, f: &ZusatzFehler) -> FrageFehler {
    FrageFehler::Zusatzblock {
        eingabe: eingabe.to_owned(),
        text: f.to_string(),
    }
}

/// Eine gegen das Modell geprüfte Frage mit der Belegung ihres Orts.
pub(crate) struct Vorbereitet<'b> {
    pub(crate) geladen: &'b Geladen,
    pub(crate) geprueft: GepruefteFrage<'static>,
    pub(crate) belegung: Belegung,
}

/// Übersetzt Kern-Ergebnisse in Protokoll-Typen und merkt sich jede genannte Größe und
/// jeden genannten Block für das Verzeichnis.
pub(crate) struct Uebersetzer<'g> {
    geladen: &'g Geladen,
    zusatz: &'g TypVec<ZusatzId, Zusatzblock>,
    verzeichnis_g: BTreeSet<GroesseId>,
    verzeichnis_b: BTreeSet<BlockId>,
    verzeichnis_z: BTreeSet<ZusatzId>,
}

fn intern() -> FrageFehler {
    FrageFehler::Intern {
        text: "Kennung aus dem Kern ohne Namen".to_owned(),
    }
}

pub(crate) fn abstand(a: wirknetz_kern::AbstandErsterOrdnung) -> Abstand {
    match a {
        wirknetz_kern::AbstandErsterOrdnung::Faktor(f) => Abstand::Faktor(f),
        wirknetz_kern::AbstandErsterOrdnung::Wert(x) => Abstand::Wert(x),
        wirknetz_kern::AbstandErsterOrdnung::Fern => Abstand::Fern,
        wirknetz_kern::AbstandErsterOrdnung::KeinEinfluss => Abstand::KeinEinfluss,
    }
}

pub(crate) fn einfluss(e: wirknetz_kern::Einfluss) -> Einfluss {
    Einfluss {
        form: match e.form() {
            wirknetz_kern::Wirkform::Exponent => Wirkform::Exponent,
            wirknetz_kern::Wirkform::RelativJeEinheit => Wirkform::RelativJeEinheit,
            wirknetz_kern::Wirkform::EinheitenJeRelativ => Wirkform::EinheitenJeRelativ,
            wirknetz_kern::Wirkform::Steigung => Wirkform::Steigung,
        },
        wert: e.wert(),
        richtung: match e.richtung() {
            wirknetz_kern::Richtung::Steigt => Richtung::Steigt,
            wirknetz_kern::Richtung::Faellt => Richtung::Faellt,
            wirknetz_kern::Richtung::KeinEinfluss => Richtung::KeinEinfluss,
        },
    }
}

fn zustand(z: wirknetz_kern::Zustand) -> Zustand {
    match z {
        wirknetz_kern::Zustand::Erfuellt => Zustand::Erfuellt,
        wirknetz_kern::Zustand::Verletzt => Zustand::Verletzt,
    }
}

impl<'g> Uebersetzer<'g> {
    pub(crate) fn neu(geladen: &'g Geladen, zusatz: &'g TypVec<ZusatzId, Zusatzblock>) -> Self {
        Self {
            geladen,
            zusatz,
            verzeichnis_g: BTreeSet::new(),
            verzeichnis_b: BTreeSet::new(),
            verzeichnis_z: BTreeSet::new(),
        }
    }

    /// Angaben zu allen bisher genannten Größen und Blöcken.
    pub(crate) fn verzeichnis(&self) -> Verzeichnis {
        let modell = self.modell();
        Verzeichnis {
            groessen: self
                .verzeichnis_g
                .iter()
                .filter_map(|id| groesse_info(modell, *id))
                .collect(),
            bloecke: self
                .verzeichnis_b
                .iter()
                .filter_map(|id| block_info(modell, *id))
                .chain(
                    self.verzeichnis_z
                        .iter()
                        .filter_map(|id| self.zusatz.get(*id))
                        .map(|b| zusatz_info(modell, b)),
                )
                .collect(),
        }
    }

    pub(crate) fn modell(&self) -> &'static Modell {
        self.geladen.modell
    }

    pub(crate) fn g(&mut self, id: GroesseId) -> Result<GroesseName, FrageFehler> {
        let name = self.modell().name(id).ok_or_else(intern)?;
        self.verzeichnis_g.insert(id);
        Ok(GroesseName::neu(name))
    }

    pub(crate) fn b(
        &mut self,
        kennung: Blockkennung,
    ) -> Result<protokoll::Blockkennung, FrageFehler> {
        match kennung {
            Blockkennung::Modell(id) => {
                let block = self.modell().block(id).ok_or_else(intern)?;
                self.verzeichnis_b.insert(id);
                Ok(protokoll::Blockkennung::Modell(BlockName::neu(
                    block.name(),
                )))
            }
            Blockkennung::Zusatz(id) => {
                let block = self.zusatz.get(id).ok_or_else(intern)?;
                self.verzeichnis_z.insert(id);
                Ok(protokoll::Blockkennung::Zusatz(BlockName::neu(
                    block.name(),
                )))
            }
        }
    }

    /// Erste [`protokoll::HOECHSTENS`] Einträge übersetzen, alle zählen.
    fn liste<T, U>(
        &mut self,
        alle: &[T],
        mut f: impl FnMut(&mut Self, &T) -> Result<U, FrageFehler>,
    ) -> Result<Liste<U>, FrageFehler> {
        let gezeigt = alle
            .iter()
            .take(protokoll::HOECHSTENS)
            .map(|t| f(self, t))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Liste::begrenzt(gezeigt, alle.len()))
    }

    fn abstaende(
        &mut self,
        alle: &[wirknetz_kern::Grenzabstand],
    ) -> Result<Liste<AbstandErsterOrdnung>, FrageFehler> {
        self.liste(alle, |s, a| {
            Ok(AbstandErsterOrdnung {
                bekannt: s.g(a.bekannt())?,
                einfluss: einfluss(a.einfluss()),
                abstand: abstand(a.abstand()),
            })
        })
    }

    fn stand(
        &mut self,
        bewertung: Result<&wirknetz_kern::Bewertung, &wirknetz_kern::NachweisFehler>,
    ) -> Result<NachweisStand, FrageFehler> {
        Ok(match bewertung {
            Ok(wirknetz_kern::Bewertung::Auslastung(r)) => {
                NachweisStand::Bewertet(protokoll::Bewertung::Auslastung(Reichweite {
                    links: r.links(),
                    rechts: r.rechts(),
                    auslastung: r.auslastung(),
                    zustand: zustand(r.zustand()),
                    abstaende: self.abstaende(r.abstaende())?,
                }))
            }
            Ok(wirknetz_kern::Bewertung::Abstand(s)) => {
                NachweisStand::Bewertet(protokoll::Bewertung::Abstand(Spielraum {
                    links: s.links(),
                    rechts: s.rechts(),
                    abstand: s.abstand(),
                    zustand: zustand(s.zustand()),
                    abstaende: self.abstaende(s.grenzabstaende())?,
                }))
            }
            Err(f) => NachweisStand::NichtBewertbar {
                text: f.to_string(),
            },
        })
    }

    fn nachweise(
        &mut self,
        antwort: &wirknetz_kern::Antwort,
    ) -> Result<Vec<Nachweis>, FrageFehler> {
        antwort
            .nachweise()
            .iter()
            .map(|n| {
                Ok(Nachweis {
                    stand: self.stand(n.bewertung())?,
                    block: self.b(n.block())?,
                })
            })
            .collect::<Result<Vec<_>, FrageFehler>>()
    }

    /// Die Fälle eines Fallblocks, des Modells oder der Frage.
    pub(crate) fn faelle_von(&self, block: Blockkennung) -> Option<&'g Faelle> {
        faelle_von(self.modell(), Some(self.zusatz), block)
    }

    /// Eine Kennlinie des Modells.
    pub(crate) fn kennlinie_von(&self, block: Blockkennung) -> Option<&'g Kennlinie> {
        let Blockkennung::Modell(id) = block else {
            return None;
        };
        match self.modell().block(id)?.inhalt() {
            Inhalt::Kennlinie(k) => Some(k),
            _ => None,
        }
    }

    /// Name eines Falls.
    pub(crate) fn fall(&self, block: Blockkennung, nummer: usize) -> Result<FallName, FrageFehler> {
        let fall = self
            .faelle_von(block)
            .and_then(|f| f.fall(nummer))
            .ok_or_else(intern)?;
        Ok(FallName::neu(fall.name()))
    }

    fn fallstand(&mut self, f: &wirknetz_kern::Fallstand) -> Result<Fallstand, FrageFehler> {
        let modell = self.modell();
        let faelle = self.faelle_von(f.block()).ok_or_else(intern)?;
        let aktiv = faelle.fall(f.aktiv()).ok_or_else(intern)?;
        let pruefungen = self.liste(f.pruefungen(), |s, p| {
            let fall = faelle.fall(p.fall()).ok_or_else(intern)?;
            let vergleich = fall
                .bedingung()
                .vergleiche()
                .get(p.vergleich())
                .ok_or_else(intern)?;
            Ok(Fallpruefung {
                fall: FallName::neu(fall.name()),
                vergleich: fallvergleich(modell, vergleich),
                stand: s.stand(p.bewertung())?,
            })
        })?;
        Ok(Fallstand {
            block: self.b(f.block())?,
            aktiv: FallName::neu(aktiv.name()),
            gleichung: fallgleichung(modell, aktiv),
            pruefungen,
        })
    }

    fn segmentstand(
        &mut self,
        s: &wirknetz_kern::Segmentstand,
    ) -> Result<Segmentstand, FrageFehler> {
        let k = self.kennlinie_von(s.block()).ok_or_else(intern)?;
        let punkt = |(x, y): (f64, f64)| Stuetzpunkt { x, y };
        Ok(Segmentstand {
            block: self.b(s.block())?,
            x: self.g(k.x())?,
            y: self.g(k.y())?,
            von: punkt(s.von()),
            bis: punkt(s.bis()),
        })
    }

    /// Nimmt die Größen und Blöcke des Ausschnitts ins Verzeichnis auf, wenn er klein genug
    /// für ein Blockbild ist: das Bild nennt sie mit Namen.
    fn merke_ausschnitt(&mut self, geprueft: &GepruefteFrage<'_>) {
        let paare: usize = geprueft.teile().iter().map(wirknetz_kern::Teil::len).sum();
        let zahl = geprueft.bekannt_im_ausschnitt().len() + 2 * paare + geprueft.nachweise().len();
        if zahl > protokoll::GRENZE_BILD {
            return;
        }
        self.verzeichnis_g
            .extend(geprueft.bekannt_im_ausschnitt().iter().copied());
        let bloecke = geprueft
            .teile()
            .iter()
            .flat_map(|t| t.paare().iter().copied())
            .map(|(b, g)| {
                self.verzeichnis_g.insert(g);
                b
            })
            .chain(geprueft.nachweise().iter().copied())
            .collect::<Vec<_>>();
        for b in bloecke {
            match b {
                Blockkennung::Modell(id) => {
                    self.verzeichnis_b.insert(id);
                }
                Blockkennung::Zusatz(id) => {
                    self.verzeichnis_z.insert(id);
                }
            }
        }
    }

    fn antwort(
        mut self,
        frage: &Frage,
        geprueft: &GepruefteFrage<'_>,
        loesung: &wirknetz_kern::Loesung<'_, '_>,
        antwort: &wirknetz_kern::Antwort,
    ) -> Result<Antwort, FrageFehler> {
        let ergebnisse = antwort
            .ergebnisse()
            .iter()
            .map(|e| {
                Ok(Ergebnis {
                    gesucht: self.g(e.gesucht())?,
                    wert: e.wert(),
                    wirkungen: self.liste(e.wirkungen(), |s, w| {
                        Ok(Wirkung {
                            bekannt: s.g(w.bekannt())?,
                            einfluss: einfluss(w.einfluss()),
                            waage: s.liste(w.waage(), |s, b| {
                                Ok(Beitrag {
                                    block: s.b(b.block())?,
                                    wert: b.wert(),
                                })
                            })?,
                        })
                    })?,
                })
            })
            .collect::<Result<Vec<_>, FrageFehler>>()?;
        let stuetzen = antwort
            .stuetzen()
            .iter()
            .map(|s| {
                Ok(Stuetzen {
                    gesucht: self.g(s.gesucht())?,
                    liste: self.liste(s.liste(), |u, st| {
                        Ok(Stuetze {
                            bekannt: u.g(st.bekannt())?,
                            einfluss: einfluss(st.einfluss()),
                        })
                    })?,
                })
            })
            .collect::<Result<Vec<_>, FrageFehler>>()?;
        let nachweise = self.nachweise(antwort)?;
        let faelle = self.liste(antwort.faelle(), Self::fallstand)?;
        let segmente = self.liste(antwort.segmente(), Self::segmentstand)?;
        self.merke_ausschnitt(geprueft);
        let ungenutzte_zusatzbloecke = geprueft
            .ungenutzte_zusatzbloecke()
            .iter()
            .filter_map(|id| self.zusatz.get(*id))
            .map(|b| BlockName::neu(b.name()))
            .collect();
        let verzeichnis = self.verzeichnis();
        Ok(Antwort {
            modell: frage.modell.clone(),
            ausschnitt: Ausschnitt {
                groessen: geprueft.groessen_im_ausschnitt().count(),
                bloecke: geprueft.anzahl_bloecke(),
                schritte: loesung.schritte(),
            },
            start_auskunft: startauskunft(loesung),
            start: frage.start.clone(),
            ergebnisse,
            stuetzen,
            nachweise,
            faelle,
            segmente,
            verzeichnis,
            ungenutzte_zusatzbloecke,
        })
    }
}

fn startauskunft(loesung: &wirknetz_kern::Loesung<'_, '_>) -> Startauskunft {
    let mut auskunft = Startauskunft {
        anlaeufe: loesung.anlaeufe(),
        ..Startauskunft::default()
    };
    for start in loesung.starts() {
        match start {
            Start::Belegung => auskunft.aus_werten += 1,
            Start::Bereichsmitte => auskunft.bereichsmitte += 1,
            Start::Eins => auskunft.bei_eins += 1,
            Start::Anlauf(_) => auskunft.nach_anlauf += 1,
        }
    }
    auskunft
}

pub(crate) fn betroffen(groessen: &[&String], bloecke: &[&Blockname]) -> Betroffen {
    Betroffen {
        groessen: Liste::aus(groessen.iter().map(|n| GroesseName::neu(n.as_str()))),
        bloecke: Liste::aus(bloecke.iter().map(|n| kennung(n))),
    }
}

/// Protokoll-Kennung eines Blocknamens aus dem Kern, mit Herkunft.
pub(crate) fn kennung(name: &Blockname) -> protokoll::Blockkennung {
    let n = BlockName::neu(name.name());
    if name.ist_zusatz() {
        protokoll::Blockkennung::Zusatz(n)
    } else {
        protokoll::Blockkennung::Modell(n)
    }
}

pub(crate) fn struktur_fehler(f: &StrukturFehler) -> FrageFehler {
    let text = f.to_string();
    let struktur = |groessen: &[&String], bloecke: &[&Blockname]| FrageFehler::Struktur {
        betroffen: betroffen(groessen, bloecke),
        text: text.clone(),
    };
    match f {
        StrukturFehler::UnbekannterName { name } => {
            FrageFehler::UnbekannteKennung(Kennung::Groesse(GroesseName::neu(name.as_str())))
        }
        StrukturFehler::UnbekannterBlock { name } => {
            FrageFehler::UnbekannteKennung(Kennung::Block(BlockName::neu(name.as_str())))
        }
        StrukturFehler::KeineUngleichung { block } => struktur(&[], &[block]),
        StrukturFehler::NichtsGesucht => struktur(&[], &[]),
        StrukturFehler::GesuchtIstBekannt { name } => struktur(&[name], &[]),
        StrukturFehler::Unbestimmt { gesucht, frei } => {
            let alle: Vec<&String> = gesucht.iter().chain(frei).collect();
            struktur(&alle, &[])
        }
        StrukturFehler::Ueberzaehlig { bloecke } => {
            let alle: Vec<&Blockname> = bloecke.iter().collect();
            struktur(&[], &alle)
        }
        StrukturFehler::FremdeKennung { .. }
        | StrukturFehler::FremderBlock { .. }
        | StrukturFehler::FremderZusatzblock { .. }
        | StrukturFehler::Intern => FrageFehler::Intern { text },
    }
}

/// Die Fälle eines Fallblocks, des Modells oder einer Frage.
pub(crate) fn faelle_von<'m>(
    modell: &'m Modell,
    zusatz: Option<&'m TypVec<ZusatzId, Zusatzblock>>,
    block: Blockkennung,
) -> Option<&'m Faelle> {
    match block {
        Blockkennung::Modell(id) => match modell.block(id)?.inhalt() {
            Inhalt::Faelle(f) => Some(f),
            _ => None,
        },
        Blockkennung::Zusatz(id) => match zusatz?.get(id)?.inhalt() {
            Zusatzinhalt::Faelle(f) => Some(f),
            Zusatzinhalt::Gleichung { .. } | Zusatzinhalt::Ungleichung { .. } => None,
        },
    }
}

/// Kennung eines Blocks aus seinem Namen im Kern.
fn blockkennung(
    modell: &Modell,
    zusatz: Option<&TypVec<ZusatzId, Zusatzblock>>,
    name: &Blockname,
) -> Option<Blockkennung> {
    if name.ist_zusatz() {
        zusatz?
            .iter()
            .find(|(_, b)| b.name() == name.name())
            .map(|(id, _)| Blockkennung::Zusatz(id))
    } else {
        modell.block_id(name.name()).map(Blockkennung::Modell)
    }
}

/// Ein Fallblock unter den Blöcken ohne Wert, in dem bei diesen Werten kein Fall zutrifft.
fn kein_fall(
    modell: &Modell,
    zusatz: Option<&TypVec<ZusatzId, Zusatzblock>>,
    bloecke: &[Blockname],
    werte: &[(String, f64)],
) -> Option<FrageFehler> {
    let wert = |g: GroesseId| {
        let name = modell.name(g)?;
        werte.iter().find(|(n, _)| n == name).map(|(_, w)| *w)
    };
    bloecke.iter().find_map(|name| {
        let faelle = faelle_von(modell, zusatz, blockkennung(modell, zusatz, name)?)?;
        if faelle.aktiv(&wert) != Some(None) {
            return None;
        }
        let groessen = faelle.groessen();
        Some(FrageFehler::KeinFall {
            block: kennung(name),
            werte: Liste::aus(
                werte
                    .iter()
                    .filter(|(n, _)| groessen.iter().any(|g| modell.name(*g) == Some(n.as_str())))
                    .map(|(n, w)| Belegt {
                        groesse: GroesseName::neu(n.as_str()),
                        wert: *w,
                    }),
            ),
            ohne_sonst: !faelle
                .faelle()
                .iter()
                .any(|f| matches!(f.bedingung(), wirknetz_kern::Bedingung::Sonst)),
        })
    })
}

/// Fehler des Rechnens auf der Leitung. Modell und Zusatzblöcke braucht es, um einen
/// Fallblock ohne zutreffenden Fall zu erkennen: Der Kern meldet ihn als Block ohne Wert.
pub(crate) fn rechen_fehler(
    f: &RechenFehler,
    modell: &Modell,
    zusatz: Option<&TypVec<ZusatzId, Zusatzblock>>,
) -> FrageFehler {
    let text = f.to_string();
    let rechnen = |groessen: &[&String], bloecke: &[&Blockname]| FrageFehler::Rechnen {
        betroffen: betroffen(groessen, bloecke),
        text: text.clone(),
    };
    match f {
        RechenFehler::FehlenderWert { name }
        | RechenFehler::NichtEndlich { name }
        | RechenFehler::NichtPositiv { name, .. }
        | RechenFehler::AusserhalbBereich { name, .. } => rechnen(&[name], &[]),
        RechenFehler::KeineLoesung {
            bloecke,
            ohne_bereich,
            erster,
            ..
        } => {
            // Trifft am ersten Start kein Fall zu, ist das die Auskunft, nicht die Anläufe.
            if let RechenFehler::NichtAuswertbar { bloecke, werte } = erster.as_ref()
                && let Some(f) = kein_fall(modell, zusatz, bloecke, werte)
            {
                return f;
            }
            if matches!(
                erster.as_ref(),
                RechenFehler::Fallsprung { .. } | RechenFehler::AusserhalbKennlinie { .. }
            ) {
                return rechen_fehler(erster, modell, zusatz);
            }
            let g: Vec<&String> = ohne_bereich.iter().collect();
            let b: Vec<&Blockname> = bloecke.iter().collect();
            rechnen(&g, &b)
        }
        RechenFehler::KeineGleichung { block } => rechnen(&[], &[block]),
        RechenFehler::Fallsprung { block, von, nach } => FrageFehler::Fallsprung {
            block: kennung(block),
            von: FallName::neu(von.as_str()),
            nach: FallName::neu(nach.as_str()),
        },
        RechenFehler::AusserhalbKennlinie {
            block,
            groesse,
            wert,
            von,
            bis,
        } => FrageFehler::AusserhalbKennlinie {
            block: kennung(block),
            groesse: GroesseName::neu(groesse.as_str()),
            wert: *wert,
            bereich: protokoll::Bereich {
                unten: *von,
                oben: *bis,
            },
        },
        RechenFehler::NichtAuswertbar { bloecke, werte } => {
            kein_fall(modell, zusatz, bloecke, werte).unwrap_or_else(|| {
                let alle: Vec<&Blockname> = bloecke.iter().collect();
                rechnen(&[], &alle)
            })
        }
        RechenFehler::Singulaer { bloecke } | RechenFehler::KeineKonvergenz { bloecke, .. } => {
            let alle: Vec<&Blockname> = bloecke.iter().collect();
            rechnen(&[], &alle)
        }
        RechenFehler::Intern => FrageFehler::Intern { text },
    }
}
