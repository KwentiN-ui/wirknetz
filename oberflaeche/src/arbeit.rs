//! Frage, Antwort, Verlauf und Bild der Frage, seit M18 B5 in der Vorwahl Fragen der
//! Werkbank (`/modell/<name>` zeigt sie). Die Frage steht vollständig im Abfrageteil der
//! Adresse.

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_query_map};
use leptos_router::params::ParamsMap;
use protokoll::{
    Art, Auslegungsfall, Bereichsangabe, BlockInfo, BlockName, Blockkennung, Eintrag, Frage,
    FrageFehler, GroesseInfo, GroesseName, ModellName, PunktInfo, Rolle, SuchAnfrage, Suchvorgabe,
    TeilInfo, TeilPfad, VERLAUF_SCHLUESSEL, VerlaufAnfrage, VerlaufWahl, Zielrichtung,
    zusatz_ist_mehrzeilig, zusatz_ist_ungleichung, zusatz_name,
};

use crate::api::{self, Startdaten};
use crate::erkunden::{
    Erkunden, Gescheitert, STUFEN, Skala, TAKT_MS, TASTEN_PAUSE_MS, bekannter_wert, gleich,
    jetzt_ms,
};
use crate::teile::{
    FehlerMeldung, Meldung, MeldungArt, Rest, art, bereich_text, blockname, mit_pfad,
};
use crate::verlauf::{VerlaufStand, adresse_mit};

/// Gestalt einer Frage ohne Werte: Namen mit `true` für bekannt (sortiert), Zusatzblöcke,
/// Zusatzgrößen.
type Gestalt = (Vec<(String, bool)>, Vec<String>, Vec<String>);

/// Rolle in der Tabelle; der Wert einer bekannten Größe steht im eigenen Feld.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wahl {
    Bekannt,
    /// Bekannt über einer Spanne (Frage über einen Bereich); der Wert im Feld ist der
    /// Arbeitswert der übrigen Werkzeuge.
    Bereich,
    Gesucht,
    Frei,
}

impl Wahl {
    fn als_text(self) -> &'static str {
        match self {
            Self::Bekannt => "bekannt",
            Self::Bereich => "bereich",
            Self::Gesucht => "gesucht",
            Self::Frei => "frei",
        }
    }

    /// Bekannt, mit festem Wert oder über einem Bereich.
    fn ist_bekannt(self) -> bool {
        matches!(self, Self::Bekannt | Self::Bereich)
    }

    fn aus_text(text: &str) -> Self {
        match text {
            "bekannt" => Self::Bekannt,
            "bereich" => Self::Bereich,
            "gesucht" => Self::Gesucht,
            _ => Self::Frei,
        }
    }
}

/// Eine Zeile der Tabelle mit eigenen Signalen, damit Tippen nicht die Tabelle neu baut.
///
/// Die Signale zählen ihre Verweise (`ArcRwSignal`) und hängen an keinem Besitzer. Zeilen
/// entstehen in Klick-Handlern unter Suchtreffern; ein besitzergebundenes Signal würde mit
/// der nächsten Trefferliste verworfen, und „Fragen“ läse danach ein totes Signal.
#[derive(Debug, Clone)]
struct Zeile {
    info: GroesseInfo,
    wahl: ArcRwSignal<Wahl>,
    wert: ArcRwSignal<String>,
    /// Spanne „von“ und „bis“ der Rolle über Bereich, wie eingegeben.
    von: ArcRwSignal<String>,
    bis: ArcRwSignal<String>,
}

impl Zeile {
    fn neu(info: GroesseInfo, rolle: &Rolle) -> Self {
        let (wahl, wert) = match rolle {
            Rolle::Bekannt(w) => (Wahl::Bekannt, w.clone()),
            Rolle::Gesucht => (Wahl::Gesucht, String::new()),
            Rolle::Frei => (Wahl::Frei, String::new()),
        };
        Self {
            info,
            wahl: ArcRwSignal::new(wahl),
            wert: ArcRwSignal::new(wert),
            von: ArcRwSignal::new(String::new()),
            bis: ArcRwSignal::new(String::new()),
        }
    }

    /// Aus der Adresse: mit Spanne wird die Zeile zur Rolle über Bereich (ohne Spanne
    /// in der Adresse vorbelegt mit dem Bereich im Modell).
    fn aus_frage(info: GroesseInfo, rolle: &Rolle, bereich: Option<&Bereichsangabe>) -> Self {
        let zeile = Self::neu(info, rolle);
        if let Some(b) = bereich {
            zeile.wahl.set(Wahl::Bereich);
            zeile.setze_spanne(b);
        }
        zeile
    }

    fn setze_spanne(&self, b: &Bereichsangabe) {
        let (von, bis) = if b.von.trim().is_empty() && b.bis.trim().is_empty() {
            self.info
                .bereich
                .and_then(|m| m.geschlossen())
                .map_or_else(Default::default, |m| {
                    (format!("{}", m.unten), format!("{}", m.oben))
                })
        } else {
            (b.von.clone(), b.bis.clone())
        };
        self.von.set(von);
        self.bis.set(bis);
    }

    fn eintrag(&self) -> Eintrag {
        Eintrag {
            groesse: self.info.name.clone(),
            rolle: match self.wahl.get_untracked() {
                Wahl::Bekannt | Wahl::Bereich => Rolle::Bekannt(self.wert.get_untracked()),
                Wahl::Gesucht => Rolle::Gesucht,
                Wahl::Frei => Rolle::Frei,
            },
        }
    }

    /// Beim Wechsel auf über Bereich: leere Felder mit dem Bereich im Modell, sonst um den
    /// Wert herum (±20 %). Eine offene Seite des Bereichs (`0..`) füllt die Vorgabespanne um
    /// den Wert ([`protokoll::Grenzen::spanne_um`]).
    fn spanne_vorbelegen(&self) {
        if !(self.von.get_untracked().trim().is_empty()
            && self.bis.get_untracked().trim().is_empty())
        {
            return;
        }
        let x = self
            .wert
            .with_untracked(|t| protokoll::dezimalpunkt(t).trim().parse::<f64>().ok());
        let spanne = match (self.info.bereich, x) {
            (Some(m), x) => match (m.geschlossen(), x) {
                (Some(g), _) => Some((g.unten, g.oben)),
                (None, Some(x)) => Some(m.spanne_um(x)),
                (None, None) => None,
            },
            (None, Some(x)) => {
                let (a, b) = (0.8 * x, 1.2 * x);
                Some((a.min(b), a.max(b)))
            }
            (None, None) => None,
        };
        if let Some((a, b)) = spanne {
            self.von.set(format!("{a}"));
            self.bis.set(format!("{b}"));
        }
    }

    /// Die Spanne für die Adresse, solange die Zeile über einem Bereich steht.
    fn bereichsangabe(&self) -> Option<Bereichsangabe> {
        (self.wahl.get_untracked() == Wahl::Bereich).then(|| Bereichsangabe {
            groesse: self.info.name.clone(),
            von: self.von.get_untracked(),
            bis: self.bis.get_untracked(),
        })
    }
}

/// Ein Zusatzblock der Frage, als Text `Name: Formel` wie eingegeben.
#[derive(Debug, Clone)]
struct ZusatzZeile {
    text: String,
    /// Als Nachweis gewählt; zählt nur für eine Ungleichung.
    nachweis: ArcRwSignal<bool>,
}

impl ZusatzZeile {
    fn neu(text: String, nachweis: bool) -> Self {
        Self {
            text,
            nachweis: ArcRwSignal::new(nachweis),
        }
    }

    /// Name, wenn er sich lesen lässt und die Zeile als Nachweis gewählte Ungleichung ist.
    fn nachweis(&self) -> Option<BlockName> {
        let name = zusatz_name(&self.text)?;
        (zusatz_ist_ungleichung(&self.text) && self.nachweis.get_untracked())
            .then(|| BlockName::neu(name))
    }
}

/// Block, auf den gerade gezeigt wird; die Ebene hebt ihn hervor.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Hervor(pub(crate) RwSignal<Option<Blockkennung>>);

/// Frage, Antwort, Verlauf und Bild der Frage für die Vorwahl Fragen der Werkbank (M18 B5).
/// Die Werkbank legt ihn einmal an; die Ressourcen und Zusammenhänge liegen so an fester
/// Stelle der Seite, damit das Hydrieren sie wiederfindet. Außerhalb der Vorwahl Fragen
/// (`aktiv` falsch) rechnet nichts.
#[derive(Clone, Copy)]
pub(crate) struct Fragestand {
    modell: Memo<ModellName>,
    frage: Memo<Frage>,
    stand: Resource<Option<Result<Result<Startdaten, FrageFehler>, ServerFnError>>>,
    erkunden: Erkunden,
    letzter_fehler: Memo<Option<FrageFehler>>,
}

impl Fragestand {
    /// Legt Frage, Antwort und alles Aufklappbare an und stellt sie samt diesem Stand als
    /// Zusammenhang bereit.
    #[expect(
        clippy::too_many_lines,
        reason = "legt die Ressourcen der Seite an einer Stelle an, damit das Hydrieren sie findet"
    )]
    pub(crate) fn bereitstellen(modell: Memo<ModellName>, aktiv: Memo<bool>) {
        let abfrage = use_query_map();
        let frage = Memo::new(move |_| abfrage.with(|q| api::frage_aus(&modell.get(), q)));
        // Mit Frage: nur, solange die Vorwahl Fragen gilt.
        let gefragt = Memo::new(move |_| {
            let f = frage.get();
            (aktiv.get() && f.sucht_etwas()).then_some(f)
        });

        // Angaben zu den Größen der Adresse werden nur beim Öffnen des Modells geladen;
        // danach führt die Seite die Tabelle selbst.
        // Eine gespeicherte Frage öffnen baut die Tabelle neu, sobald die Adresse sie trägt.
        // Ändert ein Befehl das Modell (etwa eine Katalogzelle im Gitter), rechnen Antwort und
        // die Tabelle der Frage (A1) neu.
        let modell_neu = RwSignal::new(0_u32);
        if let Some(b) = use_context::<crate::zeichnen::Bearbeiten>() {
            // Ein Befehl ist fertig, wenn `laeuft` wieder fällt.
            Effect::new(move |alt: Option<bool>| {
                let jetzt = b.laeuft.get();
                if alt == Some(true) && !jetzt {
                    modell_neu.update(|z| *z += 1);
                }
                jetzt
            });
        }
        let frage_neu = use_context::<crate::gespeichert::FrageNeu>();
        let stand = Resource::new(
            move || {
                (
                    modell.get(),
                    aktiv.get(),
                    frage_neu.map(|n| n.zaehler.get()),
                    modell_neu.get(),
                )
            },
            move |(_, aktiv, _, _)| async move {
                if aktiv {
                    Some(api::arbeitsstand(frage.get_untracked()).await)
                } else {
                    None
                }
            },
        );
        let antwort = Resource::new(
            move || (gefragt.get(), modell_neu.get()),
            |(f, _)| async move {
                match f {
                    Some(f) => Some(api::frage_stellen(f).await),
                    None => None,
                }
            },
        );
        provide_context(Hervor(RwSignal::new(None)));
        provide_context(crate::teile::PunktAnfrage(RwSignal::new(None)));
        provide_context(crate::teile::GroessenAnfrage(RwSignal::new(None)));
        provide_context(crate::teile::EntfernAnfrage(RwSignal::new(None)));
        provide_context(crate::teile::WertAnfrage(RwSignal::new(None)));
        provide_context(crate::teile::OptimierAnfrage(RwSignal::new(None)));
        provide_context(crate::teile::UeberBereichAnfrage(RwSignal::new(None)));
        provide_context(crate::teile::Optimierte(RwSignal::new(Vec::new())));
        provide_context(crate::teile::NachweisAnfrage(RwSignal::new(None)));
        provide_context(crate::diskret::WahlAnfrage(RwSignal::new(None)));
        // Gewählter Verlauf: ändert nur den Abfrageteil, nicht die Frage; die Antwort bleibt.
        let wahl = Memo::new(move |_| {
            abfrage.with(|q| {
                q.get_str(VERLAUF_SCHLUESSEL)
                    .and_then(VerlaufWahl::aus_wert)
            })
        });
        let spanne = Memo::new(move |_| abfrage.with(crate::verlauf::spanne_aus));
        let ergebnis = Resource::new(
            move || (gefragt.get(), wahl.get(), spanne.get(), modell_neu.get()),
            |(f, w, spanne, _)| async move {
                match (f, w) {
                    (Some(f), Some(w)) => Some(
                        api::verlauf_rechnen(VerlaufAnfrage {
                            frage: f,
                            ueber: w.ueber,
                            spanne,
                        })
                        .await,
                    ),
                    _ => None,
                }
            },
        );
        provide_context(VerlaufStand { wahl, ergebnis });
        let bestes = aufklappbares_bereitstellen(frage, abfrage, antwort);
        if let Some(neu) = frage_neu {
            Effect::new(move |_| {
                frage.with(|_| ());
                bestes.vorgabe.with(|_| ());
                neu.adresse_geaendert();
            });
        }
        let erkunden = Erkunden::neu();
        provide_context(erkunden);
        crate::unschaerfe::Unschaerfestand::bereitstellen(erkunden);
        crate::bereich::Bereichsstand::bereitstellen(erkunden);
        crate::unschaerfe::Schlauchstand::bereitstellen(erkunden);
        provide_context(crate::faelle::Fallwechsel(RwSignal::new(Vec::new())));
        crate::verlauf::ziehen_verfolgen(erkunden);
        merke_gueltiges(frage, antwort, ergebnis, erkunden);
        // Letzter Fehler der Frage, damit die Tabelle das betroffene Feld markiert.
        // Aus der eingetroffenen Antwort, nicht aus der Ressource: so sehen Server und
        // Hydrieren denselben Stand (die erste Antwort sät ihn auf beiden Seiten).
        let letzter_fehler = Memo::new(move |_| {
            let f = frage.get();
            erkunden.eingetroffen.with(|e| match e {
                Some((g, Some(fehler))) if *g == f => Some(fehler.clone()),
                _ => None,
            })
        });
        // Die Werkzeuge zeigen immer die letzte gültige Antwort; scheitert die neue, bleibt
        // die alte blass stehen.
        erkunden.aktiv.set(true);
        let veraltet = Memo::new(move |_| {
            erkunden.letzte_antwort.track();
            let f = frage.get();
            erkunden
                .gueltige_frage
                .with_value(|g| g.as_ref().is_some_and(|g| *g != f))
        });
        let rechnet = Memo::new(move |_| {
            let Some(f) = gefragt.get() else {
                return false;
            };
            erkunden
                .eingetroffen
                .with(|e| e.as_ref().is_none_or(|(x, _)| *x != f))
        });
        let erste = Resource::new(
            move || (modell.get(), aktiv.get()),
            move |(_, aktiv)| async move {
                let f = gefragt.get_untracked().filter(|_| aktiv)?;
                Some((f.clone(), api::frage_stellen(f).await))
            },
        );
        provide_context(crate::werkzeuge::Antwortstand {
            antwort: erkunden.letzte_antwort,
            fehler: letzter_fehler,
            veraltet,
            rechnet,
            gefragt: Memo::new(move |_| gefragt.with(Option::is_some)),
            erste,
            erkunden,
            saat: StoredValue::new(std::sync::Arc::new(std::sync::atomic::AtomicU8::new(
                crate::werkzeuge::SAAT_OFFEN,
            ))),
        });
        provide_context(Self {
            modell,
            frage,
            stand,
            erkunden,
            letzter_fehler,
        });
    }
}

/// Linkes Feld der Vorwahl Fragen: die Frage allein (Größen mit Rolle und Wert, Punkte,
/// Nachweise, Zusätze, Optimierung). Die Antwort steht im Kopf und in den Werkzeugen.
#[component]
pub(crate) fn FrageTabelle() -> impl IntoView {
    let Some(stand) = use_context::<Fragestand>() else {
        return ().into_any();
    };
    let Fragestand {
        frage,
        stand,
        letzter_fehler,
        erkunden,
        ..
    } = stand;
    let antwortstand = use_context::<crate::werkzeuge::Antwortstand>();
    view! {
        <crate::gespeichert::FrageKopf/>
        {move || erkunden.gescheitert.get().map(gescheitert_hinweis)}
        <Suspense fallback=|| view! { <p>{t!("Lade …", "Loading …")}</p> }>
            {move || Suspend::new(async move {
                // Erst die erste Antwort säen: die Zeilen markieren ihren Fehler auf dem
                // Server und beim Hydrieren gleich.
                if let Some(st) = antwortstand {
                    if !st.lebt() {
                        return ().into_any();
                    }
                    st.saeen(st.erste.await);
                }
                match stand.await {
                    None => ().into_any(),
                    Some(Err(f)) => view! { <Meldung art=MeldungArt::Fehler text=f.to_string()/> }.into_any(),
                    Some(Ok(Err(f))) => view! { <FehlerMeldung fehler=f/> }.into_any(),
                    Some(Ok(Ok(s))) => view! {
                        <FrageBereich stand=s frage=frage.get_untracked() fehler=letzter_fehler/>
                    }
                    .into_any(),
                }
            })}
        </Suspense>
    }
    .into_any()
}

/// Untere Zeile der Vorwahl Fragen: der gewählte Verlauf, über einer bekannten Größe oder
/// über die Zeilen einer Auswahl.
#[component]
pub(crate) fn VerlaufZeile() -> impl IntoView {
    let Some(stand) = use_context::<Fragestand>() else {
        return ().into_any();
    };
    let Fragestand {
        modell, erkunden, ..
    } = stand;
    let verlauf = use_context::<VerlaufStand>();
    let wahlverlauf = use_context::<crate::wahlverlauf::WahlverlaufStand>();
    let _ = (verlauf, erkunden);
    let wahl_da = move || wahlverlauf.is_some_and(|w| w.gewaehlt());
    view! {
        {move || (!wahl_da()).then(|| view! {
            <crate::verlauf::VerlaufStreifen modell=modell.get()/>
        })}
        {move || {
            let g = wahlverlauf.and_then(|w| w.gesucht())?;
            Some(view! { <crate::wahlverlauf::WahlverlaufBereich modell=modell.get() gesucht=g/> })
        }}
    }
    .into_any()
}

/// Was erst beim Aufklappen gerechnet wird: Rechengänge, Nachbarwahl, Verlauf über eine
/// Auswahl, dazu die Suche nach dem Besten. Die Ressourcen liegen an fester Stelle der Seite, damit das Hydrieren sie
/// wiederfindet.
fn aufklappbares_bereitstellen(
    frage: Memo<Frage>,
    abfrage: Memo<ParamsMap>,
    antwort: Resource<Option<Result<Result<protokoll::Antwort, FrageFehler>, ServerFnError>>>,
) -> crate::bestes::BestesStand {
    provide_context(crate::rechengang::GangStand::neu(frage, abfrage));
    provide_context(crate::diskret::NachbarStand::neu(frage, abfrage, antwort));
    provide_context(crate::wahlverlauf::WahlverlaufStand::neu(frage, abfrage));
    let bestes = crate::bestes::BestesStand::neu(frage, abfrage);
    provide_context(bestes);
    bestes
}

/// Bereich 1: Größen suchen und wählen, Punkte übernehmen, Nachweise wählen, fragen.
#[component]
fn FrageBereich(
    stand: Startdaten,
    frage: Frage,
    fehler: Memo<Option<FrageFehler>>,
) -> impl IntoView {
    let modell = frage.modell.clone();
    let zeilen = RwSignal::new(
        // Nach Namen zusammenführen: unbekannte Namen der Adresse fehlen in den Angaben.
        frage
            .groessen
            .iter()
            .filter_map(|e| {
                stand
                    .groessen
                    .iter()
                    .find(|i| i.name == e.groesse)
                    .map(|info| Zeile::aus_frage(info.clone(), &e.rolle, frage.bereich(&e.groesse)))
            })
            .collect::<Vec<_>>(),
    );
    let nachweise = RwSignal::new(stand.nachweise.clone());
    let zusatz = RwSignal::new(
        frage
            .zusatz
            .iter()
            .map(|text| {
                let gewaehlt = zusatz_name(text)
                    .is_some_and(|n| frage.nachweise.iter().any(|b| b.als_str() == n));
                ZusatzZeile::neu(text.clone(), gewaehlt)
            })
            .collect::<Vec<_>>(),
    );
    let start = RwSignal::new(frage.start.clone());
    let punkte = StoredValue::new(stand.punkte.clone());
    // Vorgabe der Suche nach dem Besten, aus der Adresse.
    let bestes = use_context::<crate::bestes::BestesStand>();
    let vorgabe = bestes
        .map(|b| b.vorgabe.get_untracked())
        .unwrap_or_default();
    let ziel = RwSignal::new(vorgabe.ziel);
    let variiert = RwSignal::new(zeilen.with_untracked(|z| {
        vorgabe
            .optimiert
            .iter()
            .map(|o| {
                let modell = z
                    .iter()
                    .find(|zeile| zeile.info.name == o.groesse)
                    .and_then(|zeile| zeile.info.bereich);
                crate::bestes::OptZeile::neu(o, modell)
            })
            .collect::<Vec<_>>()
    }));
    let auslegungsfaelle = RwSignal::new(vorgabe.auslegungsfaelle);
    let zusatzgroessen = RwSignal::new(frage.zusatzgroessen.clone());
    let wahlen = RwSignal::new(frage.wahlen.clone());
    // Wahlen des Startpunkts: Sie gelten, solange die Frage keine eigene setzt.
    let vom_punkt = Signal::derive(move || {
        let Some(p) = start.get() else {
            return Vec::new();
        };
        punkte.with_value(|l| {
            l.eintraege()
                .iter()
                .find(|x| x.name == p)
                .map(|x| x.wahlen.clone())
                .unwrap_or_default()
        })
    });

    let baue = {
        let modell = modell.clone();
        move || Frage {
            modell: modell.clone(),
            groessen: zeilen.with_untracked(|z| z.iter().map(Zeile::eintrag).collect()),
            nachweise: nachweise.with_untracked(|n| {
                n.iter()
                    .map(|b| b.name.name().clone())
                    .chain(zusatz.with_untracked(|z| {
                        z.iter()
                            .filter_map(ZusatzZeile::nachweis)
                            .collect::<Vec<_>>()
                    }))
                    .collect()
            }),
            start: start.get_untracked(),
            zusatz: zusatz.with_untracked(|z| z.iter().map(|z| z.text.clone()).collect()),
            wahlen: wahlen.get_untracked(),
            zusatzgroessen: zusatzgroessen.get_untracked(),
            bereiche: zeilen
                .with_untracked(|z| z.iter().filter_map(Zeile::bereichsangabe).collect()),
        }
    };
    // Vorgabe der Suche: optimierte Größen nur, solange sie bekannt sind.
    let vorgabe = move || Suchvorgabe {
        ziel: ziel.get_untracked(),
        optimiert: variiert.with_untracked(|v| {
            zeilen.with_untracked(|z| {
                v.iter()
                    .filter_map(|o| {
                        let zeile = z.iter().find(|zeile| {
                            zeile.info.name == o.groesse
                                && zeile.wahl.get_untracked() == Wahl::Bekannt
                        })?;
                        Some(o.optimiert(zeile.info.bereich))
                    })
                    .collect()
            })
        }),
        auslegungsfaelle: auslegungsfaelle.get_untracked(),
    };
    let erkunden = use_context::<Erkunden>();
    let navigate = use_navigate();
    let ort = leptos_router::hooks::use_location();
    let abfrage_jetzt = use_query_map();
    // Die Frage in die Adresse, alles andere (Auswahl, Verlauf, Ansicht) bleibt stehen;
    // ersetzt den Eintrag im Verlauf des Browsers und scrollt nicht.
    let schreibe = {
        let navigate = navigate.clone();
        move |frage: &Frage, vorgabe: Option<&Suchvorgabe>, suche: bool| {
            let q = abfrage_jetzt.with_untracked(|q| live_abfrage(q, frage, vorgabe, suche));
            navigate(
                &format!("{}{}", ort.pathname.get_untracked(), q.to_query_string()),
                NavigateOptions {
                    replace: !suche,
                    scroll: false,
                    ..NavigateOptions::default()
                },
            );
        }
    };
    let stellen = {
        let baue = baue.clone();
        let schreibe = schreibe.clone();
        move || {
            if let Some(e) = erkunden {
                e.blass.set(None);
                e.gescheitert.set(None);
                e.offen.set_value(None);
            }
            schreibe(&baue(), None, false);
        }
    };
    // Bestes suchen öffnet rechts den Reiter mit dem Vorschlag.
    let werkzeugwahl = use_context::<crate::werkzeuge::Werkzeugwahl>();
    let suchen = {
        let baue = baue.clone();
        let schreibe = schreibe.clone();
        move |()| {
            if let Some(w) = werkzeugwahl {
                w.0.set(crate::werkzeuge::Werkzeug::Bestes);
            }
            schreibe(&baue(), Some(&vorgabe()), true);
        }
    };
    // Live: jede Änderung an der Frage rechnet nach einer kurzen Pause neu, ohne Knopf.
    {
        let baue = baue.clone();
        let stellen = stellen.clone();
        let jetzt = use_context::<Fragestand>().map(|f| f.frage);
        let takt = StoredValue::new(None::<leptos::leptos_dom::helpers::TimeoutHandle>);
        Effect::new(move |vorher: Option<()>| {
            zeilen.with(|z| {
                for zeile in z {
                    zeile.wahl.track();
                    zeile.wert.track();
                    zeile.von.track();
                    zeile.bis.track();
                }
            });
            nachweise.track();
            zusatz.with(|z| {
                for x in z {
                    x.nachweis.track();
                }
            });
            start.track();
            wahlen.track();
            zusatzgroessen.track();
            if vorher.is_none() {
                return;
            }
            if let Some(h) = takt.get_value() {
                h.clear();
            }
            let baue = baue.clone();
            let stellen = stellen.clone();
            let h = set_timeout_with_handle(
                move || {
                    // Der Frage-Bereich kann inzwischen neu gebaut sein (Modell gespeichert).
                    if zeilen.try_with_untracked(|_| ()).is_none() {
                        return;
                    }
                    let neu = baue();
                    if jetzt.is_some_and(|f| f.with_untracked(|f| *f != neu)) {
                        stellen();
                    }
                },
                std::time::Duration::from_millis(LIVE_PAUSE_MS),
            )
            .ok();
            takt.set_value(h);
        });
    }
    let fragen = {
        let stellen = stellen.clone();
        move |ev: leptos::ev::SubmitEvent| {
            ev.prevent_default();
            stellen();
        }
    };
    // Knöpfe, die beim Klick verschwinden, können das Formular nicht mehr absenden; sie
    // zählen diesen Auslöser hoch.
    let neu_fragen = RwSignal::new(0_u32);
    Effect::new(move |vorher: Option<u32>| {
        let n = neu_fragen.get();
        if vorher.is_some_and(|v| v != n) {
            stellen();
        }
        n
    });
    wahl_umsetzen(erkunden, wahlen, vom_punkt, baue.clone(), navigate.clone());
    let baue_nachweis = baue.clone();
    erkunden_umsetzen(erkunden, zeilen, baue, navigate);

    // Ein Vorschlag, den die Antwort übernehmen lässt: freie Größen setzen, neu fragen;
    // der Vorschlag verschwindet mit der Suche aus der Adresse.
    if let Some(b) = bestes {
        Effect::new(move |_| {
            let Some(werte) = b.uebernehmen.get() else {
                return;
            };
            b.uebernehmen.set(None);
            for (g, x) in &werte {
                setze_wert(zeilen, g, *x);
            }
            neu_fragen.update(|n| *n += 1);
        });
    }
    // Aufnehmen als gesucht; steht die Größe schon in der Frage, wird sie gesucht.
    let hinzufuegen = move |info: GroesseInfo| {
        let schon = zeilen.with_untracked(|z| {
            z.iter()
                .find(|zeile| zeile.info.name == info.name)
                .map(|zeile| zeile.wahl.clone())
        });
        match schon {
            Some(wahl) => wahl.set(Wahl::Gesucht),
            None => zeilen.update(|z| z.push(Zeile::neu(info, &Rolle::Gesucht))),
        }
    };
    // Gestalt der Frage ohne Werte und Nachweise: Ändert sie sich, wird neu nach
    // passenden Nachweisen gefragt.
    let gestalt = Memo::new(move |_| {
        let mut g: Vec<(String, bool)> = zeilen.with(|z| {
            z.iter()
                .filter_map(|zeile| match zeile.wahl.get() {
                    Wahl::Bekannt | Wahl::Bereich => Some((zeile.info.name.to_string(), true)),
                    Wahl::Gesucht => Some((zeile.info.name.to_string(), false)),
                    Wahl::Frei => None,
                })
                .collect()
        });
        g.sort();
        (
            g,
            zusatz.with(|z| z.iter().map(|x| x.text.clone()).collect::<Vec<_>>()),
            zusatzgroessen.get(),
        )
    });
    // Nur die Eingänge des Punkts werden bekannt; was aus ihnen folgt, bleibt Startwert
    // (der Punkt wird Startpunkt), sonst wäre die Frage sofort überbestimmt. Eine gesuchte
    // Größe bleibt gesucht.
    let punkt_uebernehmen = move |punkt: PunktInfo| {
        zeilen.update(|z| {
            for pw in punkt.werte.iter().filter(|pw| !pw.folge) {
                let text = format!("{}", pw.wert);
                if let Some(zeile) = z.iter().find(|zeile| zeile.info.name == pw.groesse.name) {
                    let wahl = zeile.wahl.get_untracked();
                    if wahl == Wahl::Frei {
                        zeile.wahl.set(Wahl::Bekannt);
                    }
                    if wahl != Wahl::Gesucht {
                        zeile.wert.set(text);
                    }
                } else {
                    z.push(Zeile::neu(pw.groesse.clone(), &Rolle::Bekannt(text)));
                }
            }
        });
        wahlen.update(|w| {
            for x in &punkt.wahlen {
                crate::diskret::setze_wahl(w, x.clone());
            }
        });
        start.set(Some(punkt.name.clone()));
    };
    // Aus dem Gitter: ein Punkt als Start der Frage. Die Punkte kommen frisch vom Server,
    // denn das Gitter hat sie womöglich eben geändert.
    if let Some(ps) = use_context::<crate::gitter::PunktStart>() {
        let modell = modell.clone();
        let wahlen_vorrang = StoredValue::new(Vec::<protokoll::Wahl>::new());
        // Das Gitter schreibt den Punkt als `uebernehmen=Name` in die Adresse: Der Wechsel
        // aus Bauen baut die Werkbank neu, ein Signal überlebte ihn nicht.
        {
            let modell_q = modell.clone();
            let abfrage = use_query_map();
            let navigate = use_navigate();
            let ort = leptos_router::hooks::use_location();
            Effect::new(move |_| {
                let Some(name) = abfrage.with(|q| {
                    q.get_str(crate::gitter::UEBERNEHMEN_SCHLUESSEL)
                        .map(ToOwned::to_owned)
                }) else {
                    return;
                };
                let mut q = abfrage.get_untracked();
                // Wahlen der Adresse (etwa eine Katalogzeile aus dem Gitter) gehen vor die
                // Wahlen des Punkts.
                let vorrang = api::frage_aus(&modell_q, &q).wahlen;
                let _ = wahlen_vorrang.try_set_value(vorrang);
                q.remove(crate::gitter::UEBERNEHMEN_SCHLUESSEL);
                navigate(
                    &format!("{}{}", ort.pathname.get_untracked(), q.to_query_string()),
                    NavigateOptions {
                        replace: true,
                        scroll: false,
                        ..NavigateOptions::default()
                    },
                );
                ps.0.set(Some(protokoll::PunktName::neu(&name)));
            });
        }
        Effect::new(move |_| {
            let Some(name) = ps.0.get() else {
                return;
            };
            ps.0.set(None);
            let modell = modell.clone();
            leptos::task::spawn_local(async move {
                let Ok(Ok(liste)) = api::punkte_holen(modell).await else {
                    return;
                };
                let p = liste.eintraege().iter().find(|x| x.name == name).cloned();
                let _ = punkte.try_set_value(liste);
                if let Some(p) = p {
                    punkt_uebernehmen(p);
                    let vorrang = wahlen_vorrang.try_get_value().unwrap_or_default();
                    let _ = wahlen_vorrang.try_set_value(Vec::new());
                    if !vorrang.is_empty() {
                        wahlen.update(|w| {
                            for x in vorrang {
                                crate::diskret::setze_wahl(w, x);
                            }
                        });
                    }
                }
            });
        });
    }
    // Der Finder nimmt eine Größe als gesucht auf.
    if let Some(f) = use_context::<crate::finder::FinderGesucht>() {
        Effect::new(move |_| {
            let Some(info) = f.0.get() else {
                return;
            };
            f.0.set(None);
            hinzufuegen(info);
        });
    }
    // Größen ohne Wirkung auf Bitte aus der Antwort aus der Frage nehmen.
    if let Some(anfrage) = use_context::<crate::teile::EntfernAnfrage>() {
        Effect::new(move |_| {
            let Some(namen) = anfrage.0.get() else {
                return;
            };
            anfrage.0.set(None);
            zeilen.update(|z| z.retain(|zeile| !namen.contains(&zeile.info.name)));
        });
    }
    // Größen, die eine unbestimmte Frage festlegen würden: als bekannt aufnehmen, mit dem
    // Wert aus dem Startpunkt (sonst aus dem ersten Punkt, der sie nennt, sonst leer).
    if let Some(anfrage) = use_context::<crate::teile::GroessenAnfrage>() {
        Effect::new(move |_| {
            let Some(infos) = anfrage.0.get() else {
                return;
            };
            anfrage.0.set(None);
            let s = start.get_untracked();
            let wert_aus_punkt = |name: &GroesseName| {
                punkte.with_value(|p| {
                    let mut liste: Vec<&PunktInfo> = p.eintraege().iter().collect();
                    liste.sort_by_key(|x| Some(&x.name) != s.as_ref());
                    liste.into_iter().find_map(|x| {
                        x.werte
                            .iter()
                            .find(|w| &w.groesse.name == name)
                            .map(|w| format!("{}", w.wert))
                    })
                })
            };
            // Das erste Feld ohne Wert bekommt den Fokus, damit man gleich tippen kann.
            let mut ohne_wert = None;
            zeilen.update(|z| {
                for info in infos {
                    let wert = wert_aus_punkt(&info.name).unwrap_or_default();
                    if wert.is_empty() && ohne_wert.is_none() {
                        ohne_wert = Some(info.name.clone());
                    }
                    if let Some(zeile) = z.iter().find(|zeile| zeile.info.name == info.name) {
                        zeile.wahl.set(Wahl::Bekannt);
                        if !wert.is_empty() {
                            zeile.wert.set(wert);
                        }
                    } else {
                        z.push(Zeile::neu(info, &Rolle::Bekannt(wert)));
                    }
                }
            });
            if let Some(name) = ohne_wert {
                fokus_auf_wert(&name);
            }
        });
    }
    // Ein Wert aus der Karte im Bild: die Größe wird bekannt mit diesem Wert.
    if let Some(anfrage) = use_context::<crate::teile::WertAnfrage>() {
        Effect::new(move |_| {
            let Some((info, wert)) = anfrage.0.get() else {
                return;
            };
            anfrage.0.set(None);
            let schon = zeilen.with_untracked(|z| {
                z.iter()
                    .find(|zeile| zeile.info.name == info.name)
                    .map(|zeile| (zeile.wahl.clone(), zeile.wert.clone()))
            });
            match schon {
                Some((wahl, w)) => {
                    wahl.set(Wahl::Bekannt);
                    w.set(wert);
                }
                None => zeilen.update(|z| z.push(Zeile::neu(info, &Rolle::Bekannt(wert)))),
            }
        });
    }
    // Optimieren aus der Karte im Bild: Haken setzen; die Größe steht dazu als bekannt in
    // der Frage (ihr Wert ist der Start), und ohne Ziel klappt die Optimierung auf.
    if let Some(optimierte) = use_context::<crate::teile::Optimierte>() {
        Effect::new(move |_| {
            let namen: Vec<GroesseName> =
                variiert.with(|v| v.iter().map(|o| o.groesse.clone()).collect());
            let _ = optimierte.0.try_set(namen);
        });
    }
    // Aus der Karte im Bild: die Größe über ihren Bereich (aufnehmen, wenn sie fehlt).
    if let Some(anfrage) = use_context::<crate::teile::UeberBereichAnfrage>() {
        Effect::new(move |_| {
            let Some(info) = anfrage.0.get() else {
                return;
            };
            anfrage.0.set(None);
            let da = zeilen
                .with_untracked(|z| z.iter().find(|zeile| zeile.info.name == info.name).cloned());
            let zeile = da.unwrap_or_else(|| {
                let neu = Zeile::neu(info.clone(), &Rolle::Bekannt(String::new()));
                zeilen.update(|z| z.push(neu.clone()));
                neu
            });
            zeile.spanne_vorbelegen();
            zeile.wahl.set(Wahl::Bereich);
        });
    }
    if let Some(anfrage) = use_context::<crate::teile::OptimierAnfrage>() {
        Effect::new(move |_| {
            let Some(info) = anfrage.0.get() else {
                return;
            };
            anfrage.0.set(None);
            let da = zeilen.with_untracked(|z| z.iter().any(|zeile| zeile.info.name == info.name));
            if !da && let Some(g) = use_context::<crate::teile::GroessenAnfrage>() {
                g.0.set(Some(vec![info.clone()]));
            }
            let name = info.name.clone();
            if !variiert.with_untracked(|v| v.iter().any(|o| o.groesse == name)) {
                variiert.update(|v| {
                    v.push(crate::bestes::OptZeile::neu(
                        &protokoll::Optimiert::ohne_bereich(name.clone()),
                        info.bereich,
                    ));
                });
            }
            if ziel.with_untracked(Option::is_none) {
                zeige_optimierung();
            }
        });
    }
    // Ein Punkt, um den die Antwort bittet (fehlender Bezug einer Stärke): als Startpunkt und
    // damit als Bezug nehmen und neu fragen. Die eingegebenen Werte bleiben.
    if let Some(anfrage) = use_context::<crate::teile::PunktAnfrage>() {
        Effect::new(move |_| {
            let Some(name) = anfrage.0.get() else {
                return;
            };
            anfrage.0.set(None);
            start.set(Some(name));
            neu_fragen.update(|n| *n += 1);
        });
    }

    let gelistet = Signal::derive(move || {
        zeilen.with(|z| {
            z.iter()
                .map(|zeile| zeile.info.name.clone())
                .collect::<Vec<_>>()
        })
    });

    let infos_mit = move |wahl: Wahl| {
        Signal::derive(move || {
            zeilen.with(|z| {
                z.iter()
                    .filter(|zeile| zeile.wahl.get() == wahl)
                    .map(|zeile| zeile.info.clone())
                    .collect::<Vec<_>>()
            })
        })
    };
    let gesuchte = infos_mit(Wahl::Gesucht);
    let bekannte = infos_mit(Wahl::Bekannt);
    // Punkte als Auslegungsfall: nur ihre bekannten, nicht optimierten Größen.
    let als_auslegungsfaelle = Signal::derive(move || {
        punkte.with_value(|p| {
            p.eintraege()
                .iter()
                .map(|punkt| Auslegungsfall {
                    name: punkt.name.to_string(),
                    werte: punkt
                        .werte
                        .iter()
                        .filter(|pw| {
                            variiert.with(|v| !v.iter().any(|o| o.groesse == pw.groesse.name))
                                && zeilen.with(|z| {
                                    z.iter().any(|zeile| {
                                        zeile.info.name == pw.groesse.name
                                            && zeile.wahl.get() == Wahl::Bekannt
                                    })
                                })
                        })
                        .map(|pw| (pw.groesse.name.clone(), format!("{}", pw.wert)))
                        .collect(),
                })
                .collect::<Vec<_>>()
        })
    });

    let suchtext = RwSignal::new(String::new());
    let teile = (!stand.teile.is_empty()).then(|| {
        view! {
            <details class="frage-abschnitt">
                <summary>{t!("Teile", "Parts")}</summary>
                <TeileUebersicht teile=stand.teile.clone() waehle=move |p: TeilPfad| suchtext.set(format!("{p}."))/>
            </details>
        }
    });
    let punkte_zahl = punkte.with_value(|p| p.eintraege().len());
    let nachweise_zahl = move || {
        nachweise.with(Vec::len)
            + zusatz.with(|z| z.iter().filter(|x| x.nachweis().is_some()).count())
    };

    // Gesuchte und freie zuerst: das, wonach man fragt, steht oben.
    let gesuchte_zeilen = move || {
        zeilen
            .get()
            .into_iter()
            .filter(|z| !z.wahl.get().ist_bekannt())
            .collect::<Vec<_>>()
    };
    // Aus der Tabelle entfernte Zeilen mit ihrem Platz, die jüngste zuletzt: Strg+Z (oder
    // der Knopf unter der Tabelle) holt sie mit Rolle und Wert zurück.
    let entfernt: RwSignal<Vec<(usize, Zeile)>> = RwSignal::new(Vec::new());
    let entferne = move |name: GroesseName| {
        let weg = zeilen
            .try_update(|z| {
                let i = z.iter().position(|zeile| zeile.info.name == name)?;
                Some((i, z.remove(i)))
            })
            .flatten();
        if let Some(weg) = weg {
            entfernt.update(|e| e.push(weg));
        }
    };
    let zurueckholen = move || {
        let Some((i, zeile)) = entfernt.try_update(Vec::pop).flatten() else {
            return false;
        };
        zeilen.update(|z| {
            if !z.iter().any(|x| x.info.name == zeile.info.name) {
                z.insert(i.min(z.len()), zeile);
            }
        });
        true
    };
    // Nach dem ×-Knopf steht der Fokus auf dem Dokument (der Knopf ist weg): Strg+Z gilt dann
    // der Tabelle, ebenso mit dem Fokus in der Frage außerhalb eines Eingabefelds.
    Effect::new(move |_| {
        let h = window_event_listener(leptos::ev::keydown, move |ev| {
            use web_sys::wasm_bindgen::JsCast as _;
            if ev.default_prevented()
                || !(ev.ctrl_key() || ev.meta_key())
                || ev.shift_key()
                || !ev.key().eq_ignore_ascii_case("z")
                || crate::zeichnen::in_eingabe(&ev)
                || entfernt.try_with_untracked(Vec::is_empty).unwrap_or(true)
            {
                return;
            }
            let hier = ev
                .target()
                .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                .is_none_or(|e| {
                    e.tag_name() == "BODY"
                        || e.tag_name() == "HTML"
                        || e.closest("form.frage").ok().flatten().is_some()
                });
            if hier && zurueckholen() {
                ev.prevent_default();
            }
        });
        on_cleanup(move || h.remove());
    });
    let antwortstand_hier = use_context::<crate::werkzeuge::Antwortstand>();
    let bereit_unbestimmt = RwSignal::new(false);
    Effect::new(move |_| {
        let _ = bereit_unbestimmt.try_set(true);
    });
    let bekannte_zeilen = move || {
        zeilen
            .get()
            .into_iter()
            .filter(|z| z.wahl.get().ist_bekannt())
            .collect::<Vec<_>>()
    };
    // Gruppen nach Teil wie im Punkte-Gitter (Teile als Bündel): erst die oberste Ebene,
    // dann je Teil, zuklappbar, mit einer Rolle für das ganze Teil im Kopf.
    let mit_teilen = !stand.teile.is_empty();
    let teile_flach = StoredValue::new(teile_flach(&stand.teile));
    let zu = RwSignal::new(Vec::<String>::new());
    let gruppen = Memo::new(move |_| {
        let mut liste = vec![String::new()];
        teile_flach.with_value(|t| {
            for (pfad, _) in t {
                // Oberste Teile stehen immer da (zum Füllen mit „wie Punkt“), tiefere nur mit
                // Zeilen.
                let da =
                    zeilen.with(|z| z.iter().any(|x| gruppe_von(x.info.name.als_str()) == *pfad));
                if da || !pfad.contains(protokoll::PFAD_TRENNER) {
                    liste.push(pfad.clone());
                }
            }
        });
        zeilen.with(|z| {
            for x in z {
                let g = gruppe_von(x.info.name.als_str());
                if !liste.contains(&g) {
                    liste.push(g);
                }
            }
        });
        liste
    });
    let gruppenstand = Gruppenstand {
        modell: StoredValue::new(modell.clone()),
        zeilen,
        nachweise,
        wahlen,
        start,
        punkte,
        teile: teile_flach,
        zu,
    };
    view! {
        <form on:submit=fragen class="frage">
            <GroessenSuche modell=modell.clone() gelistet waehle=hinzufuegen text=suchtext/>
            // Was einer unbestimmten Frage fehlt, steht als Knöpfe dort, wo man es behebt.
            {move || fehler.get().and_then(|f| crate::teile::fehlt_knoepfe(&f)).map(|k| view! { <div class="fehlt-hier">{k}</div> })}
            // Gesuchte, die unbestimmt bleiben, während die übrigen beantwortet sind.
            {move || {
                // Beim Neuaufbau nach einem Befehl kann der Bereich schon weg sein.
                if !bereit_unbestimmt.try_get().unwrap_or(false)
                    || fehler.try_with(Option::is_some).unwrap_or(true)
                {
                    return None;
                }
                let fehlt = antwortstand_hier?
                    .antwort
                    .try_with(|a| a.as_ref().map(|a| a.unbestimmt.clone()))??;
                crate::teile::fehlt_liste(&fehlt, false)
                    .map(|k| view! { <div class="fehlt-hier unbestimmt-hier">{k}</div> })
            }}
            <table class="gewaehlt">
                <thead>
                    <tr>
                        <th>{t!("Größe", "Quantity")}</th>
                        <th>{t!("Rolle", "Role")}</th>
                        <th>{t!("Wert", "Value")}</th>
                        <th></th>
                    </tr>
                </thead>
                <For each=move || gruppen.get() key=|g| g.clone() let(g)>
                    {
                        let g_kopf = g.clone();
                        let g_zu = g.clone();
                        let g_ges = g.clone();
                        let g_bek = g.clone();
                        let ges_hier = move || gesuchte_zeilen().into_iter().filter(|z| gruppe_von(z.info.name.als_str()) == g_ges).collect::<Vec<_>>();
                        let bek_hier = move || bekannte_zeilen().into_iter().filter(|z| gruppe_von(z.info.name.als_str()) == g_bek).collect::<Vec<_>>();
                        view! {
                            <tbody class="teilgruppe" data-gruppe=g.clone() class:zu=move || zu.with(|z| z.contains(&g_zu))>
                                {mit_teilen.then(|| teilgruppe_kopf(&g_kopf, gruppenstand))}
                                <For
                                    each=ges_hier
                                    key=|z| z.info.name.clone()
                                    let(zeile)
                                >
                                    <GroessenZeile
                                        zeile=zeile.clone()
                                        fehler
                                        variiert
                                        ziel
                                        auslegungsfaelle
                                        punkte
                                        entfernen=entferne
                                        uebernehmen=move |text: String| zusatz_hinzu(zusatz, &text)
                                    />
                                </For>
                                <For
                                    each=bek_hier
                                    key=|z| z.info.name.clone()
                                    let(zeile)
                                >
                                    <GroessenZeile
                                        zeile=zeile.clone()
                                        fehler
                                        variiert
                                        ziel
                                        auslegungsfaelle
                                        punkte
                                        entfernen=entferne
                                        uebernehmen=move |text: String| zusatz_hinzu(zusatz, &text)
                                    />
                                </For>
                            </tbody>
                        }
                    }
                </For>
            </table>
            {move || {
                entfernt
                    .with(|e| e.last().map(|(_, z)| z.info.name.clone()))
                    .map(|n| view! {
                        <p class="entfernt-hinweis rest" role="status">
                            {t!(format!("{n} entfernt. "), format!("{n} removed. "))}
                            <button type="button" data-zurueckholen on:click=move |_| {
                                zurueckholen();
                            }>{t!("zurückholen (Strg+Z)", "bring back (Ctrl+Z)")}</button>
                        </p>
                    })
            }}
            {move || zeilen.with(Vec::is_empty).then(|| view! {
                <p class="rest">{t!("Noch keine Größe in der Frage. Oben suchen und aufnehmen: was du wissen willst als gesucht, was feststeht als bekannt mit Wert.", "No quantity in the question yet. Search above and add: what you want to know as sought, what is fixed as known with a value.")}</p>
            })}
            <details class="frage-abschnitt" open={punkte_zahl > 0}>
                <summary>{t!("Punkte ", "Points ")} <span class="rest">{format!("({punkte_zahl})")}</span></summary>
                <div class="punkte">
                    {punkte.with_value(|p| {
                        let gezeigt = p.eintraege().len();
                        let gesamt = p.gesamt();
                        let knoepfe = p
                            .eintraege()
                            .iter()
                            .cloned()
                            .map(|punkt| {
                                let titel = t!(format!("Punkt übernehmen: {}", punkt.name), format!("Take over point: {}", punkt.name));
                                view! {
                                    <button type="button" on:click=move |_| punkt_uebernehmen(punkt.clone())>{titel}</button>
                                }
                            })
                            .collect_view();
                        view! { {knoepfe} <Rest gezeigt gesamt/> }
                    })}
                    <span class="start">
                        {move || match start.get() {
                            Some(p) => t!(format!("Startwerte aus Punkt {p}"), format!("Start values from point {p}")),
                            None => t!("Startwerte wählt der Kern (Bereichsmitte, sonst 1)", "The core picks start values (middle of range, else 1)").to_owned(),
                        }}
                    </span>
                    {move || {
                        let p = start.get()?;
                        let punkt = punkte.with_value(|l| l.eintraege().iter().find(|x| x.name == p).cloned())?;
                        abweichend(&punkt, zeilen, wahlen).then(|| {
                            let titel = t!(format!("zurück zu Punkt {p}"), format!("back to point {p}"));
                            view! {
                                <span class="abweichend">{t!(format!("abweichend von Punkt {p}"), format!("differs from point {p}"))}</span>
                                <button type="button" on:click=move |_| {
                                    punkt_uebernehmen(punkt.clone());
                                    neu_fragen.update(|n| *n += 1);
                                }>{titel}</button>
                            }
                        })
                    }}
                    {move || start.get().map(|_| view! {
                        <button type="button" on:click=move |_| start.set(None)>{t!("ohne Startpunkt", "without start point")}</button>
                    })}
                </div>
            </details>
            {(!stand.auswahlen.is_empty()).then(|| view! {
                <details class="frage-abschnitt" open>
                    <summary>{t!("Diskrete Wahlen", "Discrete picks")}</summary>
                    <crate::diskret::WahlZeilen auswahlen=stand.auswahlen.clone() wahlen vom_punkt/>
                </details>
            })}
            <details class="frage-abschnitt" open>
                <summary>{t!("Nachweise ", "Checks ")} <span class="rest">{move || format!("({})", nachweise_zahl())}</span></summary>
                <NachweisWahl modell=modell.clone() nachweise fehler gestalt frage_jetzt=Callback::new(move |()| baue_nachweis())/>
            </details>
            <details
                class="frage-abschnitt"
                open=move || zusatz.with_untracked(|z| !z.is_empty()) || zusatzgroessen.with_untracked(|z| !z.is_empty())
            >
                <summary>{t!("Zusatzblöcke und Zusatzgrößen", "Extra blocks and extra quantities")}</summary>
                <ZusatzWahl zusatz fehler/>
                <crate::bestes::ZusatzgroessenWahl
                    zusatzgroessen
                    anlegen=move |info: GroesseInfo| zeilen.update(|z| {
                        if !z.iter().any(|zeile| zeile.info.name == info.name) {
                            z.push(Zeile::neu(info, &Rolle::Gesucht));
                        }
                    })
                    entfernen=move |name: GroesseName| zeilen.update(|z| z.retain(|zeile| zeile.info.name != name))
                />
            </details>
            <details class="frage-abschnitt" data-abschnitt="optimierung" open=move || ziel.with_untracked(Option::is_some)>
                <summary>{t!("Optimierung", "Optimisation")}</summary>
                <crate::bestes::SuchEingabe
                    ziel
                    gesuchte
                    bekannte
                    variiert
                    auslegungsfaelle
                    punkte=als_auslegungsfaelle
                    suchen=Callback::new(suchen)
                    ueber_bereich=Signal::derive(move || {
                        zeilen.with(|z| z.iter().any(|zeile| zeile.wahl.get() == Wahl::Bereich))
                    })
                />
            </details>
            {teile}
            <p class="weitere-wege rest">
                {t!("Werte aus Messungen? ", "Values from measurements? ")}
                <a href=format!("{}/abgleich", crate::werkbank::modell_pfad(&modell))>{t!("Abgleich mit einer Datenreihe", "Fit to a data series")}</a>
            </p>
        </form>
    }
}

/// Die Gruppe einer Größe in der Frage: der Pfad des Teils davor, leer für die oberste Ebene.
fn gruppe_von(name: &str) -> String {
    name.rsplit_once(protokoll::PFAD_TRENNER)
        .map_or_else(String::new, |(g, _)| g.to_owned())
}

/// Die Teile als Liste (Pfad, Baustein), Eltern vor Kindern.
fn teile_flach(teile: &[TeilInfo]) -> Vec<(String, String)> {
    let mut liste = Vec::new();
    for t in teile {
        liste.push((t.pfad.to_string(), t.baustein.clone()));
        liste.extend(teile_flach(&t.kinder));
    }
    liste
}

/// Was der Kopf einer Teilgruppe der Frage braucht.
#[derive(Clone, Copy)]
struct Gruppenstand {
    modell: StoredValue<ModellName>,
    zeilen: RwSignal<Vec<Zeile>>,
    nachweise: RwSignal<Vec<BlockInfo>>,
    wahlen: RwSignal<Vec<protokoll::Wahl>>,
    start: RwSignal<Option<protokoll::PunktName>>,
    punkte: StoredValue<protokoll::Liste<PunktInfo>>,
    teile: StoredValue<Vec<(String, String)>>,
    zu: RwSignal<Vec<String>>,
}

impl Gruppenstand {
    /// Setzt eine Größe in der Frage (aufnehmen, wenn sie fehlt).
    fn setze(self, info: &GroesseInfo, wahl: Wahl, wert: Option<String>) {
        let da = self.zeilen.with_untracked(|z| {
            z.iter()
                .find(|x| x.info.name == info.name)
                .map(|x| (x.wahl.clone(), x.wert.clone()))
        });
        if let Some((w, v)) = da {
            w.set(wahl);
            if let Some(t) = wert {
                v.set(t);
            }
        } else {
            let rolle = match wahl {
                Wahl::Gesucht => Rolle::Gesucht,
                Wahl::Frei => Rolle::Frei,
                Wahl::Bekannt | Wahl::Bereich => Rolle::Bekannt(wert.unwrap_or_default()),
            };
            self.zeilen
                .update(|z| z.push(Zeile::neu(info.clone(), &rolle)));
        }
    }

    /// „wie Punkt“: alle Eingänge des Teils bekannt mit den Werten des Punkts, dazu seine
    /// Wahlen im Teil.
    fn wie_punkt(self, gruppe: &str, punkt: &str) {
        let Some(p) = self.punkte.with_value(|l| {
            l.eintraege()
                .iter()
                .find(|x| x.name.als_str() == punkt)
                .cloned()
        }) else {
            return;
        };
        for pw in p
            .werte
            .iter()
            .filter(|pw| !pw.folge && gruppe_von(pw.groesse.name.als_str()) == gruppe)
        {
            self.setze(&pw.groesse, Wahl::Bekannt, Some(format!("{}", pw.wert)));
        }
        self.wahlen.update(|w| {
            for x in p
                .wahlen
                .iter()
                .filter(|x| gruppe_von(x.auswahl.als_str()) == gruppe)
            {
                crate::diskret::setze_wahl(w, x.clone());
            }
        });
        if self.start.get_untracked().is_none() {
            self.start.set(Some(p.name.clone()));
        }
    }

    /// Das Formular des Teils am Startpunkt der Frage (Größen mit Art und Werten), dann `tu`.
    fn mit_form(self, gruppe: String, tu: impl FnOnce(protokoll::Teilform) + 'static) {
        let Ok(datei) =
            protokoll::DateiPfad::neu(&format!("{}{}", self.modell.get_value(), protokoll::ENDUNG))
        else {
            return;
        };
        let punkt = self.start.get_untracked();
        leptos::task::spawn_local(async move {
            if let Ok(Ok(f)) = api::teilform_holen(protokoll::TeilformAnfrage {
                datei,
                teil: gruppe,
                punkt,
            })
            .await
            {
                tu(f);
            }
        });
    }

    /// „wählbar gesucht“: alle `design`-Größen des Teils gesucht, die übrigen Eingaben
    /// bekannt mit den Werten des Startpunkts.
    fn waehlbar_gesucht(self, gruppe: String) {
        self.mit_form(gruppe, move |f| {
            for e in &f.eingaben {
                if e.info.art == Art::Waehlbar {
                    self.setze(&e.info, Wahl::Gesucht, None);
                } else if let Some(t) = e.text.as_ref().filter(|_| !e.folge) {
                    self.setze(&e.info, Wahl::Bekannt, Some(t.clone()));
                }
            }
        });
    }

    /// „wie sN“: Rollen und Werte der Zeilen des anderen Teils, unter demselben Namen hier.
    fn wie_teil(self, gruppe: String, von: &str) {
        let vorne_von = format!("{von}{}", protokoll::PFAD_TRENNER);
        let muster: Vec<(String, Wahl, String, String, String)> = self.zeilen.with_untracked(|z| {
            z.iter()
                .filter_map(|x| {
                    let innen = x.info.name.als_str().strip_prefix(&vorne_von)?;
                    (!innen.contains(protokoll::PFAD_TRENNER)).then(|| {
                        (
                            innen.to_owned(),
                            x.wahl.get_untracked(),
                            x.wert.get_untracked(),
                            x.von.get_untracked(),
                            x.bis.get_untracked(),
                        )
                    })
                })
                .collect()
        });
        if muster.is_empty() {
            return;
        }
        self.mit_form(gruppe, move |f| {
            for (innen, wahl, wert, von, bis) in muster {
                let Some(info) = f
                    .eingaben
                    .iter()
                    .chain(&f.ergebnisse)
                    .find(|e| e.innen == innen)
                    .map(|e| e.info.clone())
                else {
                    continue;
                };
                self.setze(&info, wahl, Some(wert));
                if wahl == Wahl::Bereich
                    && let Some(z) = self
                        .zeilen
                        .with_untracked(|z| z.iter().find(|x| x.info.name == info.name).cloned())
                {
                    z.von.set(von);
                    z.bis.set(bis);
                }
            }
        });
    }
}

/// Der Kopf einer Gruppe der Frage: Titel, Zusammenfassung und (bei einem Teil) die Rolle
/// für das ganze Teil.
#[expect(
    clippy::too_many_lines,
    reason = "Titel, Zusammenfassung und Rollenwahl teilen die Gruppe"
)]
fn teilgruppe_kopf(gruppe: &str, st: Gruppenstand) -> AnyView {
    let gruppe = gruppe.to_owned();
    let baustein = st
        .teile
        .with_value(|t| t.iter().find(|(p, _)| *p == gruppe).map(|(_, b)| b.clone()));
    let titel = if gruppe.is_empty() {
        t!("Oberste Ebene", "Top level").to_owned()
    } else {
        match &baustein {
            Some(b) => t!(
                format!("Teil {gruppe} : {b}"),
                format!("Part {gruppe} : {b}")
            ),
            None => t!(format!("Teil {gruppe}"), format!("Part {gruppe}")),
        }
    };
    let g_zahl = gruppe.clone();
    let zusammenfassung = move || {
        let (bekannt, gesucht) = st.zeilen.with(|z| {
            z.iter()
                .filter(|x| gruppe_von(x.info.name.als_str()) == g_zahl)
                .fold((0, 0), |(b, g), x| match x.wahl.get() {
                    Wahl::Bekannt | Wahl::Bereich => (b + 1, g),
                    Wahl::Gesucht => (b, g + 1),
                    Wahl::Frei => (b, g),
                })
        });
        let vorne = format!("{g_zahl}{}", protokoll::PFAD_TRENNER);
        let nachweise = st.nachweise.with(|n| {
            n.iter()
                .filter(|b| g_zahl.is_empty() || b.name.name().als_str().starts_with(&vorne))
                .filter(|b| {
                    !g_zahl.is_empty() || !b.name.name().als_str().contains(protokoll::PFAD_TRENNER)
                })
                .count()
        });
        let mut teile = Vec::new();
        if bekannt > 0 {
            teile.push(t!(format!("{bekannt} bekannt"), format!("{bekannt} known")));
        }
        if gesucht > 0 {
            teile.push(t!(
                format!("{gesucht} gesucht"),
                format!("{gesucht} sought")
            ));
        }
        if nachweise > 0 {
            teile.push(if nachweise == 1 {
                t!("1 Nachweis", "1 check").to_owned()
            } else {
                t!(
                    format!("{nachweise} Nachweise"),
                    format!("{nachweise} checks")
                )
            });
        }
        if teile.is_empty() {
            t!("noch nicht in der Frage", "not in the question yet").to_owned()
        } else {
            teile.join(" · ")
        }
    };
    let g_klick = gruppe.clone();
    let umklappen = move |_| {
        st.zu.update(|z| {
            if let Some(i) = z.iter().position(|x| *x == g_klick) {
                z.remove(i);
            } else {
                z.push(g_klick.clone());
            }
        });
    };
    let g_pfeil = gruppe.clone();
    let rolle = {
        let punkte: Vec<String> = st
            .punkte
            .with_value(|l| l.eintraege().iter().map(|p| p.name.to_string()).collect());
        let geschwister: Vec<String> = st.teile.with_value(|t| {
            t.iter()
                .filter(|(p, b)| *p != gruppe && Some(b) == baustein.as_ref())
                .map(|(p, _)| p.clone())
                .collect()
        });
        let wie_punkt = punkte
            .into_iter()
            .map(|p| {
                let wert = format!("punkt:{p}");
                view! { <option value=wert>{t!(format!("wie Punkt {p}"), format!("as point {p}"))}</option> }
            })
            .collect_view();
        let wie_teil = geschwister
            .into_iter()
            .map(|g| {
                let wert = format!("teil:{g}");
                view! { <option value=wert>{t!(format!("wie {g}"), format!("as {g}"))}</option> }
            })
            .collect_view();
        let g = gruppe.clone();
        view! {
            <select class="teilrolle" data-teilrolle=gruppe.clone()
                title=t!("Eine Rolle für das ganze Teil; gespeichert wird Größe für Größe.", "One role for the whole part; it is stored quantity by quantity.")
                on:change=move |ev| {
                    use web_sys::wasm_bindgen::JsCast as _;
                    let wert = event_target_value(&ev);
                    if let Some(p) = wert.strip_prefix("punkt:") {
                        st.wie_punkt(&g, p);
                    } else if wert == "waehlbar" {
                        st.waehlbar_gesucht(g.clone());
                    } else if let Some(v) = wert.strip_prefix("teil:") {
                        st.wie_teil(g.clone(), v);
                    }
                    // Zurück auf „Rolle …“: Die Wahl ist eine Handlung, kein Zustand.
                    if let Some(s) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlSelectElement>().ok()) {
                        s.set_value("");
                    }
                }>
                <option value="" selected>{if gruppe.is_empty() { t!("Rolle für die Ebene …", "Role for the level …") } else { t!("Rolle für das Teil …", "Role for the part …") }}</option>
                {wie_punkt}
                {(!gruppe.is_empty()).then(|| view! { <option value="waehlbar">{t!("wählbar gesucht", "design sought")}</option> })}
                {wie_teil}
            </select>
        }
    };
    view! {
        <tr class="teilgruppe-kopf">
            <th colspan="4">
                <button type="button" class="teilgruppe-umklappen" data-gruppe-umklappen=gruppe.clone() on:click=umklappen
                    title=t!("Gruppe zu- oder aufklappen", "Collapse or expand the group")>
                    {move || if st.zu.with(|z| z.contains(&g_pfeil)) { "▸" } else { "▾" }}
                    " " <span class="teilgruppe-titel">{titel}</span>
                </button>
                " " <span class="rest teilgruppe-summe">{zusammenfassung}</span>
                {rolle}
            </th>
        </tr>
    }
    .into_any()
}

/// Pause nach der letzten Änderung an der Frage, bis neu gerechnet wird.
const LIVE_PAUSE_MS: u64 = 350;

/// Der Abfrageteil mit dieser Frage statt der bisherigen; alles, was nicht zur Frage gehört,
/// bleibt. Ein laufender Vorschlag verschwindet (er gehört zur alten Frage); mit `suche`
/// steht die Vorgabe der Suche darin und der Vorschlag wird gerechnet.
fn live_abfrage(
    abfrage: &ParamsMap,
    frage: &Frage,
    vorgabe: Option<&Suchvorgabe>,
    suche: bool,
) -> ParamsMap {
    let mut q = abfrage.clone();
    for k in protokoll::FRAGE_SCHLUESSEL {
        q.remove(k);
    }
    q.remove(protokoll::SUCHE_SCHLUESSEL);
    // Ein Wort über die Stelle, an der die Frage steht, gilt nur bis zur nächsten Änderung.
    if abfrage_frage_anders(abfrage, frage) {
        q.remove(crate::unschaerfe::AN_STELLE_SCHLUESSEL);
        q.remove(crate::bereich::DORT_SCHLUESSEL);
    }
    for (k, w) in frage.als_abfrage() {
        q.insert(k, w);
    }
    if let Some(v) = vorgabe {
        for k in [
            protokoll::ZIEL_SCHLUESSEL,
            protokoll::VARIIERT_SCHLUESSEL,
            protokoll::AUSLEGUNGSFALL_SCHLUESSEL,
        ] {
            q.remove(k);
        }
        for (k, w) in v.als_abfrage() {
            q.insert(k, w);
        }
    }
    if suche {
        q.insert(protokoll::SUCHE_SCHLUESSEL, "1".to_owned());
    }
    q
}

/// Ob die Frage eine andere ist als die der Adresse.
fn abfrage_frage_anders(abfrage: &ParamsMap, frage: &Frage) -> bool {
    let paare: Vec<(String, String)> = protokoll::FRAGE_SCHLUESSEL
        .iter()
        .flat_map(|k| {
            abfrage
                .get_all(k)
                .unwrap_or_default()
                .into_iter()
                .map(move |w| ((*k).to_owned(), w))
        })
        .collect();
    let alt = Frage::aus_abfrage(
        frage.modell.clone(),
        paare.iter().map(|(k, w)| (k.as_str(), w.as_str())),
    );
    alt != *frage
}

/// Hängt einen Zusatzblock an, wenn derselbe Text noch fehlt.
fn zusatz_hinzu(zusatz: RwSignal<Vec<ZusatzZeile>>, text: &str) {
    let text = text.trim().to_owned();
    if text.is_empty() {
        return;
    }
    zusatz.update(|z| {
        if !z.iter().any(|zeile| zeile.text == text) {
            z.push(ZusatzZeile::neu(text, false));
        }
    });
}

/// Eine Zeile der Tabelle gewählter Größen. Ist der Wert eine Formel über Größen des
/// Modells, bietet die Zeile an, sie als Zusatzblock zu übernehmen: ein Klick legt den
/// Zusatzblock an, setzt die Größe frei und fragt.
#[component]
fn GroessenZeile(
    zeile: Zeile,
    fehler: Memo<Option<FrageFehler>>,
    variiert: RwSignal<Vec<crate::bestes::OptZeile>>,
    ziel: RwSignal<Option<(GroesseName, Zielrichtung)>>,
    auslegungsfaelle: RwSignal<Vec<Auslegungsfall>>,
    punkte: StoredValue<protokoll::Liste<PunktInfo>>,
    entfernen: impl Fn(GroesseName) + 'static,
    uebernehmen: impl Fn(String) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let name = zeile.info.name.clone();
    let bestes = use_context::<crate::bestes::BestesStand>();
    let markiert = {
        let name = name.clone();
        move || {
            fehler.with(|f| f.as_ref().is_some_and(|f| f.betrifft_groesse(&name)))
                || bestes.is_some_and(|b| {
                    b.fehler.with(|f| {
                        f.as_ref()
                            .and_then(crate::bestes::betroffene_groesse)
                            .is_some_and(|g| *g == name)
                    })
                })
        }
    };
    let optimieren =
        crate::bestes::optimieren_zelle(&zeile.info, zeile.wert.clone(), variiert, ziel);
    let handlungen = {
        let (n_setz, n_weg) = (name.clone(), name.clone());
        let wert = zeile.wert.clone();
        let wertart = zeile.info.wertart;
        let wahl = zeile.wahl.clone();
        crate::bestes::Handlungen {
            vorschlagen: Signal::derive(move || {
                wert.with(|t| protokoll::dezimalpunkt(t).trim().parse::<f64>().ok())
                    .and_then(|x| crate::bestes::bereich_vorschlag(x, wertart))
            }),
            setzen: Callback::new(move |b: protokoll::Bereich| {
                variiert.with_untracked(|v| {
                    if let Some(o) = v.iter().find(|o| o.groesse == n_setz) {
                        o.setze(b);
                    }
                });
            }),
            entfernen: Callback::new(move |()| {
                variiert.update(|v| v.retain(|o| o.groesse != n_weg));
            }),
            gesucht: Callback::new(move |()| wahl.set(Wahl::Gesucht)),
        }
    };
    let satz_bestes = crate::bestes::fehler_an_groesse(name.clone(), handlungen);
    let suchbereich = {
        let name = name.clone();
        Signal::derive(move || {
            variiert.with(|v| {
                v.iter()
                    .find(|o| o.groesse == name)
                    .and_then(crate::bestes::OptZeile::bereich)
            })
        })
    };
    let angebot = {
        let name = name.clone();
        let wahl = zeile.wahl.clone();
        move || {
            let vorschlag = fehler.with(|f| match f {
                Some(FrageFehler::EingabeIstFormel {
                    groesse, zusatz, ..
                }) if *groesse == name => Some(zusatz.clone()),
                _ => None,
            })?;
            let wahl = wahl.clone();
            let titel = t!(
                format!("Als Zusatzblock „{vorschlag}“ übernehmen und {name} frei setzen"),
                format!("Take over as extra block “{vorschlag}” and set {name} free")
            );
            Some(view! {
                <p class="angebot">
                    {t!("Der Wert ist eine Formel. ", "The value is a formula. ")}
                    // Ein Absendeknopf: erst der Klick (Zusatzblock, Rolle), dann die Frage.
                    <button type="submit" title=titel on:click=move |_| {
                        uebernehmen(vorschlag.clone());
                        wahl.set(Wahl::Frei);
                    }>{t!("Als Zusatzblock übernehmen", "Take over as extra block")}</button>
                </p>
            })
        }
    };
    let wahl = zeile.wahl.clone();
    let wert = zeile.wert.clone();
    let feld = format!("wert-{name}");
    let bereich = zeile.info.bereich;
    let wertart = zeile.info.wertart;
    let menge = zeile.info.menge.clone();
    let bereich_angabe = bereich.map(|b| {
        let lesbar = crate::teile::bereich_lesbar(b, &zeile.info.einheit);
        view! { <span class="bereich-angabe" title=t!(format!("Bereich, im Modell: {}", bereich_text(Some(b))), format!("Range, in the model: {}", bereich_text(Some(b))))>{lesbar}</span> }
    });
    // Über einem Bereich: nicht zusammen mit Auslegungsfällen oder der Suche nach dem Besten.
    let bereich_gesperrt = move || {
        if ziel.with(Option::is_some) {
            Some(t!(
                "Über einem Bereich geht nicht zusammen mit der Suche nach dem Besten: die Suche braucht einen festen Wert jeder bekannten Größe.",
                "Over a range does not go together with the search for the best: the search needs a fixed value of every known quantity."
            ))
        } else if auslegungsfaelle.with(|l| !l.is_empty()) {
            Some(t!(
                "Über einem Bereich geht nicht zusammen mit Auslegungsfällen: ein Bereich deckt seine Werte schon selbst ab.",
                "Over a range does not go together with design cases: a range already covers its values itself."
            ))
        } else {
            None
        }
    };
    // Verläufe und Laufgrößen sind nie als Ganzes bekannt.
    let zahl = zeile.info.lauf == protokoll::Laufrolle::Keine;
    let z_felder = zeile.clone();
    let (zeile_wahl, z_bereich) = (zeile.clone(), zeile.clone());
    let wahl_sperre = wahl.clone();
    let (wahl_zeigen, wahl_setzen, wahl_feld) = (wahl.clone(), wahl.clone(), wahl);
    let wahl_haken = wahl_feld.clone();
    let einheit = zeile.info.einheit.clone();
    // Der Name wählt die Größe für die Werkzeuge der Antwort (Strg: dazu); Überfahren hebt
    // sie dort hervor.
    let auswahl = use_context::<crate::auswahl::Auswahl>();
    let (n_gew, n_zeig, n_klick, n_rein) = (name.clone(), name.clone(), name.clone(), name.clone());
    let gewaehlt = move || auswahl.is_some_and(|a| a.hat_groesse(&n_gew));
    let zeigt = move || auswahl.is_some_and(|a| a.zeiger.with(|z| z.as_ref() == Some(&n_zeig)));
    // Eine bekannte Größe, die auf nichts Gesuchtes wirkt, steht blass.
    let antwortstand = use_context::<crate::werkzeuge::Antwortstand>();
    let n_ohne = name.clone();
    let ohne_wirkung = move || {
        antwortstand.is_some_and(|st| {
            st.antwort.with(|a| {
                a.as_ref()
                    .is_some_and(|a| a.ueberzaehlig.nicht_gebraucht.contains(&n_ohne))
            })
        })
    };
    let beschreibung = zeile.info.beschreibung.clone();
    let titel_name = t!(
        format!(
            "{}{} [{}], {}. Klick wählt für die Antwort (Strg: dazu)",
            if beschreibung.is_empty() {
                String::new()
            } else {
                format!("{beschreibung}: ")
            },
            name,
            if einheit.is_empty() {
                "1"
            } else {
                einheit.as_str()
            },
            art(zeile.info.art),
        ),
        format!(
            "{}{} [{}], {}. Click selects for the answer (Ctrl: add)",
            if beschreibung.is_empty() {
                String::new()
            } else {
                format!("{beschreibung}: ")
            },
            name,
            if einheit.is_empty() {
                "1"
            } else {
                einheit.as_str()
            },
            art(zeile.info.art),
        )
    );
    let mit_optimierung = {
        let w = wahl_haken.clone();
        let name = zeile.info.name.clone();
        move || {
            (ziel.with(Option::is_some) || variiert.with(|v| v.iter().any(|o| o.groesse == name)))
                && w.get() == Wahl::Bekannt
        }
    };
    let opt_zeile = {
        let opt = optimieren.clone();
        move || {
            mit_optimierung().then(|| {
                view! {
                    <tr class="zeile-optimierung">
                        <td></td>
                        <td colspan="3" class="optimierung">{opt()}</td>
                    </tr>
                }
            })
        }
    };
    view! {
        <tr class:fehler=markiert class:gewaehlt=gewaehlt class:zeiger=zeigt class:ohne-wirkung=ohne_wirkung>
            <td
                class="groesse-zelle"
                title=titel_name
                on:click=move |ev| {
                    if let Some(a) = auswahl {
                        a.klick_maus(crate::auswahl::Gewaehlt::Groesse(n_klick.clone()), &ev);
                    }
                }
                on:mouseenter=move |_| {
                    if let Some(a) = auswahl {
                        a.zeiger.set(Some(n_rein.clone()));
                    }
                }
                on:mouseleave=move |_| {
                    if let Some(a) = auswahl {
                        a.zeiger.set(None);
                    }
                }
            >
                {(!beschreibung.is_empty()).then(|| view! { <span class="beschr">{beschreibung.clone()}</span> })}
                <span class="zeichen">{mit_pfad(name.als_str(), Some(&zeile.info.herkunft))}</span>
            </td>
            <td>
                <select
                    class="rolle"
                    aria-label=t!(format!("Rolle von {name}"), format!("Role of {name}"))
                    prop:value=move || wahl_zeigen.get().als_text()
                    on:change:target=move |ev| {
                        let neu = Wahl::aus_text(&ev.target().value());
                        if neu == Wahl::Bereich {
                            zeile_wahl.spanne_vorbelegen();
                        }
                        wahl_setzen.set(neu);
                    }
                >
                    <option value="bekannt" prop:disabled=!zahl title=(!zahl).then(|| t!("Ein Verlauf ist nie als Ganzes bekannt: seinen Startwert auf der Karte der Größe im Bild festlegen", "A field is never known as a whole: set its initial value on the quantity's card in the picture"))>{t!("bekannt", "known")}</option>
                    <option
                        value="bereich"
                        prop:disabled=move || !zahl || (bereich_gesperrt().is_some() && wahl_sperre.get() != Wahl::Bereich)
                        title=move || bereich_gesperrt().unwrap_or(t!("bekannt über einer Spanne von … bis …: die Antwort nennt kleinsten und größten Wert und je Nachweis die schlechteste Stelle", "known over a span from … to …: the answer gives the smallest and largest value and the worst point per check"))
                    >{t!("Bereich", "range")}</option>
                    <option value="gesucht">{t!("gesucht", "sought")}</option>
                    <option value="frei">{t!("frei", "free")}</option>
                </select>
            </td>
            <td class="wert-zelle">
                {move || (z_bereich.wahl.get() == Wahl::Bereich).then(|| bereich_felder(&z_felder, bereich_gesperrt))}
                {move || wahl_feld.get().ist_bekannt().then(|| {
                    view! {
                        <span class="wert-reihe">
                            {wertfeld(&feld, &name, &menge, &wert, &einheit)}
                            <span class="einheit">{crate::format::einheit_schoen(&einheit)}</span>
                            {aus_punkt(&aus_punkten(punkte, &name), &wert)}
                        </span>
                        <Schieber name=name.clone() bereich wertart menge=menge.clone() wert=wert.clone() suchbereich/>
                    }
                })}
                {bereich_angabe}
                {angebot}
                {satz_bestes}
            </td>
            <td>
                <button type="button" class="weg" title=t!("aus der Frage nehmen", "remove from the question") on:click={
                    let name = zeile.info.name.clone();
                    move |_| entfernen(name.clone())
                }>"×"</button>
            </td>
        </tr>
        {opt_zeile}
    }
}

/// Felder „von“ und „bis“ einer Größe über einem Bereich; der Wert darunter bleibt der
/// Arbeitswert der übrigen Werkzeuge. Geht der Bereich mit der Frage nicht zusammen, sagt
/// ein Satz warum.
fn bereich_felder(
    zeile: &Zeile,
    gesperrt: impl Fn() -> Option<&'static str> + Copy + Send + Sync + 'static,
) -> AnyView {
    let name = zeile.info.name.clone();
    let (v_lesen, v_schreiben) = (zeile.von.clone(), zeile.von.clone());
    let (b_lesen, b_schreiben) = (zeile.bis.clone(), zeile.bis.clone());
    let (v_umgerechnet, b_umgerechnet) = (zeile.von.clone(), zeile.bis.clone());
    let (v_einheit, b_einheit) = (zeile.info.einheit.clone(), zeile.info.einheit.clone());
    let einheit = crate::format::einheit_schoen(&zeile.info.einheit);
    view! {
        <span class="ueber-bereich" data-ueber-bereich=name.to_string()>
            <label>
                {t!("über ", "over ")}
                <input
                    class="bereich-von"
                    data-bereich-von=""
                    aria-label=t!(format!("Bereich von {name}, von"), format!("Range of {name}, from"))
                    size="7"
                    inputmode="decimal"
                    prop:value=move || v_lesen.get()
                    on:input:target=move |ev| {
                        crate::eingabe::beim_tippen(&ev.target());
                        v_schreiben.set(ev.target().value());
                    }
                    on:change:target=move |ev| {
                        if let crate::eingabe::Umgerechnet::Zahl(t) = crate::eingabe::beim_verlassen(&ev.target(), &v_einheit) {
                            v_umgerechnet.set(t);
                        }
                    }
                />
            </label>
            <label>
                " … "
                <input
                    class="bereich-bis"
                    data-bereich-bis=""
                    aria-label=t!(format!("Bereich von {name}, bis"), format!("Range of {name}, to"))
                    size="7"
                    inputmode="decimal"
                    prop:value=move || b_lesen.get()
                    on:input:target=move |ev| {
                        crate::eingabe::beim_tippen(&ev.target());
                        b_schreiben.set(ev.target().value());
                    }
                    on:change:target=move |ev| {
                        if let crate::eingabe::Umgerechnet::Zahl(t) = crate::eingabe::beim_verlassen(&ev.target(), &b_einheit) {
                            b_umgerechnet.set(t);
                        }
                    }
                />
            </label>
            " " <span class="einheit">{einheit}</span>
            <span class="rest arbeitswert">{t!(" Arbeitswert für die übrigen Werkzeuge:", " Working value for the other tools:")}</span>
        </span>
        {move || gesperrt().map(|satz| view! { <p class="fehler-satz" data-bereich-gesperrt="">{satz}</p> })}
    }
    .into_any()
}

/// Wertfeld nach der Wertemenge: stetig ein Textfeld, ganz ein Zahlenfeld mit Schritt 1,
/// eine Liste ein Auswahlfeld mit ihren Werten (bei mehr als [`protokoll::HOECHSTENS`] ein
/// Feld mit Vorschlägen).
/// Die Werte, die die gespeicherten Punkte für `name` nennen: (Punktname, Wert).
fn aus_punkten(
    punkte: StoredValue<protokoll::Liste<PunktInfo>>,
    name: &GroesseName,
) -> Vec<(String, f64)> {
    punkte
        .try_with_value(|p| {
            p.eintraege()
                .iter()
                .filter_map(|x| {
                    x.werte
                        .iter()
                        .find(|w| &w.groesse.name == name)
                        .map(|w| (x.name.to_string(), w.wert))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Knopf (oder Liste bei mehreren Punkten), der eine bekannte Größe auf ihren Wert in
/// einem Punkt zurücksetzt. Ohne Punkt, der die Größe nennt, nichts.
fn aus_punkt(punkte: &[(String, f64)], wert: &ArcRwSignal<String>) -> Option<AnyView> {
    match punkte {
        [] => None,
        [(punkt, x)] => {
            let (x, wert) = (*x, wert.clone());
            let titel = t!(
                format!(
                    "auf den Wert im Punkt {punkt} zurücksetzen: {}",
                    crate::format::zahl(x)
                ),
                format!(
                    "reset to the value in point {punkt}: {}",
                    crate::format::zahl(x)
                )
            );
            Some(
                view! {
                    <button type="button" class="aus-punkt" data-aus-punkt title=titel
                        on:click=move |_| wert.set(format!("{x}"))>"↺"</button>
                }
                .into_any(),
            )
        }
        viele => {
            let werte: Vec<f64> = viele.iter().map(|(_, x)| *x).collect();
            let wert = wert.clone();
            let optionen = viele
                .iter()
                .enumerate()
                .map(|(i, (punkt, x))| {
                    view! { <option value=i.to_string()>{format!("{punkt}: {}", crate::format::zahl(*x))}</option> }
                })
                .collect_view();
            Some(
                view! {
                    <select class="aus-punkt" data-aus-punkt title=t!("auf den Wert in einem Punkt zurücksetzen", "reset to the value in a point")
                        prop:value=""
                        on:change=move |ev| {
                            let el = event_target::<web_sys::HtmlSelectElement>(&ev);
                            if let Some(x) = el.value().parse::<usize>().ok().and_then(|i| werte.get(i)) {
                                wert.set(format!("{x}"));
                            }
                            el.set_value("");
                        }
                    >
                        <option value="" selected>"↺"</option>
                        {optionen}
                    </select>
                }
                .into_any(),
            )
        }
    }
}

fn wertfeld(
    feld: &str,
    name: &GroesseName,
    menge: &protokoll::Wertemenge,
    wert: &ArcRwSignal<String>,
    einheit: &str,
) -> AnyView {
    let (lesen, schreiben) = (wert.clone(), wert.clone());
    // `3 mm` in einem Feld in m wird beim Verlassen zu 0,003 (stetig und lange Listen).
    let umrechnen = {
        let (wert, einheit) = (wert.clone(), einheit.to_owned());
        move |feld: web_sys::HtmlInputElement| {
            if let crate::eingabe::Umgerechnet::Zahl(t) =
                crate::eingabe::beim_verlassen(&feld, &einheit)
            {
                wert.set(t);
            }
        }
    };
    let umrechnen2 = umrechnen.clone();
    let titel = t!(format!("Wert von {name}"), format!("Value of {name}"));
    match menge {
        protokoll::Wertemenge::Stetig => view! {
            <input
                id=feld.to_owned()
                class="wert"
                aria-label=titel
                prop:value=move || lesen.get()
                on:input:target=move |ev| {
                    crate::eingabe::beim_tippen(&ev.target());
                    schreiben.set(ev.target().value());
                }
                on:change:target=move |ev| umrechnen(ev.target())
            />
        }
        .into_any(),
        protokoll::Wertemenge::Ganz => view! {
            <input
                id=feld.to_owned()
                class="wert"
                type="number"
                step="1"
                aria-label=titel
                prop:value=move || lesen.get()
                on:input:target=move |ev| schreiben.set(ev.target().value())
            />
        }
        .into_any(),
        protokoll::Wertemenge::Liste(werte) if werte.len() <= protokoll::HOECHSTENS => {
            let optionen = werte
                .iter()
                .map(|w| {
                    let t = format!("{w}");
                    view! { <option value=t.clone()>{t.clone()}</option> }
                })
                .collect_view();
            view! {
                <select
                    id=feld.to_owned()
                    class="wert"
                    aria-label=titel
                    prop:value=move || {
                        // Gleiche Zahl, andere Schreibweise: die Schreibweise der Liste.
                        lesen.with(|t| protokoll::dezimalpunkt(t).trim().parse::<f64>().ok().map(|x| format!("{x}")))
                            .unwrap_or_default()
                    }
                    on:change:target=move |ev| schreiben.set(ev.target().value())
                >
                    {optionen}
                </select>
            }
            .into_any()
        }
        protokoll::Wertemenge::Liste(werte) => {
            let liste = format!("{feld}-werte");
            let optionen = werte
                .iter()
                .map(|w| view! { <option value=format!("{w}")/> })
                .collect_view();
            view! {
                <input
                    id=feld.to_owned()
                    class="wert"
                    list=liste.clone()
                    aria-label=titel
                    prop:value=move || lesen.get()
                    on:input:target=move |ev| {
                        crate::eingabe::beim_tippen(&ev.target());
                        schreiben.set(ev.target().value());
                    }
                    on:change:target=move |ev| umrechnen2(ev.target())
                />
                <datalist id=liste>{optionen}</datalist>
            }
            .into_any()
        }
    }
}

/// Baum der Teile des Modells, auf- und zuklappbar. Ein Klick auf ein Teil setzt die
/// Größensuche auf dieses Teil.
#[component]
fn TeileUebersicht(
    teile: Vec<TeilInfo>,
    waehle: impl Fn(TeilPfad) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    view! {
        <details class="teile-uebersicht" open>
            <summary>{t!("Teile", "Parts")}</summary>
            <ul class="teilbaum">{teile.into_iter().map(|t| teil_eintrag(t, waehle)).collect_view()}</ul>
        </details>
    }
}

/// Ein Teil der Übersicht mit seinen Kindern.
fn teil_eintrag(
    teil: TeilInfo,
    waehle: impl Fn(TeilPfad) + Copy + Send + Sync + 'static,
) -> AnyView {
    let pfad = teil.pfad.clone();
    let zahlen = t!(
        format!(" ({} Größen, {} Blöcke)", teil.groessen, teil.bloecke),
        format!(" ({} quantities, {} blocks)", teil.groessen, teil.bloecke)
    );
    let gleich = (!teil.gleichgesetzt.is_empty()).then(|| {
        let text = teil
            .gleichgesetzt
            .iter()
            .map(|g| format!("{} = {}", g.innen, g.aussen))
            .collect::<Vec<_>>()
            .join(", ");
        view! { <p class="gleichgesetzt">{t!("gleichgesetzt: ", "equated: ")} {text}</p> }
    });
    let kopf = view! {
        <button type="button" class="teil-wahl" title=t!(format!("Größen von {pfad} suchen"), format!("Search quantities of {pfad}")) on:click=move |_| waehle(pfad.clone())>
            {teil.name.to_string()}
        </button>
        ": " {teil.baustein.clone()} <span class="rest">{zahlen}</span>
    };
    if teil.kinder.is_empty() {
        view! { <li>{kopf} {gleich}</li> }.into_any()
    } else {
        let kinder = teil
            .kinder
            .into_iter()
            .map(|k| teil_eintrag(k, waehle))
            .collect_view();
        view! {
            <li>
                <details open>
                    <summary>{kopf}</summary>
                    {gleich}
                    <ul class="teilbaum">{kinder}</ul>
                </details>
            </li>
        }
        .into_any()
    }
}

fn art_aus_text(text: &str) -> Option<Art> {
    match text {
        "waehlbar" => Some(Art::Waehlbar),
        "abzudecken" => Some(Art::Abzudecken),
        "unsicher" => Some(Art::Unsicher),
        "folgt" => Some(Art::Folgt),
        _ => None,
    }
}

/// Suchfeld für Größen mit höchstens 50 Treffern. Größen aus `gelistet` stehen schon
/// in der Auflistung und erscheinen nicht unter den Treffern.
#[component]
pub(crate) fn GroessenSuche(
    modell: ModellName,
    #[prop(into)] gelistet: Signal<Vec<GroesseName>>,
    waehle: impl Fn(GroesseInfo) + Copy + Send + Sync + 'static,
    /// Suchtext, wenn ihn auch andere setzen (die Teile-Übersicht).
    #[prop(optional)]
    text: Option<RwSignal<String>>,
) -> impl IntoView {
    let text = text.unwrap_or_else(|| RwSignal::new(String::new()));
    let art_filter = RwSignal::new(None::<Art>);
    // Größen der Frage bleiben unter den Treffern, markiert: so findet man sie und kann sie
    // umstellen, statt still nichts zu finden.
    let treffer = Resource::new(
        move || (text.get(), art_filter.get()),
        move |(t, art)| {
            let ohne = Vec::new();
            let modell = modell.clone();
            async move {
                if t.trim().is_empty() {
                    None
                } else {
                    Some(
                        api::groessen_suchen(SuchAnfrage {
                            modell,
                            text: t,
                            art,
                            ohne,
                            ohne_bloecke: Vec::new(),
                        })
                        .await,
                    )
                }
            }
        },
    );
    // Erster Treffer für Enter.
    let erster = StoredValue::new(None::<GroesseInfo>);
    let nehmen = move |info: GroesseInfo| {
        waehle(info);
        text.set(String::new());
    };
    view! {
        <div class="suche suchzeile">
            <input
                type="search"
                placeholder=t!("Größe suchen …", "Search quantity …")
                aria-label=t!("Größe suchen", "Search quantity")
                prop:value=move || text.get()
                on:input:target=move |ev| text.set(ev.target().value())
                on:keydown=move |ev| {
                    if ev.key() == "Enter" {
                        ev.prevent_default();
                        if let Some(info) = erster.get_value() {
                            nehmen(info);
                        }
                    }
                }
            />
            <select
                aria-label=t!("Art der Größe", "Kind of quantity")
                on:change:target=move |ev| art_filter.set(art_aus_text(&ev.target().value()))
            >
                <option value="">{t!("jede Art", "any kind")}</option>
                <option value="waehlbar">{t!("wählbar", "design")}</option>
                <option value="abzudecken">{t!("abzudecken", "demand")}</option>
                <option value="unsicher">{t!("unsicher", "uncertain")}</option>
                <option value="folgt">{t!("folgt aus dem Modell", "follows from the model")}</option>
            </select>
        </div>
        <Transition fallback=|| ()>
            {move || Suspend::new(async move {
                match treffer.await {
                    None => ().into_any(),
                    Some(Err(f)) => view! { <Meldung art=MeldungArt::Fehler text=f.to_string()/> }.into_any(),
                    Some(Ok(Err(f))) => view! { <FehlerMeldung fehler=f/> }.into_any(),
                    Some(Ok(Ok(liste))) => {
                        let gezeigt = liste.eintraege().len();
                        let gesamt = liste.gesamt();
                        let schon = gelistet.get_untracked();
                        // Neue Größen vor denen der Frage, genaue Treffer vor Teiltreffern.
                        // Enter nimmt nur eine neue: eine Größe der Frage stellt allein der
                        // ausdrückliche Klick um.
                        let suchtext = text.get_untracked().trim().to_lowercase();
                        let mut sortiert: Vec<GroesseInfo> = liste.eintraege().to_vec();
                        sortiert.sort_by_key(|i| {
                            (
                                schon.contains(&i.name),
                                i.name.als_str().to_lowercase() != suchtext
                                    && i.beschreibung.to_lowercase() != suchtext,
                            )
                        });
                        erster.set_value(sortiert.iter().find(|i| !schon.contains(&i.name)).cloned());
                        let eintraege = sortiert
                            .into_iter()
                            .map(|info| {
                                let name = mit_pfad(info.name.als_str(), Some(&info.herkunft));
                                let bereich = info
                                    .bereich
                                    .map_or_else(String::new, |b| format!("{} ", bereich_text(Some(b))));
                                let rest = format!(" [{}] {bereich}{}", info.einheit, info.beschreibung);
                                let marke = schon.contains(&info.name).then(|| {
                                    view! { <span class="in-frage">{t!(" steht schon in der Frage: Klick stellt auf gesucht", " is already in the question: click sets it to sought")}</span> }
                                });
                                view! {
                                    <li><button type="button" on:click=move |_| nehmen(info.clone())>{name}{rest}{marke}</button></li>
                                }
                            })
                            .collect_view();
                        view! { <ul class="treffer">{eintraege}</ul> <Rest gezeigt gesamt/> }.into_any()
                    }
                }
            })}
        </Transition>
    }
}

/// Nachweise: Suche über Ungleichungs-Blöcke und die gewählten.
#[component]
fn NachweisWahl(
    modell: ModellName,
    nachweise: RwSignal<Vec<BlockInfo>>,
    fehler: Memo<Option<FrageFehler>>,
    /// Gestalt der Frage (Rollen, Zusätze) ohne Werte.
    gestalt: Memo<Gestalt>,
    /// Die Frage, wie sie gerade in der Tabelle steht.
    frage_jetzt: Callback<(), Frage>,
) -> impl IntoView {
    let text = RwSignal::new(String::new());
    // Mit dem Fokus im leeren Suchfeld stehen alle Nachweise des Modells darunter.
    let offen = RwSignal::new(false);
    // Nachweise, die der Nutzer entfernt hat: Sie kommen nicht von selbst wieder.
    let abgewaehlt = RwSignal::new(Vec::<BlockName>::new());
    // Nachweise, die sich mit der Frage auswerten lassen. Ändert sich die Gestalt der Frage
    // im Browser, kommen sie von selbst dazu (abwählen statt zuwählen); beim Öffnen einer
    // Adresse bleibt die Frage, wie sie ist.
    // Im Browser nachgeladen, nie auf dem Server: Ein Lesen in der Suspense der Frage
    // ließe den Server anders zeichnen als das Hydrieren.
    let passend = RwSignal::new(None::<Vec<BlockInfo>>);
    let anfrage_nr = StoredValue::new(0_u32);
    Effect::new(move |_| {
        let g = gestalt.get();
        let frage = frage_jetzt.run(());
        anfrage_nr.update_value(|n| *n = n.wrapping_add(1));
        let nr = anfrage_nr.get_value();
        if !g.0.iter().any(|(_, bekannt)| !*bekannt) {
            passend.set(Some(Vec::new()));
            return;
        }
        leptos::task::spawn_local(async move {
            let liste = match api::passende_nachweise(frage).await {
                Ok(Ok(liste)) => liste,
                Ok(Err(_)) | Err(_) => Vec::new(),
            };
            // Nur die jüngste Anfrage zählt.
            if anfrage_nr.try_get_value() == Some(nr) {
                let _ = passend.try_set(Some(liste));
            }
        });
    });
    let erste_gestalt = StoredValue::new(gestalt.get_untracked());
    let geaendert = StoredValue::new(false);
    Effect::new(move |_| {
        let Some(liste) = passend.get() else {
            return;
        };
        if !geaendert.get_value()
            && gestalt.with_untracked(|g| erste_gestalt.with_value(|e| e == g))
        {
            return;
        }
        geaendert.set_value(true);
        let neu: Vec<BlockInfo> = liste
            .iter()
            .filter(|b| abgewaehlt.with_untracked(|a| !a.contains(b.name.name())))
            .filter(|b| nachweise.with_untracked(|n| !n.iter().any(|x| x.name == b.name)))
            .cloned()
            .collect();
        if !neu.is_empty() {
            nachweise.update(|n| n.extend(neu));
        }
    });
    // Nachweis dazu oder weg aus der Karte im Bild.
    if let Some(anfrage) = use_context::<crate::teile::NachweisAnfrage>() {
        Effect::new(move |_| {
            let Some(bitte) = anfrage.0.get() else {
                return;
            };
            anfrage.0.set(None);
            match bitte {
                crate::teile::NachweisBitte::Dazu(info) => {
                    abgewaehlt.update(|a| a.retain(|n| n != info.name.name()));
                    nachweise.update(|n| {
                        if !n.iter().any(|x| x.name == info.name) {
                            n.push(*info);
                        }
                    });
                }
                crate::teile::NachweisBitte::Weg(name) => {
                    abgewaehlt.update(|a| a.push(name.clone()));
                    nachweise.update(|n| n.retain(|x| x.name.name() != &name));
                }
            }
        });
    }
    // Passende, die (noch) nicht in der Frage stehen: ein Klick nimmt sie auf.
    let weitere = move || {
        let liste = passend.get()?;
        let fehlen: Vec<BlockInfo> = liste
            .into_iter()
            .filter(|b| nachweise.with(|n| !n.iter().any(|x| x.name == b.name)))
            .collect();
        (!fehlen.is_empty()).then(|| {
            let zahl = fehlen.len();
            let alle = fehlen.clone();
            view! {
                <p class="passende-nachweise">
                    {t!(format!("{zahl} weitere{} lässt sich mit der Frage auswerten. ", if zahl == 1 { t!("r Nachweis", " check") } else { t!(" Nachweise", " checks") }), format!("{zahl} more{} can be evaluated with the question. ", if zahl == 1 { t!("r Nachweis", " check") } else { t!(" Nachweise", " checks") }))}
                    <button type="button" data-alle-nachweise="" on:click=move |_| {
                        let alle = alle.clone();
                        abgewaehlt.update(|a| a.retain(|n| !alle.iter().any(|b| b.name.name() == n)));
                        nachweise.update(|n| {
                            for b in alle {
                                if !n.iter().any(|x| x.name == b.name) {
                                    n.push(b);
                                }
                            }
                        });
                    }>{t!("alle dazu", "add all")}</button>
                </p>
            }
        })
    };
    // Gewählte Nachweise stehen schon in der Auflistung und erscheinen nicht unter den Treffern.
    let gewaehlt = Memo::new(move |_| {
        nachweise.with(|n| n.iter().map(|b| b.name.name().clone()).collect::<Vec<_>>())
    });
    let treffer = Resource::new(
        move || (text.get(), gewaehlt.get(), offen.get()),
        move |(t, ohne_bloecke, offen)| {
            let modell = modell.clone();
            async move {
                if t.trim().is_empty() && !offen {
                    None
                } else {
                    Some(
                        api::nachweise_suchen(SuchAnfrage {
                            modell,
                            text: t,
                            art: None,
                            ohne: Vec::new(),
                            ohne_bloecke,
                        })
                        .await,
                    )
                }
            }
        },
    );
    let antwortstand = use_context::<crate::werkzeuge::Antwortstand>();
    let bereit = RwSignal::new(false);
    Effect::new(move |_| {
        let _ = bereit.try_set(true);
    });
    let waehle = move |info: BlockInfo| {
        nachweise.update(|n| {
            if !n.iter().any(|b| b.name == info.name) {
                n.push(info);
            }
        });
    };
    view! {
        <ul class="nachweise">
            <For each=move || nachweise.get() key=|b| b.name.clone() let(b)>
                {
                    let name = b.name.clone();
                    let markiert = {
                        let name = name.clone();
                        move || fehler.with(|f| f.as_ref().is_some_and(|f| f.betrifft_block(name.name())))
                    };
                    // Lässt die Antwort den Nachweis weg, steht hier, was ihm fehlt. Erst im
                    // Browser, damit Server und Hydrieren dasselbe zeichnen.
                    let ohne = {
                        let name = name.name().clone();
                        move || {
                            if !bereit.get() {
                                return None;
                            }
                            let st = antwortstand?;
                            let n = st.antwort.try_with(|a| {
                                a.as_ref().and_then(|a| {
                                    a.nicht_auswertbar.iter().find(|n| n.nachweis == name).cloned()
                                })
                            })??;
                            Some(crate::teile::nicht_auswertbar(&n))
                        }
                    };
                    view! {
                        <li class:fehler=markiert>
                            {blockname(&b.name, Some(&b.herkunft))} ": " <code>{b.formel.clone()}</code> " "
                            <button type="button" on:click=move |_| {
                                abgewaehlt.update(|a| a.push(name.name().clone()));
                                nachweise.update(|n| n.retain(|x| x.name != name));
                            }>{t!("Entfernen", "Remove")}</button>
                            {ohne}
                        </li>
                    }
                }
            </For>
        </ul>
        {weitere}
        <label class="suche suchzeile">
            <input
                type="search"
                aria-label=t!("Nachweis suchen", "Search check")
                placeholder=t!("Nachweis suchen: Name oder Formel; leer: alle", "Search check: name or formula; empty: all")
                prop:value=move || text.get()
                on:input:target=move |ev| text.set(ev.target().value())
                on:focus=move |_| offen.set(true)
                on:blur=move |_| {
                    // Erst nach dem Klick auf einen Treffer schließen.
                    set_timeout(move || { let _ = offen.try_set(false); }, std::time::Duration::from_millis(200));
                }
            />
        </label>
        <Transition fallback=|| ()>
            {move || Suspend::new(async move {
                match treffer.await {
                    None => ().into_any(),
                    Some(Err(f)) => view! { <Meldung art=MeldungArt::Fehler text=f.to_string()/> }.into_any(),
                    Some(Ok(Err(f))) => view! { <FehlerMeldung fehler=f/> }.into_any(),
                    Some(Ok(Ok(liste))) => {
                        let gezeigt = liste.eintraege().len();
                        let gesamt = liste.gesamt();
                        let eintraege = liste
                            .eintraege()
                            .iter()
                            .cloned()
                            .map(|info| {
                                let name = mit_pfad(&info.name.to_string(), Some(&info.herkunft));
                                let rest = format!(": {}", info.formel);
                                view! {
                                    <li><button type="button" on:click=move |_| waehle(info.clone())>{name}{rest}</button></li>
                                }
                            })
                            .collect_view();
                        view! { <ul class="treffer">{eintraege}</ul> <Rest gezeigt gesamt/> }.into_any()
                    }
                }
            })}
        </Transition>
    }
}

/// Zusatzblöcke der Frage: Eingabe `Name: Formel`, Liste mit Nachweis-Wahl für
/// Ungleichungen, Modellzeile und Entfernen. Ein Fehler, der einen Zusatzblock nennt,
/// markiert seine Zeile.
#[component]
fn ZusatzWahl(
    zusatz: RwSignal<Vec<ZusatzZeile>>,
    fehler: Memo<Option<FrageFehler>>,
) -> impl IntoView {
    let eingabe = RwSignal::new(String::new());
    // Ein Zusatzblock steht wie ein Block oben im Modell: Vorschläge von dort.
    let datei = use_context::<crate::werkbank::Dateistand>()
        .map(|d| Signal::derive(move || d.0.get().als_str().to_owned()));
    let hinzu = move || {
        eingabe.with_untracked(|e| zusatz_hinzu(zusatz, e));
        eingabe.set(String::new());
    };
    view! {
        <ul class="zusatzbloecke">
            <For each=move || zusatz.get() key=|z| z.text.clone() let(z)>
                <ZusatzEintrag zeile=z zusatz fehler/>
            </For>
        </ul>
        <label class="suche zusatz-eingabe">
            {t!("Zusatzblock ", "Extra block ")}
            <textarea
                class="zusatz"
                rows="2"
                data-wn-formel=""
                data-datei=datei
                data-ebene=""
                autocomplete="off"
                spellcheck="false"
                placeholder=t!("Name: Formel, z. B. Verhaeltnis: h = 0.175*b; oder mehrzeilig wie in der Datei: steps oder curve Name: y over x, darunter die Zeilen …", "Name: formula, e.g. Ratio: h = 0.175*b; or several lines as in the file: steps or curve Name: y over x, with the rows below …")
                prop:value=move || eingabe.get()
                on:input:target=move |ev| eingabe.set(ev.target().value())
                on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                    // Eingabe legt an; in einem Block aus mehreren Zeilen erst Strg+Eingabe.
                    let mehrzeilig = eingabe.with_untracked(|e| zusatz_ist_mehrzeilig(e));
                    if ev.key() == "Enter" && (ev.ctrl_key() || !mehrzeilig) {
                        ev.prevent_default();
                        hinzu();
                    }
                }
            ></textarea>
            " "
            <button type="button" on:click=move |_| hinzu()>{t!("Hinzufügen", "Add")}</button>
        </label>
    }
}

/// Ein Zusatzblock in der Liste.
#[component]
fn ZusatzEintrag(
    zeile: ZusatzZeile,
    zusatz: RwSignal<Vec<ZusatzZeile>>,
    fehler: Memo<Option<FrageFehler>>,
) -> impl IntoView {
    let text = zeile.text.clone();
    let name = zusatz_name(&text).map(BlockName::neu);
    let markiert = {
        let text = text.clone();
        move || {
            fehler.with(|f| match f {
                Some(FrageFehler::Zusatzblock { eingabe, .. }) => *eingabe == text,
                Some(f) => name.as_ref().is_some_and(|n| f.betrifft_block(n)),
                None => false,
            })
        }
    };
    let nachweis = zusatz_ist_ungleichung(&text).then(|| {
        let (lesen, schreiben) = (zeile.nachweis.clone(), zeile.nachweis.clone());
        view! {
            <label>
                <input
                    type="checkbox"
                    prop:checked=move || lesen.get()
                    on:change:target=move |ev| schreiben.set(ev.target().checked())
                />
                {t!(" als Nachweis", " as check")}
            </label>
        }
    });
    let modellzeile = if zusatz_ist_mehrzeilig(&text) {
        text.clone()
    } else {
        format!("block {text}")
    };
    // Lesefehler des Kerns stehen am Eintrag.
    let lesefehler = {
        let text = text.clone();
        move || {
            fehler.with(|f| match f {
                Some(FrageFehler::Zusatzblock {
                    eingabe,
                    text: meldung,
                }) if *eingabe == text => {
                    Some(view! { <span class="lesefehler">{meldung.clone()}</span> })
                }
                _ => None,
            })
        }
    };
    let zeigen = RwSignal::new(false);
    let kopieren = {
        let modellzeile = modellzeile.clone();
        move |_| {
            in_zwischenablage(&modellzeile);
            zeigen.set(true);
        }
    };
    let entfernen = {
        let text = text.clone();
        move |_| zusatz.update(|z| z.retain(|x| x.text != text))
    };
    view! {
        <li class:fehler=markiert>
            <code class="zusatztext">{text.clone()}</code>
            {lesefehler}
            {nachweis}
            <button type="button" on:click=kopieren>{t!("Als Modellzeile kopieren", "Copy as model line")}</button>
            <button type="button" on:click=entfernen>{t!("Entfernen", "Remove")}</button>
            {move || zeigen.get().then(|| view! {
                <textarea class="modellzeile" readonly aria-label=t!("Modellzeile", "Model line") prop:value=modellzeile.clone()></textarea>
            })}
        </li>
    }
}

/// Legt den Text in die Zwischenablage, wo der Browser es erlaubt; sonst bleibt die
/// gezeigte Zeile zum Kopieren.
#[cfg(feature = "hydrate")]
pub(crate) fn in_zwischenablage(text: &str) {
    use web_sys::wasm_bindgen::JsValue;
    use web_sys::wasm_bindgen::closure::Closure;

    if let Some(fenster) = web_sys::window() {
        // Verweigert der Browser das Schreiben, bleibt die gezeigte Zeile; die Ablehnung
        // wird abgefangen, damit sie nicht als Seitenfehler erscheint.
        let still = Closure::<dyn FnMut(JsValue)>::new(|_: JsValue| {});
        drop(
            fenster
                .navigator()
                .clipboard()
                .write_text(text)
                .catch(&still),
        );
        still.forget();
    }
}

#[cfg(not(feature = "hydrate"))]
pub(crate) fn in_zwischenablage(_: &str) {}

/// `true`, wenn eine bekannte Größe der Tabelle einen anderen Wert hat als der Punkt.
fn abweichend(
    punkt: &PunktInfo,
    zeilen: RwSignal<Vec<Zeile>>,
    wahlen: RwSignal<Vec<protokoll::Wahl>>,
) -> bool {
    let andere_wahl = wahlen.with(|w| {
        w.iter().any(|x| {
            punkt
                .wahlen
                .iter()
                .any(|p| p.auswahl == x.auswahl && p.zeile != x.zeile)
        })
    });
    andere_wahl
        || zeilen.with(|z| {
            punkt.werte.iter().any(|pw| {
                z.iter()
                    .find(|zeile| zeile.info.name == pw.groesse.name)
                    .is_some_and(|zeile| {
                        zeile.wahl.get().ist_bekannt()
                            && zeile.wert.with(|w| {
                                protokoll::dezimalpunkt(w)
                                    .trim()
                                    .parse::<f64>()
                                    .map_or(true, |x| (x - pw.wert).abs() > 1e-9 * pw.wert.abs())
                            })
                    })
            })
        })
}

/// Abfrageteil der Frage mit der Ansicht der Adresse: gewählter Verlauf, seine Spanne und
/// aufgeklappte Teile und Rechengänge bleiben beim Erkunden stehen.
fn mit_ansicht(frage: &Frage, abfrage: &ParamsMap) -> ParamsMap {
    let mut paare: ParamsMap = frage.als_abfrage().into_iter().collect();
    for k in [
        VERLAUF_SCHLUESSEL,
        protokoll::FAKTOREN_SCHLUESSEL,
        protokoll::WERTE_SCHLUESSEL,
        protokoll::OFFEN_SCHLUESSEL,
        protokoll::GANG_SCHLUESSEL,
        protokoll::FALL_SCHLUESSEL,
        crate::diskret::NACHBAR_SCHLUESSEL,
        crate::wahlverlauf::WAHLVERLAUF_SCHLUESSEL,
        protokoll::ZIEL_SCHLUESSEL,
        protokoll::VARIIERT_SCHLUESSEL,
        protokoll::AUSLEGUNGSFALL_SCHLUESSEL,
        // Arbeitsplatz der Werkbank: Auswahl, Ansicht, Ebene bleiben beim Rechnen stehen.
        crate::auswahl::AUSWAHL_SCHLUESSEL,
        crate::werkzeuge::WERKZEUG_SCHLUESSEL,
        crate::werkzeugrahmen::WERKZEUG_SCHLUESSEL,
        crate::werkzeugrahmen::WERTE_SCHLUESSEL,
        crate::werkzeugrahmen::WERTPUNKT_SCHLUESSEL,
        crate::unschaerfe::SCHLAUCH_SCHLUESSEL,
        "vorwahl",
        "ansicht",
        "ebene",
        "element",
    ] {
        for w in abfrage.get_all(k).unwrap_or_default() {
            paare.insert(k, w);
        }
    }
    paare
}

/// Setzt die Schritte des Erkundens um: Wertfeld setzen, Adresse ersetzen (höchstens alle
/// [`TAKT_MS`]), beim ersten Schritt einer Geste einen neuen Eintrag im Verlauf des
/// Browsers anlegen. Die gewählte Kurve bleibt in der Adresse.
fn erkunden_umsetzen(
    erkunden: Option<Erkunden>,
    zeilen: RwSignal<Vec<Zeile>>,
    baue: impl Fn() -> Frage + 'static,
    navigate: impl Fn(&str, NavigateOptions) + 'static,
) {
    let Some(erkunden) = erkunden else {
        return;
    };
    let stand = use_context::<VerlaufStand>();
    let abfrage = use_query_map();
    let baue = std::rc::Rc::new(baue);
    let navigate = std::rc::Rc::new(navigate);
    // Ist das Ende der letzten Geste nicht lösbar: zurück auf den letzten gültigen Wert.
    let pruefen = {
        let (baue, navigate) = (baue.clone(), navigate.clone());
        move |eingetroffen: Option<(Frage, Option<FrageFehler>)>| {
            let (Some((g, w)), Some((frage, fehler))) = (erkunden.offen.get_value(), eingetroffen)
            else {
                return;
            };
            if !bekannter_wert(&frage, &g).is_some_and(|x| gleich(x, w)) {
                return;
            }
            erkunden.offen.set_value(None);
            let Some(fehler) = fehler else {
                return;
            };
            let zurueck = erkunden
                .gueltige_frage
                .with_value(|f| f.as_ref().and_then(|f| bekannter_wert(f, &g)));
            if let Some(z) = zurueck {
                setze_wert(zeilen, &g, z);
                let frage = baue();
                let paare = abfrage.with_untracked(|q| mit_ansicht(&frage, q));
                let wahl = stand.and_then(|s| s.wahl.get_untracked());
                navigate(
                    &adresse_mit(&frage.modell, &paare, wahl.as_ref()),
                    NavigateOptions {
                        replace: true,
                        scroll: false,
                        ..NavigateOptions::default()
                    },
                );
            }
            erkunden.gescheitert.set(Some(Gescheitert {
                bei: format!("{g} = {w}"),
                fehler,
                zurueck: zurueck.map(|z| t!(format!("Wert {g} = {z}"), format!("Value {g} = {z}"))),
            }));
        }
    };
    {
        let pruefen = pruefen.clone();
        Effect::new(move |_| pruefen(erkunden.eingetroffen.get()));
    }
    // (Geste läuft, Zeit des letzten Absendens)
    let geste = StoredValue::new((false, 0.0_f64));
    Effect::new(move |_| {
        let Some(v) = erkunden.verstellen.get() else {
            return;
        };
        let wahl = stand.and_then(|s| s.wahl.get_untracked());
        let (laeuft, zuletzt) = geste.get_value();
        if !laeuft {
            erkunden.gescheitert.set(None);
            erkunden.offen.set_value(None);
        }
        if !laeuft && wahl.as_ref().is_some_and(|w| w.ueber != v.groesse) {
            erkunden.blass.set(erkunden.letzter_verlauf.get_untracked());
        }
        if !laeuft && wahl.as_ref().is_some_and(|w| w.ueber == v.groesse) {
            erkunden.blass.set(None);
        }
        setze_wert(zeilen, &v.groesse, v.wert);
        let jetzt = jetzt_ms();
        if v.ende || !laeuft || jetzt - zuletzt >= TAKT_MS {
            erkunden.aktiv.set(true);
            let frage = baue();
            let paare = abfrage.with_untracked(|q| mit_ansicht(&frage, q));
            navigate(
                &adresse_mit(&frage.modell, &paare, wahl.as_ref()),
                NavigateOptions {
                    replace: laeuft,
                    scroll: false,
                    ..NavigateOptions::default()
                },
            );
            geste.set_value((!v.ende, jetzt));
            if v.ende {
                // Die Antwort kann schon da sein, wenn sich die Frage nicht änderte.
                erkunden.offen.set_value(Some((v.groesse.clone(), v.wert)));
                pruefen(erkunden.eingetroffen.get_untracked());
            }
        }
    });
}

/// Setzt eine Wahl um wie das Ende einer Schiebergeste: neue Antwort mit der Ansicht der
/// Adresse; ist sie nicht lösbar, zurück auf die vorige Wahl mit Hinweis.
fn wahl_umsetzen(
    erkunden: Option<Erkunden>,
    wahlen: RwSignal<Vec<protokoll::Wahl>>,
    vom_punkt: Signal<Vec<protokoll::Wahl>>,
    baue: impl Fn() -> Frage + Clone + 'static,
    navigate: impl Fn(&str, NavigateOptions) + Clone + 'static,
) {
    let (Some(erkunden), Some(bitte)) = (erkunden, use_context::<crate::diskret::WahlAnfrage>())
    else {
        return;
    };
    let stand = use_context::<VerlaufStand>();
    let abfrage = use_query_map();
    // Neue Wahl und die vorige, bis die Antwort eingetroffen ist.
    let offen = StoredValue::new(None::<(protokoll::Wahl, Option<protokoll::Wahl>)>);
    let gehe =
        move |replace: bool, baue: &dyn Fn() -> Frage, navigate: &dyn Fn(&str, NavigateOptions)| {
            let frage = baue();
            let paare = abfrage.with_untracked(|q| mit_ansicht(&frage, q));
            let wahl = stand.and_then(|s| s.wahl.get_untracked());
            navigate(
                &adresse_mit(&frage.modell, &paare, wahl.as_ref()),
                NavigateOptions {
                    replace,
                    scroll: false,
                    ..NavigateOptions::default()
                },
            );
        };
    {
        let (baue, navigate) = (baue.clone(), navigate.clone());
        Effect::new(move |_| {
            let Some(neu) = bitte.0.get() else {
                return;
            };
            bitte.0.set(None);
            let alt = wahlen.with_untracked(|w| {
                vom_punkt.with_untracked(|p| crate::diskret::wirksame_zeile(&neu.auswahl, w, p))
            });
            let alt = alt.map(|zeile| protokoll::Wahl {
                auswahl: neu.auswahl.clone(),
                zeile,
            });
            wahlen.update(|w| crate::diskret::setze_wahl(w, neu.clone()));
            erkunden.gescheitert.set(None);
            erkunden.aktiv.set(true);
            offen.set_value(Some((neu, alt)));
            gehe(false, &baue, &navigate);
        });
    }
    Effect::new(move |_| {
        let Some((frage, fehler)) = erkunden.eingetroffen.get() else {
            return;
        };
        let Some((neu, alt)) = offen.get_value() else {
            return;
        };
        if !frage.wahlen.contains(&neu) {
            return;
        }
        offen.set_value(None);
        let Some(fehler) = fehler else {
            return;
        };
        wahlen.update(|w| match &alt {
            Some(a) => crate::diskret::setze_wahl(w, a.clone()),
            None => w.retain(|x| x.auswahl != neu.auswahl),
        });
        gehe(true, &baue, &navigate);
        erkunden.gescheitert.set(Some(Gescheitert {
            bei: format!("{}: {}", neu.auswahl, neu.zeile),
            fehler,
            zurueck: alt.map(|a| {
                t!(
                    format!("Wahl {}: {}", a.auswahl, a.zeile),
                    format!("Pick {}: {}", a.auswahl, a.zeile)
                )
            }),
        }));
    });
}

/// Setzt den Wert einer Größe der Tabelle und macht sie bekannt.
fn setze_wert(zeilen: RwSignal<Vec<Zeile>>, groesse: &GroesseName, wert: f64) {
    zeilen.with_untracked(|z| {
        if let Some(zeile) = z.iter().find(|zeile| &zeile.info.name == groesse) {
            // Nur bei Änderung setzen: ein gesetztes Signal baut das Feld und den
            // Schieber neu, mitten in der Geste.
            if !zeile.wahl.get_untracked().ist_bekannt() {
                zeile.wahl.set(Wahl::Bekannt);
            }
            zeile.wert.set(format!("{wert}"));
        }
    });
}

/// Setzt den Fokus nach dem nächsten Zeichnen in das Wertfeld einer Größe.
fn fokus_auf_wert(name: &GroesseName) {
    let auswahl = t!(
        format!("input[aria-label=\"Wert von {name}\"]"),
        format!("input[aria-label=\"Value of {name}\"]")
    );
    request_animation_frame(move || {
        use web_sys::wasm_bindgen::JsCast as _;
        if let Some(feld) = document()
            .query_selector(&auswahl)
            .ok()
            .flatten()
            .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = feld.focus();
        }
    });
}

/// Hinweis nach einer Geste, die auf einem nicht lösbaren Stand endete.
fn gescheitert_hinweis(g: Gescheitert) -> AnyView {
    let text = match g.zurueck {
        Some(z) => t!(
            format!(
                "Bei {} gibt es keine Lösung; zurück auf den letzten gültigen {z}.",
                g.bei
            ),
            format!(
                "At {} there is no solution; back to the last valid {z}.",
                g.bei
            )
        ),
        None => t!(
            format!("Bei {} gibt es keine Lösung.", g.bei),
            format!("At {} there is no solution.", g.bei)
        ),
    };
    view! {
        <div class="gescheitert">
            <Meldung art=MeldungArt::Hinweis text=text/>
            <FehlerMeldung fehler=g.fehler/>
        </div>
    }
    .into_any()
}

/// Logarithmischer Schieber am Wertfeld einer bekannten Größe, relativ zum Wert beim
/// Beginn der Geste: Faktor [`crate::erkunden::SPANNE`] nach jeder Seite, am Bereich der
/// Größe begrenzt. Ohne Geste steht er in der Mitte. Eine Folge von Tastendrücken ohne
/// Pause zählt als eine Geste.
#[component]
fn Schieber(
    name: GroesseName,
    bereich: Option<protokoll::Grenzen>,
    wertart: protokoll::Wertart,
    menge: protokoll::Wertemenge,
    wert: ArcRwSignal<String>,
    /// Suchbereich der Optimierung, als Band über dem Schieber.
    #[prop(optional)]
    suchbereich: Option<Signal<Option<protokoll::Bereich>>>,
) -> impl IntoView {
    // Positive Größen nur mit positivem Wert; mit Vorzeichen jeder endliche.
    let passt = move |x: f64| {
        x.is_finite()
            && match wertart {
                protokoll::Wertart::Positiv => x > 0.0,
                protokoll::Wertart::MitVorzeichen => true,
            }
    };
    let erkunden = use_context::<Erkunden>();
    let menge = StoredValue::new(menge);
    // Wert beim Beginn der Geste; `None` ohne Geste.
    let anker = RwSignal::new(None::<f64>);
    // Zählt Tastendrücke, damit nur der letzte einer Folge die Geste beendet.
    let tasten = StoredValue::new(0_u32);
    let per_taste = StoredValue::new(false);
    let zahl = move |w: &ArcRwSignal<String>| {
        w.with_untracked(|t| protokoll::dezimalpunkt(t).trim().parse::<f64>().ok())
            .filter(|x| passt(*x))
    };
    let lesen = wert.clone();
    let gueltig = Memo::new(move |_| {
        lesen
            .with(|t| protokoll::dezimalpunkt(t).trim().parse::<f64>().ok())
            .is_some_and(passt)
    });
    let beginne = {
        let w = wert.clone();
        move || {
            if anker.get_untracked().is_none() {
                anker.set(zahl(&w));
            }
        }
    };
    let stellung = {
        let w = wert.clone();
        move || {
            let jetzt = w.with(|t| protokoll::dezimalpunkt(t).trim().parse::<f64>().ok());
            match (anker.get(), jetzt) {
                (Some(a), Some(x)) => {
                    Skala::neu(bereich, wertart, a).map_or(STUFEN / 2.0, |s| s.stellung(x))
                }
                _ => STUFEN / 2.0,
            }
        }
    };
    let schritt = move |groesse: GroesseName, stelle: &str, ende: bool| {
        let (Some(e), Some(a), Ok(p)) = (erkunden, anker.get_untracked(), stelle.parse::<f64>())
        else {
            return;
        };
        if let Some(s) = Skala::neu(bereich, wertart, a) {
            // Eine Größe mit Wertemenge rastet auf ihre Werte.
            let x = menge.with_value(|m| crate::diskret::gerastet(m, s.wert(p)));
            e.schritt(groesse, x, ende);
        }
        if ende {
            anker.set(None);
        }
    };
    // Nächster Fallwechsel über diese Größe als Marke über dem Schieber, relativ zum Wert der
    // letzten gültigen Antwort.
    let marke = {
        let w = wert.clone();
        let name = name.clone();
        move || {
            let e = erkunden?;
            let (abstand, titel) = e.letzte_antwort.with(|a| {
                a.as_ref()
                    .and_then(|a| crate::faelle::naechster_wechsel(a, &name))
            })?;
            let jetzt = w.with(|t| protokoll::dezimalpunkt(t).trim().parse::<f64>().ok())?;
            let ziel = match abstand {
                protokoll::Abstand::Faktor(f) => jetzt * f,
                protokoll::Abstand::Wert(x) => x,
                protokoll::Abstand::Fern | protokoll::Abstand::KeinEinfluss => return None,
            };
            let s = Skala::neu(bereich, wertart, anker.get().unwrap_or(jetzt))?;
            let p = s.stellung(ziel) / STUFEN;
            (0.0..=1.0).contains(&p).then(|| {
                view! {
                    <span class="fallmarke" style=format!("left: {:.1}%", p * 100.0) title=titel></span>
                }
            })
        }
    };
    // Suchbereich als Band über dem Schieber, soweit er im Spielraum liegt.
    let band = {
        let w = wert.clone();
        move || {
            let b = suchbereich?.get()?;
            let jetzt = w.with(|t| protokoll::dezimalpunkt(t).trim().parse::<f64>().ok())?;
            let s = Skala::neu(bereich, wertart, anker.get().unwrap_or(jetzt))?;
            let links = (s.stellung(b.unten) / STUFEN).clamp(0.0, 1.0);
            let rechts = (s.stellung(b.oben) / STUFEN).clamp(0.0, 1.0);
            (rechts > links).then(|| {
                let titel = t!(format!(
                    "Suchbereich {} … {}",
                    crate::format::kurz(b.unten),
                    crate::format::kurz(b.oben)
                ), format!(
                    "Search range {} … {}",
                    crate::format::kurz(b.unten),
                    crate::format::kurz(b.oben)
                ));
                view! {
                    <span
                        class="suchbereich-marke"
                        style=format!("left: {:.1}%; width: {:.1}%", links * 100.0, (rechts - links) * 100.0)
                        title=titel
                    ></span>
                }
            })
        }
    };
    {
        let marke = marke.clone();
        let band = band.clone();
        {
            let (n_zug, n_ende) = (name.clone(), name.clone());
            let (b_zeiger, b_taste) = (beginne.clone(), beginne.clone());
            let stellung = stellung.clone();
            view! {
                // Ohne gültigen Wert bleibt der Schieber stehen, nur gesperrt: die Zeile springt nicht.
                <span class="schieber-rahmen" class:gesperrt=move || !gueltig.get()>
                {band}
                {marke}
                <input
                    type="range"
                    class="schieber"
                    min="0"
                    max=STUFEN
                    prop:disabled=move || !gueltig.get()
                    aria-label=t!(format!("{name} stufenlos verstellen"), format!("Adjust {name} continuously"))
                    prop:value=stellung
                    on:pointerdown=move |_| {
                        tasten.update_value(|n| *n = n.wrapping_add(1));
                        per_taste.set_value(false);
                        b_zeiger();
                    }
                    on:keydown=move |ev| {
                        if ev.key().starts_with("Arrow")
                            || matches!(ev.key().as_str(), "PageUp" | "PageDown" | "Home" | "End")
                        {
                            per_taste.set_value(true);
                            b_taste();
                        }
                    }
                    on:input:target=move |ev| schritt(n_zug.clone(), &ev.target().value(), false)
                    on:change:target=move |ev| {
                        let stelle = ev.target().value();
                        if anker.get_untracked().is_none() {
                            return;
                        }
                        // Losgelassen ist der Zeiger sofort, die Tasten erst nach einer Pause.
                        if per_taste.get_value() {
                            tasten.update_value(|n| *n = n.wrapping_add(1));
                            let nr = tasten.get_value();
                            let name = n_ende.clone();
                            set_timeout(
                                move || {
                                    if tasten.get_value() == nr {
                                        schritt(name, &stelle, true);
                                    }
                                },
                                std::time::Duration::from_millis(TASTEN_PAUSE_MS),
                            );
                        } else {
                            schritt(n_ende.clone(), &stelle, true);
                        }
                    }
                />
                </span>
            }
        }
    }
}

/// Merkt sich die letzte gültige Antwort und den letzten gültigen Verlauf; beim Erkunden
/// bleiben sie stehen, wenn ein Schritt scheitert.
fn merke_gueltiges(
    frage: Memo<Frage>,
    antwort: Resource<Option<Result<Result<protokoll::Antwort, FrageFehler>, ServerFnError>>>,
    ergebnis: Resource<crate::verlauf::Verlaufsergebnis>,
    erkunden: Erkunden,
) {
    Effect::new(move |_| {
        // Veraltete Antworten verwirft die Ressource; die eingetroffene gehört also zur
        // Frage der Adresse.
        match antwort.get() {
            Some(Some(Ok(Ok(a)))) => {
                let f = frage.get_untracked();
                if let Some(w) = use_context::<crate::faelle::Fallwechsel>() {
                    let neu = erkunden.letzte_antwort.with_untracked(|v| match v {
                        Some(v) if erkunden.aktiv.get_untracked() => {
                            crate::faelle::gewechselt(v, &a)
                        }
                        Some(_) | None => Vec::new(),
                    });
                    w.0.set(neu);
                }
                erkunden.gueltige_frage.set_value(Some(f.clone()));
                erkunden.letzte_antwort.set(Some(a));
                erkunden.eingetroffen.set(Some((f, None)));
            }
            Some(Some(Ok(Err(fehler)))) => {
                erkunden
                    .eingetroffen
                    .set(Some((frage.get_untracked(), Some(fehler))));
            }
            _ => {}
        }
    });
    Effect::new(move |_| {
        if let Some(Some(Ok(Ok(v)))) = ergebnis.get() {
            erkunden.letzter_verlauf.set(Some(v));
        }
    });
}

/// Zeigt links die Frage mit aufgeklapptem Abschnitt „Optimierung“ und setzt den Fokus auf
/// die Wahl des Ziels. Nur in einem Ereignis im Browser aufrufen.
pub(crate) fn zeige_optimierung() {
    use web_sys::wasm_bindgen::JsCast as _;
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    if let Ok(Some(reiter)) = doc.query_selector("[data-links=frage]")
        && let Ok(reiter) = reiter.dyn_into::<web_sys::HtmlElement>()
    {
        reiter.click();
    }
    if let Ok(Some(abschnitt)) = doc.query_selector("details[data-abschnitt=optimierung]") {
        let _ = abschnitt.set_attribute("open", "");
        abschnitt.scroll_into_view();
        if let Ok(Some(ziel)) = abschnitt.query_selector("select, input")
            && let Ok(ziel) = ziel.dyn_into::<web_sys::HtmlElement>()
        {
            let _ = ziel.focus();
        }
    }
}
