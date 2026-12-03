//! Texte für den Browser: Formeln mit möglichst wenigen Klammern, Angaben zu Größen und
//! Blöcken.

use std::fmt::Write as _;

use protokoll::{
    Art, BlockForm, BlockInfo, BlockName, Blockkennung, GroesseInfo, GroesseName, Herkunft,
    TeilName,
};
use wirknetz_kern::{Ausdruck, BlockId, GroesseId, Inhalt, Modell, Zusatzblock};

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
    let groesse = modell.groesse(id)?;
    Some(GroesseInfo {
        name: GroesseName::neu(groesse.name()),
        einheit: groesse.einheit().to_owned(),
        art: match groesse.art() {
            Some(wirknetz_kern::Art::Waehlbar) => Art::Waehlbar,
            Some(wirknetz_kern::Art::Abzudecken) => Art::Abzudecken,
            Some(wirknetz_kern::Art::Unsicher) => Art::Unsicher,
            None => Art::Folgt,
        },
        beschreibung: groesse.beschreibung().unwrap_or_default().to_owned(),
        bereich: groesse.bereich().map(|b| protokoll::Bereich {
            unten: b.untere(),
            oben: b.obere(),
        }),
        wertart: wertart(groesse.wertart()),
        herkunft: herkunft(modell, modell.herkunft(id)?),
    })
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
    let block = modell.block(id)?;
    let name = |g: GroesseId| modell.name(g).unwrap_or("?");
    let liste = |gs: &[GroesseId]| gs.iter().map(|g| name(*g)).collect::<Vec<_>>().join(", ");
    let (form, formel) = match block.inhalt() {
        Inhalt::Abhaengigkeit { ports } => (
            BlockForm::Abhaengigkeit,
            format!("abhaengig {}", liste(ports)),
        ),
        Inhalt::Richtung { links, rechts } => (
            BlockForm::Waage,
            format!("waage {} | {}", liste(links), liste(rechts)),
        ),
        Inhalt::Staerke { ports } => (
            BlockForm::Staerke,
            format!(
                "staerke {}",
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
        // Ein Fallblock legt Werte fest wie eine Gleichung; die Fälle stehen hintereinander.
        Inhalt::Faelle(faelle) => (
            BlockForm::Gleichung,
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
                .join("; "),
        ),
        // Eine Katalogspalte legt ihre Größe fest wie eine Gleichung; im Text die Werte je
        // Zeile.
        Inhalt::Katalogspalte {
            auswahl,
            groesse,
            werte,
        } => {
            let zeilen = modell.auswahl(*auswahl).map_or(&[][..], |a| a.zeilen());
            (
                BlockForm::Gleichung,
                format!(
                    "{} aus {}: {}",
                    name(*groesse),
                    modell.auswahl(*auswahl).map_or("?", |a| a.name()),
                    zeilen
                        .iter()
                        .zip(werte.iter())
                        .map(|(z, w)| format!("{z} {w}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            )
        }
        // Eine Kennlinie legt Werte fest wie eine Gleichung; im Text Größen und Bereich.
        Inhalt::Kennlinie(kennlinie) => {
            let (von, bis) = kennlinie.bereich();
            (
                BlockForm::Gleichung,
                format!(
                    "kennlinie {} ueber {} von {von} bis {bis}, {} Stützpunkte",
                    name(kennlinie.y()),
                    name(kennlinie.x()),
                    kennlinie.stellen().len()
                ),
            )
        }
    };
    Some(BlockInfo {
        name: Blockkennung::Modell(BlockName::neu(block.name())),
        form,
        formel,
        herkunft: herkunft(modell, modell.block_herkunft(id)?),
    })
}

/// Angaben zu einem Zusatzblock, die Formel wie eingegeben.
pub(crate) fn zusatz_info(block: &Zusatzblock) -> BlockInfo {
    BlockInfo {
        name: Blockkennung::Zusatz(BlockName::neu(block.name())),
        form: if block.ist_gleichung() {
            BlockForm::Gleichung
        } else {
            BlockForm::Ungleichung
        },
        formel: block.formel().to_owned(),
        herkunft: Herkunft::direkt(block.name()),
    }
}

/// Bindungsstärke eines Ausdrucks: je höher, desto weniger Klammern braucht er.
fn rang(a: &Ausdruck) -> u8 {
    match a {
        Ausdruck::Zahl(x) if *x < 0.0 => 3,
        Ausdruck::Zahl(_)
        | Ausdruck::Pi
        | Ausdruck::Groesse(_)
        | Ausdruck::Fkt(..)
        | Ausdruck::Extrem(..)
        | Ausdruck::Zweig { .. } => 5,
        Ausdruck::Pot(..) => 4,
        Ausdruck::Neg(_) => 3,
        Ausdruck::Mul(..) | Ausdruck::Div(..) => 2,
        Ausdruck::Add(..) | Ausdruck::Sub(..) => 1,
    }
}

/// Formel als Text in der Schreibweise des Textformats, Klammern nur wo nötig.
pub(crate) fn formel(modell: &Modell, a: &Ausdruck) -> String {
    let mut text = String::new();
    schreibe(modell, a, &mut text);
    text
}

fn teil(modell: &Modell, a: &Ausdruck, mindestens: u8, text: &mut String) {
    if rang(a) < mindestens {
        text.push('(');
        schreibe(modell, a, text);
        text.push(')');
    } else {
        schreibe(modell, a, text);
    }
}

fn schreibe(modell: &Modell, a: &Ausdruck, text: &mut String) {
    let zwei = |text: &mut String, l: &Ausdruck, op: &str, r: &Ausdruck, links: u8, rechts: u8| {
        teil(modell, l, links, text);
        text.push_str(op);
        teil(modell, r, rechts, text);
    };
    match a {
        Ausdruck::Zahl(x) => {
            let _ = write!(text, "{x}");
        }
        Ausdruck::Pi => text.push_str("pi"),
        Ausdruck::Groesse(g) => text.push_str(modell.name(*g).unwrap_or("?")),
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
        Ausdruck::Zweig { .. } => {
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
            "groesse a [1]\ngroesse b [1]\ngroesse c [1]\n\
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
            "groesse a [1]\ngroesse b [1]\ngroesse c [1]\nblock X: {}\n",
            info.formel
        ))
        .unwrap();
        assert_eq!(wieder.bloecke().iter().next().unwrap().1, block);
    }
}
