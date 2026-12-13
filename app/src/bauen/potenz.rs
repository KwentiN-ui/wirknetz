//! Exponenten aus einer Formel, die ein Produkt von Potenzen ist (etwa
//! `f = F*l^3/(48*E*I)`): für das Senken einer Formel zur Stärke oder Waage im Bild.
//!
//! Nur Produkte, Quotienten, Klammern und Potenzen mit Zahlen als Exponent; Zahlen als
//! Faktoren fallen weg. Alles andere (Summen, Funktionen) gibt `None`: Dann ist die Formel
//! kein Potenzgesetz, und die Leiter nimmt die Größen ohne Exponenten.

use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
enum Zeichen {
    Name(String),
    Zahl(f64),
    Mal,
    Durch,
    Hoch,
    Minus,
    Auf,
    Zu,
    Gleich,
}

fn zerlege(text: &str) -> Option<Vec<Zeichen>> {
    let mut aus = Vec::new();
    let zeichen: Vec<char> = text.chars().collect();
    let mut i = 0;
    while let Some(&c) = zeichen.get(i) {
        match c {
            ' ' | '\t' => i += 1,
            '*' => {
                aus.push(Zeichen::Mal);
                i += 1;
            }
            '/' => {
                aus.push(Zeichen::Durch);
                i += 1;
            }
            '^' => {
                aus.push(Zeichen::Hoch);
                i += 1;
            }
            '-' => {
                aus.push(Zeichen::Minus);
                i += 1;
            }
            '(' => {
                aus.push(Zeichen::Auf);
                i += 1;
            }
            ')' => {
                aus.push(Zeichen::Zu);
                i += 1;
            }
            '=' => {
                aus.push(Zeichen::Gleich);
                i += 1;
            }
            c if c.is_ascii_digit() || c == '.' => {
                let start = i;
                while zeichen
                    .get(i)
                    .is_some_and(|c| c.is_ascii_digit() || *c == '.' || *c == 'e' || *c == 'E')
                {
                    // Exponent einer Zahl wie 1e-3.
                    if matches!(zeichen.get(i), Some('e' | 'E'))
                        && matches!(zeichen.get(i + 1), Some('-' | '+'))
                    {
                        i += 1;
                    }
                    i += 1;
                }
                let t: String = zeichen.get(start..i)?.iter().collect();
                aus.push(Zeichen::Zahl(t.parse().ok()?));
            }
            c if c.is_alphabetic() || c == '_' => {
                let start = i;
                while zeichen
                    .get(i)
                    .is_some_and(|c| c.is_alphanumeric() || *c == '_' || *c == '.')
                {
                    i += 1;
                }
                aus.push(Zeichen::Name(zeichen.get(start..i)?.iter().collect()));
            }
            _ => return None,
        }
    }
    Some(aus)
}

struct Leser {
    zeichen: Vec<Zeichen>,
    stelle: usize,
}

impl Leser {
    fn naechstes(&self) -> Option<&Zeichen> {
        self.zeichen.get(self.stelle)
    }

    fn nimm(&mut self) -> Option<Zeichen> {
        let z = self.zeichen.get(self.stelle).cloned();
        self.stelle += 1;
        z
    }

    /// Produkt: Faktor ((* | /) Faktor)*.
    fn produkt(&mut self) -> Option<BTreeMap<String, f64>> {
        let mut gesamt = self.potenz()?;
        loop {
            let vorzeichen = match self.naechstes() {
                Some(Zeichen::Mal) => 1.0,
                Some(Zeichen::Durch) => -1.0,
                _ => return Some(gesamt),
            };
            self.stelle += 1;
            for (g, e) in self.potenz()? {
                *gesamt.entry(g).or_insert(0.0) += vorzeichen * e;
            }
        }
    }

    /// Potenz: Grund (^ Zahl)?.
    fn potenz(&mut self) -> Option<BTreeMap<String, f64>> {
        let grund = match self.nimm()? {
            Zeichen::Name(n) => BTreeMap::from([(n, 1.0)]),
            Zeichen::Zahl(_) => BTreeMap::new(),
            Zeichen::Auf => {
                let innen = self.produkt()?;
                (self.nimm()? == Zeichen::Zu).then_some(())?;
                innen
            }
            _ => return None,
        };
        if self.naechstes() != Some(&Zeichen::Hoch) {
            return Some(grund);
        }
        self.stelle += 1;
        let e = self.exponent()?;
        Some(grund.into_iter().map(|(g, x)| (g, x * e)).collect())
    }

    /// Exponent: Zahl, -Zahl oder (-Zahl) oder (Zahl/Zahl).
    fn exponent(&mut self) -> Option<f64> {
        match self.nimm()? {
            Zeichen::Zahl(z) => Some(z),
            Zeichen::Minus => match self.nimm()? {
                Zeichen::Zahl(z) => Some(-z),
                _ => None,
            },
            Zeichen::Auf => {
                let mut wert = self.exponent()?;
                if self.naechstes() == Some(&Zeichen::Durch) {
                    self.stelle += 1;
                    let nenner = self.exponent()?;
                    if nenner == 0.0 {
                        return None;
                    }
                    wert /= nenner;
                }
                (self.nimm()? == Zeichen::Zu).then_some(wert)
            }
            _ => None,
        }
    }
}

/// Exponenten der Größen einer Gleichung `links = rechts`, beide Seiten Produkte von
/// Potenzen, als Potenzgesetz „Produkt bleibt gleich“: rechts minus links. Reihenfolge
/// wie im Text, Größen mit Exponent 0 fallen weg.
#[must_use]
pub fn exponenten(formel: &str) -> Option<Vec<(String, f64)>> {
    let zeichen = zerlege(formel)?;
    let gleich = zeichen.iter().position(|z| *z == Zeichen::Gleich)?;
    let mut links = Leser {
        zeichen: zeichen.get(..gleich)?.to_vec(),
        stelle: 0,
    };
    let mut rechts = Leser {
        zeichen: zeichen.get(gleich + 1..)?.to_vec(),
        stelle: 0,
    };
    let l = links.produkt()?;
    let r = rechts.produkt()?;
    if links.stelle != links.zeichen.len() || rechts.stelle != rechts.zeichen.len() {
        return None;
    }
    let mut reihe: Vec<String> = Vec::new();
    for z in &zeichen {
        if let Zeichen::Name(n) = z
            && !reihe.contains(n)
        {
            reihe.push(n.clone());
        }
    }
    let liste: Vec<(String, f64)> = reihe
        .into_iter()
        .map(|g| {
            let e = r.get(&g).copied().unwrap_or(0.0) - l.get(&g).copied().unwrap_or(0.0);
            (g, e)
        })
        .filter(|(_, e)| e.abs() > 1e-12)
        .collect();
    (!liste.is_empty()).then_some(liste)
}

#[cfg(test)]
mod tests {
    use super::exponenten;

    #[test]
    fn biegung_eines_balkens() {
        let e = exponenten("f = F*l^3/(48*E*I)").unwrap_or_default();
        assert_eq!(
            e,
            vec![
                ("f".to_owned(), -1.0),
                ("F".to_owned(), 1.0),
                ("l".to_owned(), 3.0),
                ("E".to_owned(), -1.0),
                ("I".to_owned(), -1.0),
            ]
        );
    }

    #[test]
    fn negative_und_gebrochene_exponenten() {
        let e = exponenten("y = a^-2 * b^(1/2) / 4").unwrap_or_default();
        assert_eq!(
            e,
            vec![
                ("y".to_owned(), -1.0),
                ("a".to_owned(), -2.0),
                ("b".to_owned(), 0.5),
            ]
        );
    }

    #[test]
    fn summe_ist_kein_potenzgesetz() {
        assert_eq!(exponenten("y = a + b"), None);
        assert_eq!(exponenten("y = sqrt(a)"), None);
        assert_eq!(exponenten("sig <= 180"), None);
    }
}
