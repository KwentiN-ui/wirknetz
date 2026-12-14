//! Anschlüsse: welche Größen ein Baustein nach außen zeigt und welche von außen benutzt
//! werden.
//!
//! Eine Größe, die im Baustein mit `port` statt `quantity` beginnt, ist ein Anschluss
//! ([`super::Groesse::ist_anschluss`]). Von außen geht es nur über Anschlüsse: Eine
//! Übergabe oder ein Pfad in einem Block oder Nachweis auf eine andere Größe eines Teils
//! ist ein Lesefehler ([`crate::lesen::LeseUrsache::KeinAnschluss`]). [`Modell::aussennutzung`]
//! sagt je Teil und je Baustein, welche Größen von außen benutzt werden, getrennt in
//! Anschlüsse und andere; die anderen sind die "gestrichelten Anschlüsse" des Bilds, also
//! genau die Fehler. Ein Pfad tiefer als ein Teil (`gruppe.s1.T`) ist immer ein Fehler:
//! Was ein Teil innen hat, zeigt es nur über seine eigenen Anschlüsse. Ein Punkt zählt nicht: Er legt Werte eines Entwurfs fest, auch tief im
//! Inneren, und geht nicht durch den Rand eines Teils. Gespeicherte Fragen ebenso nicht.

use std::collections::{BTreeSet, HashMap};

use super::{Baustein, Groesse, Modell};
use crate::id::{BausteinId, Bausteinebene, BlockId, Ebene, GroesseId, Kennung, TeilId};
use crate::lesen::LeseUrsache;
use crate::textstelle::{Element, Stelle};

/// Die Größen eines Bausteins, die von außen benutzt werden, in der Reihenfolge des Texts.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Aussennutzung {
    /// Die benutzten Anschlüsse.
    pub anschluesse: Vec<GroesseId<Bausteinebene>>,
    /// Die benutzten Größen, die kein Anschluss sind.
    pub andere: Vec<GroesseId<Bausteinebene>>,
}

/// Wer eine Größe eines Teils von außen benutzt, auf der Ebene `E`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Nutzer<E: Ebene> {
    /// Das Teil selbst mit einer Übergabe (`part s1: Stufe (n = n1)`).
    Uebergabe(TeilId<E>),
    /// Ein anderes Teil, dessen Übergabe außen diese Größe nennt
    /// (`part s2: Stufe (n = s1.n)`).
    UebergabeAn(TeilId<E>),
    /// Ein Block jeder Wissensform, auch ein Nachweis, mit einem Pfad auf die Größe.
    Block(BlockId<E>),
}

/// Ein Zugriff von außen: das Teil, die Größe in seinem Baustein und wer zugreift.
type Zugriff<E> = (TeilId<E>, BausteinId, GroesseId<Bausteinebene>, Nutzer<E>);

/// Was von außen benutzt wird, je Teil und je Baustein ([`Modell::aussennutzung`]).
#[derive(Debug, Clone, Default)]
pub struct Aussennutzungen {
    teile: HashMap<TeilId, Aussennutzung>,
    in_bausteinen: HashMap<(BausteinId, TeilId<Bausteinebene>), Aussennutzung>,
    bausteine: HashMap<BausteinId, Aussennutzung>,
    leer: Aussennutzung,
}

impl Aussennutzungen {
    /// Die von außen benutzten Größen eines Teils des Modells (auch eines Teils in einem
    /// Teil), als Kennungen in der Beschreibung seines Bausteins.
    #[must_use]
    pub fn teil(&self, teil: TeilId) -> &Aussennutzung {
        self.teile.get(&teil).unwrap_or(&self.leer)
    }

    /// Dasselbe für ein Teil in der Beschreibung des Bausteins `component`, auch wenn das
    /// Modell diesen Baustein nicht verwendet.
    #[must_use]
    pub fn teil_im_baustein(
        &self,
        baustein: BausteinId,
        teil: TeilId<Bausteinebene>,
    ) -> &Aussennutzung {
        self.in_bausteinen
            .get(&(baustein, teil))
            .unwrap_or(&self.leer)
    }

    /// Die Größen eines Bausteins, die irgendeine Verwendung von außen benutzt: über alle
    /// Teile des Modells und alle Teile in den Beschreibungen aller geladenen Bausteine.
    #[must_use]
    pub fn baustein(&self, baustein: BausteinId) -> &Aussennutzung {
        self.bausteine.get(&baustein).unwrap_or(&self.leer)
    }
}

impl Baustein {
    /// Die Anschlüsse des Bausteins in der Reihenfolge des Texts: seine Größen, die mit
    /// `port` beginnen.
    pub fn anschluesse(&self) -> impl Iterator<Item = (GroesseId<Bausteinebene>, &Groesse)> + '_ {
        self.groessen().filter(|(_, g)| g.ist_anschluss())
    }
}

impl<E: Ebene> Modell<E> {
    /// Alle Zugriffe von außen auf Größen von Teilen dieses Netzes. Eine Größe gehört dem
    /// Teil, das sie angelegt hat; "außen" ist alles, was nicht in diesem Teil steckt.
    fn zugriffe(&self, bausteine: &super::TypVec<BausteinId, Baustein>) -> Vec<Zugriff<E>> {
        let mut zugriffe = Vec::new();
        if self.teile.is_empty() {
            return zugriffe;
        }
        // Die Größe im Baustein des Teils, das sie angelegt hat.
        let besitzer = |id: GroesseId<E>| {
            let ursprung = self.groesse_ursprung.get(id.nummer())?.as_ref()?;
            let baustein = self.teile.get(ursprung.teil)?.baustein_id;
            let innen = bausteine
                .get(baustein)?
                .beschreibung()
                .groesse_id(&ursprung.name)?;
            Some((ursprung.teil, baustein, innen))
        };
        // Ob ein Element des Teils `von` (oder des Netzes selbst) außerhalb von `teil` steht.
        let aussen = |von: Option<TeilId<E>>, teil: TeilId<E>| {
            von.and_then(|v| self.teile.get(v))
                .is_none_or(|v| !v.pfad.contains(&teil))
        };
        for (id, teil) in self.teile.iter() {
            let netz = bausteine.get(teil.baustein_id).map(Baustein::beschreibung);
            for (innen, aussen_id) in &teil.gleichgesetzt {
                // Die geteilte Laufgröße (`Time`) bindet der Leser selbst; sie ist kein Zugriff.
                if netz.is_some_and(|n| n.ist_geteilte_laufgroesse(innen)) {
                    continue;
                }
                if let Some(g) = netz.and_then(|n| n.groesse_id(innen)) {
                    zugriffe.push((id, teil.baustein_id, g, Nutzer::Uebergabe(id)));
                }
                if let Some((besitzer, baustein, g)) = besitzer(*aussen_id)
                    && aussen(Some(id), besitzer)
                {
                    zugriffe.push((besitzer, baustein, g, Nutzer::UebergabeAn(id)));
                }
            }
        }
        for (id, block) in self.bloecke.iter() {
            let von = self
                .block_ursprung
                .get(id.nummer())
                .and_then(Option::as_ref)
                .map(|u| u.teil);
            for port in block.ports() {
                if let Some((besitzer, baustein, g)) = besitzer(port)
                    && aussen(von, besitzer)
                {
                    zugriffe.push((besitzer, baustein, g, Nutzer::Block(id)));
                }
            }
        }
        zugriffe
    }

    /// Ob der Nutzer auf der eigenen Ebene dieses Netzes steht (nicht in einem Teil).
    fn eigener_nutzer(&self, nutzer: Nutzer<E>) -> bool {
        match nutzer {
            Nutzer::Uebergabe(teil) | Nutzer::UebergabeAn(teil) => {
                self.teile.get(teil).is_some_and(|t| t.pfad.len() == 1)
            }
            Nutzer::Block(id) => self
                .block_ursprung
                .get(id.nummer())
                .is_none_or(Option::is_none),
        }
    }

    /// Die Zugriffe dieses Netzes an Anschlüssen vorbei: je Nutzer der eigenen Ebene einer,
    /// an der Stelle des Nutzers (der Block oder das Teil mit der Übergabe).
    fn vorbei(
        &self,
        bausteine: &super::TypVec<BausteinId, Baustein>,
        aus: &mut Vec<(Stelle, LeseUrsache)>,
    ) {
        let mut gemeldet = BTreeSet::new();
        for (teil, baustein, groesse, nutzer) in self.zugriffe(bausteine) {
            let Some(b) = bausteine.get(baustein) else {
                continue;
            };
            let Some(g) = b.beschreibung().groesse(groesse) else {
                continue;
            };
            let Some(knoten) = self.teile.get(teil) else {
                continue;
            };
            // Tiefer als ein Teil hinein ist immer vorbei: am Anschluss des äußersten Teils.
            let tief = knoten.pfad.len() > 1;
            if (g.ist_anschluss() && !tief)
                || !self.eigener_nutzer(nutzer)
                || !gemeldet.insert(nutzer)
            {
                continue;
            }
            let element = match nutzer {
                Nutzer::Uebergabe(t) | Nutzer::UebergabeAn(t) => Element::Teil(t),
                Nutzer::Block(id) => Element::Block(id),
            };
            let Some(fundort) = self.stelle(element) else {
                continue;
            };
            let mut namen = knoten
                .pfad
                .iter()
                .filter_map(|t| self.teile.get(*t))
                .map(|t| t.name.as_str());
            let Some(aussen) = knoten.pfad.first().and_then(|t| self.teile.get(*t)) else {
                continue;
            };
            let aussen_name = namen.next().unwrap_or_default().to_owned();
            let innen: Vec<&str> = namen.chain([g.name()]).collect();
            let (baustein_name, angelegt) = if tief {
                let name = bausteine
                    .get(aussen.baustein_id)
                    .map_or("", |a| a.name())
                    .to_owned();
                (name, None)
            } else {
                let angelegt = b
                    .beschreibung()
                    .stelle(Element::Groesse(groesse))
                    .map(|f| (f.name.datei, f.name.zeile));
                (b.name().to_owned(), angelegt)
            };
            aus.push((
                fundort.name,
                LeseUrsache::KeinAnschluss {
                    baustein: baustein_name.into(),
                    teil: aussen_name.into(),
                    groesse: innen.join(".").into(),
                    angelegt,
                },
            ));
        }
    }
}

/// Teilt die benutzten Größen eines Bausteins in Anschlüsse und andere, in der Reihenfolge
/// des Texts.
fn teile_auf(
    baustein: Option<&Baustein>,
    benutzt: &BTreeSet<GroesseId<Bausteinebene>>,
) -> Aussennutzung {
    let mut nutzung = Aussennutzung::default();
    let Some(netz) = baustein.map(Baustein::beschreibung) else {
        return nutzung;
    };
    for id in benutzt {
        match netz.groesse(*id) {
            Some(g) if g.ist_anschluss() => nutzung.anschluesse.push(*id),
            Some(_) => nutzung.andere.push(*id),
            None => {}
        }
    }
    nutzung
}

impl Modell {
    /// Was von außen benutzt wird: je Teil die Größen seines Bausteins, die eine Übergabe
    /// nennt oder auf die ein Block oder ein Nachweis außerhalb des Teils über einen Pfad
    /// zugreift (Punkte zählen nicht), getrennt in Anschlüsse und andere; je Baustein
    /// dasselbe über alle Verwendungen aller geladenen Dateien. Einmal über das ganze Modell gerechnet,
    /// linear in seiner Größe.
    #[must_use]
    pub fn aussennutzung(&self) -> Aussennutzungen {
        let bausteine = &self.bausteine;
        let mut je_baustein: HashMap<BausteinId, BTreeSet<GroesseId<Bausteinebene>>> =
            HashMap::new();
        let mut je_teil: HashMap<TeilId, (BausteinId, BTreeSet<_>)> = HashMap::new();
        for (teil, baustein, groesse, _) in self.zugriffe(bausteine) {
            je_teil
                .entry(teil)
                .or_insert_with(|| (baustein, BTreeSet::new()))
                .1
                .insert(groesse);
            je_baustein.entry(baustein).or_default().insert(groesse);
        }
        let mut je_innen: HashMap<(BausteinId, TeilId<Bausteinebene>), (BausteinId, BTreeSet<_>)> =
            HashMap::new();
        for (aussen, b) in bausteine.iter() {
            for (teil, baustein, groesse, _) in b.beschreibung().zugriffe(bausteine) {
                je_innen
                    .entry((aussen, teil))
                    .or_insert_with(|| (baustein, BTreeSet::new()))
                    .1
                    .insert(groesse);
                je_baustein.entry(baustein).or_default().insert(groesse);
            }
        }
        Aussennutzungen {
            teile: je_teil
                .into_iter()
                .map(|(teil, (b, benutzt))| (teil, teile_auf(bausteine.get(b), &benutzt)))
                .collect(),
            in_bausteinen: je_innen
                .into_iter()
                .map(|(ort, (b, benutzt))| (ort, teile_auf(bausteine.get(b), &benutzt)))
                .collect(),
            bausteine: je_baustein
                .into_iter()
                .map(|(b, benutzt)| (b, teile_auf(bausteine.get(b), &benutzt)))
                .collect(),
            leer: Aussennutzung::default(),
        }
    }

    /// Die Zugriffe von außen auf Größen, die kein Anschluss sind: auf der obersten Ebene
    /// und in jeder Beschreibung, je Nutzer einer, mit der Stelle des Nutzers.
    pub(crate) fn zugriffe_ohne_anschluss(&self) -> Vec<(Stelle, LeseUrsache)> {
        let mut fehler = Vec::new();
        self.vorbei(&self.bausteine, &mut fehler);
        for (_, b) in self.bausteine.iter() {
            b.beschreibung().vorbei(&self.bausteine, &mut fehler);
        }
        fehler
    }
}
