//! Absenken von Kennzahlen und laufenden Integralen auf innere Größen (M28 Teil C).
//!
//! Der Löser für Verläufe kennt in Feldblöcken nur Verläufe und gewöhnliche Größen. Steht
//! dort eine Zahl aus einem Verlauf (`der(w) = phi*max(V)/V0`), wird sie eine innere Größe
//! mit eigenem Block (`max(V) = max(V)`); die Struktur zählt sie wie jede Unbekannte mit
//! Bedingung. Ebenso eine Kennzahl in einer anderen (`max(w - w(L))`). Ein laufendes
//! Integral `integral(q, a, x)` wird ein innerer Verlauf `I` mit `der(I) = q` und
//! `I(a) = 0`.
//!
//! Innere Größen und Blöcke tragen den Text ihrer Formel als Namen, stehen nicht im Bild
//! der Ebene und nicht im geschriebenen Text; gleiche Formeln teilen sich eine Größe.

use crate::ausdruck::{Ausdruck, Feldknoten, Ordnung};
use crate::einheit::{self, Unstimmigkeit};
use crate::feld::{Blockart, Feldrolle};
use crate::id::{BlockId, GroesseId};

use super::{Groesse, Inhalt, ModellBauer, ModellFehler};
use crate::fall::{Bedingung, Faelle, Fall, Fallvergleich, Vergleichsart};
use crate::werkzeug::PunktNr;
use crate::werkzeug::abtasten::{self, Abtastart, Abtastfehler};
use crate::werkzeug::flaeche::{Zahlwerk as _, randkoordinate};
use std::f64::consts::TAU;

use crate::werkzeug::strahl;
use crate::werkzeug::weg;

/// Was an einem Knoten abgesenkt wird.
enum Senke {
    /// Eine Zahl aus einem Verlauf: innere Größe mit Block `k = Knoten`.
    Zahl,
    /// `integral(q, a, x)`: innerer Verlauf mit `der(I) = q`, `I(a) = 0`.
    Laufend {
        lauf: GroesseId,
        integrand: Ausdruck,
        unten: Ausdruck,
    },
}

/// Kinder eines Ausdrucks zum Ändern.
pub(super) fn kinder_mut(a: &mut Ausdruck) -> Vec<&mut Ausdruck> {
    match a {
        Ausdruck::Zahl(_)
        | Ausdruck::Pi
        | Ausdruck::ZahlMitEinheit { .. }
        | Ausdruck::Groesse(_) => Vec::new(),
        Ausdruck::Neg(x) | Ausdruck::Fkt(_, x) | Ausdruck::Umgerechnet { innen: x, .. } => {
            vec![&mut **x]
        }
        Ausdruck::Add(x, y)
        | Ausdruck::Sub(x, y)
        | Ausdruck::Mul(x, y)
        | Ausdruck::Div(x, y)
        | Ausdruck::Pot(x, y)
        | Ausdruck::Extrem(_, x, y) => vec![&mut **x, &mut **y],
        Ausdruck::Zweig {
            links,
            rechts,
            dann,
            sonst,
        } => vec![&mut **links, &mut **rechts, &mut **dann, &mut **sonst],
        Ausdruck::Feld(k) => k.teile_mut(),
    }
}

/// Ohne Umrechnung: der innere Ausdruck.
fn roh(a: &Ausdruck) -> &Ausdruck {
    match a {
        Ausdruck::Umgerechnet { innen, .. } => roh(innen),
        andere => andere,
    }
}

impl ModellBauer {
    /// Die Laufgröße, wenn `a` sie allein ist.
    fn laufgroesse(&self, a: &Ausdruck) -> Option<GroesseId> {
        match roh(a) {
            Ausdruck::Groesse(g) => match self.modell.laeufe.rolle(*g) {
                Some(Feldrolle::Laufgroesse(_)) => Some(*g),
                _ => None,
            },
            _ => None,
        }
    }

    /// Was an diesem Knoten abgesenkt wird; `None` für Ableitungen und Sprünge.
    fn senke_art(&self, k: &Feldknoten) -> Option<Senke> {
        match k {
            Feldknoten::Integral {
                verlauf,
                grenzen: Some((unten, oben)),
            } => match self.laufgroesse(oben) {
                Some(lauf) => Some(Senke::Laufend {
                    lauf,
                    integrand: verlauf.clone(),
                    unten: unten.clone(),
                }),
                None => Some(Senke::Zahl),
            },
            Feldknoten::Stelle { .. }
            | Feldknoten::Kennwert { .. }
            | Feldknoten::Integral { grenzen: None, .. }
            | Feldknoten::Erste { .. } => Some(Senke::Zahl),
            Feldknoten::Ableitung { .. }
            | Feldknoten::Sprung { .. }
            | Feldknoten::Abtastung { .. } => None,
        }
    }

    /// Ob der Block ohne seine Zahlen aus Verläufen für alle Stellen gilt.
    fn ist_feldblock(&self, inhalt: &Inhalt) -> bool {
        let mut probe = inhalt.clone();
        if let Inhalt::Gleichung { links, rechts } | Inhalt::Ungleichung { links, rechts } =
            &mut probe
        {
            for seite in [links, rechts] {
                self.platzhalter(seite);
            }
        }
        let laeufe = &self.modell.laeufe;
        matches!(
            crate::feld::blockart(&probe, &|g| laeufe.rolle(g), &|g| format!("{g:?}")),
            Ok(Blockart::Feldblock(_))
        )
    }

    /// Ersetzt Zahlen aus Verläufen durch `1` und laufende Integrale durch die Laufgröße.
    fn platzhalter(&self, a: &mut Ausdruck) {
        if let Ausdruck::Feld(k) = a {
            match self.senke_art(k) {
                Some(Senke::Zahl) => {
                    *a = Ausdruck::Zahl(1.0);
                    return;
                }
                Some(Senke::Laufend { lauf, .. }) => {
                    *a = Ausdruck::Groesse(lauf);
                    return;
                }
                None => {}
            }
        }
        for kind in kinder_mut(a) {
            self.platzhalter(kind);
        }
    }

    /// Senkt die Zahlen aus Verläufen in einem Feldblock und Kennzahlen in Kennzahlen ab.
    pub(super) fn senke(&mut self, inhalt: Inhalt) -> Result<Inhalt, ModellFehler> {
        let mut inhalt = inhalt;
        for formel in super::zeit::formeln_mut(&mut inhalt) {
            self.abtasten_in(formel)?;
        }
        if self.modell.laeufe.is_empty() {
            return Ok(inhalt);
        }
        let feldblock = self.ist_feldblock(&inhalt);
        if let Inhalt::Gleichung { links, rechts } | Inhalt::Ungleichung { links, rechts } =
            &mut inhalt
        {
            self.senke_in(links, feldblock, false)?;
            self.senke_in(rechts, feldblock, false)?;
        }
        Ok(inhalt)
    }

    fn senke_in(
        &mut self,
        a: &mut Ausdruck,
        feldblock: bool,
        in_kennzahl: bool,
    ) -> Result<(), ModellFehler> {
        if let Ausdruck::Feld(k) = a {
            match self.senke_art(k) {
                Some(Senke::Laufend {
                    lauf,
                    integrand,
                    unten,
                }) => {
                    let id = self.laufendes_integral(a, lauf, integrand, &unten)?;
                    *a = Ausdruck::Groesse(id);
                    return Ok(());
                }
                Some(Senke::Zahl) if feldblock || in_kennzahl => {
                    let id = self.innere_zahl(a)?;
                    *a = Ausdruck::Groesse(id);
                    return Ok(());
                }
                Some(Senke::Zahl) | None => {
                    for kind in k.teile_mut() {
                        self.senke_in(kind, false, true)?;
                    }
                    return Ok(());
                }
            }
        }
        for kind in kinder_mut(a) {
            self.senke_in(kind, feldblock, in_kennzahl)?;
        }
        Ok(())
    }

    /// Name eines Ausdrucks im Text.
    fn text(&self, a: &Ausdruck) -> String {
        let groessen = &self.modell.groessen;
        let name = |g: GroesseId| groessen.get(g).map(Groesse::name);
        a.schreibe(&name).to_string()
    }

    /// Einheit (SI-Basisform) eines Ausdrucks.
    pub(super) fn si_einheit(&self, name: &str, a: &Ausdruck) -> Result<String, ModellFehler> {
        let groessen = &self.modell.groessen;
        let einheit = |g: GroesseId| groessen.get(g).and_then(Groesse::gelesene_einheit);
        let namen = |g: GroesseId| groessen.get(g).map(Groesse::name);
        let laeufe = &self.modell.laeufe;
        let lauf = |g: GroesseId| {
            let l = laeufe.rolle(g)?.lauf();
            laeufe.lauf(l).map(crate::feld::Lauf::groesse)
        };
        let pruefer = einheit::Pruefer {
            einheit: &einheit,
            name: &namen,
            lauf: &lauf,
        };
        let fehler = |u| ModellFehler::DimensionUnstimmig {
            block: name.to_owned(),
            fall: None,
            unstimmigkeit: Box::new(u),
        };
        let dim = pruefer.dimension(a).map_err(fehler)?;
        let text = dim.map_or_else(|| "1".to_owned(), |d| d.basisform());
        einheit::lies(&text).map_err(|_| fehler(Unstimmigkeit::ZuGross))?;
        Ok(text)
    }

    /// Eine schon abgesenkte innere Größe dieses Namens.
    pub(super) fn vorhandene_innere(&self, name: &str) -> Option<GroesseId> {
        let id = *self.modell.groesse_namen.get(name)?;
        self.modell
            .groessen
            .get(id)
            .is_some_and(Groesse::ist_innen)
            .then_some(id)
    }

    /// Legt einen inneren Block an (durch [`Self::block_geprueft`], also selbst wieder
    /// abgesenkt) und merkt ihn als abgesenkt.
    fn innerer_block(&mut self, name: String, inhalt: Inhalt) -> Result<BlockId, ModellFehler> {
        let id = self.block_geprueft(name, inhalt)?;
        self.modell.abgesenkt.insert(id);
        Ok(id)
    }

    /// Innere Größe `k` mit Block `k = knoten`.
    fn innere_zahl(&mut self, knoten: &Ausdruck) -> Result<GroesseId, ModellFehler> {
        let name = self.text(knoten);
        if let Some(id) = self.vorhandene_innere(&name) {
            return Ok(id);
        }
        let einheit = self.si_einheit(&name, knoten)?;
        let id = self.innengroesse(Groesse::neu(name.clone(), einheit))?;
        self.innerer_block(
            name,
            Inhalt::Gleichung {
                links: Ausdruck::Groesse(id),
                rechts: knoten.clone(),
            },
        )?;
        Ok(id)
    }

    /// Innerer Verlauf `I` mit `der(I) = q` und `I(a) = 0`.
    fn laufendes_integral(
        &mut self,
        knoten: &Ausdruck,
        lauf: GroesseId,
        integrand: Ausdruck,
        unten: &Ausdruck,
    ) -> Result<GroesseId, ModellFehler> {
        let name = self.text(knoten);
        if let Some(id) = self.vorhandene_innere(&name) {
            return Ok(id);
        }
        let einheit = self.si_einheit(&name, knoten)?;
        let id = self.innengroesse(Groesse::neu(name.clone(), einheit))?;
        self.feld(id, lauf)?;
        let ordnung = Ordnung::neu(1).ok_or(ModellFehler::ZuVieleEintraege)?;
        let ableitung = Ausdruck::Feld(Box::new(Feldknoten::Ableitung {
            feld: id,
            ordnung,
            nach: None,
        }));
        self.innerer_block(
            format!("der({name})"),
            Inhalt::Gleichung {
                links: ableitung,
                rechts: integrand,
            },
        )?;
        let anfang = Ausdruck::Feld(Box::new(Feldknoten::Stelle {
            verlauf: Ausdruck::Groesse(id),
            an: unten.clone(),
        }));
        let unten_text = self.text(unten);
        self.innerer_block(
            format!("{name}({unten_text})"),
            Inhalt::Gleichung {
                links: anfang,
                rechts: Ausdruck::Zahl(0.0),
            },
        )?;
        Ok(id)
    }
}

/// Die Abtastfunktionen der Skizzen werden innere Größen (`top(S, a)` ist die Größe
/// `top(S, a)` mit eigenem Block).
impl ModellBauer {
    /// Ersetzt jede Abtastfunktion in `a` durch ihre innere Größe.
    pub(super) fn abtasten_in(&mut self, a: &mut Ausdruck) -> Result<(), ModellFehler> {
        for kind in kinder_mut(a) {
            self.abtasten_in(kind)?;
        }
        if let Ausdruck::Feld(k) = a
            && matches!(**k, Feldknoten::Abtastung { .. })
        {
            let knoten = a.clone();
            let id = self.abtastung(&knoten)?;
            *a = Ausdruck::Groesse(id);
        }
        Ok(())
    }

    /// Die innere Größe zu einer Abtastfunktion mit ihrem Block.
    #[expect(
        clippy::too_many_lines,
        reason = "Skizze, Bezugspunkt und Stelle der Reihe nach auflösen"
    )]
    fn abtastung(&mut self, knoten: &Ausdruck) -> Result<GroesseId, ModellFehler> {
        let name = self.text(knoten);
        if let Some(id) = self.vorhandene_innere(&name) {
            return Ok(id);
        }
        let Ausdruck::Feld(k) = knoten else {
            return Err(ModellFehler::ZuVieleEintraege);
        };
        let Feldknoten::Abtastung {
            art,
            skizze: skizzenname,
            stelle,
            bezug,
        } = &**k
        else {
            return Err(ModellFehler::ZuVieleEintraege);
        };
        let fehler = |fehler: Abtastfehler| ModellFehler::abtastung(&name, fehler);
        let art = *art;
        if art.ist_weg() {
            return self.wegabtastung(&name, art, skizzenname, (stelle.as_ref(), bezug.as_deref()));
        }
        let Some(eintrag) = self
            .abtastbare
            .get(crate::ausdruck::gefaltet(skizzenname).as_ref())
            .cloned()
        else {
            return Err(fehler(Abtastfehler::SkizzeFehlt {
                name: skizzenname.clone(),
            }));
        };
        let skizze = &eintrag.skizze;
        let zwei_einheiten = skizze.hat_zwei_einheiten();
        if zwei_einheiten && (art.dreht() || art == Abtastart::Ray) {
            return Err(fehler(Abtastfehler::MischtAchsen {
                funktion: art.name(),
            }));
        }
        let punkt = |p: PunktNr| -> Option<[Ausdruck; 2]> {
            let n = &skizze.punkt(p)?.name;
            let koord = |achse: &str| {
                eintrag
                    .innen
                    .get(&format!("{n}.{achse}"))
                    .map(|&g| Ausdruck::Groesse(g))
            };
            Some([koord("x")?, koord("y")?])
        };
        let mut strahlvermerk = None;
        let wert = if art == Abtastart::Ray {
            let (Some(stelle), Some(bezug)) = (stelle, bezug) else {
                return Err(ModellFehler::ZuVieleEintraege);
            };
            let (wert, vermerk) =
                self.strahlfaelle(&name, skizzenname, stelle, bezug, &eintrag, &punkt)?;
            strahlvermerk = Some(vermerk);
            wert
        } else if let Some(stelle) = stelle {
            let si = self.si_einheit(&name, stelle)?;
            let achse = eintrag.lauf_einheit(art);
            let erwartet =
                einheit::lies(achse).map_or_else(|_| "m".to_owned(), |e| e.dimension().basisform());
            if si != erwartet {
                return Err(fehler(if zwei_einheiten {
                    Abtastfehler::StelleFalscheEinheit {
                        funktion: art.name(),
                        einheit: si,
                        achse: achse.to_owned(),
                    }
                } else {
                    Abtastfehler::StelleKeineLaenge {
                        funktion: art.name(),
                        einheit: si,
                        skizze_einheit: eintrag.einheit.clone(),
                    }
                }));
            }
            let lauf = usize::from(art == Abtastart::CutX);
            let versatz = match bezug {
                Some(b) => {
                    let punkt_name = b
                        .split_once('.')
                        .filter(|(vor, _)| {
                            crate::ausdruck::gefaltet(vor) == crate::ausdruck::gefaltet(skizzenname)
                        })
                        .map_or(b.as_str(), |(_, p)| p);
                    let Some(nr) = skizze.punkt_nr(punkt_name) else {
                        return Err(fehler(Abtastfehler::PunktFehlt {
                            skizze: skizzenname.clone(),
                            punkt: b.clone(),
                        }));
                    };
                    punkt(nr).map(|[x, y]| if lauf == 0 { x } else { y })
                }
                None => None,
            };
            self.abtastfaelle(
                &name,
                skizzenname,
                art,
                stelle,
                versatz.as_ref(),
                &eintrag,
                &punkt,
            )?
        } else {
            let Some(wert) =
                abtasten::ganzwert(art, skizze, skizzenname, &punkt).map_err(&fehler)?
            else {
                return Err(fehler(Abtastfehler::OhneKontur {
                    skizze: skizzenname.clone(),
                }));
            };
            AbtastWert::Zahl(wert)
        };
        let potenz = art.potenz();
        let einheit = if zwei_einheiten {
            eintrag.ergebnis_einheit(art).to_owned()
        } else if potenz == 1 {
            "m".to_owned()
        } else {
            format!("m^{potenz}")
        };
        let id = self.innengroesse(Groesse::neu(name.clone(), einheit))?;
        let mut lauf_der_stelle = None;
        let inhalt = match wert {
            AbtastWert::Zahl(rechts) => Inhalt::Gleichung {
                links: Ausdruck::Groesse(id),
                rechts,
            },
            AbtastWert::Faelle(faelle, lauf) => {
                lauf_der_stelle = lauf;
                if let Some(lauf) = lauf {
                    self.feld(id, lauf)?;
                }
                let faelle = faelle
                    .into_iter()
                    .map(|(fall, bedingung, rechts)| {
                        Fall::neu(fall, bedingung, Ausdruck::Groesse(id), rechts)
                    })
                    .collect();
                Inhalt::Faelle(Faelle::neu(faelle).map_err(|_| ModellFehler::ZuVieleEintraege)?)
            }
        };
        let mit_stelle = matches!(inhalt, Inhalt::Faelle(_));
        self.abtastung_vermerken(
            id,
            art,
            skizzenname,
            &eintrag,
            lauf_der_stelle,
            bezug.as_deref(),
            mit_stelle,
            strahlvermerk,
        );
        let block = self.innerer_block(name.clone(), inhalt)?;
        if mit_stelle
            && art != Abtastart::Ray
            && let Some((von, bis)) = abtasten::ausdehnung(skizze, art)
        {
            self.modell.abtastbloecke.insert(
                block,
                super::Abtastblock {
                    ausdruck: name,
                    skizze: skizzenname.clone(),
                    einheit: eintrag.lauf_einheit(art).to_owned(),
                    von,
                    bis,
                },
            );
        }
        Ok(id)
    }
}

impl ModellBauer {
    /// Die innere Größe zu `length(S.Weg)`, `x_at(S.Weg, s)` …: je Stück des Wegs ein Fall,
    /// dessen Grenzen die Bogenlängen der Wegpunkte sind (Netzpunkte für den Verlaufslöser).
    #[expect(
        clippy::too_many_lines,
        reason = "Pfad, Skizze, Einheit, Fälle und Vermerk der Reihe nach"
    )]
    fn wegabtastung(
        &mut self,
        name: &str,
        art: Abtastart,
        pfad: &str,
        (stelle, bezug): (Option<&Ausdruck>, Option<&str>),
    ) -> Result<GroesseId, ModellFehler> {
        let fehler = |fehler: Abtastfehler| ModellFehler::abtastung(name, fehler);
        let Some((skizzenname, wegname)) = pfad.split_once('.') else {
            return Err(fehler(Abtastfehler::WegPfadFehlt {
                funktion: art.name(),
                text: pfad.to_owned(),
            }));
        };
        let Some(eintrag) = self
            .abtastbare
            .get(crate::ausdruck::gefaltet(skizzenname).as_ref())
            .cloned()
        else {
            return Err(fehler(Abtastfehler::SkizzeFehlt {
                name: skizzenname.to_owned(),
            }));
        };
        let skizze = &eintrag.skizze;
        if skizze.hat_zwei_einheiten() {
            return Err(fehler(Abtastfehler::MischtAchsen {
                funktion: art.name(),
            }));
        }
        let Some(der_weg) = skizze.weg(wegname) else {
            return Err(fehler(Abtastfehler::WegFehlt {
                skizze: skizzenname.to_owned(),
                weg: wegname.to_owned(),
            }));
        };
        if bezug.is_some() || stelle.is_some() != art.hat_stelle() {
            return Err(fehler(Abtastfehler::Argumente {
                funktion: art.name(),
                mit_stelle: art.hat_stelle(),
            }));
        }
        let punkt = |p: PunktNr| -> Option<[Ausdruck; 2]> {
            let n = &skizze.punkt(p)?.name;
            let koord = |achse: &str| {
                eintrag
                    .innen
                    .get(&format!("{n}.{achse}"))
                    .map(|&g| Ausdruck::Groesse(g))
            };
            Some([koord("x")?, koord("y")?])
        };
        let Some(teile) = weg::wegteile(skizze, der_weg, &punkt) else {
            return Err(ModellFehler::ZuVieleEintraege);
        };
        let was = match art {
            Abtastart::XAt => weg::Wegwert::X,
            Abtastart::YAt => weg::Wegwert::Y,
            Abtastart::AngleAt => weg::Wegwert::Winkel,
            _ => weg::Wegwert::Kruemmung,
        };
        let (wert, lauf) = if let Some(stelle) = stelle {
            let si = self.si_einheit(name, stelle)?;
            if si != "m" {
                return Err(fehler(Abtastfehler::StelleKeineLaenge {
                    funktion: art.name(),
                    einheit: si,
                    skizze_einheit: eintrag.einheit.clone(),
                }));
            }
            let lauf = self.abtastlauf(name, art, stelle)?;
            let mut faelle = Vec::with_capacity(teile.len());
            let anzahl = teile.len();
            // Anfang und Ende des Wegs sind die natürlichsten Stellen (`length(S.Weg)` als
            // Stelle): Eine kleine Toleranz fängt Rundung nach der Umrechnung der Einheit ab.
            let toleranz = weg::gesamtlaenge(&teile).mal_zahl(1e-9);
            for (i, teil) in teile.iter().enumerate() {
                let mut von = teil.anfang.clone();
                let mut bis = von.clone().plus(teil.laenge.clone());
                if i == 0 {
                    von = von.minus(toleranz.clone());
                }
                if i + 1 == anzahl {
                    bis = bis.plus(toleranz.clone());
                }
                let obere = if i + 1 == anzahl {
                    Vergleichsart::KleinerGleich
                } else {
                    Vergleichsart::Kleiner
                };
                faelle.push((
                    format!("{} {}", t!("Abschnitt", "section"), i + 1),
                    Bedingung::wenn(vec![
                        vergleich(stelle, Vergleichsart::GroesserGleich, von),
                        vergleich(stelle, obere, bis),
                    ]),
                    teil.wert(was, stelle),
                ));
            }
            (AbtastWert::Faelle(faelle, lauf), lauf)
        } else {
            (AbtastWert::Zahl(weg::gesamtlaenge(&teile)), None)
        };
        let einheit = match art {
            Abtastart::AngleAt => "1",
            Abtastart::CurvatureAt => "1/m",
            _ => "m",
        };
        let id = self.innengroesse(Groesse::neu(name.to_owned(), einheit.to_owned()))?;
        let mit_stelle = matches!(wert, AbtastWert::Faelle(..));
        let inhalt = match wert {
            AbtastWert::Zahl(rechts) => Inhalt::Gleichung {
                links: Ausdruck::Groesse(id),
                rechts,
            },
            AbtastWert::Faelle(faelle, lauf) => {
                if let Some(lauf) = lauf {
                    self.feld(id, lauf)?;
                }
                let faelle = faelle
                    .into_iter()
                    .map(|(fall, bedingung, rechts)| {
                        Fall::neu(fall, bedingung, Ausdruck::Groesse(id), rechts)
                    })
                    .collect();
                Inhalt::Faelle(Faelle::neu(faelle).map_err(|_| ModellFehler::ZuVieleEintraege)?)
            }
        };
        // Die gezeichneten Längen für die Oberfläche: Grenzen der Stücke in der Einheit der
        // Skizze.
        let lage = |p: PunktNr| skizze.punkt(p).map(|p| p.lage);
        let gezeichnet = weg::wegteile::<f64>(skizze, der_weg, &lage).unwrap_or_default();
        let mut grenzen: Vec<(f64, Option<GroesseId>)> =
            gezeichnet.iter().map(|t| (t.anfang, None)).collect();
        let gesamt = weg::gesamtlaenge(&gezeichnet);
        grenzen.push((gesamt, None));
        self.modell.abtastungen.push(super::Abtastung {
            groesse: id,
            funktion: art,
            skizze: skizzenname.to_owned(),
            lauf,
            bezugspunkt: None,
            bezug_lage: None,
            einheit: eintrag.einheit.clone(),
            grenznamen: der_weg
                .punkte
                .iter()
                .map(|&p| skizze.punkt(p).map(|p| p.name.clone()))
                .collect(),
            grenzen,
            zusammenfaelle: Vec::new(),
            strahl: None,
            weg: Some(der_weg.name.clone()),
            wegpruefung: Some(super::Wegpruefung {
                punkte: skizze
                    .punkte()
                    .iter()
                    .map(|p| {
                        let koord = |achse: &str| eintrag.innen.get(&format!("{}.{achse}", p.name));
                        Some([*koord("x")?, *koord("y")?])
                    })
                    .collect(),
                boegen: der_weg
                    .stuecke
                    .iter()
                    .filter_map(|st| match st.form {
                        crate::werkzeug::skizze::Form::Bogen {
                            mitte,
                            anfang,
                            ende,
                        } => {
                            let (m, a, e) = (lage(mitte)?, lage(anfang)?, lage(ende)?);
                            let winkel = |p: [f64; 2]| (p[1] - m[1]).atan2(p[0] - m[0]);
                            Some(super::Wegbogen {
                                name: skizze.punkt(mitte)?.name.clone(),
                                punkte: [mitte, anfang, ende],
                                gezeichnet: (winkel(e) - winkel(a)).rem_euclid(TAU),
                            })
                        }
                        _ => None,
                    })
                    .collect(),
            }),
        });
        let block = self.innerer_block(name.to_owned(), inhalt)?;
        if mit_stelle {
            self.modell.abtastbloecke.insert(
                block,
                super::Abtastblock {
                    ausdruck: name.to_owned(),
                    skizze: skizzenname.to_owned(),
                    einheit: eintrag.einheit.clone(),
                    von: 0.0,
                    bis: gesamt,
                },
            );
        }
        Ok(id)
    }
}

impl ModellBauer {
    /// Vermerkt eine Abtastung für die Oberfläche ([`crate::Modell::abtastungen`]).
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "Größe, Funktion, Skizze, Stelle und Bezug gehören zu einem Vermerk"
    )]
    fn abtastung_vermerken(
        &mut self,
        id: GroesseId,
        art: Abtastart,
        skizzenname: &str,
        eintrag: &super::Abtastskizze,
        lauf: Option<GroesseId>,
        bezug: Option<&str>,
        mit_stelle: bool,
        strahlvermerk: Option<Strahlvermerk>,
    ) {
        let lage = |p: PunktNr| eintrag.skizze.punkt(p).map(|p| p.lage);
        let achse = art.lauf();
        let zerlegung = if mit_stelle && art != Abtastart::Ray {
            abtasten::zerlege(&eintrag.skizze, skizzenname, art).ok()
        } else {
            None
        };
        let koordinate = |r: crate::werkzeug::flaeche::Randpunkt| match r {
            crate::werkzeug::flaeche::Randpunkt::Punkt(p) => {
                let n = &eintrag.skizze.punkt(p)?.name;
                let k = if achse == crate::werkzeug::skizze::Achse::X {
                    "x"
                } else {
                    "y"
                };
                Some((n.clone(), eintrag.innen.get(&format!("{n}.{k}")).copied()?))
            }
            crate::werkzeug::flaeche::Randpunkt::Scheitel { .. } => None,
        };
        let strahlgrenzen: Vec<(f64, Option<GroesseId>)> = strahlvermerk
            .as_ref()
            .map(|v| v.grenzen.iter().map(|&(w, g, _)| (w, Some(g))).collect())
            .unwrap_or_default();
        let strahl = strahlvermerk.map(|v| super::Strahlpruefung {
            zentrum: v.zentrum,
            punkte: eintrag
                .skizze
                .punkte()
                .iter()
                .map(|p| {
                    let koord = |achse: &str| eintrag.innen.get(&format!("{}.{achse}", p.name));
                    Some([*koord("x")?, *koord("y")?])
                })
                .collect(),
            abschnitte: v.abschnitte,
            namen: v.grenzen.into_iter().map(|(_, _, n)| n).collect(),
            kreise: v.kreise,
        });
        let grenzpunkte: Vec<(f64, Option<(String, GroesseId)>)> = zerlegung
            .as_ref()
            .map(|z| {
                z.grenzen
                    .iter()
                    .filter_map(|&r| Some((randkoordinate(r, achse, &lage)?, koordinate(r))))
                    .collect()
            })
            .unwrap_or_default();
        let grenzen = if grenzpunkte.is_empty() {
            strahlgrenzen
        } else {
            grenzpunkte
                .iter()
                .map(|(x, k)| (*x, k.as_ref().map(|(_, g)| *g)))
                .collect()
        };
        let grenznamen = grenzpunkte
            .into_iter()
            .map(|(_, k)| k.map(|(n, _)| n))
            .collect();
        let zusammenfaelle = zerlegung
            .as_ref()
            .map(|z| {
                z.zusammen
                    .iter()
                    .filter_map(|&(erste, zweite)| {
                        let (erster, x_erster) = koordinate(erste)?;
                        let (zweiter, x_zweiter) = koordinate(zweite)?;
                        Some(super::Zusammenfall {
                            erster,
                            zweiter,
                            x_erster,
                            x_zweiter,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        self.modell.abtastungen.push(super::Abtastung {
            groesse: id,
            funktion: art,
            skizze: skizzenname.to_owned(),
            lauf,
            bezugspunkt: bezug.map(str::to_owned),
            bezug_lage: bezug.filter(|_| art != Abtastart::Ray).and_then(|b| {
                let name = b.split_once('.').map_or(b, |(_, p)| p);
                let nr = eintrag.skizze.punkt_nr(name)?;
                lage(nr).map(|l| {
                    if achse == crate::werkzeug::skizze::Achse::X {
                        l[0]
                    } else {
                        l[1]
                    }
                })
            }),
            einheit: eintrag.lauf_einheit(art).to_owned(),
            grenzen,
            grenznamen,
            zusammenfaelle,
            strahl,
            weg: None,
            wegpruefung: None,
        });
    }
}

/// Was eine Abtastfunktion ergibt: eine Formel oder Fälle (Name, Bedingung, Wert) für die
/// Größe.
enum AbtastWert {
    Zahl(Ausdruck),
    /// Die Fälle und, wenn die Stelle eine Laufgröße ist, diese: Dann ist die Größe ein
    /// Verlauf über ihr.
    Faelle(Vec<(String, Bedingung, Ausdruck)>, Option<GroesseId>),
}

/// Ein Vergleich `links <art> rechts`.
fn vergleich(links: &Ausdruck, art: Vergleichsart, rechts: Ausdruck) -> Fallvergleich {
    Fallvergleich {
        links: links.clone(),
        art,
        rechts,
    }
}

impl ModellBauer {
    /// Die Fälle einer Abtastung an der Stelle `stelle`: je Abschnitt der Skizze einer, mit
    /// der Formel des Abschnitts; außerhalb null (nicht bei `top` und `bottom`: dort trifft
    /// dann kein Fall zu, und der Löser meldet es).
    #[expect(clippy::too_many_arguments, reason = "alles, was die Fälle bestimmt")]
    fn abtastfaelle(
        &self,
        name: &str,
        skizzenname: &str,
        art: Abtastart,
        stelle: &Ausdruck,
        versatz: Option<&Ausdruck>,
        eintrag: &super::Abtastskizze,
        punkt: &dyn Fn(PunktNr) -> Option<[Ausdruck; 2]>,
    ) -> Result<AbtastWert, ModellFehler> {
        let fehler = |fehler: Abtastfehler| ModellFehler::abtastung(name, fehler);
        let lauf = self.abtastlauf(name, art, stelle)?;
        let zerlegung = abtasten::zerlege(&eintrag.skizze, skizzenname, art).map_err(fehler)?;
        let achse = if art == Abtastart::CutX {
            crate::werkzeug::skizze::Achse::Y
        } else {
            crate::werkzeug::skizze::Achse::X
        };
        // Die Stelle in der Skizze: ab dem Bezugspunkt, wenn einer da ist. Die Grenzen
        // dagegen in der Zählung der Stelle: Grenze minus Bezugspunkt.
        let x = match versatz {
            Some(o) => stelle.clone().plus(o.clone()),
            None => stelle.clone(),
        };
        let mut grenzen = Vec::with_capacity(zerlegung.grenzen.len());
        for &rand in &zerlegung.grenzen {
            let Some(g) = randkoordinate(rand, achse, punkt) else {
                return Err(ModellFehler::ZuVieleEintraege);
            };
            grenzen.push(match versatz {
                Some(o) => g.minus(o.clone()),
                None => g,
            });
        }
        let mut faelle = Vec::new();
        let anzahl = zerlegung.abschnitte.len();
        for (i, stuecke) in zerlegung.abschnitte.iter().enumerate() {
            let offene = zerlegung.offene.get(i).map_or(&[][..], Vec::as_slice);
            let (Some(von), Some(bis)) = (grenzen.get(i), grenzen.get(i + 1)) else {
                continue;
            };
            let Some(wert) = abtasten::abschnittswert(art, stuecke, offene, &x, punkt) else {
                // Ein Abschnitt ohne Material hat bei `top`/`bottom` keinen Wert.
                continue;
            };
            // Stützstellen im Abschnitt: gleiche Formel, nur mehr Knoten für den Löser.
            let anteile = zerlegung.teilung.get(i).map_or(&[][..], Vec::as_slice);
            let breite = bis.clone().minus(von.clone());
            let mut punkte = vec![von.clone()];
            punkte.extend(
                anteile
                    .iter()
                    .map(|a| von.clone().plus(breite.clone().mal_zahl(*a))),
            );
            punkte.push(bis.clone());
            let teile = punkte.len() - 1;
            for (k, paar) in punkte.windows(2).enumerate() {
                let [unten, oben] = paar else { continue };
                let letzter = i + 1 == anzahl && k + 1 == teile;
                let obere = if letzter {
                    Vergleichsart::KleinerGleich
                } else {
                    Vergleichsart::Kleiner
                };
                let name = if teile == 1 {
                    format!("{} {}", t!("Abschnitt", "section"), i + 1)
                } else {
                    format!("{} {}.{}", t!("Abschnitt", "section"), i + 1, k + 1)
                };
                faelle.push((
                    name,
                    Bedingung::wenn(vec![
                        vergleich(stelle, Vergleichsart::GroesserGleich, unten.clone()),
                        vergleich(stelle, obere, oben.clone()),
                    ]),
                    wert.clone(),
                ));
            }
        }
        if art.null_ausserhalb() {
            faelle.push(("else".to_owned(), Bedingung::Sonst, Ausdruck::Zahl(0.0)));
        }
        if faelle.is_empty() {
            return Err(fehler(Abtastfehler::KeinMaterial {
                skizze: skizzenname.to_owned(),
            }));
        }
        Ok(AbtastWert::Faelle(faelle, lauf))
    }
}

impl ModellBauer {
    /// Anfang und Ende einer Laufgröße, wenn beide feste Zahlen sind.
    fn laufgrenzen_konstant(&self, g: GroesseId) -> Option<(f64, f64)> {
        let laeufe = &self.modell.laeufe;
        let spanne = laeufe.lauf(laeufe.rolle(g)?.lauf())?.spanne()?;
        let feste = |a: &Ausdruck| a.wert(&|_| None);
        Some((feste(spanne.von())?, feste(spanne.bis())?))
    }

    /// Die Laufgröße, wenn die Stelle einer Abtastung eine allein ist (dann ein Verlauf über
    /// ihr); `None` für eine Zahl. Eine Formel mit Laufgröße oder Verlauf ist ein Fehler.
    fn abtastlauf(
        &self,
        name: &str,
        art: Abtastart,
        stelle: &Ausdruck,
    ) -> Result<Option<GroesseId>, ModellFehler> {
        let lauf = match stelle {
            Ausdruck::Groesse(g)
                if matches!(
                    self.modell.laeufe.rolle(*g),
                    Some(crate::feld::Feldrolle::Laufgroesse(_))
                ) =>
            {
                Some(*g)
            }
            _ => None,
        };
        if lauf.is_none()
            && stelle
                .groessen()
                .into_iter()
                .any(|g| self.modell.laeufe.rolle(g).is_some())
        {
            return Err(ModellFehler::abtastung(
                name,
                Abtastfehler::StelleVerlauf {
                    funktion: art.name(),
                },
            ));
        }
        Ok(lauf)
    }

    /// Die Fälle von `ray(S, P, phi)`: je Abschnitt des Umfangs um `P` einer, mit der Formel
    /// der zuletzt getroffenen Kante. Die Grenzen der Abschnitte sind innere Größen (Winkel in
    /// der Zeichnung aufsteigend; der letzte Abschnitt läuft bis zur ersten Grenze plus `2π`).
    /// Eine Zahl als Winkel zählt modulo `2π` (die Fälle stehen vier Umläufe lang); eine
    /// Laufgröße darf `0..2*pi` überstreichen (zwei Umläufe).
    #[expect(
        clippy::too_many_lines,
        reason = "Grenzen, Umläufe und Fälle der Reihe nach"
    )]
    fn strahlfaelle(
        &mut self,
        name: &str,
        skizzenname: &str,
        stelle: &Ausdruck,
        bezug: &str,
        eintrag: &super::Abtastskizze,
        punkt: &dyn Fn(PunktNr) -> Option<[Ausdruck; 2]>,
    ) -> Result<(AbtastWert, Strahlvermerk), ModellFehler> {
        let fehler = |fehler: Abtastfehler| ModellFehler::abtastung(name, fehler);
        let si = self.si_einheit(name, stelle)?;
        if si != "1" {
            return Err(fehler(Abtastfehler::WinkelKeinWinkel { einheit: si }));
        }
        let lauf = self.abtastlauf(name, Abtastart::Ray, stelle)?;
        if let Some(g) = lauf
            && let Some((von, bis)) = self.laufgrenzen_konstant(g)
            && (von < -TAU - 1e-9 || bis > 3.0 * TAU + 1e-9)
        {
            return Err(fehler(Abtastfehler::WinkelBereich {
                von: format!("{von:.4}"),
                bis: format!("{bis:.4}"),
            }));
        }
        let skizze = &eintrag.skizze;
        let punkt_name = bezug
            .split_once('.')
            .filter(|(vor, _)| {
                crate::ausdruck::gefaltet(vor) == crate::ausdruck::gefaltet(skizzenname)
            })
            .map_or(bezug, |(_, p)| p);
        let Some(nr) = skizze.punkt_nr(punkt_name) else {
            return Err(fehler(Abtastfehler::PunktFehlt {
                skizze: skizzenname.to_owned(),
                punkt: bezug.to_owned(),
            }));
        };
        let zerlegung = strahl::zerlege_strahl(skizze, skizzenname, nr).map_err(fehler)?;
        let zwei_pi = Ausdruck::pi().mal_zahl(2.0);
        // Die Grenzen als innere Größen `Winkel = atan(…)`.
        let mut grenzen: Vec<GroesseId> = Vec::new();
        let mut vermerk = Vec::new();
        let mut kreise = Vec::new();
        for (i, &(ziel, quelle)) in zerlegung.grenzen.iter().enumerate() {
            let Some(winkel) = strahl::grenzwinkel(quelle, ziel, nr, skizze, punkt) else {
                return Err(ModellFehler::ZuVieleEintraege);
            };
            let grenzname = format!("{name}.{}{i}", t!("Grenze", "boundary"));
            // Start: der gezeichnete Winkel, damit der Löser nicht bei 1 beginnt.
            let id = self.innengroesse(
                Groesse::neu(grenzname.clone(), "1".to_owned()).mit_start(ziel, false),
            )?;
            self.innerer_block(
                grenzname,
                Inhalt::Gleichung {
                    links: Ausdruck::Groesse(id),
                    rechts: winkel,
                },
            )?;
            grenzen.push(id);
            let bezeichnung = match quelle {
                strahl::Winkelquelle::Null => "0".to_owned(),
                strahl::Winkelquelle::Punkt(q) => {
                    skizze.punkt(q).map(|p| p.name.clone()).unwrap_or_default()
                }
                strahl::Winkelquelle::Tangente { mitte, .. } => {
                    let m = skizze
                        .punkt(mitte)
                        .map(|p| p.name.clone())
                        .unwrap_or_default();
                    format!(
                        "{} {m}",
                        t!("Tangente an den Kreis um", "tangent to the circle about")
                    )
                }
            };
            if let strahl::Winkelquelle::Tangente { mitte, rand, .. } = quelle
                && !kreise
                    .iter()
                    .any(|k: &(String, PunktNr, PunktNr)| k.1 == mitte)
            {
                let m = skizze
                    .punkt(mitte)
                    .map(|p| p.name.clone())
                    .unwrap_or_default();
                kreise.push((m, mitte, rand));
            }
            vermerk.push((ziel, id, bezeichnung));
        }
        let n = grenzen.len();
        // Grenze `i` im Umlauf `k`: die Grenzen selbst werden um `2π` verschoben, der Winkel
        // bleibt, wie er ist; so schließen die Umläufe ohne Rundungslücke aneinander an.
        let grenze = |i: usize, k: i32| -> Option<Ausdruck> {
            let g = Ausdruck::Groesse(*grenzen.get(i % n)?);
            let umlauf = k + i32::try_from(i / n).ok()?;
            Some(if umlauf == 0 {
                g
            } else {
                g.plus(zwei_pi.clone().mal_zahl(f64::from(umlauf)))
            })
        };
        let umlaeufe: &[i32] = if lauf.is_some() {
            &[-2, -1, 0, 1, 2]
        } else {
            &[-2, -1, 0, 1]
        };
        let mut faelle = Vec::new();
        // Über einem festen Bereich der Laufgröße nur die Umläufe, deren gezeichnete
        // Abschnitte ihn (mit einem Radiant Spiel für die Bewegung der Grenzen) berühren:
        // Jeder Fall mehr ist Rechenzeit für den Löser.
        let bereich = lauf.and_then(|g| self.laufgrenzen_konstant(g));
        let gezeichnet = |i: usize| -> f64 {
            zerlegung.grenzen.get(i % n).map_or(0.0, |g| {
                g.0 + TAU * f64::from(u32::try_from(i / n).unwrap_or(0))
            })
        };
        let paare: Vec<(i32, usize)> = umlaeufe
            .iter()
            .flat_map(|&k| (0..zerlegung.abschnitte.len()).map(move |i| (k, i)))
            .filter(|&(k, i)| {
                bereich.is_none_or(|(von, bis)| {
                    let versatz = TAU * f64::from(k);
                    gezeichnet(i + 1) + versatz >= von - 1.0 && gezeichnet(i) + versatz <= bis + 1.0
                })
            })
            .collect();
        for (nummer, &(k, i)) in paare.iter().enumerate() {
            {
                let (Some(von), Some(bis), Some(treffer)) = (
                    grenze(i, k),
                    grenze(i + 1, k),
                    zerlegung.abschnitte.get(i).and_then(Option::as_ref),
                ) else {
                    continue;
                };
                let Some(wert) = strahl::strahlwert::<Ausdruck>(*treffer, stelle, nr, punkt) else {
                    return Err(ModellFehler::ZuVieleEintraege);
                };
                let letzter = nummer + 1 == paare.len();
                let obere = if letzter {
                    Vergleichsart::KleinerGleich
                } else {
                    Vergleichsart::Kleiner
                };
                let abschnitt = if k == 0 {
                    format!("{} {}", t!("Abschnitt", "section"), i + 1)
                } else {
                    format!("{} {} ({k:+}·2π)", t!("Abschnitt", "section"), i + 1)
                };
                faelle.push((
                    abschnitt,
                    Bedingung::wenn(vec![
                        vergleich(stelle, Vergleichsart::GroesserGleich, von),
                        vergleich(stelle, obere, bis),
                    ]),
                    wert,
                ));
            }
        }
        if faelle.is_empty() {
            return Err(fehler(Abtastfehler::StrahlTrifftNichts {
                skizze: skizzenname.to_owned(),
                punkt: bezug.to_owned(),
            }));
        }
        Ok((
            AbtastWert::Faelle(faelle, lauf),
            Strahlvermerk {
                zentrum: nr,
                grenzen: vermerk,
                abschnitte: zerlegung.abschnitte,
                kreise,
            },
        ))
    }
}

/// Was `ray` über die Fälle hinaus für die Prüfung nach dem Lösen festhält.
struct Strahlvermerk {
    zentrum: PunktNr,
    /// Gezeichneter Winkel, innere Größe und Bezeichnung je Grenze.
    grenzen: Vec<(f64, GroesseId, String)>,
    abschnitte: Vec<Option<strahl::Treffer>>,
    kreise: Vec<(String, PunktNr, PunktNr)>,
}
