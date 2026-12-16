//! Texte für die App: Formeln mit möglichst wenigen Klammern, Angaben zu Größen und
//! Blöcken.

use std::fmt::Write as _;

use protokoll::{
    AuswahlInfo, AuswahlName, Bedingung, BlockForm, BlockInfo, BlockName, Blockinhalt,
    Blockkennung, FallInfo, FallName, Fallvergleich, GroesseInfo, GroesseName, Herkunft,
    Katalogtabelle, Katalogzeile, KennlinieInfo, Liste, SKIZZE_PUNKTE, Stuetzpunkt, StufenInfo,
    Stufenzeile, TeilName, Wahl, ZeilenName,
};
use protokoll::{Blockzeile, Zeilengroesse};
use wirknetz_kern::entwurf::Laufangabe;
use wirknetz_kern::{
    Ausdruck, AuswahlId, BlockId, Ebene, Faelle, Fall, GroesseId, Inhalt, Kennlinie, Modell,
    Stufengrenze, Vergleichsart, Zusatzblock, Zusatzinhalt,
};

/// Herkunft auf der Leitung: Namen der Teile statt ihrer Kennungen.
pub(crate) fn herkunft(modell: &Modell, h: wirknetz_kern::Herkunft<'_>) -> Herkunft {
    Herkunft {
        pfad: h
            .pfad()
            .iter()
            .filter_map(|t| modell.teil(*t))
            .map(|t| TeilName::neu(t.name()))
            .collect(),
        name: h.name().to_owned(),
    }
}

/// Angaben zu einer Größe, `None` bei fremder Kennung.
pub(crate) fn groesse_info(modell: &Modell, id: GroesseId) -> Option<GroesseInfo> {
    let mut info = groesse_angaben(modell.groesse(id)?, herkunft(modell, modell.herkunft(id)?));
    info.lauf = laufrolle(modell, id);
    info.spalte = spaltenauskunft(modell, id);
    Some(info)
}

/// Die Rolle einer Größe für Verläufe im Protokoll.
pub(crate) fn laufrolle<E: Ebene>(netz: &Modell<E>, id: GroesseId<E>) -> protokoll::Laufrolle {
    match netz.laufangabe(id) {
        None => protokoll::Laufrolle::Keine,
        Some(Laufangabe::Laufgroesse { von, bis }) => {
            protokoll::Laufrolle::Laufgroesse { von, bis }
        }
        Some(Laufangabe::Geteilt) => protokoll::Laufrolle::Geteilt,
        Some(Laufangabe::Feld { lauf }) => protokoll::Laufrolle::Verlauf { lauf },
    }
}

/// Angaben zu einer Größe jeder Ebene mit gegebener Herkunft.
pub(crate) fn groesse_angaben(groesse: &wirknetz_kern::Groesse, herkunft: Herkunft) -> GroesseInfo {
    GroesseInfo {
        name: GroesseName::neu(groesse.name()),
        einheit: groesse.einheit().to_owned(),
        beschreibung: groesse.beschreibung().unwrap_or_default().to_owned(),
        bereich: groesse.bereich().map(|b| protokoll::Grenzen {
            unten: b.untere(),
            oben: b.obere(),
        }),
        wertart: wertart(groesse.wertart()),
        herkunft,
        menge: match groesse.wertemenge() {
            wirknetz_kern::Wertemenge::Stetig => protokoll::Wertemenge::Stetig,
            wirknetz_kern::Wertemenge::Ganz => protokoll::Wertemenge::Ganz,
            wirknetz_kern::Wertemenge::Liste(werte) => protokoll::Wertemenge::Liste(werte.to_vec()),
        },
        anschluss: groesse.ist_anschluss(),
        lauf: protokoll::Laufrolle::Keine,
        formel: None,
        randbedingung_fuer: Vec::new(),
        glied_von: None,
        spalte: None,
    }
}

/// Die Variantentabelle, zu der die Größe als Spalte gehört.
pub(crate) fn spaltenauskunft<E: Ebene>(
    modell: &Modell<E>,
    g: GroesseId<E>,
) -> Option<protokoll::Spaltenauskunft> {
    let (tabelle, art) = modell.spalte_von(g)?;
    Some(protokoll::Spaltenauskunft {
        tabelle: modell.auswahl(tabelle)?.name().to_owned(),
        formel: art == wirknetz_kern::Zellenart::Formel,
    })
}

/// Die Formel der Kurzform `quantity A [m^2] = Formel` einer Größe (rechte Seite), wie
/// sie sich schreibt; `None` ohne.
pub(crate) fn groessenformel<E: Ebene>(modell: &Modell<E>, g: GroesseId<E>) -> Option<String> {
    modell.formeltext(g).map(str::to_owned)
}

/// Die Verläufe, die die Formel der Kurzform einer Größe an einzelnen Stellen liest
/// (`quantity x0 [m] = x(0)`); leer ohne Formel.
pub(crate) fn randbedingung_der_formel<E: Ebene>(
    modell: &Modell<E>,
    g: GroesseId<E>,
) -> Vec<GroesseName> {
    modell
        .formel_der_groesse(g)
        .and_then(|b| modell.block(b))
        .map(|b| {
            wirknetz_kern::feld::stellenfelder(b.inhalt())
                .into_iter()
                .map(|f| GroesseName::neu(modell.name(f).unwrap_or("?")))
                .collect()
        })
        .unwrap_or_default()
}

/// Eine Wahl auf der Leitung, `None` bei fremder Kennung.
pub(crate) fn wahl<E: Ebene>(modell: &Modell<E>, w: wirknetz_kern::Zeilenwahl<E>) -> Option<Wahl> {
    let auswahl = modell.auswahl(w.auswahl)?;
    Some(Wahl {
        auswahl: AuswahlName::neu(auswahl.name()),
        zeile: ZeilenName::neu(auswahl.zeilenname(w.zeile)?),
    })
}

/// Angaben zu einer Auswahl, beim Katalog mit Tabelle; `None` bei fremder Kennung.
pub(crate) fn auswahl_info<E: Ebene>(modell: &Modell<E>, id: AuswahlId<E>) -> Option<AuswahlInfo> {
    let auswahl = modell.auswahl(id)?;
    let katalog = modell
        .kataloge()
        .iter()
        .find(|k| k.auswahl() == id)
        .map(|k| {
            let spalten: Vec<&[f64]> = k
                .spalten()
                .iter()
                .map(
                    |(_, b)| match modell.block(*b).map(wirknetz_kern::Block::inhalt) {
                        Some(Inhalt::Katalogspalte { werte, .. }) => &werte[..],
                        _ => &[][..],
                    },
                )
                .collect();
            Katalogtabelle {
                spalten: k
                    .spalten()
                    .iter()
                    .map(|(g, _)| GroesseName::neu(modell.name(*g).unwrap_or("?")))
                    .collect(),
                bloecke: k
                    .spalten()
                    .iter()
                    .filter_map(|(_, b)| modell.block(*b))
                    .map(|b| Blockkennung::Modell(BlockName::neu(b.name())))
                    .collect(),
                zeilen: Liste::aus(auswahl.zeilen().iter().enumerate().map(|(i, z)| {
                    Katalogzeile {
                        name: ZeilenName::neu(z),
                        werte: spalten
                            .iter()
                            .map(|w| w.get(i).copied().unwrap_or(f64::NAN))
                            .collect(),
                    }
                })),
            }
        });
    Some(AuswahlInfo {
        name: AuswahlName::neu(auswahl.name()),
        zeilen: Liste::aus(auswahl.zeilen().iter().map(ZeilenName::neu)),
        katalog,
        am_punkt: None,
        weitere: zusatzspalten(modell, id)
            .iter()
            .map(|z| protokoll::Weitere {
                name: z.name().to_owned(),
                art: z.art(),
                am_punkt: None,
            })
            .collect(),
    })
}

/// Eine Spalte einer Variantentabelle, die keine Größe ist.
pub(crate) enum Zusatz<'a, E: Ebene> {
    /// Ein Skizzenplatz.
    Platz(&'a wirknetz_kern::Skizzenplatz<E>),
    /// Eine innere Tabelle und ihr Name.
    Kette(&'a wirknetz_kern::Kette<E>, String),
}

impl<E: Ebene> Zusatz<'_, E> {
    pub(crate) fn name(&self) -> &str {
        match self {
            Self::Platz(p) => p.name(),
            Self::Kette(_, n) => n,
        }
    }

    pub(crate) fn art(&self) -> protokoll::Weiterart {
        match self {
            Self::Platz(_) => protokoll::Weiterart::Skizzenplatz,
            Self::Kette(..) => protokoll::Weiterart::Tabelle,
        }
    }
}

/// Die Spalten der Tabelle `id`, die keine Größen sind: erst die Skizzenplätze, dann die
/// inneren Tabellen, je nach ihrer Stelle im Kopf.
pub(crate) fn zusatzspalten<E: Ebene>(modell: &Modell<E>, id: AuswahlId<E>) -> Vec<Zusatz<'_, E>> {
    let mut plaetze: Vec<_> = modell
        .skizzenplaetze()
        .iter()
        .filter(|p| p.auswahl() == id)
        .collect();
    plaetze.sort_by_key(|p| p.stelle());
    let mut ketten: Vec<_> = modell
        .ketten()
        .iter()
        .filter(|k| k.aussen() == id)
        .collect();
    ketten.sort_by_key(|k| k.stelle());
    plaetze
        .into_iter()
        .map(Zusatz::Platz)
        .chain(ketten.into_iter().map(|k| {
            let name = modell
                .auswahl(k.innen())
                .map_or_else(|| "?".to_owned(), |a| a.name().to_owned());
            Zusatz::Kette(k, name)
        }))
        .collect()
}

/// Wertart im Protokoll.
pub(crate) fn wertart(w: wirknetz_kern::Wertart) -> protokoll::Wertart {
    match w {
        wirknetz_kern::Wertart::Positiv => protokoll::Wertart::Positiv,
        wirknetz_kern::Wertart::MitVorzeichen => protokoll::Wertart::MitVorzeichen,
    }
}

/// Angaben zu einem Block mit seinem Inhalt als Text, `None` bei fremder Kennung.
pub(crate) fn block_info(modell: &Modell, id: BlockId) -> Option<BlockInfo> {
    let herkunft = herkunft(modell, modell.block_herkunft(id)?);
    block_angaben(modell, id, herkunft)
}

/// Angaben zu einem Block jeder Ebene mit gegebener Herkunft, `None` bei fremder Kennung.
#[expect(
    clippy::too_many_lines,
    reason = "ein Zweig je Wissensform, nebeneinander lesbar"
)]
pub(crate) fn block_angaben<E: Ebene>(
    modell: &Modell<E>,
    id: BlockId<E>,
    herkunft: Herkunft,
) -> Option<BlockInfo> {
    let block = modell.block(id)?;
    let name = |g: GroesseId<E>| modell.name(g).unwrap_or("?");
    let liste = |gs: &[GroesseId<E>]| gs.iter().map(|g| name(*g)).collect::<Vec<_>>().join(", ");
    let (form, formel) = match block.inhalt() {
        Inhalt::Abhaengigkeit { ports } => (
            BlockForm::Abhaengigkeit,
            format!("depends {}", liste(ports)),
        ),
        Inhalt::Richtung { links, rechts } => (
            BlockForm::Waage,
            format!("balance {} | {}", liste(links), liste(rechts)),
        ),
        Inhalt::Staerke { ports } => (
            BlockForm::Staerke,
            format!(
                "scaling {}",
                ports
                    .iter()
                    .map(|p| format!("{}^{}", name(p.groesse), p.exponent))
                    .collect::<Vec<_>>()
                    .join(" * ")
            ),
        ),
        Inhalt::Gleichung { links, rechts } => (
            BlockForm::Gleichung,
            format!("{} = {}", formel(modell, links), formel(modell, rechts)),
        ),
        Inhalt::Ungleichung { links, rechts } => (
            BlockForm::Ungleichung,
            format!("{} <= {}", formel(modell, links), formel(modell, rechts)),
        ),
        // Die Fälle hintereinander in einer Zeile, zum Suchen; einzeln im Inhalt.
        Inhalt::Faelle(faelle) => (BlockForm::Fallblock, faelle_text(modell, faelle)),
        // Eine Katalogspalte legt ihre Größe fest wie eine Gleichung; im Text die Werte je
        // Zeile.
        Inhalt::Katalogspalte {
            auswahl,
            groesse,
            werte,
        } => {
            let zeilen = modell.auswahl(*auswahl).map_or(&[][..], |a| a.zeilen());
            (BlockForm::Katalog, {
                let spalte = zeilen
                    .iter()
                    .zip(werte.iter())
                    .map(|(z, w)| format!("{z} {w}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                let g = name(*groesse);
                let a = modell.auswahl(*auswahl).map_or("?", |a| a.name());
                t!(
                    format!("{g} aus {a}: {spalte}"),
                    format!("{g} from {a}: {spalte}")
                )
            })
        }
        // Eine Kennlinie legt Werte fest wie eine Gleichung; im Text Größen und Bereich.
        Inhalt::Kennlinie(kennlinie) => {
            let (von, bis) = kennlinie.bereich();
            (
                BlockForm::Kennlinie,
                format!(
                    "curve {} over {} von {von} bis {bis}, {} Stützpunkte",
                    name(kennlinie.y()),
                    name(kennlinie.x()),
                    kennlinie.stellen().len()
                ),
            )
        }
    };
    let inhalt = match block.inhalt() {
        Inhalt::Faelle(faelle) => faelle_inhalt(modell, faelle),
        Inhalt::Kennlinie(kennlinie) => Blockinhalt::Kennlinie(kennlinie_info(modell, kennlinie)),
        Inhalt::Katalogspalte {
            auswahl, groesse, ..
        } => Blockinhalt::Katalogspalte {
            katalog: AuswahlName::neu(modell.auswahl(*auswahl).map_or("?", |a| a.name())),
            spalte: GroesseName::neu(modell.name(*groesse).unwrap_or("?")),
        },
        Inhalt::Abhaengigkeit { .. }
        | Inhalt::Richtung { .. }
        | Inhalt::Staerke { .. }
        | Inhalt::Gleichung { .. }
        | Inhalt::Ungleichung { .. } => Blockinhalt::Formel,
    };
    let randbedingung_fuer = wirknetz_kern::feld::stellenfelder(block.inhalt())
        .into_iter()
        .map(|g| GroesseName::neu(name(g)))
        .collect();
    let zeilen = vec![zeile(
        modell,
        block,
        BlockName::neu(block.name()),
        None,
        form,
        &formel,
    )];
    Some(BlockInfo {
        name: Blockkennung::Modell(BlockName::neu(block.name())),
        form,
        formel,
        inhalt,
        herkunft,
        randbedingung_fuer,
        zeilen,
    })
}

/// Die Zeile eines Blocks mit ihren Größen samt Beschreibung.
fn zeile<E: Ebene>(
    modell: &Modell<E>,
    block: &wirknetz_kern::Block<E>,
    name: BlockName,
    zeilenname: Option<String>,
    form: BlockForm,
    formel: &str,
) -> Blockzeile {
    let mut gesehen = Vec::new();
    let groessen = block
        .ports()
        .into_iter()
        .filter(|g| {
            let neu = !gesehen.contains(g);
            gesehen.push(*g);
            neu
        })
        .map(|g| Zeilengroesse {
            name: GroesseName::neu(modell.name(g).unwrap_or("?")),
            beschreibung: modell
                .groesse(g)
                .and_then(wirknetz_kern::Groesse::beschreibung)
                .unwrap_or_default()
                .to_owned(),
        })
        .collect();
    Blockzeile {
        block: name,
        name: zeilenname,
        form,
        formel: formel.to_owned(),
        groessen,
        zeile: 0,
    }
}

/// Angaben zu einem Block mit mehreren Zeilen: Name der Gruppe, die Zeilen in der Reihenfolge
/// des Texts. Wissensform und Formel des Knotens sind die der ersten Zeile; `None` bei
/// fremder Kennung oder ohne Zeilen.
pub(crate) fn gruppe_angaben<E: Ebene>(
    modell: &Modell<E>,
    id: wirknetz_kern::id::GruppenId<E>,
    herkunft: &Herkunft,
) -> Option<BlockInfo> {
    let gruppe = modell.gruppe(id)?;
    let mut zeilen = Vec::new();
    let mut erste_info = None;
    for z in gruppe.zeilen() {
        let einzel = block_angaben(modell, z.block, herkunft.clone())?;
        let block = modell.block(z.block)?;
        let mut r = zeile(
            modell,
            block,
            BlockName::neu(block.name()),
            z.name.clone(),
            einzel.form,
            &einzel.formel,
        );
        r.zeile = modell
            .stelle(wirknetz_kern::textstelle::Element::Block(z.block))
            .map_or(0, |f| f.zeilen.erste);
        zeilen.push(r);
        erste_info.get_or_insert(einzel);
    }
    let erste = erste_info?;
    Some(BlockInfo {
        name: Blockkennung::Modell(BlockName::neu(gruppe.name())),
        zeilen,
        ..erste
    })
}

/// Angaben zu einem Zusatzblock, die Formel wie eingegeben.
pub(crate) fn zusatz_info(modell: &Modell, block: &Zusatzblock) -> BlockInfo {
    let (form, formel, inhalt) = match block.inhalt() {
        Zusatzinhalt::Gleichung { .. } => (
            BlockForm::Gleichung,
            block.formel().to_owned(),
            Blockinhalt::Formel,
        ),
        Zusatzinhalt::Ungleichung { .. } => (
            BlockForm::Ungleichung,
            block.formel().to_owned(),
            Blockinhalt::Formel,
        ),
        Zusatzinhalt::Abhaengigkeit { .. } => (
            BlockForm::Abhaengigkeit,
            block.formel().to_owned(),
            Blockinhalt::Formel,
        ),
        Zusatzinhalt::Richtung { .. } => (
            BlockForm::Waage,
            block.formel().to_owned(),
            Blockinhalt::Formel,
        ),
        Zusatzinhalt::Staerke { .. } => (
            BlockForm::Staerke,
            block.formel().to_owned(),
            Blockinhalt::Formel,
        ),
        Zusatzinhalt::Faelle(faelle) => (
            BlockForm::Fallblock,
            faelle_text(modell, faelle),
            faelle_inhalt(modell, faelle),
        ),
        Zusatzinhalt::Kennlinie(kennlinie) => (
            BlockForm::Kennlinie,
            block.formel().to_owned(),
            Blockinhalt::Kennlinie(kennlinie_info(modell, kennlinie)),
        ),
    };
    BlockInfo {
        name: Blockkennung::Zusatz(BlockName::neu(block.name())),
        form,
        formel,
        inhalt,
        herkunft: Herkunft::direkt(block.name()),
        randbedingung_fuer: Vec::new(),
        zeilen: Vec::new(),
    }
}

fn faelle_text<E: Ebene>(modell: &Modell<E>, faelle: &Faelle<E>) -> String {
    faelle
        .faelle()
        .iter()
        .map(|fall| {
            format!(
                "{}: {} = {}",
                fall.name(),
                formel(modell, fall.links()),
                formel(modell, fall.rechts())
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// Ein Vergleich der Bedingung eines Falls auf der Leitung.
pub(crate) fn fallvergleich<E: Ebene>(
    modell: &Modell<E>,
    v: &wirknetz_kern::Fallvergleich<E>,
) -> Fallvergleich {
    Fallvergleich {
        links: formel(modell, &v.links),
        art: match v.art {
            Vergleichsart::Kleiner => protokoll::Vergleichsart::Kleiner,
            Vergleichsart::KleinerGleich => protokoll::Vergleichsart::KleinerGleich,
            Vergleichsart::Groesser => protokoll::Vergleichsart::Groesser,
            Vergleichsart::GroesserGleich => protokoll::Vergleichsart::GroesserGleich,
        },
        rechts: formel(modell, &v.rechts),
    }
}

/// Gleichung eines Falls als Text.
pub(crate) fn fallgleichung<E: Ebene>(modell: &Modell<E>, fall: &Fall<E>) -> String {
    format!(
        "{} = {}",
        formel(modell, fall.links()),
        formel(modell, fall.rechts())
    )
}

fn faelle_inhalt<E: Ebene>(modell: &Modell<E>, faelle: &Faelle<E>) -> Blockinhalt {
    let name = |g: GroesseId<E>| GroesseName::neu(modell.name(g).unwrap_or("?"));
    // Zeile i der Stufentabelle bildet Fall i des Fallblocks.
    let stufen =
        faelle.stufentabelle().map(|t| StufenInfo {
            ziel: name(t.ziel()),
            ueber: name(t.ueber()),
            spalten: t.spalten().map_or_else(Vec::new, |sp| {
                let auswahl = modell.auswahl(sp.auswahl);
                sp.zeilen
                    .iter()
                    .map(|z| {
                        auswahl
                            .and_then(|a| a.zeilenname(*z))
                            .unwrap_or("?")
                            .to_owned()
                    })
                    .collect()
            }),
            zeilen: Liste::aus(t.zeilen().iter().zip(faelle.faelle()).map(|(z, fall)| {
                Stufenzeile {
                    fall: FallName::neu(fall.name()),
                    bis: match z.grenze {
                        Stufengrenze::Bis(g) => Some(g),
                        Stufengrenze::Sonst => None,
                    },
                    werte: z.werte.iter().map(|w| formel(modell, w)).collect(),
                }
            })),
        });
    Blockinhalt::Faelle {
        faelle: Liste::aus(faelle.faelle().iter().map(|fall| {
            FallInfo {
                name: FallName::neu(fall.name()),
                bedingung: match fall.bedingung() {
                    wirknetz_kern::Bedingung::Wenn { vergleiche, ist } => Bedingung::Wenn {
                        vergleiche: vergleiche
                            .iter()
                            .map(|v| fallvergleich(modell, v))
                            .collect(),
                        ist: ist.iter().filter_map(|w| wahl(modell, *w)).collect(),
                    },
                    wirknetz_kern::Bedingung::Sonst => Bedingung::Sonst,
                },
                gleichung: fallgleichung(modell, fall),
            }
        })),
        stufen,
    }
}

fn kennlinie_info<E: Ebene>(modell: &Modell<E>, k: &Kennlinie<E>) -> KennlinieInfo {
    let name = |g: GroesseId<E>| GroesseName::neu(modell.name(g).unwrap_or("?"));
    let (von, bis) = k.bereich();
    let (unten, oben) = k.wertebereich();
    KennlinieInfo {
        y: name(k.y()),
        x: name(k.x()),
        bereich: protokoll::Bereich {
            unten: von,
            oben: bis,
        },
        wertebereich: protokoll::Bereich { unten, oben },
        punkte: k.stellen().len(),
        skizze: skizze(k.stellen(), k.werte()),
    }
}

/// Höchstens [`SKIZZE_PUNKTE`] Stützpunkte, gleichmäßig über die Nummern verteilt, erster
/// und letzter immer dabei.
pub(crate) fn skizze(stellen: &[f64], werte: &[f64]) -> Vec<Stuetzpunkt> {
    let n = stellen.len().min(werte.len());
    let punkt = |i: usize| {
        Some(Stuetzpunkt {
            x: *stellen.get(i)?,
            y: *werte.get(i)?,
        })
    };
    if n <= SKIZZE_PUNKTE {
        return (0..n).filter_map(punkt).collect();
    }
    (0..SKIZZE_PUNKTE)
        .filter_map(|k| punkt(k * (n - 1) / (SKIZZE_PUNKTE - 1)))
        .collect()
}

/// Bindungsstärke eines Ausdrucks: je höher, desto weniger Klammern braucht er.
fn rang<E: Ebene>(a: &Ausdruck<E>) -> u8 {
    match a {
        Ausdruck::Umgerechnet { innen, .. } => rang(innen),
        Ausdruck::Zahl(x) if *x < 0.0 => 3,
        Ausdruck::Zahl(_)
        | Ausdruck::ZahlMitEinheit { .. }
        | Ausdruck::Pi
        | Ausdruck::Groesse(_)
        | Ausdruck::Fkt(..)
        | Ausdruck::Extrem(..)
        | Ausdruck::Zweig { .. }
        | Ausdruck::Feld(_) => 5,
        Ausdruck::Pot(..) => 4,
        Ausdruck::Neg(_) => 3,
        Ausdruck::Mul(..) | Ausdruck::Div(..) => 2,
        Ausdruck::Add(..) | Ausdruck::Sub(..) => 1,
    }
}

/// Formel als Text in der Schreibweise des Textformats, Klammern nur wo nötig.
pub(crate) fn formel<E: Ebene>(modell: &Modell<E>, a: &Ausdruck<E>) -> String {
    let mut text = String::new();
    schreibe(modell, a, &mut text);
    text
}

fn teil<E: Ebene>(modell: &Modell<E>, a: &Ausdruck<E>, mindestens: u8, text: &mut String) {
    if rang(a) < mindestens {
        text.push('(');
        schreibe(modell, a, text);
        text.push(')');
    } else {
        schreibe(modell, a, text);
    }
}

fn schreibe<E: Ebene>(modell: &Modell<E>, a: &Ausdruck<E>, text: &mut String) {
    let zwei =
        |text: &mut String, l: &Ausdruck<E>, op: &str, r: &Ausdruck<E>, links: u8, rechts: u8| {
            teil(modell, l, links, text);
            text.push_str(op);
            teil(modell, r, rechts, text);
        };
    match a {
        Ausdruck::Zahl(x) => {
            let _ = write!(text, "{x}");
        }
        Ausdruck::Pi => text.push_str("pi"),
        Ausdruck::ZahlMitEinheit { zahl, einheit, .. } => {
            let _ = write!(text, "{zahl}[{einheit}]");
        }
        Ausdruck::Groesse(g) => text.push_str(modell.name(*g).unwrap_or("?")),
        // Die Umrechnung in SI steht nicht im Text.
        Ausdruck::Umgerechnet { innen, .. } => schreibe(modell, innen, text),
        Ausdruck::Neg(x) => {
            text.push('-');
            teil(modell, x, 4, text);
        }
        Ausdruck::Add(l, r) => zwei(text, l, " + ", r, 1, 1),
        Ausdruck::Sub(l, r) => zwei(text, l, " - ", r, 1, 2),
        Ausdruck::Mul(l, r) => zwei(text, l, "*", r, 2, 2),
        Ausdruck::Div(l, r) => zwei(text, l, "/", r, 2, 3),
        Ausdruck::Pot(l, r) => zwei(text, l, "^", r, 5, 3),
        Ausdruck::Fkt(f, x) => {
            text.push_str(f.name());
            text.push('(');
            schreibe(modell, x, text);
            text.push(')');
        }
        Ausdruck::Extrem(e, l, r) => {
            text.push_str(e.name());
            text.push('(');
            schreibe(modell, l, text);
            text.push_str(", ");
            schreibe(modell, r, text);
            text.push(')');
        }
        Ausdruck::Zweig { .. } | Ausdruck::Feld(_) => {
            let _ = write!(text, "{}", a.schreibe(&|g| modell.name(g)));
        }
    }
}

#[cfg(test)]
mod tests {
    use wirknetz_kern::lies_modell;

    use super::*;

    #[test]
    fn formel_liest_sich_zurueck() {
        let modell = lies_modell(
            "quantity a [1] 0..\nquantity b [1] 0..\nquantity c [1] 0..\n\
             block X: a = b*c^2/6 - (b - c) + -(b + c)*2^-1 + sin(a/b)/(b*c)\n",
        )
        .unwrap();
        let (id, block) = modell.bloecke().iter().next().unwrap();
        let info = block_info(&modell, id).unwrap();
        assert_eq!(
            info.formel,
            "a = b*c^2/6 - (b - c) + -(b + c)*2^-1 + sin(a/b)/(b*c)"
        );
        // Derselbe Text ergibt wieder dasselbe Modell.
        let wieder = lies_modell(&format!(
            "quantity a [1] 0..\nquantity b [1] 0..\nquantity c [1] 0..\nblock X: {}\n",
            info.formel
        ))
        .unwrap();
        assert_eq!(wieder.bloecke().iter().next().unwrap().1, block);
    }
}
