//! Sätze der Eigenschaften: Wissensform, Wertemenge, Bilanz einer Ebene, Zeilen im Text.
//! Reine Funktionen, ohne Fenster testbar.

use protokoll::{
    Art, Bilanz, BlockForm, Grenzen, Werkzeuganteil, Werkzeugart, Wertart, Wertemenge, Zeilen,
};

/// Die Wissensform eines Blocks als Wort.
#[must_use]
pub fn form_wort(f: BlockForm) -> &'static str {
    match f {
        BlockForm::Abhaengigkeit => t!(
            "Abhängigkeit (Wissen ohne Zahl)",
            "Dependency (knowledge without numbers)"
        ),
        BlockForm::Waage => t!(
            "Waage (Wissen ohne Zahl)",
            "Balance (knowledge without numbers)"
        ),
        BlockForm::Staerke => t!("Stärke (Potenzgesetz)", "Scaling (power law)"),
        BlockForm::Gleichung => t!("Gleichung", "Equation"),
        BlockForm::Ungleichung => t!("Ungleichung (Nachweis)", "Inequality (check)"),
        BlockForm::Fallblock => t!("Fallblock", "Case block"),
        BlockForm::Kennlinie => t!("Kennlinie", "Curve"),
        BlockForm::Katalog => t!("Katalogspalte", "Catalog column"),
    }
}

/// Die Art einer Größe als Wort; leer für „folgt“.
#[must_use]
pub fn art_wort(a: Art) -> &'static str {
    match a {
        Art::Waehlbar => t!("wählbar", "design"),
        Art::Abzudecken => t!("abzudecken", "demand"),
        Art::Unsicher => t!("unsicher", "uncertain"),
        Art::Folgt => "",
    }
}

/// Die Arten zur Wahl im Formular: Art, Wert im `select`, Text.
#[must_use]
pub fn arten() -> [(Art, &'static str, &'static str); 4] {
    [
        (
            Art::Folgt,
            "folgt",
            t!("folgt aus dem Modell", "follows from the model"),
        ),
        (Art::Waehlbar, "waehlbar", t!("wählbar", "design")),
        (Art::Abzudecken, "abzudecken", t!("abzudecken", "demand")),
        (Art::Unsicher, "unsicher", t!("unsicher", "uncertain")),
    ]
}

/// Ein Bereich, wie er im Modell steht: `a … b`, offen `≥ a` oder `≤ b`; leer ohne.
#[must_use]
pub fn bereich_text(bereich: Option<Grenzen>) -> String {
    match bereich.map(|b| (b.unten, b.oben)) {
        Some((Some(u), Some(o))) => format!("{u} … {o}"),
        Some((Some(u), None)) => format!("≥ {u}"),
        Some((None, Some(o))) => format!("≤ {o}"),
        Some((None, None)) | None => String::new(),
    }
}

/// Die Wertemenge mit dem Vorzeichen als Satzteil.
#[must_use]
pub fn menge_text(m: &Wertemenge, wa: Wertart) -> String {
    let menge = match m {
        Wertemenge::Stetig => t!("stetig", "continuous").to_owned(),
        Wertemenge::Ganz => t!("ganzzahlig", "integer").to_owned(),
        Wertemenge::Liste(w) => {
            let liste = w
                .iter()
                .map(|x| crate::format::zahl(*x))
                .collect::<Vec<_>>()
                .join(", ");
            t!(format!("nur {liste}"), format!("only {liste}"))
        }
    };
    let vorzeichen = match wa {
        Wertart::Positiv => t!("positiv", "positive"),
        Wertart::MitVorzeichen => t!("mit Vorzeichen", "signed"),
    };
    format!("{menge}, {vorzeichen}")
}

/// Die Zeilen eines Elements im Text: `12` oder `12 bis 15`.
#[must_use]
pub fn zeilen_text(z: Zeilen) -> String {
    if z.erste == z.letzte {
        z.erste.to_string()
    } else {
        t!(
            format!("{} bis {}", z.erste, z.letzte),
            format!("{} to {}", z.erste, z.letzte)
        )
    }
}

/// Name einer Werkzeugart.
#[must_use]
pub fn werkzeug_wort(art: Werkzeugart) -> &'static str {
    match art {
        Werkzeugart::Skizze => t!("Skizze", "Sketch"),
    }
}

/// `1 Größe` oder `n Größen`.
fn zahl(n: usize, eins: &str, viele: &str) -> String {
    if n == 1 {
        format!("1 {eins}")
    } else {
        format!("{n} {viele}")
    }
}

/// Die Bilanz einer Ebene als ein Satz: Größen, Gleichungen, Werte vorzugeben.
#[must_use]
pub fn bilanz_satz(z: Bilanz, im_baustein: bool) -> String {
    let wer = if im_baustein {
        t!("Dieser Baustein für sich", "This component on its own")
    } else {
        t!("Diese Ebene samt ihrer Teile", "This level with its parts")
    };
    let nachweise = if z.nachweise == 0 {
        String::new()
    } else {
        let n = zahl(
            z.nachweise,
            t!("Nachweis", "check"),
            t!("Nachweise", "checks"),
        );
        t!(format!(" und {n}"), format!(" and {n}"))
    };
    let folge = match z.vorzugeben {
        0 => t!("nichts ist vorzugeben.", "nothing needs to be given.").to_owned(),
        1 => t!("1 Wert ist vorzugeben.", "1 value needs to be given.").to_owned(),
        n if n > 1 => t!(
            format!("{n} Werte sind vorzugeben."),
            format!("{n} values need to be given.")
        ),
        n => {
            let g = zahl(
                n.unsigned_abs(),
                t!("Gleichung", "equation"),
                t!("Gleichungen", "equations"),
            );
            t!(
                format!("{g} mehr als Größen: Etwas ist doppelt bestimmt."),
                format!("{g} more than quantities: something is determined twice.")
            )
        }
    };
    format!(
        "{wer}: {}, {}{nachweise}; {folge}",
        zahl(
            z.groessen,
            t!("Größe", "quantity"),
            t!("Größen", "quantities")
        ),
        zahl(
            z.gleichungen,
            t!("Gleichung", "equation"),
            t!("Gleichungen", "equations")
        ),
    )
}

/// Was die Werkzeuge zur Bilanz beitragen, als Nachsatz („Davon … in der Skizze Profil.“).
#[must_use]
pub fn werkzeug_anteil(anteile: &[Werkzeuganteil]) -> String {
    anteile
        .iter()
        .filter(|a| a.groessen + a.gleichungen > 0)
        .map(|a| {
            let art = werkzeug_wort(a.art);
            t!(
                format!(
                    " Davon {} Größen und {} Gleichungen in der {art} {}.",
                    a.groessen, a.gleichungen, a.name
                ),
                format!(
                    " Of these, {} quantities and {} equations are in the {} {}.",
                    a.groessen,
                    a.gleichungen,
                    art.to_lowercase(),
                    a.name
                )
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bilanz_in_worten() {
        crate::sprache::setze(crate::sprache::Sprache::De);
        let z = Bilanz {
            groessen: 5,
            gleichungen: 3,
            nachweise: 1,
            vorzugeben: 2,
        };
        assert_eq!(
            bilanz_satz(z, false),
            "Diese Ebene samt ihrer Teile: 5 Größen, 3 Gleichungen und 1 Nachweis; 2 Werte sind vorzugeben."
        );
        let doppelt = Bilanz {
            groessen: 1,
            gleichungen: 2,
            nachweise: 0,
            vorzugeben: -1,
        };
        assert!(bilanz_satz(doppelt, true).contains("1 Gleichung mehr als Größen"));
    }

    #[test]
    fn bereiche() {
        let b = |u, o| Some(Grenzen { unten: u, oben: o });
        assert_eq!(bereich_text(b(Some(0.0), Some(5.0))), "0 … 5");
        assert_eq!(bereich_text(b(Some(0.0), None)), "≥ 0");
        assert_eq!(bereich_text(None), "");
    }
}
