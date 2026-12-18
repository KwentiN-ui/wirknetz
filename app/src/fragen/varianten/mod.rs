//! Die Variantentabelle (V4): Steht eine Variantentabelle oder eine Größe mit Wertemenge
//! unter `range` oder `optimize`, ist die Antwort eine Tabelle mit einer Zeile je
//! Kombination: Achsen, stetig optimierte und gesuchte Größen, das Ziel mit Abstand zum
//! besten, je Nachweis die Auslastung. Darunter grau die unzulässigen und die ohne Lösung
//! mit ihrem Grund. Ein Klick auf eine Zeile macht sie zum Arbeitspunkt: Ihre Werte gehen
//! in die Frage (Wahl der Tabellen, Werte der Achsengrößen und der stetig optimierten), und
//! alles übrige (Ergebnis, Bild, Einfluss, Rechengang, Verläufe) zeigt diese Variante. Die
//! Tabelle rechnet mit der Frage ohne diese Werte ([`Frage::ohne_achsenwerte`]) und bleibt
//! deshalb stehen, während man durch die Zeilen klickt.

pub mod tabelle;
mod vergleich;

pub use self::vergleich::Variantenwerkzeug;

use std::cell::RefCell;
use std::rc::Rc;

use dioxus::prelude::*;
use protokoll::{
    Achsenwert, DateiPfad, Frage, GroesseName, Nachweiswert, Ordnerstand, VariantenAnfrage,
    Variantenantwort, Variantenumfang, Variantenzeile,
};

use self::tabelle::{Klasse, Sortierung, Spalte};
use super::{Fragelage, Fragestand};
use crate::arbeit::{Abfrage, Fortschritt, Rechnung, use_abfrage, use_rechnung_in_wenn};
use crate::format;
use crate::projekt::OrdnerZeiger;

/// Ergebnis der Variantensuche mit der Anfrage, auf die es antwortet.
pub type Variantenergebnis = Option<Result<(VariantenAnfrage, Variantenantwort), String>>;

/// Zustand der Variantentabelle im Fenster (überlebt Sprach- und Vorwahlwechsel).
#[derive(Clone, Copy)]
pub struct Variantenstand {
    /// Die zuletzt gerechnete Tabelle.
    pub rechnung: Rechnung<Variantenergebnis>,
    /// Die Zeile, die Arbeitspunkt ist (ihre Achsenwerte), mit ihrer Datei; `None`: die
    /// beste (bei `range` die erste mit Lösung).
    pub gewaehlt: Signal<Option<(DateiPfad, Vec<Achsenwert>)>>,
    /// Sortierung der Tabelle.
    pub sortierung: Signal<Sortierung>,
    /// Nur zulässige Zeilen zeigen.
    pub nur_zulaessige: Signal<bool>,
    /// Ausgeblendete Spalten ([`Spalte::schluessel`]).
    pub verborgen: Signal<Vec<String>>,
    /// Angeheftete Zeilen (ihre Achsenwerte) mit ihrer Datei: oben in der Tabelle und
    /// nebeneinander im Werkzeug „Varianten“.
    pub angeheftet: Signal<Vec<(DateiPfad, Vec<Achsenwert>)>>,
}

impl Variantenstand {
    /// Leer (kein Hook).
    #[must_use]
    pub fn neu() -> Self {
        Self {
            rechnung: Rechnung::neu(),
            gewaehlt: Signal::new(None),
            sortierung: Signal::new(Sortierung::default()),
            nur_zulaessige: Signal::new(false),
            verborgen: Signal::new(Vec::new()),
            angeheftet: Signal::new(Vec::new()),
        }
    }

    /// Die angehefteten Zeilen der Datei `datei`, in der Reihenfolge des Anheftens.
    #[must_use]
    pub fn angeheftete(&self, datei: Option<&DateiPfad>) -> Vec<Vec<Achsenwert>> {
        self.angeheftet
            .read()
            .iter()
            .filter(|(d, _)| Some(d) == datei)
            .map(|(_, w)| w.clone())
            .collect()
    }

    /// Heftet eine Zeile an oder löst sie.
    pub fn hefte(mut self, datei: DateiPfad, wahl: Vec<Achsenwert>) {
        self.angeheftet.with_mut(|v| {
            if let Some(i) = v.iter().position(|(d, w)| *d == datei && *w == wahl) {
                v.remove(i);
            } else {
                v.push((datei, wahl));
            }
        });
    }

    /// Die gezeigte Tabelle, wenn sie zur Frage `s` gehört.
    #[must_use]
    pub fn gezeigt(&self, s: &Fragestand) -> Option<Variantenantwort> {
        let jetzt = anfrage(s)?;
        match &*self.rechnung.ergebnis.read() {
            Abfrage::Da(Some(Ok((auftrag, a)))) if *auftrag == jetzt => Some(a.clone()),
            _ => None,
        }
    }
}

/// Eine Variantenantwort, die Zeilen und Zellen teilen: gleich heißt dieselbe.
#[derive(Clone)]
struct Geteilt(Rc<Variantenantwort>);

impl PartialEq for Geteilt {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// Die Anfrage der Variantentabelle zu einer Frage, `None` ohne diskrete Achse. Die Frage
/// steht ohne die Werte der gezeigten Variante darin; mit einer Achse unter `optimize`
/// gilt die Vorgabe der Suche (Ziel, stetig optimierte Größen, Auslegungsfälle).
#[must_use]
pub fn anfrage(s: &Fragestand) -> Option<VariantenAnfrage> {
    if !s.frage.hat_achsen() {
        return None;
    }
    let suche = s.frage.achsen.iter().any(|a| a.suche);
    let optimiert: Vec<GroesseName> = if suche {
        s.vorgabe
            .optimiert
            .iter()
            .map(|o| o.groesse.clone())
            .collect()
    } else {
        Vec::new()
    };
    Some(VariantenAnfrage {
        frage: s.frage.ohne_achsenwerte(&optimiert),
        achsen: s.frage.achsen.iter().map(|a| a.angabe.clone()).collect(),
        suche: suche.then(|| s.vorgabe.clone()),
    })
}

/// Setzt eine Zeile als Arbeitspunkt in die Frage: die Zeile jeder Tabellenachse als Wahl,
/// den Wert jeder Größenachse und, wenn die Zeile gelöst ist, die Werte der stetig
/// optimierten Größen.
pub fn setze_variante(s: &mut Fragestand, a: &Variantenantwort, z: &Variantenzeile) {
    for (achse, w) in a.achsen.iter().zip(&z.wahl) {
        match w {
            Achsenwert::Zeile(zeile) => s.frage.waehle(protokoll::Wahl {
                auswahl: protokoll::AuswahlName::neu(&achse.name),
                zeile: zeile.clone(),
            }),
            Achsenwert::Wert(x) => setze_bekannt(&mut s.frage, &GroesseName::neu(&achse.name), *x),
        }
    }
    if let Ok(e) = &z.ergebnis {
        for (g, x) in a.frei.iter().zip(&e.frei) {
            if x.is_finite() {
                setze_bekannt(&mut s.frage, g, *x);
            }
        }
    }
}

/// Setzt `g` bekannt mit `x` (ungerundet: am bindenden Nachweis kippt schon die sechste
/// Stelle ins Verletzte); fehlt `g` in der Frage, kommt es hinzu.
fn setze_bekannt(f: &mut Frage, g: &GroesseName, x: f64) {
    let rolle = protokoll::Rolle::Bekannt(format!("{x}"));
    match f.groessen.iter_mut().find(|e| &e.groesse == g) {
        Some(e) => e.rolle = rolle,
        None => f.groessen.push(protokoll::Eintrag {
            groesse: g.clone(),
            rolle,
        }),
    }
}

/// Die Zeile, die Arbeitspunkt sein soll: die gewählte, wenn es sie in der Antwort gibt,
/// sonst die beste, sonst (über einen Bereich) die erste mit Lösung.
#[must_use]
pub fn arbeitszeile<'a>(
    a: &'a Variantenantwort,
    gewaehlt: Option<&[Achsenwert]>,
) -> Option<&'a Variantenzeile> {
    if let Some(w) = gewaehlt
        && let Some(z) = a.varianten.iter().find(|z| z.wahl == w)
    {
        return Some(z);
    }
    if let Some(b) = a.beste {
        return a.varianten.get(b);
    }
    let mit_loesung = || a.varianten.iter().filter(|z| z.ergebnis.is_ok());
    mit_loesung()
        .find(|z| tabelle::klasse(z) == Klasse::Zulaessig)
        .or_else(|| mit_loesung().next())
}

/// Schlüssel der Tabelle: Ordner, Anfrage, Stand, Griff für Fortschritt und Abbruch und eine
/// Nummer, die nach einem Abbruch neu rechnen lässt.
type Schluessel = Option<(
    OrdnerZeiger,
    VariantenAnfrage,
    Ordnerstand,
    Fortschritt,
    u32,
)>;

/// Die Variantentabelle mit Fortschritt je Kombination; nach einem Abbruch die Liste bis
/// dahin.
fn rechne(k: Schluessel) -> Variantenergebnis {
    let (ordner, anfrage, _, fortschritt, _) = k?;
    fortschritt.beginne();
    let a =
        ordner
            .0
            .bestand()
            .varianten_mit(&anfrage, dienst::FRIST_VARIANTEN, &mut |fertig, alle| {
                fortschritt.weiter(fertig, alle)
            });
    Some(a.map(|a| (anfrage, a)).map_err(|f| f.to_string()))
}

/// Schlüssel des Umfangs.
type Umfangschluessel = Option<(OrdnerZeiger, VariantenAnfrage, Ordnerstand)>;

/// Die Zahl der Kombinationen, ohne zu rechnen.
fn umfang(k: Umfangschluessel) -> Option<Result<Variantenumfang, String>> {
    let (ordner, anfrage, _) = k?;
    Some(
        ordner
            .0
            .bestand()
            .variantenumfang(&anfrage)
            .map_err(|f| f.to_string()),
    )
}

/// Ab so vielen Kombinationen zeigt die Tabelle Fortschritt und „Abbrechen“.
const LANG_AB: usize = 20;

/// Höhe einer Zeile der Tabelle in Pixeln (fest, damit nur die sichtbaren gezeichnet
/// werden müssen).
const ZEILE_PX: f64 = 26.0;

/// So viele Zeilen über und unter dem Sichtbaren zeichnen, damit Rollen nicht flackert.
const VORRAT: usize = 8;

/// Die Variantentabelle über der Antwort (nur, wenn die Frage Achsen hat).
#[component]
pub fn Variantentabelle() -> Element {
    // Die Tabellen im Text: Zellen der Achsen mit einer Skizze zeigen sie als kleines Bild.
    let bestimmt = super::tabellenkarten::use_bestimmt();
    use_context_provider(|| bestimmt);
    let lage = Fragelage::hole();
    let v = lage.zustand().varianten;
    let fortschritt = use_hook(Fortschritt::default);
    let mut neu = use_signal(|| 0_u32);
    let mut stand = use_signal(|| (0_usize, 0_usize));
    {
        let f = fortschritt.clone();
        use_hook(move || {
            let mut rx = f.empfaenger();
            spawn(async move {
                while rx.changed().await.is_ok() {
                    let (fertig, alle) = *rx.borrow_and_update();
                    let alt = *stand.peek();
                    if alle != alt.1
                        || fertig == alle
                        || (fertig - alt.0.min(fertig)) * 100 >= alle.max(1)
                    {
                        stand.set((fertig, alle));
                    }
                }
            });
        });
    }
    let umfang_s = use_abfrage(
        move || {
            let o = lage.offen()?;
            let a = anfrage(&lage.stand()?)?;
            Some((o.ordner, a, lage.ordnerstand()))
        },
        umfang,
    );
    let griff = fortschritt.clone();
    use_rechnung_in_wenn(
        move || {
            let o = lage.offen()?;
            let a = anfrage(&lage.stand()?)?;
            // Über der Grenze rechnet der Kern nicht: Der Hinweis steht vorher da.
            if let Abfrage::Da(Some(Ok(u))) = &*umfang_s.read()
                && !u.passt()
            {
                return None;
            }
            Some((o.ordner, a, lage.ordnerstand(), griff.clone(), neu()))
        },
        rechne,
        v.rechnung,
        |k, _| k.as_ref().is_none_or(|k| !k.3.abgebrochen()),
    );
    // Die gewählte (oder beste) Zeile ist Arbeitspunkt: ihre Werte in die Frage.
    use_effect(move || {
        let ergebnis = v.rechnung.ergebnis.read();
        let gewaehlt = (v.gewaehlt)();
        let Abfrage::Da(Some(Ok((auftrag, a)))) = &*ergebnis else {
            return;
        };
        let Some(s) = lage.stand_jetzt() else {
            return;
        };
        if anfrage(&s).as_ref() != Some(auftrag) {
            return;
        }
        let datei = lage.offen().map(|o| o.datei);
        let w = gewaehlt
            .as_ref()
            .filter(|(d, _)| Some(d) == datei.as_ref())
            .map(|(_, w)| w.as_slice());
        let Some(z) = arbeitszeile(a, w) else {
            return;
        };
        let mut neu_s = s.clone();
        setze_variante(&mut neu_s, a, z);
        if neu_s != s {
            let (a, z) = (a.clone(), z.clone());
            lage.aendere(move |s| setze_variante(s, &a, &z));
        }
    });

    let Some(s) = lage.stand() else {
        return rsx! {};
    };
    let Some(jetzt) = anfrage(&s) else {
        return rsx! {};
    };
    let rechnet = (v.rechnung.rechnet)();
    let (fertig, alle) = stand();
    let umfang_text = match &*umfang_s.read() {
        Abfrage::Da(Some(Ok(u))) => Some(u.clone()),
        _ => None,
    };
    let ueber_grenze = umfang_text.as_ref().is_some_and(|u| !u.passt());
    let ergebnis = v.rechnung.ergebnis.read().clone();
    let abbrechen = fortschritt.clone();
    let gezeigt = match &ergebnis {
        Abfrage::Da(Some(Ok((auftrag, a)))) => Some((auftrag.clone(), a.clone())),
        _ => None,
    };
    let veraltet = gezeigt
        .as_ref()
        .is_some_and(|(auftrag, _)| *auftrag != jetzt);
    let fehler = match &ergebnis {
        Abfrage::Da(Some(Err(f))) => Some(f.clone()),
        Abfrage::Ausgefallen => {
            Some(t!("Die Rechnung brach ab.", "The computation aborted.").to_owned())
        }
        _ => None,
    };
    let art = art(&jetzt);
    rsx! {
        section { class: "antwortvarianten",
            div { class: "antwortvarianten-kopf",
                h3 { {t!("Varianten", "Variants")} }
                if let Some(u) = &umfang_text {
                    span { class: "leise", {umfang_satz(u, art)} }
                }
                if rechnet && !ueber_grenze {
                    span { class: "rechnet", {t!("rechnet …", "computing …")} }
                }
                if veraltet && !rechnet {
                    span { class: "veraltet", {t!("gezeigt ist die Tabelle zur vorigen Frage", "showing the table of the previous question")} }
                }
            }
            if ueber_grenze && let Some(u) = &umfang_text {
                p { class: "meldung hinweis", {grenze_satz(u)} }
            }
            if rechnet && alle >= LANG_AB && !ueber_grenze {
                div { class: "fortschritt",
                    progress { max: "{alle}", value: "{fertig}" }
                    span { class: "leise", {t!(format!("Kombination {fertig} von {alle}"), format!("combination {fertig} of {alle}"))} }
                    button { r#type: "button", onclick: move |_| abbrechen.brich_ab(), {t!("Abbrechen", "Cancel")} }
                }
            }
            if let Some(f) = fehler {
                p { class: "meldung fehler", "{f}" }
            }
            if let Some((_, a)) = gezeigt.filter(|_| !ueber_grenze) {
                if a.abgebrochen {
                    p { class: "meldung hinweis",
                        {t!(format!("Abgebrochen nach {} von {} Kombinationen; gezeigt ist die Liste bis dahin. ", a.varianten.len(), a.kombinationen), format!("Cancelled after {} of {} combinations; the list so far is shown. ", a.varianten.len(), a.kombinationen))}
                        button { r#type: "button", class: "klein", onclick: move |_| neu += 1, {t!("Neu rechnen", "Compute again")} }
                    }
                }
                Tabelle { antwort: a, ziel: s.vorgabe.ziel.as_ref().filter(|_| art == Art::Suche).map(|(g, _)| g.to_string()) }
            } else if !ueber_grenze && fehler_leer(&ergebnis) {
                p { class: "leer", {t!("Rechne die Varianten …", "Computing the variants …")} }
            }
        }
    }
}

fn fehler_leer(e: &Abfrage<Variantenergebnis>) -> bool {
    matches!(e, Abfrage::Laeuft | Abfrage::Da(None))
}

/// Was die Tabelle tut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Art {
    /// Jede Kombination rechnen (`range`).
    Bereich,
    /// Suche mit Ziel (`optimize` mit `goal`).
    Suche,
    /// Erste passende Zeile (`optimize` ohne Ziel).
    ErstePassende,
}

fn art(a: &VariantenAnfrage) -> Art {
    match &a.suche {
        None => Art::Bereich,
        Some(s) if s.ziel.is_some() => Art::Suche,
        Some(_) => Art::ErstePassende,
    }
}

/// „Werkstoff 3 × `n_R` 7 = 21 Kombinationen, alle werden gerechnet“.
fn umfang_satz(u: &Variantenumfang, art: Art) -> String {
    let produkt = u
        .achsen
        .iter()
        .map(|(n, k)| format!("{n} {k}"))
        .collect::<Vec<_>>()
        .join(" × ");
    let gleich = if u.achsen.len() > 1 {
        format!("{produkt} = {}", u.kombinationen)
    } else {
        produkt
    };
    match art {
        Art::Bereich => t!(
            format!("{gleich} Kombinationen, jede wird gerechnet"),
            format!("{gleich} combinations, each is computed")
        ),
        Art::Suche => t!(
            format!("{gleich} Kombinationen, je Kombination wird das Beste gesucht"),
            format!("{gleich} combinations, the best is searched for each")
        ),
        Art::ErstePassende => t!(
            format!("{gleich} Kombinationen, gesucht ist die erste passende Zeile"),
            format!("{gleich} combinations, looking for the first fitting row")
        ),
    }
}

/// Hinweis über der Grenze: was man kürzen kann.
fn grenze_satz(u: &Variantenumfang) -> String {
    let mut achsen: Vec<&(String, usize)> = u.achsen.iter().filter(|(_, n)| *n > 1).collect();
    achsen.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let kuerzen = achsen
        .iter()
        .map(|(name, n)| {
            t!(
                format!("{name} ({n} Werte)"),
                format!("{name} ({n} values)")
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    t!(
        format!(
            "{} Kombinationen sind mehr, als der Kern durchrechnet (höchstens {}). Weniger Zeilen oder eine engere Spanne wählen, am meisten bringt: {kuerzen}.",
            u.kombinationen, u.grenze
        ),
        format!(
            "{} combinations are more than the core computes (at most {}). Choose fewer rows or a narrower span; most effective: {kuerzen}.",
            u.kombinationen, u.grenze
        )
    )
}

/// Ein Eintrag der gezeichneten Liste.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Eintrag {
    /// Eine Zeile (Platz in der Antwort) mit ihrer Klasse; `true`: in der Gruppe der
    /// angehefteten.
    Zeile(usize, Klasse, bool),
    /// Überschrift einer Gruppe mit ihrer Zahl.
    Trenner(Gruppe, usize),
    /// Was mehrere Zeilen ohne Lösung an Eingaben brauchen (Platz in den Bedarfen), einmal
    /// über ihnen.
    Bedarf(usize),
}

/// Was Zeilen ohne Lösung brauchen: Werte der Tabellenachsen, fehlende Größen, Zeilen.
type Bedarf = (Vec<String>, Vec<GroesseName>, Vec<usize>);

/// Eine Gruppe der Tabelle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gruppe {
    /// Oben die angehefteten.
    Angeheftet,
    /// Eine Klasse.
    Klasse(Klasse),
}

impl Eintrag {
    /// Höhe in Pixeln (Bedarfe mit ihren Knöpfen etwas höher).
    fn hoehe(self) -> f64 {
        match self {
            Self::Bedarf(_) => ZEILE_PX + 6.0,
            Self::Zeile(..) | Self::Trenner(..) => ZEILE_PX,
        }
    }
}

/// Die zu zeichnenden Einträge `erste..letzte` bei `oben` Pixeln gerollt und `hoehe`
/// Pixeln sichtbar, mit [`VORRAT`] Einträgen davor und danach, und die Höhe davor und
/// danach in Pixeln.
fn sichtbare(eintraege: &[Eintrag], oben: f64, hoehe: f64) -> (usize, usize, f64, f64) {
    let n = eintraege.len();
    let mut y = 0.0;
    let mut erste_sichtbar = n;
    let mut letzte_sichtbar = n;
    for (i, e) in eintraege.iter().enumerate() {
        let h = e.hoehe();
        if erste_sichtbar == n && y + h > oben {
            erste_sichtbar = i;
        }
        if y >= oben + hoehe {
            letzte_sichtbar = i;
            break;
        }
        y += h;
    }
    let erste = erste_sichtbar.saturating_sub(VORRAT).min(n);
    let letzte = (letzte_sichtbar + VORRAT).min(n);
    let summe = |r: &[Eintrag]| r.iter().map(|e| e.hoehe()).sum::<f64>();
    (
        erste,
        letzte,
        summe(eintraege.get(..erste).unwrap_or_default()),
        summe(eintraege.get(letzte..).unwrap_or_default()),
    )
}

/// Spaltenbreiten des Rasters: Marke, dann je Spalte.
fn raster(spalten: &[Spalte]) -> String {
    let mut r = vec!["2.6rem".to_owned()];
    r.extend(spalten.iter().map(|s| {
        match s {
            Spalte::Achse(_) => "6rem",
            Spalte::Frei(_) | Spalte::Gesucht(_) => "6.5rem",
            Spalte::Ziel => "8.5rem",
            Spalte::Nachweis(_) => "7rem",
        }
        .to_owned()
    }));
    r.join(" ")
}

/// Die Tabelle selbst: Kopf mit Sortierung, Werkzeugzeile, Zeilen (nur die sichtbaren).
#[component]
pub(crate) fn Tabelle(antwort: Variantenantwort, ziel: Option<String>) -> Element {
    let lage = Fragelage::hole();
    let v = lage.zustand().varianten;
    let mut sortierung = v.sortierung;
    let mut nur_zulaessige = v.nur_zulaessige;
    let mut verborgen = v.verborgen;
    let mut gewaehlt = v.gewaehlt;
    let mut oben = use_signal(|| 0.0_f64);
    let mut sichtbar = use_signal(|| 360.0_f64);
    let mut spaltenwahl = use_signal(|| false);
    let a = &antwort;
    // Eine geteilte Kopie für die Zeilen: Rollen zeichnet sie neu, ohne die ganze Antwort
    // je Zeile und Zelle zu kopieren oder zu vergleichen.
    let geteilt = {
        let ablage = use_hook(|| Rc::new(RefCell::new(None::<Geteilt>)));
        // Ist die Ablage gerade belegt, gibt es eine frische Kopie statt eines Absturzes.
        match ablage.try_borrow_mut() {
            Ok(mut ablage) => match &*ablage {
                Some(g) if *g.0 == antwort => g.clone(),
                _ => {
                    let g = Geteilt(Rc::new(antwort.clone()));
                    *ablage = Some(g.clone());
                    g
                }
            },
            Err(_) => Geteilt(Rc::new(antwort.clone())),
        }
    };
    let alle_spalten = tabelle::spalten(a, ziel.as_deref());
    let verborgen_jetzt = verborgen();
    let spalten: Vec<Spalte> = alle_spalten
        .iter()
        .copied()
        .filter(|s| !verborgen_jetzt.contains(&s.schluessel(a)))
        .collect();
    let datei = lage.offen().map(|o| o.datei);
    let geheftet = v.angeheftete(datei.as_ref());
    let [ok, nein, ohne] = tabelle::ordnung(a, sortierung(), nur_zulaessige());
    let mut eintraege: Vec<Eintrag> = Vec::new();
    // Oben die angehefteten in der Reihenfolge des Anheftens.
    let oben_geheftet: Vec<(usize, Klasse)> = geheftet
        .iter()
        .filter_map(|w| {
            let i = a.varianten.iter().position(|z| z.wahl == *w)?;
            Some((i, tabelle::klasse(a.varianten.get(i)?)))
        })
        .collect();
    if !oben_geheftet.is_empty() {
        eintraege.push(Eintrag::Trenner(Gruppe::Angeheftet, oben_geheftet.len()));
        eintraege.extend(
            oben_geheftet
                .iter()
                .map(|&(i, k)| Eintrag::Zeile(i, k, true)),
        );
        eintraege.push(Eintrag::Trenner(
            Gruppe::Klasse(Klasse::Zulaessig),
            ok.len(),
        ));
    }
    eintraege.extend(
        ok.iter()
            .map(|&i| Eintrag::Zeile(i, Klasse::Zulaessig, false)),
    );
    if !nein.is_empty() {
        eintraege.push(Eintrag::Trenner(
            Gruppe::Klasse(Klasse::Unzulaessig),
            nein.len(),
        ));
        eintraege.extend(
            nein.iter()
                .map(|&i| Eintrag::Zeile(i, Klasse::Unzulaessig, false)),
        );
    }
    // Ohne Lösung: gleiche Bedarfe einmal über ihren Zeilen, dann die übrigen.
    let bekannte: Vec<GroesseName> = lage
        .stand()
        .map(|s| {
            s.frage
                .groessen
                .iter()
                .filter(
                    |e| matches!(&e.rolle, protokoll::Rolle::Bekannt(w) if !w.trim().is_empty()),
                )
                .map(|e| e.groesse.clone())
                .collect()
        })
        .unwrap_or_default();
    let mut bedarfe: Vec<Bedarf> = Vec::new();
    let mut uebrige: Vec<usize> = Vec::new();
    for &i in &ohne {
        let bedarf = a
            .varianten
            .get(i)
            .and_then(|z| tabelle::zeilenbedarf(a, z, &|g| bekannte.contains(g)));
        match bedarf {
            Some((werte, fehlt)) => {
                match bedarfe.iter_mut().find(|b| b.0 == werte && b.1 == fehlt) {
                    Some(b) => b.2.push(i),
                    None => bedarfe.push((werte, fehlt, vec![i])),
                }
            }
            None => uebrige.push(i),
        }
    }
    if !ohne.is_empty() {
        eintraege.push(Eintrag::Trenner(
            Gruppe::Klasse(Klasse::OhneLoesung),
            ohne.len(),
        ));
        for (b, (_, _, zeilen)) in bedarfe.iter().enumerate() {
            eintraege.push(Eintrag::Bedarf(b));
            eintraege.extend(
                zeilen
                    .iter()
                    .map(|&i| Eintrag::Zeile(i, Klasse::OhneLoesung, false)),
            );
        }
        eintraege.extend(
            uebrige
                .iter()
                .map(|&i| Eintrag::Zeile(i, Klasse::OhneLoesung, false)),
        );
    }
    let verz_b = lage.gute().map(|g| g.verzeichnis);
    let beschreibung = move |g: &GroesseName| -> String {
        a.verzeichnis
            .groesse(g)
            .or_else(|| verz_b.as_ref().and_then(|v| v.groesse(g)))
            .map(|i| i.beschreibung.clone())
            .unwrap_or_default()
    };
    // Der Grund einer Zeile ohne Lösung in der Zeile: kurz, wenn ihr Bedarf darüber steht.
    let grund_von = |i: usize| -> String {
        if let Some((_, fehlt, _)) = bedarfe.iter().find(|b| b.2.contains(&i)) {
            let namen = fehlt
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            return t!(format!("braucht {namen}"), format!("needs {namen}"));
        }
        match a.varianten.get(i).map(|z| &z.ergebnis) {
            Some(Err(f)) => f.to_string(),
            _ => String::new(),
        }
    };
    // Nur die sichtbaren Zeilen zeichnen (bis 20 000 Kombinationen).
    let (erste, letzte, vorher_px, nachher_px) = sichtbare(&eintraege, oben(), sichtbar());
    let woran = tabelle::woran_es_haengt(a, ziel.is_some());
    let verzeichnis = lage.gute().map(|g| g.verzeichnis);
    let gewaehlt_w: Option<Vec<Achsenwert>> = gewaehlt()
        .filter(|(d, _)| Some(d) == datei.as_ref())
        .map(|(_, w)| w);
    let arbeit = arbeitszeile(a, gewaehlt_w.as_deref()).map(|z| z.nummer);
    let beste = a.beste.and_then(|b| a.varianten.get(b)).map(|z| z.nummer);
    let bestes_ziel = tabelle::bestes_ziel(a);
    let raster = raster(&spalten);
    let sort = sortierung();
    let alle_gezeigt = a.varianten.len();
    let zurueck = gewaehlt_w.is_some() && beste.is_some() && arbeit != beste;
    rsx! {
        div { class: "antwortvarianten-leiste",
            label { class: "klein-text",
                input {
                    r#type: "checkbox",
                    checked: nur_zulaessige(),
                    onchange: move |e| nur_zulaessige.set(e.checked()),
                }
                {t!("nur zulässige", "feasible only")}
            }
            div { class: "spaltenwahl",
                button {
                    r#type: "button",
                    class: "klein",
                    onclick: move |_| spaltenwahl.toggle(),
                    {t!("Spalten ▾", "Columns ▾")}
                }
                if spaltenwahl() {
                    div { class: "spaltenwahl-liste",
                        for s in alle_spalten.iter().copied() {
                            label {
                                key: "{s.schluessel(a)}",
                                input {
                                    r#type: "checkbox",
                                    checked: !verborgen_jetzt.contains(&s.schluessel(a)),
                                    onchange: {
                                        let k = s.schluessel(a);
                                        move |e: FormEvent| {
                                            let k = k.clone();
                                            verborgen.with_mut(|v| {
                                                v.retain(|x| *x != k);
                                                if !e.checked() {
                                                    v.push(k);
                                                }
                                            });
                                        }
                                    },
                                }
                                {s.titel(a, ziel.as_deref())}
                            }
                        }
                    }
                }
            }
            span { class: "leise klein-text",
                {t!(format!("{} zulässig, {} unzulässig, {} ohne Lösung", ok.len(), nein.len(), ohne.len()), format!("{} feasible, {} infeasible, {} without solution", ok.len(), nein.len(), ohne.len()))}
                if alle_gezeigt < a.kombinationen && !a.abgebrochen {
                    {t!(format!(" · {alle_gezeigt} von {} gezeigt", a.kombinationen), format!(" · {alle_gezeigt} of {} shown", a.kombinationen))}
                }
            }
            if zurueck {
                button {
                    r#type: "button",
                    class: "klein",
                    onclick: move |_| gewaehlt.set(None),
                    {t!("zurück zur besten", "back to the best")}
                }
            }
        }
        div { class: "vt",
            div { class: "vt-kopf", style: "grid-template-columns: {raster}",
                span {}
                for s in spalten.iter().copied() {
                    button {
                        key: "{s.schluessel(a)}",
                        r#type: "button",
                        class: if matches!(s, Spalte::Achse(_)) { "vt-zelle achse" } else { "vt-zelle zahl" },
                        title: t!("nach dieser Spalte sortieren", "sort by this column"),
                        onclick: move |_| {
                            let neu_s = sortierung.peek().klick(s);
                            sortierung.set(neu_s);
                        },
                        {
                            let (b, z) = kopftext(a, s, ziel.as_deref(), verzeichnis.as_ref());
                            rsx! {
                                span { class: "kopf-beschreibung", title: "{b} {z}", "{b}" }
                                span { class: "kopf-zeichen",
                                    "{z}"
                                    if sort.spalte == Some(s) {
                                        span { class: "pfeil", if sort.absteigend { " ▼" } else { " ▲" } }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            div {
                class: "vt-liste",
                onscroll: move |e| {
                    oben.set(e.data().scroll_top());
                    let h = f64::from(e.data().client_height());
                    if h > 0.0 && (h - *sichtbar.peek()).abs() > 1.0 {
                        sichtbar.set(h);
                    }
                },
                onresize: move |e| {
                    if let Ok(g) = e.get_content_box_size()
                        && g.height > 0.0
                        && (g.height - *sichtbar.peek()).abs() > 1.0
                    {
                        sichtbar.set(g.height);
                    }
                },
                div { style: "height: {vorher_px}px" }
                for eintrag in eintraege.get(erste..letzte).unwrap_or_default().iter().copied() {
                    match eintrag {
                        Eintrag::Trenner(k, zahl) => rsx! {
                            div { key: "t{k:?}", class: "vt-trenner",
                                {match k {
                                    Gruppe::Angeheftet => t!(format!("Angeheftet ({zahl})"), format!("Pinned ({zahl})")),
                                    Gruppe::Klasse(Klasse::Zulaessig) => t!(format!("Zulässig ({zahl})"), format!("Feasible ({zahl})")),
                                    Gruppe::Klasse(Klasse::Unzulaessig) => t!(format!("Unzulässig ({zahl})"), format!("Infeasible ({zahl})")),
                                    Gruppe::Klasse(Klasse::OhneLoesung) => t!(format!("Ohne Lösung ({zahl})"), format!("Without solution ({zahl})")),
                                }}
                            }
                        },
                        Eintrag::Bedarf(b) => {
                            let Some((werte, fehlt, zeilen)) = bedarfe.get(b).cloned() else {
                                return rsx! {};
                            };
                            let satz = tabelle::bedarfsatz(&werte, &fehlt, zeilen.len(), &beschreibung);
                            rsx! {
                                div { key: "b{b}", class: "vt-bedarf",
                                    span { class: "bedarf-text", title: "{satz}", "{satz}" }
                                    for g in fehlt {
                                        button {
                                            key: "{g}",
                                            r#type: "button",
                                            class: "klein",
                                            title: t!("in die Frage als bekannt aufnehmen; dann einen Wert eintragen", "add to the question as known, then enter a value"),
                                            onclick: {
                                                let g = g.clone();
                                                move |_| {
                                                    let g = g.clone();
                                                    lage.aendere(move |s| s.nimm_auf(g, protokoll::Rolle::Bekannt(String::new())));
                                                }
                                            },
                                            {t!(format!("{g} bekannt machen"), format!("make {g} known"))}
                                        }
                                    }
                                }
                            }
                        }
                        Eintrag::Zeile(i, k, oben_g) => {
                            let Some(z) = a.varianten.get(i).cloned() else {
                                return rsx! {};
                            };
                            let ist_arbeit = arbeit == Some(z.nummer);
                            let ist_beste = beste == Some(z.nummer);
                            let wahl = z.wahl.clone();
                            let wahl_h = z.wahl.clone();
                            let ist_geheftet = geheftet.contains(&z.wahl);
                            let schluessel = if oben_g { format!("p{}", z.nummer) } else { format!("z{}", z.nummer) };
                            rsx! {
                                Zeile {
                                    key: "{schluessel}",
                                    geheftet: ist_geheftet,
                                    grund: grund_von(i),
                                    hefte: move |()| {
                                        if let Some(d) = lage.offen().map(|o| o.datei) {
                                            v.hefte(d, wahl_h.clone());
                                        }
                                    },
                                    antwort: geteilt.clone(),
                                    zeile: z,
                                    klasse: k,
                                    spalten: spalten.clone(),
                                    raster: raster.clone(),
                                    arbeit: ist_arbeit,
                                    beste: ist_beste,
                                    bestes_ziel,
                                    waehle: move |()| {
                                        if let Some(d) = lage.offen().map(|o| o.datei) {
                                            gewaehlt.set(Some((d, wahl.clone())));
                                        }
                                    },
                                }
                            }
                        }
                    }
                }
                div { style: "height: {nachher_px}px" }
            }
        }
        if !woran.is_empty() {
            div { class: "woran",
                span { class: "woran-titel", {t!("Woran es hängt", "What it hinges on")} }
                ul {
                    for (i, satz) in woran.iter().enumerate() {
                        li { key: "{i}", "{satz}" }
                    }
                }
            }
        }
    }
}

/// Kopf einer Spalte: Beschreibung (darf gekürzt werden) und Zeichen mit Einheit (nie
/// gekürzt). Tabellen und Nachweise tragen ihren Namen als Zeichen; das Ziel heißt „Ziel“.
fn kopftext(
    a: &Variantenantwort,
    s: Spalte,
    ziel: Option<&str>,
    ersatz: Option<&protokoll::Verzeichnis>,
) -> (String, String) {
    let groesse = match s {
        Spalte::Achse(i) => a
            .achsen
            .get(i)
            .filter(|x| !x.tabelle)
            .map(|x| GroesseName::neu(&x.name)),
        Spalte::Frei(i) => a.frei.get(i).cloned(),
        Spalte::Gesucht(i) => a.gesucht.get(i).cloned(),
        Spalte::Ziel => ziel.map(GroesseName::neu),
        Spalte::Nachweis(_) => None,
    };
    let Some(name) = groesse else {
        let art = match s {
            Spalte::Achse(_) => t!("Tabelle", "table"),
            Spalte::Nachweis(_) => t!("Auslastung", "utilization"),
            Spalte::Frei(_) | Spalte::Gesucht(_) | Spalte::Ziel => "",
        };
        return (art.to_owned(), s.titel(a, ziel));
    };
    // Fehlt die Größe im Verzeichnis der Tabelle (etwa eine Achse), dann aus der Antwort.
    let info = a
        .verzeichnis
        .groesse(&name)
        .or_else(|| ersatz.and_then(|v| v.groesse(&name)));
    let (beschr, zeichen0) = super::lesen::benannt(&name, info);
    let einheit = info
        .map(|i| i.einheit.clone())
        .filter(|e| !e.is_empty() && e != "1");
    let zeichen = match einheit {
        Some(e) => format!("{zeichen0} [{}]", format::einheit_schoen(&e)),
        None => zeichen0,
    };
    let beschreibung = if matches!(s, Spalte::Ziel) {
        if beschr.is_empty() {
            t!("Ziel", "goal").to_owned()
        } else {
            t!(format!("Ziel: {beschr}"), format!("goal: {beschr}"))
        }
    } else {
        beschr
    };
    (beschreibung, zeichen)
}

/// Eine Zeile der Tabelle.
#[component]
fn Zeile(
    antwort: Geteilt,
    zeile: Variantenzeile,
    klasse: Klasse,
    spalten: Vec<Spalte>,
    raster: String,
    arbeit: bool,
    beste: bool,
    bestes_ziel: Option<f64>,
    geheftet: bool,
    grund: String,
    waehle: EventHandler<()>,
    hefte: EventHandler<()>,
) -> Element {
    let a: &Variantenantwort = &antwort.0;
    let z = &zeile;
    let mut klassen = vec!["vt-zeile"];
    match klasse {
        Klasse::Zulaessig => {}
        Klasse::Unzulaessig => klassen.push("unzulaessig"),
        Klasse::OhneLoesung => klassen.push("ohne"),
    }
    if arbeit {
        klassen.push("arbeit");
    }
    let titel = match &z.ergebnis {
        Ok(e) if !e.zulaessig => t!(
            format!("verletzt: {}", tabelle::verletzt(a, e)),
            format!("violated: {}", tabelle::verletzt(a, e))
        ),
        Err(_) => grund.clone(),
        Ok(_) => t!(
            "Klick: diese Variante als Arbeitspunkt",
            "Click: this variant as working point"
        )
        .to_owned(),
    };
    let achsen = spalten
        .iter()
        .filter(|s| matches!(s, Spalte::Achse(_)))
        .count();
    let rest = spalten.len() - achsen;
    rsx! {
        div {
            class: klassen.join(" "),
            style: "grid-template-columns: {raster}",
            title: "{titel}",
            onclick: move |_| waehle.call(()),
            span { class: "vt-marke",
                button {
                    r#type: "button",
                    class: if geheftet { "heften an" } else { "heften" },
                    title: if geheftet { t!("lösen", "unpin") } else { t!("anheften: bleibt oben und kommt in den Vergleich (Werkzeug Varianten)", "pin: stays on top and joins the comparison (tool Variants)") },
                    onclick: move |e| {
                        e.stop_propagation();
                        hefte.call(());
                    },
                    if geheftet { "●" } else { "○" }
                }
                if beste { span { title: t!("die beste", "the best"), "★" } }
            }
            match &z.ergebnis {
                Err(_) => rsx! {
                    for s in spalten.iter().copied().filter(|s| matches!(s, Spalte::Achse(_))) {
                        Zelle { key: "{s.schluessel(a)}", antwort: antwort.clone(), zeile: zeile.clone(), spalte: s, bestes_ziel }
                    }
                    if rest > 0 {
                        span { class: "vt-zelle grund", style: "grid-column: span {rest}", "{grund}" }
                    }
                },
                Ok(_) => rsx! {
                    for s in spalten.iter().copied() {
                        Zelle { key: "{s.schluessel(a)}", antwort: antwort.clone(), zeile: zeile.clone(), spalte: s, bestes_ziel }
                    }
                },
            }
        }
    }
}

/// Eine Zelle.
#[component]
fn Zelle(
    antwort: Geteilt,
    zeile: Variantenzeile,
    spalte: Spalte,
    bestes_ziel: Option<f64>,
) -> Element {
    let a: &Variantenantwort = &antwort.0;
    let e = zeile.ergebnis.as_ref().ok();
    let groesse = |g: Option<&GroesseName>, x: Option<f64>| -> String {
        match (g, x) {
            (Some(g), Some(x)) if x.is_finite() => {
                super::lesen::wert_text(x, a.verzeichnis.groesse(g))
            }
            _ => String::new(),
        }
    };
    match spalte {
        Spalte::Achse(i) => {
            let text = zeile
                .wahl
                .get(i)
                .map(tabelle::achsentext)
                .unwrap_or_default();
            // Eine Tabelle mit Skizzenplatz: der Umriss der Skizze der Zeile vor dem Namen.
            let bild = try_consume_context::<
                Signal<Abfrage<Option<Result<super::tabellenkarten::Bestimmt, String>>>>,
            >()
            .and_then(|b| match &*b.read() {
                Abfrage::Da(Some(Ok(m))) => a
                    .achsen
                    .get(i)
                    .filter(|x| x.tabelle)
                    .and_then(|x| super::tabellenkarten::skizzenpfad(m, &x.name, &text)),
                _ => None,
            });
            rsx! {
                span { class: "vt-zelle achse",
                    if let Some(d) = bild {
                        svg { class: "skizzenvorschau", view_box: "-1.1 -1.1 2.2 2.2", width: "18", height: "18",
                            path { d, fill: "none", stroke: "currentColor", stroke_width: "0.09", stroke_linejoin: "round" }
                        }
                    }
                    "{text}"
                }
            }
        }
        Spalte::Frei(i) => {
            let rand = e
                .zip(a.frei.get(i))
                .and_then(|(e, g)| tabelle::am_rand(e, g));
            let zeichen = match rand {
                Some(protokoll::Bindend::Rand {
                    rand: protokoll::Rand::Unten,
                    ..
                }) => "⇤ ",
                Some(_) => "⇥ ",
                None => "",
            };
            let titel = rand.map(tabelle::randtext).unwrap_or_default();
            rsx! {
                span { class: if rand.is_some() { "vt-zelle zahl am-rand" } else { "vt-zelle zahl" }, title: "{titel}",
                    if rand.is_some() { span { class: "rand", "{zeichen}" } }
                    {groesse(a.frei.get(i), e.and_then(|e| e.frei.get(i).copied()))}
                }
            }
        }
        Spalte::Gesucht(i) => rsx! {
            span { class: "vt-zelle zahl", {groesse(a.gesucht.get(i), e.and_then(|e| e.werte.get(i).copied()))} }
        },
        Spalte::Ziel => {
            let ziel = e.and_then(|e| e.ziel);
            rsx! {
                span { class: "vt-zelle zahl ziel",
                    {ziel.map(format::kurz).unwrap_or_default()}
                    if let Some(z) = ziel.filter(|_| e.is_some_and(|e| e.zulaessig)) {
                        span { class: "abstand", " {tabelle::abstand(z, bestes_ziel)}" }
                    }
                }
            }
        }
        Spalte::Nachweis(i) => {
            let Some(n) = e.and_then(|e| e.nachweise.get(i)) else {
                return rsx! { span { class: "vt-zelle" } };
            };
            let bindet = a
                .nachweise
                .get(i)
                .is_some_and(|b| e.is_some_and(|e| tabelle::bindet(e, b)));
            let klasse = if !n.haelt {
                "vt-zelle auslastung verletzt"
            } else if bindet {
                "vt-zelle auslastung bindet"
            } else {
                "vt-zelle auslastung"
            };
            let (breite, text) = match n.wert {
                Nachweiswert::Auslastung(x) => (super::lesen::balkenbreite(x), format::prozent(x)),
                Nachweiswert::Abstand(x) => (if n.haelt { 40.0 } else { 100.0 }, format::kurz(x)),
                Nachweiswert::NichtBewertbar => (0.0, "–".to_owned()),
            };
            // Hält er nur am Nennwert, nicht über das Band der streuenden Größen?
            let nur_nennwert = n.haelt && n.sicher == Some(false);
            let titel = if nur_nennwert {
                t!(
                    "hält nur am Nennwert, nicht über das ganze Band der Streuung",
                    "holds at the nominal value only, not over the whole scatter band"
                )
            } else if bindet {
                t!(
                    "bindet: Hier hält die Suche an",
                    "binding: the search stops here"
                )
            } else {
                ""
            };
            rsx! {
                span { class: klasse, title: titel,
                    span { class: "vt-bahn",
                        span { class: "vt-balken", style: "width: {breite}%" }
                        span { class: "vt-grenze" }
                    }
                    span { class: "vt-prozent",
                        if nur_nennwert { "≈ " }
                        "{text}"
                    }
                }
            }
        }
    }
}
