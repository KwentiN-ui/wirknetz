//! Lage des Blockbilds eines Ausschnitts, mit Teilen als Kästen oder aufgeklappt.
//!
//! Jedes Element des Ausschnitts (bekannte Größe, Paar aus Block und bestimmter Größe,
//! Nachweis) liegt in seinem innersten Teil. Ein zugeklapptes Teil ist ein Kasten, ein
//! aufgeklapptes ein Rahmen, in dem sein Inhalt nach derselben Regel liegt. Auf jeder
//! Ebene stehen die Einheiten in Schichten: bekannte Größen links, jede Einheit eine
//! Schicht nach der spätesten, von der sie abhängt (in der Reihenfolge der Lösung).
//! Block und bestimmte Größe auf derselben Ebene bilden ein Paar auf einer Zeile, ein Ring
//! auf einer Ebene bekommt einen Kasten. Aufwand linear in Elementen mal Tiefe plus
//! Kanten, ohne Zufall: gleiche Frage, gleiches Bild.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use protokoll::{
    BildRolle, BlockForm, Blockbild, GRENZE_BILD, GroesseName, KATALOG_ZEILEN_BILD, Kante, Kasten,
    Knoten, KnotenArt, KnotenNr, Lage, Rahmen, TeilName, TeilPfad, pfad_aus,
};
use wirknetz_kern::{
    AuswahlId, Belegung, Blockkennung, GepruefteFrage, GroesseId, Inhalt, Modell, Struktur, TeilId,
};

/// Breite einer Spalte.
const SPALTE: f64 = 150.0;
/// Höhe einer Zeile.
const ZEILE: f64 = 44.0;
/// Rand der Zeichenfläche.
const RAND: f64 = 12.0;
/// Innenabstand eines Rahmens.
const POLSTER: f64 = 10.0;
/// Höhe der Titelzeile eines Rahmens.
const TITEL: f64 = 24.0;
/// Höhe einer Zeile der Tabelle eines Katalogs im Bild.
const KATALOG_ZEILE: f64 = 15.0;
/// Abstand zwischen Einheiten in einer Schicht.
const ABSTAND: f64 = 8.0;

/// Eine Größe oder ein Block des Ausschnitts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Element {
    Groesse(GroesseId),
    Block(Blockkennung),
    /// Eine Auswahl oder ein Katalog als ein Kasten.
    Auswahl(AuswahlId),
}

/// Wofür ein Element im Bild steht: sich selbst oder den Kasten seines zugeklappten Teils.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Vertreter {
    Selbst(Element),
    Kasten(TeilId),
}

/// Eine Einheit auf einer Ebene.
enum Einheit {
    Groesse(GroesseId),
    Block(Blockkennung),
    Paar(Blockkennung, GroesseId),
    Ring(Vec<(Blockkennung, GroesseId)>),
    Teil(TeilId),
    Auswahl(AuswahlId),
}

/// Ein Stück der Lage, relativ zum Ursprung seiner Ebene.
enum Stueck {
    Knoten {
        e: Element,
        schicht: u32,
        x: f64,
        y: f64,
    },
    Kasten {
        t: TeilId,
        x: f64,
        y: f64,
    },
    Ring(Kasten),
    Rahmen {
        t: TeilId,
        kasten: Kasten,
    },
}

impl Stueck {
    fn verschoben(self, dx: f64, dy: f64) -> Self {
        let k = |k: Kasten| Kasten {
            x: k.x + dx,
            y: k.y + dy,
            ..k
        };
        match self {
            Self::Knoten { e, schicht, x, y } => Self::Knoten {
                e,
                schicht,
                x: x + dx,
                y: y + dy,
            },
            Self::Kasten { t, x, y } => Self::Kasten {
                t,
                x: x + dx,
                y: y + dy,
            },
            Self::Ring(r) => Self::Ring(k(r)),
            Self::Rahmen { t, kasten } => Self::Rahmen {
                t,
                kasten: k(kasten),
            },
        }
    }
}

/// Einheiten einer Schicht: Nummer, Breite, Höhe und bei einem offenen Teil sein Plan.
type Spalte = Vec<(usize, f64, f64, Option<Plan>)>;

/// Lage einer Ebene.
struct Plan {
    breite: f64,
    hoehe: f64,
    stuecke: Vec<Stueck>,
}

/// Der Ausschnitt mit allem, was die Lage braucht.
struct Bild<'a, 'm> {
    frage: &'a GepruefteFrage<'m>,
    modell: &'m Modell,
    /// Schritt der Lösung: bekannte 0, Teile der Lösung ab 1, Nachweise zuletzt.
    schritt: HashMap<Element, usize>,
    /// Block, der eine Größe bestimmt, und umgekehrt.
    bestimmt: HashMap<GroesseId, Blockkennung>,
    bestimmt_von: HashMap<Blockkennung, GroesseId>,
    /// Ringe der Lösung (Teile mit mehr als einem Paar).
    ringe: Vec<Vec<(Blockkennung, GroesseId)>>,
    offen: HashSet<TeilId>,
    /// Spaltengröße eines Katalogs im Ausschnitt und ihr Katalog; der Spaltenblock selbst
    /// steht nicht im Bild, der Katalog ist ein Kasten.
    aus_katalog: HashMap<GroesseId, AuswahlId>,
    /// Gewählte Zeilen am Ort.
    belegung: &'a Belegung,
}

/// Blockbild des Ausschnitts, oder die Zahlen, wenn mehr als [`GRENZE_BILD`] Knoten zu
/// zeichnen wären. Ein zugeklapptes Teil zählt als ein Knoten. `None` nur bei verletzter
/// innerer Annahme.
pub(crate) fn blockbild(
    rechenstand: protokoll::Rechenstand,
    frage: &GepruefteFrage<'_>,
    struktur: &Struktur<'_>,
    offen: &[TeilPfad],
    belegung: &Belegung,
) -> Option<Blockbild> {
    let bild = Bild::neu(frage, struktur.modell(), offen, belegung);
    let elemente = bild.elemente();
    let vertreter: Vec<Vertreter> = elemente.iter().map(|e| bild.vertreter(*e)).collect();
    let zahl = vertreter.iter().collect::<BTreeSet<_>>().len();
    let kanten = bild.kanten(&elemente);
    if zahl > GRENZE_BILD {
        return Some(Blockbild::ZuGross {
            rechenstand,
            knoten: zahl,
            kanten: kanten.len(),
            grenze: GRENZE_BILD,
        });
    }
    let plan = bild.lege(0, &elemente);
    bild.lage(rechenstand, &elemente, plan, &kanten)
        .map(Blockbild::Bild)
}

impl<'a, 'm> Bild<'a, 'm> {
    fn neu(
        frage: &'a GepruefteFrage<'m>,
        modell: &'m Modell,
        offen: &[TeilPfad],
        belegung: &'a Belegung,
    ) -> Self {
        let mut schritt = HashMap::new();
        let mut bestimmt = HashMap::new();
        let mut bestimmt_von = HashMap::new();
        let mut ringe = Vec::new();
        let mut aus_katalog = HashMap::new();
        for g in frage.bekannt_im_ausschnitt() {
            schritt.insert(Element::Groesse(*g), 0);
        }
        for a in frage.auswahlen_im_ausschnitt() {
            schritt.insert(Element::Auswahl(a), 0);
        }
        for (i, teil) in frage.teile().iter().enumerate() {
            for &(b, g) in teil.paare() {
                if let Blockkennung::Modell(id) = b
                    && let Some(Inhalt::Katalogspalte { auswahl, .. }) =
                        modell.block(id).map(wirknetz_kern::Block::inhalt)
                {
                    aus_katalog.insert(g, *auswahl);
                    schritt.insert(Element::Groesse(g), i + 1);
                    continue;
                }
                schritt.insert(Element::Block(b), i + 1);
                schritt.insert(Element::Groesse(g), i + 1);
                bestimmt.insert(g, b);
                bestimmt_von.insert(b, g);
            }
            if teil.len() > 1 {
                ringe.push(teil.paare().to_vec());
            }
        }
        let letzter = frage.teile().len() + 1;
        for b in frage.nachweise() {
            schritt.insert(Element::Block(*b), letzter);
        }
        let offen: HashSet<TeilId> = if offen.is_empty() {
            HashSet::new()
        } else {
            let gesucht: HashSet<&TeilPfad> = offen.iter().collect();
            modell
                .teile()
                .iter()
                .filter(|(id, _)| gesucht.contains(&teil_pfad(modell, *id)))
                .map(|(id, _)| id)
                .collect()
        };
        Self {
            frage,
            modell,
            schritt,
            bestimmt,
            bestimmt_von,
            ringe,
            offen,
            aus_katalog,
            belegung,
        }
    }

    /// Alle Elemente in der Reihenfolge der Lösung.
    fn elemente(&self) -> Vec<Element> {
        let mut e: Vec<Element> = self.schritt.keys().copied().collect();
        e.sort_by_key(|e| (self.schritt.get(e).copied().unwrap_or(0), *e));
        e
    }

    /// Teile von außen nach innen, in denen das Element liegt.
    fn pfad(&self, e: Element) -> &'m [TeilId] {
        match e {
            Element::Groesse(g) => self.modell.herkunft(g).map_or(&[], |h| h.pfad()),
            Element::Block(Blockkennung::Modell(b)) => {
                self.modell.block_herkunft(b).map_or(&[], |h| h.pfad())
            }
            Element::Block(Blockkennung::Zusatz(_)) | Element::Auswahl(_) => &[],
        }
    }

    fn vertreter(&self, e: Element) -> Vertreter {
        self.pfad(e)
            .iter()
            .find(|t| !self.offen.contains(t))
            .map_or(Vertreter::Selbst(e), |t| Vertreter::Kasten(*t))
    }

    /// Kanten zwischen den Vertretern, ohne Kanten innerhalb eines Kastens.
    fn kanten(&self, elemente: &[Element]) -> BTreeSet<(Vertreter, Vertreter)> {
        let mut kanten = BTreeSet::new();
        for e in elemente {
            match e {
                Element::Block(b) => {
                    let vb = self.vertreter(*e);
                    let ports = self.frage.ports(*b).into_iter().map(Element::Groesse);
                    let wahlen = self
                        .frage
                        .auswahlen_von(*b)
                        .into_iter()
                        .map(Element::Auswahl);
                    for g in ports.chain(wahlen) {
                        let vg = self.vertreter(g);
                        if vb != vg {
                            kanten.insert((vb, vg));
                        }
                    }
                }
                Element::Groesse(g) => {
                    if let Some(a) = self.aus_katalog.get(g) {
                        let va = self.vertreter(Element::Auswahl(*a));
                        let vg = self.vertreter(*e);
                        if va != vg {
                            kanten.insert((va, vg));
                        }
                    }
                }
                Element::Auswahl(_) => {}
            }
        }
        kanten
    }

    /// Lage der Ebene in der Tiefe `tiefe` mit diesen Elementen (alle mit demselben Pfad
    /// bis zu dieser Tiefe).
    fn lege(&self, tiefe: usize, elemente: &[Element]) -> Plan {
        let mut direkt: Vec<Element> = Vec::new();
        let mut kinder: BTreeMap<TeilId, Vec<Element>> = BTreeMap::new();
        for &e in elemente {
            match self.pfad(e).get(tiefe) {
                Some(t) => kinder.entry(*t).or_default().push(e),
                None => direkt.push(e),
            }
        }
        let einheiten = self.einheiten(&direkt, &kinder);
        let einheit_von: HashMap<Element, usize> = einheiten
            .iter()
            .enumerate()
            .flat_map(|(i, (einheit, _))| Self::glieder(einheit, &kinder).map(move |e| (e, i)))
            .collect();

        let schicht = self.schichten(einheiten.len(), &einheit_von);

        // Größen und Pläne der Einheiten, dann Spalten.
        let mut spalten: BTreeMap<usize, Spalte> = BTreeMap::new();
        for (u, (einheit, _)) in einheiten.iter().enumerate() {
            let (breite, hoehe, innen) = match einheit {
                Einheit::Paar(..) => (2.0 * SPALTE, ZEILE, None),
                Einheit::Ring(paare) => (2.0 * SPALTE, to_f64(paare.len()) * ZEILE, None),
                Einheit::Teil(t) if self.offen.contains(t) => {
                    let plan = self.lege(tiefe + 1, kinder.get(t).map_or(&[], Vec::as_slice));
                    (
                        plan.breite + 2.0 * POLSTER,
                        plan.hoehe + POLSTER + TITEL,
                        Some(plan),
                    )
                }
                Einheit::Auswahl(a) => (SPALTE, self.auswahl_hoehe(*a), None),
                Einheit::Groesse(_) | Einheit::Block(_) | Einheit::Teil(_) => (SPALTE, ZEILE, None),
            };
            let s = schicht.get(u).copied().flatten().unwrap_or(0);
            spalten
                .entry(s)
                .or_default()
                .push((u, breite, hoehe, innen));
        }

        // Kataloge und ihre Ausgänge oben in ihren Spalten: Die Kanten dazwischen laufen dann
        // waagerecht von Spalte zu Spalte und kreuzen keinen fremden Knoten.
        for spalte in spalten.values_mut() {
            spalte.sort_by_key(|(u, ..)| {
                !matches!(einheiten.get(*u), Some((Einheit::Auswahl(_), _)))
                    && !matches!(
                        einheiten.get(*u),
                        Some((Einheit::Groesse(g), _)) if self.aus_katalog.contains_key(g)
                    )
            });
        }

        let mut stuecke = Vec::new();
        let mut x0 = 0.0;
        let mut hoehe_gesamt: f64 = 0.0;
        for (s, spalte) in spalten {
            let schicht = u32::try_from(s).unwrap_or(u32::MAX);
            let breite = spalte.iter().map(|(_, b, _, _)| *b).fold(0.0, f64::max);
            let mut y = 0.0;
            for (u, b, h, innen) in spalte {
                if let Some((einheit, _)) = einheiten.get(u) {
                    Self::setze(einheit, schicht, x0, y, b, h, innen, &mut stuecke);
                }
                y += h + ABSTAND;
            }
            hoehe_gesamt = hoehe_gesamt.max(y - ABSTAND);
            x0 += breite + ABSTAND;
        }
        Plan {
            breite: (x0 - ABSTAND).max(0.0),
            hoehe: hoehe_gesamt.max(0.0),
            stuecke,
        }
    }

    /// Schicht je Einheit: ohne Vorgänger und ohne Block 0, sonst eine nach dem spätesten
    /// Vorgänger, mindestens 1. Die Einheiten stehen in der Reihenfolge der Lösung.
    fn schichten(
        &self,
        anzahl: usize,
        einheit_von: &HashMap<Element, usize>,
    ) -> Vec<Option<usize>> {
        // Vorgänger je Einheit auf dieser Ebene.
        let mut vor: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); anzahl];
        let mut mit_block = vec![false; anzahl];
        for (&e, &u) in einheit_von {
            let mut merke = |v: Option<&usize>| {
                if let (Some(&v), Some(menge)) = (v, vor.get_mut(u))
                    && v != u
                {
                    menge.insert(v);
                }
            };
            match e {
                Element::Block(b) => {
                    if let Some(m) = mit_block.get_mut(u) {
                        *m = true;
                    }
                    for g in self.frage.ports(b) {
                        merke(einheit_von.get(&Element::Groesse(g)));
                    }
                    for a in self.frage.auswahlen_von(b) {
                        merke(einheit_von.get(&Element::Auswahl(a)));
                    }
                }
                Element::Groesse(g) => {
                    if let Some(b) = self.bestimmt.get(&g) {
                        merke(einheit_von.get(&Element::Block(*b)));
                    }
                    if let Some(a) = self.aus_katalog.get(&g) {
                        merke(einheit_von.get(&Element::Auswahl(*a)));
                    }
                }
                Element::Auswahl(_) => {}
            }
        }

        // Schichten in topologischer Folge der Einheiten; ein Kreis (etwa ein Teil, das über
        // eine äußere Größe auf sich selbst zurückwirkt) wird in der Reihenfolge der Lösung
        // aufgebrochen: die früheste offene Einheit kommt mit den schon gesetzten Vorgängern.
        let mut nach: Vec<Vec<usize>> = vec![Vec::new(); anzahl];
        let mut offen_vor: Vec<usize> = vec![0; anzahl];
        for (u, v) in vor.iter().enumerate() {
            for &p in v {
                if let Some(n) = nach.get_mut(p) {
                    n.push(u);
                }
            }
            if let Some(z) = offen_vor.get_mut(u) {
                *z = v.len();
            }
        }
        let mut schicht: Vec<Option<usize>> = vec![None; anzahl];
        let mut bereit: BTreeSet<usize> = (0..anzahl)
            .filter(|u| offen_vor.get(*u) == Some(&0))
            .collect();
        let mut naechste_offene = 0;
        loop {
            let u = if let Some(u) = bereit.pop_first() {
                u
            } else {
                while schicht.get(naechste_offene).is_some_and(Option::is_some) {
                    naechste_offene += 1;
                }
                if naechste_offene >= anzahl {
                    break;
                }
                naechste_offene
            };
            if schicht.get(u).is_some_and(Option::is_some) {
                continue;
            }
            let (Some(v), Some(&m)) = (vor.get(u), mit_block.get(u)) else {
                break;
            };
            let s = if v.is_empty() && !m {
                0
            } else {
                v.iter()
                    .filter_map(|p| schicht.get(*p).copied().flatten())
                    .map(|s| s + 1)
                    .max()
                    .unwrap_or(1)
                    .max(1)
            };
            if let Some(platz) = schicht.get_mut(u) {
                *platz = Some(s);
            }
            for &n in nach.get(u).map_or(&[][..], Vec::as_slice) {
                if let Some(z) = offen_vor.get_mut(n) {
                    *z = z.saturating_sub(1);
                    if *z == 0 && schicht.get(n).is_some_and(Option::is_none) {
                        bereit.insert(n);
                    }
                }
            }
        }

        schicht
    }

    /// Einheiten einer Ebene mit dem kleinsten Schritt ihrer Glieder, nach diesem geordnet.
    fn einheiten(
        &self,
        direkt: &[Element],
        kinder: &BTreeMap<TeilId, Vec<Element>>,
    ) -> Vec<(Einheit, usize)> {
        let hier: HashSet<Element> = direkt.iter().copied().collect();
        let mut belegt: HashSet<Element> = HashSet::new();
        let mut einheiten: Vec<(Einheit, usize)> = Vec::new();
        let schritt = |e: &Element| self.schritt.get(e).copied().unwrap_or(0);
        for ring in &self.ringe {
            let ganz = ring.iter().all(|(b, g)| {
                hier.contains(&Element::Block(*b)) && hier.contains(&Element::Groesse(*g))
            });
            if let (true, Some((b, _))) = (ganz, ring.first()) {
                for (b, g) in ring {
                    belegt.insert(Element::Block(*b));
                    belegt.insert(Element::Groesse(*g));
                }
                einheiten.push((Einheit::Ring(ring.clone()), schritt(&Element::Block(*b))));
            }
        }
        for &e in direkt {
            if belegt.contains(&e) {
                continue;
            }
            let paar = match e {
                Element::Block(b) => self.bestimmt_von.get(&b).map(|g| (b, *g)),
                Element::Groesse(g) => self.bestimmt.get(&g).map(|b| (*b, g)),
                Element::Auswahl(_) => None,
            }
            .filter(|(b, g)| {
                let (eb, eg) = (Element::Block(*b), Element::Groesse(*g));
                hier.contains(&eb)
                    && hier.contains(&eg)
                    && !belegt.contains(&eb)
                    && !belegt.contains(&eg)
            });
            let einheit = match (paar, e) {
                (Some((b, g)), _) => {
                    belegt.insert(Element::Block(b));
                    belegt.insert(Element::Groesse(g));
                    Einheit::Paar(b, g)
                }
                (None, Element::Block(b)) => Einheit::Block(b),
                (None, Element::Groesse(g)) => Einheit::Groesse(g),
                (None, Element::Auswahl(a)) => Einheit::Auswahl(a),
            };
            belegt.insert(e);
            einheiten.push((einheit, schritt(&e)));
        }
        for (t, glieder) in kinder {
            let s = glieder.iter().map(schritt).min().unwrap_or(0);
            einheiten.push((Einheit::Teil(*t), s));
        }
        einheiten.sort_by_key(|(_, s)| *s);
        einheiten
    }

    /// Alle Elemente einer Einheit, bei einem Teil auch die seiner Kinder.
    fn glieder<'e>(
        einheit: &'e Einheit,
        kinder: &'e BTreeMap<TeilId, Vec<Element>>,
    ) -> Box<dyn Iterator<Item = Element> + 'e> {
        match einheit {
            Einheit::Groesse(g) => Box::new(std::iter::once(Element::Groesse(*g))),
            Einheit::Block(b) => Box::new(std::iter::once(Element::Block(*b))),
            Einheit::Paar(b, g) => Box::new([Element::Block(*b), Element::Groesse(*g)].into_iter()),
            Einheit::Ring(paare) => Box::new(
                paare
                    .iter()
                    .flat_map(|(b, g)| [Element::Block(*b), Element::Groesse(*g)]),
            ),
            Einheit::Teil(t) => Box::new(kinder.get(t).into_iter().flatten().copied()),
            Einheit::Auswahl(a) => Box::new(std::iter::once(Element::Auswahl(*a))),
        }
    }

    /// Legt die Stücke einer Einheit an ihren Platz (linke obere Ecke `x`, `y`).
    #[expect(
        clippy::too_many_arguments,
        reason = "Platz und Größe der Einheit gehören zusammen zum Setzen"
    )]
    fn setze(
        einheit: &Einheit,
        schicht: u32,
        x: f64,
        y: f64,
        breite: f64,
        hoehe: f64,
        innen: Option<Plan>,
        stuecke: &mut Vec<Stueck>,
    ) {
        let mitte =
            |spalte: f64, zeile: f64| (x + (spalte + 0.5) * SPALTE, y + (zeile + 0.5) * ZEILE);
        let knoten = |e: Element, (x, y): (f64, f64)| Stueck::Knoten { e, schicht, x, y };
        match einheit {
            Einheit::Groesse(g) => stuecke.push(knoten(Element::Groesse(*g), mitte(0.0, 0.0))),
            Einheit::Block(b) => stuecke.push(knoten(Element::Block(*b), mitte(0.0, 0.0))),
            Einheit::Auswahl(a) => {
                stuecke.push(knoten(
                    Element::Auswahl(*a),
                    (x + 0.5 * SPALTE, y + 0.5 * hoehe),
                ));
            }
            Einheit::Paar(b, g) => {
                stuecke.push(knoten(Element::Block(*b), mitte(0.0, 0.0)));
                stuecke.push(knoten(Element::Groesse(*g), mitte(1.0, 0.0)));
            }
            Einheit::Ring(paare) => {
                for (i, (b, g)) in paare.iter().enumerate() {
                    stuecke.push(knoten(Element::Block(*b), mitte(0.0, to_f64(i))));
                    stuecke.push(knoten(Element::Groesse(*g), mitte(1.0, to_f64(i))));
                }
                stuecke.push(Stueck::Ring(Kasten {
                    x: x + 4.0,
                    y: y + 2.0,
                    breite: breite - 8.0,
                    hoehe: hoehe - 4.0,
                }));
            }
            Einheit::Teil(t) => {
                if let Some(plan) = innen {
                    stuecke.push(Stueck::Rahmen {
                        t: *t,
                        kasten: Kasten {
                            x,
                            y,
                            breite,
                            hoehe,
                        },
                    });
                    stuecke.extend(
                        plan.stuecke
                            .into_iter()
                            .map(|s| s.verschoben(x + POLSTER, y + TITEL)),
                    );
                } else {
                    let (mx, my) = mitte(0.0, 0.0);
                    stuecke.push(Stueck::Kasten {
                        t: *t,
                        x: mx,
                        y: my,
                    });
                }
            }
        }
    }

    /// Fertige Lage aus dem Plan der obersten Ebene.
    fn lage(
        &self,
        rechenstand: protokoll::Rechenstand,
        elemente: &[Element],
        plan: Plan,
        kanten: &BTreeSet<(Vertreter, Vertreter)>,
    ) -> Option<Lage> {
        let gesucht: HashSet<GroesseId> = self.frage.gesucht().iter().copied().collect();
        let bekannt: HashSet<GroesseId> =
            self.frage.bekannt_im_ausschnitt().iter().copied().collect();
        // Glieder je zugeklapptem Teil: (Größen, Blöcke).
        let mut zahl: HashMap<TeilId, (usize, usize)> = HashMap::new();
        for &e in elemente {
            if let Vertreter::Kasten(t) = self.vertreter(e) {
                let z = zahl.entry(t).or_default();
                match e {
                    Element::Groesse(_) => z.0 += 1,
                    Element::Block(_) | Element::Auswahl(_) => z.1 += 1,
                }
            }
        }

        let mut knoten = Vec::new();
        let mut nr_von: HashMap<Vertreter, KnotenNr> = HashMap::new();
        let mut kaesten = Vec::new();
        let mut rahmen = Vec::new();
        for stueck in plan.stuecke {
            match stueck.verschoben(RAND, RAND) {
                Stueck::Knoten { e, schicht, x, y } => {
                    let art = self.knoten_art(e, &gesucht, &bekannt)?;
                    nr_von.insert(Vertreter::Selbst(e), KnotenNr::aus_stelle(knoten.len())?);
                    knoten.push(Knoten { art, schicht, x, y });
                }
                Stueck::Kasten { t, x, y } => {
                    let teil = self.modell.teil(t)?;
                    let (groessen, bloecke) = zahl.get(&t).copied().unwrap_or_default();
                    nr_von.insert(Vertreter::Kasten(t), KnotenNr::aus_stelle(knoten.len())?);
                    knoten.push(Knoten {
                        art: KnotenArt::Teil {
                            pfad: teil_pfad(self.modell, t),
                            name: TeilName::neu(teil.name()),
                            baustein: teil.baustein().to_owned(),
                            bloecke,
                            groessen,
                        },
                        schicht: 0,
                        x,
                        y,
                    });
                }
                Stueck::Ring(k) => kaesten.push(k),
                Stueck::Rahmen { t, kasten } => {
                    let teil = self.modell.teil(t)?;
                    rahmen.push(Rahmen {
                        kasten,
                        pfad: teil_pfad(self.modell, t),
                        name: TeilName::neu(teil.name()),
                        baustein: teil.baustein().to_owned(),
                    });
                }
            }
        }
        let kanten = kanten
            .iter()
            .map(|(b, g)| {
                Some(Kante {
                    block: *nr_von.get(b)?,
                    groesse: *nr_von.get(g)?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Lage {
            rechenstand,
            breite: 2.0 * RAND + plan.breite.max(SPALTE),
            hoehe: 2.0 * RAND + plan.hoehe.max(ZEILE),
            knoten,
            kanten,
            kaesten,
            rahmen,
        })
    }

    fn knoten_art(
        &self,
        e: Element,
        gesucht: &HashSet<GroesseId>,
        bekannt: &HashSet<GroesseId>,
    ) -> Option<KnotenArt> {
        Some(match e {
            Element::Groesse(g) => {
                let rolle = if bekannt.contains(&g) {
                    BildRolle::Bekannt
                } else if gesucht.contains(&g) {
                    BildRolle::Gesucht
                } else {
                    BildRolle::Zwischen
                };
                KnotenArt::Groesse {
                    name: GroesseName::neu(self.modell.name(g)?),
                    kurz: self.modell.herkunft(g)?.name().to_owned(),
                    rolle,
                }
            }
            Element::Block(b) => {
                let name = crate::frage::kennung(&self.frage.blockname(b));
                let kurz = match b {
                    Blockkennung::Modell(id) => self.modell.block_herkunft(id)?.name().to_owned(),
                    Blockkennung::Zusatz(_) => name.name().to_string(),
                };
                let form = match b {
                    Blockkennung::Modell(id) => match self.modell.block(id)?.inhalt() {
                        wirknetz_kern::Inhalt::Faelle(_) => BlockForm::Fallblock,
                        wirknetz_kern::Inhalt::Kennlinie(_) => BlockForm::Kennlinie,
                        wirknetz_kern::Inhalt::Ungleichung { .. } => BlockForm::Ungleichung,
                        wirknetz_kern::Inhalt::Abhaengigkeit { .. } => BlockForm::Abhaengigkeit,
                        wirknetz_kern::Inhalt::Richtung { .. } => BlockForm::Waage,
                        wirknetz_kern::Inhalt::Staerke { .. } => BlockForm::Staerke,
                        wirknetz_kern::Inhalt::Gleichung { .. }
                        | wirknetz_kern::Inhalt::Katalogspalte { .. } => BlockForm::Gleichung,
                    },
                    Blockkennung::Zusatz(id) => {
                        match self.frage.zusatzbloecke().get(id)?.inhalt() {
                            wirknetz_kern::Zusatzinhalt::Faelle(_) => BlockForm::Fallblock,
                            wirknetz_kern::Zusatzinhalt::Kennlinie(_) => BlockForm::Kennlinie,
                            wirknetz_kern::Zusatzinhalt::Ungleichung { .. } => {
                                BlockForm::Ungleichung
                            }
                            wirknetz_kern::Zusatzinhalt::Gleichung { .. } => BlockForm::Gleichung,
                            wirknetz_kern::Zusatzinhalt::Abhaengigkeit { .. } => {
                                BlockForm::Abhaengigkeit
                            }
                            wirknetz_kern::Zusatzinhalt::Richtung { .. } => BlockForm::Waage,
                            wirknetz_kern::Zusatzinhalt::Staerke { .. } => BlockForm::Staerke,
                        }
                    }
                };
                KnotenArt::Block { name, kurz, form }
            }
            Element::Auswahl(a) => {
                let mut info = crate::text::auswahl_info(self.modell, a)?;
                let gewaehlt = self
                    .belegung
                    .wahl(a)
                    .and_then(|z| self.modell.auswahl(a)?.zeilenname(z))
                    .map(protokoll::ZeilenName::neu);
                if let Some(k) = info.katalog.as_mut() {
                    k.zeilen = protokoll::Liste::begrenzt(
                        k.zeilen
                            .eintraege()
                            .iter()
                            .take(KATALOG_ZEILEN_BILD)
                            .cloned()
                            .collect(),
                        k.zeilen.gesamt(),
                    );
                }
                KnotenArt::Auswahl {
                    name: info.name,
                    katalog: info.katalog,
                    gewaehlt,
                }
            }
        })
    }

    /// Höhe des Kastens einer Auswahl: beim Katalog Kopf und höchstens
    /// [`KATALOG_ZEILEN_BILD`] Zeilen der Tabelle.
    fn auswahl_hoehe(&self, a: AuswahlId) -> f64 {
        let ist_katalog = self.modell.kataloge().iter().any(|k| k.auswahl() == a);
        let zeilen = self.modell.auswahl(a).map_or(0, |x| x.zeilen().len());
        if ist_katalog {
            (to_f64(zeilen.min(KATALOG_ZEILEN_BILD) + 2) * KATALOG_ZEILE).max(ZEILE)
        } else {
            ZEILE
        }
    }
}

/// Pfad eines Teils als Kennung auf der Leitung.
pub(crate) fn teil_pfad(modell: &Modell, t: TeilId) -> TeilPfad {
    let namen: Vec<TeilName> = modell
        .teil(t)
        .map(|k| {
            k.pfad()
                .iter()
                .filter_map(|p| modell.teil(*p))
                .map(|p| TeilName::neu(p.name()))
                .collect()
        })
        .unwrap_or_default();
    pfad_aus(&namen)
}

/// Zeilen und Spalten bleiben unter [`GRENZE_BILD`] und sind in `f64` exakt.
#[expect(
    clippy::cast_precision_loss,
    reason = "Zahlen unter GRENZE_BILD sind in f64 exakt darstellbar"
)]
fn to_f64(n: usize) -> f64 {
    n as f64
}
