//! Reine Hilfen des Punktegitters: Anzeige der Zahlen, Filter, Sortierung, Nachbarzeilen.

use protokoll::{Gitterart, Gitterzeile};

/// Eine Zahl, wie sie im Text steht, mit dem Dezimalzeichen der Sprache.
#[must_use]
pub fn anzeige(text: &str) -> String {
    let zahl = !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'));
    if zahl {
        crate::sprache::dezimal(text)
    } else {
        text.to_owned()
    }
}

/// Eine Zahl ohne angehängte Nullen hinter dem Komma (`6.000` wird `6`, `20.10` wird
/// `20.1`); mit Exponent bleibt sie, wie sie ist.
#[must_use]
pub fn ohne_nullen(text: &str) -> String {
    if text.contains('.') && !text.contains(['e', 'E']) {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text.to_owned()
    }
}

/// Wie eine Zeile zur gewählten Größe gehört (für einen Punkt).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Eingang {
    /// Hängt an der gewählten Größe und hat im Punkt schon einen Wert (Ende des Verfolgens).
    Gegeben,
    /// Hängt an der gewählten Größe und hat im Punkt noch keinen Wert: hier fehlt eine Eingabe.
    Fehlt,
}

/// Die Zeilen, aus denen sich die gewählte Zeile im Punkt `spalte` ergibt: Vom Netz her
/// (Zeilen in einem Block) wird weiterverfolgt, solange eine Zeile im Punkt ohne Wert ist; eine
/// Zeile mit Wert (oder mit einem aus den Eingängen folgenden) endet den Weg. Je Zeile der
/// Eingang, `None` für unbeteiligte. Hat die gewählte Zeile selbst einen Wert, ist nichts
/// zu markieren.
#[must_use]
pub fn eingaenge(zeilen: &[Gitterzeile], gewaehlt: usize, spalte: usize) -> Vec<Option<Eingang>> {
    let bekannt = |i: usize| {
        zeilen.get(i).is_some_and(|z| {
            z.zellen.get(spalte).is_some_and(Option::is_some)
                || z.folgt.get(spalte).copied().flatten().is_some()
        })
    };
    let mut aus = vec![None; zeilen.len()];
    if bekannt(gewaehlt) {
        return aus;
    }
    let mut gesehen = vec![false; zeilen.len()];
    if let Some(g) = gesehen.get_mut(gewaehlt) {
        *g = true;
    }
    let mut offen = vec![gewaehlt];
    while let Some(i) = offen.pop() {
        let Some(zeile) = zeilen.get(i) else { continue };
        for &n in &zeile.verbunden {
            let (Some(g), Some(a)) = (gesehen.get_mut(n), aus.get_mut(n)) else {
                continue;
            };
            if *g {
                continue;
            }
            *g = true;
            if bekannt(n) {
                *a = Some(Eingang::Gegeben);
            } else {
                *a = Some(Eingang::Fehlt);
                offen.push(n);
            }
        }
    }
    aus
}

/// Der letzte Teil eines Pfads (`s1.n` → `n`).
#[must_use]
pub fn kurz(name: &str) -> &str {
    name.rsplit(protokoll::PFAD_TRENNER).next().unwrap_or(name)
}

/// Ob die Zeile zum Filter passt (Beschreibung, Formelzeichen, Einheit, Gruppe); alle
/// Wörter des Filters müssen vorkommen.
#[must_use]
pub fn passt(z: &Gitterzeile, filter: &str) -> bool {
    let f = filter.trim().to_lowercase();
    if f.is_empty() {
        return true;
    }
    let text = match &z.art {
        Gitterart::Groesse(g) => {
            format!("{} {} {} {}", g.beschreibung, g.name, g.einheit, z.gruppe)
        }
        Gitterart::Auswahl(a) => format!("{} {}", a.name, z.gruppe),
    }
    .to_lowercase();
    f.split_whitespace().all(|w| text.contains(w))
}

/// Ob sich die Punkte in dieser Zeile unterscheiden (eine leere Zelle zählt als eigener Wert).
#[must_use]
pub fn unterscheidet(z: &Gitterzeile) -> bool {
    let mut texte = z.zellen.iter().map(|c| c.as_ref().map(|c| c.text.as_str()));
    texte
        .next()
        .is_some_and(|erster| texte.any(|t| t != erster))
}

/// Ob die Zeile bei Filter und Schalter „nur Unterschiede“ zu sehen ist.
#[must_use]
pub fn sichtbar(z: &Gitterzeile, filter: &str, nur_unterschiede: bool) -> bool {
    passt(z, filter) && (!nur_unterschiede || unterscheidet(z))
}

/// Die nächste (oder vorige) Stelle in `sichtbar` nach `von`, die sichtbar ist.
#[must_use]
pub fn nachbar(sichtbar: &[bool], von: usize, vor: bool) -> Option<usize> {
    if vor {
        (von.checked_add(1)?..sichtbar.len()).find(|&i| sichtbar.get(i).copied().unwrap_or(false))
    } else {
        (0..von)
            .rev()
            .find(|&i| sichtbar.get(i).copied().unwrap_or(false))
    }
}

/// Ein Katalogwert als Text für eine neue Zeile: voll, mit Punkt; ohne Wert `1`.
#[must_use]
pub fn volle_zahl(w: Option<f64>) -> String {
    w.filter(|w| w.is_finite())
        .map_or_else(|| "1".to_owned(), |w| w.to_string())
}

/// Tooltip einer Zelle: Bereich, Rolle, Widerspruch, Stelle im Text.
#[must_use]
pub fn zellentitel(
    ausserhalb: bool,
    folge: bool,
    modellwert: Option<f64>,
    stelle: Option<&str>,
) -> String {
    let mut teile = Vec::new();
    if ausserhalb {
        teile.push(
            t!(
                "Außerhalb des Bereichs der Größe",
                "Outside the quantity's range"
            )
            .to_owned(),
        );
    }
    if let Some(w) = modellwert {
        let w = anzeige(&crate::format::zahl(w));
        teile.push(t!(
            format!("Widerspricht dem Modell: Aus den Eingängen des Punkts folgt {w}"),
            format!("Contradicts the model: the point's inputs give {w}")
        ));
    } else if folge {
        teile.push(
            t!(
                "Folgt sonst aus dem Modell (taugt als Startwert)",
                "Otherwise follows from the model (serves as a start value)"
            )
            .to_owned(),
        );
    }
    if let Some(s) = stelle {
        teile.push(s.to_owned());
    }
    teile.join("; ")
}

/// Wonach ein Katalog in der Anzeige sortiert ist (der Text bleibt, wie er ist).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sortierung {
    /// `None`: nach dem Zeilennamen; sonst die Spalte.
    pub spalte: Option<usize>,
    /// Absteigend.
    pub ab: bool,
}

/// Nach einem Klick auf den Kopf `spalte`: aufsteigend, dann absteigend, dann wie im Text.
#[must_use]
pub fn weiter(jetzt: Option<Sortierung>, spalte: Option<usize>) -> Option<Sortierung> {
    match jetzt {
        Some(s) if s.spalte == spalte && !s.ab => Some(Sortierung { spalte, ab: true }),
        Some(s) if s.spalte == spalte => None,
        _ => Some(Sortierung { spalte, ab: false }),
    }
}

/// Das Zeichen im Kopf der Spalte: ▲, ▼ oder nichts.
#[must_use]
pub fn zeichen(jetzt: Option<Sortierung>, spalte: Option<usize>) -> &'static str {
    match jetzt {
        Some(s) if s.spalte == spalte => {
            if s.ab {
                " ▼"
            } else {
                " ▲"
            }
        }
        _ => "",
    }
}

/// Die Reihenfolge der Zeilen (Stellen in `namen`) für die Anzeige. Zahlen in Namen
/// (`M10`, `M8`) zählen als Zahlen; fehlende Werte stehen am Ende.
#[must_use]
pub fn reihenfolge(
    namen: &[String],
    werte: &[Vec<f64>],
    sortierung: Option<Sortierung>,
) -> Vec<usize> {
    let mut folge: Vec<usize> = (0..namen.len()).collect();
    let Some(s) = sortierung else {
        return folge;
    };
    let wert = |i: usize| -> Option<f64> {
        let j = s.spalte?;
        werte.get(i)?.get(j).copied().filter(|w| w.is_finite())
    };
    folge.sort_by(|&a, &b| {
        let o = match s.spalte {
            None => natuerlich(
                namen.get(a).map_or("", String::as_str),
                namen.get(b).map_or("", String::as_str),
            ),
            Some(_) => match (wert(a), wert(b)) {
                (Some(x), Some(y)) => x.total_cmp(&y),
                (Some(_), None) => return std::cmp::Ordering::Less,
                (None, Some(_)) => return std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            },
        };
        if s.ab { o.reverse() } else { o }
    });
    folge
}

/// Vergleich von Namen mit Zahlen darin der Größe nach (`M8` vor `M10`).
fn natuerlich(a: &str, b: &str) -> std::cmp::Ordering {
    fn teile(s: &str) -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = Vec::new();
        for c in s.chars() {
            let ziffer = c.is_ascii_digit();
            match out.last_mut() {
                Some((z, t)) if *z == ziffer => t.push(c),
                _ => out.push((ziffer, c.to_string())),
            }
        }
        out
    }
    let (ta, tb) = (teile(a), teile(b));
    for (x, y) in ta.iter().zip(&tb) {
        let o = match (x, y) {
            ((true, p), (true, q)) => p
                .parse::<u128>()
                .unwrap_or(u128::MAX)
                .cmp(&q.parse::<u128>().unwrap_or(u128::MAX)),
            ((_, p), (_, q)) => p.to_lowercase().cmp(&q.to_lowercase()),
        };
        if o.is_ne() {
            return o;
        }
    }
    ta.len().cmp(&tb.len())
}

/// Ein Wert, wie er im Text steht (in der Einheit der Größe), lesbar mit Einheit: mit
/// Vorsatz, wo einer passt (`0.0057575859` in `m` → `5,75759 mm`, `235e6` in `Pa` →
/// `235 MPa`). Nur wenn das Feld den gezeigten Text wieder zur selben Zahl liest; sonst die
/// Zahl wie geschrieben mit der Einheit dahinter. Ohne Einheit nur die Zahl.
#[must_use]
pub fn mit_einheit(text: &str, einheit: &str) -> String {
    // Eine Zahl mit eigener Einheit im Text (`210[GPa]`) steht lesbar da: `210 GPa`.
    if let Some((zahl, rest)) = text.split_once('[')
        && let Some(eigene) = rest.strip_suffix(']')
        && protokoll::dezimalpunkt(zahl).trim().parse::<f64>().is_ok()
    {
        let zahl = anzeige(&ohne_nullen(zahl.trim()));
        return if eigene.trim().is_empty() || eigene.trim() == "1" {
            zahl
        } else {
            format!("{zahl} {}", crate::format::einheit_schoen(eigene.trim()))
        };
    }
    let ohne = einheit.trim().is_empty() || einheit.trim() == "1";
    let Ok(x) = protokoll::dezimalpunkt(text).trim().parse::<f64>() else {
        return anzeige(text);
    };
    if ohne {
        return anzeige(&ohne_nullen(text));
    }
    let lesbar = kuerzer(&crate::format::mit_einheit(x, einheit, 6));
    let zurueck = match crate::eingabe::in_einheit(&lesbar, einheit) {
        crate::eingabe::Umgerechnet::Zahl(t) => {
            protokoll::dezimalpunkt(&t).trim().parse::<f64>().ok()
        }
        _ => None,
    };
    if zurueck.is_some_and(|y| (y - x).abs() <= 1e-5 * x.abs().max(f64::MIN_POSITIVE)) {
        lesbar
    } else {
        format!("{} {einheit}", anzeige(&ohne_nullen(text)))
    }
}

/// Ohne angehängte Nullen in der Zahl vor der Einheit (`2,00000 m` → `2 m`).
fn kuerzer(text: &str) -> String {
    let (zahl, rest) = text.split_once(' ').unwrap_or((text, ""));
    let komma = zahl.contains(',');
    let punkt = zahl.replace(',', ".");
    let kurz = ohne_nullen(&punkt);
    let kurz = if komma { kurz.replace('.', ",") } else { kurz };
    if rest.is_empty() {
        kurz
    } else {
        format!("{kurz} {rest}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zahl_mit_eigener_einheit_ist_lesbar() {
        assert_eq!(mit_einheit("210[GPa]", "Pa"), "210 GPa");
        assert_eq!(mit_einheit("1.5[1]", ""), "1,5");
    }
    use protokoll::{Gitterzelle, GroesseInfo, GroesseName};

    fn zeile(texte: &[Option<&str>]) -> Gitterzeile {
        Gitterzeile {
            gruppe: String::new(),
            art: Gitterart::Groesse(GroesseInfo {
                name: GroesseName::neu("b"),
                einheit: "m".into(),
                beschreibung: "Breite".into(),
                bereich: None,
                wertart: protokoll::Wertart::Positiv,
                herkunft: protokoll::Herkunft::default(),
                menge: protokoll::Wertemenge::default(),
                anschluss: false,
                lauf: protokoll::Laufrolle::Keine,
                formel: None,
                randbedingung_fuer: Vec::new(),
                glied_von: None,
                spalte: None,
            }),
            zellen: texte
                .iter()
                .map(|t| {
                    t.map(|t| Gitterzelle {
                        text: t.to_owned(),
                        zeile: 1,
                        spalte: 1,
                        ausserhalb: false,
                        folge: false,
                        modellwert: None,
                    })
                })
                .collect(),
            folgt: Vec::new(),
            verbunden: Vec::new(),
            nicht_gebraucht: Vec::new(),
            gesetzt_von: Vec::new(),
        }
    }

    #[test]
    fn eingaenge_enden_bei_werten() {
        // a -- b -- c, a gewählt ohne Wert: b fehlt, c hat einen Wert.
        let mut z = vec![zeile(&[None]), zeile(&[None]), zeile(&[Some("1")])];
        z[0].verbunden = vec![1];
        z[1].verbunden = vec![0, 2];
        z[2].verbunden = vec![1];
        assert_eq!(
            eingaenge(&z, 0, 0),
            vec![None, Some(Eingang::Fehlt), Some(Eingang::Gegeben)]
        );
        // Die gewählte Größe hat selbst einen Wert: nichts zu markieren.
        assert_eq!(eingaenge(&z, 2, 0), vec![None; 3]);
    }

    #[test]
    fn filter_und_unterschiede() {
        let z = zeile(&[Some("1"), Some("1")]);
        assert!(passt(&z, "breite m"));
        assert!(!passt(&z, "höhe"));
        assert!(!unterscheidet(&z));
        assert!(unterscheidet(&zeile(&[Some("1"), None])));
        assert!(!sichtbar(&z, "", true));
    }

    #[test]
    fn nachbarn_ueberspringen_verborgene() {
        let s = [true, false, true, true];
        assert_eq!(nachbar(&s, 0, true), Some(2));
        assert_eq!(nachbar(&s, 2, false), Some(0));
        assert_eq!(nachbar(&s, 3, true), None);
    }

    #[test]
    fn zahlen_ohne_nullen() {
        assert_eq!(ohne_nullen("6.000"), "6");
        assert_eq!(ohne_nullen("20.10"), "20.1");
        assert_eq!(ohne_nullen("1.50e3"), "1.50e3");
        assert_eq!(volle_zahl(None), "1");
        assert_eq!(kurz("s1.n"), "n");
    }

    #[test]
    fn werte_mit_einheit() {
        crate::sprache::setze(crate::sprache::Sprache::De);
        assert_eq!(mit_einheit("0.0057575859", "m"), "5,75759 mm");
        assert_eq!(mit_einheit("2.0", "m"), "2 m");
        assert_eq!(mit_einheit("3", "1"), "3");
        assert_eq!(mit_einheit("235e6", "Pa"), "235 MPa");
    }

    #[test]
    fn sortieren() {
        let namen: Vec<String> = ["M10", "M8", "M12"].map(str::to_owned).to_vec();
        let werte = vec![vec![10.0], vec![f64::NAN], vec![12.0]];
        let name = Some(Sortierung {
            spalte: None,
            ab: false,
        });
        assert_eq!(reihenfolge(&namen, &werte, name), vec![1, 0, 2]);
        let wert_ab = Some(Sortierung {
            spalte: Some(0),
            ab: true,
        });
        assert_eq!(reihenfolge(&namen, &werte, wert_ab), vec![2, 0, 1]);
        assert_eq!(reihenfolge(&namen, &werte, None), vec![0, 1, 2]);
        assert_eq!(
            weiter(None, Some(0)),
            Some(Sortierung {
                spalte: Some(0),
                ab: false
            })
        );
        assert_eq!(weiter(wert_ab, Some(0)), None);
    }
}
