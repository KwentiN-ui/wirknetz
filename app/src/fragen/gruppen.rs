//! Gruppen der Frage je Teil: Größen eines Teils (`s1.T`, `s1.n`) stehen in der Tabelle
//! unter einem Kopf „Teil s1 : Stufe“ mit Zusammenfassung, zuklappbar, und einer Rolle für
//! das ganze Teil: wie ein Punkt, wählbare gesucht, oder wie ein anderes Teil desselben
//! Bausteins. Gespeichert wird weiter Größe für Größe.
//!
//! Die Regeln hier sind rein (auf [`Fragestand`]); das Bauteil [`Gruppenkopf`] holt das
//! Formular des Teils aus `dienst` und verdrahtet sie.

use dioxus::prelude::*;
use protokoll::{
    Art, DateiPfad, Liste, Ordnerstand, PFAD_TRENNER, PunktInfo, PunktName, Rolle, Teilform,
    TeilformAnfrage,
};

use super::{Fragelage, Fragestand};
use crate::arbeit::{Abfrage, use_abfrage};
use crate::projekt::OrdnerZeiger;

/// Die Gruppe eines Namens: der Teilpfad davor (`s1` für `s1.T`, `p.s1` für `p.s1.T`),
/// leer auf der obersten Ebene.
#[must_use]
pub fn gruppe_von(name: &str) -> &str {
    name.rsplit_once(PFAD_TRENNER).map_or("", |(g, _)| g)
}

/// Die Gruppen der Frage in der Reihenfolge, in der ihre Größen zuerst vorkommen.
#[must_use]
pub fn gruppen(stand: &Fragestand) -> Vec<String> {
    let mut alle: Vec<String> = Vec::new();
    for e in &stand.frage.groessen {
        let g = gruppe_von(e.groesse.als_str());
        if !alle.iter().any(|x| x == g) {
            alle.push(g.to_owned());
        }
    }
    alle
}

/// Ob die Tabelle gruppiert wird: sobald eine Größe in einem Teil steht.
#[must_use]
pub fn gruppiert(gruppen: &[String]) -> bool {
    gruppen.iter().any(|g| !g.is_empty())
}

/// Bekannte (auch über Bereich) und gesuchte Größen der Gruppe.
#[must_use]
pub fn zaehle(stand: &Fragestand, gruppe: &str) -> (usize, usize) {
    stand
        .frage
        .groessen
        .iter()
        .filter(|e| gruppe_von(e.groesse.als_str()) == gruppe)
        .fold((0, 0), |(b, g), e| match e.rolle {
            Rolle::Bekannt(_) => (b + 1, g),
            Rolle::Gesucht => (b, g + 1),
            Rolle::Frei => (b, g),
        })
}

/// „wie Punkt p“: Die Eingänge des Punkts in dieser Gruppe werden bekannt mit seinem Wert,
/// seine Wahlen in der Gruppe gelten; ohne Startpunkt wird er Startpunkt.
pub fn wie_punkt(stand: &mut Fragestand, gruppe: &str, punkt: &PunktInfo) {
    for pw in punkt
        .werte
        .iter()
        .filter(|pw| !pw.folge && gruppe_von(pw.groesse.name.als_str()) == gruppe)
    {
        stand.nimm_auf(
            pw.groesse.name.clone(),
            Rolle::Bekannt(format!("{}", pw.wert)),
        );
    }
    for w in punkt
        .wahlen
        .iter()
        .filter(|w| gruppe_von(w.auswahl.als_str()) == gruppe)
    {
        stand.frage.waehle(w.clone());
    }
    if stand.frage.start.is_none() {
        stand.frage.start = Some(punkt.name.clone());
    }
}

/// „wählbar gesucht“: Die wählbaren Größen des Teils werden gesucht, die übrigen Eingänge
/// bekannt mit dem Wert aus dem Punkt des Formulars.
pub fn waehlbar_gesucht(stand: &mut Fragestand, form: &Teilform) {
    for e in &form.eingaben {
        if e.info.art == Art::Waehlbar {
            stand.nimm_auf(e.info.name.clone(), Rolle::Gesucht);
        } else if let Some(t) = e.text.as_ref().filter(|_| !e.folge) {
            stand.nimm_auf(e.info.name.clone(), Rolle::Bekannt(t.clone()));
        }
    }
}

/// Rolle, Wert und Spanne einer Größe, unter ihrem Namen im Teil.
type Muster = (String, Rolle, Option<(String, String)>);

/// „wie Teil x“: Rollen, Werte und Spannen der Größen von `von` gelten unter demselben
/// Namen im Teil des Formulars.
pub fn wie_teil(stand: &mut Fragestand, von: &str, form: &Teilform) {
    let vorne = format!("{von}{PFAD_TRENNER}");
    let muster: Vec<Muster> = stand
        .frage
        .groessen
        .iter()
        .filter_map(|e| {
            let innen = e.groesse.als_str().strip_prefix(&vorne)?;
            if innen.contains(PFAD_TRENNER) {
                return None;
            }
            let spanne = stand
                .bereich(&e.groesse)
                .map(|b| (b.von.clone(), b.bis.clone()));
            Some((innen.to_owned(), e.rolle.clone(), spanne))
        })
        .collect();
    for (innen, rolle, spanne) in muster {
        let Some(name) = form
            .eingaben
            .iter()
            .chain(&form.ergebnisse)
            .find(|f| f.innen == innen)
            .map(|f| f.info.name.clone())
        else {
            continue;
        };
        stand.nimm_auf(name.clone(), rolle);
        stand.frage.bereiche.retain(|b| b.groesse != name);
        if let Some((von, bis)) = spanne {
            stand.frage.bereiche.push(protokoll::Bereichsangabe {
                groesse: name,
                von,
                bis,
            });
        }
    }
}

/// Schlüssel für das Formular eines Teils.
type FormSchluessel = (
    OrdnerZeiger,
    DateiPfad,
    String,
    Option<PunktName>,
    Ordnerstand,
);

fn hole_form((ordner, datei, teil, punkt, _): FormSchluessel) -> Option<Teilform> {
    ordner
        .0
        .bestand()
        .teilform(&TeilformAnfrage { datei, teil, punkt })
        .ok()
}

/// Was die Rollenwahl einer Gruppe auslösen kann (Wert der Option).
fn wahl_ausfuehren(
    stand: &mut Fragestand,
    gruppe: &str,
    wert: &str,
    punkte: &Liste<PunktInfo>,
    form: Option<&Teilform>,
) {
    if let Some(p) = wert.strip_prefix("punkt:") {
        if let Some(punkt) = punkte.eintraege().iter().find(|x| x.name.als_str() == p) {
            wie_punkt(stand, gruppe, punkt);
        }
    } else if wert == "waehlbar" {
        if let Some(f) = form {
            waehlbar_gesucht(stand, f);
        }
    } else if let (Some(v), Some(f)) = (wert.strip_prefix("teil:"), form) {
        wie_teil(stand, v, f);
    }
}

/// Der Kopf einer Gruppe: Titel, Zusammenfassung, Auf/Zu und die Rolle für das ganze Teil.
#[component]
pub fn Gruppenkopf(
    gruppe: String,
    stand: Fragestand,
    punkte: Liste<PunktInfo>,
    zu: bool,
    onumklappen: EventHandler<()>,
) -> Element {
    let lage = Fragelage::hole();
    let g_form = gruppe.clone();
    let form = use_abfrage(
        move || {
            if g_form.is_empty() {
                return None;
            }
            let o = lage.offen()?;
            let start = lage.stand().and_then(|s| s.frage.start);
            Some((o.ordner, o.datei, g_form.clone(), start, lage.ordnerstand()))
        },
        |k: Option<FormSchluessel>| k.and_then(hole_form),
    );
    let form = match &*form.read() {
        Abfrage::Da(f) => f.clone(),
        Abfrage::Laeuft | Abfrage::Ausgefallen => None,
    };
    let titel = match (gruppe.is_empty(), &form) {
        (true, _) => t!("Oberste Ebene", "Top level").to_owned(),
        (false, Some(f)) => t!(
            format!("Teil {gruppe} : {}", f.baustein),
            format!("Part {gruppe} : {}", f.baustein)
        ),
        (false, None) => t!(format!("Teil {gruppe}"), format!("Part {gruppe}")),
    };
    let (bekannt, gesucht) = zaehle(&stand, &gruppe);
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
    let summe = teile.join(" · ");
    let geschwister: Vec<String> = form
        .as_ref()
        .map(|f| {
            f.geschwister
                .iter()
                .filter(|x| **x != gruppe)
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let punktnamen: Vec<String> = punkte
        .eintraege()
        .iter()
        .map(|p| p.name.to_string())
        .collect();
    let mut auswahl = use_signal(String::new);
    rsx! {
        div { class: "teilgruppe-kopf",
            button {
                r#type: "button",
                class: "teilgruppe-umklappen",
                title: t!("Gruppe zu- oder aufklappen", "Collapse or expand the group"),
                onclick: move |_| onumklappen.call(()),
                if zu { "▸ " } else { "▾ " }
                span { class: "teilgruppe-titel", "{titel}" }
            }
            span { class: "leise teilgruppe-summe", "{summe}" }
            select {
                class: "teilrolle",
                title: t!("Eine Rolle für das ganze Teil; gespeichert wird Größe für Größe.", "One role for the whole part; it is stored quantity by quantity."),
                value: "{auswahl}",
                onchange: {
                    let gruppe = gruppe.clone();
                    move |e: Event<FormData>| {
                        let wert = e.value();
                        let (gruppe, punkte, form) = (gruppe.clone(), punkte.clone(), form.clone());
                        lage.aendere(move |s| wahl_ausfuehren(s, &gruppe, &wert, &punkte, form.as_ref()));
                        // Zurück auf „Rolle …“: Die Wahl ist eine Handlung, kein Zustand.
                        auswahl.set(String::new());
                    }
                },
                option { value: "", selected: true,
                    if gruppe.is_empty() { {t!("Rolle für die Ebene …", "Role for the level …")} } else { {t!("Rolle für das Teil …", "Role for the part …")} }
                }
                for p in punktnamen {
                    option { key: "punkt-{p}", value: "punkt:{p}", {t!(format!("wie Punkt {p}"), format!("as point {p}"))} }
                }
                if !gruppe.is_empty() {
                    option { value: "waehlbar", {t!("Entwurfsgrößen gesucht", "design variables sought")} }
                }
                for x in geschwister {
                    option { key: "teil-{x}", value: "teil:{x}", {t!(format!("wie {x}"), format!("as {x}"))} }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protokoll::{
        Eintrag, GroesseInfo, GroesseName, Herkunft, Laufrolle, ModellName, PunktWert, Rechenstand,
        Teilfeld, Wertart, Wertemenge,
    };

    fn g(n: &str) -> GroesseName {
        GroesseName::neu(n)
    }

    fn info(n: &str, art: Art) -> GroesseInfo {
        GroesseInfo {
            name: g(n),
            einheit: "1".into(),
            art,
            beschreibung: String::new(),
            bereich: None,
            wertart: Wertart::Positiv,
            herkunft: Herkunft::default(),
            menge: Wertemenge::default(),
            anschluss: false,
            lauf: Laufrolle::Keine,
            formel: None,
        }
    }

    fn stand(eintraege: &[(&str, Rolle)]) -> Fragestand {
        let mut s = Fragestand::leer(ModellName::neu("m"));
        s.frage.groessen = eintraege
            .iter()
            .map(|(n, r)| Eintrag {
                groesse: g(n),
                rolle: r.clone(),
            })
            .collect();
        s
    }

    fn feld(teil: &str, innen: &str, art: Art, text: Option<&str>) -> Teilfeld {
        Teilfeld {
            info: info(&format!("{teil}.{innen}"), art),
            innen: innen.into(),
            text: text.map(Into::into),
            wert: None,
            folge: false,
        }
    }

    fn form(teil: &str, eingaben: Vec<Teilfeld>) -> Teilform {
        Teilform {
            rechenstand: Rechenstand::default(),
            teil: teil.into(),
            baustein: "Stufe".into(),
            punkte: Vec::new(),
            punkt: None,
            eingaben,
            ergebnisse: Vec::new(),
            nachweise: Vec::new(),
            auswahlen: Vec::new(),
            geschwister: Vec::new(),
            bearbeitbar: true,
            hinweis: None,
        }
    }

    #[test]
    fn gruppen_nach_teilpfad_in_reihenfolge() {
        assert_eq!(gruppe_von("p.s1.T"), "p.s1");
        assert_eq!(gruppe_von("S"), "");
        let s = stand(&[
            ("s1.T", Rolle::Gesucht),
            ("L", Rolle::Bekannt("2".into())),
            ("s1.n", Rolle::Bekannt("3".into())),
            ("s2.T", Rolle::Frei),
        ]);
        assert_eq!(gruppen(&s), vec!["s1", "", "s2"]);
        assert!(gruppiert(&gruppen(&s)));
        assert_eq!(zaehle(&s, "s1"), (1, 1));
        assert!(!gruppiert(&gruppen(&stand(&[("L", Rolle::Gesucht)]))));
    }

    #[test]
    fn wie_punkt_nur_fuer_die_gruppe() {
        let mut s = stand(&[("s1.T", Rolle::Gesucht)]);
        let punkt = PunktInfo {
            name: PunktName::neu("P1"),
            werte: vec![
                PunktWert {
                    groesse: info("s1.n", Art::Abzudecken),
                    wert: 50.0,
                    folge: false,
                },
                PunktWert {
                    groesse: info("s2.n", Art::Abzudecken),
                    wert: 60.0,
                    folge: false,
                },
            ],
            wahlen: Vec::new(),
        };
        wie_punkt(&mut s, "s1", &punkt);
        assert_eq!(
            s.eintrag(&g("s1.n")).map(|e| &e.rolle),
            Some(&Rolle::Bekannt("50".into()))
        );
        assert!(s.eintrag(&g("s2.n")).is_none());
        assert_eq!(s.frage.start, Some(PunktName::neu("P1")));
    }

    #[test]
    fn waehlbar_gesucht_und_wie_teil() {
        let mut s = stand(&[]);
        let f1 = form(
            "s1",
            vec![
                feld("s1", "b", Art::Waehlbar, Some("0.02")),
                feld("s1", "T", Art::Abzudecken, Some("100")),
            ],
        );
        waehlbar_gesucht(&mut s, &f1);
        assert_eq!(
            s.eintrag(&g("s1.b")).map(|e| &e.rolle),
            Some(&Rolle::Gesucht)
        );
        assert_eq!(
            s.eintrag(&g("s1.T")).map(|e| &e.rolle),
            Some(&Rolle::Bekannt("100".into()))
        );
        let f2 = form(
            "s2",
            vec![
                feld("s2", "b", Art::Waehlbar, None),
                feld("s2", "T", Art::Abzudecken, None),
            ],
        );
        wie_teil(&mut s, "s1", &f2);
        assert_eq!(
            s.eintrag(&g("s2.b")).map(|e| &e.rolle),
            Some(&Rolle::Gesucht)
        );
        assert_eq!(
            s.eintrag(&g("s2.T")).map(|e| &e.rolle),
            Some(&Rolle::Bekannt("100".into()))
        );
    }
}
