//! Antwort ohne Zahl (Meilenstein 13): was eine Frage sagt, wenn im Ausschnitt eine Waage
//! oder eine Abhängigkeit liegt.
//!
//! Eine solche Frage hat keine Lösung, aber auch keinen Fehler. Die [`Fruehantwort`] gibt
//! je gesuchter Größe entweder eine Zahl, wenn ihr Weg ohne Block unterhalb von Stärke
//! auskommt ([`Fruehergebnis::MitZahl`]), oder je bekannter Größe eine [`Tendenz`]
//! ([`Fruehergebnis::OhneZahl`]). Grundsatz: Eine Antwort ist nie genauer als ihr
//! schwächster Block, und sie sagt das.
//!
//! **Wege** folgen der Zuordnung der Struktur: Ein Block bestimmt seine zugeordnete Größe
//! aus seinen anderen. Jede solche Kante hat ein Vorzeichen:
//! - Waage aus ihren Seiten: verschiedene Seiten gleichläufig, dieselbe Seite gegenläufig;
//! - Stärke aus den Vorzeichen der Exponenten;
//! - Verlauf aus der Ableitung am Punkt der Frage ([`crate::Frage::mit_bezug`]), nur wenn
//!   der Punkt alle Größen des Blocks belegt, sonst offen;
//! - Abhängigkeit: offen.
//!
//! Die Wege werden nicht aufgezählt. Je bekannter Größe läuft ein Durchgang in Reihenfolge
//! der Teile und führt je Größe die Vorzeichen der Wege dorthin zusammen (steigend,
//! fallend, offen); je gesuchter Größe ein Durchgang rückwärts. Der Aufwand ist linear im
//! Ausschnitt je bekannter und je gesuchter Größe. Ein Teil mit mehreren Blöcken (Schleife)
//! ist offen mit allen seinen Blöcken, außer alle sind Verlauf oder Stärke und am Punkt
//! auswertbar; dann geben die Ableitungen am Punkt, linear gelöst, die Vorzeichen. Eine
//! Stärke hat am Punkt die Ableitung `e_i / x_i` wie eine Formel.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use crate::antwort::{Antwort, Ergebnis, Nachweis};
use crate::fall::Faelle;
use crate::id::GroesseId;
use crate::kennlinie::Kennlinie;
use crate::modell::{Inhalt, Punkt, StaerkePort, Wissensform};
use crate::rechnen::{Belegung, Loesung, Ort, RechenFehler, loese_linear};
use crate::struktur::{GepruefteFrage, Seiten};
use crate::zusatz::{Blockkennung, Zusatzinhalt};

/// Richtung, in die eine gesuchte Größe einer bekannten folgt, ohne Zahl.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tendenz {
    /// Alle Wege steigen: Wächst die bekannte Größe, wächst die gesuchte.
    Steigt,
    /// Alle Wege fallen.
    Faellt,
    /// Es gibt Wege beider Vorzeichen: die Waage ohne Zahlen. Welcher überwiegt, sagt erst
    /// eine Stärke.
    Gegenlaeufig {
        /// Blöcke auf einem steigenden Weg, in Lösungsreihenfolge.
        steigend: Vec<Blockkennung>,
        /// Blöcke auf einem fallenden Weg, in Lösungsreihenfolge.
        fallend: Vec<Blockkennung>,
    },
    /// Ein Weg führt über eine Abhängigkeit, einen Verlauf, der am Punkt nicht auswertbar
    /// ist, oder eine Schleife, die nicht aufgelöst wird.
    Offen {
        /// Genau diese Blöcke, in Lösungsreihenfolge.
        wegen: Vec<Blockkennung>,
    },
    /// Die Struktur hat keinen Weg von der bekannten zur gesuchten Größe.
    KeinEinfluss,
}

/// Eine gesuchte Größe ohne Zahl.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OhneZahl {
    gesucht: GroesseId,
    wegen: Vec<Blockkennung>,
    tendenzen: Vec<(GroesseId, Tendenz)>,
}

impl OhneZahl {
    /// Die gesuchte Größe.
    #[must_use]
    pub fn gesucht(&self) -> GroesseId {
        self.gesucht
    }

    /// Warum sie keine Zahl hat: die Blöcke unterhalb von Stärke auf ihrem Weg, in
    /// Lösungsreihenfolge.
    #[must_use]
    pub fn wegen(&self) -> &[Blockkennung] {
        &self.wegen
    }

    /// Tendenz je bekannter Größe der Frage, in deren Reihenfolge; ohne Weg
    /// [`Tendenz::KeinEinfluss`].
    #[must_use]
    pub fn tendenzen(&self) -> &[(GroesseId, Tendenz)] {
        &self.tendenzen
    }

    /// Tendenz einer bestimmten bekannten Größe.
    #[must_use]
    pub fn tendenz(&self, bekannt: GroesseId) -> Option<&Tendenz> {
        self.tendenzen
            .iter()
            .find(|(g, _)| *g == bekannt)
            .map(|(_, t)| t)
    }
}

/// Ergebnis einer gesuchten Größe in der frühen Auslegung.
#[derive(Debug, Clone, PartialEq)]
pub enum Fruehergebnis {
    /// Der Weg kommt ohne Block unterhalb von Stärke aus: eine Zahl mit Kennzeichnung,
    /// wie in der [`Antwort`].
    MitZahl(Ergebnis),
    /// Ein Block unterhalb von Stärke liegt auf dem Weg.
    OhneZahl(OhneZahl),
}

impl Fruehergebnis {
    /// Die gesuchte Größe.
    #[must_use]
    pub fn gesucht(&self) -> GroesseId {
        match self {
            Self::MitZahl(e) => e.gesucht(),
            Self::OhneZahl(o) => o.gesucht,
        }
    }
}

/// Ob ein Nachweis eine Bewertung bekommt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Nachweisteilung {
    /// Sein Weg kommt ohne Block unterhalb von Stärke aus: Er gehört zur Teilfrage und wird
    /// gewöhnlich bewertet.
    Bewertbar,
    /// Auf seinem Weg liegen Blöcke unterhalb von Stärke.
    NichtBewertbar {
        /// Genau diese Blöcke, in Lösungsreihenfolge.
        wegen: Vec<Blockkennung>,
    },
}

/// Die Teilung einer Frage in das, was eine Zahl bekommt, und das, was keine bekommt: je
/// gesuchter Größe und je Nachweis nach den Blöcken unterhalb von Stärke auf ihrem Weg.
/// Die eine Stelle dieser Teilung; die Teilfrage dazu gibt
/// [`GepruefteFrage::teilfrage`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Teilung {
    mit_zahl: Vec<GroesseId>,
    ohne_zahl: Vec<(GroesseId, Vec<Blockkennung>)>,
    nachweise: Vec<(Blockkennung, Nachweisteilung)>,
    schwach_im_ausschnitt: bool,
}

impl Teilung {
    /// Die gesuchten Größen mit Zahl, in der Reihenfolge der Frage.
    #[must_use]
    pub fn mit_zahl(&self) -> &[GroesseId] {
        &self.mit_zahl
    }

    /// Die gesuchten Größen ohne Zahl mit den Blöcken unterhalb von Stärke auf ihrem Weg,
    /// in der Reihenfolge der Frage.
    #[must_use]
    pub fn ohne_zahl(&self) -> &[(GroesseId, Vec<Blockkennung>)] {
        &self.ohne_zahl
    }

    /// Je Nachweis der Frage, in ihrer Reihenfolge, ob er bewertbar ist.
    #[must_use]
    pub fn nachweise(&self) -> &[(Blockkennung, Nachweisteilung)] {
        &self.nachweise
    }

    /// Die bewertbaren Nachweise.
    pub fn bewertbar(&self) -> impl Iterator<Item = Blockkennung> + '_ {
        self.nachweise
            .iter()
            .filter(|(_, t)| *t == Nachweisteilung::Bewertbar)
            .map(|(b, _)| *b)
    }

    /// Ob die Teilfrage etwas zu lösen hat (eine Größe mit Zahl oder ein bewertbarer
    /// Nachweis).
    #[must_use]
    pub fn hat_teilfrage(&self) -> bool {
        !self.mit_zahl.is_empty() || self.bewertbar().next().is_some()
    }
}

impl GepruefteFrage<'_> {
    fn ist_schwach(&self, block: Blockkennung) -> bool {
        self.wissensform(block)
            .is_some_and(|f| f < Wissensform::Staerke)
    }

    /// Teilt die gesuchten Größen und Nachweise nach den Blöcken unterhalb von Stärke auf
    /// ihrem Weg. Linear im Ausschnitt je gesuchter Größe und je Nachweis.
    ///
    /// # Errors
    /// [`RechenFehler::intern()`], wenn die Frage in sich nicht stimmt (kommt nicht vor).
    pub fn teilung(&self) -> Result<Teilung, RechenFehler> {
        let schwach_auf = |ziele: &[GroesseId]| -> Result<Vec<Blockkennung>, RechenFehler> {
            Ok(self
                .bloecke_auf_den_wegen(ziele)
                .ok_or(RechenFehler::intern())?
                .into_iter()
                .filter(|&b| self.ist_schwach(b))
                .collect())
        };
        let schwach_im_ausschnitt = self
            .teile()
            .iter()
            .flat_map(crate::Teil::bloecke)
            .any(|b| self.ist_schwach(b));
        let mut mit_zahl = Vec::new();
        let mut ohne_zahl = Vec::new();
        let mut nachweise = Vec::new();
        for &g in self.gesucht() {
            let wegen = if schwach_im_ausschnitt {
                schwach_auf(&[g])?
            } else {
                Vec::new()
            };
            if wegen.is_empty() {
                mit_zahl.push(g);
            } else {
                ohne_zahl.push((g, wegen));
            }
        }
        for &block in self.nachweise() {
            let (_, unbekannt) = self.nachweisports(block).ok_or(RechenFehler::intern())?;
            let wegen = if schwach_im_ausschnitt {
                schwach_auf(&unbekannt)?
            } else {
                Vec::new()
            };
            let teilung = if wegen.is_empty() {
                Nachweisteilung::Bewertbar
            } else {
                Nachweisteilung::NichtBewertbar { wegen }
            };
            nachweise.push((block, teilung));
        }
        Ok(Teilung {
            mit_zahl,
            ohne_zahl,
            nachweise,
            schwach_im_ausschnitt,
        })
    }

    /// Die Teilfrage der Größen mit Zahl und der bewertbaren Nachweise einer `teilung`
    /// dieser Frage. Ohne Block unterhalb von Stärke im Ausschnitt ist sie die Frage selbst
    /// (geliehen, ohne Kopie); `None`, wenn sie nichts zu lösen hat.
    ///
    /// # Errors
    /// [`RechenFehler::intern()`], wenn die Teilung nicht zu dieser Frage gehört.
    pub fn teilfrage(&self, teilung: &Teilung) -> Result<Option<Cow<'_, Self>>, RechenFehler> {
        if !teilung.hat_teilfrage() {
            return Ok(None);
        }
        if !teilung.schwach_im_ausschnitt {
            return Ok(Some(Cow::Borrowed(self)));
        }
        let nachweise: Vec<Blockkennung> = teilung.bewertbar().collect();
        self.eingeschraenkt(&teilung.mit_zahl, &nachweise)
            .map(|f| Some(Cow::Owned(f)))
            .ok_or(RechenFehler::intern())
    }
}

/// Antwort einer Frage, in deren Ausschnitt Blöcke jeder Wissensform liegen dürfen.
#[derive(Debug, Clone, PartialEq)]
pub struct Fruehantwort {
    ergebnisse: Vec<Fruehergebnis>,
    nachweise: Vec<Nachweis>,
    nicht_bewertbar: Vec<(Blockkennung, Vec<Blockkennung>)>,
    heben: Vec<Blockkennung>,
    bezug: Option<String>,
}

impl Fruehantwort {
    /// Bildet die Antwort. Gesuchte Größen und Nachweise, deren Weg ohne Block unterhalb
    /// von Stärke auskommt, werden an `belegung` gelöst (einmal, über
    /// [`GepruefteFrage::teilfrage`]); die anderen Größen bekommen Tendenzen, die anderen
    /// Nachweise heißen nicht bewertbar. Wer aus derselben Lösung auch Rechengang oder
    /// Verlauf bildet, löst selbst und nimmt [`Fruehantwort::aus_loesung`].
    ///
    /// # Errors
    /// [`RechenFehler`] aus dem Lösen der Teilfrage, wie bei [`Ort::loese`].
    pub fn aus(frage: &GepruefteFrage<'_>, belegung: &Belegung) -> Result<Self, RechenFehler> {
        let teilung = frage.teilung()?;
        match frage.teilfrage(&teilung)? {
            Some(teilfrage) => {
                let loesung = Ort::neu(&teilfrage, belegung)?.loese()?;
                Self::aus_loesung(frage, &teilung, Some(&loesung))
            }
            None => Self::aus_loesung(frage, &teilung, None),
        }
    }

    /// Bildet die Antwort aus der Lösung der Teilfrage (`None`, wenn sie nichts zu lösen
    /// hat), ohne selbst zu lösen.
    ///
    /// # Errors
    /// [`RechenFehler::intern()`], wenn die Lösung nicht zur Teilfrage der `teilung` gehört.
    pub fn aus_loesung(
        frage: &GepruefteFrage<'_>,
        teilung: &Teilung,
        loesung: Option<&Loesung<'_, '_>>,
    ) -> Result<Self, RechenFehler> {
        let mut zahlen: HashMap<GroesseId, Ergebnis> = HashMap::new();
        let mut nachweise = Vec::new();
        let mut bezug = None;
        if let Some(loesung) = loesung {
            let antwort = Antwort::aus(loesung).map_err(|_| RechenFehler::intern())?;
            bezug = antwort.bezug().map(str::to_owned);
            for e in antwort.ergebnisse() {
                zahlen.insert(e.gesucht(), e.clone());
            }
            nachweise = antwort.nachweise().to_vec();
        } else if teilung.hat_teilfrage() {
            return Err(RechenFehler::intern());
        }
        let mut tendenzen_von: HashMap<GroesseId, OhneZahl> = HashMap::new();
        if !teilung.ohne_zahl.is_empty() {
            let netz = Netz::aus(frage);
            let bekannt = frage.bekannt();
            let vorwaerts: Vec<Vec<u8>> = bekannt.iter().map(|&x| netz.vorwaerts(x)).collect();
            for (z, wegen) in &teilung.ohne_zahl {
                let rueckwaerts = netz.rueckwaerts(*z);
                let tendenzen = bekannt
                    .iter()
                    .zip(&vorwaerts)
                    .map(|(&x, vor)| (x, netz.tendenz(vor, &rueckwaerts, *z)))
                    .collect();
                tendenzen_von.insert(
                    *z,
                    OhneZahl {
                        gesucht: *z,
                        wegen: wegen.clone(),
                        tendenzen,
                    },
                );
            }
        }
        let ergebnisse = frage
            .gesucht()
            .iter()
            .map(|g| {
                zahlen
                    .remove(g)
                    .map(Fruehergebnis::MitZahl)
                    .or_else(|| tendenzen_von.remove(g).map(Fruehergebnis::OhneZahl))
                    .ok_or(RechenFehler::intern())
            })
            .collect::<Result<_, _>>()?;
        let nicht_bewertbar = teilung
            .nachweise
            .iter()
            .filter_map(|(b, t)| match t {
                Nachweisteilung::Bewertbar => None,
                Nachweisteilung::NichtBewertbar { wegen } => Some((*b, wegen.clone())),
            })
            .collect();
        let heben = frage
            .teile()
            .iter()
            .flat_map(crate::Teil::bloecke)
            .filter(|&b| frage.ist_schwach(b))
            .collect();
        Ok(Self {
            ergebnisse,
            nachweise,
            nicht_bewertbar,
            heben,
            bezug,
        })
    }

    /// Die bewertbaren Nachweise mit ihrer Bewertung, wie in der [`Antwort`], in der
    /// Reihenfolge der Frage.
    #[must_use]
    pub fn nachweise(&self) -> &[Nachweis] {
        &self.nachweise
    }

    /// Die Nachweise, die nicht bewertbar sind, mit den Blöcken unterhalb von Stärke auf
    /// ihrem Weg.
    #[must_use]
    pub fn nicht_bewertbar(&self) -> &[(Blockkennung, Vec<Blockkennung>)] {
        &self.nicht_bewertbar
    }

    /// Ergebnis je gesuchter Größe, in der Reihenfolge der Frage.
    #[must_use]
    pub fn ergebnisse(&self) -> &[Fruehergebnis] {
        &self.ergebnisse
    }

    /// Ergebnis einer bestimmten gesuchten Größe.
    #[must_use]
    pub fn ergebnis(&self, gesucht: GroesseId) -> Option<&Fruehergebnis> {
        self.ergebnisse.iter().find(|e| e.gesucht() == gesucht)
    }

    /// Heben: die kleinste Menge von Blöcken, die mindestens Stärke sein müssten, damit
    /// jede gesuchte Größe eine Zahl bekommt. Alle Blöcke des Ausschnitts unterhalb von
    /// Stärke, in Lösungsreihenfolge; leer, wenn alle eine Zahl haben.
    #[must_use]
    pub fn heben(&self) -> &[Blockkennung] {
        &self.heben
    }

    /// Der Punkt, um den Werte mit Zahl genähert sind, wenn einer auf einer Stärke steht.
    #[must_use]
    pub fn bezug(&self) -> Option<&str> {
        self.bezug.as_deref()
    }
}

/// Vorzeichen der Wege zu oder von einer Größe, als Bits.
const STEIGT: u8 = 1;
const FAELLT: u8 = 2;
const OFFEN: u8 = 4;

/// Wie eine Kante weitergibt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kante {
    /// Gleichläufig (`true`) oder gegenläufig.
    Zeichen(bool),
    /// Vorzeichen unbekannt.
    Offen,
}

impl Kante {
    /// Vorzeichen der Wege hinter der Kante aus denen davor.
    fn weiter(self, bits: u8) -> u8 {
        if bits == 0 {
            return 0;
        }
        match self {
            Self::Offen => OFFEN,
            Self::Zeichen(true) => bits,
            Self::Zeichen(false) => {
                (bits & OFFEN)
                    | if bits & STEIGT != 0 { FAELLT } else { 0 }
                    | if bits & FAELLT != 0 { STEIGT } else { 0 }
            }
        }
    }
}

/// Eine Kante von einer Größe zu einer Größe, die ein Teil bestimmt.
#[derive(Debug, Clone, Copy)]
struct Verbindung {
    von: usize,
    nach: usize,
    kante: Kante,
    teil: usize,
}

/// Die Kanten des Ausschnitts in Reihenfolge der Teile.
struct Netz<'f> {
    frage: &'f GepruefteFrage<'f>,
    index: HashMap<GroesseId, usize>,
    verbindungen: Vec<Verbindung>,
}

impl<'f> Netz<'f> {
    fn aus(frage: &'f GepruefteFrage<'f>) -> Self {
        let index: HashMap<GroesseId, usize> = frage
            .groessen_im_ausschnitt()
            .enumerate()
            .map(|(i, g)| (g, i))
            .collect();
        let am_punkt = |g: GroesseId| punktwert(frage.bezug(), g);
        let mut verbindungen = Vec::new();
        for (t, teil) in frage.teile().iter().enumerate() {
            let eigene: Vec<GroesseId> = teil.groessen().collect();
            let mut eingaenge: Vec<GroesseId> = Vec::new();
            for block in teil.bloecke() {
                for g in frage.ports(block) {
                    if !eigene.contains(&g) && !eingaenge.contains(&g) {
                        eingaenge.push(g);
                    }
                }
            }
            let kanten: Vec<(GroesseId, GroesseId, Option<Kante>)> = match teil.paare() {
                [(block, o)] => eingaenge
                    .iter()
                    .map(|&p| (p, *o, vorzeichen(frage, *block, p, *o, &am_punkt)))
                    .collect(),
                paare => schleife(frage, paare, &eingaenge, &am_punkt),
            };
            for (p, o, kante) in kanten {
                if let (Some(kante), Some(&von), Some(&nach)) =
                    (kante, index.get(&p), index.get(&o))
                {
                    verbindungen.push(Verbindung {
                        von,
                        nach,
                        kante,
                        teil: t,
                    });
                }
            }
        }
        Self {
            frage,
            index,
            verbindungen,
        }
    }

    /// Vorzeichen der Wege von `x` zu jeder Größe.
    fn vorwaerts(&self, x: GroesseId) -> Vec<u8> {
        let mut bits = vec![0_u8; self.index.len()];
        if let Some(b) = self.index.get(&x).and_then(|&i| bits.get_mut(i)) {
            *b = STEIGT;
        }
        for v in &self.verbindungen {
            let neu = v.kante.weiter(bits.get(v.von).copied().unwrap_or(0));
            if let Some(b) = bits.get_mut(v.nach) {
                *b |= neu;
            }
        }
        bits
    }

    /// Vorzeichen der Wege von jeder Größe zu `z`.
    fn rueckwaerts(&self, z: GroesseId) -> Vec<u8> {
        let mut bits = vec![0_u8; self.index.len()];
        if let Some(b) = self.index.get(&z).and_then(|&i| bits.get_mut(i)) {
            *b = STEIGT;
        }
        for v in self.verbindungen.iter().rev() {
            let neu = v.kante.weiter(bits.get(v.nach).copied().unwrap_or(0));
            if let Some(b) = bits.get_mut(v.von) {
                *b |= neu;
            }
        }
        bits
    }

    /// Tendenz von `z` aus den Vorzeichen vorwärts von einer bekannten Größe und rückwärts
    /// von `z`.
    fn tendenz(&self, vor: &[u8], rueck: &[u8], z: GroesseId) -> Tendenz {
        let am_ziel = self
            .index
            .get(&z)
            .and_then(|&i| vor.get(i))
            .copied()
            .unwrap_or(0);
        let bits = |v: &[u8], i: usize| v.get(i).copied().unwrap_or(0);
        if am_ziel & OFFEN != 0 {
            let wegen = self.bloecke(|v| {
                v.kante == Kante::Offen && bits(vor, v.von) != 0 && bits(rueck, v.nach) != 0
            });
            return Tendenz::Offen { wegen };
        }
        match (am_ziel & STEIGT != 0, am_ziel & FAELLT != 0) {
            (true, true) => {
                // Vorzeichen eines ganzen Wegs über die Kante: davor, Kante, danach.
                let ueber = |v: &Verbindung| {
                    Kante::Zeichen(true).weiter(bits(rueck, v.nach)) & (STEIGT | FAELLT)
                };
                let wege = |v: &Verbindung, gesucht: u8| {
                    let davor = v.kante.weiter(bits(vor, v.von) & (STEIGT | FAELLT));
                    let danach = ueber(v);
                    let steigt = (davor & STEIGT != 0 && danach & STEIGT != 0)
                        || (davor & FAELLT != 0 && danach & FAELLT != 0);
                    let faellt = (davor & STEIGT != 0 && danach & FAELLT != 0)
                        || (davor & FAELLT != 0 && danach & STEIGT != 0);
                    match gesucht {
                        STEIGT => steigt,
                        _ => faellt,
                    }
                };
                Tendenz::Gegenlaeufig {
                    steigend: self.bloecke(|v| wege(v, STEIGT)),
                    fallend: self.bloecke(|v| wege(v, FAELLT)),
                }
            }
            (true, false) => Tendenz::Steigt,
            (false, true) => Tendenz::Faellt,
            (false, false) => Tendenz::KeinEinfluss,
        }
    }

    /// Die Blöcke der Teile mit einer Kante, für die `choice` gilt, ohne Doppelte, in
    /// Lösungsreihenfolge.
    fn bloecke(&self, auswahl: impl Fn(&Verbindung) -> bool) -> Vec<Blockkennung> {
        let mut gesehen = HashSet::new();
        let mut bloecke = Vec::new();
        for v in self.verbindungen.iter().filter(|v| auswahl(v)) {
            if gesehen.insert(v.teil) {
                bloecke.extend(
                    self.frage
                        .teile()
                        .get(v.teil)
                        .into_iter()
                        .flat_map(crate::Teil::bloecke),
                );
            }
        }
        bloecke
    }
}

/// Wert einer Größe am Punkt, falls er sie belegt.
fn punktwert(punkt: Option<&Punkt>, g: GroesseId) -> Option<f64> {
    punkt?
        .werte()
        .iter()
        .find(|(h, _)| *h == g)
        .map(|(_, w)| *w)
}

/// Was ein Block über seine Richtungen weiß.
enum Wissen<'a> {
    Abhaengigkeit,
    /// Die linke Seite einer Waage; was nicht links steht, steht rechts.
    Richtung(&'a [GroesseId]),
    Staerke(&'a [StaerkePort]),
    Verlauf,
}

fn wissen<'a>(frage: &'a GepruefteFrage<'_>, block: Blockkennung) -> Option<Wissen<'a>> {
    Some(match block {
        Blockkennung::Modell(b) => match frage.modell().block(b)?.inhalt() {
            Inhalt::Abhaengigkeit { .. } => Wissen::Abhaengigkeit,
            Inhalt::Richtung { links, .. } => Wissen::Richtung(links),
            Inhalt::Staerke { ports } => Wissen::Staerke(ports),
            Inhalt::Gleichung { .. }
            | Inhalt::Ungleichung { .. }
            | Inhalt::Faelle(_)
            | Inhalt::Kennlinie(_)
            | Inhalt::Katalogspalte { .. } => Wissen::Verlauf,
        },
        Blockkennung::Zusatz(z) => match frage.zusatzbloecke().get(z)?.inhalt() {
            Zusatzinhalt::Abhaengigkeit { .. } => Wissen::Abhaengigkeit,
            Zusatzinhalt::Richtung { links, .. } => Wissen::Richtung(links),
            Zusatzinhalt::Staerke { ports } => Wissen::Staerke(ports),
            Zusatzinhalt::Gleichung { .. }
            | Zusatzinhalt::Ungleichung { .. }
            | Zusatzinhalt::Faelle(_)
            | Zusatzinhalt::Kennlinie(_) => Wissen::Verlauf,
        },
    })
}

/// Vorzeichen von `d o / d p` über einen Block, der `o` bestimmt. `None`, wenn `p` am Punkt
/// nicht wirkt (Exponent oder Ableitung null).
fn vorzeichen(
    frage: &GepruefteFrage<'_>,
    block: Blockkennung,
    ein: GroesseId,
    aus: GroesseId,
    am_punkt: &dyn Fn(GroesseId) -> Option<f64>,
) -> Option<Kante> {
    let Some(wissen) = wissen(frage, block) else {
        return Some(Kante::Offen);
    };
    let zeichen = |nach_ein: f64, nach_aus: f64| {
        // d aus / d ein = -(dF/d ein) / (dF/d aus).
        if !(nach_ein.is_finite() && nach_aus.is_finite()) || nach_aus == 0.0 {
            Some(Kante::Offen)
        } else if nach_ein == 0.0 {
            None
        } else {
            Some(Kante::Zeichen((nach_ein > 0.0) != (nach_aus > 0.0)))
        }
    };
    match wissen {
        Wissen::Abhaengigkeit => Some(Kante::Offen),
        Wissen::Richtung(links) => {
            Some(Kante::Zeichen(links.contains(&ein) != links.contains(&aus)))
        }
        Wissen::Staerke(ports) => {
            let exponent = |g: GroesseId| ports.iter().find(|q| q.groesse == g).map(|q| q.exponent);
            match (exponent(ein), exponent(aus)) {
                (Some(e_ein), Some(e_aus)) => zeichen(e_ein, e_aus),
                _ => Some(Kante::Offen),
            }
        }
        Wissen::Verlauf => match ableitungen(frage, block, &[ein, aus], am_punkt) {
            Some(werte) => match werte.as_slice() {
                [nach_ein, nach_aus] => zeichen(*nach_ein, *nach_aus),
                _ => Some(Kante::Offen),
            },
            None => Some(Kante::Offen),
        },
    }
}

/// Ableitungen von `links - rechts` eines Verlaufs-Blocks nach `nach`, am Punkt der Frage.
/// `None`, wenn der Punkt eine Größe des Blocks nicht belegt oder der Block dort keine
/// Gleichung hat (kein Fall trifft zu, außerhalb der Kennlinie).
fn ableitungen(
    frage: &GepruefteFrage<'_>,
    block: Blockkennung,
    nach: &[GroesseId],
    am_punkt: &dyn Fn(GroesseId) -> Option<f64>,
) -> Option<Vec<f64>> {
    if frage.ports(block).iter().any(|&g| am_punkt(g).is_none()) {
        return None;
    }
    let gleichung = |links: &crate::Ausdruck, rechts: &crate::Ausdruck| {
        nach.iter()
            .map(|&g| {
                let d =
                    links.ableitung(g).wert(&am_punkt)? - rechts.ableitung(g).wert(&am_punkt)?;
                d.is_finite().then_some(d)
            })
            .collect::<Option<Vec<f64>>>()
    };
    match frage.seiten(block)? {
        Seiten::Gleichung(links, rechts) => gleichung(links, rechts),
        Seiten::Faelle(faelle) => {
            let fall = aktiver_fall(frage, faelle, am_punkt)?;
            gleichung(fall.links(), fall.rechts())
        }
        Seiten::Kennlinie(kennlinie) => kennlinie_ableitungen(kennlinie, nach, am_punkt),
        // Σ e_i ln x_i = const: Ableitung e_i / x_i am Punkt.
        Seiten::Staerke(ports) => nach
            .iter()
            .map(|&g| {
                let e = ports
                    .iter()
                    .find(|p| p.groesse == g)
                    .map_or(0.0, |p| p.exponent);
                let d = e / am_punkt(g)?;
                d.is_finite().then_some(d)
            })
            .collect(),
        // groesse = Wert der Zeile: Ableitung 1 nach der Spalte, sonst 0.
        Seiten::Katalogspalte { groesse, .. } => Some(
            nach.iter()
                .map(|&g| if g == groesse { 1.0 } else { 0.0 })
                .collect(),
        ),
        Seiten::Ungleichung(..) | Seiten::Keine => None,
    }
}

/// Der Fall, der am Punkt der Frage gilt, mit dessen Werten und Wahlen.
fn aktiver_fall<'a>(
    frage: &GepruefteFrage<'_>,
    faelle: &'a Faelle,
    am_punkt: &dyn Fn(GroesseId) -> Option<f64>,
) -> Option<&'a crate::Fall> {
    let wahl = |a| frage.bezug()?.wahl(a);
    faelle.fall(faelle.aktiv(&am_punkt, &wahl)??)
}

fn kennlinie_ableitungen(
    kennlinie: &Kennlinie,
    nach: &[GroesseId],
    am_punkt: &dyn Fn(GroesseId) -> Option<f64>,
) -> Option<Vec<f64>> {
    let steigung = kennlinie.steigung(kennlinie.segment(am_punkt(kennlinie.x())?)?)?;
    Some(
        nach.iter()
            .map(|&g| {
                if g == kennlinie.y() {
                    1.0
                } else if g == kennlinie.x() {
                    -steigung
                } else {
                    0.0
                }
            })
            .collect(),
    )
}

/// Kanten eines Teils mit mehreren Blöcken: aus den Ableitungen am Punkt linear gelöst,
/// wenn alle Blöcke Verlauf oder Stärke und dort auswertbar sind, sonst offen.
fn schleife(
    frage: &GepruefteFrage<'_>,
    paare: &[(Blockkennung, GroesseId)],
    eingaenge: &[GroesseId],
    am_punkt: &dyn Fn(GroesseId) -> Option<f64>,
) -> Vec<(GroesseId, GroesseId, Option<Kante>)> {
    let offen = || {
        eingaenge
            .iter()
            .flat_map(|&p| paare.iter().map(move |&(_, o)| (p, o, Some(Kante::Offen))))
            .collect()
    };
    let Some(empfindlich) = schleife_geloest(frage, paare, eingaenge, am_punkt) else {
        return offen();
    };
    let groesste = empfindlich
        .iter()
        .flatten()
        .fold(0.0_f64, |m, s| m.max(s.abs()));
    let mut kanten = Vec::new();
    for (k, &p) in eingaenge.iter().enumerate() {
        for (j, &(_, o)) in paare.iter().enumerate() {
            let s = empfindlich.get(k).and_then(|spalte| spalte.get(j)).copied();
            let kante = match s {
                Some(s) if s.abs() <= 1e-12 * groesste => None,
                Some(s) => Some(Kante::Zeichen(s > 0.0)),
                None => Some(Kante::Offen),
            };
            kanten.push((p, o, kante));
        }
    }
    kanten
}

/// `d o_j / d p_k` je Eingang `k` (äußere Liste) und Größe des Teils `j`; `None`, wenn ein
/// Block weder Verlauf noch Stärke oder am Punkt nicht auswertbar ist oder die Ableitungen
/// singulär sind.
fn schleife_geloest(
    frage: &GepruefteFrage<'_>,
    paare: &[(Blockkennung, GroesseId)],
    eingaenge: &[GroesseId],
    am_punkt: &dyn Fn(GroesseId) -> Option<f64>,
) -> Option<Vec<Vec<f64>>> {
    let eigene: Vec<GroesseId> = paare.iter().map(|(_, g)| *g).collect();
    let mut j_eigen = Vec::with_capacity(paare.len());
    let mut j_ein = Vec::with_capacity(paare.len());
    for &(block, _) in paare {
        if !matches!(wissen(frage, block)?, Wissen::Verlauf | Wissen::Staerke(_)) {
            return None;
        }
        j_eigen.push(ableitungen(frage, block, &eigene, am_punkt)?);
        j_ein.push(ableitungen(frage, block, eingaenge, am_punkt)?);
    }
    (0..eingaenge.len())
        .map(|k| {
            let rechts: Vec<f64> = j_ein
                .iter()
                .map(|zeile| zeile.get(k).map(|d| -d))
                .collect::<Option<_>>()?;
            loese_linear(j_eigen.clone(), rechts)
        })
        .collect()
}
