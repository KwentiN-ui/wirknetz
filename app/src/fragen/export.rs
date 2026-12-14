//! JSON-Export der Plots: die Daten eines Verlaufs (über eine Größe oder über `x`/`t`) als
//! Datei, zum Weiterverarbeiten in anderen Werkzeugen. Die Schlüssel sind englisch und
//! fest; Texte (Beschreibungen, Hinweise) stehen in der Sprache der Oberfläche. Zahlen in
//! der Einheit ihrer Größe; nicht rechenbare Werte sind `null`.
//!
//! Der Aufbau ([`verlauf_json`], [`lauf_json`]) ist rein und getestet; [`JsonKnopf`]
//! öffnet den Speicherdialog des Systems.

use dioxus::prelude::*;
use protokoll::{
    Bandgroesse, Bandherkunft, GroesseName, Kreuzung, Laufband, Laufbewertung, Laufbild, Markenart,
    Nachweiswert, Schlauchantwort, Stelle, VerlaufAntwort, VerlaufEnde, Verzeichnis, Wirkform,
};
use serde_json::{Value, json};

/// Setzt einen Schlüssel eines Objekts.
fn setze(objekt: &mut Value, schluessel: &str, wert: Value) {
    if let Some(o) = objekt.as_object_mut() {
        o.insert(schluessel.to_owned(), wert);
    }
}

/// Name, Einheit und Beschreibung einer Größe.
fn groesse(v: &Verzeichnis, name: &GroesseName) -> Value {
    let info = v.groesse(name);
    json!({
        "name": name.als_str(),
        "unit": info.map_or("", |i| i.einheit.as_str()),
        "description": info.map_or("", |i| i.beschreibung.as_str()),
    })
}

/// Eine Größe mit ihren Werten.
fn reihe(v: &Verzeichnis, name: &GroesseName, werte: &[f64]) -> Value {
    let mut r = groesse(v, name);
    setze(&mut r, "values", json!(werte));
    r
}

fn wirkform(f: Wirkform) -> &'static str {
    match f {
        Wirkform::Exponent => "exponent",
        Wirkform::RelativJeEinheit => "relative_per_unit",
        Wirkform::EinheitenJeRelativ => "units_per_relative",
        Wirkform::Steigung => "slope",
    }
}

/// Stelle im Verlauf als Wert der Größe der x-Achse.
fn x_von(v: &VerlaufAntwort, s: Stelle) -> f64 {
    s.x(v.punkte.get(v.ort).map_or(1.0, |p| p.x))
}

fn kreuzung(v: &VerlaufAntwort, k: Kreuzung) -> Value {
    match k {
        Kreuzung::Bei(s) => json!({ "at": x_von(v, s) }),
        Kreuzung::Zwischen { innen, aussen } => {
            json!({ "between": [x_von(v, innen), x_von(v, aussen)] })
        }
        Kreuzung::KeinUebergangImVerlauf => Value::Null,
    }
}

fn ende(v: &VerlaufAntwort, e: &VerlaufEnde, oben: bool) -> Value {
    match super::verlauf::saetze::ende_text(v, e, oben) {
        Some(text) => json!({
            "label": super::verlauf::saetze::ende_marke(e),
            "text": text,
        }),
        None => json!("complete"),
    }
}

/// Je gesuchter Größe ihre Reihe mit Einfluss, Band und Hinweisen.
fn verlauf_reihen(v: &VerlaufAntwort, schlauch: Option<&Schlauchantwort>) -> Vec<Value> {
    let verz = &v.verzeichnis;
    v
        .gesucht
        .iter()
        .enumerate()
        .map(|(k, g)| {
            let werte: Vec<f64> = v
                .punkte
                .iter()
                .map(|p| p.werte.get(k).copied().unwrap_or(f64::NAN))
                .collect();
            let mut r = reihe(verz, g, &werte);
            let form = v
                .punkte
                .get(v.ort)
                .and_then(|p| p.einfluesse.get(k))
                .map(|e| e.form);
            setze(&mut r, "influence", json!({
                "form": form.map(wirkform),
                "values": v.punkte.iter().map(|p| p.einfluesse.get(k).map(|e| e.wert)).collect::<Vec<_>>(),
            }));
            if let Some(s) = schlauch {
                let (stellen, unten, oben): (Vec<f64>, Vec<Option<f64>>, Vec<Option<f64>>) = s
                    .punkte
                    .iter()
                    .map(|(x, b)| {
                        let band = b.gesucht(g);
                        (
                            *x,
                            band.and_then(|b| b.kleinster.as_ref()).map(|e| e.wert),
                            band.and_then(|b| b.groesster.as_ref()).map(|e| e.wert),
                        )
                    })
                    .fold((vec![], vec![], vec![]), |(mut a, mut b, mut c), (x, u, o)| {
                        a.push(x);
                        b.push(u);
                        c.push(o);
                        (a, b, c)
                    });
                setze(&mut r, "band", json!({ "x": stellen, "lower": unten, "upper": oben }));
            }
            setze(&mut r, "notes", json!(super::verlauf::saetze::saetze(v, k)));
            r
        })
        .collect()
}

/// Der Verlauf gesuchter Größen über einer bekannten (Werkzeug „Verlauf“), mit dem Band
/// der Unschärfe, wenn es gezeigt wird.
#[must_use]
pub fn verlauf_json(v: &VerlaufAntwort, schlauch: Option<&Schlauchantwort>) -> Value {
    let verz = &v.verzeichnis;
    let xs: Vec<f64> = v.punkte.iter().map(|p| p.x).collect();
    let series = verlauf_reihen(v, schlauch);
    let checks: Vec<Value> = v
        .nachweise
        .iter()
        .enumerate()
        .map(|(j, n)| {
            let werte: Vec<Option<f64>> = v
                .punkte
                .iter()
                .map(|p| match p.nachweise.get(j) {
                    Some(Nachweiswert::Auslastung(a) | Nachweiswert::Abstand(a)) => Some(*a),
                    Some(Nachweiswert::NichtBewertbar) | None => None,
                })
                .collect();
            let mass = match super::verlauf::saetze::grenzmass(v, j) {
                super::verlauf::saetze::Grenzmass::Auslastung => "utilisation",
                super::verlauf::saetze::Grenzmass::Abstand => "margin",
            };
            let uebergang = v.uebergaenge.iter().find(|u| &u.block == n);
            json!({
                "name": n.to_string(),
                "measure": mass,
                "values": werte,
                "limit_crossing": uebergang.map(|u| json!({
                    "lower": kreuzung(v, u.unten),
                    "upper": kreuzung(v, u.oben),
                })),
            })
        })
        .collect();
    let faelle: Vec<Value> = v
        .fallbloecke
        .iter()
        .enumerate()
        .map(|(i, b)| {
            json!({
                "block": b.to_string(),
                "cases": v.punkte.iter().map(|p| p.faelle.get(i).map(ToString::to_string)).collect::<Vec<_>>(),
            })
        })
        .collect();
    let wechsel: Vec<Value> = v
        .fallwechsel
        .iter()
        .map(|w| {
            json!({
                "block": w.block.to_string(),
                "x": x_von(v, w.stelle),
                "from": w.von.to_string(),
                "to": w.nach.to_string(),
            })
        })
        .collect();
    json!({
        "kind": "plot_over_quantity",
        "x": reihe(verz, &v.ueber, &xs),
        "location_index": v.ort,
        "series": series,
        "checks": checks,
        "cases": faelle,
        "case_changes": wechsel,
        "ends": {
            "lower": ende(v, &v.ende_unten, false),
            "upper": ende(v, &v.ende_oben, true),
        },
    })
}

fn markenart(a: Markenart) -> &'static str {
    match a {
        Markenart::Groesster => "max",
        Markenart::Kleinster => "min",
        Markenart::OrtGroesster => "argmax",
        Markenart::OrtKleinster => "argmin",
        Markenart::Erste => "first",
        Markenart::Sprung => "jump",
    }
}

fn herkunft(h: Bandherkunft) -> &'static str {
    match h {
        Bandherkunft::Unsicher => "uncertain",
        Bandherkunft::Bereich => "range",
    }
}

/// Die Verläufe über einer Laufgröße (Werkzeug „Verläufe“), mit Band, wenn es eins gibt.
#[must_use]
pub fn lauf_json(
    bild: &Laufbild,
    verz: &Verzeichnis,
    band: Option<(&Laufband, &[Bandgroesse])>,
) -> Value {
    let laufband = band.map(|(b, _)| b);
    let series: Vec<Value> = bild
        .kurven
        .iter()
        .map(|k| {
            let mut r = reihe(verz, &k.feld, &k.werte);
            if let Some(b) = laufband.and_then(|b| b.kurven.iter().find(|b| b.feld == k.feld)) {
                setze(
                    &mut r,
                    "band",
                    json!({
                        "x": b.x, "lower": b.unten, "upper": b.oben,
                        "acting": b.wirkende.iter().map(GroesseName::als_str).collect::<Vec<_>>(),
                    }),
                );
            }
            r
        })
        .collect();
    let checks: Vec<Value> = bild
        .nachweise
        .iter()
        .map(|n| {
            let mut c = json!({
                "name": n.block.to_string(),
                "measure": match n.bewertung {
                    Laufbewertung::Auslastung => "utilisation",
                    Laufbewertung::Abstand => "margin",
                },
                "values": n.werte,
            });
            if let Some(b) = laufband.and_then(|b| b.nachweise.iter().find(|b| b.block == n.block))
            {
                setze(
                    &mut c,
                    "band",
                    json!({
                        "x": b.x, "lower": b.unten, "upper": b.oben,
                        "acting": b.wirkende.iter().map(GroesseName::als_str).collect::<Vec<_>>(),
                    }),
                );
            }
            c
        })
        .collect();
    let marks: Vec<Value> = bild
        .marken
        .iter()
        .map(|m| {
            json!({
                "block": m.block.to_string(),
                "kind": markenart(m.art),
                "series": m.feld.as_ref().map(GroesseName::als_str),
                "x": m.stelle,
                "quantity": m.groesse.as_ref().map(|(g, w)| {
                    let mut q = groesse(verz, g);
                    setze(&mut q, "value", json!(w));
                    q
                }),
            })
        })
        .collect();
    let bedingungen: Vec<Value> = bild
        .bedingungen
        .iter()
        .map(|b| {
            json!({
                "block": b.block.to_string(),
                "series": b.feld.als_str(),
                "derivative_order": b.ordnung,
                "x": b.stelle,
            })
        })
        .collect();
    json!({
        "kind": "plot_over_domain",
        "x": reihe(verz, &bild.lauf, &bild.x),
        "series": series,
        "checks": checks,
        "marks": marks,
        "conditions": bedingungen,
        "breakpoints": bild.bruchstellen,
        "band_quantities": band.map(|(_, kasten)| kasten_json(kasten, verz)),
    })
}

/// Die Größen, über deren Spannen das Band läuft, für den Export dazu.
#[must_use]
fn kasten_json(kasten: &[Bandgroesse], verz: &Verzeichnis) -> Value {
    kasten
        .iter()
        .map(|k| {
            let mut g = groesse(verz, &k.groesse);
            setze(&mut g, "from", json!(k.von));
            setze(&mut g, "to", json!(k.bis));
            setze(&mut g, "source", json!(herkunft(k.herkunft)));
            g
        })
        .collect()
}

/// Dateiname ohne Zeichen, die Dateisysteme stören.
#[must_use]
pub fn dateiname(teile: &[&str]) -> String {
    let roh = teile.join("_");
    let sauber: String = roh
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{sauber}.json")
}

/// Knopf „JSON exportieren“: baut die Daten beim Klick und speichert sie über den
/// Speicherdialog des Systems.
#[component]
pub fn JsonKnopf(name: String, daten: Callback<(), Value>) -> Element {
    let mut meldung = use_signal(|| None::<(bool, String)>);
    rsx! {
        span { class: "json-export",
            button {
                r#type: "button",
                class: "klein",
                title: t!("Die Daten dieses Plots als JSON-Datei speichern (Achsen, Reihen mit Name, Einheit und Beschreibung, Werte, Bänder, Marken)", "Save this plot's data as a JSON file (axes, series with name, unit and description, values, bands, marks)"),
                onclick: move |_| {
                    let wert = daten.call(());
                    let name = name.clone();
                    spawn(async move {
                        let Some(ziel) = rfd::AsyncFileDialog::new()
                            .set_title(t!("Plotdaten als JSON speichern", "Save plot data as JSON"))
                            .set_file_name(name)
                            .add_filter("JSON", &["json"])
                            .save_file()
                            .await
                        else {
                            return;
                        };
                        let pfad = ziel.path().to_path_buf();
                        let text = serde_json::to_string_pretty(&wert).unwrap_or_default();
                        meldung.set(Some(match std::fs::write(&pfad, text) {
                            Ok(()) => (true, t!(format!("Gespeichert: {}", pfad.display()), format!("Saved: {}", pfad.display()))),
                            Err(e) => (false, t!(format!("Nicht gespeichert: {e}"), format!("Not saved: {e}"))),
                        }));
                    });
                },
                {t!("JSON exportieren", "Export JSON")}
            }
            if let Some((gut, text)) = meldung() {
                span { class: if gut { "leise" } else { "meldung fehler" }, " {text}" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verlauf_hat_achse_reihen_und_einheiten() {
        let v = super::super::verlauf::szene::tests::beispiel();
        let j = verlauf_json(&v, None);
        let p = |pfad: &str| j.pointer(pfad).cloned().unwrap_or_default();
        assert_eq!(p("/kind"), "plot_over_quantity");
        assert_eq!(p("/x/name"), v.ueber.als_str());
        let n = Some(v.punkte.len());
        assert_eq!(p("/x/values").as_array().map(Vec::len), n);
        assert_eq!(
            p("/series/0/name"),
            v.gesucht.first().map_or("", GroesseName::als_str)
        );
        assert!(p("/series/0/unit").is_string() && p("/series/0/description").is_string());
        assert_eq!(p("/series/0/values").as_array().map(Vec::len), n);
        assert!(j.pointer("/series/0/band").is_none());
        assert!(serde_json::to_string(&j).is_ok());
    }

    #[test]
    fn dateiname_ist_sauber() {
        assert_eq!(
            dateiname(&["verlauf", "w(x)", "a.b"]),
            "verlauf_w_x__a_b.json"
        );
    }
}
