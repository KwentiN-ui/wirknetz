//! Verlauf über eine Auswahl: je Zeile ein Balken in Katalogreihenfolge, die gewählte Zeile
//! hervorgehoben, ein Klick übernimmt die Zeile. Die Wahl steht im Abfrageteil der Adresse
//! (`wahlverlauf=gesucht:Auswahl`).

use leptos::prelude::*;
use leptos_router::hooks::use_query_map;
use leptos_router::params::ParamsMap;
use protokoll::{
    AuswahlName, Frage, FrageFehler, GroesseName, ModellName, Nachweiswert, Wahl,
    WahlverlaufAnfrage, WahlverlaufAntwort,
};

use crate::achsen;
use crate::diskret::WahlAnfrage;
use crate::format::{knapp, zahl};
use crate::teile::{FehlerMeldung, Meldung, MeldungArt, Rest, blockname, groessenname};

/// Schlüssel des Verlaufs über eine Auswahl im Abfrageteil, Wert `gesucht:Auswahl`.
pub(crate) const WAHLVERLAUF_SCHLUESSEL: &str = "wahlverlauf";

/// Gesuchte Größe und Auswahl eines Verlaufs über eine Auswahl.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Verlaufswahl {
    gesucht: GroesseName,
    auswahl: AuswahlName,
}

impl Verlaufswahl {
    fn aus_wert(w: &str) -> Option<Self> {
        let (g, a) = w.split_once(':')?;
        (!g.is_empty() && !a.is_empty()).then(|| Self {
            gesucht: GroesseName::neu(g),
            auswahl: AuswahlName::neu(a),
        })
    }

    fn als_wert(&self) -> String {
        format!("{}:{}", self.gesucht, self.auswahl)
    }
}

type Ergebnis = Option<Result<Result<WahlverlaufAntwort, FrageFehler>, ServerFnError>>;

/// Die Wahl der Adresse und der Verlauf dazu; die Arbeitsseite stellt beides bereit.
#[derive(Clone, Copy)]
pub(crate) struct WahlverlaufStand {
    wahl: Memo<Option<Verlaufswahl>>,
    ergebnis: Resource<Ergebnis>,
}

impl WahlverlaufStand {
    pub(crate) fn neu(frage: Memo<Frage>, abfrage: Memo<ParamsMap>) -> Self {
        let wahl = Memo::new(move |_| {
            abfrage.with(|q| {
                q.get_str(WAHLVERLAUF_SCHLUESSEL)
                    .and_then(Verlaufswahl::aus_wert)
            })
        });
        let ergebnis = Resource::new(
            move || (frage.get(), wahl.get()),
            |(f, w)| async move {
                match w {
                    Some(w) if f.sucht_etwas() => Some(
                        crate::api::wahlverlauf_rechnen(WahlverlaufAnfrage {
                            frage: f,
                            auswahl: w.auswahl,
                        })
                        .await,
                    ),
                    Some(_) | None => None,
                }
            },
        );
        Self { wahl, ergebnis }
    }

    /// Ob die Adresse einen Verlauf über eine Auswahl wählt.
    pub(crate) fn gewaehlt(&self) -> bool {
        self.wahl.with(Option::is_some)
    }

    /// Die gesuchte Größe des gewählten Verlaufs.
    pub(crate) fn gesucht(&self) -> Option<GroesseName> {
        self.wahl.with(|w| w.as_ref().map(|w| w.gesucht.clone()))
    }
}

/// Adresse mit dem Verlauf von `gesucht` über `auswahl`, oder ohne ihn bei `None`; ein
/// zweiter Klick auf denselben schließt ihn.
pub(crate) fn adresse_wahlverlauf(
    modell: &ModellName,
    abfrage: &ParamsMap,
    wahl: Option<(&GroesseName, &AuswahlName)>,
) -> String {
    let mut abfrage = abfrage.clone();
    let neu = wahl.map(|(g, a)| {
        Verlaufswahl {
            gesucht: g.clone(),
            auswahl: a.clone(),
        }
        .als_wert()
    });
    let gleich = neu.as_deref() == abfrage.get_str(WAHLVERLAUF_SCHLUESSEL);
    abfrage.remove(WAHLVERLAUF_SCHLUESSEL);
    if let Some(w) = neu.filter(|_| !gleich) {
        abfrage.insert(WAHLVERLAUF_SCHLUESSEL, w);
    }
    format!(
        "{}{}",
        crate::werkbank::modell_pfad(modell),
        abfrage.to_query_string()
    )
}

/// Der Verlauf über eine Auswahl unter der Tabelle der gesuchten Größe, falls die Wahl der
/// Adresse sie betrifft.
#[component]
pub(crate) fn WahlverlaufBereich(modell: ModellName, gesucht: GroesseName) -> impl IntoView {
    let stand = use_context::<WahlverlaufStand>();
    let abfrage = use_query_map();
    move || {
        let stand = stand?;
        let wahl = stand.wahl.get().filter(|w| w.gesucht == gesucht)?;
        let modell = modell.clone();
        let gesucht = gesucht.clone();
        let schliessen = move || adresse_wahlverlauf(&modell, &abfrage.get(), None);
        Some(view! {
            <div class="verlauf wahlverlauf">
                <p class="verlauf-kopf">
                    {t!(format!("Über {} · {}", wahl.auswahl, wahl.gesucht), format!("Over {} · {}", wahl.auswahl, wahl.gesucht))}
                    " " <a href=schliessen>{t!("schließen", "close")}</a>
                </p>
                <Transition fallback=|| view! { <p>{t!("Rechne den Verlauf …", "Computing the plot …")}</p> }>
                    {move || {
                        let gesucht = gesucht.clone();
                        Suspend::new(async move {
                            match stand.ergebnis.await {
                                None => ().into_any(),
                                Some(Err(f)) => view! { <Meldung art=MeldungArt::Fehler text=f.to_string()/> }.into_any(),
                                Some(Ok(Err(f))) => view! { <FehlerMeldung fehler=f/> }.into_any(),
                                Some(Ok(Ok(w))) => inhalt(&w, &gesucht),
                            }
                        })
                    }}
                </Transition>
            </div>
        })
    }
}

const BREITE: f64 = 560.0;
const HOEHE: f64 = 280.0;
const LINKS: f64 = 70.0;
const RECHTS: f64 = 20.0;
const OBEN: f64 = 20.0;
const UNTEN: f64 = 45.0;

/// Ob an diesem Stand ein Nachweis verletzt ist.
fn verletzt(n: &[Nachweiswert]) -> bool {
    n.iter().any(|x| x.erfuellt() == Some(false))
}

/// Bild mit einem Balken je Zeile, darunter die Zahlen.
fn inhalt(antwort: &WahlverlaufAntwort, gesucht: &GroesseName) -> AnyView {
    let Some(k) = antwort.gesucht.iter().position(|g| g == gesucht) else {
        return view! { <Meldung art=MeldungArt::Hinweis text=t!(format!("{gesucht} ist im Verlauf nicht gesucht."), format!("{gesucht} is not sought in the plot."))/> }.into_any();
    };
    let werte: Vec<Option<f64>> = antwort
        .punkte
        .iter()
        .map(|p| p.stand.as_ref().ok().and_then(|s| s.werte.get(k).copied()))
        .collect();
    let (lo, hi) = werte
        .iter()
        .flatten()
        .fold((0.0_f64, 0.0_f64), |(lo, hi), y| (lo.min(*y), hi.max(*y)));
    let rand = ((hi - lo) * 0.08).max(1e-12);
    let (lo, hi) = (if lo < 0.0 { lo - rand } else { 0.0 }, hi + rand);
    let unten = HOEHE - UNTEN;
    let py = move |y: f64| unten - (y - lo) / (hi - lo) * (unten - OBEN);
    let anzahl = crate::format::anzahl_f64(antwort.punkte.len().max(1));
    let fach = (BREITE - LINKS - RECHTS) / anzahl;
    let anfrage = use_context::<WahlAnfrage>();
    let striche = achsen::linear(lo, hi)
        .into_iter()
        .map(|t| {
            let y = py(t.wert);
            view! {
                <line class="gitter" x1=LINKS y1=y x2=BREITE - RECHTS y2=y/>
                <text x=LINKS - 6.0 y=y + 4.0 text-anchor="end">{t.text}</text>
            }
        })
        .collect_view();
    let balken = antwort
        .punkte
        .iter()
        .zip(&werte)
        .enumerate()
        .map(|(i, (p, y))| {
            let mitte = LINKS + fach * (crate::format::anzahl_f64(i) + 0.5);
            let breite = (fach * 0.6).min(60.0);
            let ort = i == antwort.ort;
            let schlecht = p.stand.as_ref().is_ok_and(|s| verletzt(&s.nachweise));
            let wahl = Wahl {
                auswahl: antwort.auswahl.clone(),
                zeile: p.zeile.clone(),
            };
            let klick = move |_| {
                if let Some(a) = anfrage {
                    a.0.set(Some(wahl.clone()));
                }
            };
            let (oben, hoehe, titel) = match y {
                Some(wert) => {
                    let (spitze, fuss) = (py(*wert), py(0.0_f64.max(lo)));
                    (
                        spitze.min(fuss),
                        (spitze - fuss).abs().max(1.0),
                        format!("{}: {gesucht} = {}", p.zeile, zahl(*wert)),
                    )
                }
                None => (unten - 2.0, 2.0, t!(format!("{}: keine Lösung", p.zeile), format!("{}: no solution", p.zeile))),
            };
            view! {
                <g class="zeile" class:gewaehlt=ort class:verletzt=schlecht class:ohne=y.is_none() on:click=klick>
                    <title>{titel}</title>
                    <rect class="saeule" x=mitte - breite / 2.0 y=oben width=breite height=hoehe/>
                    <text x=mitte y=unten + 16.0 text-anchor="middle">{p.zeile.to_string()}</text>
                </g>
            }
        })
        .collect_view();
    let null = py(0.0_f64.max(lo));
    view! {
        <div class="bild kurve verlauf-bild">
            <svg
                class="wahlverlauf-svg"
                width=BREITE
                height=HOEHE
                viewBox=format!("0 0 {BREITE} {HOEHE}")
                role="img"
                aria-label=t!(format!("Verlauf von {gesucht} über {}", antwort.auswahl), format!("Plot of {gesucht} over {}", antwort.auswahl))
            >
                {striche}
                <line class="achse" x1=LINKS y1=null x2=BREITE - RECHTS y2=null/>
                <line class="achse" x1=LINKS y1=OBEN x2=LINKS y2=unten/>
                <text x=(LINKS + BREITE - RECHTS) / 2.0 y=HOEHE - 8.0 text-anchor="middle">{antwort.auswahl.to_string()}</text>
                {balken}
            </svg>
            <p class="rest">{t!("Ein Balken je Zeile in der Reihenfolge des Katalogs. Hervorgehoben: die gewählte Zeile. Rot: ein Nachweis ist verletzt. Klick auf einen Balken wählt die Zeile.", "One bar per row in catalog order. Highlighted: the picked row. Red: a check fails. Clicking a bar picks the row.")}</p>
        </div>
        {tabelle(antwort, k)}
    }
    .into_any()
}

/// Zahlen je Zeile: gesuchte Größe, Stand der Nachweise oder der Grund ohne Lösung.
fn tabelle(antwort: &WahlverlaufAntwort, k: usize) -> impl IntoView + use<> {
    let v = &antwort.verzeichnis;
    let kopf_g = antwort.gesucht.get(k).map(|g| groessenname(g, v));
    let kopf_n = antwort
        .nachweise
        .iter()
        .map(|b| view! { <th>{blockname(b, v.block(b.name()).map(|i| &i.herkunft))}</th> })
        .collect_view();
    let spalten = 2 + antwort.nachweise.len();
    let zeilen = antwort
        .punkte
        .iter()
        .enumerate()
        .map(|(i, p)| tabellenzeile(p, k, i == antwort.ort, spalten))
        .collect_view();
    view! {
        <table class="verlauf-tabelle">
            <thead><tr><th>{t!("Zeile", "Row")}</th><th>{kopf_g}</th>{kopf_n}</tr></thead>
            <tbody>{zeilen}</tbody>
        </table>
        <Rest gezeigt=antwort.punkte.len() gesamt=antwort.gesamt/>
    }
}

/// Eine Zeile der Tabelle: Wert und Stand der Nachweise, sonst der Grund.
fn tabellenzeile(p: &protokoll::Wahlpunkt, k: usize, ort: bool, spalten: usize) -> AnyView {
    match &p.stand {
        Ok(stand) => {
            let wert = stand.werte.get(k).map_or_else(String::new, |y| zahl(*y));
            let nachweise = stand
                .nachweise
                .iter()
                .map(|n| {
                    let (text, schlecht) = match n {
                        Nachweiswert::Auslastung(x) => {
                            (t!(format!("Auslastung {}", knapp(*x)), format!("Utilisation {}", knapp(*x))), *x > 1.0)
                        }
                        Nachweiswert::Abstand(x) => (t!(format!("Abstand {}", knapp(*x)), format!("Margin {}", knapp(*x))), *x < 0.0),
                        Nachweiswert::NichtBewertbar => (t!("nicht bewertbar", "not assessable").to_owned(), false),
                    };
                    view! { <td class:verletzt=schlecht>{text}</td> }
                })
                .collect_view();
            view! { <tr class:ort=ort><td>{p.zeile.to_string()}</td><td>{wert}</td>{nachweise}</tr> }.into_any()
        }
        Err(f) => view! {
            <tr class:ort=ort>
                <td>{p.zeile.to_string()}</td>
                <td colspan=spalten - 1 class="grund">{t!(format!("keine Lösung: {f}"), format!("no solution: {f}"))}</td>
            </tr>
        }
        .into_any(),
    }
}
