//! Reiter „Varianten“ (V2): Vertrag zwischen App und Dienst für das Lesen der Tabellen einer
//! Ebene und die Befehle Einheit im Kopf, Zeile verschieben und Einfügen.
#![expect(
    clippy::unwrap_used,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use dienst::{Ablage, Ordner, Quelle};
use protokoll::{
    Befehl, BefehlAnfrage, Befehlsergebnis, DateiPfad, Ebenenwahl, Katalogaenderung, PunktName,
    Spaltenart, Variantenanfrage, Variantenliste,
};

#[derive(Clone, Default)]
struct Speicher(Arc<Mutex<BTreeMap<DateiPfad, String>>>);

impl Ablage for Speicher {
    fn schreibe(&self, pfad: &DateiPfad, text: &str) -> std::io::Result<()> {
        self.0.lock().unwrap().insert(pfad.clone(), text.to_owned());
        Ok(())
    }
    fn lege_an(&self, pfad: &DateiPfad, text: &str) -> std::io::Result<()> {
        self.schreibe(pfad, text)
    }
}

fn p(t: &str) -> DateiPfad {
    DateiPfad::neu(t).unwrap()
}

const MODELL: &str = "\n\n\nvariants Werkstoff: E [GPa] 0.. \"E-Modul\", Re [MPa] 0.. \"Streckgrenze\"\n    S235: 210, 235\n    S355: 210, 355\n\nvariants Schmierung\n    Fett\n    Oel\n\npoint P1: Werkstoff = S355, Schmierung = Oel\n";

fn ordner() -> Ordner {
    Ordner::neu(
        [(p("m.wn"), Quelle::Text(MODELL.to_owned()))],
        Box::new(Speicher::default()),
    )
}

fn tabellen(ord: &Ordner) -> Variantenliste {
    ord.bestand()
        .variantentabellen(&Variantenanfrage {
            datei: p("m.wn"),
            ebene: Ebenenwahl::Oberste,
            punkt: Some(PunktName::neu("P1")),
            kurz: false,
        })
        .unwrap()
}

fn aendere(ord: &Ordner, a: Katalogaenderung) -> Befehlsergebnis {
    ord.befehl(&BefehlAnfrage {
        datei: p("m.wn"),
        ebene: Ebenenwahl::Oberste,
        stand: ord.stand(),
        befehl: Befehl::Katalog(a),
        nur_vorschau: false,
    })
    .unwrap()
}

#[test]
fn liest_tabellen_mit_einheiten_stellen_und_zeile_des_punkts() {
    let ord = ordner();
    let l = tabellen(&ord);
    assert!(l.bearbeitbar);
    let w = &l.tabellen[0];
    assert_eq!(w.name, "Werkstoff");
    assert_eq!(w.spalten[1].kopfeinheit.as_deref(), Some("MPa"));
    assert_eq!(w.spalten[1].einheit, "MPa");
    assert_eq!(w.spalten[1].beschreibung, "Streckgrenze");
    assert_eq!(w.spalten[1].art, Spaltenart::Groesse);
    assert_eq!(w.zeilen[1].zellen[1].text, "355");
    assert_eq!(w.zeilen[1].zellen[1].stelle.zeile, 6);
    assert_eq!(w.am_punkt.as_deref(), Some("S355"));
    let s = &l.tabellen[1];
    assert!(s.spalten.is_empty());
    assert_eq!(s.zeilen.len(), 2);
    assert_eq!(s.am_punkt.as_deref(), Some("Oel"));
    assert!(
        l.groessen
            .iter()
            .any(|g| g.name == "Re" && g.in_tabelle.as_deref() == Some("Werkstoff"))
    );
}

#[test]
fn einheit_im_kopf_rechnet_blanke_zahlen_um() {
    let ord = ordner();
    let r = aendere(
        &ord,
        Katalogaenderung::Spalteneinheit {
            katalog: "Werkstoff".to_owned(),
            spalte: "Re".to_owned(),
            einheit: "GPa".to_owned(),
        },
    );
    assert!(matches!(r, Befehlsergebnis::Gespeichert { .. }), "{r:?}");
    let w = &tabellen(&ord).tabellen[0];
    assert_eq!(w.spalten[1].kopfeinheit.as_deref(), Some("GPa"));
    assert_eq!(w.zeilen[0].zellen[1].text, "0.235");
    // Der Kopf erklärt die Größe: Ohne Einheit bliebe keine, der Befehl wird abgelehnt.
    let r = aendere(
        &ord,
        Katalogaenderung::Spalteneinheit {
            katalog: "Werkstoff".to_owned(),
            spalte: "Re".to_owned(),
            einheit: String::new(),
        },
    );
    assert!(matches!(r, Befehlsergebnis::Abgelehnt { .. }), "{r:?}");
    let w = &tabellen(&ord).tabellen[0];
    assert_eq!(w.spalten[1].kopfeinheit.as_deref(), Some("GPa"));
}

#[test]
fn verschiebt_zeilen_auch_an_den_anfang() {
    let ord = ordner();
    aendere(
        &ord,
        Katalogaenderung::ZeileVerschieben {
            katalog: "Schmierung".to_owned(),
            zeile: "Oel".to_owned(),
            nach: None,
        },
    );
    let namen: Vec<String> = tabellen(&ord).tabellen[1]
        .zeilen
        .iter()
        .map(|z| z.name.clone())
        .collect();
    assert_eq!(namen, ["Oel", "Fett"]);
}

#[test]
fn einfuegen_setzt_zellen_und_legt_neue_zeilen_an() {
    let ord = ordner();
    let r = aendere(
        &ord,
        Katalogaenderung::Einfuegen {
            katalog: "Werkstoff".to_owned(),
            zeile: Some("S355".to_owned()),
            spalte: 1,
            zellen: vec![
                vec!["360".to_owned()],
                vec!["240,5".to_owned(), "99".to_owned()],
            ],
            namen: false,
        },
    );
    let Befehlsergebnis::Gespeichert { nachsatz, .. } = r else {
        panic!("{r:?}");
    };
    assert!(!nachsatz.hinweis.is_empty());
    let w = &tabellen(&ord).tabellen[0];
    assert_eq!(w.zeilen.len(), 3);
    assert_eq!(w.zeilen[1].zellen[1].text, "360");
    // Neue Zeile: E aus der Zeile davor, Re aus der Zwischenablage mit Dezimalpunkt.
    assert_eq!(w.zeilen[2].zellen[0].text, "210");
    assert_eq!(w.zeilen[2].zellen[1].text, "240.5");
}

#[test]
fn einfuegen_mit_namen_aendert_bekannte_und_legt_neue_an() {
    let ord = ordner();
    let r = aendere(
        &ord,
        Katalogaenderung::Einfuegen {
            katalog: "Werkstoff".to_owned(),
            zeile: None,
            spalte: 0,
            zellen: vec![
                vec!["S355".to_owned(), "205".to_owned(), "350".to_owned()],
                vec!["S460".to_owned(), "210".to_owned(), "460".to_owned()],
            ],
            namen: true,
        },
    );
    assert!(matches!(r, Befehlsergebnis::Gespeichert { .. }), "{r:?}");
    let w = &tabellen(&ord).tabellen[0];
    let namen: Vec<&str> = w.zeilen.iter().map(|z| z.name.as_str()).collect();
    assert_eq!(namen, ["S235", "S355", "S460"]);
    assert_eq!(w.zeilen[1].zellen[0].text, "205");
    assert_eq!(w.zeilen[2].zellen[1].text, "460");
}

#[test]
fn parametersatz_nimmt_die_werte_des_punkts_und_der_punkt_waehlt_die_zeile() {
    let text = "quantity F [N] 0.. \"Last\"\nquantity L [m] 0.. \"Länge\"\nquantity A [mm^2] 0.. \"Fläche\"\n\npoint P1: F = 1000[N], L = 1.5[m], A = 400[mm^2]\n";
    let speicher = Speicher::default();
    let ord = Ordner::neu(
        [(p("m.wn"), Quelle::Text(text.to_owned()))],
        Box::new(speicher.clone()),
    );
    let r = aendere(
        &ord,
        Katalogaenderung::Parametersatz {
            name: "Last".to_owned(),
            groessen: vec!["F".to_owned(), "L".to_owned()],
            punkt: None,
        },
    );
    assert!(matches!(r, Befehlsergebnis::Gespeichert { .. }), "{r:?}");
    let neu = speicher.0.lock().unwrap().get(&p("m.wn")).cloned().unwrap();
    let l = tabellen(&ord);
    let t = &l.tabellen[0];
    assert_eq!(t.name, "Last", "{neu}");
    assert_eq!(t.zeilen[0].name, "P1", "{neu}");
    // Die Einheit steht im Kopf, die Zelle trägt die Zahl.
    assert_eq!(t.zeilen[0].zellen[0].text, "1000", "{neu}");
    assert_eq!(t.spalten[0].kopfeinheit.as_deref(), Some("N"), "{neu}");
    assert_eq!(t.am_punkt.as_deref(), Some("P1"), "{neu}");
    let punkt = neu.lines().find(|z| z.starts_with("point")).unwrap();
    assert!(!punkt.contains("F ="), "{punkt}");
    assert!(punkt.contains("A = 400[mm^2]"), "{punkt}");
    assert!(punkt.contains(&format!("{} = P1", t.name)), "{punkt}");
}

#[test]
fn braucht_nennt_je_zeile_die_groessen_der_formelzellen() {
    let text = "quantity a [m] 0.. \"a\"\nquantity b [m] 0.. \"b\"\n\n\nvariants T: c [m] 0.. \"c\"\n    X: 2*a\n    Y: b + 1[m]\n    Z: 3[m]\n\npoint P1: a = 1[m], b = 2[m], T = X\n";
    let ord = Ordner::neu(
        [(p("m.wn"), Quelle::Text(text.to_owned()))],
        Box::new(Speicher::default()),
    );
    let l = tabellen(&ord);
    let t = &l.tabellen[0];
    let braucht: Vec<&[String]> = t.zeilen.iter().map(|z| z.braucht.as_slice()).collect();
    assert_eq!(
        braucht,
        [&["a".to_owned()][..], &["b".to_owned()][..], &[][..]],
        "{t:?}"
    );
}

#[test]
fn tabelle_als_spalte_nimmt_den_punkten_ihre_eigene_wahl() {
    let speicher = Speicher::default();
    let ord = Ordner::neu(
        [(p("m.wn"), Quelle::Text(MODELL.to_owned()))],
        Box::new(speicher.clone()),
    );
    let r = aendere(
        &ord,
        Katalogaenderung::SpalteAnlegen {
            katalog: "Werkstoff".to_owned(),
            groesse: "Schmierung".to_owned(),
            werte: vec!["Fett".to_owned(); 2],
        },
    );
    assert!(matches!(r, Befehlsergebnis::Gespeichert { .. }), "{r:?}");
    let neu = speicher.0.lock().unwrap().get(&p("m.wn")).cloned().unwrap();
    let l = tabellen(&ord);
    let w = l.tabellen.iter().find(|t| t.name == "Werkstoff").unwrap();
    assert!(
        matches!(&w.spalten[2].art, Spaltenart::Tabelle(z) if z == &["Fett", "Oel"]),
        "{neu}"
    );
    let s = l.tabellen.iter().find(|t| t.name == "Schmierung").unwrap();
    assert_eq!(s.bestimmt_von.as_deref(), Some("Werkstoff"), "{neu}");
    let punkt = neu.lines().find(|z| z.starts_with("point")).unwrap();
    assert!(!punkt.contains("Schmierung"), "{punkt}");
    assert!(punkt.contains("Werkstoff = S355"), "{punkt}");
}

/// Mit der Einheit im Kopf wandern auch die Bereichsgrenzen im Kopf in die neue Einheit
/// (sonst blieben sie still falsch).
#[test]
fn einheit_im_kopf_rechnet_den_bereich_mit() {
    let text = "variants W: Re [MPa] 100..500 \"Streckgrenze\", m [kg]\n    S235: 235, 1\n    S355: 355, 2.5\n";
    let speicher = Speicher::default();
    let ord = Ordner::neu(
        [(p("m.wn"), Quelle::Text(text.to_owned()))],
        Box::new(speicher.clone()),
    );
    let r = aendere(
        &ord,
        Katalogaenderung::Spalteneinheit {
            katalog: "W".to_owned(),
            spalte: "Re".to_owned(),
            einheit: "GPa".to_owned(),
        },
    );
    assert!(matches!(r, Befehlsergebnis::Gespeichert { .. }), "{r:?}");
    let neu = speicher.0.lock().unwrap().get(&p("m.wn")).cloned().unwrap();
    assert!(
        neu.contains("Re [GPa] 0.1..0.5 \"Streckgrenze\", m [kg]\n"),
        "{neu}"
    );
    assert!(neu.contains("S235: 0.235, 1"), "{neu}");
}

/// Die Auskunft zu einer Größe sagt, ob sie Spalte einer Variantentabelle ist und welcher
/// (die App zeigt sie dann nicht als eigenen Punktwert).
#[test]
fn groesse_nennt_ihre_tabelle() {
    let b = dienst::Bestand::aus_dateien([(p("m.wn"), Quelle::Text(MODELL.to_owned()))]);
    let infos = b
        .beschreibe_groessen(
            &protokoll::ModellName::neu("m"),
            &[protokoll::GroesseName::neu("E")],
        )
        .unwrap();
    let e = infos[0].spalte.clone().unwrap();
    assert_eq!((e.tabelle.as_str(), e.formel), ("Werkstoff", false));
}

/// Parametersatz aus allen Punkten: je verschiedenem Wertesatz eine Zeile, jeder Punkt wählt
/// seine; ein Punkt, der nicht alle Größen nennt, wählt nichts.
#[test]
fn parametersatz_nimmt_alle_punkte() {
    let text = "quantity F [N] 0.. \"F\"\nquantity L [m] 0.. \"L\"\n\npoint P1: F = 100[N], L = 2[m]\npoint P2: F = 200[N], L = 2[m]\npoint P3: F = 100[N], L = 2[m]\npoint P4: F = 300[N]\n";
    let speicher = Speicher::default();
    let ord = Ordner::neu(
        [(p("m.wn"), Quelle::Text(text.to_owned()))],
        Box::new(speicher.clone()),
    );
    let r = aendere(
        &ord,
        Katalogaenderung::Parametersatz {
            name: "Last".to_owned(),
            groessen: vec!["F".to_owned(), "L".to_owned()],
            punkt: None,
        },
    );
    // Der Hinweis sagt, wie viele Zeilen entstanden und wie viele Punkte wählen.
    let Befehlsergebnis::Gespeichert { nachsatz, .. } = &r else {
        panic!("{r:?}");
    };
    assert!(
        nachsatz.hinweis.contains("2 row") || nachsatz.hinweis.contains("2 Zeile"),
        "{}",
        nachsatz.hinweis
    );
    assert!(
        nachsatz.hinweis.contains("3 point") || nachsatz.hinweis.contains("3 Punkt"),
        "{}",
        nachsatz.hinweis
    );
    let neu = speicher.0.lock().unwrap().get(&p("m.wn")).cloned().unwrap();
    let l = tabellen(&ord);
    let namen: Vec<&str> = l.tabellen[0]
        .zeilen
        .iter()
        .map(|z| z.name.as_str())
        .collect();
    assert_eq!(namen, ["P1", "P2"], "{neu}");
    let zeile = |n: &str| {
        neu.lines()
            .find(|z| z.starts_with(&format!("point {n}:")))
            .unwrap()
            .to_owned()
    };
    assert!(
        zeile("P1").contains("Last = P1") && !zeile("P1").contains("F ="),
        "{neu}"
    );
    assert!(zeile("P2").contains("Last = P2"), "{neu}");
    assert!(zeile("P3").contains("Last = P1"), "{neu}");
    assert!(!zeile("P4").contains("Last"), "{neu}");
}

/// Spalte herauslösen: die Größe ist wieder eine `quantity`-Zeile, jeder Punkt mit Wahl
/// bekommt den Wert seiner Zeile (ein Formelzelle lässt ihn leer).
#[test]
fn spalte_herausloesen_stellt_die_punktwerte_wieder_her() {
    let text = "quantity b [mm] 0.. \"b\"\n\nvariants Last: F [N] 0.. \"Kraft\", L [m]\n    P1: 100, 2\n    P2: 200, 2\n    P3: 2*b, 2\n\npoint A: Last = P1, b = 5[mm]\npoint B: Last = P2\npoint C: Last = P3\n";
    let speicher = Speicher::default();
    let ord = Ordner::neu(
        [(p("m.wn"), Quelle::Text(text.to_owned()))],
        Box::new(speicher.clone()),
    );
    let r = aendere(
        &ord,
        Katalogaenderung::SpalteHerausloesen {
            katalog: "Last".to_owned(),
            groesse: "F".to_owned(),
        },
    );
    assert!(matches!(r, Befehlsergebnis::Gespeichert { .. }), "{r:?}");
    let neu = speicher.0.lock().unwrap().get(&p("m.wn")).cloned().unwrap();
    assert!(neu.contains("quantity F [N] 0.. \"Kraft\""), "{neu}");
    let zeile = |n: &str| {
        neu.lines()
            .find(|z| z.starts_with(&format!("point {n}:")))
            .unwrap()
            .to_owned()
    };
    assert!(
        zeile("A").contains("F = 100[N]") && zeile("A").contains("Last = P1"),
        "{neu}"
    );
    assert!(zeile("B").contains("F = 200[N]"), "{neu}");
    assert!(!zeile("C").contains("F ="), "{neu}");
}

/// Zeile abwandeln: Kopie unter freiem Namen direkt darunter.
#[test]
fn zeile_abwandeln_kopiert_die_zeile_direkt_darunter() {
    let speicher = Speicher::default();
    let ord = Ordner::neu(
        [(p("m.wn"), Quelle::Text(MODELL.to_owned()))],
        Box::new(speicher.clone()),
    );
    let r = aendere(
        &ord,
        Katalogaenderung::ZeileAbwandeln {
            katalog: "Werkstoff".to_owned(),
            zeile: "S235".to_owned(),
            name: String::new(),
        },
    );
    assert!(matches!(r, Befehlsergebnis::Gespeichert { .. }), "{r:?}");
    let l = tabellen(&ord);
    let namen: Vec<&str> = l.tabellen[0]
        .zeilen
        .iter()
        .map(|z| z.name.as_str())
        .collect();
    assert_eq!(namen, ["S235", "S235_2", "S355"]);
    let z = &l.tabellen[0].zeilen[1];
    assert_eq!(z.zellen[1].text, "235");
}

/// Ein Skizzenplatz erscheint als Spalte mit den Skizzen der Ebene zur Wahl; seine Zellen
/// lassen sich setzen, und eine Spalte `sketch …` lässt sich anlegen.
#[test]
fn skizzenplatz_ist_eine_spalte_mit_skizzenwahl() {
    let sk = |n: &str| {
        format!(
            "sketch {n} [mm] \"s\"\n    point A 0, 0\n    point B 10, 0\n    point C 10, 10\n    point D 0, 10\n    line A B\n    line B C\n    line C D\n    line D A\n    horizontal A B\n    vertical B C\n    horizontal C D\n    vertical D A\n    distance A B = b\n    distance B C = b\nend\n\n"
        )
    };
    let text = format!(
        "quantity b [mm] 0..\nquantity A [mm^2] 0.. = Profil.area()\n\n{}{}variants Form: sketch Profil \"Form\"\n    Eins: S1\n    Zwei: S2\n",
        sk("S1"),
        sk("S2")
    );
    let speicher = Speicher::default();
    let ord = Ordner::neu(
        [(p("m.wn"), Quelle::Text(text))],
        Box::new(speicher.clone()),
    );
    let l = tabellen(&ord);
    let t = &l.tabellen[0];
    assert_eq!(t.spalten[0].name, "Profil");
    assert_eq!(
        t.spalten[0].art,
        protokoll::Spaltenart::Skizze(vec!["S1".to_owned(), "S2".to_owned()])
    );
    assert_eq!(t.zeilen[1].zellen[0].text, "S2");
    let r = aendere(
        &ord,
        Katalogaenderung::Zelle {
            katalog: "Form".to_owned(),
            zeile: "Eins".to_owned(),
            spalte: "Profil".to_owned(),
            wert: "S2".to_owned(),
        },
    );
    assert!(matches!(r, Befehlsergebnis::Gespeichert { .. }), "{r:?}");
    let neu = speicher.0.lock().unwrap().get(&p("m.wn")).cloned().unwrap();
    assert!(neu.contains("Eins: S2"), "{neu}");
    // Ein weiterer Platz lässt sich als Spalte anlegen.
    let r = aendere(
        &ord,
        Katalogaenderung::SpalteAnlegen {
            katalog: "Form".to_owned(),
            groesse: "sketch Zweit \"zweite Skizze\"".to_owned(),
            werte: vec!["S1".to_owned(), "S1".to_owned()],
        },
    );
    assert!(matches!(r, Befehlsergebnis::Gespeichert { .. }), "{r:?}");
    let neu = speicher.0.lock().unwrap().get(&p("m.wn")).cloned().unwrap();
    assert!(
        neu.contains("variants Form: sketch Profil \"Form\", sketch Zweit \"zweite Skizze\""),
        "{neu}"
    );
}

/// Ein Skizzenplatz erklärt sich im Kopf selbst, und die Liste nennt die Skizzen der Ebene
/// (für einen neuen Platz).
#[test]
fn skizzenplatz_hat_beschreibung_und_liste_nennt_skizzen() {
    let text = include_str!("../../modelle/kragarm_formen.wn");
    let ord = Ordner::neu(
        [(p("m.wn"), Quelle::Text(text.to_owned()))],
        Box::new(Speicher::default()),
    );
    let liste = tabellen(&ord);
    let form = liste.tabellen.iter().find(|t| t.name == "Form").unwrap();
    let profil = form.spalten.iter().find(|s| s.name == "Profil").unwrap();
    assert_eq!(profil.beschreibung, "Skizze des Trägers");
    assert_eq!(liste.skizzen, ["Rechteck", "Rohr", "Kreis"]);
}

/// Ein Platz am Rand eines Teils, der Spalte einer Tabelle des Bausteins ist, nennt sie
/// (man bindet die Tabelle, nicht die Spalte).
#[test]
fn platz_einer_spalte_nennt_die_tabelle_im_teil() {
    use protokoll::{EbenenAnfrage, Ebenenelement, Ebeneninhalt};
    let text = "component Rohr\n    port d [m] 0..\n    variants Reihe: d, DN [1] 0..\n        DN25: 0.0285, 25\n        DN50: 0.0545, 50\nend\npart r1: Rohr\npoint P: r1.Reihe = DN25\n";
    let ord = Ordner::neu(
        [(p("m.wn"), Quelle::Text(text.to_owned()))],
        Box::new(Speicher::default()),
    );
    let bild = ord
        .bestand()
        .ebene(&EbenenAnfrage {
            datei: p("m.wn"),
            ebene: Ebenenwahl::Oberste,
            fenster: None,
            frage: None,
            um: None,
            punkt: None,
            eingeklappt: Vec::new(),
        })
        .unwrap();
    let Ebeneninhalt::Lage(l) = bild.inhalt else {
        panic!("keine Lage");
    };
    let platz = l
        .knoten
        .iter()
        .find_map(|k| match &k.element {
            Ebenenelement::Teil { anschluesse, .. } => anschluesse.iter().find(|a| a.name == "d"),
            _ => None,
        })
        .unwrap();
    assert_eq!(platz.spalte_von.as_deref(), Some("Reihe"));
}

/// Im Bild einer Frage mit fester Form sind die nicht gewählten Skizzen abgeblendet; ihre
/// Fälle stehen nicht unter „Fälle“ der Antwort (sie gehören dem Skizzenplatz).
#[test]
fn nicht_gewaehlte_skizzen_sind_im_bild_der_frage_abgeblendet() {
    use protokoll::{EbenenAnfrage, Ebenenelement, Ebeneninhalt, Wahl};
    let text = include_str!("../../modelle/kragarm_formen.wn");
    let ord = Ordner::neu(
        [(p("m.wn"), Quelle::Text(text.to_owned()))],
        Box::new(Speicher::default()),
    );
    let frage = protokoll::Frage {
        wahlen: vec![Wahl {
            auswahl: protokoll::AuswahlName::neu("Form"),
            zeile: protokoll::ZeilenName::neu("Rohr"),
        }],
        ..protokoll::Frage::leer(protokoll::ModellName::neu("m"))
    };
    let bild = ord
        .bestand()
        .ebene(&EbenenAnfrage {
            datei: p("m.wn"),
            ebene: Ebenenwahl::Oberste,
            fenster: None,
            frage: Some(frage),
            um: None,
            punkt: None,
            eingeklappt: Vec::new(),
        })
        .unwrap();
    let Ebeneninhalt::Lage(l) = bild.inhalt else {
        panic!("keine Lage");
    };
    let abgeblendet: Vec<(String, bool)> = l
        .knoten
        .iter()
        .filter_map(|k| match &k.element {
            Ebenenelement::Werkzeug(w) => Some((w.name.clone(), w.abgeblendet)),
            _ => None,
        })
        .collect();
    assert!(
        abgeblendet.contains(&("Rohr".to_owned(), false)),
        "{abgeblendet:?}"
    );
    assert!(
        abgeblendet.contains(&("Rechteck".to_owned(), true)),
        "{abgeblendet:?}"
    );
    assert!(
        abgeblendet.contains(&("Kreis".to_owned(), true)),
        "{abgeblendet:?}"
    );
}
