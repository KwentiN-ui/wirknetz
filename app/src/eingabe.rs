//! Werte mit Einheit eintippen: `3 mm` in einem Feld einer Größe in `[m]` wird zu `0,003`.
//! Die Felder speichern weiter nur Zahlen in der Einheit der Größe; die Umrechnung geschieht
//! beim Verlassen des Feldes (Ereignis `change`).

use wirknetz_einheit::{self as einheit, Einheit};

/// Was aus einem eingetippten Text mit Einheit wird.
#[derive(Debug, Clone, PartialEq)]
pub enum Umgerechnet {
    /// Keine Einheit hinter der Zahl (oder gar keine Zahl): der Text bleibt, wie er ist.
    OhneEinheit,
    /// Die Zahl in der Einheit der Größe, als Text für das Feld.
    Zahl(String),
    /// Die Einheit ist unbekannt oder passt nicht zur Größe: ein Satz dazu.
    Fehler(String),
}

/// Liest `text` als Zahl mit Einheit und rechnet sie in `ziel` um, die Einheit der Größe.
/// Ein Dezimalkomma bleibt erhalten, wenn der Text eines hatte.
#[must_use]
pub fn in_einheit(text: &str, ziel: &str) -> Umgerechnet {
    let Some((zahl, einheit)) = teile(text.trim()) else {
        return Umgerechnet::OhneEinheit;
    };
    let Ok(x) = protokoll::dezimalpunkt(zahl).trim().parse::<f64>() else {
        return Umgerechnet::OhneEinheit;
    };
    let von = match einheit::lies(einheit) {
        Ok(e) => e,
        Err(f) => return Umgerechnet::Fehler(f.to_string()),
    };
    let ziel_text = if ziel.trim().is_empty() { "1" } else { ziel };
    let Ok(nach) = einheit::lies(ziel_text) else {
        return Umgerechnet::Fehler(t!(
            format!(
                "die Einheit der Größe ({ziel}) ist nicht lesbar; bitte die Zahl ohne Einheit eingeben"
            ),
            format!(
                "the unit of the quantity ({ziel}) is unreadable; please enter the number without a unit"
            )
        ));
    };
    match von.nach(&nach) {
        Some(u) => {
            let wert = gerundet(u.wert(x));
            let t = format!("{wert}");
            Umgerechnet::Zahl(if zahl.contains(',') {
                t.replace('.', ",")
            } else {
                t
            })
        }
        None => Umgerechnet::Fehler(passt_nicht(einheit, &von, ziel_text, &nach)),
    }
}

/// Satz, wenn die Einheiten verschiedene Dimensionen haben.
fn passt_nicht(einheit: &str, von: &Einheit, ziel: &str, nach: &Einheit) -> String {
    // Die Dimension in Klammern, wo sie mehr sagt als die Einheit selbst.
    let dim = |e: &Einheit, text: &str| {
        let d = e.dimension();
        let name = if d.ist_eins() {
            t!("dimensionslos", "dimensionless").to_owned()
        } else {
            d.name().map_or_else(|| d.to_string(), str::to_owned)
        };
        if name == text {
            String::new()
        } else {
            format!(" ({name})")
        }
    };
    t!(
        format!(
            "{einheit}{} lässt sich nicht in {ziel}{} umrechnen; die Größe ist in {ziel}",
            dim(von, einheit),
            dim(nach, ziel)
        ),
        format!(
            "{einheit}{} cannot be converted to {ziel}{}; the quantity is in {ziel}",
            dim(von, einheit),
            dim(nach, ziel)
        )
    )
}

/// Für `on:change` eines Wertfelds: eine Zahl mit Einheit wird umgerechnet ins Feld
/// geschrieben. Passt die Einheit nicht, sagt das Feld es selbst (die Meldung des Browsers
/// am Feld) und der Text bleibt stehen.
pub fn beim_verlassen(feld: &web_sys::HtmlInputElement, einheit: &str) -> Umgerechnet {
    let aus = in_einheit(&feld.value(), einheit);
    match &aus {
        Umgerechnet::OhneEinheit => feld.set_custom_validity(""),
        Umgerechnet::Zahl(t) => {
            feld.set_custom_validity("");
            feld.set_value(t);
        }
        Umgerechnet::Fehler(satz) => {
            feld.set_custom_validity(satz);
            let _ = feld.report_validity();
        }
    }
    aus
}

/// Für `on:input`: eine alte Meldung zur Einheit gilt nicht mehr, sobald getippt wird.
pub fn beim_tippen(feld: &web_sys::HtmlInputElement) {
    feld.set_custom_validity("");
}

/// Teilt `3,5 mm`, `3.5mm`, `-2e3 N` oder `3[mm]` in Zahl und Einheit. `None` ohne Einheit
/// dahinter.
fn teile(text: &str) -> Option<(&str, &str)> {
    let bytes = text.as_bytes();
    let mut i = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        i += 1;
    }
    let ziffern = |i: &mut usize| {
        let anfang = *i;
        while bytes.get(*i).is_some_and(u8::is_ascii_digit) {
            *i += 1;
        }
        *i > anfang
    };
    let vorne = ziffern(&mut i);
    let mut hinten = false;
    if matches!(bytes.get(i), Some(b'.' | b',')) {
        i += 1;
        hinten = ziffern(&mut i);
    }
    if !(vorne || hinten) {
        return None;
    }
    // Exponent nur, wenn wirklich Ziffern folgen; sonst gehört das `e` zur Einheit.
    if matches!(bytes.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        if matches!(bytes.get(j), Some(b'+' | b'-')) {
            j += 1;
        }
        if ziffern(&mut j) {
            i = j;
        }
    }
    let (zahl, rest) = text.split_at_checked(i)?;
    let rest = rest.trim();
    let rest = rest
        .strip_prefix('[')
        .and_then(|r| r.strip_suffix(']'))
        .unwrap_or(rest)
        .trim();
    (!rest.is_empty()).then_some((zahl, rest))
}

/// Auf zwölf geltende Stellen, damit `3 mm` nicht als `0.0030000000000000005` dasteht.
fn gerundet(x: f64) -> f64 {
    format!("{x:.11e}").parse().unwrap_or(x)
}

#[cfg(test)]
mod tests {
    use super::{Umgerechnet, in_einheit};

    fn zahl(text: &str, ziel: &str) -> String {
        match in_einheit(text, ziel) {
            Umgerechnet::Zahl(t) => t,
            anders => format!("{anders:?}"),
        }
    }

    #[test]
    fn rechnet_in_die_einheit_der_groesse() {
        assert_eq!(zahl("3 mm", "m"), "0.003");
        assert_eq!(zahl("3,5mm", "m"), "0,0035");
        assert_eq!(zahl("2 kN", "N"), "2000");
        assert_eq!(zahl("210 GPa", "MPa"), "210000");
        assert_eq!(zahl("1500 1/min", "1/s"), "25");
        assert_eq!(zahl("5 %", "1"), "0.05");
        assert_eq!(zahl("5 %", ""), "0.05");
        assert_eq!(zahl("20 °C", "K"), "293.15");
        assert_eq!(zahl("1e3[mm]", "m"), "1");
        assert_eq!(zahl("-2e-3 m", "mm"), "-2");
    }

    #[test]
    fn ohne_einheit_bleibt_der_text() {
        for t in ["3", "3,5", "-2e3", "", "abc", "e"] {
            assert_eq!(in_einheit(t, "m"), Umgerechnet::OhneEinheit, "{t}");
        }
    }

    #[test]
    fn falsche_einheit_mit_satz() {
        let satz = |text: &str, ziel: &str| match in_einheit(text, ziel) {
            Umgerechnet::Fehler(s) => s,
            anders => format!("kein Fehler: {anders:?}"),
        };
        let s = satz("3 kg", "m");
        assert!(s.contains("kg") && s.contains("in m umrechnen"), "{s}");
        let s = satz("3 Mpa", "MPa");
        assert!(s.contains("gemeint ist wohl MPa"), "{s}");
    }
}
