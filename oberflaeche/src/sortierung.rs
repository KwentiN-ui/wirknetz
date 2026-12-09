//! Sortieren einer Katalogtabelle (Scheibe 6, A2): Klick auf einen Spaltenkopf ordnet nur
//! die Anzeige um, der Text bleibt, wie er ist. Gemerkt je Katalog im Speicher des Browsers.

use leptos::prelude::*;

/// Wonach die Tabelle sortiert ist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Sortspalte {
    /// Der Zeilenname.
    Name,
    /// Eine Spalte des Katalogs, nach Größe.
    Wert(String),
    /// Eine gesuchte Größe der Frage je Zeile.
    Gesucht(String),
    /// Ein Nachweis der Frage je Zeile.
    Nachweis(String),
}

/// Sortierung: Spalte und aufsteigend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Sortierung {
    pub(crate) spalte: Sortspalte,
    pub(crate) auf: bool,
}

impl Sortierung {
    /// Text für den Speicher: `name|auf`, `w:F|ab`, `g:x|auf`, `n:N|ab`.
    pub(crate) fn als_text(&self) -> String {
        let s = match &self.spalte {
            Sortspalte::Name => "name".to_owned(),
            Sortspalte::Wert(g) => format!("w:{g}"),
            Sortspalte::Gesucht(g) => format!("g:{g}"),
            Sortspalte::Nachweis(n) => format!("n:{n}"),
        };
        format!("{s}|{}", if self.auf { "auf" } else { "ab" })
    }

    /// Umkehrung von [`Sortierung::als_text`].
    pub(crate) fn aus_text(t: &str) -> Option<Self> {
        let (s, r) = t.rsplit_once('|')?;
        let auf = match r {
            "auf" => true,
            "ab" => false,
            _ => return None,
        };
        let spalte = if s == "name" {
            Sortspalte::Name
        } else {
            let (art, name) = s.split_once(':')?;
            let name = name.to_owned();
            match art {
                "w" => Sortspalte::Wert(name),
                "g" => Sortspalte::Gesucht(name),
                "n" => Sortspalte::Nachweis(name),
                _ => return None,
            }
        };
        Some(Self { spalte, auf })
    }
}

/// Nach einem Klick auf `spalte`: erst aufsteigend, dann absteigend, dann wieder die
/// Reihenfolge des Texts.
pub(crate) fn nach_klick(alt: Option<&Sortierung>, spalte: Sortspalte) -> Option<Sortierung> {
    match alt {
        Some(a) if a.spalte == spalte && a.auf => Some(Sortierung { spalte, auf: false }),
        Some(a) if a.spalte == spalte => None,
        _ => Some(Sortierung { spalte, auf: true }),
    }
}

/// Ordnung zweier Zeilennamen, natürlich: Ziffernfolgen nach Wert (`M6` vor `M10`,
/// `6204` vor `16004`), der Rest nach Text.
fn namen_ordnung(links: &str, rechts: &str) -> std::cmp::Ordering {
    fn stuecke(s: &str) -> Vec<(bool, &str)> {
        let mut v = Vec::new();
        let mut anfang = 0;
        let mut ziffer = None;
        for (i, c) in s.char_indices() {
            let z = c.is_ascii_digit();
            if ziffer.is_some_and(|alt| alt != z) {
                v.push((ziffer == Some(true), s.get(anfang..i).unwrap_or_default()));
                anfang = i;
            }
            ziffer = Some(z);
        }
        if anfang < s.len() {
            v.push((ziffer == Some(true), s.get(anfang..).unwrap_or_default()));
        }
        v
    }
    let (vorn, hinten) = (stuecke(links), stuecke(rechts));
    for (eins, zwei) in vorn.iter().zip(&hinten) {
        let ordnung = match (eins, zwei) {
            ((true, l), (true, r)) => {
                let (l, r) = (l.trim_start_matches('0'), r.trim_start_matches('0'));
                l.len().cmp(&r.len()).then_with(|| l.cmp(r))
            }
            ((_, l), (_, r)) => l.cmp(r),
        };
        if ordnung.is_ne() {
            return ordnung;
        }
    }
    vorn.len().cmp(&hinten.len())
}

/// Reihenfolge der Zeilen (als Nummern in `namen`) nach `sortierung`; `wert(i)` ist die
/// Zahl der Zeile `i` in der Sortierspalte. Zeilen ohne Zahl stehen immer unten, gleiche
/// behalten die Reihenfolge des Texts.
pub(crate) fn reihenfolge(
    namen: &[String],
    sortierung: Option<&Sortierung>,
    wert: impl Fn(usize) -> Option<f64>,
) -> Vec<usize> {
    let Some(s) = sortierung else {
        return (0..namen.len()).collect();
    };
    if s.spalte == Sortspalte::Name {
        let mut nr: Vec<(usize, &String)> = namen.iter().enumerate().collect();
        nr.sort_by(|a, b| namen_ordnung(a.1, b.1));
        if !s.auf {
            nr.reverse();
        }
        return nr.into_iter().map(|(i, _)| i).collect();
    }
    let mut werte: Vec<(usize, Option<f64>)> = (0..namen.len())
        .map(|i| (i, wert(i).filter(|x| x.is_finite())))
        .collect();
    werte.sort_by(|a, b| match (a.1, b.1) {
        (Some(x), Some(y)) if s.auf => x.total_cmp(&y),
        (Some(x), Some(y)) => y.total_cmp(&x),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    });
    werte.into_iter().map(|(i, _)| i).collect()
}

/// Zeichen am Spaltenkopf: ▲ aufsteigend, ▼ absteigend, sonst nichts.
pub(crate) fn zeichen(s: Option<&Sortierung>, spalte: &Sortspalte) -> &'static str {
    match s {
        Some(s) if &s.spalte == spalte && s.auf => " ▲",
        Some(s) if &s.spalte == spalte => " ▼",
        _ => "",
    }
}

fn speicher() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// Die gemerkte Sortierung unter `schluessel`.
pub(crate) fn gemerkt(schluessel: &str) -> Option<Sortierung> {
    speicher()?
        .get_item(schluessel)
        .ok()
        .flatten()
        .and_then(|t| Sortierung::aus_text(&t))
}

/// Merkt die Sortierung (oder vergisst sie).
pub(crate) fn merke(schluessel: &str, s: Option<&Sortierung>) {
    if let Some(sp) = speicher() {
        let _ = match s {
            Some(s) => sp.set_item(schluessel, &s.als_text()),
            None => sp.remove_item(schluessel),
        };
    }
}

/// Ordnet die Zeilen `tr[data-katalog-zeile]` im `tbody` nach `namen` um (nur die Anzeige).
/// Die Zeile mit dem Fokus (etwa das Namensfeld einer neuen Zeile) bleibt liegen, die
/// anderen ordnen sich um sie: Verschieben nähme ihr den Fokus (D4).
pub(crate) fn ordne_zeilen(tbody: &web_sys::HtmlElement, namen: &[&str]) {
    use web_sys::wasm_bindgen::JsCast as _;
    let kinder = tbody.children();
    let zeilen: Vec<web_sys::Element> = (0..kinder.length())
        .filter_map(|i| kinder.item(i))
        .filter(|e| e.has_attribute("data-katalog-zeile"))
        .collect();
    let folge: Vec<&web_sys::Element> = namen
        .iter()
        .filter_map(|n| {
            zeilen
                .iter()
                .find(|z| z.get_attribute("data-katalog-zeile").as_deref() == Some(*n))
        })
        .collect();
    let jetzt: Vec<&web_sys::Element> = zeilen.iter().collect();
    if folge == jetzt {
        return;
    }
    let aktiv = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.active_element());
    let anker = folge
        .iter()
        .position(|z| {
            aktiv
                .as_ref()
                .is_some_and(|a| z.contains(Some(a.unchecked_ref())))
        })
        .unwrap_or(0);
    let Some(anker_zeile) = folge.get(anker) else {
        return;
    };
    let anker_knoten: &web_sys::Node = anker_zeile.unchecked_ref();
    for z in folge.iter().take(anker) {
        let _ = tbody.insert_before(z.unchecked_ref(), Some(anker_knoten));
    }
    let mut nach: web_sys::Node = anker_knoten.clone();
    for z in folge.iter().skip(anker + 1) {
        let _ = tbody.insert_before(z.unchecked_ref(), nach.next_sibling().as_ref());
        nach = (*z).clone().unchecked_into();
    }
}

/// Klick auf einen Spaltenkopf: Knöpfe darin (etwa Spalte entfernen) sortieren nicht.
pub(crate) fn kopf_klick(
    sortierung: RwSignal<Option<Sortierung>>,
    spalte: Sortspalte,
) -> impl Fn(leptos::ev::MouseEvent) + Clone + 'static {
    move |ev: leptos::ev::MouseEvent| {
        use web_sys::wasm_bindgen::JsCast as _;
        let im_knopf = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .and_then(|e| e.closest("button, input").ok().flatten())
            .is_some();
        if im_knopf {
            return;
        }
        let neu = sortierung.with_untracked(|s| nach_klick(s.as_ref(), spalte.clone()));
        sortierung.set(neu);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn namen(n: &[&str]) -> Vec<String> {
        n.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn text_hin_und_zurueck() {
        for s in [
            Sortierung {
                spalte: Sortspalte::Name,
                auf: true,
            },
            Sortierung {
                spalte: Sortspalte::Wert("C|x".to_owned()),
                auf: false,
            },
            Sortierung {
                spalte: Sortspalte::Nachweis("f.Grenze".to_owned()),
                auf: true,
            },
        ] {
            assert_eq!(Sortierung::aus_text(&s.als_text()), Some(s));
        }
    }

    #[test]
    fn klick_auf_ab_aus() {
        let w = Sortspalte::Wert("C".to_owned());
        let a = nach_klick(None, w.clone());
        assert_eq!(a.as_ref().map(|s| s.auf), Some(true));
        let b = nach_klick(a.as_ref(), w.clone());
        assert_eq!(b.as_ref().map(|s| s.auf), Some(false));
        assert_eq!(nach_klick(b.as_ref(), w), None);
    }

    #[test]
    fn werte_sortiert_fehlende_unten() {
        let n = namen(&["a", "b", "c", "d"]);
        let w = [Some(3.0), None, Some(1.0), Some(2.0)];
        let auf = Sortierung {
            spalte: Sortspalte::Gesucht("x".to_owned()),
            auf: true,
        };
        assert_eq!(reihenfolge(&n, Some(&auf), |i| w[i]), vec![2, 3, 0, 1]);
        let ab = Sortierung { auf: false, ..auf };
        assert_eq!(reihenfolge(&n, Some(&ab), |i| w[i]), vec![0, 3, 2, 1]);
        assert_eq!(reihenfolge(&n, None, |i| w[i]), vec![0, 1, 2, 3]);
    }

    #[test]
    fn namen_nach_zahl() {
        let n = namen(&["16004", "6204", "M10x1,5", "6005", "M8", "M10"]);
        let s = Sortierung {
            spalte: Sortspalte::Name,
            auf: true,
        };
        assert_eq!(reihenfolge(&n, Some(&s), |_| None), vec![3, 1, 0, 4, 5, 2]);
    }
}
