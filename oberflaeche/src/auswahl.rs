//! Die gemeinsame Auswahl der Fragen-Werkbank: Größen (eine oder mehrere), ein Nachweis oder
//! ein Block. Alle Werkzeuge lesen und setzen sie, überall gleich markiert. Sie steht in der
//! Adresse (`auswahl=g:b&auswahl=g:h`, `auswahl=n:Spannung`, `auswahl=b:Querkraft`); ein
//! Wechsel ersetzt nur den Eintrag im Verlauf des Browsers und scrollt nicht.

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_location, use_navigate, use_query_map};
use leptos_router::params::ParamsMap;
use protokoll::{BlockName, GroesseName};

/// Schlüssel der Auswahl in der Adresse.
pub(crate) const AUSWAHL_SCHLUESSEL: &str = "auswahl";

/// Ein Eintrag der Auswahl.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Gewaehlt {
    /// Eine Größe.
    Groesse(GroesseName),
    /// Ein Nachweis (Ungleichungs-Block).
    Nachweis(BlockName),
    /// Ein Block.
    Block(BlockName),
}

impl Gewaehlt {
    /// Wert in der Adresse: `g:<Größe>`, `n:<Nachweis>`, `b:<Block>`.
    pub(crate) fn als_wert(&self) -> String {
        match self {
            Self::Groesse(g) => format!("g:{g}"),
            Self::Nachweis(n) => format!("n:{n}"),
            Self::Block(b) => format!("b:{b}"),
        }
    }

    /// Liest einen Wert der Adresse; Unlesbares ist keine Auswahl.
    pub(crate) fn aus_wert(wert: &str) -> Option<Self> {
        let (art, name) = wert.split_once(':')?;
        if name.is_empty() {
            return None;
        }
        match art {
            "g" => Some(Self::Groesse(GroesseName::neu(name))),
            "n" => Some(Self::Nachweis(BlockName::neu(name))),
            "b" => Some(Self::Block(BlockName::neu(name))),
            _ => None,
        }
    }

    /// Die Größe, wenn der Eintrag eine ist.
    pub(crate) fn groesse(&self) -> Option<&GroesseName> {
        match self {
            Self::Groesse(g) => Some(g),
            Self::Nachweis(_) | Self::Block(_) => None,
        }
    }
}

/// Die Auswahl einer Adresse, ohne Doppelte, in der Reihenfolge der Adresse.
pub(crate) fn aus_abfrage(abfrage: &ParamsMap) -> Vec<Gewaehlt> {
    let mut liste: Vec<Gewaehlt> = Vec::new();
    for w in abfrage.get_all(AUSWAHL_SCHLUESSEL).unwrap_or_default() {
        if let Some(g) = Gewaehlt::aus_wert(&w)
            && !liste.contains(&g)
        {
            liste.push(g);
        }
    }
    liste
}

/// Die neue Auswahl nach einem Klick auf `g`. Ohne `dazu` ersetzt der Klick die Auswahl
/// (ein zweiter Klick auf die einzige gewählte hebt sie auf); mit `dazu` (Strg oder
/// Umschalt) kommt eine Größe hinzu oder geht weg. Nachweis und Block stehen immer allein:
/// sie mischen sich nicht mit Größen.
pub(crate) fn nach_klick(alt: &[Gewaehlt], g: Gewaehlt, dazu: bool) -> Vec<Gewaehlt> {
    let nur_groessen = alt.iter().all(|a| a.groesse().is_some());
    if dazu && g.groesse().is_some() && nur_groessen {
        let mut neu = alt.to_vec();
        if let Some(i) = neu.iter().position(|a| *a == g) {
            neu.remove(i);
        } else {
            neu.push(g);
        }
        return neu;
    }
    if alt.len() == 1 && alt.first() == Some(&g) {
        return Vec::new();
    }
    vec![g]
}

/// Was ein Wechsel der Auswahl sonst noch an der Adresse ändert (etwa die x-Achse des
/// Verlaufs), bevor sie geschrieben wird.
pub(crate) type Nachher = std::sync::Arc<dyn Fn(&[Gewaehlt], &mut ParamsMap) + Send + Sync>;

/// Der Zugang aller Werkzeuge zur Auswahl. Die Werkbank stellt ihn bereit.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Auswahl {
    /// Die Auswahl der Adresse.
    pub(crate) liste: Memo<Vec<Gewaehlt>>,
    /// Bitte um eine neue Auswahl; die Werkbank schreibt sie in die Adresse.
    bitte: RwSignal<Option<Vec<Gewaehlt>>>,
    /// Größe unter dem Zeiger, in allen Werkzeugen gleich hervorgehoben.
    pub(crate) zeiger: RwSignal<Option<GroesseName>>,
}

impl Auswahl {
    /// Liest die Auswahl aus der Adresse, schreibt Bitten zurück und stellt sie bereit.
    /// `nachher` ändert beim Schreiben weitere Schlüssel der Adresse.
    pub(crate) fn bereitstellen(nachher: Option<Nachher>) -> Self {
        let abfrage = use_query_map();
        let ort = use_location();
        let navigate = use_navigate();
        let liste = Memo::new(move |_| abfrage.with(aus_abfrage));
        let bitte = RwSignal::new(None::<Vec<Gewaehlt>>);
        Effect::new(move |_| {
            let Some(neu) = bitte.get() else {
                return;
            };
            bitte.set(None);
            let mut q = abfrage.get_untracked();
            q.remove(AUSWAHL_SCHLUESSEL);
            for g in &neu {
                q.insert(AUSWAHL_SCHLUESSEL, g.als_wert());
            }
            if let Some(n) = &nachher {
                n(&neu, &mut q);
            }
            let pfad = ort.pathname.get_untracked();
            navigate(
                &format!("{pfad}{}", q.to_query_string()),
                NavigateOptions {
                    replace: true,
                    scroll: false,
                    ..NavigateOptions::default()
                },
            );
        });
        let a = Self {
            liste,
            bitte,
            zeiger: RwSignal::new(None),
        };
        provide_context(a);
        a
    }

    /// Setzt die Auswahl.
    pub(crate) fn setze(&self, neu: Vec<Gewaehlt>) {
        if self.liste.with_untracked(|l| *l != neu) {
            self.bitte.set(Some(neu));
        }
    }

    /// Ein Klick auf `g`; `dazu` bei Strg oder Umschalt.
    pub(crate) fn klick(&self, g: Gewaehlt, dazu: bool) {
        let neu = self.liste.with_untracked(|l| nach_klick(l, g, dazu));
        self.setze(neu);
    }

    /// Ein Klick aus einem Mausereignis.
    pub(crate) fn klick_maus(&self, g: Gewaehlt, ev: &leptos::ev::MouseEvent) {
        self.klick(g, ev.ctrl_key() || ev.shift_key() || ev.meta_key());
    }

    /// `true`, wenn die Größe gewählt ist (verfolgt).
    pub(crate) fn hat_groesse(&self, g: &GroesseName) -> bool {
        self.liste
            .with(|l| l.iter().any(|a| a.groesse() == Some(g)))
    }

    /// `true`, wenn der Nachweis gewählt ist (verfolgt).
    pub(crate) fn hat_nachweis(&self, n: &BlockName) -> bool {
        self.liste.with(|l| {
            l.iter()
                .any(|a| matches!(a, Gewaehlt::Nachweis(x) if x == n))
        })
    }

    /// Die gewählten Größen (verfolgt).
    pub(crate) fn groessen(&self) -> Vec<GroesseName> {
        self.liste
            .with(|l| l.iter().filter_map(Gewaehlt::groesse).cloned().collect())
    }

    /// Der gewählte Nachweis (verfolgt).
    pub(crate) fn nachweis(&self) -> Option<BlockName> {
        self.liste.with(|l| {
            l.iter().find_map(|a| match a {
                Gewaehlt::Nachweis(n) => Some(n.clone()),
                Gewaehlt::Groesse(_) | Gewaehlt::Block(_) => None,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(n: &str) -> Gewaehlt {
        Gewaehlt::Groesse(GroesseName::neu(n))
    }

    #[test]
    fn auswahl_geht_durch_die_adresse() {
        let mut q = ParamsMap::new();
        for w in ["g:b", "g:h", "g:b", "x:y", "g:", "n:Spannung nachweis"] {
            q.insert(AUSWAHL_SCHLUESSEL, w.to_owned());
        }
        let l = aus_abfrage(&q);
        assert_eq!(
            l,
            vec![
                g("b"),
                g("h"),
                Gewaehlt::Nachweis(BlockName::neu("Spannung nachweis"))
            ]
        );
        for a in &l {
            assert_eq!(Gewaehlt::aus_wert(&a.als_wert()).as_ref(), Some(a));
        }
    }

    #[test]
    fn klick_ersetzt_strg_klick_ergaenzt() {
        let n = Gewaehlt::Nachweis(BlockName::neu("N"));
        assert_eq!(nach_klick(&[], g("b"), false), vec![g("b")]);
        assert_eq!(nach_klick(&[g("b")], g("b"), false), vec![]);
        assert_eq!(nach_klick(&[g("b")], g("h"), false), vec![g("h")]);
        assert_eq!(nach_klick(&[g("b")], g("h"), true), vec![g("b"), g("h")]);
        assert_eq!(nach_klick(&[g("b"), g("h")], g("b"), true), vec![g("h")]);
        // Nachweis steht allein.
        assert_eq!(nach_klick(&[g("b")], n.clone(), true), vec![n.clone()]);
        assert_eq!(
            nach_klick(std::slice::from_ref(&n), g("b"), true),
            vec![g("b")]
        );
    }
}
