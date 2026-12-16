//! Einstieg in eine leere Frage (Scheibe 5, H6): Vorschläge aus den Punkten und Nachweisen
//! des Modells. Ein Vorschlag ist nie gespeichert; er nennt nur die Paare der Adresse.
//!
//! Je Punkt „Was folgt am Punkt X?“: Eingänge des Punkts bekannt (Rolle des Kerns), seine
//! Folgen gesucht; nennt der Punkt keine Folge, die ersten Größen, die aus den Eingängen
//! folgen. Je Nachweis „Hält Nachweis Y am Punkt X?“ am ersten Punkt, an dem er sich
//! auswerten lässt.

use protokoll::{
    EbenenFehler, Einstieg, Einstiegsluecke, Eintrag, Frage, FragenAnfrage, Fragevorschlag,
    GroesseInfo, PunktName, Rolle,
};
use wirknetz_kern::{GroesseId, Modell, Punkt};

use crate::Bestand;
use crate::text::groesse_info;

/// Höchstens so viele Vorschläge je Art (Punkt, Nachweis).
const JE_ART: usize = 2;
/// Höchstens so viele Punkte werden angesehen.
const PUNKTE_HOECHSTENS: usize = 8;
/// Ohne Folge im Punkt: höchstens so viele Größen werden als gesucht versucht.
const VERSUCHE: usize = 60;
/// Ohne Folge im Punkt: so viele gesuchte Größen schlägt der Einstieg vor.
const GESUCHT_HOECHSTENS: usize = 3;

/// Eine Größe in Worten: Beschreibung vor Formelzeichen.
fn wort(g: &GroesseInfo) -> String {
    if g.beschreibung.is_empty() {
        g.name.to_string()
    } else {
        format!("{} {}", g.beschreibung, g.name)
    }
}

/// Eine Aufzählung, nach drei Einträgen gekürzt.
fn aufzaehlung(woerter: &[String]) -> String {
    match woerter.len() {
        0 => String::new(),
        1..=3 => woerter.join(", "),
        n => t!(
            format!(
                "{} und {} weitere",
                woerter.get(..3).unwrap_or_default().join(", "),
                n - 3
            ),
            format!(
                "{} and {} more",
                woerter.get(..3).unwrap_or_default().join(", "),
                n - 3
            )
        ),
    }
}

/// Höchstens so viele gesuchte Größen; darüber nur die Enden der Rechnung.
const ENDEN_AB: usize = 6;

/// Ein Wert als kurzer Text: sehr große und kleine mit Exponent (`210e9`).
fn kurz(w: f64) -> String {
    if w == 0.0 || (1e-4..1e6).contains(&w.abs()) {
        format!("{w}")
    } else {
        let t = format!("{w:e}");
        t.replace(".0e", "e")
    }
}

/// Die Frage „Eingänge bekannt“ am Punkt, ohne Gesuchtes.
fn basis(modell: &protokoll::ModellName, m: &Modell, p: &Punkt, eingaenge: &[GroesseId]) -> Frage {
    let mut f = Frage::leer(modell.clone());
    f.start = Some(PunktName::neu(p.name()));
    for (g, w) in p.werte() {
        if !eingaenge.contains(g) {
            continue;
        }
        if let Some(info) = groesse_info(m, *g) {
            f.groessen.push(Eintrag {
                groesse: info.name,
                rolle: Rolle::Bekannt(kurz(*w)),
            });
        }
    }
    f
}

/// „gesucht aus bekannt“ in Worten.
fn erklaerung(m: &Modell, f: &Frage) -> String {
    let info = |e: &Eintrag| {
        m.groesse_id(e.groesse.als_str())
            .and_then(|id| groesse_info(m, id))
            .map_or_else(|| e.groesse.to_string(), |g| wort(&g))
    };
    let gesucht: Vec<String> = f
        .groessen
        .iter()
        .filter(|e| matches!(e.rolle, Rolle::Gesucht))
        .map(info)
        .collect();
    let bekannt: Vec<String> = f
        .groessen
        .iter()
        .filter(|e| matches!(e.rolle, Rolle::Bekannt(_)))
        .map(info)
        .collect();
    match (gesucht.is_empty(), bekannt.is_empty()) {
        (true, _) => t!(
            format!("mit {}", aufzaehlung(&bekannt)),
            format!("with {}", aufzaehlung(&bekannt))
        ),
        (false, true) => t!(
            format!("Gesucht: {}", aufzaehlung(&gesucht)),
            format!("Sought: {}", aufzaehlung(&gesucht))
        ),
        (false, false) => t!(
            format!("{} aus {}", aufzaehlung(&gesucht), aufzaehlung(&bekannt)),
            format!("{} from {}", aufzaehlung(&gesucht), aufzaehlung(&bekannt))
        ),
    }
}

/// Die Paare der Adresse einer Frage.
fn paare(f: &Frage) -> Vec<(String, String)> {
    f.als_abfrage()
        .into_iter()
        .map(|(k, w)| (k.to_owned(), w))
        .collect()
}

impl Bestand {
    /// Vorschläge für eine leere Frage an die Datei.
    ///
    /// # Errors
    /// Unbekannte Datei oder Datei ohne guten Stand.
    pub fn einstieg(&self, anfrage: &FragenAnfrage) -> Result<Einstieg, EbenenFehler> {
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
        let struktur = geladen.struktur();
        let modell = anfrage.datei.modell();
        if m.punkte().is_empty() {
            let luecke = if geladen.nachweis_bloecke().next().is_none() {
                Einstiegsluecke::KeinPunktKeinNachweis
            } else {
                Einstiegsluecke::KeinPunkt
            };
            return Ok(Einstieg {
                vorschlaege: Vec::new(),
                luecke: Some(luecke),
            });
        }
        let nachweis_ids: Vec<wirknetz_kern::BlockId> = geladen.nachweis_bloecke().collect();
        let nachweise: Vec<(wirknetz_kern::BlockId, protokoll::BlockInfo)> = nachweis_ids
            .iter()
            .filter_map(|id| crate::text::block_info(m, *id).map(|b| (*id, b)))
            .collect();
        let mut je_punkt = Vec::new();
        let mut je_nachweis: Vec<Fragevorschlag> = Vec::new();
        let mut schon: Vec<String> = Vec::new();
        for p in m.punkte().iter().take(PUNKTE_HOECHSTENS) {
            if je_punkt.len() >= JE_ART && je_nachweis.len() >= JE_ART {
                break;
            }
            let Ok(rollen) = struktur.rollen(p, &[]) else {
                continue;
            };
            let eingaenge: Vec<GroesseId> = rollen.eingaenge().collect();
            let basis = basis(&modell, m, p, &eingaenge);
            if je_punkt.len() < JE_ART
                && let Some(v) = self.was_folgt(&basis, m, p, &rollen, &nachweis_ids)
            {
                je_punkt.push(v);
            }
            if je_nachweis.len() < JE_ART {
                for (id, n) in &nachweise {
                    let name = n.name.name().to_string();
                    if schon.contains(&name) || je_nachweis.len() >= JE_ART {
                        continue;
                    }
                    let mut f = basis.clone();
                    f.nachweise.push(n.name.name().clone());
                    if !self.stellbar(&f) {
                        continue;
                    }
                    // Die Größen des Nachweises, die nicht bekannt sind, gesucht: Dann
                    // zeigen Kopf und Einfluss gleich, woran er hängt.
                    let mut mit_gesucht = f.clone();
                    let ports = m
                        .block(*id)
                        .map(wirknetz_kern::Block::ports)
                        .unwrap_or_default();
                    for g in &ports {
                        if eingaenge.contains(g) {
                            continue;
                        }
                        if let Some(info) = groesse_info(m, *g) {
                            mit_gesucht.groessen.push(Eintrag {
                                groesse: info.name,
                                rolle: Rolle::Gesucht,
                            });
                        }
                    }
                    if self.stellbar(&mit_gesucht) {
                        f = mit_gesucht;
                    }
                    let f = self.ohne_ueberschuss(f);
                    je_nachweis.push(Fragevorschlag {
                        titel: t!(
                            format!("Hält {} am Punkt {}?", nachweis_wort(&name), p.name()),
                            format!("Does {} hold at point {}?", nachweis_wort(&name), p.name())
                        ),
                        erklaerung: erklaerung(m, &f),
                        abfrage: paare(&f),
                    });
                    schon.push(name);
                }
            }
        }
        let vorschlaege: Vec<Fragevorschlag> = je_punkt.into_iter().chain(je_nachweis).collect();
        Ok(Einstieg {
            vorschlaege,
            luecke: None,
        })
    }

    /// Die Frage ohne bekannte Größen, die sie nicht braucht (der Kern sagt, welche).
    fn ohne_ueberschuss(&self, mut f: Frage) -> Frage {
        let Ok((geladen, k, _)) = self.kern_frage(&f) else {
            return f;
        };
        let struktur = geladen.struktur();
        let Ok(geprueft) = struktur.pruefe(&k) else {
            return f;
        };
        let Some(u) = struktur.ueberschuss(&geprueft) else {
            return f;
        };
        let m = geladen.modell();
        let weg: Vec<String> = u
            .nicht_gebraucht()
            .iter()
            .filter_map(|g| groesse_info(m, *g))
            .map(|g| g.name.to_string())
            .collect();
        if weg.is_empty() {
            return f;
        }
        let vorher = f.clone();
        f.groessen.retain(|e| {
            !(matches!(e.rolle, Rolle::Bekannt(_)) && weg.iter().any(|w| w == e.groesse.als_str()))
        });
        if self.stellbar(&f) { f } else { vorher }
    }

    /// Ob der Kern die Frage stellen kann (nur die Struktur, ohne zu rechnen).
    fn stellbar(&self, f: &Frage) -> bool {
        self.kern_frage(f)
            .ok()
            .is_some_and(|(g, k, _)| g.struktur().pruefe(&k).is_ok())
    }

    /// „Was folgt am Punkt?“: die Folgen des Punkts gesucht, sonst die ersten Größen, die
    /// aus den Eingängen folgen. `None`, wenn nichts folgt.
    fn was_folgt(
        &self,
        basis: &Frage,
        m: &Modell,
        p: &Punkt,
        rollen: &wirknetz_kern::Punktrollen,
        nachweise: &[wirknetz_kern::BlockId],
    ) -> Option<Fragevorschlag> {
        let mit = |gesucht: &[GroesseInfo]| {
            let mut f = basis.clone();
            for g in gesucht {
                f.groessen.push(Eintrag {
                    groesse: g.name.clone(),
                    rolle: Rolle::Gesucht,
                });
            }
            f
        };
        let stellbar = |f: &Frage| self.stellbar(f);
        // Innere Größen (Abtastungen, Ableitungen von Formeln) sind keine Frage wert.
        let mut gesucht: Vec<GroesseInfo> = rollen
            .folgen()
            .filter(|g| !m.groesse(*g).is_some_and(wirknetz_kern::Groesse::ist_innen))
            .filter_map(|g| groesse_info(m, g))
            .collect();
        if gesucht.is_empty() {
            // Größen der obersten Ebene, die der Punkt nicht nennt und die keine Spalte eines
            // Katalogs sind; ohne Art zuerst (sie folgen aus dem Modell), darin die zuletzt
            // erklärten zuerst (Ergebnisse stehen meist hinten).
            let spalten: Vec<String> = m
                .auswahlen()
                .iter()
                .filter_map(|(id, _)| crate::text::auswahl_info(m, id))
                .filter_map(|a| a.katalog)
                .flat_map(|k| k.spalten.into_iter().map(|g| g.to_string()))
                .collect();
            let mut kandidaten: Vec<GroesseInfo> = m
                .groessen()
                .iter()
                .filter(|(id, _)| p.wert(*id).is_none())
                .filter_map(|(id, _)| groesse_info(m, id))
                .filter(|g| !g.name.als_str().contains(protokoll::PFAD_TRENNER))
                .filter(|g| !spalten.iter().any(|s| s == g.name.als_str()))
                .collect();
            kandidaten.reverse();
            for g in kandidaten.into_iter().take(VERSUCHE) {
                if stellbar(&mit(std::slice::from_ref(&g))) {
                    gesucht.push(g);
                    if gesucht.len() >= GESUCHT_HOECHSTENS {
                        break;
                    }
                }
            }
        }
        if gesucht.is_empty() {
            return None;
        }
        // Viele Folgen: nur die Enden der Rechnung (in einem Nachweis oder nur in einem
        // Block), höchstens sechs.
        if gesucht.len() > ENDEN_AB
            && let Ok(geladen) = self.geladen(&basis.modell)
        {
            let struktur = geladen.struktur();
            let ende = |g: &GroesseInfo| {
                m.groesse_id(g.name.als_str()).is_some_and(|id| {
                    let bloecke = struktur.bloecke_von(id);
                    bloecke.len() <= 1 || bloecke.iter().any(|b| nachweise.contains(b))
                })
            };
            let enden: Vec<GroesseInfo> = gesucht.iter().filter(|g| ende(g)).cloned().collect();
            if !enden.is_empty() {
                gesucht = enden;
            }
            gesucht.truncate(ENDEN_AB);
        }
        // In der Reihenfolge des Modells zeigen.
        let reihe: Vec<String> = m
            .groessen()
            .iter()
            .filter_map(|(id, _)| groesse_info(m, id))
            .map(|g| g.name.to_string())
            .collect();
        gesucht.sort_by_key(|g| reihe.iter().position(|n| n == g.name.als_str()));
        let f = mit(&gesucht);
        if !stellbar(&f) {
            return None;
        }
        let f = self.ohne_ueberschuss(f);
        Some(Fragevorschlag {
            titel: t!(
                format!("Was folgt am Punkt {}?", p.name()),
                format!("What follows at point {}?", p.name())
            ),
            erklaerung: erklaerung(m, &f),
            abfrage: paare(&f),
        })
    }
}

/// „Nachweis Fliessen“, aber nicht „Nachweis Nachweis Wand“, wenn der Name schon so beginnt.
fn nachweis_wort(name: &str) -> String {
    let klein = name.to_lowercase();
    if klein.starts_with("nachweis") || klein.starts_with("check") {
        name.to_owned()
    } else {
        t!(format!("Nachweis {name}"), format!("check {name}"))
    }
}
