//! Unschärfe und Bereich: wie weit sich die Antwort bewegt, wenn bekannte Größen in ihrer
//! Spanne streuen (`uncertain` in der Frage, Unschärfe), oder wenn die Frage selbst über eine Spanne läuft
//! (Bereich). Beide werden nach jeder gültigen Antwort nachgeladen und halten sie nie auf;
//! die Zahlen der Antwort gelten am Arbeitswert.
//!
//! Die Sätze sind reine Funktionen; die Bauteile lesen nur die Rechnungen im
//! [`super::Fragenzustand`].

use std::fmt::Write as _;

use dioxus::prelude::*;
use protokoll::{
    Bandzustand, BlockName, Frage, GroesseName, Kastenbaender, Kastenextrem, Kastenguete,
    Kastenstelle, Unschaerfeantwort, Verzeichnis, Zielband, Zielmass,
};

use super::Fragelage;
use super::daten::{self, NachSchluessel};
use crate::arbeit::{Abfrage, use_rechnung_in};
use crate::format;

/// Ob die Frage eine streuende Größe mit lesbarer Spanne hat oder eine Zeile einer Tabelle
/// wählt (deren Zellen können streuen, `210±5`; der Kern sagt, ob etwas streut).
#[must_use]
pub fn hat_unsichere(frage: &Frage, _: &Verzeichnis) -> bool {
    frage.streuungen.iter().any(|b| b.spanne().is_some())
        || frage.wahlen.iter().any(|w| {
            !frage
                .konstanten
                .iter()
                .any(|k| k.als_str() == w.auswahl.als_str())
        })
}

/// Ein Wert einer Größe mit Einheit.
fn wert(v: &Verzeichnis, g: &GroesseName, x: f64) -> String {
    super::lesen::wert_text(x, v.groesse(g))
}

/// Beschreibung, sonst Formelzeichen.
fn wort(v: &Verzeichnis, g: &GroesseName) -> String {
    v.groesse(g)
        .map(|i| i.beschreibung.clone())
        .filter(|b| !b.is_empty())
        .unwrap_or_else(|| g.to_string())
}

/// „Elastizitätsmodul bei 200 `GPa` und zulässige Spannung bei 230 `MPa`“: die wirkenden
/// Größen einer Stelle.
#[must_use]
pub fn stelle_satz(s: &Kastenstelle, v: &Verzeichnis) -> String {
    let teile: Vec<String> = s
        .werte
        .iter()
        .filter(|(g, _)| s.wirkende.contains(g))
        .map(|(g, x)| {
            t!(
                format!("{} bei {}", wort(v, g), wert(v, g, *x)),
                format!("{} at {}", wort(v, g), wert(v, g, *x))
            )
        })
        .collect();
    match teile.as_slice() {
        [] => t!("an keiner bestimmten Stelle", "at no particular point").to_owned(),
        [eins] => eins.clone(),
        [vorn @ .., letzt] => t!(
            format!("{} und {letzt}", vorn.join(", ")),
            format!("{} and {letzt}", vorn.join(", "))
        ),
    }
}

/// Alle Werte einer Stelle, auch die, die nicht wirken.
fn alle_werte(s: &Kastenstelle, v: &Verzeichnis) -> String {
    let alle = Kastenstelle {
        werte: s.werte.clone(),
        wirkende: s.werte.iter().map(|(g, _)| g.clone()).collect(),
        katalogwerte: s.katalogwerte.clone(),
    };
    stelle_satz(&alle, v)
}

/// Wie ein Band gefunden ist, in Worten (Tooltip).
#[must_use]
pub fn guete_satz(band: &Zielband, alle: &Kastenbaender) -> String {
    let mut s = if band.sicher() {
        t!(
            "Beide Enden liegen an Ecken des Bereichs; alle Ecken sind gerechnet.",
            "Both ends lie at corners of the range; all corners are computed."
        )
        .to_owned()
    } else {
        let starts = [&band.kleinster, &band.groesster]
            .iter()
            .filter_map(|e| match e.as_ref()?.guete {
                Kastenguete::Gesucht { starts } => Some(starts),
                Kastenguete::AlleEcken => None,
            })
            .max()
            .unwrap_or(0);
        t!(
            format!(
                "Ein Ende liegt im Inneren des Bereichs, gefunden mit einer Suche ({starts} Startpunkte); ein Wert etwas weiter draußen ist nicht ausgeschlossen."
            ),
            format!(
                "One end lies inside the range, found by a search ({starts} start points); a value somewhat further out is not ruled out."
            )
        )
    };
    if alle.abgebrochen {
        let n = alle.rechnungen;
        let _ = t!(
            write!(
                s,
                " Nach {n} Rechnungen abgebrochen: das Band ist das bisher gefundene."
            ),
            write!(
                s,
                " Stopped after {n} computations: the band is the one found so far."
            )
        );
    }
    if let Some((erste, n)) = &alle.anderer_ast {
        let wo = erste
            .werte
            .iter()
            .filter(|(g, _)| erste.wirkende.contains(g))
            .map(|(g, w)| format!("{g} = {}", crate::format::kurz(*w)))
            .collect::<Vec<_>>()
            .join(", ");
        let _ = t!(
            write!(
                s,
                " {n} Stelle(n) waren vom Arbeitspunkt aus nicht ohne neuen Anlauf lösbar (womöglich anderer Lösungsast) und zählen nicht mit, die erste bei {wo}; das Band kann dort größer sein."
            ),
            write!(
                s,
                " {n} point(s) could not be solved from the working point without a new attempt (possibly another solution branch) and are left out, the first at {wo}; the band may be larger there."
            )
        );
    }
    if let Some((_, grund)) = &alle.nicht_rechenbar {
        let _ = t!(
            write!(
                s,
                " An einer Stelle nicht rechenbar ({grund}); das Band gilt für den Rest."
            ),
            write!(
                s,
                " Not computable at one point ({grund}); the band holds for the rest."
            )
        );
    }
    s
}

/// Lage einer Zahl auf einem Strich von `von` bis `bis`, in `[0, 1]`.
#[must_use]
pub fn lage(x: f64, von: f64, bis: f64) -> f64 {
    if bis > von {
        ((x - von) / (bis - von)).clamp(0.0, 1.0)
    } else {
        0.5
    }
}

/// Gleiche Enden: Die Größe hängt an keiner laufenden Größe, es gibt kein Band.
fn gleich(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs())
}

/// Die Zahl eines Nachweises: Auslastung in Prozent, sonst der Abstand.
#[must_use]
pub fn nachweiszahl(band: &Zielband, x: f64) -> String {
    match band.mass {
        Zielmass::Auslastung => format!("{} %", format::kurz(x * 100.0)),
        Zielmass::Abstand | Zielmass::Wert => format::kurz(x),
    }
}

/// Ob ein Nachweis an einem Wert hält.
#[must_use]
pub fn haelt_bei(band: &Zielband, x: f64) -> bool {
    match band.mass {
        Zielmass::Auslastung => x <= 1.0,
        Zielmass::Abstand => x >= 0.0,
        Zielmass::Wert => true,
    }
}

/// Die schlechteste Stelle über allen Nachweisen: zuerst eine verletzte, unter mehreren
/// die mit der größten Auslastung (Abstände zählen nach ihnen).
#[must_use]
pub fn schlechteste(b: &Kastenbaender) -> Option<(&BlockName, &Kastenextrem)> {
    let mut beste: Option<(&BlockName, &Kastenextrem, (bool, f64))> = None;
    for (k, band) in &b.nachweise {
        let Some(e) = band.schlechtestes() else {
            continue;
        };
        let rang = (
            !haelt_bei(band, e.wert),
            match band.mass {
                Zielmass::Auslastung => e.wert,
                Zielmass::Abstand | Zielmass::Wert => f64::NEG_INFINITY,
            },
        );
        if beste.as_ref().is_none_or(|(_, _, r)| rang > *r) {
            beste = Some((k.name(), e, rang));
        }
    }
    beste.map(|(n, e, _)| (n, e))
}

/// Wessen Streuung die Spalte „Anteil“ im Einfluss zeigt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Anteilsziel {
    /// Eine gesuchte Größe.
    Gesucht(GroesseName),
    /// Ein Nachweis.
    Nachweis(BlockName),
}

fn breite(b: &Zielband) -> Option<f64> {
    Some(b.groesster.as_ref()?.wert - b.kleinster.as_ref()?.wert)
}

fn band_von<'a>(k: &'a Kastenbaender, ziel: &Anteilsziel) -> Option<&'a Zielband> {
    match ziel {
        Anteilsziel::Gesucht(g) => k.gesucht(g),
        Anteilsziel::Nachweis(n) => k.nachweis(n),
    }
}

/// Je unsicherer Größe ihr Anteil an der Breite des Bands von `ziel`: die Breite, wenn nur
/// sie läuft, geteilt durch die Breite, wenn alle laufen. Mit nur einer unsicheren Größe
/// trägt sie alles.
#[must_use]
pub fn anteile(u: &Unschaerfeantwort, ziel: &Anteilsziel) -> Vec<(GroesseName, f64)> {
    let Some(gesamt) = band_von(&u.gesamt, ziel).and_then(breite) else {
        return Vec::new();
    };
    if gesamt <= 0.0 {
        return Vec::new();
    }
    if u.einzeln.is_empty() {
        return u
            .gesamt
            .kasten
            .iter()
            .map(|(g, _, _)| (g.clone(), 1.0))
            .collect();
    }
    u.einzeln
        .iter()
        .filter_map(|(g, k)| {
            let b = band_von(k, ziel).and_then(breite)?;
            Some((g.clone(), (b / gesamt).clamp(0.0, 1.0)))
        })
        .collect()
}

/// Schlüssel der nachgeladenen Rechnung: aus der Antwort, sobald sie gültig ist; während
/// eine neue rechnet oder scheitert, bleibt der letzte (kein Flackern, keine Rechnung auf
/// einer ungültigen Frage). `None`, wenn `braucht` die Frage nicht will.
fn nachschluessel(
    lage: &Fragelage,
    letzt: &mut NachSchluessel,
    braucht: impl Fn(&Frage, &Verzeichnis) -> bool,
) -> NachSchluessel {
    let lage = *lage;
    let z = lage.zustand();
    let neu = match &*z.antwort.ergebnis.read() {
        Abfrage::Da(Some(Ok(a))) => Some((|| {
            let o = lage.offen()?;
            let s = lage.stand_jetzt()?;
            braucht(&s.frage, &a.verzeichnis).then(|| (o.ordner, s.frage, lage.ordnerstand()))
        })()),
        Abfrage::Da(None) => Some(None),
        Abfrage::Da(Some(Err(_))) | Abfrage::Laeuft | Abfrage::Ausgefallen => None,
    };
    if let Some(k) = neu {
        *letzt = k;
    }
    letzt.clone()
}

/// Lädt Unschärfe und Bereich nach jeder gültigen Antwort nach (ein Hook: im Bauteil der
/// Antwort rufen, das nie wegklappt). Je Rechnung läuft höchstens eine, dazu wartet die
/// neueste.
pub fn use_nachladen(lage: &Fragelage) {
    let lage = *lage;
    let z = lage.zustand();
    let mut letzt_u: NachSchluessel = None;
    use_rechnung_in(
        move || nachschluessel(&lage, &mut letzt_u, hat_unsichere),
        daten::unschaerfe,
        z.unschaerfe,
    );
    let mut letzt_b: NachSchluessel = None;
    use_rechnung_in(
        move || nachschluessel(&lage, &mut letzt_b, |f, _| !f.bereiche.is_empty()),
        daten::bereich,
        z.bereich,
    );
}

/// Band einer gesuchten Größe in ihrer Karte: „streut 11,8 bis 13,1“ mit einem Strich und
/// der Marke am Wert. Nichts ohne unsichere Größe.
#[component]
pub fn KopfBand(name: GroesseName) -> Element {
    let z = Fragelage::hole().zustand();
    let rechnet = (z.unschaerfe.rechnet)();
    let r = z.unschaerfe.ergebnis.read();
    let Abfrage::Da(Some(Ok(u))) = &*r else {
        return rsx! {};
    };
    let Some(band) = u.gesamt.gesucht(&name) else {
        return rsx! {};
    };
    let (Some(k), Some(g)) = (band.kleinster.as_ref(), band.groesster.as_ref()) else {
        return rsx! {};
    };
    if gleich(k.wert, g.wert) {
        return rsx! {};
    }
    let v = &u.verzeichnis;
    let am = band.am_wert.unwrap_or(k.wert);
    let (a, b) = (wert(v, &name, k.wert), wert(v, &name, g.wert));
    let text = t!(
        format!("streut {a} bis {b}"),
        format!("scatters {a} to {b}")
    );
    let titel = t!(
        format!(
            "Streubereich: so weit bewegt sich {}, wenn die streuenden Größen ihre Spanne durchlaufen. Kleinster Wert bei {}, größter bei {}. {}",
            wort(v, &name),
            stelle_satz(&k.stelle, v),
            stelle_satz(&g.stelle, v),
            guete_satz(band, &u.gesamt)
        ),
        format!(
            "Scatter range: this far {} moves when the scattering quantities run through their span. Smallest value at {}, largest at {}. {}",
            wort(v, &name),
            stelle_satz(&k.stelle, v),
            stelle_satz(&g.stelle, v),
            guete_satz(band, &u.gesamt)
        )
    );
    let marke = 2.0 + 56.0 * lage(am, k.wert, g.wert);
    let klasse = match (rechnet, band.sicher()) {
        (true, _) => "kopf-band blass",
        (false, true) => "kopf-band",
        (false, false) => "kopf-band unsicher",
    };
    rsx! {
        div { class: klasse, title: "{titel}",
            svg { width: "60", height: "8", view_box: "0 0 60 8",
                line { class: "strich", x1: "2", x2: "58", y1: "4", y2: "4" }
                line { class: "marke", x1: "{marke:.1}", x2: "{marke:.1}", y1: "0", y2: "8" }
            }
            span { "{text}" }
        }
    }
}

/// „im Bereich a bis b“ einer gesuchten Größe über die Spanne der Frage.
#[component]
pub fn KopfVonBis(name: GroesseName) -> Element {
    let z = Fragelage::hole().zustand();
    let rechnet = (z.bereich.rechnet)();
    let r = z.bereich.ergebnis.read();
    let Abfrage::Da(Some(Ok(a))) = &*r else {
        return rsx! {};
    };
    let Some(band) = a.baender.gesucht(&name) else {
        return rsx! {};
    };
    let (Some(k), Some(g)) = (band.kleinster.as_ref(), band.groesster.as_ref()) else {
        return rsx! {};
    };
    if gleich(k.wert, g.wert) {
        return rsx! {};
    }
    let v = &a.verzeichnis;
    let (x, y) = (wert(v, &name, k.wert), wert(v, &name, g.wert));
    let titel = t!(
        format!(
            "Über den Bereich: kleinster Wert bei {}, größter bei {}. {}",
            stelle_satz(&k.stelle, v),
            stelle_satz(&g.stelle, v),
            guete_satz(band, &a.baender)
        ),
        format!(
            "Over the range: smallest value at {}, largest at {}. {}",
            stelle_satz(&k.stelle, v),
            stelle_satz(&g.stelle, v),
            guete_satz(band, &a.baender)
        )
    );
    rsx! {
        div { class: if rechnet { "kopf-von-bis blass" } else { "kopf-von-bis" }, title: "{titel}",
            {t!(format!("im Bereich {x} bis {y}"), format!("in the range {x} to {y}"))}
        }
    }
}

/// Ein Sprung an eine Stelle: setzt ihre Werte in die Frage. An einer Stelle, an der ein
/// Katalogwert zwischen den Zeilen liegt, nur ein Satz.
fn sprung(lage: &Fragelage, s: &Kastenstelle, text: &str, ohne_bereiche: bool) -> Element {
    let lage = *lage;
    if s.anspringbar() {
        let s = s.clone();
        rsx! {
            button {
                r#type: "button",
                class: "link",
                title: t!("Diese Werte in die Frage übernehmen", "Take these values into the question"),
                onclick: move |_| {
                    let s = s.clone();
                    lage.aendere(move |f| f.an_stelle(&s, ohne_bereiche));
                },
                "{text}"
            }
        }
    } else {
        rsx! {
            span { title: t!("Ein Wert aus einer Variantentabelle liegt dort zwischen ihren Zeilen; als gewöhnliche Frage lässt sich das nicht stellen.", "A value from a variant table lies there between its rows; it cannot be asked as an ordinary question."),
                "{text}"
            }
        }
    }
}

/// Der Satz unter einem Nachweis zur Unschärfe: erfüllt im ganzen Band, oder kippt wenn …
/// (Klick setzt die Stelle als Arbeitspunkt).
#[component]
pub fn NachweisBand(name: BlockName) -> Element {
    let lage = Fragelage::hole();
    let z = lage.zustand();
    let rechnet = (z.unschaerfe.rechnet)();
    let r = z.unschaerfe.ergebnis.read();
    let Abfrage::Da(Some(Ok(u))) = &*r else {
        return rsx! {};
    };
    let (Some(zustand), Some(band)) = (u.zustand(&name), u.gesamt.nachweis(&name)) else {
        return rsx! {};
    };
    let titel = guete_satz(band, &u.gesamt);
    let schlecht = band
        .schlechtestes()
        .map(|e| nachweiszahl(band, e.wert))
        .unwrap_or_default();
    let blass = if rechnet { " blass" } else { "" };
    match zustand {
        Bandzustand::HaeltImBand => rsx! {
            p { class: "nachweis-satz haelt{blass}", title: "{titel}",
                {t!(format!("erfüllt im ganzen Streubereich (schlechtestens {schlecht})"), format!("holds over the whole scatter range (worst {schlecht})"))}
            }
        },
        Bandzustand::HaeltNicht => rsx! {
            p { class: "nachweis-satz{blass}", title: "{titel}",
                {t!(format!("schon am Wert nicht erfüllt; im Streubereich schlechtestens {schlecht}"), format!("fails already at the value; worst in the scatter range {schlecht}"))}
            }
        },
        Bandzustand::HaeltNurAmWert { kippt } => {
            let satz = t!(
                format!("kippt, wenn {}", stelle_satz(kippt, &u.verzeichnis)),
                format!("tips when {}", stelle_satz(kippt, &u.verzeichnis))
            );
            rsx! {
                p { class: "nachweis-satz kippt{blass}", title: "{titel}",
                    b { {t!("erfüllt am Wert, nicht im ganzen Streubereich: ", "holds at the value, not over the whole scatter range: ")} }
                    {sprung(&lage, kippt, &satz, false)}
                    {t!(format!(" (dort {schlecht})"), format!(" (there {schlecht})"))}
                }
            }
        }
    }
}

/// Der Satz unter einem Nachweis zur Frage über einen Bereich: wo er am schlechtesten
/// steht, mit „dorthin“.
#[component]
pub fn NachweisStelle(name: BlockName) -> Element {
    let lage = Fragelage::hole();
    let z = lage.zustand();
    let rechnet = (z.bereich.rechnet)();
    let r = z.bereich.ergebnis.read();
    let Abfrage::Da(Some(Ok(a))) = &*r else {
        return rsx! {};
    };
    let Some(band) = a.baender.nachweis(&name) else {
        return rsx! {};
    };
    let Some(e) = band.schlechtestes() else {
        return rsx! {};
    };
    let haelt = haelt_bei(band, e.wert);
    let v = &a.verzeichnis;
    let titel = format!(
        "{}. {}",
        alle_werte(&e.stelle, v),
        guete_satz(band, &a.baender)
    );
    let (zahl, wo) = (nachweiszahl(band, e.wert), stelle_satz(&e.stelle, v));
    let satz = if haelt {
        t!(
            format!("erfüllt im ganzen Bereich; am schlechtesten {zahl} ({wo})"),
            format!("holds over the whole range; worst {zahl} ({wo})")
        )
    } else {
        t!(
            format!("nicht im ganzen Bereich erfüllt: am schlechtesten {zahl} ({wo})"),
            format!("does not hold over the whole range: worst {zahl} ({wo})")
        )
    };
    let klasse = match (haelt, rechnet) {
        (true, false) => "nachweis-satz haelt",
        (true, true) => "nachweis-satz haelt blass",
        (false, false) => "nachweis-satz kippt",
        (false, true) => "nachweis-satz kippt blass",
    };
    let springbar = !e.stelle.wirkende.is_empty();
    rsx! {
        p { class: klasse, title: "{titel}",
            "{satz} "
            if springbar {
                {sprung(&lage, &e.stelle, t!("dorthin", "go there"), true)}
            }
        }
    }
}

/// Kopf der Frage über einen Bereich: welche Größen welche Spanne durchlaufen, ob noch
/// gerechnet wird, und wo die schlechteste Stelle liegt.
#[component]
pub fn BereichKopf() -> Element {
    let lage = Fragelage::hole();
    let z = lage.zustand();
    let rechnet = (z.bereich.rechnet)();
    let streut = matches!(&*z.unschaerfe.ergebnis.read(), Abfrage::Da(Some(Ok(u))) if !u.gesamt.kasten.is_empty());
    let r = z.bereich.ergebnis.read();
    let a = match &*r {
        Abfrage::Da(None) => return rsx! {},
        Abfrage::Da(Some(Err(f))) => {
            return rsx! {
                p { class: "meldung fehler",
                    {t!(format!("Über den Bereich nicht rechenbar: {f}"), format!("Not computable over the range: {f}"))}
                }
            };
        }
        Abfrage::Laeuft => {
            return rsx! { p { class: "bereich-kopf leise", {t!("rechnet über den Bereich …", "computing over the range …")} } };
        }
        Abfrage::Ausgefallen => {
            return rsx! { p { class: "meldung fehler", {t!("Die Rechnung über den Bereich brach ab.", "The computation over the range aborted.")} } };
        }
        Abfrage::Da(Some(Ok(a))) => a,
    };
    let v = &a.verzeichnis;
    let spannen: Vec<String> = a
        .baender
        .kasten
        .iter()
        .map(|(g, von, bis)| format!("{} {} … {}", wort(v, g), wert(v, g, *von), wert(v, g, *bis)))
        .collect();
    let urteil = schlechteste(&a.baender).map(|(n, e)| {
        let band = a.baender.nachweis(n);
        let haelt = band.is_none_or(|b| haelt_bei(b, e.wert));
        let zahl = band.map(|b| nachweiszahl(b, e.wert)).unwrap_or_default();
        let wo = stelle_satz(&e.stelle, v);
        let text = if haelt {
            t!(
                format!("Im ganzen Bereich erfüllt: {n} mit {zahl} an der schlechtesten Stelle ({wo})"),
                format!("Holds over the whole range: {n} with {zahl} at the worst point ({wo})")
            )
        } else {
            t!(
                format!("Nicht im ganzen Bereich erfüllt: {n} mit {zahl} an der schlechtesten Stelle ({wo})"),
                format!("Does not hold over the whole range: {n} with {zahl} at the worst point ({wo})")
            )
        };
        (haelt, text, e.stelle.clone())
    });
    rsx! {
        div { class: if rechnet { "bereich-kopf blass" } else { "bereich-kopf" },
            if let Some((haelt, text, stelle)) = urteil {
                p { class: if haelt { "bereich-urteil" } else { "bereich-urteil verletzt" },
                    "{text} "
                    if !stelle.wirkende.is_empty() {
                        {sprung(&lage, &stelle, t!("dorthin", "go there"), true)}
                    }
                }
            }
            p { class: "leise klein",
                {t!("über Bereich: ", "over range: ")}
                {spannen.join(", ")}
                {t!("; die Zahlen unten gelten am Arbeitswert.", "; the numbers below hold at the working value.")}
                if streut {
                    {t!(" Die Streuung der streuenden Größen kommt an jeder Stelle noch dazu.", " The scatter of the uncertain quantities adds at every point.")}
                }
            }
        }
    }
}

/// Streuende Größen ohne Wert in der Frage: ein ruhiger Satz.
#[component]
pub fn OhneWert() -> Element {
    let lage = Fragelage::hole();
    let z = lage.zustand();
    let r = z.unschaerfe.ergebnis.read();
    let Abfrage::Da(Some(Ok(u))) = &*r else {
        return rsx! {};
    };
    if u.ohne_wert.is_empty() {
        return rsx! {};
    }
    let v = &u.verzeichnis;
    let groessen: Vec<String> = u.ohne_wert.iter().map(|g| wort(v, g)).collect();
    rsx! {
        li {
            {t!("Streut, hat aber keinen Wert in der Frage (trägt nichts zur Streuung bei): ", "Scatters, but has no value in the question (adds nothing to the scatter): ")}
            {groessen.join(", ")}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protokoll::Blockkennung;

    /// Eine gewählte Tabellenzeile kann streuen (`7850±3%`): Die Unschärfe wird abgefragt, der
    /// Kern sagt, ob etwas streut; unter `fixed Tabelle` nicht.
    #[test]
    fn zeilenwahl_fragt_die_unschaerfe_ab() {
        let mut f = Frage::leer(protokoll::ModellName::neu("m"));
        let v = Verzeichnis::default();
        assert!(!hat_unsichere(&f, &v));
        f.wahlen.push(protokoll::Wahl {
            auswahl: protokoll::AuswahlName::neu("Werkstoff"),
            zeile: protokoll::ZeilenName::neu("Stahl"),
        });
        assert!(hat_unsichere(&f, &v));
        f.konstanten.push(protokoll::GroesseName::neu("Werkstoff"));
        assert!(!hat_unsichere(&f, &v));
    }

    fn extrem(wert: f64) -> Kastenextrem {
        Kastenextrem {
            wert,
            stelle: Kastenstelle {
                werte: Vec::new(),
                wirkende: Vec::new(),
                katalogwerte: Vec::new(),
            },
            guete: Kastenguete::AlleEcken,
        }
    }

    fn band(mass: Zielmass, von: f64, bis: f64) -> Zielband {
        Zielband {
            mass,
            am_wert: Some(von),
            kleinster: Some(extrem(von)),
            groesster: Some(extrem(bis)),
        }
    }

    #[test]
    fn schlechteste_stelle_ist_verletzt_vor_hoch_ausgelastet() {
        let baender = Kastenbaender {
            kasten: Vec::new(),
            gesucht: Vec::new(),
            nachweise: vec![
                (
                    Blockkennung::Modell(BlockName::neu("Spannung")),
                    band(Zielmass::Auslastung, 0.5, 0.95),
                ),
                (
                    Blockkennung::Modell(BlockName::neu("Spiel")),
                    band(Zielmass::Abstand, -0.1, 0.2),
                ),
            ],
            nicht_rechenbar: None,
            anderer_ast: None,
            abgebrochen: false,
            rechnungen: 4,
        };
        let (n, e) = schlechteste(&baender)
            .map(|(n, e)| (n.clone(), e.wert))
            .unzip();
        assert_eq!(n, Some(BlockName::neu("Spiel")));
        assert_eq!(e, Some(-0.1));
    }

    #[test]
    fn lage_auf_dem_strich() {
        assert!((lage(15.0, 10.0, 20.0) - 0.5).abs() < 1e-12);
        assert!((lage(30.0, 10.0, 20.0) - 1.0).abs() < 1e-12);
        assert!((lage(1.0, 2.0, 2.0) - 0.5).abs() < 1e-12);
    }
}
