//! Teil als Formular (Teile als Bündel, Variante A): Vertrag zwischen Oberfläche und Dienst.
//! Eingaben tragen die Werte des Punkts, Ergebnisse und Nachweise sind am Punkt gerechnet;
//! das Bild der obersten Ebene trägt ohne Frage den Kurzstatus der Teile.
#![expect(
    clippy::unwrap_used,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use dienst::{KeineAblage, Ordner, Quelle};
use protokoll::{
    DateiPfad, EbenenAnfrage, Ebenenwahl, PunktName, Teilform, TeilformAnfrage, Zustand,
};

fn p(t: &str) -> DateiPfad {
    DateiPfad::neu(t).unwrap()
}

fn ordner() -> Ordner {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../modelle/getriebe_kette.wn"
    ))
    .unwrap();
    Ordner::neu(
        [(p("getriebe_kette.wn"), Quelle::Text(text))],
        Box::new(KeineAblage),
    )
}

fn form(ord: &Ordner, teil: &str) -> Teilform {
    ord.bestand()
        .teilform(&TeilformAnfrage {
            datei: p("getriebe_kette.wn"),
            teil: teil.to_owned(),
            punkt: None,
        })
        .unwrap()
}

#[test]
fn teil_zeigt_eingaben_ergebnisse_und_nachweise_am_punkt() {
    let ord = ordner();
    let f = form(&ord, "s1");
    assert_eq!(f.baustein, "Stufe");
    assert_eq!(f.punkt, Some(PunktName::neu("AP2_Stufe1")));
    assert_eq!(f.geschwister, vec!["s2".to_owned()]);
    let eingabe = |n: &str| f.eingaben.iter().find(|e| e.innen == n);
    // Art `design` und Werte ohne Block (Tabellenwerte) sind Eingaben, mit dem Wert im Punkt.
    assert_eq!(eingabe("z1").unwrap().text.as_deref(), Some("21"));
    assert!(eingabe("KHb").is_some());
    assert!(
        f.eingaben
            .iter()
            .all(|e| e.info.name.als_str().starts_with("s1."))
    );
    // Ergebnisse sind gerechnet.
    let u = f.ergebnisse.iter().find(|e| e.innen == "u").unwrap();
    assert!((u.wert.unwrap() - 60.0 / 21.0).abs() < 1e-9);
    // Vier Nachweise, bewertet mit Auslastung; die Flanke des Ritzels ist knapp überlastet.
    assert_eq!(f.nachweise.len(), 4);
    assert!(f.nachweise.iter().all(|n| n.auslastung.is_some()));
    let flanke = f
        .nachweise
        .iter()
        .find(|n| n.innen == "Flanke Ritzel")
        .unwrap();
    assert_eq!(flanke.zustand, Some(Zustand::Verletzt));
    assert!(f.hinweis.is_none());
}

#[test]
fn teil_ohne_werte_im_punkt_nennt_die_luecke() {
    let ord = ordner();
    let f = form(&ord, "s2");
    // Was s1 im Punkt vorgibt, ist bei s2 ebenfalls Eingabe, nur ohne Wert.
    let khb = f.eingaben.iter().find(|e| e.innen == "KHb").unwrap();
    assert!(khb.text.is_none());
    assert!(f.hinweis.is_some());
}

#[test]
fn bild_ohne_frage_traegt_kurzstatus_am_punkt() {
    let ord = ordner();
    let bild = ord
        .bestand()
        .ebene(&EbenenAnfrage {
            datei: p("getriebe_kette.wn"),
            ebene: Ebenenwahl::Oberste,
            fenster: None,
            frage: None,
            um: None,
            punkt: Some(PunktName::neu("AP2_Stufe1")),
            eingeklappt: Vec::new(),
        })
        .unwrap();
    assert!(bild.werte.is_none());
    let status = bild.am_punkt.unwrap();
    let (_, s1) = status
        .nachweise_in_teilen
        .iter()
        .find(|(t, _)| t.als_str() == "s1")
        .unwrap();
    assert_eq!(s1.anzahl, 4);
    assert_eq!(s1.verletzt, 1);
    assert!(s1.hoechste.is_some_and(|h| h > 1.0 && h < 1.1));
    assert_eq!(s1.massgebend, "Flanke Ritzel");
}

#[test]
fn kurzstatus_zeigt_kennwerte_aus_dem_punkt_ohne_rechnung() {
    // Das Symbol nennt nur einen Kennwert, den der Punkt vorgibt: Es bleibt nichts zu
    // rechnen, der Wert steht trotzdem im Kurzstatus.
    let text = "\
component Feder
    quantity c [N/mm] 0.. \"Federrate\"
    quantity F [N] 0.. \"Kraft\"
    quantity x [mm] 0.. \"Weg\"
    block Hooke: F = c*x

    {
        symbol: [
            rect(-50, -20, 50, 20)
            text(0, 40, 14, \"c = {c}\")
        ]
    }
end

part k: Feder
point A: k.c = 2[N/mm], k.x = 3[mm]
";
    let d = p("feder.wn");
    let ord = Ordner::neu(
        [(d.clone(), Quelle::Text(text.to_owned()))],
        Box::new(KeineAblage),
    );
    let bild = ord
        .bestand()
        .ebene(&EbenenAnfrage {
            datei: d,
            ebene: Ebenenwahl::Oberste,
            fenster: None,
            frage: None,
            um: None,
            punkt: Some(PunktName::neu("")),
            eingeklappt: Vec::new(),
        })
        .unwrap();
    let status = bild.am_punkt.unwrap();
    let (_, wert, einheit) = status
        .in_teilen
        .iter()
        .find(|(n, _, _)| n.als_str() == "k.c")
        .unwrap();
    assert_eq!(
        *wert,
        protokoll::Elementwert::Bekannt {
            wert: "2".to_owned()
        }
    );
    assert_eq!(einheit, "N/mm");
}
