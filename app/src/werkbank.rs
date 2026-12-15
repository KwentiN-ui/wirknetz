//! Die Arbeitsfläche eines Fensters: links eine Spalte, in der Mitte das Modell, rechts eine
//! hohe Spalte und unten eine breite Zeile, wie in der heutigen Werkbank. Jedes Seitenfeld
//! lässt sich zuklappen. Die Aufteilung ist ein reiner Wert ([`Felder`]); das Raster
//! daraus rechnet Rust, nicht der Browser.

use dioxus::prelude::*;

/// Ein Seitenfeld der Arbeitsfläche (die Mitte klappt nie zu).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feld {
    /// Die Spalte links.
    Links,
    /// Die hohe Spalte rechts.
    Rechts,
    /// Die Zeile unter der Mitte.
    Unten,
}

/// Breite eines zugeklappten Felds in Pixeln: Platz für den Knopf zum Aufklappen.
const ZU_PX: u16 = 34;
/// Kleinste Größe eines offenen Felds beim Ziehen am Trenner.
pub const KLEINSTE_PX: u16 = 120;
/// Größte Größe eines Felds beim Ziehen am Trenner.
pub const GROESSTE_PX: u16 = 900;

/// Ein Zug am Trenner: welches Feld, Zeigerlage und Größe beim Beginn.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Zug {
    feld: Feld,
    start: f64,
    groesse: f64,
}

impl Zug {
    /// Die neue Größe bei Zeigerlage `jetzt` (x für links/rechts, y für unten): Links wächst
    /// nach rechts, rechts und unten wachsen zur Mitte hin.
    fn groesse(self, jetzt: f64) -> f64 {
        let d = jetzt - self.start;
        match self.feld {
            Feld::Links => self.groesse + d,
            Feld::Rechts | Feld::Unten => self.groesse - d,
        }
    }
}

/// Welche Seitenfelder offen sind und wie groß sie sind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Felder {
    links_zu: bool,
    rechts_zu: bool,
    unten_zu: bool,
    /// Breite links in Pixeln (offen).
    links_px: u16,
    /// Breite rechts in Pixeln (offen).
    rechts_px: u16,
    /// Höhe unten in Pixeln (offen).
    unten_px: u16,
    /// Die gemerkte Höhe unten der anderen Vorwahl; [`Felder::tausche_unten`] vertauscht sie.
    unten_px_andere: u16,
    /// Vor „Bild groß“: welche Felder zu waren (links, rechts, unten).
    vor_gross: Option<(bool, bool, bool)>,
}

impl Default for Felder {
    fn default() -> Self {
        Self {
            links_zu: false,
            rechts_zu: false,
            unten_zu: false,
            links_px: 260,
            rechts_px: 340,
            unten_px: 200,
            unten_px_andere: 200,
            vor_gross: None,
        }
    }
}

impl Felder {
    /// Beim Wechsel der Vorwahl: Die Höhe unten gehört je Vorwahl getrennt (Verläufe in
    /// Fragen, Meldungen in Bauen), damit man nach dem Wechsel nicht neu skalieren muss.
    pub const fn tausche_unten(&mut self) {
        std::mem::swap(&mut self.unten_px, &mut self.unten_px_andere);
    }

    /// Bild groß: alle Seitenfelder zu; noch einmal stellt den Stand davor wieder her (wenn
    /// seither keins aufgeklappt wurde).
    #[must_use]
    pub const fn bild_gross(self) -> Self {
        let mut f = self;
        match self.vor_gross {
            Some((l, r, u)) if self.links_zu && self.rechts_zu && self.unten_zu => {
                (f.links_zu, f.rechts_zu, f.unten_zu) = (l, r, u);
                f.vor_gross = None;
            }
            _ => {
                f.vor_gross = Some((self.links_zu, self.rechts_zu, self.unten_zu));
                (f.links_zu, f.rechts_zu, f.unten_zu) = (true, true, true);
            }
        }
        f
    }

    /// Ob `feld` zugeklappt ist.
    #[must_use]
    pub const fn zu(self, feld: Feld) -> bool {
        match feld {
            Feld::Links => self.links_zu,
            Feld::Rechts => self.rechts_zu,
            Feld::Unten => self.unten_zu,
        }
    }

    /// Klappt `feld` um.
    #[must_use]
    pub const fn umgeklappt(mut self, feld: Feld) -> Self {
        match feld {
            Feld::Links => self.links_zu = !self.links_zu,
            Feld::Rechts => self.rechts_zu = !self.rechts_zu,
            Feld::Unten => self.unten_zu = !self.unten_zu,
        }
        self
    }

    /// Das Zeichen auf dem Knopf zum Klappen: zeigt, wohin das Feld geht.
    #[must_use]
    pub const fn zeichen(self, feld: Feld) -> &'static str {
        match (feld, self.zu(feld)) {
            (Feld::Links, false) | (Feld::Rechts, true) => "◀",
            (Feld::Links, true) | (Feld::Rechts, false) => "▶",
            (Feld::Unten, false) => "▼",
            (Feld::Unten, true) => "▲",
        }
    }

    /// Größe eines offenen Felds in Pixeln.
    #[must_use]
    pub const fn groesse(self, feld: Feld) -> u16 {
        match feld {
            Feld::Links => self.links_px,
            Feld::Rechts => self.rechts_px,
            Feld::Unten => self.unten_px,
        }
    }

    /// Mit neuer Größe für `feld` (am Trenner gezogen), auf [`KLEINSTE_PX`] bis
    /// [`GROESSTE_PX`] begrenzt; ein zugeklappes Feld geht dabei auf.
    #[must_use]
    pub fn mit_groesse(mut self, feld: Feld, px: f64) -> Self {
        let px = px.clamp(f64::from(KLEINSTE_PX), f64::from(GROESSTE_PX));
        // Begrenzt auf u16-Bereich: die Umwandlung verliert nichts.
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "auf KLEINSTE_PX..GROESSTE_PX begrenzt"
        )]
        let px = px.round() as u16;
        match feld {
            Feld::Links => (self.links_px, self.links_zu) = (px, false),
            Feld::Rechts => (self.rechts_px, self.rechts_zu) = (px, false),
            Feld::Unten => (self.unten_px, self.unten_zu) = (px, false),
        }
        self
    }

    /// Das CSS-Raster der Arbeitsfläche: fünf Spalten (links, Trenner, Mitte, Trenner,
    /// rechts) und drei Zeilen (Mitte, Trenner, unten).
    #[must_use]
    pub fn raster(self) -> String {
        let breite = |zu: bool, px: u16| if zu { ZU_PX } else { px };
        format!(
            "grid-template-columns: {}px 1px minmax(0, 1fr) 1px {}px; grid-template-rows: minmax(0, 1fr) 1px {}px;",
            breite(self.links_zu, self.links_px),
            breite(self.rechts_zu, self.rechts_px),
            breite(self.unten_zu, self.unten_px),
        )
    }
}

/// Der Inhalt eines Seitenfelds: Titel und was darin steht.
#[derive(Props, Clone, PartialEq)]
pub struct WerkbankProps {
    /// Aufteilung (gehört dem Fenster).
    felder: Signal<Felder>,
    /// Titel links.
    titel_links: String,
    /// Inhalt links.
    links: Element,
    /// Das Modell in der Mitte.
    mitte: Element,
    /// Titel rechts.
    titel_rechts: String,
    /// Inhalt rechts.
    rechts: Element,
    /// Titel unten.
    titel_unten: String,
    /// Inhalt unten.
    unten: Element,
}

/// Die Arbeitsfläche.
#[component]
pub fn Werkbank(props: WerkbankProps) -> Element {
    let mut felder = props.felder;
    let f = felder();
    let klappe = move |feld: Feld| move |_| felder.set(felder().umgeklappt(feld));
    let klasse = move |feld: Feld, name: &str| {
        if f.zu(feld) {
            format!("feld {name} zu")
        } else {
            format!("feld {name}")
        }
    };
    let klapptitel = t!("Feld zu- oder aufklappen", "Collapse or expand panel");
    let ziehtitel = t!("Ziehen ändert die Größe", "Drag to resize");
    // Ziehen am Trenner: Bewegung und Loslassen hört die ganze Fläche (der Zeiger verlässt den
    // schmalen Trenner gleich).
    let mut zug = use_signal(|| None::<Zug>);
    // Das Ziehen eines Bausteins aus der Bibliothek hört ebenfalls die ganze Fläche.
    let fenster = try_use_context::<crate::fenster::Fensterzustand>();
    let beginne = move |feld: Feld| {
        move |e: Event<PointerData>| {
            e.prevent_default();
            let p = e.client_coordinates();
            let start = if feld == Feld::Unten { p.y } else { p.x };
            let z = Zug {
                feld,
                start,
                groesse: f64::from(felder.peek().groesse(feld)),
            };
            zug.set(Some(z));
            crate::zug::folge(
                move |x, y| {
                    let jetzt = if z.feld == Feld::Unten { y } else { x };
                    let neu = felder.peek().mit_groesse(z.feld, z.groesse(jetzt));
                    if neu != *felder.peek() {
                        felder.set(neu);
                    }
                },
                move || zug.set(None),
            );
        }
    };
    let ziehe = move |e: Event<PointerData>| {
        if let Some(f) = fenster {
            let p = e.client_coordinates();
            crate::bauen::bibliothek::bewegt(f, p.x, p.y);
        }
    };
    let klasse_flaeche = if zug().is_some() {
        "werkbank zieht"
    } else {
        "werkbank"
    };
    rsx! {
        div { class: klasse_flaeche, style: f.raster(),
            onpointermove: ziehe,
            onpointerup: move |_| {
                zug.set(None);
                if let Some(f) = fenster {
                    crate::bauen::bibliothek::ende(f);
                }
            },
            onpointerleave: move |_| {
                if let Some(f) = fenster {
                    crate::bauen::bibliothek::ende(f);
                }
            },
            section { class: klasse(Feld::Links, "links"),
                div { class: "feld-kopf",
                    span { class: "feld-titel", "{props.titel_links}" }
                    button { r#type: "button", class: "klappe", title: klapptitel, onclick: klappe(Feld::Links), "{f.zeichen(Feld::Links)}" }
                }
                div { class: "feld-inhalt", {props.links} }
            }
            div { class: "trenner senkrecht links", title: ziehtitel, onpointerdown: beginne(Feld::Links) }
            section { class: "feld mitte", {props.mitte} }
            div { class: "trenner senkrecht rechts", title: ziehtitel, onpointerdown: beginne(Feld::Rechts) }
            section { class: klasse(Feld::Rechts, "rechts"),
                div { class: "feld-kopf",
                    button { r#type: "button", class: "klappe", title: klapptitel, onclick: klappe(Feld::Rechts), "{f.zeichen(Feld::Rechts)}" }
                    span { class: "feld-titel", "{props.titel_rechts}" }
                }
                div { class: "feld-inhalt", {props.rechts} }
            }
            div { class: "trenner waagrecht", title: ziehtitel, onpointerdown: beginne(Feld::Unten) }
            section { class: klasse(Feld::Unten, "unten"),
                div { class: "feld-kopf",
                    span { class: "feld-titel", "{props.titel_unten}" }
                    button { r#type: "button", class: "klappe", title: klapptitel, onclick: klappe(Feld::Unten), "{f.zeichen(Feld::Unten)}" }
                }
                div { class: "feld-inhalt", {props.unten} }
            }
            if fenster.is_some() {
                crate::bauen::bibliothek::Geist {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zugeklappt_bleibt_nur_der_knopf() {
        let f = Felder::default()
            .umgeklappt(Feld::Links)
            .umgeklappt(Feld::Unten);
        assert!(f.zu(Feld::Links) && f.zu(Feld::Unten) && !f.zu(Feld::Rechts));
        let r = f.raster();
        assert!(r.starts_with(&format!("grid-template-columns: {ZU_PX}px 1px")));
        assert!(r.ends_with(&format!("{ZU_PX}px;")));
        assert_eq!(
            f.umgeklappt(Feld::Links).umgeklappt(Feld::Unten),
            Felder::default()
        );
    }

    #[test]
    fn ziehen_am_trenner() {
        let z = Zug {
            feld: Feld::Unten,
            start: 700.0,
            groesse: 200.0,
        };
        // Nach oben ziehen macht das untere Feld größer.
        let f = Felder::default().mit_groesse(Feld::Unten, z.groesse(500.0));
        assert_eq!(f.groesse(Feld::Unten), 400);
        // Begrenzt, und ein zugeklapptes Feld geht auf.
        let f = f.umgeklappt(Feld::Unten).mit_groesse(Feld::Unten, 5.0);
        assert!(!f.zu(Feld::Unten));
        // Bild groß und zurück.
        let g = Felder::default().umgeklappt(Feld::Rechts).bild_gross();
        assert!(g.zu(Feld::Links) && g.zu(Feld::Rechts) && g.zu(Feld::Unten));
        let z = g.bild_gross();
        assert!(!z.zu(Feld::Links) && z.zu(Feld::Rechts) && !z.zu(Feld::Unten));
        assert_eq!(f.groesse(Feld::Unten), KLEINSTE_PX);
        let mut h = Felder::default().mit_groesse(Feld::Unten, 400.0);
        h.tausche_unten();
        assert_eq!(h.groesse(Feld::Unten), 200);
        h.tausche_unten();
        assert_eq!(h.groesse(Feld::Unten), 400);
        let links = Zug {
            feld: Feld::Links,
            start: 100.0,
            groesse: 260.0,
        };
        assert!((links.groesse(150.0) - 310.0).abs() < 1e-9);
    }
}
