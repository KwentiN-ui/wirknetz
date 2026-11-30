//! Bereiche 2 und 3 der Abgleichseite: der Vorschlag mit seinen Freiheiten im Klartext und
//! das Bild Messung gegen Modell.

use leptos::prelude::*;
use protokoll::{
    AbgleichAntwort, Festlegung, Freiheit, GroesseName, Halt, Kurve, Rand, Stand, Verzeichnis,
};

use crate::achsen;
use crate::format::{mit_unschaerfe, zahl};
use crate::teile::{Meldung, MeldungArt, Rest, mit_einheit};

/// Anteil, ab dem eine Größe an einer Kombination beteiligt heißt (wie im Kern).
const BETEILIGT: f64 = 0.1;

fn einheit<'v>(verzeichnis: &'v Verzeichnis, name: &GroesseName) -> &'v str {
    verzeichnis.groesse(name).map_or("", |g| g.einheit.as_str())
}

fn rand(r: Rand) -> &'static str {
    match r {
        Rand::Unten => "unteren",
        Rand::Oben => "oberen",
    }
}

/// Halt einer freien Größe in Worten, mit Spanne `Wert · exp(±sigma_ln)`.
fn halt(h: Halt, wert: f64, einheit: &str) -> String {
    let spanne = |sigma: f64| {
        format!(
            "{} bis {}",
            mit_einheit(wert * (-sigma).exp(), einheit),
            mit_einheit(wert * sigma.exp(), einheit)
        )
    };
    match h {
        Halt::Fest { sigma_ln } => format!("fest, etwa {}", spanne(sigma_ln)),
        Halt::Schwach { sigma_ln } => format!("schwach, etwa {}", spanne(sigma_ln)),
        Halt::Unbestimmt => {
            "unbestimmt: die Daten legen den Wert allein nicht fest, siehe Freiheiten".to_owned()
        }
        Halt::OhneStreuung => "Streuung nicht schätzbar, zu wenige Messwerte".to_owned(),
        Halt::AmRand { rand: r } => format!("am {} Rand des Bereichs", rand(r)),
    }
}

/// Namen als Aufzählung: "a", "a und b", "a, b und c".
fn aufzaehlung(namen: &[String]) -> String {
    match namen {
        [] => String::new(),
        [eins] => eins.clone(),
        [vorne @ .., letzter] => format!("{} und {letzter}", vorne.join(", ")),
    }
}

/// Kombination als Potenzprodukt, etwa `E^+0.71 · b^−0.71`.
fn potenzprodukt(anteile: &[(&GroesseName, f64)]) -> String {
    anteile
        .iter()
        .map(|(g, a)| {
            let zeichen = if *a < 0.0 { "−" } else { "+" };
            format!("{g}^{zeichen}{:.2}", a.abs())
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Kombination der beteiligten Größen: bei zwei gleich starken `a/b` oder `a·b`, sonst
/// als Potenzprodukt.
fn kombination(beteiligt: &[(&GroesseName, f64)]) -> String {
    match beteiligt {
        [(erste, x), (zweite, y)] if (x.abs() - y.abs()).abs() < BETEILIGT => {
            if x * y < 0.0 {
                format!("{erste}/{zweite}")
            } else {
                format!("{erste}·{zweite}")
            }
        }
        _ => potenzprodukt(beteiligt),
    }
}

/// Eine Freiheit im Klartext.
fn freiheit(freiheit: &Freiheit) -> String {
    let beteiligt: Vec<(&GroesseName, f64)> = freiheit
        .anteile
        .iter()
        .filter(|(_, a)| a.abs() > BETEILIGT)
        .map(|(g, a)| (g, *a))
        .collect();
    let namen: Vec<String> = beteiligt.iter().map(|(g, _)| g.to_string()).collect();
    let kombi = kombination(&beteiligt);
    match freiheit.festlegung {
        Festlegung::Unbestimmt => match beteiligt.as_slice() {
            [(g, _)] => format!("Die Daten legen {g} nicht fest; der Wert bleibt, wie gestartet."),
            _ => format!(
                "Die Daten legen {} nur gemeinsam fest: {kombi} bleibt, wie gestartet.",
                aufzaehlung(&namen)
            ),
        },
        Festlegung::Bestimmt { sigma_ln } => format!(
            "{kombi} ist auf etwa Faktor {} festgelegt.",
            zahl(sigma_ln.exp())
        ),
        Festlegung::OhneStreuung => {
            format!("{kombi} ist festgelegt; Streuung nicht schätzbar, zu wenige Messwerte.")
        }
    }
}

fn stand(s: Stand) -> &'static str {
    match s {
        Stand::Innerhalb => "innerhalb der Unschärfe",
        Stand::Ausserhalb => "außerhalb der Unschärfe",
        Stand::OhneUnschaerfe => "ohne Unschärfe",
    }
}

fn prozent(x: f64) -> String {
    format!("{:+.1} %", x * 100.0)
}

/// Hinweise zum Vorschlag: aufhaltende Bereiche, wirkungslose eingestellte Spalten.
fn hinweise(antwort: &AbgleichAntwort) -> impl IntoView + use<> {
    let begrenzt = antwort
        .begrenzt_durch
        .iter()
        .map(|b| {
            let text = format!(
                "Aufgehalten durch den Bereich von {} (am {} Rand): Das beste Ergebnis liegt womöglich jenseits.",
                b.groesse,
                rand(b.rand)
            );
            view! { <Meldung art=MeldungArt::Hinweis text/> }
        })
        .collect_view();
    let wirkungslos = (!antwort.wirkungslos.is_empty()).then(|| {
        let namen: Vec<String> = antwort.wirkungslos.iter().map(ToString::to_string).collect();
        let text = if namen.len() == 1 {
            format!(
                "Die eingestellte Spalte {} wirkt auf keine gemessene: Ihre Werte gehen in den Abgleich nicht ein.",
                namen.join("")
            )
        } else {
            format!(
                "Die eingestellten Spalten {} wirken auf keine gemessene: Ihre Werte gehen in den Abgleich nicht ein.",
                namen.join(", ")
            )
        };
        view! { <Meldung art=MeldungArt::Hinweis text/> }
    });
    view! { {begrenzt} {wirkungslos} }
}

/// Bereich 2: Vorschlag, Freiheiten, Zeilen.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos-Komponenten erhalten ihre Eigenschaften als Wert"
)]
#[component]
pub fn ErgebnisBereich(antwort: AbgleichAntwort) -> impl IntoView {
    let v = &antwort.verzeichnis;
    let freie = antwort
        .freie
        .iter()
        .map(|f| {
            let e = einheit(v, &f.groesse);
            view! {
                <tr>
                    <td class="name">{f.groesse.to_string()}</td>
                    <td class="zahl">{mit_einheit(f.start, e)}</td>
                    <td class="zahl vorschlag">{mit_einheit(f.wert, e)}</td>
                    <td class="zahl">{zahl(f.wert / f.start)}</td>
                    <td>{halt(f.halt, f.wert, e)}</td>
                </tr>
            }
        })
        .collect_view();
    let gesamt = if antwort.gewichtet {
        format!(
            "Gewichtet mit den Unschärfen: Summe der normierten Restquadrate {}, mittlerer Rest in ln {}, {} Auswertungen.",
            zahl(antwort.summe_normiert),
            zahl(antwort.rms_ln),
            antwort.auswertungen
        )
    } else {
        format!(
            "Ohne Unschärfen, Streuung aus den Resten geschätzt: mittlerer Rest in ln {}, {} Auswertungen.",
            zahl(antwort.rms_ln),
            antwort.auswertungen
        )
    };
    let hinweise = hinweise(&antwort);
    let freiheiten = antwort
        .freiheiten
        .iter()
        .map(|f| {
            let offen = f.festlegung == Festlegung::Unbestimmt;
            view! { <li class:offen=offen>{freiheit(f)}</li> }
        })
        .collect_view();
    let zeilen = antwort
        .vergleiche
        .eintraege()
        .iter()
        .map(|z| {
            let e = einheit(v, &z.groesse);
            let ausserhalb = z.stand == Stand::Ausserhalb;
            view! {
                <tr class:ausserhalb=ausserhalb>
                    <td class="zahl">{z.zeile}</td>
                    <td class="name">{z.groesse.to_string()}</td>
                    <td class="zahl">{mit_einheit(z.messung, e)}</td>
                    <td class="zahl">{mit_einheit(z.modell, e)}</td>
                    <td class="zahl">{prozent(z.abweichung)}</td>
                    <td>{stand(z.stand)}</td>
                </tr>
            }
        })
        .collect_view();
    let gezeigt = antwort.vergleiche.eintraege().len();
    let alle = antwort.vergleiche.gesamt();
    let frage = crate::api::adresse(&antwort.als_frage);
    view! {
        <p class="rest">"Vorschlag aus den Daten, nicht eingegeben. Die Werte gelten mit den Freiheiten darunter."</p>
        <table>
            <thead><tr><th>"Größe"</th><th>"Start"</th><th>"Wert"</th><th>"Faktor"</th><th>"Halt"</th></tr></thead>
            <tbody>{freie}</tbody>
        </table>
        <p class="rest">{gesamt}</p>
        {hinweise}
        <h3>"Freiheiten"</h3>
        <ul class="freiheiten">{freiheiten}</ul>
        <h3>"Zeilen"</h3>
        <table>
            <thead><tr><th>"Zeile"</th><th>"Größe"</th><th>"Messung"</th><th>"Modell"</th><th>"Abweichung"</th><th>"Stand"</th></tr></thead>
            <tbody>{zeilen}</tbody>
        </table>
        <Rest gezeigt gesamt=alle/>
        <p><a class="knopf" href=frage>"Als Frage öffnen"</a></p>
    }
}

/// Bereich 3: je gemessener Spalte ein Bild.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos-Komponenten erhalten ihre Eigenschaften als Wert"
)]
#[component]
pub fn AbgleichBild(antwort: AbgleichAntwort) -> impl IntoView {
    antwort
        .kurven
        .iter()
        .map(|k| kurvenbild(k, &antwort.verzeichnis))
        .collect_view()
}

const BREITE: f64 = 560.0;
const HOEHE: f64 = 320.0;
const LINKS: f64 = 70.0;
const RECHTS: f64 = 20.0;
const OBEN: f64 = 28.0;
const UNTEN: f64 = 45.0;

/// Bereich `[min, max]` mit Rand; gleiche Grenzen werden auseinandergezogen.
fn spanne(werte: impl Iterator<Item = f64>) -> (f64, f64) {
    let (lo, hi) = werte.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
        (lo.min(x), hi.max(x))
    });
    if !lo.is_finite() || !hi.is_finite() {
        return (0.0, 1.0);
    }
    let rand = if hi > lo {
        (hi - lo) * 0.05
    } else {
        lo.abs().max(1.0) * 0.1
    };
    (lo - rand, hi + rand)
}

fn kurvenbild(k: &Kurve, v: &Verzeichnis) -> AnyView {
    let x_titel = k.x.as_ref().map_or_else(
        || "Zeile".to_owned(),
        |x| match einheit(v, x) {
            "" | "1" => x.to_string(),
            e => format!("{x} [{e}]"),
        },
    );
    let y_titel = match einheit(v, &k.y) {
        "" | "1" => k.y.to_string(),
        e => format!("{} [{e}]", k.y),
    };
    let (x0, x1) = spanne(k.punkte.iter().map(|p| p.x));
    let (y0, y1) = spanne(k.punkte.iter().flat_map(|p| {
        let u = p.unschaerfe.unwrap_or(0.0);
        [p.messung - u, p.messung + u, p.modell]
    }));
    let px = move |x: f64| LINKS + (x - x0) / (x1 - x0) * (BREITE - LINKS - RECHTS);
    let py = move |y: f64| HOEHE - UNTEN - (y - y0) / (y1 - y0) * (HOEHE - OBEN - UNTEN);
    let linie: String = k
        .punkte
        .iter()
        .map(|p| format!("{:.1},{:.1}", px(p.x), py(p.modell)))
        .collect::<Vec<_>>()
        .join(" ");
    let punkte = k
        .punkte
        .iter()
        .map(|p| {
            let (x, y) = (px(p.x), py(p.messung));
            let balken = p.unschaerfe.map(|u| {
                view! { <line class="unschaerfe" x1=x y1=py(p.messung - u) x2=x y2=py(p.messung + u)/> }
            });
            let titel = format!(
                "{} = {}: gemessen {}, Modell {}",
                k.x.as_ref().map_or_else(|| "Zeile".to_owned(), ToString::to_string),
                zahl(p.x),
                p.unschaerfe
                    .map_or_else(|| zahl(p.messung), |u| mit_unschaerfe(p.messung, u)),
                zahl(p.modell)
            );
            view! {
                <g class="messpunkt">
                    <title>{titel}</title>
                    {balken}
                    <circle cx=x cy=y r="3.5"/>
                </g>
            }
        })
        .collect_view();
    let hinweis = (k.gesamt > k.punkte.len()).then(|| {
        view! {
            <p class="rest">{format!("{} von {} Punkten gezeichnet, gleichmäßig ausgedünnt.", k.punkte.len(), k.gesamt)}</p>
        }
    });
    let unten = HOEHE - UNTEN;
    let senkrecht = achsen::linear(x0, x1).into_iter().map(|t| {
        let x = px(t.wert);
        view! {
            <line class="gitter" x1=x y1=OBEN x2=x y2=unten/>
            <text x=x y=unten + 16.0 text-anchor="middle">{t.text}</text>
        }
    });
    let waagerecht = achsen::linear(y0, y1).into_iter().map(|t| {
        let y = py(t.wert);
        view! {
            <line class="gitter" x1=LINKS y1=y x2=BREITE - RECHTS y2=y/>
            <text x=LINKS - 6.0 y=y + 4.0 text-anchor="end">{t.text}</text>
        }
    });
    let gitter = view! { {senkrecht.collect_view()} {waagerecht.collect_view()} };
    view! {
        <div class="bild kurve">
            <svg
                width=BREITE
                height=HOEHE
                viewBox=format!("0 0 {BREITE} {HOEHE}")
                role="img"
                aria-label=format!("{} über {}: Messung und Modell", k.y, x_titel)
            >
                <line class="achse" x1=LINKS y1=unten x2=BREITE - RECHTS y2=unten/>
                <line class="achse" x1=LINKS y1=OBEN x2=LINKS y2=unten/>
                {gitter}
                <text x=(LINKS + BREITE - RECHTS) / 2.0 y=HOEHE - 8.0 text-anchor="middle">{x_titel.clone()}</text>
                <text x=LINKS y=OBEN - 6.0 text-anchor="start">{y_titel}</text>
                <polyline class="modell" points=linie/>
                {punkte}
            </svg>
            <p class="rest">"Punkte: Messung mit Unschärfe. Linie: Modell am Abgleich, durch die Zeilenwerte."</p>
            {hinweis}
        </div>
    }
    .into_any()
}
