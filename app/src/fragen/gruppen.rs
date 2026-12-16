//! Gruppen der Frage je Teil: Größen eines Teils (`s1.T`, `s1.n`) stehen in der Tabelle
//! unter einem Kopf „Teil s1 : Stufe“ mit Zusammenfassung, zuklappbar, und einer Rolle für
//! das ganze Teil: wie ein Punkt oder wie ein anderes Teil desselben Bausteins. Gespeichert wird weiter Größe für Größe.
//!
//! Die Regeln hier sind rein (auf [`Fragestand`]); das Bauteil [`Gruppenkopf`] holt das
//! Formular des Teils aus `dienst` und verdrahtet sie.

use dioxus::prelude::*;
use protokoll::{
    DateiPfad, Liste, Ordnerstand, PFAD_TRENNER, PunktInfo, PunktName, Rolle, Teilform,
    TeilformAnfrage,
};

use super::{Fragelage, Fragestand};
use crate::arbeit::{Abfrage, use_abfrage};
use crate::projekt::OrdnerZeiger;

/// Die Pfade aller Teile des Modells (`s1`, `p.s1`). Sie entscheiden, wozu ein Name
/// gehört: `r1.n.v` ist der Anschluss `n` des Teils `r1`, kein Teil `r1.n`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Teile(Vec<String>);

impl Teile {
    /// Aus den Pfaden der Teile.
    #[must_use]
    pub fn neu(pfade: impl IntoIterator<Item = String>) -> Self {
        Self(pfade.into_iter().collect())
    }

    /// Die Gruppe eines Namens: das innerste Teil, in dem er steht (`s1` für `s1.T` und
    /// für den Anschluss `s1.a.F`, `p.s1` für `p.s1.T`), leer auf der obersten Ebene.
    /// Kennt man die Teile (noch) nicht, gilt der Pfad vor dem letzten Punkt.
    #[must_use]
    pub fn gruppe<'a>(&self, name: &'a str) -> &'a str {
        if self.0.is_empty() {
            return name.rsplit_once(PFAD_TRENNER).map_or("", |(g, _)| g);
        }
        self.0
            .iter()
            .filter(|t| {
                name.strip_prefix(t.as_str())
                    .is_some_and(|rest| rest.starts_with(PFAD_TRENNER))
            })
            .max_by_key(|t| t.len())
            .map_or("", |t| name.get(..t.len()).unwrap_or_default())
    }
}

/// Die Gruppen der Frage in der Reihenfolge, in der ihre Größen zuerst vorkommen.
#[must_use]
pub fn gruppen(stand: &Fragestand, teile: &Teile) -> Vec<String> {
    let mut alle: Vec<String> = Vec::new();
    for e in &stand.frage.groessen {
        let g = teile.gruppe(e.groesse.als_str());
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
pub fn zaehle(stand: &Fragestand, teile: &Teile, gruppe: &str) -> (usize, usize) {
    stand
        .frage
        .groessen
        .iter()
        .filter(|e| teile.gruppe(e.groesse.als_str()) == gruppe)
        .fold((0, 0), |(b, g), e| match e.rolle {
            Rolle::Bekannt(_) => (b + 1, g),
            Rolle::Gesucht => (b, g + 1),
            Rolle::Frei => (b, g),
        })
}

/// „wie Punkt p“: Die Eingänge des Punkts in dieser Gruppe werden bekannt mit seinem Wert,
/// seine Wahlen in der Gruppe gelten; ohne Startpunkt wird er Startpunkt.
pub fn wie_punkt(stand: &mut Fragestand, teile: &Teile, gruppe: &str, punkt: &PunktInfo) {
    for pw in punkt
        .werte
        .iter()
        .filter(|pw| !pw.folge && teile.gruppe(pw.groesse.name.als_str()) == gruppe)
    {
        stand.nimm_auf(
            pw.groesse.name.clone(),
            Rolle::Bekannt(format!("{}", pw.wert)),
        );
    }
    for w in punkt
        .wahlen
        .iter()
        .filter(|w| teile.gruppe(w.auswahl.als_str()) == gruppe)
    {
        stand.frage.waehle(w.clone());
    }
    if stand.frage.start.is_none() {
        stand.frage.start = Some(punkt.name.clone());
    }
}

/// Rolle, Wert und Spanne einer Größe (mit: ob sie streut), unter ihrem Namen im Teil.
type Muster = (String, Rolle, Option<(String, String, bool)>);

/// „wie Teil x“: Rollen, Werte und Spannen der Größen von `von` gelten unter demselben
/// Namen im Teil des Formulars.
pub fn wie_teil(stand: &mut Fragestand, teile: &Teile, von: &str, form: &Teilform) {
    let vorne = format!("{von}{PFAD_TRENNER}");
    let muster: Vec<Muster> = stand
        .frage
        .groessen
        .iter()
        .filter_map(|e| {
            let innen = e.groesse.als_str().strip_prefix(&vorne)?;
            // Nur die eigenen Größen (auch an Anschlüssen), nicht die innerer Teile.
            if teile.gruppe(e.groesse.als_str()) != von {
                return None;
            }
            let streut = stand.frage.streuung(&e.groesse).is_some();
            let spanne = stand
                .bereich(&e.groesse)
                .map(|b| (b.von.clone(), b.bis.clone(), streut));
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
        stand.frage.streuungen.retain(|b| b.groesse != name);
        if let Some((von, bis, streut)) = spanne {
            let b = protokoll::Bereichsangabe {
                groesse: name,
                von,
                bis,
            };
            if streut {
                stand.frage.streuungen.push(b);
            } else {
                stand.frage.bereiche.push(b);
            }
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
    teile: &Teile,
    gruppe: &str,
    wert: &str,
    punkte: &Liste<PunktInfo>,
    form: Option<&Teilform>,
) {
    if let Some(p) = wert.strip_prefix("punkt:") {
        if let Some(punkt) = punkte.eintraege().iter().find(|x| x.name.als_str() == p) {
            wie_punkt(stand, teile, gruppe, punkt);
        }
    } else if let (Some(v), Some(f)) = (wert.strip_prefix("teil:"), form) {
        wie_teil(stand, teile, v, f);
    }
}

/// Der Kopf einer Gruppe: Titel, Zusammenfassung, Auf/Zu und die Rolle für das ganze Teil.
#[component]
pub fn Gruppenkopf(
    gruppe: String,
    stand: Fragestand,
    punkte: Liste<PunktInfo>,
    teile: Teile,
    zu: bool,
    onumklappen: EventHandler<()>,
) -> Element {
    let lage = Fragelage::hole();
    let g_form = gruppe.clone();
    let g_wahl = gruppe.clone();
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
    let (bekannt, gesucht) = zaehle(&stand, &teile, &gruppe);
    let mut stuecke = Vec::new();
    if bekannt > 0 {
        stuecke.push(t!(format!("{bekannt} bekannt"), format!("{bekannt} known")));
    }
    if gesucht > 0 {
        stuecke.push(t!(
            format!("{gesucht} gesucht"),
            format!("{gesucht} sought")
        ));
    }
    let summe = stuecke.join(" · ");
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
    let leer = punktnamen.is_empty() && geschwister.is_empty();
    let mut offen = use_signal(|| false);
    let waehle = use_callback(move |wert: String| {
        let (gruppe, punkte, form, teile) =
            (g_wahl.clone(), punkte.clone(), form.clone(), teile.clone());
        lage.aendere(move |s| wahl_ausfuehren(s, &teile, &gruppe, &wert, &punkte, form.as_ref()));
        offen.set(false);
    });
    let hinweis = if leer {
        t!(
            "Kein Punkt und kein gleiches Teil da, von dem die Rollen kommen könnten.",
            "No point and no part of the same kind to take the roles from."
        )
    } else if gruppe.is_empty() {
        t!(
            "Rollen aller Größen dieser Ebene auf einmal setzen; gespeichert wird Größe für Größe.",
            "Set the roles of all quantities of this level at once; they are stored quantity by quantity."
        )
    } else {
        t!(
            "Rollen aller Größen dieses Teils auf einmal setzen; gespeichert wird Größe für Größe.",
            "Set the roles of all quantities of this part at once; they are stored quantity by quantity."
        )
    };
    rsx! {
        div { class: if offen() { "teilgruppe-kopf menue-offen" } else { "teilgruppe-kopf" },
            button {
                r#type: "button",
                class: "teilgruppe-umklappen",
                title: t!("Gruppe zu- oder aufklappen", "Collapse or expand the group"),
                onclick: move |_| onumklappen.call(()),
                if zu { "▸ " } else { "▾ " }
                span { class: "teilgruppe-titel", "{titel}" }
            }
            span { class: "leise teilgruppe-summe", "{summe}" }
            div { class: "menue teilrolle",
                onmouseleave: move |_| offen.set(false),
                button {
                    r#type: "button",
                    class: "teilrolle-knopf",
                    disabled: leer,
                    title: hinweis,
                    onclick: move |_| offen.toggle(),
                    {t!("setze ▾", "set ▾")}
                }
                if offen() {
                    div { class: "menue-liste",
                        for p in punktnamen {
                            button { key: "punkt-{p}", r#type: "button",
                                onclick: {
                                    let w = format!("punkt:{p}");
                                    move |_| waehle.call(w.clone())
                                },
                                {t!(format!("wie Punkt {p}"), format!("as point {p}"))}
                            }
                        }
                        for x in geschwister {
                            button { key: "teil-{x}", r#type: "button",
                                onclick: {
                                    let w = format!("teil:{x}");
                                    move |_| waehle.call(w.clone())
                                },
                                {t!(format!("wie {x}"), format!("as {x}"))}
                            }
                        }
                    }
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

    fn info(n: &str) -> GroesseInfo {
        GroesseInfo {
            name: g(n),
            einheit: "1".into(),
            beschreibung: String::new(),
            bereich: None,
            wertart: Wertart::Positiv,
            herkunft: Herkunft::default(),
            menge: Wertemenge::default(),
            anschluss: false,
            lauf: Laufrolle::Keine,
            formel: None,
            randbedingung_fuer: Vec::new(),
            glied_von: None,
            spalte: None,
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

    fn feld(teil: &str, innen: &str, text: Option<&str>) -> Teilfeld {
        Teilfeld {
            info: info(&format!("{teil}.{innen}")),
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
        let ohne = Teile::default();
        assert_eq!(ohne.gruppe("p.s1.T"), "p.s1");
        assert_eq!(ohne.gruppe("S"), "");
        let s = stand(&[
            ("s1.T", Rolle::Gesucht),
            ("L", Rolle::Bekannt("2".into())),
            ("s1.n", Rolle::Bekannt("3".into())),
            ("s2.T", Rolle::Frei),
        ]);
        assert_eq!(gruppen(&s, &ohne), vec!["s1", "", "s2"]);
        assert!(gruppiert(&gruppen(&s, &ohne)));
        assert_eq!(zaehle(&s, &ohne, "s1"), (1, 1));
        assert!(!gruppiert(&gruppen(
            &stand(&[("L", Rolle::Gesucht)]),
            &ohne
        )));
    }

    #[test]
    fn anschluss_gehoert_zu_seinem_teil() {
        let teile = Teile::neu(["r1".into(), "p".into(), "p.s1".into()]);
        assert_eq!(teile.gruppe("r1.n.v"), "r1");
        assert_eq!(teile.gruppe("r1.R"), "r1");
        assert_eq!(teile.gruppe("p.s1.a.F"), "p.s1");
        assert_eq!(teile.gruppe("p.x"), "p");
        assert_eq!(teile.gruppe("r10.R"), "");
        assert_eq!(teile.gruppe("L"), "");
        let s = stand(&[
            ("r1.R", Rolle::Bekannt("1".into())),
            ("r1.n.v", Rolle::Gesucht),
        ]);
        assert_eq!(gruppen(&s, &teile), vec!["r1"]);
        assert_eq!(zaehle(&s, &teile, "r1"), (1, 1));
    }

    #[test]
    fn wie_punkt_nur_fuer_die_gruppe() {
        let mut s = stand(&[("s1.T", Rolle::Gesucht)]);
        let punkt = PunktInfo {
            name: PunktName::neu("P1"),
            werte: vec![
                PunktWert {
                    groesse: info("s1.n"),
                    wert: 50.0,
                    folge: false,
                },
                PunktWert {
                    groesse: info("s2.n"),
                    wert: 60.0,
                    folge: false,
                },
            ],
            wahlen: Vec::new(),
        };
        wie_punkt(&mut s, &Teile::default(), "s1", &punkt);
        assert_eq!(
            s.eintrag(&g("s1.n")).map(|e| &e.rolle),
            Some(&Rolle::Bekannt("50".into()))
        );
        assert!(s.eintrag(&g("s2.n")).is_none());
        assert_eq!(s.frage.start, Some(PunktName::neu("P1")));
    }

    #[test]
    fn wie_teil_mit_streuung() {
        let mut s = stand(&[
            ("s1.b", Rolle::Gesucht),
            ("s1.T", Rolle::Bekannt("100".into())),
        ]);
        s.frage.streuungen.push(protokoll::Bereichsangabe {
            groesse: g("s1.T"),
            von: "90".into(),
            bis: "110".into(),
        });
        let f2 = form("s2", vec![feld("s2", "b", None), feld("s2", "T", None)]);
        wie_teil(&mut s, &Teile::default(), "s1", &f2);
        assert_eq!(
            s.eintrag(&g("s2.b")).map(|e| &e.rolle),
            Some(&Rolle::Gesucht)
        );
        assert_eq!(
            s.eintrag(&g("s2.T")).map(|e| &e.rolle),
            Some(&Rolle::Bekannt("100".into()))
        );
        assert!(s.frage.streuung(&g("s2.T")).is_some());
        assert!(s.frage.bereiche.is_empty());
    }
}
