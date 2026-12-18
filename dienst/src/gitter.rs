//! Das Gitter der Punkte einer Datei (Scheibe 4, Teil B): Zeilen sind Größen und
//! Auswahlen, Spalten die Punkte. Jede Zelle zeigt den Wert so, wie er im Text steht, und
//! seine Stelle; geändert wird über den Befehl `PunktWerte`.

use std::collections::HashMap;

use protokoll::{
    EbenenFehler, GITTER_ALLE_BIS, GitterAnfrage, Gitterart, Gitterkatalog, Gitterpunkt,
    Gitterzeile, Gitterzelle, Katalogzeilenort, PunktName, Punktgitter,
};
use wirknetz_kern::textstelle::{Punkteintrag, Stelle};

use crate::Bestand;
use crate::text::{auswahl_info, groesse_info};

/// Das Stück des Texts an `s` (Zeile und Spalte ab 1, Länge in Zeichen).
fn stueck(text: &str, s: &Stelle) -> Option<String> {
    let zeile = text.lines().nth(s.zeile.checked_sub(1)?)?;
    Some(
        zeile
            .chars()
            .skip(s.spalte.checked_sub(1)?)
            .take(s.laenge)
            .collect(),
    )
}

/// Gruppe einer Größe oder Auswahl nach ihrem Namen: der Pfad des Teils davor.
fn gruppe(name: &str) -> &str {
    name.rsplit_once(protokoll::PFAD_TRENNER)
        .map_or("", |(g, _)| g)
}

/// Zellen je Größe oder Auswahl, eine je Punkt.
type Zellen<K> = HashMap<K, Vec<Option<Gitterzelle>>>;

/// Die Punkte als Spalten und je Größe und Auswahl die Zellen der Punkte.
pub(crate) fn zellen_der_punkte(
    m: &wirknetz_kern::Modell,
    struktur: &wirknetz_kern::Struktur<'_>,
    text: &str,
) -> (
    Vec<Gitterpunkt>,
    Zellen<wirknetz_kern::GroesseId>,
    Zellen<wirknetz_kern::AuswahlId>,
) {
    let n = m.punkte().len();
    let mut werte: HashMap<wirknetz_kern::GroesseId, Vec<Option<Gitterzelle>>> = HashMap::new();
    let mut wahlen: Zellen<wirknetz_kern::AuswahlId> = HashMap::new();
    let mut punkte = Vec::with_capacity(n);
    for (i, p) in m.punkte().iter().enumerate() {
        let paare = m.punktpaare(i);
        let rollen = struktur.rollen(p, &[]).ok();
        punkte.push(Gitterpunkt {
            name: PunktName::neu(p.name()),
            zeile: paare.first().map_or(0, |q| q.paar.zeile),
        });
        for paar in paare {
            let mut zelle = Gitterzelle {
                text: stueck(text, &paar.wert).unwrap_or_default(),
                zeile: paar.wert.zeile,
                spalte: paar.wert.spalte,
                ausserhalb: false,
                folge: false,
                modellwert: None,
            };
            match paar.eintrag {
                Punkteintrag::Wert(g) => {
                    let wert = p.wert(g);
                    if zelle.text.is_empty() {
                        zelle.text = wert.map(|w| w.to_string()).unwrap_or_default();
                    }
                    // Die Einheit der Größe steht schon an der Zeile: in der Zelle nur die
                    // Zahl. Beim Speichern schreibt der Kern sie wieder dazu.
                    if let Some(g) = m.groesse(g)
                        && let (zahl, Some(einheit)) = wirknetz_kern::wertangabe::teile(&zelle.text)
                        && einheit == g.einheit().trim()
                    {
                        zelle.text = String::from(zahl);
                    }
                    zelle.ausserhalb = wert
                        .zip(m.groesse(g).and_then(wirknetz_kern::Groesse::bereich))
                        .is_some_and(|(w, b)| !b.enthaelt(w));
                    zelle.folge = rollen.as_ref().and_then(|r| r.rolle(g))
                        == Some(wirknetz_kern::Punktrolle::Folge);
                    if let Some(z) = werte.entry(g).or_insert_with(|| vec![None; n]).get_mut(i) {
                        *z = Some(zelle);
                    }
                }
                Punkteintrag::Wahl(a) => {
                    // M25: Die Stelle umfasst die Anführungszeichen; der Name hat keine.
                    let name = zelle.text.trim().trim_matches('"').to_owned();
                    zelle.text = name;
                    if let Some(z) = wahlen.entry(a).or_insert_with(|| vec![None; n]).get_mut(i) {
                        *z = Some(zelle);
                    }
                }
            }
        }
    }

    (punkte, werte, wahlen)
}

impl Bestand {
    /// Das Gitter der Punkte einer Datei, auf dem letzten fehlerfreien Stand.
    ///
    /// # Errors
    /// Unbekannte Datei oder Datei ohne guten Stand.
    #[expect(
        clippy::too_many_lines,
        reason = "Zeilen, Gruppen und Kataloge in einem Durchgang"
    )]
    pub fn punktgitter(&self, anfrage: &GitterAnfrage) -> Result<Punktgitter, EbenenFehler> {
        let datei =
            self.dateien
                .get(&anfrage.datei)
                .ok_or_else(|| EbenenFehler::UnbekannteDatei {
                    datei: anfrage.datei.clone(),
                })?;
        let geladen = datei
            .geladen
            .as_ref()
            .ok_or_else(|| EbenenFehler::KeinGuterStand {
                datei: anfrage.datei.clone(),
            })?;
        let m = geladen.modell();
        let text = datei.text().map(AsRef::as_ref).unwrap_or_default();
        let rechenstand = self.rechenstand(&anfrage.datei.modell());
        let n = m.punkte().len();
        let (punkte, mut werte, mut wahlen) = zellen_der_punkte(m, geladen.struktur(), text);
        self.modellwerte(&anfrage.datei.modell(), m, &mut werte);

        let texte = wirknetz_kern::quelltext::Quelltext::lies(text)
            .variantentexte(None)
            .unwrap_or_default();
        let alle = m.groessen().len() + m.auswahlen().len();
        let klein = alle <= GITTER_ALLE_BIS;
        let mut liste: Vec<Gitterzeile> = Vec::new();
        for (id, g) in m.groessen().iter() {
            // Die innere Hilfsgröße einer Abtastung (`Skizze.max_x()`) ist nur der Weg zur
            // Zahl der Formel darüber: keine eigene Zeile.
            if g.ist_innen() && g.name().contains('(') {
                werte.remove(&id);
                continue;
            }
            let zellen = werte.remove(&id);
            // Verläufe und Laufgrößen haben keinen Wert in einem Punkt: keine Zeile.
            if zellen.is_none() && (!klein || m.feldrolle(id).is_some()) {
                continue;
            }
            let Some(info) = groesse_info(m, id) else {
                continue;
            };
            // R2: Die Größe einer Spalte gehört ihrer Tabelle; ein Punkt wählt die Zeile. Nur
            // wenn ein Punkt sie dennoch nennt (der Kern meldet es), bleibt die Zeile, damit
            // man den Wert sieht und streichen kann.
            if zellen.is_none() && info.spalte.is_some() && !m.spalte_hat_freie_zellen(id) {
                continue;
            }
            liste.push(Gitterzeile {
                gruppe: gruppe(info.name.als_str()).to_owned(),
                art: Gitterart::Groesse(info),
                zellen: zellen.unwrap_or_else(|| vec![None; n]),
                folgt: Vec::new(),
                verbunden: Vec::new(),
                nicht_gebraucht: Vec::new(),
                gesetzt_von: Vec::new(),
            });
        }
        for (id, _) in m.auswahlen().iter() {
            let zellen = wahlen.remove(&id);
            if zellen.is_none() && !klein {
                continue;
            }
            let Some(info) = auswahl_info(m, id) else {
                continue;
            };
            liste.push(Gitterzeile {
                gruppe: gruppe(info.name.als_str()).to_owned(),
                art: Gitterart::Auswahl(info),
                zellen: zellen.unwrap_or_else(|| vec![None; n]),
                folgt: Vec::new(),
                verbunden: Vec::new(),
                nicht_gebraucht: Vec::new(),
                gesetzt_von: Vec::new(),
            });
        }
        // Gruppen in der Reihenfolge ihres ersten Auftretens, die oberste Ebene zuerst; in
        // jeder Gruppe bleibt die Reihenfolge des Modells (stabil sortiert).
        let mut reihe: Vec<String> = vec![String::new()];
        for z in &liste {
            if !reihe.contains(&z.gruppe) {
                reihe.push(z.gruppe.clone());
            }
        }
        let rang: HashMap<&str, usize> = reihe
            .iter()
            .enumerate()
            .map(|(i, g)| (g.as_str(), i))
            .collect();
        liste.sort_by_key(|z| rang.get(z.gruppe.as_str()).copied().unwrap_or(0));
        // Eine Spaltengröße mit freien Zellen steht direkt unter der Zeile ihrer Tabelle.
        let spalten: Vec<(usize, String)> = liste
            .iter()
            .enumerate()
            .filter_map(|(i, z)| match &z.art {
                Gitterart::Groesse(g) => g.spalte.as_ref().map(|s| (i, s.tabelle.clone())),
                Gitterart::Auswahl(_) => None,
            })
            .collect();
        let mut nach_tabelle: Vec<(String, Gitterzeile)> = Vec::new();
        for (i, tabelle) in spalten.iter().rev() {
            nach_tabelle.push((tabelle.clone(), liste.remove(*i)));
        }
        nach_tabelle.reverse();
        for (tabelle, zeile) in nach_tabelle {
            let ziel = liste
                .iter()
                .rposition(|z| {
                    matches!(&z.art, Gitterart::Groesse(g) if g.spalte.as_ref().is_some_and(|s| s.tabelle == tabelle))
                        || matches!(&z.art, Gitterart::Auswahl(a) if a.name.als_str() == tabelle)
                })
                .map_or(liste.len(), |p| p + 1);
            liste.insert(ziel, zeile);
        }
        self.folgende(&anfrage.datei.modell(), m, geladen.struktur(), &mut liste);
        verbinde(m, &mut liste);
        nicht_gebraucht(m, &mut liste);
        gesetzt_von(m, &mut liste);
        let gezeigt = liste.len();
        let kataloge = m
            .auswahlen()
            .iter()
            .filter_map(|(id, _)| {
                let auswahl = auswahl_info(m, id)?;
                let spalten = auswahl
                    .katalog
                    .as_ref()
                    .map(|k| {
                        k.spalten
                            .iter()
                            .map(|g| m.groesse_id(g.als_str()).and_then(|id| groesse_info(m, id)))
                            .collect()
                    })
                    .unwrap_or_default();
                // Stellen nur aus der Datei selbst (nicht aus `import`).
                let in_datei = m
                    .stelle(wirknetz_kern::textstelle::Element::Auswahl(id))
                    .is_some_and(|f| {
                        f.teile.is_empty()
                            && f.name.datei == wirknetz_kern::textstelle::Datei::HAUPT
                    });
                let stellen = m
                    .katalogstellen(id)
                    .filter(|_| in_datei)
                    .map(|k| {
                        k.zeilen
                            .iter()
                            .map(|z| Katalogzeilenort {
                                name: (z.name.zeile, z.name.spalte),
                                werte: z.werte.iter().map(|w| (w.zeile, w.spalte)).collect(),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let bearbeitbar =
                    !auswahl.name.als_str().contains(protokoll::PFAD_TRENNER) && in_datei;
                let zellentexte = texte
                    .iter()
                    .find(|t| t.name.eq_ignore_ascii_case(auswahl.name.als_str()))
                    .map(|t| {
                        t.zeilen
                            .iter()
                            .map(|z| z.zellen.iter().map(|c| c.text.clone()).collect())
                            .collect()
                    })
                    .unwrap_or_default();
                Some(Gitterkatalog {
                    zellentexte,
                    auswahl,
                    spalten,
                    stellen,
                    bearbeitbar,
                })
            })
            .collect();
        Ok(Punktgitter {
            rechenstand,
            punkte,
            zeilen: liste,
            weitere: alle.saturating_sub(gezeigt),
            kataloge,
        })
    }
}

/// Markiert je Größen-Zeile die Punkte, deren gewählte Zeile in einer Variantentabelle die
/// Größe nicht braucht (`Gitterzeile::nicht_gebraucht`).
fn nicht_gebraucht(m: &wirknetz_kern::Modell, liste: &mut [Gitterzeile]) {
    use std::collections::BTreeSet;
    let n = m.punkte().len();
    // Je Tabelle: der Name, je Zeile die Namen, die nur diese Zeile braucht.
    let mut tabellen: Vec<(String, Vec<BTreeSet<String>>)> = Vec::new();
    for (id, a) in m.auswahlen().iter() {
        let je = m.zeilen_eingaben(id);
        if je.len() < 2 {
            continue;
        }
        let je: Vec<BTreeSet<String>> = je
            .into_iter()
            .map(|z| {
                z.into_iter()
                    .filter_map(|g| m.groesse(g).map(|g| g.name().to_owned()))
                    .collect()
            })
            .collect();
        tabellen.push((a.name().to_owned(), je));
    }
    if tabellen.is_empty() {
        return;
    }
    // Je Tabelle und Punkt die gewählte Zeile.
    let wahl: Vec<Vec<Option<usize>>> = tabellen
        .iter()
        .map(|(name, _)| {
            let id = m.auswahl_id(name);
            m.punkte()
                .iter()
                .map(|p| id.and_then(|id| p.wahlen().iter().find(|(a, _)| *a == id).map(|w| w.1)))
                .collect()
        })
        .collect();
    for z in liste.iter_mut() {
        let Gitterart::Groesse(g) = &z.art else {
            continue;
        };
        let name = g.name.als_str();
        let betroffen: Vec<usize> = tabellen
            .iter()
            .enumerate()
            .filter(|(_, (_, je))| je.iter().any(|z| z.contains(name)))
            .map(|(i, _)| i)
            .collect();
        if betroffen.is_empty() {
            continue;
        }
        let grau: Vec<String> = (0..n)
            .map(|p| {
                // Grau, wenn jede Tabelle, die die Größe verlangt, gewählt ist und sie nicht braucht.
                let mut grund = String::new();
                for &t in &betroffen {
                    let zeile = wahl.get(t).and_then(|w| w.get(p)).copied().flatten();
                    let Some((tname, je)) = tabellen.get(t) else {
                        return String::new();
                    };
                    let Some(z) = zeile.and_then(|r| je.get(r).map(|z| (r, z))) else {
                        return String::new();
                    };
                    if z.1.contains(name) {
                        return String::new();
                    }
                    if grund.is_empty() {
                        let rname = m
                            .auswahl_id(tname)
                            .and_then(|id| m.auswahl(id))
                            .and_then(|a| a.zeilen().get(z.0).cloned())
                            .unwrap_or_default();
                        grund = format!("{tname} = {rname}");
                    }
                }
                grund
            })
            .collect();
        if grau.iter().any(|b| !b.is_empty()) {
            z.nicht_gebraucht = grau;
        }
    }
}

/// Markiert bei Spalten mit freien Zellen die Punkte, deren gewählte Zeile die Größe setzt
/// (`Gitterzeile::gesetzt_von`): Dort gehört der Wert der Tabelle, nicht dem Punkt.
fn gesetzt_von(m: &wirknetz_kern::Modell, liste: &mut [Gitterzeile]) {
    for z in liste.iter_mut() {
        let Gitterart::Groesse(g) = &z.art else {
            continue;
        };
        let Some(id) = m.groesse_id(g.name.als_str()) else {
            continue;
        };
        let Some((tabelle, _)) = m.spalte_von(id) else {
            continue;
        };
        if !m.spalte_hat_freie_zellen(id) {
            continue;
        }
        let Some(a) = m.auswahl(tabelle) else {
            continue;
        };
        let gesetzt: Vec<String> = m
            .punkte()
            .iter()
            .map(|p| {
                let Some(row) = p.wahlen().iter().find(|(x, _)| *x == tabelle).map(|w| w.1) else {
                    return String::new();
                };
                if m.zelle_frei(id, row).is_some() {
                    return String::new();
                }
                let rname = a.zeilen().get(row).cloned().unwrap_or_default();
                format!("{} = {rname}", a.name())
            })
            .collect();
        if gesetzt.iter().any(|b| !b.is_empty()) {
            z.gesetzt_von = gesetzt;
        }
    }
}

/// Trägt je Größen-Zeile ein, welche anderen Zeilen mit ihr in einem Block stehen.
fn verbinde(m: &wirknetz_kern::Modell, liste: &mut [Gitterzeile]) {
    let index: HashMap<String, usize> = liste
        .iter()
        .enumerate()
        .filter(|(_, z)| matches!(z.art, Gitterart::Groesse(_)))
        .map(|(i, z)| (z.art.name().to_owned(), i))
        .collect();
    let mut nachbarn: Vec<std::collections::BTreeSet<usize>> =
        vec![std::collections::BTreeSet::default(); liste.len()];
    for (_, block) in m.bloecke().iter() {
        let zeilen: Vec<usize> = block
            .ports()
            .into_iter()
            .filter_map(|g| m.name(g).and_then(|n| index.get(n).copied()))
            .collect();
        for &a in &zeilen {
            if let Some(n) = nachbarn.get_mut(a) {
                n.extend(zeilen.iter().copied().filter(|&b| b != a));
            }
        }
    }
    for (z, n) in liste.iter_mut().zip(nachbarn) {
        z.verbunden = n.into_iter().collect();
    }
}

/// Relative Abweichung, ab der ein Wert im Punkt dem Modell widerspricht: Gerechnete Werte
/// stehen mit sechs gültigen Stellen im Text, das darf nicht als Widerspruch gelten.
const WIDERSPRUCH_AB: f64 = 1e-4;

/// Zeit, die das Gitter höchstens für die Modellwerte der Punkte rechnet; was dann fehlt,
/// bleibt ohne Prüfung.
const MODELLWERTE_FRIST: std::time::Duration = std::time::Duration::from_millis(400);

/// Zeit, die das Gitter höchstens für die Werte rechnet, die aus den Eingängen der Punkte
/// folgen; was dann fehlt, bleibt ohne.
const FOLGT_FRIST: std::time::Duration = std::time::Duration::from_millis(600);

impl Bestand {
    /// Je Punkt die Frage „Eingänge des Punkts bekannt, die Größen der leeren Zeilen
    /// gesucht“: was eine Zahl bekommt, ist durch den Punkt schon bestimmt und steht in
    /// [`Gitterzeile::folgt`].
    fn folgende(
        &self,
        modell: &protokoll::ModellName,
        m: &wirknetz_kern::Modell,
        struktur: &wirknetz_kern::Struktur<'_>,
        liste: &mut [Gitterzeile],
    ) {
        let beginn = std::time::Instant::now();
        let n = m.punkte().len();
        let mut leere: Option<Vec<(protokoll::GroesseName, f64)>> = None;
        for (i, p) in m.punkte().iter().enumerate() {
            if beginn.elapsed() > FOLGT_FRIST {
                return;
            }
            let gesucht: Vec<protokoll::GroesseName> = liste
                .iter()
                .filter(|z| z.zellen.get(i).is_some_and(Option::is_none))
                .filter_map(|z| match &z.art {
                    Gitterart::Groesse(g) => Some(g.name.clone()),
                    Gitterart::Auswahl(_) => None,
                })
                .collect();
            if gesucht.is_empty() {
                continue;
            }
            // Ein Punkt ohne Werte hat dieselbe Antwort wie jeder andere: einmal rechnen. Was
            // das Modell allein bestimmt (etwa eine voll bestimmte Skizze), ist auch dort schon
            // bekannt.
            let leer = p.werte().is_empty() && p.wahlen().is_empty();
            if leer && let Some(erste) = leere.as_ref() {
                for (name, wert) in erste {
                    let zeile = liste
                        .iter_mut()
                        .find(|z| matches!(&z.art, Gitterart::Groesse(g) if g.name == *name));
                    if let Some(z) = zeile {
                        if z.folgt.is_empty() {
                            z.folgt = vec![None; n];
                        }
                        if let Some(f) = z.folgt.get_mut(i) {
                            *f = Some(*wert);
                        }
                    }
                }
                continue;
            }
            let Ok(rollen) = struktur.rollen(p, &[]) else {
                continue;
            };
            let mut frage = protokoll::Frage::leer(modell.clone());
            frage.start = Some(PunktName::neu(p.name()));
            for (g, rolle) in rollen.alle() {
                if *rolle != wirknetz_kern::Punktrolle::Eingang {
                    continue;
                }
                let (Some(info), Some(w)) = (groesse_info(m, *g), p.wert(*g)) else {
                    continue;
                };
                frage.groessen.push(protokoll::Eintrag {
                    groesse: info.name,
                    rolle: protokoll::Rolle::Bekannt(format!("{w}")),
                });
            }
            for &(auswahl, zeile) in p.wahlen() {
                if let Some(w) = crate::text::wahl(m, wirknetz_kern::Zeilenwahl { auswahl, zeile })
                {
                    frage.wahlen.push(w);
                }
            }
            frage
                .groessen
                .extend(gesucht.into_iter().map(|g| protokoll::Eintrag {
                    groesse: g,
                    rolle: protokoll::Rolle::Gesucht,
                }));
            let Ok(antwort) = self.frage(&frage) else {
                continue;
            };
            if leer {
                leere = Some(
                    antwort
                        .mit_zahl()
                        .map(|e| (e.gesucht.clone(), e.wert))
                        .collect(),
                );
            }
            for e in antwort.mit_zahl() {
                let zeile = liste
                    .iter_mut()
                    .find(|z| matches!(&z.art, Gitterart::Groesse(g) if g.name == e.gesucht));
                if let Some(z) = zeile {
                    if z.folgt.is_empty() {
                        z.folgt = vec![None; n];
                    }
                    if let Some(f) = z.folgt.get_mut(i) {
                        *f = Some(e.wert);
                    }
                }
            }
        }
    }

    /// Je Punkt mit Folgen: die Frage „Eingänge bekannt, Folgen gesucht“ rechnen und bei
    /// jeder Folge, deren Wert im Punkt davon abweicht, den Wert des Modells eintragen.
    fn modellwerte(
        &self,
        modell: &protokoll::ModellName,
        m: &wirknetz_kern::Modell,
        werte: &mut Zellen<wirknetz_kern::GroesseId>,
    ) {
        let beginn = std::time::Instant::now();
        for (i, p) in m.punkte().iter().enumerate() {
            if beginn.elapsed() > MODELLWERTE_FRIST {
                return;
            }
            let folgen: Vec<wirknetz_kern::GroesseId> = p
                .werte()
                .iter()
                .map(|(g, _)| *g)
                .filter(|g| {
                    werte
                        .get(g)
                        .and_then(|z| z.get(i))
                        .is_some_and(|z| z.as_ref().is_some_and(|z| z.folge))
                })
                .collect();
            if folgen.is_empty() {
                continue;
            }
            let mut frage = protokoll::Frage::leer(modell.clone());
            frage.start = Some(PunktName::neu(p.name()));
            for (g, w) in p.werte() {
                let Some(name) = groesse_info(m, *g).map(|x| x.name) else {
                    continue;
                };
                let rolle = if folgen.contains(g) {
                    protokoll::Rolle::Gesucht
                } else {
                    protokoll::Rolle::Bekannt(format!("{w}"))
                };
                frage.groessen.push(protokoll::Eintrag {
                    groesse: name,
                    rolle,
                });
            }
            let Ok(antwort) = self.frage(&frage) else {
                continue;
            };
            for e in antwort.mit_zahl() {
                let Some(g) = m.groesse_id(e.gesucht.als_str()) else {
                    continue;
                };
                let Some(im_punkt) = p.wert(g) else {
                    continue;
                };
                let massstab = e.wert.abs().max(im_punkt.abs()).max(f64::MIN_POSITIVE);
                if (e.wert - im_punkt).abs() / massstab > WIDERSPRUCH_AB
                    && let Some(Some(z)) = werte.get_mut(&g).and_then(|z| z.get_mut(i))
                {
                    z.modellwert = Some(e.wert);
                }
            }
        }
    }
}
