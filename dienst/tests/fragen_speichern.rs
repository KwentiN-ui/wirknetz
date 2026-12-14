//! Gespeicherte Fragen (GUI Scheibe 4, Teil C): Vertrag zwischen Oberfläche, Dienst und
//! Kern. Was die Oberfläche als Adresse speichert, kommt als dieselbe Frage zurück; eine
//! nicht stellbare Frage sagt, was fehlt, und ihr Vorschlag behebt es.
#![expect(
    clippy::unwrap_used,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use dienst::{Ordner, Quelle};
use protokoll::{
    Befehl, BefehlAnfrage, Befehlsergebnis, DateiPfad, Ebenenwahl, FragenAnfrage,
    GespeicherteFrage, ModellName, Suchvorgabe,
};

fn p(t: &str) -> DateiPfad {
    DateiPfad::neu(t).unwrap()
}

const MODELL: &str = "quantity F [N] 1..1000 \"Kraft\"
quantity A [mm^2] 1..100 \"Fläche\"
quantity sig [MPa] 0.. \"Spannung\"
quantity sig_zul [MPa] 0.. \"zulässig\"

block Spannung: sig = F/A
block Halt: sig <= sig_zul

point Entwurf: F = 500[N], A = 10[mm^2]

question Alt \"kaputt\"
    known Fx = 3[N], A = 2[mm^2]
    find sig
end
";

#[derive(Clone, Default)]
struct Speicher(std::sync::Arc<std::sync::Mutex<String>>);

impl dienst::Ablage for Speicher {
    fn schreibe(&self, _: &DateiPfad, text: &str) -> std::io::Result<()> {
        text.clone_into(&mut self.0.lock().unwrap());
        Ok(())
    }
    fn lege_an(&self, p: &DateiPfad, text: &str) -> std::io::Result<()> {
        self.schreibe(p, text)
    }
}

fn ordner() -> Ordner {
    Ordner::neu(
        [(p("m.wn"), Quelle::Text(MODELL.to_owned()))],
        Box::new(Speicher::default()),
    )
}

fn fragen(ord: &Ordner) -> Vec<GespeicherteFrage> {
    ord.bestand()
        .gespeicherte_fragen(&FragenAnfrage { datei: p("m.wn") })
        .unwrap()
}

fn paare(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(k, w)| ((*k).to_owned(), (*w).to_owned()))
        .collect()
}

fn gespeichert(b: &Befehlsergebnis) -> bool {
    matches!(b, Befehlsergebnis::Gespeichert { .. })
}

fn befehl(ord: &Ordner, b: Befehl) -> Befehlsergebnis {
    ord.befehl(&BefehlAnfrage {
        datei: p("m.wn"),
        ebene: Ebenenwahl::Oberste,
        stand: ord.stand(),
        befehl: b,
        nur_vorschau: false,
    })
    .unwrap()
}

fn text(ord: &Ordner) -> String {
    ord.bestand()
        .text(&protokoll::TextAnfrage { datei: p("m.wn") })
        .unwrap()
        .text
}

#[test]
fn gespeicherte_frage_kommt_als_dieselbe_adresse_zurueck() {
    let ord = ordner();
    let adresse = paare(&[
        ("bekannt", "F:2,5e2"),
        ("bekannt", "A:10"),
        ("bekannt", "sig_zul:30"),
        ("frei", "sig"),
        ("gesucht", "sig"),
        ("nachweis", "Halt"),
        ("start", "Entwurf"),
        ("ziel", "sig:kleinstes"),
        ("variiert", "A:2..50"),
    ]);
    let b = befehl(
        &ord,
        Befehl::FrageSpeichern {
            name: "Analyse".to_owned(),
            beschreibung: "Spannung im Entwurf".to_owned(),
            abfrage: adresse.clone(),
            ersetzen: false,
        },
    );
    assert!(gespeichert(&b), "{b:?}");
    let t = text(&ord);
    assert!(
        t.contains("question Analyse \"Spannung im Entwurf\""),
        "{t}"
    );
    assert!(t.contains("F = 2.5e2"), "Dezimalpunkt im Text: {t}");
    let liste = fragen(&ord);
    let namen: Vec<&str> = liste.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(namen, ["Alt", "Analyse"]);
    let analyse = &liste[1];
    assert!(analyse.stellbar, "{analyse:?}");
    assert_eq!(analyse.beschreibung.as_deref(), Some("Spannung im Entwurf"));
    let modell = ModellName::neu("m");
    let roh = || adresse.iter().map(|(k, w)| (k.as_str(), w.as_str()));
    let frage = protokoll::Frage::aus_abfrage(modell.clone(), roh());
    let vorgabe = Suchvorgabe::aus_abfrage(roh());
    assert!(
        analyse.gleich(&modell, &frage, &vorgabe),
        "zurück: {:?}",
        analyse.abfrage
    );
    // Eine andere Zahl ist eine andere Frage.
    let mut anders = frage.clone();
    anders.groessen[1].rolle = protokoll::Rolle::Bekannt("11".to_owned());
    assert!(!analyse.gleich(&modell, &anders, &vorgabe));
}

#[test]
fn vergebener_name_nur_mit_ersetzen() {
    let ord = ordner();
    let neu = |ersetzen, gesucht: &str| Befehl::FrageSpeichern {
        name: "Alt".to_owned(),
        beschreibung: String::new(),
        abfrage: paare(&[
            ("bekannt", "F:100"),
            ("bekannt", "A:4"),
            ("gesucht", gesucht),
        ]),
        ersetzen,
    };
    let b = befehl(&ord, neu(false, "sig"));
    assert!(
        matches!(b, Befehlsergebnis::Abgelehnt { .. }),
        "ohne ersetzen abgelehnt: {b:?}"
    );
    let b = befehl(&ord, neu(true, "sig"));
    assert!(gespeichert(&b), "{b:?}");
    let liste = fragen(&ord);
    assert_eq!(liste.len(), 1);
    assert!(liste[0].stellbar, "ersetzt die kaputte: {:?}", liste[0]);
    assert!(!text(&ord).contains("Fx"));
}

#[test]
fn nicht_stellbar_mit_vorschlag_und_entfernen() {
    let ord = ordner();
    let alt = fragen(&ord).remove(0);
    assert!(!alt.stellbar);
    let h = &alt.hindernisse[0];
    assert!(h.text.contains("Fx"), "{h:?}");
    let k = h
        .korrekturen
        .iter()
        .find(|k| k.neu == "F")
        .unwrap_or_else(|| panic!("Vorschlag F fehlt: {h:?}"));
    let b = befehl(
        &ord,
        Befehl::Ersetzen {
            zeile: k.zeile,
            spalte: k.spalte,
            laenge: k.laenge,
            alt: k.alt.clone(),
            neu: k.neu.clone(),
        },
    );
    assert!(gespeichert(&b), "{b:?}");
    assert!(fragen(&ord)[0].stellbar, "{}", text(&ord));
    // Ein zweites Mal steht dort nicht mehr „Fx“.
    let b = befehl(
        &ord,
        Befehl::Ersetzen {
            zeile: k.zeile,
            spalte: k.spalte,
            laenge: k.laenge,
            alt: k.alt.clone(),
            neu: k.neu.clone(),
        },
    );
    assert!(matches!(b, Befehlsergebnis::Abgelehnt { .. }), "{b:?}");
    let b = befehl(
        &ord,
        Befehl::Umbenennen {
            element: "frage:Alt".to_owned(),
            neu: "Neu".to_owned(),
        },
    );
    assert!(gespeichert(&b), "{b:?}");
    assert_eq!(fragen(&ord)[0].name, "Neu");
    let b = befehl(&ord, Befehl::Entfernen(vec!["frage:Neu".to_owned()]));
    assert!(gespeichert(&b), "{b:?}");
    assert!(fragen(&ord).is_empty());
    assert!(!text(&ord).contains("frage"), "{}", text(&ord));
}

#[test]
fn frage_ueber_bereich_kommt_als_dieselbe_adresse_zurueck() {
    let ord = ordner();
    let adresse = paare(&[
        ("bekannt", "F:600"),
        ("bereich", "F:100..900"),
        ("bekannt", "A:10"),
        ("bekannt", "sig_zul:80"),
        ("gesucht", "sig"),
        ("nachweis", "Halt"),
    ]);
    let b = befehl(
        &ord,
        Befehl::FrageSpeichern {
            name: "Ueber".to_owned(),
            beschreibung: String::new(),
            abfrage: adresse.clone(),
            ersetzen: false,
        },
    );
    assert!(gespeichert(&b), "{b:?}");
    let t = text(&ord);
    assert!(t.contains("range"), "{t}");
    assert!(!t.contains("F = 600"), "nur die Spanne steht im Text: {t}");
    let liste = fragen(&ord);
    let ueber = liste.iter().find(|f| f.name == "Ueber").unwrap();
    assert!(ueber.stellbar, "{ueber:?}");
    // Der Arbeitswert steht in der Adresse (Startpunkt fehlt: Mitte der Spanne).
    assert!(
        ueber
            .abfrage
            .iter()
            .any(|(k, w)| k == "bekannt" && w == "F:500"),
        "{:?}",
        ueber.abfrage
    );
    let modell = ModellName::neu("m");
    let roh = || adresse.iter().map(|(k, w)| (k.as_str(), w.as_str()));
    let frage = protokoll::Frage::aus_abfrage(modell.clone(), roh());
    assert!(
        ueber.gleich(&modell, &frage, &Suchvorgabe::aus_abfrage(roh())),
        "zurück: {:?}",
        ueber.abfrage
    );
    // Über den Bereich: F = 900 ist die schlechteste Stelle (sig = 90 > 80).
    let antwort = ord
        .bestand()
        .bereich(&protokoll::BereichAnfrage { frage })
        .unwrap();
    let halt = antwort
        .baender
        .nachweis(&protokoll::BlockName::neu("Halt"))
        .unwrap();
    let schlecht = halt.schlechtestes().unwrap();
    assert!(
        schlecht
            .stelle
            .werte
            .iter()
            .any(|(g, w)| g.als_str() == "F" && (*w - 900.0).abs() < 1e-6),
        "{schlecht:?}"
    );
    assert_eq!(
        antwort.haelt(&protokoll::BlockName::neu("Halt")),
        Some(false)
    );
    let sig = antwort
        .baender
        .gesucht(&protokoll::GroesseName::neu("sig"))
        .unwrap();
    let (k, g) = (
        sig.kleinster.as_ref().unwrap().wert,
        sig.groesster.as_ref().unwrap().wert,
    );
    assert!(
        (k - 10.0).abs() < 1e-6 && (g - 90.0).abs() < 1e-6,
        "{k} {g}"
    );
}

const MIT_TABELLE: &str = "quantity F [N] 1..1000 \"Kraft\"
quantity A [mm^2] 1..100 \"Fläche\"
quantity n [1] 1..4 integer \"Zahl der Stäbe\"
quantity sig [MPa] 0.. \"Spannung\"
quantity sig_zul [MPa] 0.. \"zulässig\"
quantity preis [1/mm^2] 0.. \"Preis\"
quantity K [1] 0.. \"Kosten\"

block Spannung: sig = F/(n*A)
block Halt: sig <= sig_zul
block Kosten: K = preis*n*A

variants Werkstoff: sig_zul [MPa], preis [1/mm^2]
    S235: 235, 1.0
    S355: 355, 1.15
    S460: 460, 1.35
";

/// V4: Achsen unter `range` und `optimize` kommen als eigene Paare der Adresse
/// (`suchtabelle`, `achsenzeile`, `suchgroesse`) zurück, nicht als stetiger Bereich;
/// gespeichert stehen sie im Text unter `optimize`.
#[test]
fn frage_mit_achsen_kommt_als_dieselbe_adresse_zurueck() {
    let ord = Ordner::neu(
        [(p("m.wn"), Quelle::Text(MIT_TABELLE.to_owned()))],
        Box::new(Speicher::default()),
    );
    let adresse = paare(&[
        ("bekannt", "F:600"),
        ("bekannt", "A:2"),
        ("gesucht", "K"),
        ("nachweis", "Halt"),
        ("suchtabelle", "Werkstoff"),
        ("achsenzeile", "Werkstoff:S235"),
        ("achsenzeile", "Werkstoff:S355"),
        ("suchgroesse", "n:1..3"),
        ("ziel", "K:kleinstes"),
    ]);
    let modell = ModellName::neu("m");
    let roh = || adresse.iter().map(|(k, w)| (k.as_str(), w.as_str()));
    let frage = protokoll::Frage::aus_abfrage(modell.clone(), roh());
    assert_eq!(frage.achsen.len(), 2, "{frage:?}");
    assert_eq!(
        protokoll::Frage::aus_abfrage(
            modell.clone(),
            frage.als_abfrage().iter().map(|(k, w)| (*k, w.as_str()))
        ),
        frage
    );
    let b = befehl(
        &ord,
        Befehl::FrageSpeichern {
            name: "Achsen".to_owned(),
            beschreibung: String::new(),
            abfrage: adresse.clone(),
            ersetzen: false,
        },
    );
    assert!(gespeichert(&b), "{b:?}");
    let t = text(&ord);
    assert!(t.contains("optimize"), "{t}");
    assert!(t.contains("S235"), "{t}");
    assert!(!t.contains("range"), "{t}");
    let liste = fragen(&ord);
    let achsen = liste.iter().find(|f| f.name == "Achsen").unwrap();
    assert!(achsen.stellbar, "{achsen:?}");
    assert!(
        !achsen.abfrage.iter().any(|(k, _)| k == "variiert"),
        "{:?}",
        achsen.abfrage
    );
    // Eine gewählte Variante am Arbeitspunkt macht sie nicht zu einer anderen Frage.
    let mut am_ort = frage.clone();
    am_ort.waehle(protokoll::Wahl {
        auswahl: protokoll::AuswahlName::neu("Werkstoff"),
        zeile: protokoll::ZeilenName::neu("S355"),
    });
    assert!(
        achsen.gleich(&modell, &am_ort, &Suchvorgabe::aus_abfrage(roh())),
        "zurück: {:?}",
        achsen.abfrage
    );
}
