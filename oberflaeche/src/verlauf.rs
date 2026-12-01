//! Verlauf einer Zeile "über x" der Ergebnistabelle: Bild mit beiden Achsen logarithmisch,
//! darunter die Zahlen. Die Wahl steht im Abfrageteil der Adresse (`verlauf=gesucht:über`).

use leptos::prelude::*;
use leptos_router::hooks::use_query_map;
use leptos_router::params::ParamsMap;
use protokoll::{
    Abstand, AmRand, FrageFehler, GroesseName, Kreuzung, ModellName, Rand, Tragweitengrenze,
    VERLAUF_SCHLUESSEL, VerlaufAntwort, VerlaufEnde, VerlaufWahl, Verzeichnis,
};

use crate::achsen;
use crate::erkunden::Erkunden;
use crate::format::{self, kurz, spalte, zahl};
use crate::teile::{FehlerMeldung, Meldung, MeldungArt};

/// Antwort auf die Verlaufsanfrage, wie der Server sie liefert.
pub(crate) type Verlaufsergebnis =
    Option<Result<Result<VerlaufAntwort, FrageFehler>, ServerFnError>>;

/// Die Wahl der Adresse und der Verlauf dazu; die Arbeitsseite stellt beides bereit.
#[derive(Clone, Copy)]
pub(crate) struct VerlaufStand {
    pub(crate) wahl: Memo<Option<VerlaufWahl>>,
    pub(crate) ergebnis: Resource<Verlaufsergebnis>,
}

/// Adresse der Arbeitsseite mit der gegebenen Wahl (oder ohne Wahl), sonst unverändert.
pub(crate) fn adresse_mit(
    modell: &ModellName,
    abfrage: &ParamsMap,
    wahl: Option<&VerlaufWahl>,
) -> String {
    let mut abfrage = abfrage.clone();
    abfrage.remove(VERLAUF_SCHLUESSEL);
    if let Some(w) = wahl {
        abfrage.insert(VERLAUF_SCHLUESSEL, w.als_wert());
    }
    format!("/modell/{modell}{}", abfrage.to_query_string())
}

/// Ziehen des Arbeitspunkts: der gezeigte Punkt während der Geste und die Lage des
/// zuletzt gezeichneten Bilds.
///
/// Gehört zur Arbeitsseite, nicht zum Bild: jede neue Antwort baut das Bild neu, die Geste
/// läuft weiter. Bewegung und Loslassen hört das Fenster.
#[derive(Clone, Copy)]
pub(crate) struct Zug {
    punkt: RwSignal<Option<(f64, f64)>>,
    lage: StoredValue<Option<Lage>>,
    zieht: StoredValue<bool>,
}

impl Zug {
    pub(crate) fn neu() -> Self {
        Self {
            punkt: RwSignal::new(None),
            lage: StoredValue::new(None),
            zieht: StoredValue::new(false),
        }
    }

    /// Ein Schritt der Geste an der Pixelspalte `px` des Bilds.
    fn bewege(self, erkunden: Erkunden, px: f64, ende: bool) {
        let Some((ueber, (x, y))) = self.lage.with_value(|l| {
            l.as_ref()
                .and_then(|l| Some((l.ueber.clone(), l.punkt(px)?)))
        }) else {
            return;
        };
        self.punkt.set((!ende).then_some((x, y)));
        erkunden.schritt(ueber, x, ende);
    }
}

/// Hört Bewegung und Loslassen im ganzen Fenster, solange der Arbeitspunkt gezogen wird.
pub(crate) fn ziehen_verfolgen(erkunden: Erkunden) {
    let zug = erkunden.zug;
    let ziehen = move |ev: leptos::ev::PointerEvent| {
        if zug.zieht.get_value()
            && let Some(px) = spalte_im_bild(&ev, false)
        {
            zug.bewege(erkunden, px, false);
        }
    };
    let loslassen = move |ev: leptos::ev::PointerEvent| {
        if zug.zieht.get_value() {
            zug.zieht.set_value(false);
            match spalte_im_bild(&ev, false) {
                Some(px) => zug.bewege(erkunden, px, true),
                None => zug.punkt.set(None),
            }
        }
    };
    // Mit der Seite enden auch die Hörer; sonst läsen sie verworfene Signale.
    let hoerer = [
        window_event_listener(leptos::ev::pointermove, ziehen),
        window_event_listener(leptos::ev::pointerup, loslassen),
        window_event_listener(leptos::ev::pointercancel, loslassen),
    ];
    on_cleanup(move || {
        for h in hoerer {
            h.remove();
        }
    });
}

/// Lage des gezeichneten Bilds: Abbildung der x-Achse und die Kurve, aufsteigend in x.
#[derive(Clone)]
struct Lage {
    lx: Log,
    kurve: Vec<(f64, f64)>,
    ueber: GroesseName,
}

impl Lage {
    /// Punkt auf der Kurve zur Pixelspalte, nie über ein Ende der Kurve hinaus.
    fn punkt(&self, px: f64) -> Option<(f64, f64)> {
        let (erster, letzter) = (self.kurve.first()?, self.kurve.last()?);
        let x = self
            .lx
            .wert(px.clamp(LINKS, BREITE - RECHTS))
            .clamp(erster.0, letzter.0);
        Some((x, auf_kurve(&self.kurve, x)?))
    }
}

/// Wert der Kurve bei x, linear zwischen Nachbarpunkten in doppelt logarithmischer Lage.
fn auf_kurve(kurve: &[(f64, f64)], stelle: f64) -> Option<f64> {
    let rechts = kurve.partition_point(|p| p.0 < stelle);
    let links = rechts.checked_sub(1).and_then(|j| kurve.get(j));
    match (links, kurve.get(rechts)) {
        (Some(l), Some(r)) if r.0 > l.0 => {
            let anteil = (stelle.ln() - l.0.ln()) / (r.0.ln() - l.0.ln());
            Some((l.1.ln() + anteil * (r.1.ln() - l.1.ln())).exp())
        }
        (_, Some(r)) => Some(r.1),
        (Some(l), None) => Some(l.1),
        (None, None) => None,
    }
}

/// Pixelspalte des Zeigers im Bild des Verlaufs; mit `nur_im_bild` `None`, wenn der Zeiger
/// nicht über dem Bild steht.
fn spalte_im_bild(ev: &leptos::ev::PointerEvent, nur_im_bild: bool) -> Option<f64> {
    use web_sys::wasm_bindgen::JsCast;
    let svg = document().query_selector("svg.verlauf-svg").ok()??;
    if nur_im_bild {
        let ziel = ev.target()?.dyn_into::<web_sys::Element>().ok()?;
        if !svg.contains(Some(&ziel)) {
            return None;
        }
    }
    let r = svg.get_bounding_client_rect();
    (r.width() > 0.0).then(|| (f64::from(ev.client_x()) - r.left()) * BREITE / r.width())
}

/// Der Verlauf unter der Tabelle der gesuchten Größe, falls die Wahl sie betrifft. Der
/// Arbeitspunkt lässt sich im Bild waagerecht ziehen; er bleibt auf der Kurve.
#[component]
pub(crate) fn VerlaufBereich(modell: ModellName, gesucht: GroesseName) -> impl IntoView {
    let stand = use_context::<VerlaufStand>();
    let erkunden = use_context::<Erkunden>();
    let abfrage = use_query_map();
    move || {
        let stand = stand?;
        let wahl = stand.wahl.get().filter(|w| w.gesucht == gesucht)?;
        let gesucht = gesucht.clone();
        let modell = modell.clone();
        let schliessen = move || adresse_mit(&modell, &abfrage.get(), None);
        let druecken = move |ev: leptos::ev::PointerEvent| {
            let Some(e) = erkunden else {
                return;
            };
            if ev.button() != 0 {
                return;
            }
            let Some(px) = spalte_im_bild(&ev, true) else {
                return;
            };
            ev.prevent_default();
            e.zug.zieht.set_value(true);
            e.zug.bewege(e, px, false);
        };
        let zug = erkunden.map_or_else(Zug::neu, |e| e.zug);
        Some(view! {
            <div
                class="verlauf"
                on:pointerdown=druecken
            >
                <p class="verlauf-kopf">
                    {format!("Verlauf von {} über {}", wahl.gesucht, wahl.ueber)}
                    " " <a href=schliessen>"schließen"</a>
                </p>
                <Transition fallback=|| view! { <p>"Rechne den Verlauf …"</p> }>
                    {move || {
                        let gesucht = gesucht.clone();
                        Suspend::new(async move {
                            let blass = erkunden.and_then(|e| e.blass.get_untracked());
                            match stand.ergebnis.await {
                                None => ().into_any(),
                                Some(Err(f)) => view! { <Meldung art=MeldungArt::Fehler text=f.to_string()/> }.into_any(),
                                Some(Ok(Err(f))) => {
                                    // Beim Erkunden bleibt der letzte gültige Stand stehen.
                                    let letzter = erkunden
                                        .filter(|e| e.aktiv.get_untracked())
                                        .and_then(|e| e.letzter_verlauf.get_untracked());
                                    match letzter {
                                        Some(v) => view! {
                                            <FehlerMeldung fehler=f/>
                                            <p class="rest">"Letzter gültiger Stand:"</p>
                                            {verlauf(&v, &gesucht, zug, blass.as_ref())}
                                        }
                                        .into_any(),
                                        None => view! { <FehlerMeldung fehler=f/> }.into_any(),
                                    }
                                }
                                Some(Ok(Ok(v))) => verlauf(&v, &gesucht, zug, blass.as_ref()),
                            }
                        })
                    }}
                </Transition>
            </div>
        })
    }
}

/// Bild, Sätze zu Tragweite und Übergängen, Zahlentabelle.
fn verlauf(
    v: &VerlaufAntwort,
    gesucht: &GroesseName,
    zug: Zug,
    blass: Option<&VerlaufAntwort>,
) -> AnyView {
    let Some(k) = v.gesucht.iter().position(|g| g == gesucht) else {
        return view! { <Meldung art=MeldungArt::Hinweis text=format!("{gesucht} ist im Verlauf nicht gesucht.")/> }.into_any();
    };
    let saetze = saetze(v, k);
    // Die blasse Kurve vor dem Verstellen, wenn sie dieselbe Wahl zeigt.
    let blass = blass.filter(|b| b.ueber == v.ueber).and_then(|b| {
        b.gesucht
            .iter()
            .position(|g| g == gesucht)
            .map(|j| kurve(b, j))
    });
    view! {
        {bild(v, k, zug, blass.as_deref())}
        <ul class="verlauf-saetze">{saetze.into_iter().map(|s| view! { <li>{s}</li> }).collect_view()}</ul>
        {tabelle(v, k)}
    }
    .into_any()
}

/// Der Wert von x bei einem Faktor um den Ort.
fn x_bei(v: &VerlaufAntwort, faktor: f64) -> Option<f64> {
    v.punkte.get(v.ort).map(|o| o.x * faktor)
}

/// Seitenname für Sätze.
fn seite(oben: bool) -> &'static str {
    if oben { "Nach oben" } else { "Nach unten" }
}

/// Ende einer Seite in Worten; `None`, wenn alle Punkte gelöst sind. `AstEndet` und
/// `NichtLoesbar` sind verschieden benannt: Der Ast hört auf, oder der Löser scheitert.
fn ende_text(v: &VerlaufAntwort, ende: &VerlaufEnde, oben: bool) -> Option<String> {
    let s = seite(oben);
    match ende {
        VerlaufEnde::Vollstaendig => None,
        VerlaufEnde::BereichVonX => {
            Some(format!("{s} endet der Verlauf am Bereich von {}.", v.ueber))
        }
        VerlaufEnde::NichtLoesbar {
            faktor,
            erreicht,
            am_rand,
            fehler,
        } => {
            let grund = randgrund(am_rand).map_or_else(String::new, |g| format!(", weil {g}"));
            Some(format!(
                "{s} gelöst bis Faktor {}; der Punkt bei Faktor {} ist nicht lösbar{grund}: {fehler}",
                format::faktor(*erreicht),
                format::faktor(*faktor)
            ))
        }
        VerlaufEnde::AstEndet {
            faktor,
            erreicht,
            am_rand,
        } => {
            let grund = randgrund(am_rand).map_or_else(String::new, |g| format!(", weil {g}"));
            Some(format!(
                "{s} endet der Lösungsast bei Faktor {}, vor Faktor {}{grund}; der Verlauf springt nicht auf einen anderen Ast.",
                format::faktor(*erreicht),
                format::faktor(*faktor)
            ))
        }
    }
}

/// "y den unteren Rand seines Bereichs erreicht", mehrere mit "und"; `None` ohne Größe am Rand.
fn randgrund(am_rand: &[AmRand]) -> Option<String> {
    let teile: Vec<String> = am_rand
        .iter()
        .map(|r| {
            let welcher = match r.rand {
                Rand::Unten => "unteren",
                Rand::Oben => "oberen",
            };
            format!("{} den {welcher} Rand seines Bereichs erreicht", r.groesse)
        })
        .collect();
    (!teile.is_empty()).then(|| teile.join(" und "))
}

/// Kurzbeschriftung des Endes im Bild.
fn ende_marke(ende: &VerlaufEnde) -> Option<&'static str> {
    match ende {
        VerlaufEnde::Vollstaendig => None,
        VerlaufEnde::BereichVonX => Some("Bereich"),
        VerlaufEnde::NichtLoesbar { .. } => Some("nicht lösbar"),
        VerlaufEnde::AstEndet { .. } => Some("Ast endet"),
    }
}

fn saetze(v: &VerlaufAntwort, k: usize) -> Vec<String> {
    let mut saetze = Vec::new();
    if let Some(t) = v
        .tragweiten
        .iter()
        .find(|t| v.gesucht.get(k) == Some(&t.gesucht))
    {
        let gesucht = &t.gesucht;
        let satz = if t.exponent.abs() < 1e-6 {
            format!("{} wirkt in diesem Verlauf nicht auf {gesucht}.", v.ueber)
        } else {
            let bereich = match (t.unten, t.oben) {
                (Tragweitengrenze::BisRandDesVerlaufs, Tragweitengrenze::BisRandDesVerlaufs) => {
                    "im ganzen Verlauf".to_owned()
                }
                (Tragweitengrenze::Bei(u), Tragweitengrenze::BisRandDesVerlaufs) => {
                    format!("von Faktor {} bis zum Rand des Verlaufs", format::faktor(u))
                }
                (Tragweitengrenze::BisRandDesVerlaufs, Tragweitengrenze::Bei(o)) => {
                    format!("vom Rand des Verlaufs bis Faktor {}", format::faktor(o))
                }
                (Tragweitengrenze::Bei(u), Tragweitengrenze::Bei(o)) => {
                    format!("von Faktor {} bis {}", format::faktor(u), format::faktor(o))
                }
            };
            format!(
                "Die Kurzform mit Exponent {} weicht {bereich} höchstens 5 % vom Verlauf ab.",
                kurz(t.exponent)
            )
        };
        saetze.push(satz);
    }
    for u in &v.uebergaenge {
        let mut kreuzungen = Vec::new();
        for k in [u.unten, u.oben] {
            if let Kreuzung::Bei(f) = k {
                let x = x_bei(v, f)
                    .map_or_else(String::new, |x| format!(" ({} = {})", v.ueber, kurz(x)));
                kreuzungen.push(format!("Faktor {}{x}", format::faktor(f)));
            }
        }
        let wahr = if kreuzungen.is_empty() {
            "im Verlauf kein Übergang".to_owned()
        } else {
            format!("Auslastung 1 bei {}", kreuzungen.join(" und "))
        };
        let erste = match u.erste_ordnung {
            Some(Abstand::Faktor(f)) => format!("; erste Näherung {}", format::faktor(f)),
            Some(Abstand::Fern) => "; erste Näherung: fern".to_owned(),
            Some(Abstand::KeinEinfluss) => "; erste Näherung: kein Einfluss".to_owned(),
            None => String::new(),
        };
        saetze.push(format!("{}: {wahr}{erste}.", u.block));
    }
    saetze.extend(ende_text(v, &v.ende_unten, false));
    saetze.extend(ende_text(v, &v.ende_oben, true));
    saetze
}

const BREITE: f64 = 560.0;
const HOEHE: f64 = 320.0;
const LINKS: f64 = 70.0;
const RECHTS: f64 = 20.0;
const OBEN: f64 = 28.0;
const UNTEN: f64 = 45.0;

/// Logarithmische Abbildung eines Wertebereichs auf eine Strecke in Pixeln.
#[derive(Clone, Copy)]
struct Log {
    lo: f64,
    hi: f64,
    von: f64,
    bis: f64,
}

impl Log {
    /// Bereich der positiven Werte mit 5 % Rand in der Dekade.
    fn neu(werte: impl Iterator<Item = f64>, von: f64, bis: f64) -> Option<Self> {
        let (lo, hi) = werte
            .filter(|w| w.is_finite() && *w > 0.0)
            .map(f64::ln)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
                (lo.min(x), hi.max(x))
            });
        if !lo.is_finite() || !hi.is_finite() {
            return None;
        }
        let rand = if hi > lo { (hi - lo) * 0.05 } else { 0.1 };
        Some(Self {
            lo: lo - rand,
            hi: hi + rand,
            von,
            bis,
        })
    }

    fn px(self, w: f64) -> f64 {
        self.von + (w.ln() - self.lo) / (self.hi - self.lo) * (self.bis - self.von)
    }

    fn unten(self) -> f64 {
        self.lo.exp()
    }

    fn oben(self) -> f64 {
        self.hi.exp()
    }

    /// Wert zur Pixelstelle, die Umkehrung von [`Log::px`].
    fn wert(self, px: f64) -> f64 {
        (self.lo + (px - self.von) / (self.bis - self.von) * (self.hi - self.lo)).exp()
    }
}

/// Positive Punkte (x, y) der k-ten Gesuchten, aufsteigend in x.
fn kurve(v: &VerlaufAntwort, k: usize) -> Vec<(f64, f64)> {
    let mut werte: Vec<(f64, f64)> = v
        .punkte
        .iter()
        .filter_map(|p| p.werte.get(k).map(|y| (p.x, *y)))
        .filter(|(x, y)| *x > 0.0 && *y > 0.0 && x.is_finite() && y.is_finite())
        .collect();
    werte.sort_by(|a, b| a.0.total_cmp(&b.0));
    werte
}

/// Bereiche von x, in denen ein Nachweis verletzt ist (Auslastung über 1): je Nachweis
/// die Strecken zwischen den Kreuzungen, in doppelt logarithmischer Lage eingeschätzt.
fn verletzte_strecken(v: &VerlaufAntwort) -> Vec<(String, f64, f64)> {
    let mut strecken = Vec::new();
    for (j, name) in v.nachweise.iter().enumerate() {
        let mut punkte: Vec<(f64, f64)> = v
            .punkte
            .iter()
            .filter_map(|p| Some((p.x, p.auslastungen.get(j).copied().flatten()?)))
            .filter(|(x, a)| *x > 0.0 && *a > 0.0 && a.is_finite())
            .collect();
        punkte.sort_by(|a, b| a.0.total_cmp(&b.0));
        let kreuzung = |a: (f64, f64), b: (f64, f64)| {
            let t = -a.1.ln() / (b.1.ln() - a.1.ln());
            (a.0.ln() + t * (b.0.ln() - a.0.ln())).exp()
        };
        let mut anfang: Option<f64> = None;
        let mut vorher: Option<(f64, f64)> = None;
        for &p in &punkte {
            let verletzt = p.1 > 1.0;
            match (vorher, anfang, verletzt) {
                (None, _, true) => anfang = Some(p.0),
                (Some(a), None, true) => anfang = Some(kreuzung(a, p)),
                (Some(a), Some(von), false) => {
                    strecken.push((name.to_string(), von, kreuzung(a, p)));
                    anfang = None;
                }
                _ => {}
            }
            vorher = Some(p);
        }
        if let (Some(von), Some(letzter)) = (anfang, vorher) {
            strecken.push((name.to_string(), von, letzter.0));
        }
    }
    strecken
}

fn titel(v: &Verzeichnis, name: &GroesseName) -> String {
    match v.groesse(name).map_or("", |g| g.einheit.as_str()) {
        "" | "1" => name.to_string(),
        e => format!("{name} [{e}]"),
    }
}

/// Das Bild: Gitter, Tragweite, verletzte Strecken, Übergänge, Kurzform, Verlauf, blasse
/// Kurve vor dem Verstellen, Ort (ziehbar), Enden.
fn bild(v: &VerlaufAntwort, k: usize, zug: Zug, blass: Option<&[(f64, f64)]>) -> AnyView {
    let werte = kurve(v, k);
    let alle = || werte.iter().chain(blass.into_iter().flatten());
    let ort = v
        .punkte
        .get(v.ort)
        .and_then(|p| p.werte.get(k).map(|y| (p.x, *y)));
    let gesucht = v
        .gesucht
        .get(k)
        .cloned()
        .unwrap_or_else(|| GroesseName::neu(""));
    let (Some(lx), Some(ly), Some((x0, y0))) = (
        Log::neu(alle().map(|w| w.0), LINKS, BREITE - RECHTS),
        Log::neu(alle().map(|w| w.1), HOEHE - UNTEN, OBEN),
        ort.filter(|(x, y)| *x > 0.0 && *y > 0.0),
    ) else {
        return view! {
            <Meldung art=MeldungArt::Hinweis text="Werte nicht positiv: kein logarithmisches Bild, nur die Tabelle.".to_owned()/>
        }
        .into_any();
    };
    let linie = werte
        .iter()
        .map(|(x, y)| format!("{:.1},{:.1}", lx.px(*x), ly.px(*y)))
        .collect::<Vec<_>>()
        .join(" ");
    let exponent = v
        .punkte
        .get(v.ort)
        .and_then(|p| p.exponenten.get(k))
        .copied()
        .unwrap_or(0.0);
    let kurzform = |x: f64| y0 * (x / x0).powf(exponent);
    let (xa, xb) = (lx.unten(), lx.oben());
    let gerade = format!(
        "{:.1},{:.1} {:.1},{:.1}",
        lx.px(xa),
        ly.px(kurzform(xa)),
        lx.px(xb),
        ly.px(kurzform(xb))
    );
    let tragweite = v.tragweiten.iter().find(|t| t.gesucht == gesucht).map(|t| {
        let rand = |g: Tragweitengrenze, ende: f64| match g {
            Tragweitengrenze::Bei(f) => lx.px(x0 * f),
            Tragweitengrenze::BisRandDesVerlaufs => ende,
        };
        let a = rand(t.unten, LINKS).max(LINKS);
        let b = rand(t.oben, BREITE - RECHTS).min(BREITE - RECHTS);
        view! { <rect class="tragweite" x=a y=OBEN width=(b - a).max(0.0) height=HOEHE - OBEN - UNTEN><title>"Tragweite der Kurzform"</title></rect> }
    });
    let unten = HOEHE - UNTEN;
    zug.lage.set_value(Some(Lage {
        lx,
        kurve: werte.clone(),
        ueber: v.ueber.clone(),
    }));
    let (verletzt, blasse_linie, gezogen) = ueberlagerung(v, lx, ly, zug, blass);
    let marken = marken(v, lx, x0, &werte);
    let gitter = gitter(lx, ly);
    let x_titel = titel(&v.verzeichnis, &v.ueber);
    let y_titel = titel(&v.verzeichnis, &gesucht);
    view! {
        <div class="bild kurve verlauf-bild">
            <svg
                class="verlauf-svg"
                width=BREITE
                height=HOEHE
                viewBox=format!("0 0 {BREITE} {HOEHE}")
                role="img"
                aria-label=format!("Verlauf von {gesucht} über {}", v.ueber)
            >
                <defs>
                    <clipPath id="verlauf-flaeche">
                        <rect x=LINKS y=OBEN width=BREITE - LINKS - RECHTS height=HOEHE - OBEN - UNTEN/>
                    </clipPath>
                </defs>
                {tragweite}
                {verletzt}
                {gitter}
                <line class="achse" x1=LINKS y1=unten x2=BREITE - RECHTS y2=unten/>
                <line class="achse" x1=LINKS y1=OBEN x2=LINKS y2=unten/>
                <text x=(LINKS + BREITE - RECHTS) / 2.0 y=HOEHE - 8.0 text-anchor="middle">{x_titel}</text>
                <text x=LINKS y=OBEN - 6.0 text-anchor="start">{y_titel}</text>
                {marken}
                <g clip-path="url(#verlauf-flaeche)">
                    {blasse_linie}
                    <polyline class="kurzform" points=gerade/>
                    <polyline class="modell" points=linie/>
                </g>
                <circle class="ort" cx=lx.px(x0) cy=ly.px(y0) r="5"><title>{format!("Ort: {} = {}, {gesucht} = {}. Waagerecht ziehen, um {} zu verstellen.", v.ueber, zahl(x0), zahl(y0), v.ueber)}</title></circle>
                {gezogen}
            </svg>
            <p class="rest">"Linie: Verlauf. Gestrichelt: Kurzform mit dem Exponenten am Ort. Punkt: Ort, waagerecht ziehbar. Hinterlegt: Tragweite der Kurzform (höchstens 5 % Abweichung). Rot getönt: ein Nachweis ist verletzt. Senkrecht: Auslastung 1 eines Nachweises. Blass: Verlauf vor dem Verstellen einer anderen Größe."</p>
        </div>
    }
    .into_any()
}

/// Was über dem Gitter liegt: verletzte Strecken, die blasse Kurve vor dem Verstellen und
/// der Punkt, der gerade gezogen wird.
fn ueberlagerung(
    v: &VerlaufAntwort,
    lx: Log,
    ly: Log,
    zug: Zug,
    blass: Option<&[(f64, f64)]>,
) -> (
    impl IntoView + use<>,
    impl IntoView + use<>,
    impl IntoView + use<>,
) {
    let unten = HOEHE - UNTEN;
    let verletzt = verletzte_strecken(v)
        .into_iter()
        .map(|(name, a, b)| {
            let (pa, pb) = (lx.px(a).max(LINKS), lx.px(b).min(BREITE - RECHTS));
            view! {
                <rect class="verletzt" x=pa y=OBEN width=(pb - pa).max(0.0) height=unten - OBEN>
                    <title>{format!("{name} verletzt (Auslastung über 1)")}</title>
                </rect>
            }
        })
        .collect_view();
    let blasse_linie = blass.map(|b| {
        let punkte = b
            .iter()
            .map(|(x, y)| format!("{:.1},{:.1}", lx.px(*x), ly.px(*y)))
            .collect::<Vec<_>>()
            .join(" ");
        view! { <polyline class="blass" points=punkte><title>"Verlauf vor dem Verstellen"</title></polyline> }
    });
    let ueber_name = v.ueber.clone();
    let gezogen = move || {
        zug.punkt.get().map(|(x, y)| {
            view! {
                <circle class="zug" cx=lx.px(x) cy=ly.px(y) r="6"/>
                <text class="zug" x=lx.px(x) + 8.0 y=ly.px(y) - 8.0>{format!("{ueber_name} = {}", zahl(x))}</text>
            }
        })
    };
    (verletzt, blasse_linie, gezogen)
}

/// Senkrechte Linien: Übergang jedes Nachweises mit Namen, Ende jeder unvollständigen Seite.
fn marken(v: &VerlaufAntwort, lx: Log, x0: f64, werte: &[(f64, f64)]) -> impl IntoView + use<> {
    let mut marken: Vec<Marke> = v
        .uebergaenge
        .iter()
        .flat_map(|u| {
            [u.unten, u.oben]
                .into_iter()
                .filter_map(move |kr| match kr {
                    Kreuzung::Bei(f) => Some((u.block.to_string(), f)),
                    Kreuzung::KeinUebergangImVerlauf => None,
                })
        })
        .map(|(name, f)| Marke {
            x: lx.px(x0 * f),
            titel: format!("{name}: Auslastung 1 bei Faktor {}", zahl(f)),
            text: name,
            klasse: "uebergang",
        })
        .collect();
    for (ende, rand) in [(&v.ende_unten, werte.first()), (&v.ende_oben, werte.last())] {
        if let (Some(text), Some((x, _))) = (ende_marke(ende), rand) {
            marken.push(Marke {
                x: lx.px(*x),
                text: text.to_owned(),
                titel: text.to_owned(),
                klasse: "ende",
            });
        }
    }
    let unten = HOEHE - UNTEN;
    staffeln(&mut marken)
        .into_iter()
        .map(|(m, links, y)| {
            view! {
                <g class=m.klasse>
                    <title>{m.titel.clone()}</title>
                    <line x1=m.x y1=OBEN x2=m.x y2=unten/>
                    <text x=links y=y>{m.text.clone()}</text>
                </g>
            }
        })
        .collect_view()
}

/// Eine senkrechte Linie mit Beschriftung am oberen Bildrand.
struct Marke {
    x: f64,
    text: String,
    titel: String,
    klasse: &'static str,
}

/// Ungefähre Breite einer Beschriftung in Pixeln (0.75rem).
fn textbreite(text: &str) -> f64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "Länge einer Beschriftung, klein"
    )]
    let zeichen = text.chars().count() as f64;
    zeichen * 6.5
}

/// Legt die Beschriftungen von links nach rechts in Zeilen am oberen Bildrand: rechts der
/// Linie, am rechten Rand links davon; kommt eine der vorigen in derselben Zeile zu nahe,
/// eine Zeile tiefer. Gibt je Marke den linken Rand des Texts und seine Höhe.
fn staffeln(marken: &mut [Marke]) -> Vec<(&Marke, f64, f64)> {
    marken.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mut zeilen: Vec<f64> = Vec::new();
    marken
        .iter()
        .map(|m| {
            let breite = textbreite(&m.text);
            let links = if m.x + 3.0 + breite > BREITE - RECHTS {
                m.x - 3.0 - breite
            } else {
                m.x + 3.0
            };
            let zeile = if let Some(i) = zeilen.iter().position(|rechts| links > rechts + 4.0) {
                if let Some(rechts) = zeilen.get_mut(i) {
                    *rechts = links + breite;
                }
                i
            } else {
                zeilen.push(links + breite);
                zeilen.len() - 1
            };
            #[expect(clippy::cast_precision_loss, reason = "wenige Zeilen")]
            let y = OBEN + 12.0 + 13.0 * zeile as f64;
            (m, links, y)
        })
        .collect()
}

fn gitter(lx: Log, ly: Log) -> impl IntoView + use<> {
    let unten = HOEHE - UNTEN;
    let senkrecht = achsen::logarithmisch(lx.unten(), lx.oben())
        .into_iter()
        .map(move |t| {
            let x = lx.px(t.wert);
            view! {
                <line class="gitter" x1=x y1=OBEN x2=x y2=unten/>
                <text x=x y=unten + 16.0 text-anchor="middle">{t.text}</text>
            }
        });
    let waagerecht = achsen::logarithmisch(ly.unten(), ly.oben())
        .into_iter()
        .map(move |t| {
            let y = ly.px(t.wert);
            view! {
                <line class="gitter" x1=LINKS y1=y x2=BREITE - RECHTS y2=y/>
                <text x=LINKS - 6.0 y=y + 4.0 text-anchor="end">{t.text}</text>
            }
        });
    view! { {senkrecht.collect_view()} {waagerecht.collect_view()} }
}

/// Die Zahlen des Verlaufs, markierbar zum Kopieren.
fn tabelle(v: &VerlaufAntwort, k: usize) -> impl IntoView + use<> {
    let gesucht = v
        .gesucht
        .get(k)
        .cloned()
        .unwrap_or_else(|| GroesseName::neu(""));
    let ohne = |werte: Vec<f64>| -> Vec<String> {
        spalte(&werte.into_iter().map(|w| (w, None)).collect::<Vec<_>>())
    };
    let mut spalten = vec![
        ohne(v.punkte.iter().map(|p| p.faktor).collect()),
        ohne(v.punkte.iter().map(|p| p.x).collect()),
        ohne(
            v.punkte
                .iter()
                .filter_map(|p| p.werte.get(k).copied())
                .collect(),
        ),
        ohne(
            v.punkte
                .iter()
                .filter_map(|p| p.exponenten.get(k).copied())
                .collect(),
        ),
    ];
    let mut koepfe = vec![
        "Faktor".to_owned(),
        titel(&v.verzeichnis, &v.ueber),
        titel(&v.verzeichnis, &gesucht),
        format!("Exponent über {}", v.ueber),
    ];
    for (j, n) in v.nachweise.iter().enumerate() {
        let auslastungen: Vec<Option<f64>> = v
            .punkte
            .iter()
            .map(|p| p.auslastungen.get(j).copied().flatten())
            .collect();
        let texte = ohne(auslastungen.iter().map(|a| a.unwrap_or(0.0)).collect());
        spalten.push(
            texte
                .into_iter()
                .zip(auslastungen)
                .map(|(t, a)| if a.is_some() { t } else { "–".to_owned() })
                .collect(),
        );
        koepfe.push(format!("Auslastung {n}"));
    }
    let (jede, gewaehlt) = zeilen_auswahl(v.punkte.len(), v.ort);
    let anzahl = gewaehlt.len();
    let zeilen = gewaehlt
        .into_iter()
        .map(|i| {
            let klasse = (i == v.ort).then_some("ort");
            let zellen = spalten
                .iter()
                .map(|s| view! { <td class="zahl">{s.get(i).cloned().unwrap_or_default()}</td> })
                .collect_view();
            view! { <tr class=klasse>{zellen}</tr> }
        })
        .collect_view();
    let koepfe = koepfe
        .into_iter()
        .map(|t| view! { <th>{t}</th> })
        .collect_view();
    let hinweis = if jede > 1 {
        format!(
            "{anzahl} von {} Punkten: jede {jede}. Zeile, dazu Ort und beide Enden; die Zeile des Orts ist hervorgehoben.",
            v.punkte.len()
        )
    } else {
        format!("{anzahl} Punkte; die Zeile des Orts ist hervorgehoben.")
    };
    view! {
        <div class="verlauf-zahlen">
            <table>
                <thead><tr>{koepfe}</tr></thead>
                <tbody>{zeilen}</tbody>
            </table>
        </div>
        <p class="rest">{hinweis}</p>
    }
}

/// Höchstzahl der Zeilen der Zahlentabelle; die Kurve zeigt alle Punkte.
const TABELLE_ZEILEN: usize = 41;

/// Zeilen der Tabelle: jede n-te vom Ort aus, dazu Ort und beide Enden, höchstens
/// [`TABELLE_ZEILEN`]. Gibt n und die Indizes aufsteigend.
fn zeilen_auswahl(anzahl: usize, ort: usize) -> (usize, Vec<usize>) {
    if anzahl <= TABELLE_ZEILEN {
        return (1, (0..anzahl).collect());
    }
    // Vom Ort aus je Seite höchstens (anzahl - 1) / jede Zeilen, mit den Enden zusammen
    // höchstens TABELLE_ZEILEN.
    let jede = (anzahl - 1).div_ceil(TABELLE_ZEILEN - 3);
    let indizes = (0..anzahl)
        .filter(|&i| i == 0 || i + 1 == anzahl || i.abs_diff(ort) % jede == 0)
        .collect();
    (jede, indizes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabelle_hoechstens_41_zeilen() {
        for (anzahl, ort) in [
            (201, 100),
            (201, 0),
            (201, 200),
            (150, 37),
            (41, 20),
            (5, 2),
        ] {
            let (_, z) = zeilen_auswahl(anzahl, ort);
            assert!(z.len() <= TABELLE_ZEILEN, "{anzahl}/{ort}: {}", z.len());
            assert!(z.contains(&0) && z.contains(&ort) && z.contains(&(anzahl - 1)));
            assert!(z.windows(2).all(|w| w[0] < w[1]));
        }
        assert_eq!(zeilen_auswahl(201, 100).0, 6);
    }
}
