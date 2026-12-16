//! Geteilte Laufgrößen ohne Spanne in der Frage (K9 A3).
//!
//! Ein Modell mit `domain Time [s]` ohne Spanne wird auf zwei Arten gefragt:
//!
//! - **stationär** (ohne `span`): Verläufe über `Time` sind einfache Größen, `der(v)` ist 0,
//!   Blöcke mit Stellen- oder Kennwerten (`s(0) = s_0`, `s_max = max(s)`) und Blöcke, die
//!   `Time` selbst nennen, ruhen. Was nur ruhende Blöcke bestimmen, gibt es nur mit
//!   Zeitspanne ([`Modell::nur_mit_spanne`]).
//! - **zeitlich** (`span Time = 0..t_end`): `Time` läuft von `Time.start` bis `Time.end`,
//!   zwei Größen, die die Frage belegt ([`Zeitspanne`]).
//!
//! Beide Modelle baut [`super::ModellBauer::fertig`] einmal je Datei. Sie haben dieselben
//! Kennungen für Größen und Blöcke wie das gelesene Modell; das zeitliche hängt nur die
//! Grenzen hinten an. Eine Frage ([`crate::Fragestellung`]) gilt so für beide.

use std::collections::{BTreeSet, HashSet};
use std::error::Error;
use std::fmt;

use crate::ausdruck::{Ausdruck, Feldknoten};
use crate::feld::{Blockart, Feldrolle, Feldsystem, Laufspanne};
use crate::id::{GroesseId, LaufId};
use crate::wertangabe::{self, Wertfehler};
use crate::zusatz::{ZusatzFehler, Zusatzblock};

use super::absenken::kinder_mut;
use super::{Bereich, Groesse, Inhalt, Modell, ModellBauer};

/// Das stationäre und das zeitliche Modell zu einem gelesenen Modell.
#[derive(Debug)]
pub(crate) struct Zeitmodelle {
    stationaer: Modell,
    zeitlich: Modell,
}

impl Zeitmodelle {
    /// Baut beide Modelle; `None`, wenn das Modell keine geteilte Laufgröße ohne Spanne hat.
    pub(crate) fn baue(modell: &Modell) -> Option<Self> {
        let offen: Vec<LaufId> = modell
            .laeufe
            .alle()
            .iter()
            .filter(|(_, l)| l.ohne_spanne())
            .map(|(id, _)| id)
            .collect();
        if offen.is_empty() {
            return None;
        }
        Some(Self {
            stationaer: stationaer(modell, &offen),
            zeitlich: zeitlich(modell, &offen),
        })
    }

    pub(crate) fn stationaer(&self) -> &Modell {
        &self.stationaer
    }

    pub(crate) fn zeitlich(&self) -> &Modell {
        &self.zeitlich
    }
}

/// Ein Anfangswert im stationären Modell ([`Modell::anfangswerte`]): Der Block
/// `w(0) = w_0` oder `der(w, n)(0) = w_0` bestimmt die Größe `w_0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Anfangswert<E: crate::id::Ebene = crate::id::Modellebene> {
    /// Die Größe `w_0`.
    pub groesse: GroesseId<E>,
    /// Der Verlauf `w` (stationär eine einfache Größe).
    pub verlauf: GroesseId<E>,
    /// Ordnung der Ableitung, 0 für `w(0)`. Stationär ist `w_0` dann 0.
    pub ordnung: u8,
}

/// Ersetzt jede Ableitung eines Verlaufs aus `felder` durch 0; `true`, wenn es eine gab.
fn der_null(a: &mut Ausdruck, felder: &HashSet<GroesseId>) -> bool {
    let ist_ableitung = |x: &Ausdruck| match x {
        Ausdruck::Feld(k) => {
            matches!(&**k, Feldknoten::Ableitung { feld, .. } if felder.contains(feld))
        }
        _ => false,
    };
    let ohne_umrechnung = |x: &Ausdruck| match x {
        Ausdruck::Umgerechnet { innen, .. } => ist_ableitung(innen),
        x => ist_ableitung(x),
    };
    // `der(w)(a)` ist dann ebenso 0.
    let treffer = match &*a {
        Ausdruck::Feld(k) => match &**k {
            Feldknoten::Stelle { verlauf, .. } => ohne_umrechnung(verlauf),
            _ => ist_ableitung(a),
        },
        x => ohne_umrechnung(x),
    };
    if treffer {
        *a = Ausdruck::Zahl(0.0);
        return true;
    }
    let mut gab = false;
    for kind in kinder_mut(a) {
        gab |= der_null(kind, felder);
    }
    gab
}

/// Ohne Umrechnung: `innen` von `Umgerechnet`, sonst der Ausdruck selbst.
fn ohne_umrechnung(a: &Ausdruck) -> &Ausdruck {
    match a {
        Ausdruck::Umgerechnet { innen, .. } => ohne_umrechnung(innen),
        x => x,
    }
}

/// `w(0)` oder `der(w, n)(0)` mit `w` aus `felder`: der Verlauf und die Ordnung.
fn stelle_null(a: &Ausdruck, felder: &HashSet<GroesseId>) -> Option<(GroesseId, u8)> {
    let Ausdruck::Feld(k) = ohne_umrechnung(a) else {
        return None;
    };
    let Feldknoten::Stelle { verlauf, an } = &**k else {
        return None;
    };
    let null = match ohne_umrechnung(an) {
        Ausdruck::Zahl(z) => *z == 0.0,
        Ausdruck::ZahlMitEinheit { si, .. } => *si == 0.0,
        _ => false,
    };
    if !null {
        return None;
    }
    let (feld, ordnung) = match ohne_umrechnung(verlauf) {
        Ausdruck::Groesse(g) => (*g, 0),
        Ausdruck::Feld(k) => match &**k {
            Feldknoten::Ableitung { feld, ordnung, .. } => (*feld, ordnung.get()),
            _ => return None,
        },
        _ => return None,
    };
    felder.contains(&feld).then_some((feld, ordnung))
}

/// Die Anfangswerte unter den Größen `nur`: Blöcke `w(0) = w_0` (beide Seiten).
fn anfangswerte(
    modell: &Modell,
    felder: &HashSet<GroesseId>,
    nur: &[GroesseId],
) -> Vec<Anfangswert> {
    let mut alle: Vec<Anfangswert> = Vec::new();
    for (_, block) in modell.bloecke.iter() {
        let Inhalt::Gleichung { links, rechts } = block.inhalt() else {
            continue;
        };
        for (stelle, wert) in [(links, rechts), (rechts, links)] {
            if let (Some((verlauf, ordnung)), Ausdruck::Groesse(g)) =
                (stelle_null(stelle, felder), ohne_umrechnung(wert))
                && nur.contains(g)
                && !alle.iter().any(|a| a.groesse == *g)
            {
                alle.push(Anfangswert {
                    groesse: *g,
                    verlauf,
                    ordnung,
                });
            }
        }
    }
    alle
}

/// Die Formeln eines Blockinhalts zum Ändern.
pub(super) fn formeln_mut(inhalt: &mut Inhalt) -> Vec<&mut Ausdruck> {
    match inhalt {
        Inhalt::Gleichung { links, rechts } | Inhalt::Ungleichung { links, rechts } => {
            vec![links, rechts]
        }
        Inhalt::Faelle(faelle) => faelle
            .beziehungen_mut()
            .into_iter()
            .flat_map(|(_, links, rechts)| [links, rechts])
            .collect(),
        Inhalt::Abhaengigkeit { .. }
        | Inhalt::Richtung { .. }
        | Inhalt::Staerke { .. }
        | Inhalt::Kennlinie(_)
        | Inhalt::Katalogspalte { .. } => Vec::new(),
    }
}

/// Das stationäre Modell: Verläufe über `offen` werden einfache Größen.
fn stationaer(modell: &Modell, offen: &[LaufId]) -> Modell {
    let mut s = modell.clone();
    s.zeit = None;
    let felder: HashSet<GroesseId> = offen
        .iter()
        .flat_map(|l| modell.laeufe.felder(*l))
        .collect();
    // Es ruhen Blöcke mit Stellen- oder Kennwerten und Blöcke, die die Laufgröße selbst
    // nennen (`F0*sin(w*Time)`): Ohne Spanne gibt es keine Stelle.
    let laufgroessen: Vec<GroesseId> = offen
        .iter()
        .filter_map(|l| modell.laeufe.lauf(*l).map(crate::feld::Lauf::groesse))
        .collect();
    s.ruhend = modell
        .bloecke
        .iter()
        .filter(|(id, block)| {
            matches!(modell.feldsystem.blockart(*id),
                Blockart::Bezug(ls) if ls.iter().any(|l| offen.contains(l)))
                || block.ports().iter().any(|g| laufgroessen.contains(g))
        })
        .map(|(id, _)| id)
        .collect();
    // Ein Speicher: Ein Block, der nicht ruht, nennt eine Ableitung über die Laufgröße.
    s.speicher = modell.bloecke.iter().any(|(id, block)| {
        if s.ruhend.contains(&id) {
            return false;
        }
        let mut inhalt = block.inhalt.clone();
        formeln_mut(&mut inhalt)
            .into_iter()
            .fold(false, |gab, f| der_null(f, &felder) | gab)
    });
    for block in s.bloecke.werte_mut() {
        for formel in formeln_mut(&mut block.inhalt) {
            der_null(formel, &felder);
        }
    }
    s.laeufe.felder_loesen(&felder);
    s.feldsystem = Feldsystem::neu(&s.laeufe, &s.groessen, &s.bloecke);
    s.nur_mit_spanne = nur_mit_spanne(&s);
    s.anfangswerte = anfangswerte(modell, &felder, &s.nur_mit_spanne);
    s
}

/// Größen, die nur ruhende Blöcke nennen: Kein anderer Block (außer Ungleichungen) legt
/// sie fest. Laufgrößen und Verläufe zählen nicht.
fn nur_mit_spanne(s: &Modell) -> Vec<GroesseId> {
    let mut bestimmt: HashSet<GroesseId> = HashSet::new();
    let mut ruhend: BTreeSet<GroesseId> = BTreeSet::new();
    for (id, block) in s.bloecke.iter() {
        if s.ruhend.contains(&id) {
            ruhend.extend(block.ports());
        } else if !matches!(block.inhalt(), Inhalt::Ungleichung { .. }) {
            bestimmt.extend(block.ports());
        }
    }
    ruhend
        .into_iter()
        .filter(|g| !bestimmt.contains(g) && s.laeufe.rolle(*g).is_none())
        .collect()
}

/// Name der Größe für eine Grenze der geteilten Laufgröße `lauf`.
fn grenzname(lauf: &str, ende: bool) -> String {
    format!("{lauf}.{}", if ende { "end" } else { "start" })
}

/// Ob in der Formel ein Teil über Verläufe steht (Ableitung, Stelle, Kennwert …).
fn hat_feldknoten(a: &Ausdruck) -> bool {
    match a {
        Ausdruck::Feld(_) => true,
        Ausdruck::Zahl(_)
        | Ausdruck::Pi
        | Ausdruck::ZahlMitEinheit { .. }
        | Ausdruck::Groesse(_) => false,
        Ausdruck::Umgerechnet { innen: x, .. } | Ausdruck::Neg(x) | Ausdruck::Fkt(_, x) => {
            hat_feldknoten(x)
        }
        Ausdruck::Add(x, y)
        | Ausdruck::Sub(x, y)
        | Ausdruck::Mul(x, y)
        | Ausdruck::Div(x, y)
        | Ausdruck::Pot(x, y)
        | Ausdruck::Extrem(_, x, y) => hat_feldknoten(x) || hat_feldknoten(y),
        Ausdruck::Zweig {
            links,
            rechts,
            dann,
            sonst,
        } => [links, rechts, dann, sonst]
            .into_iter()
            .any(|x| hat_feldknoten(x)),
    }
}

/// Verläufe über `offen`, die über die ganze Spanne fest stehen: Eine Gleichung für alle
/// Stellen nennt außer ihnen nur gewöhnliche Größen (`a.s = s0` am Festpunkt), oder
/// Verläufe, die schon fest stehen. Ihre Ableitungen sind 0; so wird ein Festpunkt am
/// Dämpfer kein Zustand ohne Anfangswert.
///
/// Das ist exakt, keine Näherung: Gewöhnliche Größen haben über die Spanne einen Wert, also
/// hat die Gleichung an jeder Stelle dieselben Lösungen, und der Verlauf ist konstant. Es
/// ist der häufigste Fall von Bindungen an Zustände (K10); verwandte Fälle wie eine
/// Wegvorgabe über `Time` bleiben K10.
fn feste_verlaeufe(modell: &Modell, offen: &[LaufId]) -> HashSet<GroesseId> {
    let mut fest: HashSet<GroesseId> = HashSet::new();
    loop {
        let vorher = fest.len();
        for (id, block) in modell.bloecke.iter() {
            let Blockart::Feldblock(l) = modell.feldsystem.blockart(id) else {
                continue;
            };
            if !offen.contains(&l) {
                continue;
            }
            let Inhalt::Gleichung { links, rechts } = block.inhalt() else {
                continue;
            };
            if hat_feldknoten(links) || hat_feldknoten(rechts) {
                continue;
            }
            let mut offen_felder = Vec::new();
            let mut mit_lauf = false;
            for g in block.ports() {
                match modell.laeufe.rolle(g) {
                    Some(Feldrolle::Laufgroesse(_)) => mit_lauf = true,
                    Some(Feldrolle::Feld(_)) if !fest.contains(&g) => offen_felder.push(g),
                    Some(Feldrolle::Feld(_)) | None => {}
                }
            }
            if let ([einziges], false) = (offen_felder.as_slice(), mit_lauf) {
                fest.insert(*einziges);
            }
        }
        if fest.len() == vorher {
            return fest;
        }
    }
}

/// Das zeitliche Modell: Jede Laufgröße aus `offen` läuft von `Time.start` bis
/// `Time.end`. Ist einer der Namen schon vergeben, bleibt die Laufgröße ohne Spanne; der
/// Löser meldet das dann.
fn zeitlich(modell: &Modell, offen: &[LaufId]) -> Modell {
    let mut bauer = ModellBauer {
        modell: modell.clone(),
        ..ModellBauer::default()
    };
    bauer.modell.zeit = None;
    let fest = feste_verlaeufe(modell, offen);
    if !fest.is_empty() {
        for block in bauer.modell.bloecke.werte_mut() {
            for formel in formeln_mut(&mut block.inhalt) {
                der_null(formel, &fest);
            }
        }
    }
    for &l in offen {
        let Some(groesse) = bauer
            .modell
            .laeufe
            .lauf(l)
            .and_then(|lauf| bauer.modell.groessen.get(lauf.groesse()))
        else {
            continue;
        };
        let (name, einheit) = (groesse.name.clone(), groesse.einheit.clone());
        let [start, ende] = [false, true].map(|e| {
            bauer
                .groesse_anlegen(
                    Groesse::neu(grenzname(&name, e), einheit.clone()).mit_bereich(Bereich::frei()),
                    None,
                )
                .ok()
        });
        let (Some(start), Some(ende)) = (start, ende) else {
            continue;
        };
        let groessen = &bauer.modell.groessen;
        let einheit_von = |g: GroesseId| groessen.get(g).and_then(Groesse::gelesene_einheit);
        let [mut von, mut bis] = [start, ende].map(Ausdruck::Groesse);
        for grenze in [&mut von, &mut bis] {
            crate::einheit::in_si(grenze, &einheit_von, &|_| None);
        }
        let texte = [grenzname(&name, false), grenzname(&name, true)];
        if let Some(lauf) = bauer.modell.laeufe.lauf_mut(l) {
            lauf.setze_spanne(Laufspanne::neu(von, bis, texte));
        }
    }
    let mut z = bauer.modell;
    z.feldsystem = Feldsystem::neu(&z.laeufe, &z.groessen, &z.bloecke);
    z
}

/// Die Spanne einer geteilten Laufgröße in einer Frage: `span Time = 0..t_end`.
///
/// Gilt im [`Modell::zeitlich`]: Die Grenzen sind dort die Größen `Time.start` und
/// `Time.end`. Eine Zahl mit Einheit wird ihr Wert ([`Zeitspanne::werte`]), eine Formel
/// ein Zusatzblock `Time.end = t_end` ([`Zeitspanne::zusatzbloecke`]); so darf die Formel
/// gesuchte Größen nennen.
#[derive(Debug, Clone, PartialEq)]
pub struct Zeitspanne {
    lauf: GroesseId,
    texte: [String; 2],
    werte: Vec<(GroesseId, f64)>,
    zusatz: Vec<Zusatzblock>,
}

impl Zeitspanne {
    /// Liest die Spanne `von..bis` der geteilten Laufgröße `lauf` gegen das gelesene
    /// Modell (oder sein zeitliches).
    ///
    /// # Errors
    /// [`Spannenfehler`]: keine geteilte Laufgröße ohne Spanne, Grenze unlesbar.
    pub fn lies(modell: &Modell, lauf: &str, von: &str, bis: &str) -> Result<Self, Spannenfehler> {
        let zeitlich = modell.zeitlich();
        let keine = || Spannenfehler::KeineGeteilte {
            name: lauf.to_owned(),
        };
        let id = zeitlich.groesse_id(lauf).ok_or_else(keine)?;
        let Some(Feldrolle::Laufgroesse(l)) = zeitlich.laeufe.rolle(id) else {
            return Err(keine());
        };
        let geteilt = modell
            .laeufe
            .rolle(id)
            .and_then(|r| modell.laeufe.lauf(r.lauf()))
            .is_some_and(crate::feld::Lauf::ohne_spanne);
        let spanne = zeitlich
            .laeufe
            .lauf(l)
            .filter(|_| geteilt)
            .and_then(crate::feld::Lauf::spanne)
            .ok_or_else(keine)?;
        let name = zeitlich.name(id).unwrap_or(lauf).to_owned();
        let mut werte = Vec::new();
        let mut zusatz = Vec::new();
        for ((grenze, text), ende) in [spanne.von(), spanne.bis()]
            .into_iter()
            .zip([von, bis])
            .zip([false, true])
        {
            let text = text.trim();
            let Some(g) = grenze.groessen().first().copied() else {
                return Err(keine());
            };
            let Some(groesse) = zeitlich.groesse(g) else {
                return Err(keine());
            };
            match wertangabe::lies_wert(text, groesse) {
                Ok(wert) => werte.push((g, wert)),
                Err(Wertfehler::KeineZahl { .. }) => {
                    let grenzname = grenzname(&name, ende);
                    let block =
                        Zusatzblock::lies(zeitlich, &format!("{grenzname}: {grenzname} = {text}"))
                            .map_err(|fehler| Spannenfehler::Formel {
                                text: text.to_owned(),
                                fehler: Box::new(fehler),
                            })?;
                    zusatz.push(block);
                }
                Err(fehler) => {
                    return Err(Spannenfehler::Wert {
                        text: text.to_owned(),
                        fehler: Box::new(fehler),
                    });
                }
            }
        }
        Ok(Self {
            lauf: id,
            texte: [von.trim().to_owned(), bis.trim().to_owned()],
            werte,
            zusatz,
        })
    }

    /// Die geteilte Laufgröße.
    #[must_use]
    pub fn lauf(&self) -> GroesseId {
        self.lauf
    }

    /// Die Grenzen, wie sie dastehen.
    #[must_use]
    pub fn texte(&self) -> [&str; 2] {
        [&self.texte[0], &self.texte[1]]
    }

    /// Grenzen mit Zahl: die Größe `Time.start` oder `Time.end` mit ihrem Wert in ihrer
    /// Einheit. Die Frage nennt sie bekannt.
    #[must_use]
    pub fn werte(&self) -> &[(GroesseId, f64)] {
        &self.werte
    }

    /// Grenzen mit Formel als Zusatzblock `Time.end = t_end`.
    #[must_use]
    pub fn zusatzbloecke(&self) -> &[Zusatzblock] {
        &self.zusatz
    }
}

/// Warum eine Zeile `span` nicht gilt.
#[derive(Debug, Clone, PartialEq)]
pub enum Spannenfehler {
    /// Der Name ist keine geteilte Laufgröße ohne Spanne.
    KeineGeteilte {
        /// Der Name, wie er dasteht.
        name: String,
    },
    /// Eine Grenze ist eine Zahl mit falscher oder fehlender Einheit.
    Wert {
        /// Die Grenze.
        text: String,
        /// Was nicht passt.
        fehler: Box<Wertfehler>,
    },
    /// Eine Grenze ist eine Formel, die sich nicht lesen lässt.
    Formel {
        /// Die Grenze.
        text: String,
        /// Was nicht passt.
        fehler: Box<ZusatzFehler>,
    },
}

impl fmt::Display for Spannenfehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeineGeteilte { name } => schreibe!(
                f,
                "`span {name}`: \"{name}\" ist keine geteilte Laufgröße; `span` gilt für eine \
                 `domain` ohne Spanne wie `domain Time [s]` (eine eigene Laufgröße hat ihre \
                 Spanne im Modell)",
                "`span {name}`: \"{name}\" is no shared domain; `span` is for a `domain` \
                 without span like `domain Time [s]` (an own domain has its span in the model)"
            ),
            Self::Wert { text, fehler } => schreibe!(
                f,
                "Grenze \"{text}\" der Spanne: {fehler}",
                "bound \"{text}\" of the span: {fehler}"
            ),
            Self::Formel { text, fehler } => schreibe!(
                f,
                "Grenze \"{text}\" der Spanne: {fehler}",
                "bound \"{text}\" of the span: {fehler}"
            ),
        }
    }
}

impl Error for Spannenfehler {}
