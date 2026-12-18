//! Bild einer Ebene (M18 A5): oberste Ebene und Bausteine, Lage ohne Überdeckung und ohne
//! Zufall, Werte einer Frage je Verwendung, Fenster, Grenzen und Zeit.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use dienst::{Bestand, Quelle};
use protokoll::{
    BausteinName, DateiPfad, EbenenAnfrage, EbenenFehler, Ebenenbild, Ebenenelement, Ebeneninhalt,
    Ebenenlage, Ebenenwahl, Eintrag, Elementwert, Frage, GRENZE_EBENE, GroesseName, Kasten,
    ModellName, Rolle, TeilPfad, Verbindungsart,
};

const KETTE: &str = include_str!("../../modelle/getriebe_kette.wn");
const KRAN: &str = include_str!("../../pruefung/modelle/kran_frueh.wn");
const STUFE: &str = include_str!("../../pruefung/modelle/bibliothek/stufe.wn");
const KETTE_NUTZE: &str = include_str!("../../pruefung/modelle/kette_mit_nutze.wn");

fn p(text: &str) -> DateiPfad {
    DateiPfad::neu(text).unwrap()
}

fn bestand() -> Bestand {
    Bestand::aus_dateien([
        (p("getriebe_kette.wn"), Quelle::Text(KETTE.into())),
        (p("kran_frueh.wn"), Quelle::Text(KRAN.into())),
        (p("bibliothek/stufe.wn"), Quelle::Text(STUFE.into())),
        (p("kette_mit_nutze.wn"), Quelle::Text(KETTE_NUTZE.into())),
    ])
}

fn anfrage(datei: &str, ebene: Ebenenwahl) -> EbenenAnfrage {
    EbenenAnfrage {
        datei: p(datei),
        ebene,
        fenster: None,
        frage: None,
        um: None,
        punkt: None,
        eingeklappt: Vec::new(),
    }
}

fn stufe() -> Ebenenwahl {
    Ebenenwahl::Baustein(BausteinName::neu("Stufe"))
}

fn lage(bild: &Ebenenbild) -> &Ebenenlage {
    match &bild.inhalt {
        Ebeneninhalt::Lage(l) => l,
        anders => panic!("keine Lage: {anders:?}"),
    }
}

fn schneidet(a: &Kasten, b: &Kasten) -> bool {
    a.x < b.x + b.breite && b.x < a.x + a.breite && a.y < b.y + b.hoehe && b.y < a.y + a.hoehe
}

/// Punkte entlang einer Verbindung, höchstens eine Einheit auseinander: von Mitte über
/// die Zwischenpunkte zu Mitte.
fn weg(von: (f64, f64), zwischen: &[protokoll::Wegpunkt], nach: (f64, f64)) -> Vec<(f64, f64)> {
    let mut ecken = vec![von];
    ecken.extend(zwischen.iter().map(|w| (w.x, w.y)));
    ecken.push(nach);
    let mut punkte = Vec::new();
    for paar in ecken.windows(2) {
        let [p, q] = paar else { continue };
        let schritte = 2000_u32;
        for i in 0..=schritte {
            let t = f64::from(i) / f64::from(schritte);
            punkte.push((p.0 + t * (q.0 - p.0), p.1 + t * (q.1 - p.1)));
        }
    }
    punkte
}

/// Keine Verbindung läuft durch einen fremden Kasten (geprüft an dichten Punkten, nicht
/// mit dem Verfahren des Dienstes).
fn keine_linie_durch_fremde(l: &Ebenenlage) {
    let mitte = |k: &Kasten| (k.x + k.breite / 2.0, k.y + k.hoehe / 2.0);
    for v in &l.verbindungen {
        let a = &l.knoten(v.a).unwrap().kasten;
        let b = &l.knoten(v.b).unwrap().kasten;
        let punkte = weg(mitte(a), &v.weg, mitte(b));
        for (i, k) in l.knoten.iter().enumerate() {
            if i == v.a.stelle() || i == v.b.stelle() {
                continue;
            }
            let kk = &k.kasten;
            let drin = punkte.iter().any(|(x, y)| {
                *x > kk.x && *x < kk.x + kk.breite && *y > kk.y && *y < kk.y + kk.hoehe
            });
            assert!(
                !drin,
                "Verbindung {:?}–{:?} läuft durch {:?}",
                l.knoten(v.a).unwrap().element,
                l.knoten(v.b).unwrap().element,
                k.element
            );
        }
    }
}

/// Keine zwei Kästen überdecken sich, alle liegen in der Lage, keine Linie läuft durch
/// einen fremden Kasten.
fn ohne_ueberdeckung(l: &Ebenenlage) {
    keine_linie_durch_fremde(l);
    for (i, a) in l.knoten.iter().enumerate() {
        let k = &a.kasten;
        assert!(k.x >= 0.0 && k.y >= 0.0, "{k:?}");
        assert!(
            k.x + k.breite <= l.breite && k.y + k.hoehe <= l.hoehe,
            "{k:?}"
        );
        for b in l.knoten.iter().skip(i + 1) {
            assert!(
                !schneidet(k, &b.kasten),
                "{:?} überdeckt {:?}",
                a.element,
                b.element
            );
        }
    }
}

fn zahl(l: &Ebenenlage, art: fn(&Ebenenelement) -> bool) -> usize {
    l.knoten.iter().filter(|k| art(&k.element)).count()
}

fn ist_teil(e: &Ebenenelement) -> bool {
    matches!(e, Ebenenelement::Teil { .. })
}
fn ist_block(e: &Ebenenelement) -> bool {
    matches!(e, Ebenenelement::Block(_))
}
fn ist_groesse(e: &Ebenenelement) -> bool {
    matches!(e, Ebenenelement::Groesse(_))
}

#[test]
fn oberste_ebene_der_kette() {
    let b = bestand();
    let bild = b
        .ebene(&anfrage("getriebe_kette.wn", Ebenenwahl::Oberste))
        .unwrap();
    let l = lage(&bild);
    ohne_ueberdeckung(l);
    assert_eq!(zahl(l, ist_teil), 2);
    let bloecke: Vec<&str> = l
        .knoten
        .iter()
        .filter_map(|k| match &k.element {
            Ebenenelement::Block(b) => Some(b.name.name().als_str()),
            _ => None,
        })
        .collect();
    assert_eq!(bloecke, ["Drehzahl 1-2"]);
    // Die Teile mit Baustein, Zahl der Verwendungen und Übergaben.
    for k in &l.knoten {
        if let Ebenenelement::Teil {
            baustein,
            verwendungen,
            gleichgesetzt,
            ..
        } = &k.element
        {
            assert_eq!(baustein.als_str(), "Stufe");
            assert_eq!(*verwendungen, 2);
            assert!(gleichgesetzt.iter().any(|g| g.innen == "alpha"));
        }
    }
    // Beschreibung, Einheit und Art je Größe.
    let n2 = l
        .knoten
        .iter()
        .find_map(|k| match &k.element {
            Ebenenelement::Groesse(g) if g.name.als_str() == "n2" => Some(g),
            _ => None,
        })
        .unwrap();
    assert_eq!(n2.beschreibung, "Drehzahl der Zwischenwelle");
    assert_eq!(n2.einheit, "1/s");
    // Der Block verwendet n2 und die Größen n und u von s1: Port zu n2, je eine Linie zu
    // den Plätzen n und u des Teils s1.
    let ports = l
        .verbindungen
        .iter()
        .filter(|v| v.art == Verbindungsart::Port)
        .count();
    assert_eq!(ports, 1);
    let mut plaetze: Vec<&str> = l
        .verbindungen
        .iter()
        .filter_map(|v| match &v.art {
            Verbindungsart::Teilgroesse { innen } => Some(innen.as_str()),
            _ => None,
        })
        .collect();
    plaetze.sort_unstable();
    assert_eq!(plaetze, ["n", "u"]);
    assert!(
        l.verbindungen
            .iter()
            .any(|v| matches!(&v.art, Verbindungsart::Uebergabe { innen } if innen == "n"))
    );
    assert_eq!(bild.kopf.zeilen.erste, 1);
    assert!(bild.kopf.verwendungen.is_empty());
}

#[test]
fn ebene_stufe_zweimal_dieselbe_lage() {
    let b = bestand();
    let bild = b.ebene(&anfrage("getriebe_kette.wn", stufe())).unwrap();
    let l = lage(&bild);
    ohne_ueberdeckung(l);
    // Wie in M17: 35 Größen und 25 Blöcke auf der eigenen Ebene.
    assert_eq!((zahl(l, ist_groesse), zahl(l, ist_block)), (35, 25));
    assert_eq!(
        bild.kopf.verwendungen,
        [TeilPfad::neu("s1"), TeilPfad::neu("s2")]
    );
    assert_eq!(bild.kopf.datei, p("getriebe_kette.wn"));
    assert_eq!(bild.kopf.zeilen.erste, 6);
    assert_eq!(bild.kopf.zeilen.letzte, 70);
    // Die Größe n trägt ihre Beschreibung; die Zeile führt in den Text.
    let n = l
        .knoten
        .iter()
        .find(|k| matches!(&k.element, Ebenenelement::Groesse(g) if g.name.als_str() == "n"))
        .unwrap();
    assert_eq!(n.zeilen.erste, 8);
    // Zweimal angefragt, einmal aus einem neuen Bestand: dieselbe Lage.
    assert_eq!(
        b.ebene(&anfrage("getriebe_kette.wn", stufe())).unwrap(),
        bild
    );
    assert_eq!(
        bestand()
            .ebene(&anfrage("getriebe_kette.wn", stufe()))
            .unwrap(),
        bild
    );
}

#[test]
fn bibliothek_allein_und_ihre_verwendungen() {
    let b = bestand();
    let bild = b.ebene(&anfrage("bibliothek/stufe.wn", stufe())).unwrap();
    let l = lage(&bild);
    ohne_ueberdeckung(l);
    assert_eq!((zahl(l, ist_groesse), zahl(l, ist_block)), (35, 25));
    assert!(bild.kopf.verwendungen.is_empty());
    assert_eq!(bild.kopf.datei, p("bibliothek/stufe.wn"));
    let alle: Vec<(&str, &str)> = bild
        .kopf
        .alle_verwendungen
        .iter()
        .map(|v| (v.modell.als_str(), v.pfad.als_str()))
        .collect();
    assert_eq!(alle, [("kette_mit_nutze", "s1"), ("kette_mit_nutze", "s2")]);
    // Aus dem nutzenden Modell geöffnet: der Baustein steht in der Bibliothek.
    let genutzt = b.ebene(&anfrage("kette_mit_nutze.wn", stufe())).unwrap();
    assert_eq!(genutzt.kopf.datei, p("bibliothek/stufe.wn"));
    assert_eq!(genutzt.kopf.verwendungen.len(), 2);
    assert_eq!(lage(&genutzt).knoten, l.knoten);
    // Mit Frage gibt es ohne Verwendung keine Werte.
    let mit_frage = EbenenAnfrage {
        frage: Some(Frage {
            modell: ModellName::neu("bibliothek/stufe"),
            ..frage()
        }),
        ..anfrage("bibliothek/stufe.wn", stufe())
    };
    let werte = b.ebene(&mit_frage).unwrap().werte.unwrap();
    assert!(werte.is_err() || werte.unwrap().is_empty());
}

#[test]
fn kran_flach_mit_23_bloecken() {
    let bild = bestand()
        .ebene(&anfrage("kran_frueh.wn", Ebenenwahl::Oberste))
        .unwrap();
    let l = lage(&bild);
    ohne_ueberdeckung(l);
    assert_eq!(zahl(l, ist_block), 23);
}

/// Die Frage aus M9: erste Stufe aus `AP2_Stufe1`, zweite mit eigenen Werten, gesucht die
/// Pressung beider Stufen.
fn frage() -> Frage {
    let bekannt = [
        ("s1.T", "205.0593"),
        ("s1.n", "25"),
        ("s1.z1", "21"),
        ("s1.z2", "60"),
        ("s1.m", "0.003"),
        ("s1.a", "0.125"),
        ("s1.bw", "0.035"),
        ("s1.KHb", "1.7"),
        ("s1.fK", "290.58"),
        ("alpha", "0.3490658503988659"),
        ("KA", "1.1"),
        ("ZE", "0.1898"),
        ("sigHzul", "1200"),
        ("x_max", "1.5"),
        ("s2.T", "585.9"),
        ("s2.z1", "21"),
        ("s2.z2", "60"),
        ("s2.m", "0.004"),
        ("s2.a", "0.165"),
        ("s2.bw", "0.045"),
        ("s2.KHb", "1.7"),
        ("s2.fK", "290.58"),
    ];
    let mut groessen: Vec<Eintrag> = bekannt
        .iter()
        .map(|(n, w)| Eintrag {
            groesse: GroesseName::neu(*n),
            rolle: Rolle::Bekannt((*w).into()),
        })
        .collect();
    for g in ["s1.sigH1", "s2.sigH1"] {
        groessen.push(Eintrag {
            groesse: GroesseName::neu(g),
            rolle: Rolle::Gesucht,
        });
    }
    Frage {
        modell: ModellName::neu("getriebe_kette"),
        groessen,
        nachweise: vec![],
        start: Some(protokoll::PunktName::neu("AP2_Stufe1")),
        zusatz: vec![],
        wahlen: vec![],
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
        spanne: None,
        achsen: Vec::new(),
    }
}

#[test]
fn mit_frage_die_werte_beider_verwendungen() {
    let b = bestand();
    let ohne = b.ebene(&anfrage("getriebe_kette.wn", stufe())).unwrap();
    let bild = b
        .ebene(&EbenenAnfrage {
            frage: Some(frage()),
            ..anfrage("getriebe_kette.wn", stufe())
        })
        .unwrap();
    // Die Lage ändert sich durch die Frage nicht.
    assert_eq!(bild.inhalt, ohne.inhalt);
    let l = lage(&bild);
    let nr = |name: &str| {
        l.knoten
            .iter()
            .position(
                |k| matches!(&k.element, Ebenenelement::Groesse(g) if g.name.als_str() == name),
            )
            .and_then(protokoll::KnotenNr::aus_stelle)
            .unwrap()
    };
    let werte = bild.werte.clone().unwrap().unwrap();
    assert_eq!(werte.len(), 2);
    let wert = |i: usize, name: &str| {
        werte[i]
            .werte
            .iter()
            .find(|(k, _)| *k == nr(name))
            .map(|(_, w)| w.clone())
    };
    assert_eq!(werte[0].pfad, TeilPfad::neu("s1"));
    assert_eq!(werte[1].pfad, TeilPfad::neu("s2"));
    assert_eq!(
        wert(0, "T"),
        Some(Elementwert::Bekannt {
            wert: "205.0593".into()
        })
    );
    assert_eq!(
        wert(1, "T"),
        Some(Elementwert::Bekannt {
            wert: "585.9".into()
        })
    );
    // Übergeben: alpha steht in beiden Verwendungen für dieselbe Größe außen.
    assert_eq!(wert(0, "alpha"), wert(1, "alpha"));
    let gesucht = |i| match wert(i, "sigH1") {
        Some(Elementwert::Gesucht { wert: Some(w) }) => w,
        anders => panic!("{anders:?}"),
    };
    assert!(gesucht(0) > 0.0 && gesucht(1) > 0.0);
    assert!(
        (gesucht(0) - gesucht(1)).abs() > 1.0,
        "Werte von s1 und s2 verschieden"
    );
}

#[test]
fn fenster_zeigt_einen_ausschnitt_derselben_lage() {
    let b = bestand();
    let ganz = b.ebene(&anfrage("getriebe_kette.wn", stufe())).unwrap();
    let ganz = lage(&ganz);
    let fenster = Kasten {
        x: 0.0,
        y: 0.0,
        breite: ganz.breite / 2.0,
        hoehe: ganz.hoehe / 2.0,
    };
    let bild = b
        .ebene(&EbenenAnfrage {
            fenster: Some(fenster),
            ..anfrage("getriebe_kette.wn", stufe())
        })
        .unwrap();
    let l = lage(&bild);
    assert_eq!((l.breite, l.hoehe), (ganz.breite, ganz.hoehe));
    assert!(!l.knoten.is_empty() && l.ausserhalb > 0);
    assert_eq!(l.knoten.len() + l.ausserhalb, ganz.knoten.len());
    for k in &l.knoten {
        assert!(schneidet(&k.kasten, &fenster));
        assert!(ganz.knoten.contains(k), "dieselbe Lage wie ohne Fenster");
    }
    assert!(!l.stummel.is_empty());
    for s in &l.stummel {
        assert!(!schneidet(&s.aussen, &fenster));
        assert!(l.knoten(s.innen).is_some());
    }
}

/// Ein Modell aus `n` Größen ohne Blöcke.
fn flach(n: usize) -> String {
    let mut text = String::new();
    for i in 0..n {
        let _ = writeln!(text, "quantity x{i} [1]");
    }
    text
}

#[test]
fn grenzen_und_fehler() {
    let b = bestand();
    assert_eq!(
        b.ebene(&anfrage("gibt_es_nicht.wn", Ebenenwahl::Oberste)),
        Err(EbenenFehler::UnbekannteDatei {
            datei: p("gibt_es_nicht.wn")
        })
    );
    assert!(matches!(
        b.ebene(&anfrage(
            "getriebe_kette.wn",
            Ebenenwahl::Baustein(BausteinName::neu("Fehlt"))
        )),
        Err(EbenenFehler::UnbekannterBaustein { .. })
    ));
    // Eine flache Ebene über der Grenze: keine Lage, nur die Zahl.
    let gross = flach(GRENZE_EBENE + 1);
    let b = Bestand::aus_dateien([(p("gross.wn"), Quelle::Text(gross))]);
    let bild = b.ebene(&anfrage("gross.wn", Ebenenwahl::Oberste)).unwrap();
    assert_eq!(
        bild.inhalt,
        Ebeneninhalt::EbeneZuGross {
            elemente: GRENZE_EBENE + 1,
            grenze: GRENZE_EBENE
        }
    );
    // Unter der Grenze der Ebene, aber über der des Bilds: Zahlen und Ausdehnung.
    let mittel = flach(400);
    let b = Bestand::aus_dateien([(p("mittel.wn"), Quelle::Text(mittel))]);
    let bild = b.ebene(&anfrage("mittel.wn", Ebenenwahl::Oberste)).unwrap();
    assert!(matches!(
        bild.inhalt,
        Ebeneninhalt::ZuGross { elemente: 400, breite, hoehe, .. } if breite > 0.0 && hoehe > 0.0
    ));
    // Ohne Übertragung (Desktop-App): die ganze Lage, gleich gelegt.
    let ganz = b
        .ebene_ganz(&anfrage("mittel.wn", Ebenenwahl::Oberste))
        .unwrap();
    assert_eq!(lage(&ganz).knoten.len(), 400);
}

/// A6: Bild einer Ebene mit 60 Elementen unter 5 ms (Release), gerechnet ohne gemerkte
/// Lage.
#[test]
fn zeit_ebene_mit_60_elementen() {
    let mut bestes = Duration::MAX;
    for _ in 0..5 {
        let b = bestand();
        let beginn = Instant::now();
        let bild = b.ebene(&anfrage("getriebe_kette.wn", stufe())).unwrap();
        bestes = bestes.min(beginn.elapsed());
        assert_eq!(lage(&bild).knoten.len(), 60);
    }
    println!("Bild der Ebene Stufe (60 Elemente): {bestes:.2?}");
    if !cfg!(debug_assertions) {
        assert!(bestes < Duration::from_millis(5), "{bestes:?}");
    }
}

#[test]
fn uebersicht_fuer_baum_und_hinweise() {
    let b = bestand();
    let u = b
        .uebersicht(&protokoll::UebersichtAnfrage {
            datei: p("getriebe_kette.wn"),
            unter: None,
        })
        .unwrap();
    assert_eq!(u.bausteine.len(), 1);
    assert_eq!(u.bausteine[0].name, BausteinName::neu("Stufe"));
    assert_eq!(u.bausteine[0].verwendungen, 2);
    let teile: Vec<&str> = u.teile.iter().map(|t| t.pfad.als_str()).collect();
    assert_eq!(teile, ["s1", "s2"]);
    // Hinweise im Code: Größen der Bausteine mit Beschreibung, je Name einmal.
    let t = u.groessen.iter().find(|g| g.name.als_str() == "T").unwrap();
    assert_eq!(t.beschreibung, "Drehmoment am Ritzel");
    let kinder = b
        .uebersicht(&protokoll::UebersichtAnfrage {
            datei: p("getriebe_kette.wn"),
            unter: Some(TeilPfad::neu("s1")),
        })
        .unwrap();
    assert!(kinder.teile.is_empty());
    // Bibliothek: der Baustein ohne Verwendung, keine Teile.
    let bib = b
        .uebersicht(&protokoll::UebersichtAnfrage {
            datei: p("bibliothek/stufe.wn"),
            unter: None,
        })
        .unwrap();
    assert_eq!(bib.bausteine.len(), 1);
    assert!(bib.teile.is_empty());
    let kran = b
        .uebersicht(&protokoll::UebersichtAnfrage {
            datei: p("kran_frueh.wn"),
            unter: None,
        })
        .unwrap();
    let q = kran
        .groessen
        .iter()
        .find(|g| g.name.als_str() == "Q")
        .unwrap();
    assert_eq!(q.beschreibung, "Nutzlast");
}

/// Mit Frage: was die Antwort mitrechnet, ohne bekannt, gesucht oder Nachweis zu sein,
/// heißt „im Ausschnitt“; was nicht in sie eingeht, hat keinen Wert (die App zeichnet
/// es blass).
#[test]
fn mit_frage_der_ausschnitt_und_der_rest() {
    let b = bestand();
    let bild = b
        .ebene(&EbenenAnfrage {
            frage: Some(frage()),
            ..anfrage("getriebe_kette.wn", stufe())
        })
        .unwrap();
    let l = lage(&bild);
    let werte = bild.werte.clone().unwrap().unwrap();
    let s1 = &werte[0];
    let wert = |name: &str| {
        let i = l
            .knoten
            .iter()
            .position(|k| match &k.element {
                Ebenenelement::Groesse(g) => g.name.als_str() == name,
                Ebenenelement::Block(b) => b.name.to_string() == name,
                _ => false,
            })
            .unwrap();
        s1.werte
            .iter()
            .find(|(k, _)| k.stelle() == i)
            .map(|(_, w)| w.clone())
    };
    // Zwischen den Bekannten und sigH1: Umfangskraft Ft wird mitgerechnet und zeigt den
    // Wert, den sie beim Lösen bekam (Befund O1).
    assert!(
        matches!(wert("Ft"), Some(Elementwert::Zwischen { wert }) if wert > 0.0),
        "{:?}",
        wert("Ft")
    );
    let im_ausschnitt = s1
        .werte
        .iter()
        .filter(|(_, w)| matches!(w, Elementwert::ImAusschnitt | Elementwert::Zwischen { .. }))
        .count();
    assert!(im_ausschnitt >= 3, "nur {im_ausschnitt} im Ausschnitt");
    // Nicht alles der Ebene geht in sigH1 ein.
    assert!(s1.werte.len() < l.knoten.len());
}

/// Der Finder findet über Name und Beschreibung, auch in Bausteinen, und nennt die Ebene.
#[test]
fn finder_findet_in_allen_ebenen() {
    let b = bestand();
    let suche = |text: &str| {
        b.finde(&protokoll::FindAnfrage {
            datei: p("getriebe_kette.wn"),
            text: text.into(),
        })
        .unwrap()
    };
    // Beschreibung „Gemeinsame Zahnbreite“ der Größe bw im Baustein Stufe.
    let funde = suche("zahnbreite");
    assert!(
        funde.iter().any(|f| matches!(f,
            protokoll::Fund::Element { ebene: Some(e), element, .. }
                if e.als_str() == "Stufe"
                    && matches!(element.as_ref(), Ebenenelement::Groesse(g) if g.name.als_str() == "bw"))),
        "{funde:?}"
    );
    // Der Name zählt vor der Beschreibung: genau `alpha` zuerst.
    let funde = suche("alpha");
    assert!(
        matches!(funde.first(), Some(protokoll::Fund::Element { element, .. })
            if matches!(element.as_ref(), Ebenenelement::Groesse(g) if g.name.als_str() == "alpha")),
        "{funde:?}"
    );
    assert!(suche("").is_empty());
    assert!(
        suche("stufe")
            .iter()
            .any(|f| matches!(f, protokoll::Fund::Baustein { .. }))
    );
    assert!(
        suche("kran")
            .iter()
            .any(|f| matches!(f, protokoll::Fund::Datei { .. }))
    );
}

/// Unscharf: Wörter in beliebiger Reihenfolge, Tippfehler, je Verwendung ein Treffer.
#[test]
fn finder_unscharf_und_je_verwendung() {
    let b = bestand();
    let suche = |text: &str| {
        b.finde(&protokoll::FindAnfrage {
            datei: p("getriebe_kette.wn"),
            text: text.into(),
        })
        .unwrap()
    };
    let ist_bw = |f: &protokoll::Fund| {
        matches!(f, protokoll::Fund::Element { element, .. }
            if matches!(element.as_ref(), Ebenenelement::Groesse(g) if g.name.als_str() == "bw"))
    };
    // Zwei Wörter vertauscht, eins mit Tippfehler.
    assert!(
        suche("breite zahn").iter().any(ist_bw),
        "{:?}",
        suche("breite zahn")
    );
    assert!(suche("zahnbriete").iter().any(ist_bw));
    // Je Verwendung von Stufe (s1, s2) ein Treffer mit Ort.
    let orte: Vec<String> = suche("zahnbreite")
        .iter()
        .filter(|f| ist_bw(f))
        .filter_map(|f| match f {
            protokoll::Fund::Element { ort: Some(o), .. } => Some(o.to_string()),
            _ => None,
        })
        .collect();
    assert_eq!(orte, ["s1", "s2"]);
    // Kurzform mit Anfangsbuchstaben: „efaktor“ für „Elastizitätsfaktor“.
    assert!(
        suche("efaktor")
            .iter()
            .any(|f| matches!(f, protokoll::Fund::Element { element, .. }
        if matches!(element.as_ref(), Ebenenelement::Groesse(g) if g.name.als_str() == "ZE")))
    );
}

/// Der leere Finder schlägt vor, was einer Frage ohne gesuchte Größe zu fragen wäre.
#[test]
fn finder_vorschlaege_ohne_gesucht() {
    let b = bestand();
    let frage = protokoll::Frage {
        modell: protokoll::ModellName::neu("kran_frueh"),
        groessen: Vec::new(),
        nachweise: Vec::new(),
        start: None,
        zusatz: Vec::new(),
        wahlen: Vec::new(),
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
        spanne: None,
        achsen: Vec::new(),
    };
    let v = b.vorschlage(&p("kran_frueh.wn"), &frage).unwrap();
    assert!(!v.is_empty());
    assert!(
        v.iter().all(|x| x.grund.contains("noch nicht gefragt")),
        "{v:?}"
    );
}

/// Passende Nachweise: Mit der Frage auswertbar, ohne sie unbestimmt zu machen.
#[test]
fn passende_nachweise_der_kette() {
    let b = bestand();
    let passend = b.passende_nachweise(&frage()).unwrap();
    let namen: Vec<String> = passend.iter().map(|n| n.name.to_string()).collect();
    for n in &namen {
        let mut f = frage();
        f.nachweise.push(protokoll::BlockName::neu(n));
        assert!(b.frage(&f).is_ok(), "{n} passt nicht: {:?}", b.frage(&f));
    }
}

/// Punkt übernehmen: Werte, die aus den übrigen des Punkts folgen, sind als Folge markiert;
/// mit den Eingängen allein als bekannt ist die Frage nicht überbestimmt.
#[test]
fn punkt_mit_folgegroessen() {
    let bst = bestand();
    let punkte = bst.punkte(&ModellName::neu("kran_frueh")).unwrap();
    let punkt = punkte.eintraege().first().unwrap();
    assert!(
        punkt.werte.iter().any(|w| w.folge),
        "Beispielkran nennt auch Folgegrößen"
    );
    let masse = punkt
        .werte
        .iter()
        .find(|w| w.groesse.name.als_str() == "m_ges")
        .unwrap();
    assert!(masse.folge, "m_ges folgt aus den Abmessungen");
    let mut groessen: Vec<Eintrag> = punkt
        .werte
        .iter()
        .filter(|w| !w.folge)
        .map(|w| Eintrag {
            groesse: w.groesse.name.clone(),
            rolle: Rolle::Bekannt(w.wert.to_string()),
        })
        .collect();
    groessen.push(Eintrag {
        groesse: GroesseName::neu("m_ges"),
        rolle: Rolle::Gesucht,
    });
    let fr = Frage {
        modell: ModellName::neu("kran_frueh"),
        groessen,
        nachweise: vec![],
        start: Some(punkt.name.clone()),
        zusatz: vec![],
        wahlen: vec![],
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
        spanne: None,
        achsen: Vec::new(),
    };
    let antwort = bst.frage(&fr).unwrap();
    assert!(
        antwort.ueberzaehlig.stellen.is_empty(),
        "{:?}",
        antwort.ueberzaehlig
    );
}

/// Ein Nachweis, dessen Grenze keinen Wert hat, macht die Antwort nicht kaputt: Er bleibt
/// weg und steht mit der fehlenden Grenze unter „nicht auswertbar“ (Befund M4).
#[test]
fn nachweis_ohne_grenzwert_bleibt_weg() {
    const FEDER: &str = include_str!("../../pruefung/modelle/druckfeder.wn");
    let b = Bestand::aus_dateien([(p("druckfeder.wn"), Quelle::Text(FEDER.into()))]);
    let mut groessen: Vec<Eintrag> = [("d", "4"), ("D", "32"), ("F", "500")]
        .iter()
        .map(|(n, w)| Eintrag {
            groesse: GroesseName::neu(*n),
            rolle: Rolle::Bekannt((*w).into()),
        })
        .collect();
    groessen.push(Eintrag {
        groesse: GroesseName::neu("tau"),
        rolle: Rolle::Gesucht,
    });
    let frage = Frage {
        modell: ModellName::neu("druckfeder"),
        groessen,
        nachweise: vec![protokoll::BlockName::neu("Nachweis Schubspannung")],
        start: None,
        zusatz: Vec::new(),
        wahlen: Vec::new(),
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
        spanne: None,
        achsen: Vec::new(),
    };
    let a = b.frage(&frage).unwrap();
    assert!(a.ergebnisse.iter().any(|e| e.gesucht().als_str() == "tau"));
    assert!(a.nachweise.is_empty());
    let [n] = a.nicht_auswertbar.as_slice() else {
        panic!(
            "ein nicht auswertbarer Nachweis erwartet: {:?}",
            a.nicht_auswertbar
        );
    };
    assert_eq!(n.nachweis.als_str(), "Nachweis Schubspannung");
    assert!(n.fehlt.iter().any(|f| f.gesucht.als_str() == "tau_zul"));
    assert!(n.fehlt.iter().any(|f| {
        f.vorschlaege
            .iter()
            .any(|v| v.len() == 1 && v.iter().all(|g| g.name.als_str() == "tau_zul"))
    }));
}

/// Bleibt eine gesuchte Größe unbestimmt, eine andere aber nicht, wird die andere
/// beantwortet; die unbestimmte steht mit dem, was fehlt, daneben (Befund N3).
#[test]
fn unbestimmte_gesuchte_haelt_die_anderen_nicht_auf() {
    const FEDER: &str = include_str!("../../pruefung/modelle/druckfeder.wn");
    let b = Bestand::aus_dateien([(p("druckfeder.wn"), Quelle::Text(FEDER.into()))]);
    let mut groessen: Vec<Eintrag> = [("d", "4"), ("D", "32"), ("n", "6")]
        .iter()
        .map(|(n, w)| Eintrag {
            groesse: GroesseName::neu(*n),
            rolle: Rolle::Bekannt((*w).into()),
        })
        .collect();
    for g in ["tau", "m"] {
        groessen.push(Eintrag {
            groesse: GroesseName::neu(g),
            rolle: Rolle::Gesucht,
        });
    }
    let frage = Frage {
        modell: ModellName::neu("druckfeder"),
        groessen,
        nachweise: Vec::new(),
        start: None,
        zusatz: Vec::new(),
        wahlen: Vec::new(),
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
        spanne: None,
        achsen: Vec::new(),
    };
    let a = b.frage(&frage).unwrap();
    let gesucht: Vec<&str> = a.ergebnisse.iter().map(|e| e.gesucht().als_str()).collect();
    assert_eq!(gesucht, ["m"]);
    assert!(
        a.unbestimmt.iter().any(|f| f.gesucht.als_str() == "tau"),
        "{:?}",
        a.unbestimmt
    );
}

/// Name des Knotens `nr`, wenn er eine Größe ist.
fn groessenname(l: &Ebenenlage, nr: usize) -> Option<&str> {
    match &l.knoten.get(nr)?.element {
        Ebenenelement::Groesse(g) => Some(g.name.als_str()),
        _ => None,
    }
}

#[test]
fn laufgroesse_haengt_an_ihren_grenzen() {
    // Obere Grenze eine Größe, untere eine Formel über zwei Größen.
    let text = "domain t [s] t_0*k..t_end \"Zeit\"\n\
                quantity t_end [s] 0.. \"Endzeit\"\n\
                quantity t_0 [s] 0.. \"Anfang\"\n\
                quantity k [1] 0.. \"Faktor\"\n\
                quantity v(t) [m/s] \"Geschwindigkeit\"\n\
                block Bewegung: der(v) = 1[m/s^2]\n\
                block Start: v(t_0*k) = 0[m/s]\n";
    let b = Bestand::aus_dateien([(p("lauf.wn"), Quelle::Text(text.into()))]);
    let bild = b.ebene(&anfrage("lauf.wn", Ebenenwahl::Oberste)).unwrap();
    let l = lage(&bild);
    let mut an_t: Vec<&str> = l
        .verbindungen
        .iter()
        .filter(|v| v.art == Verbindungsart::Port)
        .filter_map(|v| {
            let (a, b) = (v.a.stelle(), v.b.stelle());
            match (groessenname(l, a), groessenname(l, b)) {
                (Some("t"), Some(x)) | (Some(x), Some("t")) => Some(x),
                _ => None,
            }
        })
        .collect();
    an_t.sort_unstable();
    assert_eq!(an_t, ["k", "t_0", "t_end"]);
}

#[test]
fn skizze_haengt_an_den_groessen_die_sie_abtasten() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/gitter_drehskizze.wn"
    ))
    .unwrap();
    let b = Bestand::aus_dateien([(p("dreh.wn"), Quelle::Text(text))]);
    let bild = b.ebene(&anfrage("dreh.wn", Ebenenwahl::Oberste)).unwrap();
    let l = lage(&bild);
    let skizze = l
        .knoten
        .iter()
        .position(|k| matches!(k.element, Ebenenelement::Werkzeug(..)))
        .expect("Skizzenknoten");
    let mut an: Vec<&str> = l
        .verbindungen
        .iter()
        .filter_map(|v| {
            let (a, b) = (v.a.stelle(), v.b.stelle());
            let anderes = if a == skizze {
                b
            } else if b == skizze {
                a
            } else {
                return None;
            };
            groessenname(l, anderes)
        })
        .collect();
    an.sort_unstable();
    assert_eq!(an, ["L_z", "d"]);
}

/// Die Anordnung folgt allein aus dem Text und den Beziehungen und springt nicht: Eine neue
/// Größe ohne Verbindung lässt alle anderen Kästen an ihrem Platz; ein neuer Block an einer
/// Größe rückt Kästen nur wenig.
#[test]
fn kleine_aenderung_laesst_das_bild_stehen() {
    let mit = |zusatz: &str| {
        let b = Bestand::aus_dateien([(
            p("kran_frueh.wn"),
            Quelle::Text(format!("{KRAN}\n{zusatz}\n")),
        )]);
        let bild = b
            .ebene(&anfrage("kran_frueh.wn", Ebenenwahl::Oberste))
            .unwrap();
        lage(&bild).knoten.clone()
    };
    let vorher = mit("");
    let nachher = mit("quantity Neu [kg] 0..");
    assert_eq!(nachher.len(), vorher.len() + 1);
    for k in &vorher {
        assert!(nachher.contains(k), "{:?} ist gesprungen", k.element);
    }
    // Ein neuer Block an einer Größe: Kästen rücken höchstens um drei Spuren der Kanäle
    // zur Seite und um wenige Zeilen in ihrer Spalte.
    let verbunden = mit("quantity Neu [kg] 0..\nblock Neuer: Neu = 2*Q");
    assert_eq!(verbunden.len(), vorher.len() + 2);
    for k in &vorher {
        let n = verbunden.iter().find(|n| n.element == k.element).unwrap();
        assert!(
            (n.kasten.x - k.kasten.x).abs() <= 30.0 && (n.kasten.y - k.kasten.y).abs() <= 100.0,
            "{:?} ist gesprungen: {:?} -> {:?}",
            k.element,
            k.kasten,
            n.kasten
        );
    }
}

const GLEICHSTROM: &str = include_str!("../../bibliothek/elektrik/gleichstrom.wn");
const ZEIT: &str = include_str!("../../bibliothek/time.wn");

fn kasten_von(l: &Ebenenlage, teil: &str) -> (Kasten, protokoll::Drehung) {
    l.knoten
        .iter()
        .find_map(|k| match &k.element {
            Ebenenelement::Teil { name, .. } if name.als_str() == teil => {
                Some((k.kasten, k.drehung))
            }
            _ => None,
        })
        .unwrap()
}

fn rechtwinklig(l: &Ebenenlage) {
    for v in &l.verbindungen {
        for paar in v.weg.windows(2) {
            let [a, b] = paar else { continue };
            assert!(
                (a.x - b.x).abs() < 0.01 || (a.y - b.y).abs() < 0.01,
                "schräg: {:?}",
                v.weg
            );
        }
    }
}

/// Schaltplan wie im Lehrbuch: Der belastete Spannungsteiler steht senkrecht, die Quelle
/// links, r1 über den drei parallelen Zweigen, die Masse unter der unteren Schiene. Die
/// Zweige sind gedreht, die Masse nicht; jede Linie rechtwinklig, keine durch einen Kasten.
#[test]
fn schaltplan_wie_im_lehrbuch() {
    let b = Bestand::aus_dateien([
        (
            p("elektrik/gleichstrom.wn"),
            Quelle::Text(GLEICHSTROM.into()),
        ),
        (p("time.wn"), Quelle::Text(ZEIT.into())),
    ]);
    let bild = b
        .ebene(&anfrage("elektrik/gleichstrom.wn", Ebenenwahl::Oberste))
        .unwrap();
    let l = lage(&bild);
    ohne_ueberdeckung(l);
    rechtwinklig(l);
    let mitte = |k: Kasten| (k.x + k.breite / 2.0, k.y + k.hoehe / 2.0);
    let k = |n: &str| kasten_von(l, n);
    let (src, r1, r2, rl, inj, gnd) = (k("src"), k("r1"), k("r2"), k("rl"), k("inj"), k("gnd"));
    for (t, _) in [r1, r2, rl, inj] {
        assert!(mitte(src.0).0 < mitte(t).0, "Quelle links");
    }
    for (_, d) in [src, r1, r2, rl, inj] {
        assert_eq!(d.viertel % 2, 1, "Zweige senkrecht");
    }
    assert!(gnd.1.ist_keine(), "Masse ungedreht");
    for (t, _) in [r2, rl, inj] {
        assert!(
            (mitte(t).1 - mitte(r2.0).1).abs() < 0.5,
            "Zweige nebeneinander"
        );
        assert!(mitte(t).1 > mitte(r1.0).1, "unter r1");
        assert!(gnd.0.y > t.y + t.hoehe, "Masse unten");
    }
    // Plätze oben und unten am gedrehten Symbol.
    for kn in &l.knoten {
        if !kn.drehung.ist_keine() && kn.drehung.viertel % 2 == 1 {
            assert!(kn.plaetze.iter().all(|p| p.senkrecht));
        }
    }
}

/// Brücke mit Voltmeter (Quentins Modell): zwei Reihen parallel zur Quelle, die Masse am
/// Pluspol. Das Voltmeter steht rechts; seine Linien enden an den Mittelknoten, die Plätze
/// `n` der Teile nennen sie.
#[test]
fn bruecke_mit_voltmeter() {
    let text = "\
import \"@std/elektrik/gleichstrom.wn\": Resistor, VoltageSource, Ground
part resistor: Resistor
part resistor2: Resistor (p = resistor.n)
part resistor3: Resistor (p = resistor.p)
part resistor4: Resistor (p = resistor3.n, n = resistor2.n)
part voltageSource: VoltageSource (p = resistor3.p, n = resistor4.n)
part ground: Ground (p = voltageSource.p)
quantity V_bruecke [V] = resistor.n.v - resistor3.n.v \"Voltmeter\"
";
    let b = Bestand::aus_dateien([(p("b.wn"), Quelle::Text(text.into()))]);
    let bild = b.ebene(&anfrage("b.wn", Ebenenwahl::Oberste)).unwrap();
    let l = lage(&bild);
    ohne_ueberdeckung(l);
    rechtwinklig(l);
    let k = |n: &str| kasten_von(l, n).0;
    let mx = |k: Kasten| k.x + k.breite / 2.0;
    assert!(
        (mx(k("resistor")) - mx(k("resistor2"))).abs() < 0.5,
        "Reihe senkrecht"
    );
    assert!(
        (mx(k("resistor3")) - mx(k("resistor4"))).abs() < 0.5,
        "Reihe senkrecht"
    );
    assert!(mx(k("voltageSource")) < mx(k("resistor")), "Quelle links");
    // Die geteilte Zeit, die die Teile mitbringen, steht nicht im Bild.
    assert!(
        !l.knoten
            .iter()
            .any(|k| matches!(&k.element, Ebenenelement::Groesse(g) if g.name.als_str() == "Time")),
        "Time als Knoten"
    );
    let voltmeter = l
        .knoten
        .iter()
        .find(|k| matches!(&k.element, Ebenenelement::Groesse(_)))
        .unwrap();
    assert!(voltmeter.kasten.x > k("resistor4").x + 120.0);
    let teilgroessen = l
        .verbindungen
        .iter()
        .filter(
            |v| matches!(&v.art, protokoll::Verbindungsart::Teilgroesse { innen } if innen == "n"),
        )
        .count();
    assert_eq!(teilgroessen, 2, "{:?}", l.verbindungen);
}

// ---------------------------------------------------------------------------------------
// M3 Teil 1: feste Plätze und Drehungen aus dem Text

/// Der Text `text`, in dem jede Zeile eines der Elemente `plaetze` (Name, x, y) `@ x, y`
/// bekommt.
fn mit_plaetzen(text: &str, plaetze: &[(&str, i64, i64)]) -> String {
    let mut aus = String::new();
    for zeile in text.lines() {
        aus.push_str(zeile);
        for (name, x, y) in plaetze {
            let kopf = zeile.split_whitespace().take(2).collect::<Vec<_>>();
            let block_name = zeile
                .strip_prefix("block ")
                .and_then(|r| r.split(':').next())
                .map(str::trim);
            if (kopf.as_slice() == ["quantity", *name]) || block_name == Some(*name) {
                write!(aus, "  @ {x}, {y}").unwrap();
            }
        }
        aus.push('\n');
    }
    aus
}

fn oberste(text: &str) -> Ebenenlage {
    let b = Bestand::aus_dateien([(p("m.wn"), Quelle::Text(text.into()))]);
    lage(&b.ebene(&anfrage("m.wn", Ebenenwahl::Oberste)).unwrap()).clone()
}

fn knoten_namens<'a>(l: &'a Ebenenlage, name: &str) -> &'a protokoll::Ebenenknoten {
    l.knoten
        .iter()
        .find(|k| match &k.element {
            Ebenenelement::Groesse(g) => g.name.als_str() == name,
            Ebenenelement::Block(bl) => bl.name.name().als_str() == name,
            _ => false,
        })
        .unwrap()
}

fn mitte(k: &protokoll::Ebenenknoten) -> (f64, f64) {
    (
        k.kasten.x + k.kasten.breite / 2.0,
        k.kasten.y + k.kasten.hoehe / 2.0,
    )
}

/// Keine Linie läuft durch das Innere eines Kastens (6 Einheiten Toleranz am Rand: Die
/// Linien eines Blocks enden an seiner Form, 5 Einheiten im Kasten).
fn keine_linie_durch_kasten(l: &Ebenenlage) {
    for v in &l.verbindungen {
        for paar in v.weg.windows(2) {
            let [a, b] = paar else { continue };
            let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
            let (y0, y1) = (a.y.min(b.y), a.y.max(b.y));
            for k in &l.knoten {
                let k = k.kasten;
                assert!(
                    !(x0 < k.x + k.breite - 6.0
                        && x1 > k.x + 6.0
                        && y0 < k.y + k.hoehe - 6.0
                        && y1 > k.y + 6.0),
                    "Linie {:?} läuft durch Kasten {k:?}",
                    v.weg
                );
            }
        }
    }
}

/// Anforderung 1: Ein Knoten mit `@` steht genau dort, mit der Mitte.
#[test]
fn anforderung_1_knoten_mit_at_steht_genau_dort() {
    let l = oberste(&mit_plaetzen(KRAN, &[("Q", 700, 500), ("h", 30, 900)]));
    rechtwinklig(&l);
    keine_linie_durch_kasten(&l);
    for (name, x, y) in [("Q", 700.0, 500.0), ("h", 30.0, 900.0)] {
        let k = knoten_namens(&l, name);
        assert!(k.platz_fest);
        assert_eq!(mitte(k), (x, y), "{name}");
    }
}

/// Anforderung 2: Ohne `@` und `rotate` ist das Bild dasselbe wie ohne Anhang; nichts ist
/// als fest gemeldet.
#[test]
fn anforderung_2_ohne_anhang_bleibt_alles_wie_es_war() {
    let a = oberste(KRAN);
    let b = oberste(&format!("{KRAN}\n# nur ein Kommentar\n"));
    assert_eq!(a.knoten, b.knoten);
    assert!(a.knoten.iter().all(|k| !k.platz_fest && !k.drehung_fest));
}

/// Anforderung 3: Bekommt ein Knoten seinen automatischen Platz als `@`, bewegt sich nichts;
/// zieht man ihn weg, bleibt jeder andere Knoten stehen.
#[test]
fn anforderung_3_festhalten_bewegt_nichts_und_ziehen_nur_den_einen() {
    let auto = oberste(KRAN);
    let q = knoten_namens(&auto, "Q");
    let (mx, my) = mitte(q);
    // Der automatische Platz, auf das Raster des Texts gerundet (ganze Zahlen).
    #[expect(clippy::cast_possible_truncation, reason = "Test mit kleinen Zahlen")]
    let (ix, iy) = (mx.round() as i64, my.round() as i64);
    let gehalten = oberste(&mit_plaetzen(KRAN, &[("Q", ix, iy)]));
    for k in &auto.knoten {
        if k.element == q.element {
            continue;
        }
        let n = gehalten
            .knoten
            .iter()
            .find(|n| n.element == k.element)
            .unwrap();
        assert_eq!(n.kasten, k.kasten, "{:?} hat sich bewegt", k.element);
    }
    let gezogen = oberste(&mit_plaetzen(KRAN, &[("Q", 3000, 3000)]));
    for k in &auto.knoten {
        if k.element == q.element {
            continue;
        }
        let n = gezogen
            .knoten
            .iter()
            .find(|n| n.element == k.element)
            .unwrap();
        assert_eq!(n.kasten, k.kasten, "{:?} hat sich bewegt", k.element);
    }
    assert_eq!(mitte(knoten_namens(&gezogen, "Q")), (3000.0, 3000.0));
}

/// Anforderung 4: Ein automatischer Knoten liegt nie unter einem festen, er weicht aus.
#[test]
fn anforderung_4_automatischer_knoten_weicht_festem_aus() {
    let auto = oberste(KRAN);
    let l = knoten_namens(&auto, "L");
    let (mx, my) = mitte(l);
    #[expect(clippy::cast_possible_truncation, reason = "Test mit kleinen Zahlen")]
    let (ix, iy) = (mx.round() as i64, my.round() as i64);
    // Q wird genau auf den Platz von L gesetzt.
    let bild = oberste(&mit_plaetzen(KRAN, &[("Q", ix, iy)]));
    let fest = knoten_namens(&bild, "Q");
    for k in &bild.knoten {
        if k.platz_fest {
            continue;
        }
        assert!(
            !schneidet(&k.kasten, &fest.kasten),
            "{:?} liegt unter dem festen Knoten",
            k.element
        );
    }
    let l_neu = knoten_namens(&bild, "L");
    assert_ne!(l_neu.kasten, l.kasten, "L hätte ausweichen müssen");
}

/// Anforderung 5: Derselbe Text gibt dasselbe Bild.
#[test]
fn anforderung_5_derselbe_text_gibt_dasselbe_bild() {
    let text = mit_plaetzen(KRAN, &[("Q", 700, 500), ("L", 710, 500), ("h", 30, 900)]);
    assert_eq!(oberste(&text), oberste(&text));
}

/// Anforderung 6: `rotate` und `mirror` aus dem Text gelten für jeden Knoten und werden
/// gemeldet.
#[test]
fn anforderung_6_rotate_und_mirror_aus_dem_text_gelten() {
    let text = KRAN.replace(
        "quantity Q      [kg] 0..       \"Nutzlast\"",
        "quantity Q      [kg] 0..       \"Nutzlast\"  {rotate: 90; mirror: yes}",
    );
    let l = oberste(&text);
    let q = knoten_namens(&l, "Q");
    assert!(q.drehung_fest);
    assert_eq!(q.drehung, protokoll::Drehung::neu(1, true));
    assert!(!q.platz_fest);
    assert!(
        l.knoten
            .iter()
            .filter(|k| k.element != q.element)
            .all(|k| !k.drehung_fest)
    );
}

/// Alle Knoten fest (der Fall wie in OMEdit): jede Linie rechtwinklig.
#[test]
fn alle_fest_gibt_rechtwinklige_linien() {
    let auto = oberste(KRAN);
    let plaetze: Vec<(String, i64, i64)> = auto
        .knoten
        .iter()
        .filter_map(|k| {
            let name = match &k.element {
                Ebenenelement::Groesse(g) => g.name.als_str().to_owned(),
                Ebenenelement::Block(b) => b.name.name().als_str().to_owned(),
                _ => return None,
            };
            let (x, y) = mitte(k);
            #[expect(clippy::cast_possible_truncation, reason = "Test mit kleinen Zahlen")]
            Some((
                name,
                (x / 10.0).round() as i64 * 10,
                (y / 10.0).round() as i64 * 10,
            ))
        })
        .collect();
    let refs: Vec<(&str, i64, i64)> = plaetze
        .iter()
        .map(|(n, x, y)| (n.as_str(), *x, *y))
        .collect();
    let l = oberste(&mit_plaetzen(KRAN, &refs));
    for k in &l.knoten {
        assert!(k.platz_fest, "{:?} ist nicht fest", k.element);
    }
    rechtwinklig(&l);
    keine_linie_durch_kasten(&l);
}

/// `rotate` an einem Teil mit Symbol gilt vor der Wahl der Anordnung: Das Symbol hat diese
/// Drehung, seine Plätze liegen danach, jede Linie bleibt rechtwinklig.
#[test]
fn anforderung_6_teil_mit_symbol_nimmt_die_drehung_aus_dem_text() {
    let text = "\
import \"@std/elektrik/gleichstrom.wn\": Resistor, VoltageSource, Ground
part resistor: Resistor  {rotate: 180; mirror: yes}
part resistor2: Resistor (p = resistor.n)
part voltageSource: VoltageSource (p = resistor.p, n = resistor2.n)
part ground: Ground (p = voltageSource.p)
";
    let l = oberste(text);
    rechtwinklig(&l);
    let (_, d) = kasten_von(&l, "resistor");
    assert_eq!(d, protokoll::Drehung::neu(2, true));
    let k = l
        .knoten
        .iter()
        .find(|k| matches!(&k.element, Ebenenelement::Teil { name, .. } if name.als_str() == "resistor"))
        .unwrap();
    assert!(k.drehung_fest);
    // Plätze `p` links (−100, 0) und `n` rechts (100, 0): gespiegelt und um 180° gedreht
    // liegt `p` wieder links.
    assert!(k.plaetze.first().is_some_and(|p| p.links));
}

/// Zeit für eine Ebene mit 300 Knoten: automatisch, zur Hälfte und ganz fest.
#[test]
fn ebene_mit_300_knoten_ist_schnell_gelegt() {
    let mut text = String::new();
    for i in 0..150 {
        writeln!(text, "quantity x{i} [m] 0..").unwrap();
        if i > 0 {
            writeln!(text, "block b{i}: x{i} = 2*x{}", (i - 1) / 2).unwrap();
        }
    }
    // Größen und Blöcke je Zeile eines Gitters; gemischt: jede zweite Stelle fest.
    let mut namen: Vec<(String, i64, i64)> = Vec::new();
    for i in 0..150_i64 {
        namen.push((format!("x{i}"), (i % 15) * 200, (i / 15) * 160));
        if i > 0 {
            namen.push((format!("b{i}"), (i % 15) * 200 + 100, (i / 15) * 160 + 80));
        }
    }
    let mut halb: Vec<(&str, i64, i64)> = Vec::new();
    let mut ganz: Vec<(&str, i64, i64)> = Vec::new();
    for (i, (n, x, y)) in namen.iter().enumerate() {
        ganz.push((n, *x, *y));
        if i % 2 == 0 {
            halb.push((n, *x, *y));
        }
    }
    for (art, t) in [
        ("automatisch", text.clone()),
        ("gemischt", mit_plaetzen(&text, &halb)),
        ("ganz fest", mit_plaetzen(&text, &ganz)),
    ] {
        let start = Instant::now();
        let l = oberste(&t);
        let dauer = start.elapsed();
        eprintln!("300 Knoten, {art}: {dauer:?}");
        assert!(l.knoten.len() >= 299);
        keine_linie_durch_kasten(&l);
        rechtwinklig(&l);
        assert!(dauer < Duration::from_secs(2), "{art}: {dauer:?}");
    }
}

/// Teil 2: Dreht eine Größe, wandern die Seiten, an denen ihre Linien ansetzen: Bei 90°
/// enden sie oben oder unten statt links oder rechts; rechtwinklig, keine durch einen Kasten.
#[test]
fn drehung_einer_groesse_dreht_die_leitungsseiten() {
    let text = KRAN.replace(
        "quantity Q      [kg] 0..       \"Nutzlast\"",
        "quantity Q      [kg] 0..       \"Nutzlast\"  {rotate: 90}",
    );
    let l = oberste(&text);
    rechtwinklig(&l);
    keine_linie_durch_kasten(&l);
    let q = knoten_namens(&l, "Q");
    let qnr = l
        .knoten
        .iter()
        .position(|k| k.element == q.element)
        .unwrap();
    let k = q.kasten;
    let mut gefunden = 0;
    for v in &l.verbindungen {
        let weg = if v.a.stelle() == qnr {
            v.weg.first()
        } else if v.b.stelle() == qnr {
            v.weg.last()
        } else {
            None
        };
        if let Some(p) = weg {
            gefunden += 1;
            let oben_unten = (p.y - k.y).abs() < 0.5 || (p.y - (k.y + k.hoehe)).abs() < 0.5;
            assert!(oben_unten, "Linie endet nicht oben oder unten: {p:?} {k:?}");
        }
    }
    assert!(gefunden > 0);
}

/// Alle Knoten auf ihrem automatischen, aufs 10er-Raster gerundeten Platz festgehalten (was
/// „Alle festhalten“ schreibt): Kein Kasten überdeckt dann einen anderen, und keiner
/// bewegt sich um mehr als 5 Einheiten je Achse.
#[test]
fn alle_festhalten_aufs_raster_gerundet_ueberdeckt_nichts() {
    let auto = oberste(KRAN);
    let mut plaetze: Vec<(String, i64, i64)> = Vec::new();
    for k in &auto.knoten {
        let name = match &k.element {
            Ebenenelement::Groesse(g) => g.name.als_str().to_owned(),
            Ebenenelement::Block(b) => b.name.name().als_str().to_owned(),
            _ => continue,
        };
        let (x, y) = mitte(k);
        #[expect(clippy::cast_possible_truncation, reason = "Test mit kleinen Zahlen")]
        plaetze.push((
            name,
            (x / 10.0).round() as i64 * 10,
            (y / 10.0).round() as i64 * 10,
        ));
    }
    let refs: Vec<(&str, i64, i64)> = plaetze
        .iter()
        .map(|(n, x, y)| (n.as_str(), *x, *y))
        .collect();
    let gehalten = oberste(&mit_plaetzen(KRAN, &refs));
    ohne_ueberdeckung(&gehalten);
    for k in &auto.knoten {
        let n = gehalten
            .knoten
            .iter()
            .find(|n| n.element == k.element)
            .unwrap();
        assert!(
            (n.kasten.x - k.kasten.x).abs() <= 5.0 && (n.kasten.y - k.kasten.y).abs() <= 5.0,
            "{:?}: {:?} -> {:?}",
            k.element,
            k.kasten,
            n.kasten
        );
    }
}

/// Gemischt, mit weit entfernten festen Knoten: keine Linie läuft durch einen Kasten, jede
/// ist rechtwinklig.
#[test]
fn gemischt_mit_weit_entfernten_festen_keine_linie_durch_kasten() {
    let l = oberste(&mit_plaetzen(
        KRAN,
        &[
            ("Q", 6000, 300),
            ("h", -2000, 900),
            ("Kopftraegermasse", 3000, -1500),
        ],
    ));
    rechtwinklig(&l);
    keine_linie_durch_kasten(&l);
}
