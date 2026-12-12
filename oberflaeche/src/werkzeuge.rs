//! Werkzeuge der Fragen-Werkbank: fester Ergebniskopf, Einfluss als Matrix, Nachweise mit
//! Auslastung, Rechengang, Bestes und die Rechnung. Alle lesen die letzte gültige Antwort
//! aus einem Signal (kein eigenes Laden, kein Suspense) und teilen die Auswahl; eine neue
//! Antwort ersetzt nur die Zahlen, der Arbeitsbereich bleibt stehen. Eine veraltete Antwort
//! (die Frage hat sich geändert, die neue rechnet noch oder scheitert) wird blass.

use leptos::prelude::*;
use leptos_router::hooks::use_query_map;
use leptos_router::params::ParamsMap;
use protokoll::{
    Abstand, Antwort, Bewertung, BlockName, Ergebnis, Frage, FrageFehler, Fruehergebnis,
    GroesseInfo, GroesseName, ModellName, NachweisStand, Rolle, VERLAUF_SCHLUESSEL, VerlaufWahl,
    Verzeichnis, Wertart, Zustand,
};

use crate::antwort::{bewertung, letzter_guter_stand, satzgroesse};
use crate::auswahl::{Auswahl, Gewaehlt, Nachher};
use crate::format::{Aussage, einfluss_text, kurz, mass_faktor, satz};
use crate::teile::{Balken, FehlerMeldung, Meldung, MeldungArt, gezeigt};

/// Die Antwort für alle Werkzeuge.
#[derive(Clone, Copy)]
pub(crate) struct Antwortstand {
    /// Letzte gültige Antwort.
    pub(crate) antwort: RwSignal<Option<Antwort>>,
    /// Fehler der Frage der Adresse, wenn ihre Antwort gescheitert ist.
    pub(crate) fehler: Memo<Option<FrageFehler>>,
    /// Die gezeigte Antwort gehört nicht zur Frage der Adresse.
    pub(crate) veraltet: Memo<bool>,
    /// Die Antwort auf die Frage der Adresse ist noch unterwegs.
    pub(crate) rechnet: Memo<bool>,
    /// Die Frage der Adresse sucht etwas.
    pub(crate) gefragt: Memo<bool>,
    /// Antwort auf die Frage beim Öffnen der Vorwahl: der Server zeichnet die Werkzeuge
    /// mit ihr, das Hydrieren findet sie wieder. Hängt nicht an der Frage, die Werkzeuge
    /// werden beim Ändern also nicht neu gebaut.
    pub(crate) erste: Resource<Option<ErsteAntwort>>,
    pub(crate) erkunden: crate::erkunden::Erkunden,
    /// Stand des Säens ohne Signal: [`SAAT_OFFEN`], [`SAAT_LAEUFT`] oder [`SAAT_FERTIG`].
    /// Auf dem Server laufen mehrere Suspense gleichzeitig auf verschiedenen Fäden; ein
    /// Signal, das einer schreibt, während ein anderer es liest, bricht ab. Darum sät genau
    /// einer, und die anderen warten, bis er fertig ist, bevor sie lesen.
    pub(crate) saat: StoredValue<std::sync::Arc<std::sync::atomic::AtomicU8>>,
}

pub(crate) const SAAT_OFFEN: u8 = 0;
const SAAT_LAEUFT: u8 = 1;
const SAAT_FERTIG: u8 = 2;

/// Frage und Antwort darauf beim Öffnen.
pub(crate) type ErsteAntwort = (
    protokoll::Frage,
    Result<Result<Antwort, FrageFehler>, ServerFnError>,
);

impl Antwortstand {
    /// `false`, wenn der Stand schon verworfen ist (auf dem Server nach einem Neuzeichnen):
    /// Dann darf er nicht mehr gelesen werden.
    pub(crate) fn lebt(self) -> bool {
        !(self.saat.is_disposed()
            || self.erkunden.letzte_antwort.is_disposed()
            || self.erkunden.eingetroffen.is_disposed())
    }

    /// Übernimmt die erste Antwort, genau einmal. Wer später kommt, wartet, bis die Saat
    /// geschrieben ist.
    pub(crate) fn saeen(self, erste: Option<ErsteAntwort>) {
        use std::sync::atomic::Ordering;
        let Some(saat) = self.saat.try_get_value() else {
            return;
        };
        if saat
            .compare_exchange(SAAT_OFFEN, SAAT_LAEUFT, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            // Ein anderer sät gerade: kurz warten, bis er fertig ist (nur ein Zuweisen).
            while saat.load(Ordering::Acquire) == SAAT_LAEUFT {
                std::thread::yield_now();
            }
            return;
        }
        self.saeen_einmal(erste);
        saat.store(SAAT_FERTIG, Ordering::Release);
    }

    fn saeen_einmal(self, erste: Option<ErsteAntwort>) {
        let Some((f, a)) = erste else {
            return;
        };
        let (frage, antwort, fehler) = match a {
            Ok(Ok(a)) => (Some(f.clone()), Some(a), None),
            Ok(Err(fehler)) => (None, None, Some(fehler)),
            Err(_) => return,
        };
        if let Some(frage) = frage {
            let _ = self.erkunden.gueltige_frage.try_set_value(Some(frage));
        }
        // Auf dem Server still setzen: Was außerhalb dieses Suspense den Stand liest, ist dort
        // schon gezeichnet, und ein Benachrichtigen ließe verworfene Teile neu laufen.
        if let Some(a) = antwort {
            setze_beim_saeen(self.erkunden.letzte_antwort, Some(a));
        }
        setze_beim_saeen(self.erkunden.eingetroffen, Some((f, fehler)));
    }
}

/// Setzt ein Signal beim Säen. Auf dem Server still: Was außerhalb des Suspense den Stand
/// liest, ist dort schon gezeichnet, und ein Benachrichtigen ließe schon verworfene Teile neu
/// laufen. Im Browser mit Benachrichtigung.
fn setze_beim_saeen<T: Send + Sync + 'static>(signal: RwSignal<T>, wert: T) {
    if cfg!(feature = "hydrate") {
        let _ = signal.try_set(wert);
    } else {
        // Wartet auf gerade lesende Fäden (statt bei Andrang leer auszugehen) und
        // benachrichtigt niemanden.
        if let Some(mut schreiben) = signal.try_write() {
            schreiben.untrack();
            *schreiben = wert;
        }
    }
}

/// Zeigt den Inhalt, sobald die erste Antwort da ist (auf dem Server mit ihr gezeichnet).
#[component]
pub(crate) fn MitErsterAntwort(children: ChildrenFn) -> impl IntoView {
    let Some(st) = use_context::<Antwortstand>() else {
        return children().into_any();
    };
    view! {
        <Suspense fallback=|| view! { <p class="rest">{t!("Rechne …", "Computing …")}</p> }>
            {move || {
                let children = children.clone();
                Suspend::new(async move {
                    if !st.lebt() {
                        return ().into_any();
                    }
                    st.saeen(st.erste.await);
                    children()
                })
            }}
        </Suspense>
    }
    .into_any()
}

/// Reiter des rechten Felds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Werkzeug {
    Einfluss,
    Nachweise,
    Rechengang,
    Bestes,
    Rechnung,
}

impl Werkzeug {
    const ALLE: [Self; 5] = [
        Self::Einfluss,
        Self::Nachweise,
        Self::Rechengang,
        Self::Bestes,
        Self::Rechnung,
    ];

    fn titel(self) -> &'static str {
        match self {
            Self::Einfluss => t!("Einfluss", "Influence"),
            Self::Nachweise => t!("Nachweise", "Checks"),
            Self::Rechengang => t!("Rechengang", "Calculation"),
            Self::Bestes => t!("Bestes", "Best"),
            Self::Rechnung => t!("Rechnung", "Computation"),
        }
    }

    const fn wert(self) -> &'static str {
        match self {
            Self::Einfluss => "einfluss",
            Self::Nachweise => "nachweise",
            Self::Rechengang => "rechengang",
            Self::Bestes => "bestes",
            Self::Rechnung => "rechnung",
        }
    }

    fn hilfe(self) -> &'static str {
        match self {
            Self::Einfluss => {
                t!(
                    "Wie stark jede gesuchte Größe auf jeden Eingang reagiert: 1 % mehr Eingang gibt so viel % mehr oder weniger Ergebnis.",
                    "How strongly every sought quantity responds to every input: 1 % more input gives this many % more or less result."
                )
            }
            Self::Nachweise => t!(
                "Auslastung jedes Nachweises der Frage; 100 % ist die Grenze.",
                "Utilisation of every check of the question; 100 % is the limit."
            ),
            Self::Rechengang => t!(
                "Wie die Zahl entsteht: Block für Block, mit eingesetzten Werten.",
                "How the number comes about: block by block, with values substituted."
            ),
            Self::Bestes => {
                t!(
                    "Vorschlag der Optimierung; Ziel und Suchbereiche stehen in der Frage unter „Optimierung“.",
                    "Proposal of the optimisation; goal and search ranges are in the question under “Optimisation”."
                )
            }
            Self::Rechnung => t!(
                "Was gerechnet wurde: Ausschnitt, Startwerte, Fälle, Hinweise.",
                "What was computed: excerpt, start values, cases, hints."
            ),
        }
    }
}

/// Schlüssel des gewählten Reiters im Abfrageteil (fehlt: Einfluss).
pub(crate) const WERKZEUG_SCHLUESSEL: &str = "werkzeug";

/// Gewählter Reiter des rechten Felds; die Werkbank stellt ihn bereit.
#[derive(Clone, Copy)]
pub(crate) struct Werkzeugwahl(pub(crate) RwSignal<Werkzeug>);

impl Werkzeugwahl {
    /// Reiter aus der Adresse; ein Wechsel ersetzt die Adresse (ohne Eintrag im Verlauf
    /// des Browsers), damit Neuladen denselben Reiter zeigt.
    pub(crate) fn bereitstellen(abfrage: Memo<ParamsMap>) {
        let anfang = abfrage.with_untracked(|q| {
            q.get_str(WERKZEUG_SCHLUESSEL)
                .and_then(|w| Werkzeug::ALLE.into_iter().find(|x| x.wert() == w))
                .unwrap_or(Werkzeug::Einfluss)
        });
        let wahl = RwSignal::new(anfang);
        provide_context(Self(wahl));
        let navigate = leptos_router::hooks::use_navigate();
        Effect::new(move |vorher: Option<Werkzeug>| {
            let w = wahl.get();
            if vorher.is_some_and(|v| v != w) {
                // Die Adresse des Fensters, nicht die des Routers: ein Klick, der zugleich
                // die Frage ändert (Bestes suchen), hat sie eben erst ersetzt.
                let ort = window().location();
                let (Ok(pfad), Ok(suche)) = (ort.pathname(), ort.search()) else {
                    return w;
                };
                let mut teile: Vec<String> = suche
                    .trim_start_matches('?')
                    .split('&')
                    .filter(|t| !t.is_empty() && !t.starts_with("werkzeug="))
                    .map(str::to_owned)
                    .collect();
                if w != Werkzeug::Einfluss {
                    teile.push(format!("{WERKZEUG_SCHLUESSEL}={}", w.wert()));
                }
                let abfrage = if teile.is_empty() {
                    String::new()
                } else {
                    format!("?{}", teile.join("&"))
                };
                navigate(
                    &format!("{pfad}{abfrage}"),
                    leptos_router::NavigateOptions {
                        replace: true,
                        scroll: false,
                        ..leptos_router::NavigateOptions::default()
                    },
                );
            }
            w
        });
    }
}

/// Wert mit Einheit für Kopf und Werkzeuge: vier geltende Stellen mit Dezimalkomma.
pub(crate) fn wert_text(x: f64, info: Option<&GroesseInfo>) -> String {
    crate::format::mit_einheit(gezeigt(x, info), info.map_or("", |g| g.einheit.as_str()), 4)
}

/// Beschreibung und Zeichen einer Größe: die Beschreibung vorn, das Zeichen klein dahinter.
pub(crate) fn benannt(name: &GroesseName, v: &Verzeichnis) -> AnyView {
    let info = v.groesse(name);
    let zeichen = crate::teile::mit_pfad(name.als_str(), info.map(|g| &g.herkunft));
    match info
        .map(|g| g.beschreibung.clone())
        .filter(|b| !b.is_empty())
    {
        Some(b) => view! {
            <span class="beschr" title=b.clone()>{b.clone()}</span>
            " "
            <span class="zeichen">{zeichen}</span>
        }
        .into_any(),
        None => view! { <span class="zeichen allein">{zeichen}</span> }.into_any(),
    }
}

/// Der bindende Nachweis: der am stärksten verletzte, sonst der am höchsten ausgelastete.
fn bindend(a: &Antwort) -> Option<(BlockName, String, bool)> {
    a.nachweise
        .iter()
        .filter_map(|n| match &n.stand {
            NachweisStand::Bewertet(Bewertung::Auslastung(r)) => Some((
                n.block.name().clone(),
                r.auslastung,
                format!("{} %", kurz(r.auslastung * 100.0)),
                r.zustand == Zustand::Verletzt,
            )),
            NachweisStand::Bewertet(Bewertung::Abstand(s)) => Some((
                n.block.name().clone(),
                // Abstand: kleiner ist knapper; als Rang 1 − Abstand.
                1.0 - s.abstand,
                t!(
                    format!("Abstand {}", kurz(s.abstand)),
                    format!("margin {}", kurz(s.abstand))
                ),
                s.zustand == Zustand::Verletzt,
            )),
            NachweisStand::NichtBewertbar { .. } => None,
        })
        .max_by(|x, y| {
            (x.3, x.1)
                .partial_cmp(&(y.3, y.1))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(n, _, t, v)| (n, t, v))
}

/// Überzähliges an der Frage als Sätze: Bekannte ohne Wirkung und überbestimmte Stellen
/// mit ihrem Widerspruch.
/// Eine Abweichung unter 0,01 % kommt vom Runden der eingegebenen Zahl, nicht von
/// einem echten Widerspruch.
fn nur_rundung(relativ: f64) -> bool {
    relativ.abs() < 1e-4
}

fn ueberzaehlig_abschnitt(a: &Antwort) -> Option<AnyView> {
    let u = &a.ueberzaehlig;
    if u.is_empty() {
        return None;
    }
    let v = &a.verzeichnis;
    let nenne = |g: &GroesseName| satzgroesse(v, g).benannt();
    let ohne = (!u.nicht_gebraucht.is_empty()).then(|| {
        let namen: Vec<String> = u.nicht_gebraucht.iter().map(nenne).collect();
        let weg = u.nicht_gebraucht.clone();
        let knopf = use_context::<crate::teile::EntfernAnfrage>().map(|anfrage| {
            let titel = if weg.len() == 1 { t!("aus der Frage nehmen", "remove from the question") } else { t!("alle aus der Frage nehmen", "remove all from the question") };
            view! {
                " "
                <button type="button" class="entfernen" on:click=move |_| anfrage.0.set(Some(weg.clone()))>{titel}</button>
            }
        });
        view! {
            <li>{t!(format!(
                "Ohne Wirkung auf die gesuchten Größen und gewählten Nachweise: {}.",
                namen.join(", ")
            ), format!(
                "Without effect on the sought quantities and chosen checks: {}.",
                namen.join(", ")
            ))}{knopf}</li>
        }
    });
    let stellen = u
        .stellen
        .iter()
        .map(|x| {
            let bekannte: Vec<String> = x.bekannte.iter().map(nenne).collect();
            let block = x.block.name().to_string();
            let (klasse, satz) = match x.stand {
                protokoll::Widerspruchsstand::Stimmt => (
                    "",
                    t!(format!("{block} legt eine Größe ein zweites Mal fest ({}); die Werte passen zusammen.", bekannte.join(", ")), format!("{block} fixes a quantity a second time ({}); the values agree.", bekannte.join(", "))),
                ),
                protokoll::Widerspruchsstand::Widerspricht { relativ, .. } if nur_rundung(relativ) => (
                    "",
                    t!(format!(
                        "{block} legt eine Größe ein zweites Mal fest ({}); die Werte passen bis auf Rundung ({} %).",
                        bekannte.join(", "),
                        crate::format::kurz(relativ * 100.0)
                    ), format!(
                        "{block} fixes a quantity a second time ({}); the values agree up to rounding ({} %).",
                        bekannte.join(", "),
                        crate::format::kurz(relativ * 100.0)
                    )),
                ),
                protokoll::Widerspruchsstand::Widerspricht { links, rechts, relativ } => (
                    "fehler",
                    t!(format!(
                        "Widerspruch in {block}: links {}, rechts {} (Abweichung {} %). Beteiligt: {}. Eine davon sollte gesucht oder frei sein.",
                        crate::format::kurz(links),
                        crate::format::kurz(rechts),
                        crate::format::kurz(relativ * 100.0),
                        bekannte.join(", ")
                    ), format!(
                        "Contradiction in {block}: left {}, right {} (deviation {} %). Involved: {}. One of them should be sought or free.",
                        crate::format::kurz(links),
                        crate::format::kurz(rechts),
                        crate::format::kurz(relativ * 100.0),
                        bekannte.join(", ")
                    )),
                ),
                protokoll::Widerspruchsstand::OhneZahl => (
                    "",
                    t!(format!("{block} legt eine Größe ein zweites Mal fest ({}); ob die Werte passen, lässt sich nicht beziffern.", bekannte.join(", ")), format!("{block} fixes a quantity a second time ({}); whether the values agree cannot be quantified.", bekannte.join(", "))),
                ),
            };
            view! { <li class=klasse>{satz}</li> }
        })
        .collect_view();
    Some(
        view! {
            <h4>{t!("Überzählig", "Surplus")}</h4>
            <ul class="ueberzaehlig">{ohne}{stellen}</ul>
        }
        .into_any(),
    )
}

/// Zeile im Kopf zu einem Fehler. Was einer unbestimmten Frage fehlt, steht mit Knöpfen
/// in der Frage; der Kopf nennt nur die unbestimmten Größen.
fn kopf_fehlertext(f: &FrageFehler) -> String {
    match f {
        FrageFehler::Struktur { fehlt, .. } if !fehlt.is_empty() => {
            let namen: Vec<String> = fehlt
                .iter()
                .map(|x| {
                    if x.beschreibung.is_empty() {
                        x.gesucht.to_string()
                    } else {
                        format!("{} ({})", x.beschreibung, x.gesucht)
                    }
                })
                .collect();
            let verb = if namen.len() == 1 {
                t!("ist", "is")
            } else {
                t!("sind", "are")
            };
            t!(
                format!("{} {verb} noch unbestimmt, siehe Frage", namen.join(", ")),
                format!(
                    "{} {verb} still undetermined, see question",
                    namen.join(", ")
                )
            )
        }
        _ => f.to_string(),
    }
}

/// Fester Kopf über den Feldern: jede gesuchte Größe mit ihrem Wert, der bindende
/// Nachweis, Zustand der Rechnung und die Auswahl.
#[expect(
    clippy::too_many_lines,
    reason = "ein Kopf aus vier kleinen Teilen, die dieselben Zusammenhänge teilen"
)]
#[component]
pub(crate) fn Ergebniskopf() -> impl IntoView {
    let (Some(st), Some(auswahl), Some(werkzeug)) = (
        use_context::<Antwortstand>(),
        use_context::<Auswahl>(),
        use_context::<Werkzeugwahl>(),
    ) else {
        return ().into_any();
    };
    let werte = move || {
        let Some(a) = st.antwort.get() else {
            let text = if st.fehler.with(Option::is_some) {
                ""
            } else if st.gefragt.get() {
                t!("Rechne …", "Computing …")
            } else {
                t!(
                    "Noch keine Frage: eine Größe im Bild anklicken oder links suchen und als gesucht aufnehmen.",
                    "No question yet: click a quantity in the picture or search on the left and add it as sought."
                )
            };
            let vorschlaege = (text.starts_with(t!("Noch keine Frage", "No question yet")))
                .then(use_context::<crate::finder::FinderOffen>)
                .flatten()
                .map(|f| view! {
                    " "
                    <button type="button" class="vorschlaege-knopf" data-vorschlaege="" on:click=move |_| f.0.set(true)>{t!("Vorschläge (Strg+K)", "Suggestions (Ctrl+K)")}</button>
                });
            return view! { <span class="rest">{text}</span> {vorschlaege} }.into_any();
        };
        let v = a.verzeichnis.clone();
        // Unbestimmte gesuchte Größen stehen mit im Kopf; was fehlt, steht links.
        let unbestimmt = a
            .unbestimmt
            .iter()
            .map(|f| {
                let name = if f.beschreibung.is_empty() {
                    f.gesucht.to_string()
                } else {
                    format!("{} {}", f.beschreibung, f.gesucht)
                };
                view! {
                    <span class="kopf-wert unbestimmt" data-unbestimmt=f.gesucht.to_string() title=t!("noch unbestimmt; links steht, was bekannt sein müsste", "still undetermined; the left side says what would need to be known")>
                        <span class="kopf-name">{name}</span>
                        <span class="kopf-zahl">{t!("unbestimmt", "undetermined")}</span>
                    </span>
                }
            })
            .collect_view();
        let ergebnisse = a.ergebnisse
            .iter()
            .map(|f| {
                let name = f.gesucht().clone();
                let wert = match f {
                    Fruehergebnis::MitZahl(e) => wert_text(e.wert, v.groesse(&e.gesucht)),
                    Fruehergebnis::OhneZahl(_) => t!("ohne Zahl", "no number").to_owned(),
                };
                let naeherung = match f {
                    Fruehergebnis::MitZahl(e) if e.kennzeichnung.ist_naeherung() => "≈ ",
                    Fruehergebnis::MitZahl(_) | Fruehergebnis::OhneZahl(_) => "",
                };
                // Wie genau der Wert ist und welche Nachbarwerte eine Wahl hätte.
                let titel = match f {
                    Fruehergebnis::MitZahl(e) => crate::frueh::naeherung_text(e, a.bezug.as_ref()),
                    Fruehergebnis::OhneZahl(_) => None,
                }
                .unwrap_or_else(|| t!("wählen (Strg: dazu)", "select (Ctrl: add)").to_owned());
                let nachbarn = match f {
                    Fruehergebnis::MitZahl(e) => {
                        e.nachbarn.as_ref().and_then(crate::diskret::nachbarn_text)
                    }
                    Fruehergebnis::OhneZahl(_) => None,
                }
                .map(|t| view! { <span class="kopf-nachbarn">{t}</span> });
                let g = Gewaehlt::Groesse(name.clone());
                let n2 = name.clone();
                let n3 = name.clone();
                // Beim Ziehen: Änderung gegen den Beginn der Geste, schwebend (verschiebt nichts).
                let aenderung = match f {
                    Fruehergebnis::MitZahl(e) => st.erkunden.aenderung(&e.gesucht, e.wert),
                    Fruehergebnis::OhneZahl(_) => None,
                }
                .map(|t| view! { <span class="kopf-aenderung" title=t!("Änderung seit Beginn des Ziehens", "Change since the start of dragging")>{t}</span> });
                // Volle Zahl und Einheit für Kopieren und Klickskripte.
                let (roh, einheit) = match f {
                    Fruehergebnis::MitZahl(e) => {
                        let info = v.groesse(&e.gesucht);
                        (
                            crate::teile::gezeigt(e.wert, info).to_string(),
                            info.map(|g| g.einheit.clone()).unwrap_or_default(),
                        )
                    }
                    Fruehergebnis::OhneZahl(_) => (String::new(), String::new()),
                };
                view! {
                    <button
                        type="button"
                        class="kopf-wert"
                        class:gewaehlt=move || auswahl.hat_groesse(&n2)
                        title=titel
                        on:click=move |ev| auswahl.klick_maus(g.clone(), &ev)
                    >
                        <span class="kopf-name">{benannt(&name, &v)}</span>
                        <span class="kopf-zahl" data-wert=roh data-einheit=einheit>{naeherung}{wert}</span>
                        {nachbarn}
                        {aenderung}
                        <crate::unschaerfe::KopfBand name=n3.clone()/>
                        <crate::bereich::KopfVonBis name=n3/>
                    </button>
                }
            })
            .collect_view();
        view! { {ergebnisse} <crate::lauf::LaufKarten/> {unbestimmt} }.into_any()
    };
    let bereich = use_context::<crate::bereich::Bereichsstand>();
    let bindet = move || {
        let (name, text, verletzt) = st.antwort.with(|a| a.as_ref().and_then(bindend))?;
        let titel = if verletzt {
            t!(
                "verletzt; Klick zeigt den Nachweis",
                "fails; click shows the check"
            )
        } else {
            t!(
                "maßgebend: der Nachweis mit der höchsten Auslastung, er bindet als Erster; Klick zeigt ihn",
                "governing: the check with the highest utilisation, it binds first; click shows it"
            )
        };
        let n2 = name.clone();
        Some(view! {
            <button
                type="button"
                class="kopf-bindet"
                class:verletzt=verletzt
                class:gewaehlt=move || auswahl.hat_nachweis(&n2)
                title=titel
                on:click=move |_| {
                    auswahl.setze(vec![Gewaehlt::Nachweis(name.clone())]);
                    werkzeug.0.set(Werkzeug::Nachweise);
                }
            >
                {move || bereich.is_some_and(|b| b.aktiv.get()).then_some(t!("am Arbeitswert ", "at the working value "))}
                {if verletzt { t!("verletzt: ", "fails: ") } else { t!("maßgebend: ", "governing: ") }}
                {format!("{} {text}", name_von(&n2))}
            </button>
        })
    };
    let zustand = move || {
        if st.rechnet.get() {
            Some(view! { <span class="kopf-zustand rechnet">{t!("rechnet …", "computing …")}</span> }.into_any())
        } else if st.fehler.with(Option::is_some) {
            let text = if st.antwort.with(Option::is_some) {
                t!(
                    "keine Lösung für die Eingabe; gezeigt ist der letzte gültige Stand",
                    "no solution for the input; the last valid state is shown"
                )
            } else {
                t!("keine Lösung für die Eingabe", "no solution for the input")
            };
            Some(view! { <span class="kopf-zustand fehler">{text}</span> }.into_any())
        } else {
            None
        }
    };
    // Überzähliges an der Frage: ein Widerspruch fällt auf, Bekannte ohne Wirkung leise.
    let ueberzaehlig = move || {
        st.antwort.with(|a| {
            let u = &a.as_ref()?.ueberzaehlig;
            let widersprueche = u
                .stellen
                .iter()
                .filter(|x| matches!(x.stand, protokoll::Widerspruchsstand::Widerspricht { relativ, .. } if !nur_rundung(relativ)))
                .count();
            let (klasse, text) = if widersprueche > 0 {
                ("kopf-hinweis widerspruch", t!(format!("Widerspruch an {widersprueche} Stelle{}", if widersprueche == 1 { "" } else { "n" }), format!("Contradiction at {widersprueche} place{}", if widersprueche == 1 { "" } else { "s" })))
            } else if !u.nicht_gebraucht.is_empty() {
                let n = u.nicht_gebraucht.len();
                ("kopf-hinweis leise", t!(format!("{n} Bekannte ohne Wirkung"), format!("{n} known without effect")))
            } else if !u.stellen.is_empty() {
                ("kopf-hinweis leise", t!("überbestimmt, Werte passen", "overdetermined, values agree").to_owned())
            } else {
                return None;
            };
            Some(view! {
                <button
                    type="button"
                    class=klasse
                    title=t!("Überzähliges an der Frage; Einzelheiten im Reiter Rechnung", "Surplus in the question; details in the Computation tab")
                    on:click=move |_| werkzeug.0.set(Werkzeug::Rechnung)
                >{text}</button>
            })
        })
    };
    let chips = move || {
        auswahl
            .liste
            .get()
            .into_iter()
            .map(|g| {
                let text = match &g {
                    Gewaehlt::Groesse(n) => {
                        let b = st.antwort.with(|a| {
                            a.as_ref()
                                .and_then(|a| a.verzeichnis.groesse(n))
                                .map(|i| i.beschreibung.clone())
                                .filter(|b| !b.is_empty())
                        });
                        b.map_or_else(|| n.to_string(), |b| format!("{b} ({n})"))
                    }
                    Gewaehlt::Nachweis(n) if n.als_str().starts_with("Nachweis") || n.als_str().starts_with("Check") => n.to_string(),
                    Gewaehlt::Nachweis(n) => t!(format!("Nachweis {n}"), format!("Check {n}")),
                    Gewaehlt::Block(n) => format!("Block {n}"),
                };
                let weg = g.clone();
                view! {
                    <span class="chip">
                        {text}
                        <button type="button" class="chip-weg" title=t!("aus der Auswahl nehmen", "remove from the selection") on:click=move |_| {
                            let neu: Vec<Gewaehlt> = auswahl.liste.get_untracked().into_iter().filter(|x| *x != weg).collect();
                            auswahl.setze(neu);
                        }>"×"</button>
                    </span>
                }
            })
            .collect_view()
    };
    // Die Datei hat Fehler: gerechnet ist der letzte gute Stand. Gehört sichtbar nach oben.
    let alter_stand = move || {
        st.antwort
            .with(|a| a.as_ref().and_then(|a| letzter_guter_stand(&a.rechenstand)))
            .map(|text| view! { <span class="kopf-zustand fehler kopf-stand">{text}</span> })
    };
    // Steht ein Vorschlag der Optimierung, führt ein Knopf zu ihm. Immer gebaut und nur
    // verborgen: so gleichen sich Server und Hydrieren, wann immer die Suche fertig wird.
    let bestes = use_context::<crate::bestes::BestesStand>();
    let ohne_vorschlag = move || bestes.is_none_or(|b| b.variiert.with(Vec::is_empty));
    view! {
        <div class="kopf-rahmen">
        <div class="ergebniskopf" class:veraltet=move || st.veraltet.get()>
            <div class="kopf-werte">{werte}</div>
            <crate::unschaerfe::AnStelle/>
            <crate::bereich::Dort/>
            <crate::bereich::BereichKopf/>
            <crate::unschaerfe::OhneBereich/>
            <button
                type="button"
                class="kopf-vorschlag"
                class:verborgen=ohne_vorschlag
                title=t!("Vorschlag der Optimierung im Reiter „Bestes“", "Proposal of the optimisation in the “Best” tab")
                on:click=move |_| werkzeug.0.set(Werkzeug::Bestes)
            >{t!("Vorschlag der Optimierung ansehen", "View the optimisation proposal")}</button>
            {alter_stand}
            // Fehler der Eingabe: eine Zeile im Kopf, ganz beim Überfahren. Verschiebt nichts
            // und verdeckt keine Reiter.
            {move || st.fehler.get().map(|f| {
                let kurz = kopf_fehlertext(&f);
                view! {
                    <div class="kopf-fehler" tabindex="0">
                        <span class="kopf-fehler-zeile">{kurz}</span>
                        <div class="kopf-fehler-voll"><FehlerMeldung fehler=f/></div>
                    </div>
                }
            })}
            {bindet}
            {ueberzaehlig}
            {zustand}
            <crate::gitter::AlsPunktSpeichern/>
            <div class="kopf-auswahl">{chips}</div>
        </div>
        </div>
    }
    .into_any()
}

fn name_von(n: &BlockName) -> String {
    n.to_string()
}

/// Rechtes Feld der Vorwahl Fragen: die Werkzeuge als Reiter.
#[component]
pub(crate) fn Werkzeugfeld() -> impl IntoView {
    let Some(wahl) = use_context::<Werkzeugwahl>() else {
        return ().into_any();
    };
    let reiter = Werkzeug::ALLE
        .iter()
        .map(|&w| {
            view! {
                <button
                    type="button"
                    class="reiter-knopf"
                    class:aktiv=move || wahl.0.get() == w
                    data-werkzeug=w.wert()
                    title=w.hilfe()
                    on:click=move |_| wahl.0.set(w)
                >{w.titel()}</button>
            }
        })
        .collect_view();
    let teil = move |w: Werkzeug, inhalt: AnyView| {
        view! {
            <div class="werkzeug" data-werkzeug-inhalt=w.wert() class:verborgen=move || wahl.0.get() != w>
                <p class="werkzeug-hilfe">{w.hilfe()}</p>
                {inhalt}
            </div>
        }
    };
    view! {
        <nav class="reiter werkzeug-reiter" aria-label=t!("Werkzeuge", "Tools")>{reiter}</nav>
        {teil(Werkzeug::Einfluss, view! { <crate::lauf::EinflussOffen/> <Einflussmatrix/> }.into_any())}
        {teil(Werkzeug::Nachweise, view! { <Nachweisliste/> }.into_any())}
        {teil(Werkzeug::Rechengang, view! { <Rechengaenge/> }.into_any())}
        {teil(Werkzeug::Bestes, view! { <crate::bestes::VorschlagBereich/> }.into_any())}
        {teil(Werkzeug::Rechnung, view! { <Rechnung/> }.into_any())}
    }
    .into_any()
}

/// Spalten der Matrix: die gesuchten Größen mit Zahl, bei gewählten gesuchten nur diese.
fn spalten<'a>(a: &'a Antwort, gewaehlt: &[GroesseName]) -> Vec<&'a Ergebnis> {
    let alle: Vec<&Ergebnis> = a.mit_zahl().collect();
    let auch: Vec<&Ergebnis> = alle
        .iter()
        .copied()
        .filter(|e| gewaehlt.contains(&e.gesucht))
        .collect();
    if auch.is_empty() { alle } else { auch }
}

/// Zeilen der Matrix: die Eingänge, nach ihrem größten Einfluss geordnet.
fn zeilen(spalten: &[&Ergebnis], v: &Verzeichnis) -> Vec<(GroesseName, f64)> {
    let mut z: Vec<(GroesseName, f64)> = Vec::new();
    for e in spalten {
        for w in e.wirkungen.eintraege() {
            let info = v.groesse(&w.bekannt);
            let mass = mass_faktor(w.einfluss.form, info.and_then(|g| g.bereich));
            let x = (w.einfluss.wert * mass).abs();
            let x = if x.is_finite() { x } else { 0.0 };
            match z.iter_mut().find(|(n, _)| *n == w.bekannt) {
                Some((_, m)) => *m = m.max(x),
                None => z.push((w.bekannt.clone(), x)),
            }
        }
    }
    // Gerundet verglichen und bei Gleichstand nach Namen: Server und Browser müssen
    // dieselbe Reihenfolge bauen, auch wenn eine Zahl um ein ulp abweicht.
    z.sort_by(|a, b| {
        gerundet(b.1)
            .total_cmp(&gerundet(a.1))
            .then_with(|| a.0.cmp(&b.0))
    });
    z
}

/// Zahl einer Matrixzelle knapp mit Dezimalkomma: `-0.4511 je 1 %` wird `−0,451 je 1 %`.
/// Der volle Satz steht im Titel der Zelle.
fn knapp_zelle(text: &str) -> String {
    let (zahl, rest) = text.split_once(' ').unwrap_or((text, ""));
    match zahl.parse::<f64>() {
        Ok(x) => {
            let vorzeichen = if x < 0.0 { "−" } else { "+" };
            let z = format!("{vorzeichen}{}", zelle_zahl(x.abs()));
            if rest.is_empty() {
                z
            } else {
                format!("{z} {rest}")
            }
        }
        Err(_) => text.to_owned(),
    }
}

/// Betrag knapp für eine Matrixzelle: ab 1 zwei Nachkommastellen, darunter zwei gültige
/// Stellen (0,29; 0,089). Das genaue Maß steht im Satz beim Überfahren.
fn zelle_zahl(x: f64) -> String {
    if !(1e-3..1000.0).contains(&x) {
        return kurz(x);
    }
    let text = if x >= 1.0 {
        format!("{x:.2}")
    } else {
        // Zwei gültige Stellen: Nachkommastellen nach der Größenordnung.
        let mut stellen = 2;
        let mut grenze = 0.1;
        while x < grenze && stellen < 4 {
            stellen += 1;
            grenze /= 10.0;
        }
        format!("{x:.stellen$}")
    };
    crate::sprache::dezimal(&text)
}

/// Auf sechs gültige Stellen gerundet, für Vergleiche, die die Gestalt bestimmen.
fn gerundet(x: f64) -> f64 {
    format!("{x:.5e}").parse().unwrap_or(x)
}

/// Einfluss als Matrix: Zeilen Eingänge, Spalten gewählte Ausgaben; ein gewählter Nachweis
/// fügt die Spalte „bis zur Grenze“ an. Klick auf eine Zelle zeigt, über welche Blöcke der
/// Einfluss läuft.
#[component]
fn Einflussmatrix() -> impl IntoView {
    let (Some(st), Some(auswahl)) = (use_context::<Antwortstand>(), use_context::<Auswahl>())
    else {
        return ().into_any();
    };
    let offen = RwSignal::new(None::<(GroesseName, GroesseName)>);
    let gewaehlt = Memo::new(move |_| auswahl.groessen());
    let nachweis = Memo::new(move |_| auswahl.nachweis());
    let abfrage = use_query_map();
    let unschaerfe = use_context::<crate::unschaerfe::Unschaerfestand>();
    view! {
        <div class="einfluss" class:veraltet=move || st.veraltet.get()>
            {move || {
                let Some(a) = st.antwort.get() else {
                    return view! { <p class="rest">{t!("Die Matrix erscheint mit der ersten Antwort.", "The matrix appears with the first answer.")}</p> }.into_any();
                };
                // Ohne Einfluss (Verläufe, singulär): Der Satz darüber sagt warum.
                if a.einfluss_offen.is_some() {
                    return ().into_any();
                }
                let g = gewaehlt.get();
                let n = nachweis.get();
                let u = unschaerfe.and_then(|u| u.antwort.get());
                matrix(&a, &g, n.as_ref(), auswahl, offen, abfrage, u.as_ref())
            }}
        </div>
    }
    .into_any()
}

#[expect(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    reason = "eine Tabelle mit Kopf, Zeilen und Aufklapper; kurze Namen wie in den Nachbarn"
)]
fn matrix(
    a: &Antwort,
    gewaehlt: &[GroesseName],
    nachweis: Option<&BlockName>,
    auswahl: Auswahl,
    offen: RwSignal<Option<(GroesseName, GroesseName)>>,
    abfrage: Memo<ParamsMap>,
    unschaerfe: Option<&protokoll::Unschaerfeantwort>,
) -> AnyView {
    let v = &a.verzeichnis;
    let sp = spalten(a, gewaehlt);
    // Anteil an der Unschärfe (Teil B): je unsicherer Größe, für den gewählten Nachweis,
    // sonst die erste gezeigte Ausgabe.
    let anteil = unschaerfe.and_then(|u| {
        let ziel = match nachweis {
            Some(n) => crate::unschaerfe::Anteilsziel::Nachweis(n.clone()),
            None => crate::unschaerfe::Anteilsziel::Gesucht(sp.first()?.gesucht.clone()),
        };
        let liste = crate::unschaerfe::anteile(u, &ziel);
        let name = match &ziel {
            crate::unschaerfe::Anteilsziel::Nachweis(n) => n.to_string(),
            crate::unschaerfe::Anteilsziel::Gesucht(g) => v
                .groesse(g)
                .map(|i| i.beschreibung.clone())
                .filter(|b| !b.is_empty())
                .unwrap_or_else(|| g.to_string()),
        };
        (!liste.is_empty()).then_some((name, liste))
    });
    let z = zeilen(&sp, v);
    let groesster = z.iter().map(|(_, x)| *x).fold(0.0_f64, f64::max);
    // Abstände des gewählten Nachweises je Eingang.
    let grenze = nachweis.and_then(|n| {
        a.nachweise
            .iter()
            .find(|x| x.block.name() == n)
            .and_then(|x| match &x.stand {
                NachweisStand::Bewertet(b) => Some((n.clone(), b.clone())),
                NachweisStand::NichtBewertbar { .. } => None,
            })
    });
    let kopf = sp
        .iter()
        .map(|e| {
            let g = Gewaehlt::Groesse(e.gesucht.clone());
            view! {
                <th class="ausgang" title=t!("nur diese Ausgabe zeigen (Strg: dazu)", "show only this output (Ctrl: add)") on:click=move |ev| auswahl.klick_maus(g.clone(), &ev)>
                    {benannt(&e.gesucht, v)}
                </th>
            }
        })
        .collect_view();
    let grenzkopf = grenze.as_ref().map(|(n, _)| {
        view! { <th class="grenze" title=t!("Wie weit der Eingang gehen darf, bis der Nachweis erreicht ist (erste Näherung)", "How far the input may go before the check is reached (first approximation)")>{t!(format!("bis zur Grenze: {n}"), format!("to the limit: {n}"))}</th> }
    });
    let anteilkopf = anteil.as_ref().map(|(name, _)| {
        view! { <th class="anteil" data-anteil-kopf="" title=t!(format!("Wie breit der Streubereich von {name} wäre, wenn nur diese unsichere Größe ihren Bereich durchläuft, im Verhältnis zum ganzen Streubereich: Hier lohnt es, die Unsicherheit zu verkleinern."), format!("How wide the scatter range of {name} would be if only this uncertain quantity ran through its range, relative to the whole scatter range: here it pays to reduce the uncertainty."))>{t!(format!("Anteil an der Streuung: {name}"), format!("Share of the scatter: {name}"))}</th> }
    });
    let breite = sp.len() + 1 + usize::from(grenze.is_some()) + usize::from(anteil.is_some());
    let reihen = z
        .iter()
        .map(|(b, _)| {
            let b = b.clone();
            let zellen = sp
                .iter()
                .map(|e| {
                    let Some(w) = e.wirkungen.eintraege().iter().find(|w| w.bekannt == b) else {
                        return view! { <td class="einfluss-zelle leer">"–"</td> }.into_any();
                    };
                    let info = v.groesse(&b);
                    let mass = mass_faktor(w.einfluss.form, info.and_then(|g| g.bereich));
                    let x = w.einfluss.wert * mass;
                    let anteil = if groesster > 0.0 { (x.abs() / groesster).clamp(0.0, 1.0) } else { 0.0 };
                    let text = einfluss_text(w.einfluss, satzgroesse(v, &b), v.groesse(&e.gesucht).map_or("", |g| g.einheit.as_str()));
                    let titel = satz(Aussage::Wirkung {
                        bekannt: satzgroesse(v, &b),
                        gesucht: satzgroesse(v, &e.gesucht),
                        einfluss: w.einfluss,
                    });
                    let schluessel = (e.gesucht.clone(), b.clone());
                    let s2 = schluessel.clone();
                    let seite = if x < 0.0 { "senkt" } else { "steigt" };
                    view! {
                        <td
                            class="einfluss-zelle"
                            class:offen=move || offen.with(|o| o.as_ref() == Some(&s2))
                            title=t!(format!("{titel}. Klick: über welche Blöcke"), format!("{titel}. Click: via which blocks"))
                            on:click=move |_| offen.update(|o| {
                                *o = if o.as_ref() == Some(&schluessel) { None } else { Some(schluessel.clone()) };
                            })
                        >
                            <span class="zahl">{knapp_zelle(&text)}</span>
                            // Balken als dünne Linie unter der Zahl: so bleibt die Spalte schmal.
                            <span class="mini">
                                <span class="mini-links">{(x < 0.0).then(|| view! { <i class=seite style=format!("width:{:.0}%", anteil * 100.0)></i> })}</span>
                                <span class="mini-rechts">{(x >= 0.0).then(|| view! { <i class=seite style=format!("width:{:.0}%", anteil * 100.0)></i> })}</span>
                            </span>
                        </td>
                    }
                    .into_any()
                })
                .collect_view();
            let grenzzelle = grenze.as_ref().map(|(_, bw)| {
                let t = bw
                    .abstaende()
                    .eintraege()
                    .iter()
                    .find(|x| x.bekannt == b)
                    .map_or_else(|| "–".to_owned(), |x| abstand_text(x.abstand));
                view! { <td class="grenze zahl">{t}</td> }
            });
            let anteilzelle = anteil.as_ref().map(|(_, liste)| {
                match liste.iter().find(|(g, _)| *g == b) {
                    Some((_, x)) => view! {
                        <td class="anteil" data-anteil=format!("{x:.4}")>
                            <span class="zahl">{format!("{} %", kurz(x * 100.0))}</span>
                            <span class="mini"><span class="mini-rechts"><i class="anteil" style=format!("width:{:.0}%", x * 100.0)></i></span></span>
                        </td>
                    }
                    .into_any(),
                    None => view! { <td class="anteil leer" title=t!("sicher bekannt: trägt nichts zur Streuung bei", "known for sure: adds nothing to the scatter")>"–"</td> }.into_any(),
                }
            });
            let g = Gewaehlt::Groesse(b.clone());
            let (b2, b3) = (b.clone(), b.clone());
            // Aufgeklappt: Satz und die Blöcke, über die der Einfluss läuft.
            let detail = {
                let a = a.clone();
                let b = b.clone();
                move || {
                    let (gesucht, bekannt) = offen.get()?;
                    (bekannt == b).then(|| waage_detail(&a, &gesucht, &bekannt, breite))
                }
            };
            view! {
                <tr
                    data-eingang=b.to_string()
                    class:gewaehlt=move || auswahl.hat_groesse(&b2)
                    on:mouseenter=move |_| auswahl.zeiger.set(Some(b3.clone()))
                    on:mouseleave=move |_| auswahl.zeiger.set(None)
                >
                    <td class="eingang" title=t!("wählen: Verlauf über diesen Eingang (Strg: dazu)", "select: plot over this input (Ctrl: add)") on:click=move |ev| auswahl.klick_maus(g.clone(), &ev)>
                        {benannt(&b, v)}
                    </td>
                    {grenzzelle}
                    {anteilzelle}
                    {zellen}
                </tr>
                {detail}
            }
        })
        .collect_view();
    let rest = sp
        .iter()
        .any(|e| e.wirkungen.gesamt() > e.wirkungen.eintraege().len())
        .then(|| view! { <p class="rest">{t!("Gezeigt sind die stärksten Eingänge; weitere wirken schwächer.", "Shown are the strongest inputs; others act more weakly.")}</p> });
    let wahlen = wahlzeilen(a, abfrage);
    let ohne = a
        .ohne_zahl()
        .map(|o| crate::frueh::ohne_zahl(o, v))
        .collect_view();
    // Gleiche Kennzeichnungen mehrerer Gesuchter nur einmal.
    let mut gesehen: Vec<&protokoll::Kennzeichnung> = Vec::new();
    let kennz = a
        .mit_zahl()
        .filter(|e| {
            let neu = !gesehen.contains(&&e.kennzeichnung);
            gesehen.push(&e.kennzeichnung);
            neu
        })
        .filter_map(|e| crate::frueh::kennzeichnung(e, a.bezug.as_ref(), v))
        .collect_view();
    let nur_verlaeufe = !a.laeufe.is_empty();
    let leer = z.is_empty().then(|| {
        if nur_verlaeufe {
            // Gesucht sind Verläufe: Ihr Einfluss steht als Geisterkurven im Verlauf.
            return view! { <p class="rest">{t!("Gesucht sind Verläufe. Wie die Eingänge auf sie wirken, zeigt „Verlauf über …“: Zeiger links auf eine bekannte Größe zeigt die Kurven bei ±10 %.", "Fields are sought. How the inputs act on them is shown in “Plot over …”: pointing at a known quantity on the left shows the curves at ±10 %.")}</p> }.into_any();
        }
        view! { <p class="rest">{t!("Keine Eingänge mit Einfluss: die gesuchten Größen hängen an keiner bekannten.", "No inputs with influence: the sought quantities depend on no known one.")}</p> }.into_any()
    });
    view! {
        {kennz}
        <div class="matrix-rahmen">
        <table class="matrix">
            <thead><tr><th class="eingang-kopf">{t!("Eingang", "Input")}</th>{grenzkopf}{anteilkopf}{kopf}</tr></thead>
            <tbody>{reihen}</tbody>
        </table>
        </div>
        {leer}
        {rest}
        {wahlen}
        {ohne}
        {crate::diskret::nachbar_abschnitt(a)}
    }
    .into_any()
}

fn abstand_text(a: Abstand) -> String {
    match a {
        Abstand::Faktor(f) if f >= 1.0 => format!("+{} %", kurz((f - 1.0) * 100.0)),
        Abstand::Faktor(f) => format!("−{} %", kurz((1.0 - f) * 100.0)),
        Abstand::Wert(x) => t!(format!("bis {}", kurz(x)), format!("up to {}", kurz(x))),
        Abstand::Fern => t!("fern", "far").to_owned(),
        Abstand::KeinEinfluss => t!("kein Einfluss", "no influence").to_owned(),
    }
}

/// Je Wahl einer Auswahl eine Zeile mit dem Weg zum Verlauf über ihre Zeilen.
fn wahlzeilen(a: &Antwort, abfrage: Memo<ParamsMap>) -> Option<AnyView> {
    let erstes = a.mit_zahl().next()?.gesucht.clone();
    if a.wahlen.is_empty() {
        return None;
    }
    let liste = a
        .wahlen
        .iter()
        .map(|w| {
            let modell = a.modell.clone();
            let (g, aw) = (erstes.clone(), w.auswahl.clone());
            let ziel = move || {
                crate::wahlverlauf::adresse_wahlverlauf(&modell, &abfrage.get(), Some((&g, &aw)))
            };
            view! {
                <li>
                    {format!("{}: {} ", w.auswahl, w.zeile)}
                    <a href=ziel>{t!("Verlauf über alle Zeilen", "Plot over all rows")}</a>
                </li>
            }
        })
        .collect_view();
    Some(
        view! { <p class="rest">{t!("Diskrete Wahlen:", "Discrete picks:")}</p><ul class="wahlen-liste">{liste}</ul> }
            .into_any(),
    )
}

/// Satz und Waage eines Einflusses: über welche Blöcke er läuft.
fn waage_detail(
    a: &Antwort,
    gesucht: &GroesseName,
    bekannt: &GroesseName,
    breite: usize,
) -> AnyView {
    let v = &a.verzeichnis;
    let Some(w) = a.mit_zahl().find(|e| e.gesucht == *gesucht).and_then(|e| {
        e.wirkungen
            .eintraege()
            .iter()
            .find(|w| w.bekannt == *bekannt)
    }) else {
        return ().into_any();
    };
    let text = satz(Aussage::Wirkung {
        bekannt: satzgroesse(v, bekannt),
        gesucht: satzgroesse(v, gesucht),
        einfluss: w.einfluss,
    });
    let mass = mass_faktor(w.einfluss.form, v.groesse(bekannt).and_then(|g| g.bereich));
    let groesster = w
        .waage
        .eintraege()
        .iter()
        .map(|b| (b.wert * mass).abs())
        .fold(0.0, f64::max);
    let balken = w
        .waage
        .eintraege()
        .iter()
        .map(|b| {
            let anteil = if groesster > 0.0 { (b.wert * mass).abs() / groesster } else { 0.0 };
            let herkunft = v.block(b.block.name()).map(|i| i.herkunft.clone());
            view! {
                <Balken wert=b.wert * mass anteil beschriftung=b.block.to_string() hervor=Signal::derive(|| false) zusatz=b.block.ist_zusatz() herkunft/>
            }
        })
        .collect_view();
    let spalten = breite.to_string();
    view! {
        <tr class="einfluss-detail">
            <td colspan=spalten>
                <p>{text}</p>
                <p class="rest">{t!("Beitrag der Blöcke auf dem Weg:", "Contribution of the blocks on the way:")}</p>
                <div class="waage">{balken}</div>
            </td>
        </tr>
    }
    .into_any()
}

/// Nachweise der Frage mit Auslastungsbalken; ein Klick wählt einen und zeigt, wie weit
/// jeder Eingang bis zur Grenze gehen darf.
#[component]
fn Nachweisliste() -> impl IntoView {
    let (Some(st), Some(auswahl)) = (use_context::<Antwortstand>(), use_context::<Auswahl>())
    else {
        return ().into_any();
    };
    let gewaehlt = Memo::new(move |_| auswahl.nachweis());
    let unschaerfe = use_context::<crate::unschaerfe::Unschaerfestand>();
    view! {
        <div class="nachweisliste" class:veraltet=move || st.veraltet.get()>
            {move || {
                let Some(a) = st.antwort.get() else {
                    return view! { <p class="rest">{t!("Die Nachweise erscheinen mit der ersten Antwort.", "The checks appear with the first answer.")}</p> }.into_any();
                };
                let v = a.verzeichnis.clone();
                if a.nachweise.is_empty() && a.nicht_bewertet.is_empty() && a.nicht_auswertbar.is_empty() {
                    return view! { <p class="rest">{t!("Keine Nachweise in der Frage. Links unter „Nachweise“ aufnehmen.", "No checks in the question. Add them on the left under “Checks”.")}</p> }.into_any();
                }
                let g = gewaehlt.get();
                let zeilen = a
                    .nachweise
                    .iter()
                    .map(|n| {
                        let name = n.block.name().clone();
                        let kennung = n.block.clone();
                        let ist = g.as_ref() == Some(&name);
                        let formel = v.block(&name).map(|b| b.formel.clone()).unwrap_or_default();
                        let (anteil, text, verletzt, inhalt) = match &n.stand {
                            NachweisStand::Bewertet(b @ Bewertung::Auslastung(r)) => (
                                r.auslastung,
                                format!("{} %", kurz(r.auslastung * 100.0)),
                                r.zustand == Zustand::Verletzt,
                                ist.then(|| bewertung(b, &name, &v)),
                            ),
                            NachweisStand::Bewertet(b @ Bewertung::Abstand(s)) => (
                                1.0 - s.abstand.clamp(-1.0, 1.0),
                                t!(format!("Abstand {}", kurz(s.abstand)), format!("margin {}", kurz(s.abstand))),
                                s.zustand == Zustand::Verletzt,
                                ist.then(|| bewertung(b, &name, &v)),
                            ),
                            NachweisStand::NichtBewertbar { text } => (
                                0.0,
                                t!("nicht bewertbar", "not assessable").to_owned(),
                                false,
                                ist.then(|| view! { <Meldung art=MeldungArt::Fehler text=text.clone()/> }.into_any()),
                            ),
                        };
                        let breite = format!("width:{:.0}%", (anteil / 1.5).clamp(0.0, 1.0) * 100.0);
                        let k = Gewaehlt::Nachweis(name.clone());
                        // Band der Unschärfe als hellere Verlängerung des Balkens (Teil B).
                        let band = unschaerfe.map(|u| {
                            let name = name.clone();
                            move || {
                                crate::unschaerfe::nachweis_streifen(u, &name).map(|(von, bis)| {
                                    let stil = format!("left:{:.1}%;width:{:.1}%", von * 100.0, (bis - von).max(0.005) * 100.0);
                                    view! { <em class="band" class:veraltet=move || u.veraltet.get() style=stil></em> }
                                })
                            }
                        });
                        let n_satz = name.clone();
                        let n_bis = name.clone();
                        let n_zustand = name.clone();
                        let nur_am_wert = move || {
                            unschaerfe.is_some_and(|u| {
                                u.antwort.with(|a| {
                                    matches!(
                                        a.as_ref().and_then(|a| a.zustand(&n_zustand)),
                                        Some(protokoll::Bandzustand::HaeltNurAmWert { .. })
                                    )
                                })
                            })
                        };
                        view! {
                            <div class="nachweis-zeile" class:gewaehlt=ist class:verletzt=verletzt class:nur-am-wert=nur_am_wert>
                                <button type="button" class="nachweis-kopf" title=formel on:click=move |_| auswahl.klick(k.clone(), false)>
                                    <span class="nachweis-name">{crate::teile::blockname(&kennung, v.block(&name).map(|b| &b.herkunft))}</span>
                                    <span class="auslastung">{band}<i style=breite></i><b class="grenzlinie"></b></span>
                                    <span class="zahl">{text}<crate::unschaerfe::NachweisBis name=n_bis/></span>
                                </button>
                                <crate::unschaerfe::NachweisSatz name=n_satz.clone()/>
                                <crate::bereich::NachweisStelle name=n_satz/>
                                {inhalt}
                            </div>
                        }
                    })
                    .collect_view();
                let nicht = a
                    .nicht_bewertet
                    .iter()
                    .map(|n| view! { <p class="rest">{crate::frueh::nicht_bewertet_satz(n, &v)}</p> })
                    .collect_view();
                let nicht_auswertbar = a
                    .nicht_auswertbar
                    .iter()
                    .map(crate::teile::nicht_auswertbar)
                    .collect_view();
                view! {
                    {zeilen}
                    {nicht}
                    {nicht_auswertbar}
                    <p class="rest">{t!("Balken: Auslastung bis 150 %, der Strich ist die Grenze (100 %). Gewählter Nachweis: in „Einfluss“ steht je Eingang, wie weit er bis zur Grenze gehen darf.", "Bars: utilisation up to 150 %, the line is the limit (100 %). Chosen check: “Influence” shows per input how far it may go to the limit.")}</p>
                }
                .into_any()
            }}
        </div>
    }
    .into_any()
}

/// Rechengang je gesuchter Größe (bei gewählten gesuchten nur diese).
#[component]
fn Rechengaenge() -> impl IntoView {
    let (Some(st), Some(auswahl)) = (use_context::<Antwortstand>(), use_context::<Auswahl>())
    else {
        return ().into_any();
    };
    let liste = Memo::new(move |_| {
        let g = auswahl.groessen();
        st.antwort.with(|a| {
            a.as_ref().map_or_else(Vec::new, |a| {
                spalten(a, &g)
                    .into_iter()
                    .map(|e| {
                        let info = a.verzeichnis.groesse(&e.gesucht);
                        let titel = info
                            .map(|i| i.beschreibung.clone())
                            .filter(|b| !b.is_empty())
                            .map_or_else(
                                || e.gesucht.to_string(),
                                |b| format!("{b} ({})", e.gesucht),
                            );
                        (a.modell.clone(), e.gesucht.clone(), titel)
                    })
                    .collect::<Vec<(ModellName, GroesseName, String)>>()
            })
        })
    });
    view! {
        <For each=move || liste.get() key=|(_, g, t)| (g.clone(), t.clone()) let((modell, gesucht, titel))>
            <h4 class="gang-titel">{titel}</h4>
            <crate::rechengang::RechengangBereich modell gesucht/>
        </For>
        {move || liste.with(Vec::is_empty).then(|| view! { <p class="rest">{t!("Der Rechengang erscheint mit der ersten Antwort.", "The calculation appears with the first answer.")}</p> })}
    }
    .into_any()
}

/// Was gerechnet wurde: Ausschnitt, Startwerte, Fälle, ungenutzte Zusatzblöcke, Hinweise.
#[component]
fn Rechnung() -> impl IntoView {
    let Some(st) = use_context::<Antwortstand>() else {
        return ().into_any();
    };
    view! {
        {move || {
            let a = st.antwort.get()?;
            let x = &a.ausschnitt;
            let s = a.start_auskunft;
            let mut start = Vec::new();
            if s.aus_werten > 0 {
                start.push(t!(format!("{} aus Werten der Frage oder des Punkts", s.aus_werten), format!("{} from values of the question or the point", s.aus_werten)));
            }
            if s.bereichsmitte > 0 {
                start.push(t!(format!("{} aus der Mitte ihres Bereichs", s.bereichsmitte), format!("{} from the middle of their range", s.bereichsmitte)));
            }
            if s.bei_eins > 0 {
                start.push(t!(format!("{} bei 1 (ohne Wert und Bereich)", s.bei_eins), format!("{} at 1 (without value and range)", s.bei_eins)));
            }
            if s.nach_anlauf > 0 {
                start.push(t!(format!("{} erst nach weiterem Anlauf", s.nach_anlauf), format!("{} only after a further attempt", s.nach_anlauf)));
            }
            let ungenutzt = (!a.ungenutzte_zusatzbloecke.is_empty()).then(|| {
                let namen: Vec<String> = a.ungenutzte_zusatzbloecke.iter().map(ToString::to_string).collect();
                view! { <Meldung art=MeldungArt::Hinweis text=t!(format!("Zusatzblock {} geht nicht in die Antwort ein: eine Ungleichung, die nicht als Nachweis gewählt ist, oder eine Gleichung außerhalb des Ausschnitts.", namen.join(", ")), format!("Extra block {} does not enter the answer: an inequality not chosen as a check, or an equation outside the excerpt.", namen.join(", ")))/> }
            });
            Some(view! {
                <ul class="rechnung">
                    <li>{t!(format!("Gerechnet wurde nur der Teil des Modells, von dem die Antwort abhängt: {} Größen, {} Blöcke.", x.groessen, x.bloecke), format!("Only the part of the model the answer depends on was computed: {} quantities, {} blocks.", x.groessen, x.bloecke))}</li>
                    <li>{t!(format!("Gelöst in {} Newton-Schritten.", x.schritte), format!("Solved in {} Newton steps.", x.schritte))}</li>
                    {(!start.is_empty()).then(|| view! { <li>{t!(format!("Startwerte der Teilprobleme: {}.", start.join(", ")), format!("Start values of the sub-problems: {}.", start.join(", ")))}</li> })}
                    {a.start.as_ref().map(|p| view! { <li>{t!(format!("Startpunkt: {p}."), format!("Start point: {p}."))}</li> })}
                </ul>
                {ungenutzt}
                {ueberzaehlig_abschnitt(&a)}
                {crate::frueh::heben_abschnitt(&a)}
                {crate::faelle::faelle_abschnitt(&a)}
            })
        }}
    }
    .into_any()
}

/// Was die Auswahl in Fragen sonst noch ändert: Ist eine gewählte Größe in der Frage
/// bekannt, wird sie die x-Achse des Verlaufs (alle gesuchten Größen als Streifen). Eine
/// neue x-Achse beginnt mit der Spanne Faktor 0,5 bis 2 um den Ort (über einer positiven
/// Größe).
pub(crate) fn verlauf_folgt_auswahl(st: &Antwortstand) -> Nachher {
    let st = *st;
    std::sync::Arc::new(move |neu: &[Gewaehlt], q: &mut ParamsMap| {
        let frage = Frage::aus_abfrage(
            ModellName::neu(""),
            (&*q).into_iter().map(|(k, v)| (k.as_ref(), v)),
        );
        let bekannt = |g: &GroesseName| {
            frage
                .groessen
                .iter()
                .any(|e| e.groesse == *g && matches!(e.rolle, Rolle::Bekannt(_)))
        };
        let gesuchte: Vec<&GroesseName> = frage
            .groessen
            .iter()
            .filter(|e| e.rolle == Rolle::Gesucht)
            .map(|e| &e.groesse)
            .collect();
        let Some(x) = neu
            .iter()
            .filter_map(Gewaehlt::groesse)
            .find(|g| bekannt(g))
        else {
            return;
        };
        let y = neu
            .iter()
            .filter_map(Gewaehlt::groesse)
            .find(|g| gesuchte.contains(g))
            .or_else(|| gesuchte.first().copied());
        let Some(y) = y else {
            return;
        };
        let wahl = VerlaufWahl {
            gesucht: y.clone(),
            ueber: x.clone(),
        };
        let alt = q
            .get_str(VERLAUF_SCHLUESSEL)
            .and_then(VerlaufWahl::aus_wert);
        if alt.as_ref().is_some_and(|a| a.ueber == wahl.ueber) {
            return;
        }
        q.remove(VERLAUF_SCHLUESSEL);
        q.remove(protokoll::FAKTOREN_SCHLUESSEL);
        q.remove(protokoll::WERTE_SCHLUESSEL);
        q.insert(VERLAUF_SCHLUESSEL, wahl.als_wert());
        let positiv = st.antwort.with_untracked(|a| {
            a.as_ref()
                .and_then(|a| a.verzeichnis.groesse(x))
                .is_none_or(|g| {
                    g.wertart != Wertart::MitVorzeichen && g.menge == protokoll::Wertemenge::Stetig
                })
        });
        if positiv {
            q.insert(protokoll::FAKTOREN_SCHLUESSEL, "0.5:2".to_owned());
        }
    })
}
