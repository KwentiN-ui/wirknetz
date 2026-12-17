//! Frage stellen (Anfrage 4): Protokoll-Frage prüfen, rechnen, Antwort übersetzen.

use std::borrow::Cow;
use std::collections::BTreeSet;

use protokoll::{
    Abstand, AbstandErsterOrdnung, Antwort, Ausschnitt, Beitrag, Belegt, Betroffen, BildAnfrage,
    BlockInfo, BlockName, Blockbild, Einfluss, Ergebnis, FallName, Fallpruefung, Fallstand, Frage,
    FrageFehler, Fruehergebnis, GroesseName, Kennung, Kennzeichnung, Liste, Nachweis,
    NachweisStand, NichtAuswertbar, NichtBewertet, OhneZahl, PunktName, Reichweite, Richtung,
    Rolle, Segmentstand, Spielraum, Startauskunft, Stuetze, Stuetzen, Stuetzpunkt, Tendenz,
    Tendenzzeile, Verzeichnis, Wirkform, Wirkung, Wissensform, Zustand,
};
use wirknetz_kern::{
    AuswahlId, Belegung, BlockId, Blockkennung, Blockname, Faelle, GepruefteFrage, GroesseId,
    Inhalt, Kennlinie, Modell, Ort, RechenFehler, Start, StrukturFehler, TypVec, ZusatzFehler,
    ZusatzId, Zusatzblock, Zusatzinhalt, lies_zahl,
};

use crate::bestand::{Bestand, Geladen};

/// Was `checks name` meint: ein Zusatzblock, ein Block, oder die Ungleichungen einer Gruppe
/// (Block mit mehreren Zeilen). Leer, wenn der Name nichts davon nennt.
fn nachweise_zu(
    modell: &Modell,
    kern_frage: &wirknetz_kern::Frage,
    name: &str,
) -> Vec<Blockkennung> {
    if let Some(z) = kern_frage.zusatz_id(name) {
        return vec![Blockkennung::Zusatz(z)];
    }
    if let Some(b) = modell.block_id(name) {
        return vec![Blockkennung::Modell(b)];
    }
    modell
        .gruppe_id(name)
        .and_then(|g| modell.gruppe(g))
        .map(|g| {
            g.bloecke()
                .filter(|b| {
                    modell
                        .block(*b)
                        .is_some_and(|b| matches!(b.inhalt(), Inhalt::Ungleichung { .. }))
                })
                .map(Blockkennung::Modell)
                .collect()
        })
        .unwrap_or_default()
}
use crate::bild;
use crate::text::{
    auswahl_info, block_info, fallgleichung, fallvergleich, groesse_info, zusatz_info,
};

impl Bestand {
    /// Stellt eine Frage. Jede Kennung wird gegen das Modell geprüft, jede Zahl mit der
    /// Zahlenregel des Kerns gelesen. Startwerte wählt der Kern; die Antwort sagt, woher sie kamen.
    ///
    /// # Errors
    /// [`FrageFehler`] nach Ursache: Modell, Kennung, Eingabe, Struktur, Rechnen.
    pub fn frage(&self, frage: &Frage) -> Result<Antwort, FrageFehler> {
        let rechenstand = self.rechenstand(&frage.modell);
        let (voll, nachsicht) = self.bereite_vor_nachsichtig(frage)?;
        let gestellt = nachsicht.frage.as_ref().unwrap_or(frage);
        Self::frage_vorbereitet(gestellt, rechenstand, &voll).map(|mut a| {
            a.nicht_auswertbar = nachsicht.nachweise;
            a.unbestimmt = nachsicht.unbestimmt;
            a
        })
    }

    fn frage_vorbereitet(
        frage: &Frage,
        rechenstand: protokoll::Rechenstand,
        voll: &Vorbereitet<'_>,
    ) -> Result<Antwort, FrageFehler> {
        let t = Uebersetzer::neu(voll.geladen, &voll.geprueft).mit_belegung(&voll.belegung);
        let teilung = voll.geprueft.teilung().map_err(|f| rechen_fehler(&f))?;
        // Ohne Block unterhalb von Stärke ist die Teilfrage die Frage selbst: einmal lösen,
        // ohne Frühantwort. Sonst die Teilfrage lösen und die Frühantwort aus derselben
        // Lösung bilden.
        let teil = match voll
            .geprueft
            .teilfrage(&teilung)
            .map_err(|f| rechen_fehler(&f))?
        {
            Some(Cow::Borrowed(_)) => {
                let (loesung, antwort) = loese(voll)?;
                return t.antwort(
                    rechenstand,
                    frage,
                    &voll.geprueft,
                    &teilung,
                    Some((&loesung, &antwort)),
                    None,
                );
            }
            Some(Cow::Owned(teil)) => Some(teil),
            None => None,
        };
        let Some(teil) = teil else {
            let frueh = wirknetz_kern::Fruehantwort::aus_loesung(&voll.geprueft, &teilung, None)
                .map_err(|f| rechen_fehler(&f))?;
            return t.antwort(
                rechenstand,
                frage,
                &voll.geprueft,
                &teilung,
                None,
                Some(&frueh),
            );
        };
        let teil = Vorbereitet {
            geladen: voll.geladen,
            geprueft: teil,
            belegung: voll.belegung.clone(),
        };
        let (loesung, antwort) = loese(&teil)?;
        let frueh =
            wirknetz_kern::Fruehantwort::aus_loesung(&voll.geprueft, &teilung, Some(&loesung))
                .map_err(|f| mit_passendem_punkt(rechen_fehler(&f), voll))?;
        t.antwort(
            rechenstand,
            frage,
            &voll.geprueft,
            &teilung,
            Some((&loesung, &antwort)),
            Some(&frueh),
        )
    }

    /// Wie [`Bestand::bereite_vor`], aber mit der Teilfrage der Größen mit Zahl, wenn im
    /// Ausschnitt ein Block unterhalb von Stärke liegt: für Rechengang und Verlauf, die es
    /// nur für Größen mit Zahl gibt.
    /// Dazu die gewählten Nachweise, die die Teilfrage weglässt.
    pub(crate) fn bereite_vor_mit_zahl(
        &self,
        frage: &Frage,
    ) -> Result<(Vorbereitet<'_>, Weggelassen), FrageFehler> {
        let (voll, _) = self.bereite_vor_nachsichtig(frage)?;
        let teilung = voll.geprueft.teilung().map_err(|f| rechen_fehler(&f))?;
        let weggelassen = Weggelassen::aus(&teilung);
        let teil = match voll
            .geprueft
            .teilfrage(&teilung)
            .map_err(|f| rechen_fehler(&f))?
        {
            Some(Cow::Owned(teil)) => Some(teil),
            // Die Frage selbst, oder nichts mit Zahl: Dann meldet das Rechnen selbst, was
            // fehlt.
            Some(Cow::Borrowed(_)) | None => None,
        };
        Ok(match teil {
            Some(teil) => (
                Vorbereitet {
                    geladen: voll.geladen,
                    geprueft: teil,
                    belegung: voll.belegung,
                },
                weggelassen,
            ),
            None => (voll, weggelassen),
        })
    }

    /// Blockbild des Ausschnitts einer Frage mit den aufgeklappten Teilen. Gerechnet wird
    /// nicht; das Bild folgt aus der Struktur.
    ///
    /// # Errors
    /// [`FrageFehler`] wie bei [`Bestand::frage`], ohne Rechenfehler.
    pub fn blockbild(&self, anfrage: &BildAnfrage) -> Result<Blockbild, FrageFehler> {
        let (
            Vorbereitet {
                geladen,
                geprueft,
                belegung,
            },
            _,
        ) = self.bereite_vor_nachsichtig(&anfrage.frage)?;
        bild::blockbild(
            self.rechenstand(&anfrage.frage.modell),
            &geprueft,
            geladen.struktur(),
            &anfrage.offen,
            &belegung,
        )
        .ok_or_else(|| FrageFehler::Intern {
            text: t!(
                "Blockbild nicht berechenbar",
                "block picture not computable"
            )
            .to_owned(),
        })
    }

    /// Wie [`Bestand::bereite_vor`], aber nachsichtig: Nachweise, die die Frage unbestimmt
    /// machen, bleiben weg (siehe unten); bleiben danach einige gesuchte Größen unbestimmt,
    /// andere aber nicht, wird die Frage ohne die unbestimmten beantwortet. Was wegblieb,
    /// steht in der [`Nachsicht`], dazu die verkleinerte Frage.
    pub(crate) fn bereite_vor_nachsichtig(
        &self,
        frage: &Frage,
    ) -> Result<(Vorbereitet<'_>, Nachsicht), FrageFehler> {
        let streng = match self.nachweise_nachsichtig(frage) {
            Ok((v, nachweise)) => {
                return Ok((
                    v,
                    Nachsicht {
                        nachweise,
                        ..Nachsicht::default()
                    },
                ));
            }
            Err(f) => f,
        };
        let FrageFehler::Struktur { fehlt, .. } = &streng else {
            return Err(streng);
        };
        // Welche gesuchten Größen unbestimmt sind, sagt der Kern.
        let Ok((geladen, kern_frage, _)) = self.kern_frage(frage) else {
            return Err(streng);
        };
        let Err(StrukturFehler::Unbestimmt { gesucht, .. }) =
            geladen.struktur().pruefe(&kern_frage)
        else {
            return Err(streng);
        };
        let ist_offen = |e: &protokoll::Eintrag| {
            matches!(e.rolle, Rolle::Gesucht) && gesucht.iter().any(|g| g == e.groesse.als_str())
        };
        let offen = frage.groessen.iter().filter(|e| ist_offen(e)).count();
        let gesucht_zahl = frage
            .groessen
            .iter()
            .filter(|e| matches!(e.rolle, Rolle::Gesucht))
            .count();
        if offen == 0 || offen == gesucht_zahl {
            return Err(streng);
        }
        let mut rest = frage.clone();
        rest.groessen.retain(|e| !ist_offen(e));
        let Ok((v, nachweise)) = self.nachweise_nachsichtig(&rest) else {
            return Err(streng);
        };
        Ok((
            v,
            Nachsicht {
                nachweise,
                unbestimmt: fehlt.clone(),
                frage: Some(rest),
            },
        ))
    }

    /// Wie [`Bestand::bereite_vor`], aber nachsichtig mit gewählten Nachweisen: Macht einer
    /// die Frage unbestimmt (meist, weil seine Grenze keinen Wert hat), bleibt er weg und
    /// steht mit dem, was ihm fehlt, in der zweiten Liste. Die Antwort gilt dann ohne ihn.
    fn nachweise_nachsichtig(
        &self,
        frage: &Frage,
    ) -> Result<(Vorbereitet<'_>, Vec<NichtAuswertbar>), FrageFehler> {
        let (geladen, kern_frage, belegung) = self.kern_frage(frage)?;
        let struktur = geladen.struktur();
        let modell = geladen.modell();
        let fehler = match struktur.pruefe(&kern_frage) {
            Ok(geprueft) => {
                return Ok((
                    Vorbereitet {
                        geladen,
                        geprueft,
                        belegung,
                    },
                    Vec::new(),
                ));
            }
            Err(f) => f,
        };
        let streng = || Err(struktur_fehler(&fehler, Some(modell)));
        if frage.nachweise.is_empty() || !matches!(fehler, StrukturFehler::Unbestimmt { .. }) {
            return streng();
        }
        let ohne = kern_frage
            .clone()
            .mit_nachweisen(Vec::<Blockkennung>::new());
        if struktur.pruefe(&ohne).is_err() {
            return streng();
        }
        let mut behalten: Vec<Blockkennung> = Vec::new();
        let mut weg = Vec::new();
        for name in &frage.nachweise {
            for id in nachweise_zu(modell, &kern_frage, name.als_str()) {
                if behalten.contains(&id) {
                    continue;
                }
                let mit: Vec<Blockkennung> = behalten
                    .iter()
                    .copied()
                    .chain(std::iter::once(id))
                    .collect();
                match struktur.pruefe(&kern_frage.clone().mit_nachweisen(mit)) {
                    Ok(_) => behalten.push(id),
                    Err(e) => weg.push(NichtAuswertbar {
                        nachweis: name.clone(),
                        fehlt: match struktur_fehler(&e, Some(modell)) {
                            // Legt keine Gleichung die Größe fest (meist die Grenze), genügt ein
                            // Wert für sie: Das ist dann der Vorschlag.
                            FrageFehler::Struktur { fehlt, .. } => fehlt
                                .into_iter()
                                .map(|mut f| {
                                    if f.vorschlaege.is_empty()
                                        && let Some(info) = modell
                                            .groesse_id(f.gesucht.als_str())
                                            .and_then(|id| crate::text::groesse_info(modell, id))
                                    {
                                        f.vorschlaege.push(vec![info]);
                                    }
                                    f
                                })
                                .collect(),
                            _ => Vec::new(),
                        },
                    }),
                }
            }
        }
        let geprueft = struktur
            .pruefe(&kern_frage.mit_nachweisen(behalten))
            .map_err(|f| struktur_fehler(&f, Some(modell)))?;
        Ok((
            Vorbereitet {
                geladen,
                geprueft,
                belegung,
            },
            weg,
        ))
    }

    /// Prüft die Frage gegen das Modell und baut die Belegung des Orts: Werte des
    /// Startpunkts, darüber die eingegebenen Werte.
    pub(crate) fn bereite_vor(&self, frage: &Frage) -> Result<Vorbereitet<'_>, FrageFehler> {
        let (geladen, kern_frage, belegung) = self.kern_frage(frage)?;
        let geprueft = geladen
            .struktur()
            .pruefe(&kern_frage)
            .map_err(|f| struktur_fehler(&f, Some(geladen.modell())))?;
        Ok(Vorbereitet {
            geladen,
            geprueft,
            belegung,
        })
    }

    /// Nachweise des Modells, die noch nicht in der Frage stehen und sich mit ihr
    /// auswerten lassen: Mit jedem einzeln dazu ist die Frage weiter bestimmt. Gerechnet
    /// wird nicht, nur die Struktur geprüft, je Nachweis einmal.
    ///
    /// # Errors
    /// [`FrageFehler`] wie bei [`Bestand::frage`], ohne Rechenfehler: Die Frage selbst
    /// muss bestimmt sein.
    pub fn passende_nachweise(&self, frage: &Frage) -> Result<Vec<BlockInfo>, FrageFehler> {
        let (geladen, kern_frage, _) = self.kern_frage(frage)?;
        let struktur = geladen.struktur();
        let modell = geladen.modell();
        struktur
            .pruefe(&kern_frage)
            .map_err(|f| struktur_fehler(&f, Some(modell)))?;
        let schon: Vec<Blockkennung> = kern_frage.nachweise().to_vec();
        let passend = geladen
            .nachweis_bloecke()
            .filter(|id| !schon.contains(&Blockkennung::Modell(*id)))
            .filter(|id| {
                let mit: Vec<Blockkennung> = schon
                    .iter()
                    .copied()
                    .chain(std::iter::once(Blockkennung::Modell(*id)))
                    .collect();
                struktur
                    .pruefe(&kern_frage.clone().mit_nachweisen(mit))
                    .is_ok()
            })
            .filter_map(|id| block_info(modell, id))
            .collect();
        Ok(passend)
    }

    /// Was die Frage und die Vorgabe der Suche nennen, das es im Modell nicht (mehr) gibt:
    /// Größen, Nachweise, den Startpunkt, Auswahlen und Zeilen, je einmal, etwa nach dem
    /// Löschen oder Umbenennen in der Codeansicht. Leer, solange die Datei Fehler hat (dann
    /// fehlt ein Element vielleicht nur, weil es fehlerhaft ist) oder kein Modell geladen ist.
    #[must_use]
    pub fn verschwunden(&self, frage: &Frage, vorgabe: &protokoll::Suchvorgabe) -> Vec<Kennung> {
        if !matches!(
            self.rechenstand(&frage.modell).modell,
            protokoll::Modellgueltigkeit::Fehlerfrei
        ) {
            return Vec::new();
        }
        let Ok(geladen) = self.geladen(&frage.modell) else {
            return Vec::new();
        };
        let modell = geladen.modell();
        let mut weg: Vec<Kennung> = Vec::new();
        let mut nimm = |k: Kennung| {
            if !weg.contains(&k) {
                weg.push(k);
            }
        };
        let groessen = frage
            .groessen
            .iter()
            .map(|e| &e.groesse)
            .chain(frage.bereiche.iter().map(|b| &b.groesse))
            .chain(frage.streuungen.iter().map(|b| &b.groesse))
            .chain(&frage.konstanten)
            .chain(vorgabe.ziel.iter().map(|(g, _)| g))
            .chain(vorgabe.optimiert.iter().map(|o| &o.groesse))
            .chain(
                vorgabe
                    .auslegungsfaelle
                    .iter()
                    .flat_map(|f| f.werte.iter().map(|(g, _)| g)),
            );
        for g in groessen {
            if modell.groesse_id(g.als_str()).is_none() && modell.auswahl_id(g.als_str()).is_none()
            {
                nimm(Kennung::Groesse(g.clone()));
            }
        }
        let zusatz: Vec<&str> = frage
            .zusatz
            .iter()
            .filter_map(|z| protokoll::zusatz_name(z))
            .collect();
        for b in &frage.nachweise {
            if !zusatz.contains(&b.als_str())
                && modell.block_id(b.als_str()).is_none()
                && modell.gruppe_id(b.als_str()).is_none()
            {
                nimm(Kennung::Block(b.clone()));
            }
        }
        if let Some(p) = &frage.start
            && modell.punkt(p.als_str()).is_none()
        {
            nimm(Kennung::Punkt(p.clone()));
        }
        for w in &frage.wahlen {
            if let Err(FrageFehler::UnbekannteKennung(k)) = zeilenwahl(modell, w) {
                nimm(k);
            }
        }
        weg
    }

    /// Für die Vorschläge des Finders: was der Frage fehlt (bei einer unbestimmten Frage)
    /// und welche Nachweise sich zusätzlich auswerten lassen (bei einer bestimmten).
    pub(crate) fn fehlt_und_passend(
        &self,
        frage: &Frage,
    ) -> (Vec<protokoll::Fehlt>, Vec<BlockInfo>) {
        let Ok((geladen, kern_frage, _)) = self.kern_frage(frage) else {
            return (Vec::new(), Vec::new());
        };
        let struktur = geladen.struktur();
        match struktur.pruefe(&kern_frage) {
            Ok(_) => (
                Vec::new(),
                self.passende_nachweise(frage).unwrap_or_default(),
            ),
            Err(f) => match struktur_fehler(&f, Some(geladen.modell())) {
                FrageFehler::Struktur { fehlt, .. } => (fehlt, Vec::new()),
                _ => (Vec::new(), Vec::new()),
            },
        }
    }

    /// Geladenes Modell, Frage des Kerns (ungeprüft) und Belegung des Orts.
    pub(crate) fn kern_frage(
        &self,
        frage: &Frage,
    ) -> Result<(&Geladen, wirknetz_kern::Frage, Belegung), FrageFehler> {
        let gelesen = self.geladen(&frage.modell)?;
        let geladen = gelesen.fuer_frage(frage.spanne.is_some());
        let modell = geladen.modell();
        let groesse = |name: &GroesseName| {
            modell
                .groesse_id(name.als_str())
                .ok_or_else(|| FrageFehler::UnbekannteKennung(Kennung::Groesse(name.clone())))
        };

        let mut bekannt = Vec::new();
        let mut gesucht = Vec::new();
        let mut werte = Belegung::neu();
        // Größen über einem Bereich ohne eigenen Wert: Startpunkt, wenn er in der Spanne
        // liegt, sonst deren Mitte.
        let mut ohne_wert = Vec::new();
        for eintrag in &frage.groessen {
            let id = groesse(&eintrag.groesse)?;
            match &eintrag.rolle {
                Rolle::Bekannt(text)
                    if text.trim().is_empty() && frage.bereich(&eintrag.groesse).is_some() =>
                {
                    bekannt.push(id);
                    ohne_wert.push((id, frage.bereich(&eintrag.groesse)));
                }
                Rolle::Bekannt(text) => {
                    // Eine Einheit darf dabeistehen (`20 cm`): Die Oberfläche rechnet schon
                    // beim Tippen, bevor sie selbst umrechnet.
                    let eingabe = protokoll::dezimalpunkt(text);
                    let wert = match modell.groesse(id) {
                        Some(g) => wirknetz_kern::wertangabe::lies_eingabe(&eingabe, g)
                            .map_err(|f| unlesbar(modell, eintrag, text, &f))?,
                        None => {
                            lies_zahl(&eingabe).map_err(|f| unlesbar(modell, eintrag, text, &f))?
                        }
                    };
                    bekannt.push(id);
                    werte.setze(id, wert);
                }
                Rolle::Gesucht => gesucht.push(id),
                Rolle::Frei => {}
            }
        }
        // Streuende Größen mit ihrer Spanne; ohne lesbare Spanne tragen sie nichts bei.
        let mut streuung = Vec::new();
        for a in &frage.streuungen {
            let id = groesse(&a.groesse)?;
            if let Some(k) = a
                .spanne()
                .and_then(|(von, bis)| wirknetz_kern::Kastengroesse::neu(id, von, bis).ok())
            {
                streuung.push(k);
            }
        }
        let bloecke = zusatzbloecke(modell, &frage.zusatz)?;
        let kern_frage = wirknetz_kern::Frage::neu(bekannt, gesucht)
            .mit_streuung(streuung)
            .mit_zusatzbloecken(bloecke)
            .map_err(|f| zusatz_fehler(frage.zusatz.last().map_or("", String::as_str), &f))?;
        // Zusatzblöcke tragen keinen Namen eines Modellblocks; der Name ist also eindeutig.
        let mut nachweise: Vec<Blockkennung> = Vec::new();
        for name in &frage.nachweise {
            let ids = nachweise_zu(modell, &kern_frage, name.als_str());
            if ids.is_empty() {
                return Err(FrageFehler::UnbekannteKennung(Kennung::Block(name.clone())));
            }
            for id in ids {
                if !nachweise.contains(&id) {
                    nachweise.push(id);
                }
            }
        }
        let start = match &frage.start {
            Some(name) => Some(
                modell
                    .punkt(name.als_str())
                    .ok_or_else(|| FrageFehler::UnbekannteKennung(Kennung::Punkt(name.clone())))?,
            ),
            None => None,
        };
        let mut belegung = start.map_or_else(Belegung::neu, Belegung::aus_punkt);
        for (g, w) in werte.iter() {
            belegung.setze(g, w);
        }
        for (id, angabe) in ohne_wert {
            if let Some((von, bis)) = angabe.and_then(|a| spanne(modell, id, a))
                && !belegung.wert(id).is_some_and(|w| (von..=bis).contains(&w))
            {
                belegung.setze(id, 0.5 * (von + bis));
            }
        }
        for w in &frage.wahlen {
            let (auswahl, zeile) = zeilenwahl(modell, w)?;
            belegung.waehle(auswahl, zeile);
        }
        let kern_frage = mit_spanne(gelesen.modell(), frage, kern_frage, &mut belegung)?;

        // Der Startpunkt ist der Bezug der Stärke-Blöcke. Die Wahlen stehen fest: Fälle
        // anderer Zeilen gehören nicht zur Frage.
        let kern_frage = kern_frage
            .mit_nachweisen(nachweise)
            .mit_festen_wahlen(belegung.wahlen());
        let kern_frage = match start {
            Some(punkt) => kern_frage.mit_bezug(punkt),
            None => kern_frage,
        };
        Ok((geladen, kern_frage, belegung))
    }
}

/// Die Frage über der Spanne der geteilten Laufgröße, wenn sie eine nennt: Grenzen mit
/// Zahl werden bekannt, mit Formel Zusatzblöcke. `gelesen` ist das Modell, wie es gelesen
/// ist (nicht das zeitliche).
fn mit_spanne(
    gelesen: &Modell,
    frage: &Frage,
    kern_frage: wirknetz_kern::Frage,
    belegung: &mut Belegung,
) -> Result<wirknetz_kern::Frage, FrageFehler> {
    let Some(b) = &frage.spanne else {
        return Ok(kern_frage);
    };
    let spanne = wirknetz_kern::Zeitspanne::lies(gelesen, b.groesse.als_str(), &b.von, &b.bis)
        .map_err(|f| FrageFehler::EingabeUnlesbar {
            groesse: b.groesse.clone(),
            eingabe: format!("{}..{}", b.von, b.bis),
            text: f.to_string(),
        })?;
    kern_frage
        .mit_spanne(&spanne, belegung)
        .map_err(|f| zusatz_fehler(b.groesse.als_str(), &f))
}

/// Die Spanne einer Größe über einem Bereich: wie angegeben, ohne Angabe der Bereich der
/// Größe im Modell; `None`, wenn beides fehlt oder der Bereich im Modell offen ist.
pub(crate) fn spanne(
    modell: &Modell,
    id: GroesseId,
    angabe: &protokoll::Bereichsangabe,
) -> Option<(f64, f64)> {
    angabe.spanne().or_else(|| {
        modell
            .groesse(id)
            .and_then(wirknetz_kern::Groesse::bereich)
            .and_then(|b| b.geschlossen())
    })
}

/// Auswahl und Zeilennummer einer Wahl der Frage.
pub(crate) fn zeilenwahl(
    modell: &Modell,
    w: &protokoll::Wahl,
) -> Result<(AuswahlId, usize), FrageFehler> {
    let id = modell
        .auswahl_id(w.auswahl.als_str())
        .ok_or_else(|| FrageFehler::UnbekannteKennung(Kennung::Auswahl(w.auswahl.clone())))?;
    let zeile = modell
        .auswahl(id)
        .and_then(|a| a.zeile(w.zeile.als_str()))
        .ok_or_else(|| FrageFehler::UnbekannteKennung(Kennung::Zeile(w.clone())))?;
    if let Some(durch) = modell.bestimmt_durch(id) {
        return Err(FrageFehler::BestimmteTabelle {
            auswahl: w.auswahl.clone(),
            durch: protokoll::AuswahlName::neu(modell.auswahl(durch).map_or("", |a| a.name())),
        });
    }
    Ok((id, zeile))
}

/// Fehler einer unlesbaren Eingabe. Ist sie eine Formel über Größen des Modells, schlägt der
/// Fehler den Zusatzblock vor, der sie übernimmt.
fn unlesbar(
    modell: &Modell,
    eintrag: &protokoll::Eintrag,
    text: &str,
    f: &impl std::fmt::Display,
) -> FrageFehler {
    if text.trim().is_empty() {
        let beschreibung = modell
            .groesse_id(eintrag.groesse.als_str())
            .and_then(|id| crate::text::groesse_info(modell, id))
            .map(|i| i.beschreibung)
            .unwrap_or_default();
        return FrageFehler::WertFehlt {
            groesse: eintrag.groesse.clone(),
            beschreibung,
        };
    }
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
/// Was eine nachsichtig vorbereitete Frage weggelassen hat.
#[derive(Debug, Default)]
pub(crate) struct Nachsicht {
    /// Gewählte Nachweise, die sich nicht auswerten lassen.
    pub(crate) nachweise: Vec<NichtAuswertbar>,
    /// Gesuchte Größen, die unbestimmt bleiben, mit dem, was ihnen fehlt.
    pub(crate) unbestimmt: Vec<protokoll::Fehlt>,
    /// Die Frage ohne die unbestimmten gesuchten Größen, falls welche wegfielen.
    pub(crate) frage: Option<Frage>,
}

pub(crate) struct Vorbereitet<'b> {
    pub(crate) geladen: &'b Geladen,
    pub(crate) geprueft: GepruefteFrage<'b>,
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
    verzeichnis_a: BTreeSet<AuswahlId>,
    /// Werte der Frage, für den Widerspruch an überbestimmten Stellen.
    belegung: Option<&'g Belegung>,
}

fn intern() -> FrageFehler {
    FrageFehler::Intern {
        text: t!(
            "Kennung aus dem Kern ohne Namen",
            "identifier from the core without a name"
        )
        .to_owned(),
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
    pub(crate) fn neu(geladen: &'g Geladen, geprueft: &'g GepruefteFrage<'_>) -> Self {
        Self {
            geladen,
            zusatz: geprueft.zusatzbloecke(),
            verzeichnis_g: BTreeSet::new(),
            verzeichnis_b: BTreeSet::new(),
            verzeichnis_z: BTreeSet::new(),
            verzeichnis_a: BTreeSet::new(),
            belegung: None,
        }
    }

    /// Mit den Werten der Frage: Dann beziffert die Antwort Widersprüche an überbestimmten
    /// Stellen.
    pub(crate) fn mit_belegung(mut self, belegung: &'g Belegung) -> Self {
        self.belegung = Some(belegung);
        self
    }

    /// Überzähliges an der Frage, mit Widerspruch je Stelle, wenn eine Lösung da ist.
    fn ueberzaehlig(
        &mut self,
        voll: &GepruefteFrage<'_>,
        loesung: Option<&wirknetz_kern::Loesung<'_, '_>>,
    ) -> Result<protokoll::Ueberzaehlig, FrageFehler> {
        let Some(u) = self.geladen.struktur().ueberschuss(voll) else {
            return Ok(protokoll::Ueberzaehlig::default());
        };
        // Stationär wirken Anfangswerte auf nichts; das ist kein Hinweis wert (K9 C1).
        let nur_mit_spanne = self.geladen.modell().nur_mit_spanne();
        let nicht_gebraucht = u
            .nicht_gebraucht()
            .iter()
            .filter(|g| !nur_mit_spanne.contains(g))
            .map(|&g| self.g(g))
            .collect::<Result<Vec<_>, _>>()?;
        let mut stellen = Vec::new();
        for st in u.stellen() {
            let stand = match (loesung, self.belegung) {
                (Some(l), Some(b)) => match l.widerspruch(st, b) {
                    wirknetz_kern::Widerspruch::Stimmt(_) => protokoll::Widerspruchsstand::Stimmt,
                    wirknetz_kern::Widerspruch::Widerspricht(a) => {
                        protokoll::Widerspruchsstand::Widerspricht {
                            links: a.links(),
                            rechts: a.rechts(),
                            relativ: a.relativ(),
                        }
                    }
                    wirknetz_kern::Widerspruch::OhneZahl => protokoll::Widerspruchsstand::OhneZahl,
                },
                _ => protokoll::Widerspruchsstand::OhneZahl,
            };
            stellen.push(protokoll::Ueberbestimmt {
                block: self.b(st.block())?,
                bekannte: st
                    .bekannte()
                    .iter()
                    .map(|&g| self.g(g))
                    .collect::<Result<Vec<_>, _>>()?,
                stand,
            });
        }
        Ok(protokoll::Ueberzaehlig {
            nicht_gebraucht,
            stellen,
        })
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
            auswahlen: self
                .verzeichnis_a
                .iter()
                .filter_map(|id| auswahl_info(modell, *id))
                .collect(),
        }
    }

    /// Eine Wahl auf der Leitung; die Auswahl kommt ins Verzeichnis.
    pub(crate) fn wahl(
        &mut self,
        w: wirknetz_kern::Zeilenwahl,
    ) -> Result<protokoll::Wahl, FrageFehler> {
        let wahl = crate::text::wahl(self.modell(), w).ok_or_else(intern)?;
        self.verzeichnis_a.insert(w.auswahl);
        Ok(wahl)
    }

    /// Name einer Auswahl; sie kommt ins Verzeichnis.
    pub(crate) fn a(&mut self, id: AuswahlId) -> Result<protokoll::AuswahlName, FrageFehler> {
        let auswahl = self.modell().auswahl(id).ok_or_else(intern)?;
        self.verzeichnis_a.insert(id);
        Ok(protokoll::AuswahlName::neu(auswahl.name()))
    }

    pub(crate) fn modell(&self) -> &'g Modell {
        self.geladen.modell()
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

    /// Eine Kennlinie, des Modells oder der Frage.
    pub(crate) fn kennlinie_von(&self, block: Blockkennung) -> Option<&'g Kennlinie> {
        match block {
            Blockkennung::Modell(id) => match self.modell().block(id)?.inhalt() {
                Inhalt::Kennlinie(k) => Some(k),
                _ => None,
            },
            Blockkennung::Zusatz(id) => match self.zusatz.get(id)?.inhalt() {
                Zusatzinhalt::Kennlinie(k) => Some(k),
                Zusatzinhalt::Gleichung { .. }
                | Zusatzinhalt::Ungleichung { .. }
                | Zusatzinhalt::Faelle(_)
                | Zusatzinhalt::Abhaengigkeit { .. }
                | Zusatzinhalt::Richtung { .. }
                | Zusatzinhalt::Staerke { .. } => None,
            },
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

    /// Ob der Block die Formelspalte einer Variantentabelle ist (`Tabelle (Spalte)`).
    fn ist_tabellenspalte(&self, block: Blockkennung) -> bool {
        let Blockkennung::Modell(id) = block else {
            return false;
        };
        // Die Fälle, in die ein Skizzenplatz aufgelöst ist, gehören der Tabelle.
        if self
            .modell()
            .skizzenplaetze()
            .iter()
            .any(|p| p.bloecke().contains(&id))
        {
            return true;
        }
        let Some(b) = self.modell().block(id) else {
            return false;
        };
        let name = b.name();
        name.strip_suffix(')')
            .and_then(|n| n.split_once(" ("))
            .is_some_and(|(tabelle, spalte)| {
                self.modell().auswahl_id(tabelle).is_some()
                    && wirknetz_kern::katalogspalte_name(tabelle, spalte) == name
            })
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
        let wahlpruefungen = f
            .wahlpruefungen()
            .iter()
            .map(|w| {
                let fall = faelle.fall(w.fall()).ok_or_else(intern)?;
                Ok(protokoll::Wahlpruefung {
                    fall: FallName::neu(fall.name()),
                    wahl: self.wahl(w.wahl())?,
                    trifft_zu: w.trifft_zu(),
                })
            })
            .collect::<Result<Vec<_>, FrageFehler>>()?;
        Ok(Fallstand {
            block: self.b(f.block())?,
            aktiv: FallName::neu(aktiv.name()),
            gleichung: fallgleichung(modell, aktiv),
            pruefungen,
            wahlpruefungen,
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

    /// Die Antwort auf der Leitung. `geloest` ist die Lösung der Größen mit Zahl (`None`,
    /// wenn keine eine hat), `frueh` die Frühantwort, wenn ein Block unterhalb von Stärke
    /// im Ausschnitt liegt. Ergebnisse in der Reihenfolge der Frage.
    #[expect(clippy::too_many_lines, reason = "ein Abschnitt je Teil der Antwort")]
    fn antwort(
        mut self,
        rechenstand: protokoll::Rechenstand,
        frage: &Frage,
        voll: &GepruefteFrage<'_>,
        teilung: &wirknetz_kern::Teilung,
        geloest: Option<(&wirknetz_kern::Loesung<'_, '_>, &wirknetz_kern::Antwort)>,
        frueh: Option<&wirknetz_kern::Fruehantwort>,
    ) -> Result<Antwort, FrageFehler> {
        // Gesuchte Verläufe stehen als Kurven in den Laufbildern, nicht unter den Ergebnissen.
        let modell = self.modell();
        let ergebnisse = voll
            .gesucht()
            .iter()
            .filter(|&&g| modell.feldrolle(g).is_none())
            .map(|&g| {
                if let Some(e) = geloest.and_then(|(_, a)| a.ergebnis(g)) {
                    return Ok(Fruehergebnis::MitZahl(self.ergebnis(e)?));
                }
                match frueh.and_then(|f| f.ergebnis(g)) {
                    Some(wirknetz_kern::Fruehergebnis::OhneZahl(o)) => {
                        Ok(Fruehergebnis::OhneZahl(self.ohne_zahl(o)?))
                    }
                    Some(wirknetz_kern::Fruehergebnis::MitZahl(e)) => {
                        Ok(Fruehergebnis::MitZahl(self.ergebnis(e)?))
                    }
                    None => Err(intern()),
                }
            })
            .collect::<Result<Vec<_>, FrageFehler>>()?;
        let (stuetzen, nachweise, faelle, segmente) = match geloest {
            Some((_, antwort)) => (
                antwort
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
                            wahlen: s
                                .wahlen()
                                .iter()
                                .map(|w| self.wahl(*w))
                                .collect::<Result<_, _>>()?,
                        })
                    })
                    .collect::<Result<Vec<_>, FrageFehler>>()?,
                self.nachweise(antwort)?,
                {
                    // Formelspalten einer Variantentabelle sind innen ein Fallblock; die
                    // Karte der Tabelle zeigt Zeile und Zellen schon, „Fälle“ nicht.
                    let eigene: Vec<&wirknetz_kern::Fallstand> = antwort
                        .faelle()
                        .iter()
                        .filter(|f| !self.ist_tabellenspalte(f.block()))
                        .collect();
                    self.liste(&eigene, |s, f| s.fallstand(f))?
                },
                self.liste(antwort.segmente(), Self::segmentstand)?,
            ),
            None => (
                Vec::new(),
                Vec::new(),
                Liste::aus(std::iter::empty()),
                Liste::aus(std::iter::empty()),
            ),
        };
        let heben = frueh
            .map(|f| f.heben().iter().map(|b| self.b(*b)).collect())
            .transpose()?
            .unwrap_or_default();
        let bezug = frueh
            .and_then(wirknetz_kern::Fruehantwort::bezug)
            .or_else(|| geloest.and_then(|(_, a)| a.bezug()))
            .map(PunktName::neu);
        let nicht_bewertet = Weggelassen::aus(teilung).auf_leitung(&mut self)?;
        let belegung = geloest.map(|(l, _)| l.belegung());
        let wahlen = voll
            .auswahlen_im_ausschnitt()
            .into_iter()
            .filter_map(|auswahl| {
                let zeile = belegung.as_ref()?.wahl(auswahl)?;
                Some(self.wahl(wirknetz_kern::Zeilenwahl { auswahl, zeile }))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let nachbarquellen = self.nachbarquellen(voll)?;
        let laeufe = match geloest {
            Some((l, a)) => self.laeufe(l, a)?,
            None => Vec::new(),
        };
        let einfluss_offen = geloest
            .and_then(|(_, a)| a.einfluss_grund())
            .map(ToString::to_string);
        let abtasthinweise = geloest
            .map(|(_, a)| {
                a.abtasthinweise()
                    .iter()
                    .map(|h| protokoll::Abtasthinweis {
                        text: h.to_string(),
                        skizze: h.skizze().to_owned(),
                        zeile: if h.vorhanden() {
                            String::new()
                        } else {
                            format!("{} {} {}", h.bedingung(), h.erster(), h.zweiter())
                        },
                    })
                    .collect()
            })
            .unwrap_or_default();
        // Die Werte des Startpunkts, um zu sehen, ob die Lösung bei ihnen angekommen ist.
        let punkt = frage
            .start
            .as_ref()
            .and_then(|p| self.modell().punkt(p.als_str()))
            .map(Belegung::aus_punkt);
        let ueberzaehlig = self.ueberzaehlig(voll, geloest.map(|(l, _)| l))?;
        self.merke_ausschnitt(voll);
        let ungenutzte_zusatzbloecke = self.ungenutzte(voll);
        let verzeichnis = self.verzeichnis();
        Ok(Antwort {
            rechenstand,
            modell: frage.modell.clone(),
            ausschnitt: Ausschnitt {
                groessen: voll.groessen_im_ausschnitt().count(),
                bloecke: voll.anzahl_bloecke(),
                schritte: geloest.map_or(0, |(l, _)| l.schritte()),
            },
            start_auskunft: geloest.map_or_else(Startauskunft::default, |(l, _)| {
                startauskunft(l, punkt.as_ref())
            }),
            start: frage.start.clone(),
            ergebnisse,
            bezug,
            wahlen,
            nachbarquellen,
            heben,
            stuetzen,
            nachweise,
            nicht_bewertet,
            faelle,
            segmente,
            verzeichnis,
            ungenutzte_zusatzbloecke,
            ueberzaehlig,
            nicht_auswertbar: Vec::new(),
            unbestimmt: Vec::new(),
            laeufe,
            einfluss_offen,
            abtasthinweise,
        })
    }

    /// Zusatzblöcke der Frage, die nicht im Ausschnitt liegen.
    fn ungenutzte(&self, voll: &GepruefteFrage<'_>) -> Vec<BlockName> {
        voll.ungenutzte_zusatzbloecke()
            .iter()
            .filter_map(|id| self.zusatz.get(*id))
            .map(|b| BlockName::neu(b.name()))
            .collect()
    }

    /// Bekannte Größen mit Wertemenge und Auswahlen im Ausschnitt.
    fn nachbarquellen(
        &mut self,
        voll: &GepruefteFrage<'_>,
    ) -> Result<Vec<protokoll::Wirkungsquelle>, FrageFehler> {
        let modell = self.modell();
        let mut quellen = Vec::new();
        for &g in voll.bekannt_im_ausschnitt() {
            if modell
                .groesse(g)
                .is_some_and(|x| !x.wertemenge().ist_stetig())
            {
                quellen.push(protokoll::Wirkungsquelle::Groesse(self.g(g)?));
            }
        }
        for a in voll.auswahlen_im_ausschnitt() {
            quellen.push(protokoll::Wirkungsquelle::Auswahl(self.a(a)?));
        }
        Ok(quellen)
    }

    /// Ein Ergebnis mit Zahl.
    fn ergebnis(&mut self, e: &wirknetz_kern::Ergebnis) -> Result<Ergebnis, FrageFehler> {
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
            kennzeichnung: self.kennzeichnung(e.kennzeichnung())?,
            nachbarn: e.nachbarn().map(|n| protokoll::Nachbarn {
                darunter: n.darunter(),
                darueber: n.darueber(),
            }),
        })
    }

    /// Wie genau ein Wert gilt.
    pub(crate) fn kennzeichnung(
        &mut self,
        k: &wirknetz_kern::Kennzeichnung,
    ) -> Result<Kennzeichnung, FrageFehler> {
        Ok(Kennzeichnung {
            form: wissensform(k.form()),
            bloecke: k
                .bloecke()
                .iter()
                .map(|b| self.b(*b))
                .collect::<Result<_, _>>()?,
        })
    }

    /// Ein Ergebnis ohne Zahl mit seinen Tendenzen.
    fn ohne_zahl(&mut self, o: &wirknetz_kern::OhneZahl) -> Result<OhneZahl, FrageFehler> {
        let bloecke = |s: &mut Self, liste: &[Blockkennung]| {
            liste
                .iter()
                .map(|b| s.b(*b))
                .collect::<Result<Vec<_>, FrageFehler>>()
        };
        Ok(OhneZahl {
            gesucht: self.g(o.gesucht())?,
            wegen: bloecke(self, o.wegen())?,
            tendenzen: self.liste(o.tendenzen(), |s, (x, t)| {
                Ok(Tendenzzeile {
                    bekannt: s.g(*x)?,
                    tendenz: match t {
                        wirknetz_kern::Tendenz::Steigt => Tendenz::Steigt,
                        wirknetz_kern::Tendenz::Faellt => Tendenz::Faellt,
                        wirknetz_kern::Tendenz::Gegenlaeufig { steigend, fallend } => {
                            Tendenz::Gegenlaeufig {
                                steigend: bloecke(s, steigend)?,
                                fallend: bloecke(s, fallend)?,
                            }
                        }
                        wirknetz_kern::Tendenz::Offen { wegen } => Tendenz::Offen {
                            wegen: bloecke(s, wegen)?,
                        },
                        wirknetz_kern::Tendenz::KeinEinfluss => Tendenz::KeinEinfluss,
                    },
                })
            })?,
        })
    }
}

/// Wissensform auf der Leitung.
pub(crate) fn wissensform(f: wirknetz_kern::Wissensform) -> Wissensform {
    match f {
        wirknetz_kern::Wissensform::Abhaengigkeit => Wissensform::Abhaengigkeit,
        wirknetz_kern::Wissensform::Richtung => Wissensform::Richtung,
        wirknetz_kern::Wissensform::Staerke => Wissensform::Staerke,
        wirknetz_kern::Wissensform::Verlauf => Wissensform::Verlauf,
    }
}

fn startauskunft(
    loesung: &wirknetz_kern::Loesung<'_, '_>,
    punkt: Option<&Belegung>,
) -> Startauskunft {
    let mut auskunft = Startauskunft {
        anlaeufe: loesung.anlaeufe(),
        ..Startauskunft::default()
    };
    let teile = loesung.ort().frage().teile();
    for (teil, start) in teile.iter().zip(loesung.starts()) {
        match start {
            Start::Belegung => auskunft.aus_werten += 1,
            Start::Bereichsmitte => auskunft.bereichsmitte += 1,
            Start::Eins => auskunft.bei_eins += 1,
            Start::Anlauf(_) | Start::OhneStartwerte => {
                if matches!(start, Start::Anlauf(_)) {
                    auskunft.nach_anlauf += 1;
                }
                // Verfehlt ist der Startpunkt nur, wo er eine Unbekannte des Teils belegt und
                // die Lösung deutlich anderswo liegt.
                let verfehlt = punkt.is_some_and(|b| {
                    teil.groessen().any(|g| {
                        b.wert(g).zip(loesung.wert(g)).is_some_and(|(p, x)| {
                            (p - x).abs() > 1e-6 * p.abs().max(x.abs()).max(f64::MIN_POSITIVE)
                        })
                    })
                });
                if verfehlt {
                    auskunft.start_verfehlt += 1;
                }
            }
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

pub(crate) fn struktur_fehler(f: &StrukturFehler, modell: Option<&Modell>) -> FrageFehler {
    let text = f.to_string();
    let struktur = |groessen: &[&String], bloecke: &[&Blockname]| FrageFehler::Struktur {
        betroffen: betroffen(groessen, bloecke),
        text: text.clone(),
        fehlt: Vec::new(),
    };
    match f {
        StrukturFehler::UnbekannterName { name } => {
            FrageFehler::UnbekannteKennung(Kennung::Groesse(GroesseName::neu(name.as_str())))
        }
        StrukturFehler::UnbekannterBlock { name } => {
            FrageFehler::UnbekannteKennung(Kennung::Block(BlockName::neu(name.as_str())))
        }
        StrukturFehler::KeineUngleichung { block } => struktur(&[], &[block]),
        // Verläufe: Die Meldung nennt Bedingungen und Verläufe in Worten.
        StrukturFehler::NichtsGesucht | StrukturFehler::Verlauf(_) => struktur(&[], &[]),
        StrukturFehler::GesuchtIstBekannt { name } => struktur(&[name], &[]),
        StrukturFehler::Unbestimmt {
            gesucht,
            frei,
            fehlt,
        } => {
            let alle: Vec<&String> = gesucht.iter().chain(frei).collect();
            // Vorschläge mit den Angaben der Größen, damit die Oberfläche Beschreibungen
            // zeigen kann; Größen außerhalb des Modells fallen weg.
            let fehlt = modell.map_or_else(Vec::new, |m| {
                fehlt
                    .iter()
                    .map(|x| protokoll::Fehlt {
                        gesucht: GroesseName::neu(x.name()),
                        beschreibung: m
                            .groesse_id(x.name())
                            .and_then(|id| crate::text::groesse_info(m, id))
                            .map(|i| i.beschreibung)
                            .unwrap_or_default(),
                        vorschlaege: x
                            .vorschlaege()
                            .iter()
                            .filter_map(|v| {
                                v.groessen()
                                    .iter()
                                    .map(|&g| crate::text::groesse_info(m, g))
                                    .collect::<Option<Vec<_>>>()
                            })
                            .collect(),
                        nur_mit_spanne: m
                            .groesse_id(x.name())
                            .is_some_and(|id| m.nur_mit_spanne().contains(&id)),
                        zeile_waehlen: x
                            .zeile_waehlen()
                            .iter()
                            .map(|(_, n)| protokoll::AuswahlName::neu(n.as_str()))
                            .collect(),
                    })
                    .collect()
            });
            FrageFehler::Struktur {
                betroffen: betroffen(&alle, &[]),
                text: text.clone(),
                fehlt,
            }
        }
        StrukturFehler::Ueberzaehlig { bloecke } => {
            let alle: Vec<&Blockname> = bloecke.iter().collect();
            struktur(&[], &alle)
        }
        StrukturFehler::FremdeKennung { .. }
        | StrukturFehler::FremderBlock { .. }
        | StrukturFehler::FremderZusatzblock { .. }
        | StrukturFehler::Intern(_) => FrageFehler::Intern { text },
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
            Zusatzinhalt::Gleichung { .. }
            | Zusatzinhalt::Ungleichung { .. }
            | Zusatzinhalt::Kennlinie(_)
            | Zusatzinhalt::Abhaengigkeit { .. }
            | Zusatzinhalt::Richtung { .. }
            | Zusatzinhalt::Staerke { .. } => None,
        },
    }
}

/// Gewählte Nachweise, die die Teilfrage weglässt, mit den Blöcken unterhalb von Stärke
/// auf ihrem Weg.
#[derive(Default)]
pub(crate) struct Weggelassen {
    nachweise: Vec<(Blockkennung, Vec<Blockkennung>)>,
}

impl Weggelassen {
    /// Die nicht bewertbaren Nachweise der Teilung.
    fn aus(teilung: &wirknetz_kern::Teilung) -> Self {
        Self {
            nachweise: teilung
                .nachweise()
                .iter()
                .filter_map(|(b, t)| match t {
                    wirknetz_kern::Nachweisteilung::Bewertbar => None,
                    wirknetz_kern::Nachweisteilung::NichtBewertbar { wegen } => {
                        Some((*b, wegen.clone()))
                    }
                })
                .collect(),
        }
    }

    pub(crate) fn auf_leitung(
        &self,
        t: &mut Uebersetzer<'_>,
    ) -> Result<Vec<NichtBewertet>, FrageFehler> {
        self.nachweise
            .iter()
            .map(|(b, wegen)| {
                Ok(NichtBewertet {
                    nachweis: t.b(*b)?,
                    wegen: wegen.iter().map(|w| t.b(*w)).collect::<Result<_, _>>()?,
                })
            })
            .collect()
    }
}

/// Löst die vorbereitete Frage am Ort und bildet die Antwort des Kerns.
pub(crate) fn loese<'v>(
    v: &'v Vorbereitet<'_>,
) -> Result<(wirknetz_kern::Loesung<'v, 'v>, wirknetz_kern::Antwort), FrageFehler> {
    // Verläufe warm aus der vorigen Lösung derselben Frage starten: beim Ziehen ändert
    // sich nur die Belegung, Netz und Werte der Gitter passen dann fast. Nur Modelle mit
    // Verläufen; reine Größenmodelle rechnen wie bisher.
    let warm = !v.geladen.modell().laeufe().is_empty();
    let schluessel = warm.then(|| vorlagenschluessel(&v.geprueft));
    let vorlage = schluessel.as_ref().and_then(|s| {
        let gemerkt = v.geladen.vorlage.lock().ok()?;
        gemerkt
            .as_ref()
            .filter(|(k, _)| k == s)
            .map(|(_, vorlage)| vorlage.clone())
    });
    let loesung = Ort::neu(&v.geprueft, &v.belegung)
        .map(|ort| match &vorlage {
            Some(vorlage) => ort.mit_vorlage(vorlage),
            None => ort,
        })
        .and_then(Ort::loese_erklaert)
        .map_err(|f| mit_passendem_punkt(rechen_fehler(&f), v))?;
    if let Some(s) = schluessel
        && let Ok(mut gemerkt) = v.geladen.vorlage.lock()
    {
        *gemerkt = Some((s, loesung.vorlage()));
    }
    let antwort = wirknetz_kern::Antwort::aus(&loesung).map_err(|f| FrageFehler::Intern {
        text: f.to_string(),
    })?;
    Ok((loesung, antwort))
}

/// Der Aufbau einer Frage (Bekanntes, Gesuchtes, Nachweise, Zusatzblöcke) als Schlüssel
/// der gemerkten [`Vorlage`](wirknetz_kern::Vorlage): sie dient nur derselben Frage.
fn vorlagenschluessel(frage: &wirknetz_kern::GepruefteFrage<'_>) -> String {
    format!(
        "{:?}|{:?}|{:?}|{:?}",
        frage.bekannt(),
        frage.gesucht(),
        frage.nachweise(),
        frage.zusatzbloecke()
    )
}

/// Ergänzt [`FrageFehler::OhneBezug`] um einen Punkt des Modells, der alle Größen des
/// Stärke-Blocks belegt; mit ihm lässt sich der Fehler beheben.
pub(crate) fn mit_passendem_punkt(f: FrageFehler, v: &Vorbereitet<'_>) -> FrageFehler {
    let FrageFehler::OhneBezug {
        block,
        punkt,
        fehlend,
        passend: None,
    } = f
    else {
        return f;
    };
    let modell = v.geladen.modell();
    let ports = match &block {
        protokoll::Blockkennung::Modell(name) => modell
            .block_id(name.als_str())
            .and_then(|id| modell.block(id))
            .map(|b| b.inhalt().ports()),
        protokoll::Blockkennung::Zusatz(name) => v
            .geprueft
            .zusatzbloecke()
            .iter()
            .find(|(_, z)| z.name() == name.als_str())
            .map(|(_, z)| z.ports().to_vec()),
    };
    let passend = ports.and_then(|ports| {
        modell
            .punkte()
            .iter()
            .find(|p| ports.iter().all(|g| p.wert(*g).is_some()))
            .map(|p| PunktName::neu(p.name()))
    });
    FrageFehler::OhneBezug {
        block,
        punkt,
        fehlend,
        passend,
    }
}

/// Fehler des Rechnens auf der Leitung.
/// Ein Strukturfehler mit anderem Text (etwa mit der Zeile vorn, für die er gilt).
fn mit_text(fehler: FrageFehler, text: String) -> FrageFehler {
    match fehler {
        FrageFehler::Struktur {
            betroffen, fehlt, ..
        } => FrageFehler::Struktur {
            betroffen,
            text,
            fehlt,
        },
        andere => andere,
    }
}

#[expect(clippy::too_many_lines, reason = "ein Zweig je Art des Rechenfehlers")]
pub(crate) fn rechen_fehler(f: &RechenFehler) -> FrageFehler {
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
            erreichbar,
            ..
        } => {
            // Trifft am ersten Start kein Fall zu, springt ein Fall oder liegt eine Größe
            // außerhalb einer Kennlinie, ist das die Auskunft, nicht die Anläufe.
            if matches!(
                erster.as_ref(),
                RechenFehler::KeinFall { .. }
                    | RechenFehler::Fallsprung { .. }
                    | RechenFehler::AusserhalbKennlinie { .. }
                    | RechenFehler::AbtastungAusserhalb(_)
            ) {
                return rechen_fehler(erster);
            }
            let g: Vec<&String> = ohne_bereich
                .iter()
                .chain(erreichbar.iter().map(|e| &e.groesse))
                .collect();
            let b: Vec<&Blockname> = bloecke.iter().collect();
            match (rechnen(&g, &b), erreichbar) {
                (FrageFehler::Rechnen { betroffen, text }, Some(e)) => {
                    FrageFehler::NichtErreichbar {
                        betroffen,
                        text,
                        erreichbar: Box::new(protokoll::Erreichbarkeit {
                            verlangt: protokoll::Einheitswert {
                                groesse: GroesseName::neu(&e.groesse),
                                wert: e.verlangt,
                                einheit: e.einheit.clone(),
                            },
                            erreichbar: e.erreichbar,
                            bei: e
                                .bei
                                .iter()
                                .map(|(n, w, einheit)| protokoll::Einheitswert {
                                    groesse: GroesseName::neu(n),
                                    wert: *w,
                                    einheit: einheit.clone(),
                                })
                                .collect(),
                        }),
                    }
                }
                (anders, _) => anders,
            }
        }
        RechenFehler::KeineGleichung { block } => rechnen(&[], &[block]),
        RechenFehler::Verlauf(_)
        | RechenFehler::Umgeklappt { .. }
        | RechenFehler::AbtastungVertauscht { .. }
        | RechenFehler::AbtastungWeg { .. }
        | RechenFehler::AbtastungAusserhalb(_)
        | RechenFehler::AbtastungVermutet(_)
        | RechenFehler::AbleitungSprung(_)
        | RechenFehler::AbtastungStrahl { .. } => rechnen(&[], &[]),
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
        RechenFehler::KeinFall {
            block,
            werte,
            mit_sonst,
        } => FrageFehler::KeinFall {
            block: kennung(block),
            werte: Liste::aus(werte.iter().map(|(n, w)| Belegt {
                groesse: GroesseName::neu(n.as_str()),
                wert: *w,
            })),
            ohne_sonst: !mit_sonst,
        },
        RechenFehler::NichtAuswertbar { bloecke, .. }
        | RechenFehler::Singulaer { bloecke }
        | RechenFehler::KeineKonvergenz { bloecke, .. } => {
            let alle: Vec<&Blockname> = bloecke.iter().collect();
            rechnen(&[], &alle)
        }
        RechenFehler::OhneBezug {
            block,
            punkt,
            fehlend,
        } => FrageFehler::OhneBezug {
            block: kennung(block),
            punkt: punkt.as_deref().map(PunktName::neu),
            fehlend: Liste::aus(fehlend.iter().map(|g| GroesseName::neu(g.as_str()))),
            passend: None,
        },
        RechenFehler::NichtInMenge {
            name,
            wert,
            darunter,
            darueber,
        } => FrageFehler::NichtInMenge {
            groesse: GroesseName::neu(name),
            wert: *wert,
            darunter: *darunter,
            darueber: *darueber,
        },
        RechenFehler::WahlFehlt { auswahl } => FrageFehler::WahlFehlt {
            auswahl: protokoll::AuswahlName::neu(auswahl),
        },
        // Mit einer anderen Zeile fehlt der Frage etwas: der Strukturfehler, mit der Zeile
        // vorn im Text.
        RechenFehler::ZeileUnbestimmt { grund, .. } => mit_text(struktur_fehler(grund, None), text),
        RechenFehler::Intern(_) => FrageFehler::Intern { text },
    }
}
