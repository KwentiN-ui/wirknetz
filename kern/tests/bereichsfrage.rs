//! M26 Teil 2: Frage über einen Bereich (`bereich` im Abschnitt `frage`).
#![expect(
    clippy::unwrap_used,
    clippy::too_many_lines,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::time::Instant;

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{
    Antwort, Frageentwurf, Fragehindernis, Frageinhalt, Hinweisursache, Kastengroesse, Kastenguete,
    Kastensuche, Modell, Ort, Struktur, bereichsantwort,
};

const KRAN: &str = include_str!("../../modelle/kran_zahlen.wn");

fn modell(text: &str) -> Modell {
    let gelesen = Quelltext::lies(text).modell();
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    gelesen.modell.unwrap()
}

/// Probe am Kran: Bereich über Nutzlast und Spannweite, schlechteste Stelle je Nachweis.
#[test]
fn kran_schlechteste_stelle_je_nachweis() {
    let m = modell(KRAN);
    let gespeichert = m.frage("Baureihe").unwrap();
    assert!(
        gespeichert.ist_stellbar(),
        "{:?}",
        gespeichert.hindernisse()
    );
    let stellung = gespeichert.stellung().unwrap();
    let (q, l) = (m.groesse_id("Q").unwrap(), m.groesse_id("L").unwrap());
    assert_eq!(
        stellung.bereiche(),
        [
            Kastengroesse::neu(q, 5000.0, 12500.0).unwrap(),
            Kastengroesse::neu(l, 15.0, 25.0).unwrap()
        ]
    );
    // Die Größen mit Bereich sind bekannt; die Belegung gibt ihnen den Wert des Startpunkts.
    assert!(stellung.frage().bekannt().contains(&q));
    assert_eq!(stellung.belegung().wert(q), Some(10000.0));
    assert!(gespeichert.eintraege().iter().any(
        |e| matches!(e.inhalt, Frageinhalt::Bereich(k) if k.groesse() == l) && e.wert.is_some()
    ));

    let struktur = Struktur::neu(&m);
    let frage = struktur.pruefe(stellung.frage()).unwrap();
    let beginn = Instant::now();
    let antwort = bereichsantwort(&frage, stellung.belegung(), stellung.bereiche()).unwrap();
    let dauer = beginn.elapsed();
    let ergebnis = antwort.ergebnis();
    assert!(!ergebnis.abgebrochen() && ergebnis.nicht_rechenbar().is_none());
    let nachweise = antwort.nachweise();
    assert_eq!(nachweise.len(), 5);
    for n in &nachweise {
        println!(
            "{}: schlechteste {:.3} bei {:?}, beste {:.3}, hält {}",
            frage.blockname(n.block),
            n.schlechteste.wert(),
            n.schlechteste.stelle().werte(),
            n.beste.wert(),
            n.haelt
        );
    }
    println!("{} Rechnungen in {dauer:?}", ergebnis.rechnungen());
    let ecke = |name: &str| {
        let block = m
            .block_id(name)
            .map(wirknetz_kern::Blockkennung::Modell)
            .or_else(|| {
                stellung
                    .frage()
                    .zusatz_id(name)
                    .map(wirknetz_kern::Blockkennung::Zusatz)
            })
            .unwrap();
        let n = antwort.nachweis(block).unwrap();
        assert_eq!(n.schlechteste.guete(), Kastenguete::AlleEcken, "{name}");
        (
            n.schlechteste.stelle().wert(q).unwrap(),
            n.schlechteste.stelle().wert(l).unwrap(),
        )
    };
    // Spannung, Durchbiegung und Radlast am schweren, langen Kran; die Mindestradlast am
    // leichten, kurzen: nicht dieselbe Ecke.
    assert_eq!(ecke("Nachweis Spannung"), (12500.0, 25.0));
    assert_eq!(ecke("Nachweis Durchbiegung"), (12500.0, 25.0));
    assert_eq!(ecke("Nachweis Radlast"), (12500.0, 25.0));
    assert_eq!(ecke("Mindestradlast"), (5000.0, 15.0));
    // Die Stelle nennt, welche Größen des Kastens auf den Nachweis wirken.
    let radlast = antwort
        .nachweis(m.block_id("Nachweis Radlast").unwrap())
        .unwrap();
    assert_eq!(radlast.schlechteste.stelle().wirkende(), [q, l]);
    // Kleinster und größter Wert einer gesuchten Größe, mit Stelle.
    let masse = antwort.gesucht(m.groesse_id("m_ges").unwrap()).unwrap();
    let band = masse.band().unwrap();
    assert!(band.kleinster().wert() < band.groesster().wert());
    assert_eq!(band.groesster().stelle().wert(l), Some(25.0));

    // "Dorthin": Die gewöhnliche Frage an der schlechtesten Stelle gibt dieselbe Zahl.
    let spannung = antwort
        .nachweis(m.block_id("Nachweis Spannung").unwrap())
        .unwrap();
    let dort = stellung.an_stelle(spannung.schlechteste.stelle());
    assert!(dort.bereiche().is_empty());
    assert_eq!(dort.belegung().wert(q), Some(12500.0));
    let loesung = Ort::neu(&frage, dort.belegung()).unwrap().loese().unwrap();
    let gewoehnlich = Antwort::aus(&loesung).unwrap();
    let auslastung = gewoehnlich
        .nachweis(spannung.block)
        .unwrap()
        .bewertung()
        .unwrap()
        .auslastung()
        .unwrap()
        .auslastung();
    assert!((auslastung - spannung.schlechteste.wert()).abs() < 1e-9);

    // Zeitmaß: ein Kasten mit vier Größen am Kran.
    let namen = [
        ("Q", 5000.0, 12500.0),
        ("L", 15.0, 25.0),
        ("HK", 0.9, 1.2),
        ("v_h", 0.1, 0.2),
    ];
    let kasten: Vec<Kastengroesse> = namen
        .iter()
        .map(|(n, von, bis)| Kastengroesse::neu(m.groesse_id(n).unwrap(), *von, *bis).unwrap())
        .collect();
    let beginn = Instant::now();
    let vier = Kastensuche::neu(&frage, stellung.belegung(), &kasten, 20_000)
        .unwrap()
        .loese();
    println!(
        "Kasten mit vier Größen: {} Rechnungen in {:?}",
        vier.rechnungen(),
        beginn.elapsed()
    );
    assert!(!vier.abgebrochen());
}

const KLEIN: &str = "groesse a [1] abzudecken 1..10\n\
                     groesse b [1]\n\
                     groesse c [1]\n\
                     block C: c = a*b\n\
                     block Grenze: c <= 50\n\
                     punkt P: a = 2, b = 3\n";

fn mit_frage(zeilen: &str) -> String {
    format!("{KLEIN}\nfrage F\n{zeilen}    gesucht c\n    start P\nende\n")
}

#[test]
fn bereich_im_text_der_frage() {
    // Ohne Spanne gilt der Bereich des Modells; der Formatierer und der Entwurf kennen
    // die Zeile.
    let text = mit_frage("    bekannt b = 3\n    bereich   a\n");
    let m = modell(&text);
    let frage = m.frage("F").unwrap();
    assert!(frage.ist_stellbar(), "{:?}", frage.hindernisse());
    let a = m.groesse_id("a").unwrap();
    assert_eq!(
        frage.stellung().unwrap().bereiche(),
        [Kastengroesse::neu(a, 1.0, 10.0).unwrap()]
    );
    let formatiert = Quelltext::lies(&text).formatiert().text;
    assert!(
        formatiert.contains("    bekannt b = 3\n    bereich a\n    gesucht c\n"),
        "{formatiert}"
    );
    let eng = mit_frage("    bekannt b = 3\n    bereich a=2 .. 4\n");
    let formatiert = Quelltext::lies(&eng).formatiert().text;
    assert!(
        formatiert.contains("    bereich a = 2..4\n"),
        "{formatiert}"
    );
    let abschnitt = formatiert.split_once("frage F").unwrap().1;
    let entwurf = Frageentwurf::aus_text(&format!("frage F{abschnitt}")).unwrap();
    assert_eq!(
        entwurf.bereiche,
        [("a".to_owned(), Some(("2".to_owned(), "4".to_owned())))]
    );
    assert!(entwurf.text("\n").contains("    bereich a = 2..4\n"));
    // setze_frage schreibt die Zeile, Umbenennen führt sie mit.
    let mut q = Quelltext::lies(&mit_frage("    bekannt a = 2, b = 3\n"));
    q.setze_frage(&entwurf).unwrap();
    let neu = q.schreibe();
    assert!(
        neu.contains("    bekannt b = 3\n    bereich a = 2..4\n"),
        "{neu}"
    );
    let dateien = std::collections::BTreeMap::from([("m.wn".to_owned(), neu)]);
    let ziel = wirknetz_kern::verzeichnis::Ziel::Groesse {
        bereich: wirknetz_kern::verzeichnis::Sichtbereich {
            datei: "m.wn".to_owned(),
            baustein: None,
        },
        name: "a".to_owned(),
    };
    let um = wirknetz_kern::umbenennen::benenne_um(&dateien, &ziel, "last").unwrap();
    let um = &um.dateien[0].text;
    assert!(um.contains("    bereich last = 2..4\n"), "{um}");
}

#[test]
fn fehler_im_inhalt_sind_hinweise() {
    let hindernis = |zeilen: &str| -> Vec<Fragehindernis> {
        let text = mit_frage(zeilen);
        let gelesen = Quelltext::lies(&text).modell();
        // Das Modell bleibt lesbar, die Frage ist nicht stellbar.
        assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
        let m = gelesen.modell.unwrap();
        let frage = m.frage("F").unwrap();
        assert!(!frage.ist_stellbar());
        frage
            .hindernisse()
            .iter()
            .filter_map(|h| match &h.ursache {
                Hinweisursache::Frage { hindernis, .. } => Some(hindernis.clone()),
                _ => None,
            })
            .collect()
    };
    assert!(matches!(
        hindernis("    bekannt a = 2\n    bereich b\n")[..],
        [Fragehindernis::OhneBereich { .. }]
    ));
    assert!(matches!(
        hindernis("    bekannt b = 3\n    bereich a = 5..20\n")[..],
        [Fragehindernis::BereichAusserhalb { .. }]
    ));
    assert!(matches!(
        hindernis("    bekannt a = 2, b = 3\n    bereich a\n")[..],
        [Fragehindernis::BekanntUndBereich { .. }]
    ));
    assert!(matches!(
        hindernis("    bekannt b = 3\n    bereich a\n    lastfall schwer: b = 4\n")[..],
        [Fragehindernis::BereichMitBestem { .. }, ..]
    ));
    // Eine unlesbare Spanne ist wie bei `optimiere` ein Lesefehler der Frage.
    let gelesen = Quelltext::lies(&mit_frage("    bekannt b = 3\n    bereich a = 4..2\n")).modell();
    assert_eq!(gelesen.fehler.len(), 1);
}

/// Probe mit Extrem im Inneren: An beiden Enden des Lastbereichs hält die Erwärmung, bei
/// Leistungsanpassung (`R_L = R_i`) nicht. Der Eckenweg allein gäbe "hält".
#[test]
fn leistungsanpassung_kippt_im_inneren() {
    let m = modell(include_str!("../../modelle/leistungsanpassung.wn"));
    let stellung = m.frage("Lastbereich").unwrap().stellung().unwrap();
    let struktur = Struktur::neu(&m);
    let frage = struktur.pruefe(stellung.frage()).unwrap();
    let antwort = bereichsantwort(&frage, stellung.belegung(), stellung.bereiche()).unwrap();
    let last = m.groesse_id("R_L").unwrap();
    let erwaermung = antwort.nachweis(m.block_id("Erwaermung").unwrap()).unwrap();
    assert!(!erwaermung.haelt);
    assert!((erwaermung.schlechteste.wert() - 4.5 / 4.0).abs() < 1e-4);
    assert!((erwaermung.schlechteste.stelle().wert(last).unwrap() - 8.0).abs() < 0.05);
    assert!(matches!(
        erwaermung.schlechteste.guete(),
        Kastenguete::Gesucht { starts } if starts > 0
    ));
    // Die beste Stelle liegt an einer Ecke, und beide Ecken für sich hielten.
    assert_eq!(erwaermung.beste.guete(), Kastenguete::AlleEcken);
    assert_eq!(erwaermung.beste.stelle().wert(last), Some(50.0));
    let leistung = antwort.gesucht(m.groesse_id("P").unwrap()).unwrap();
    assert!((leistung.band().unwrap().groesster().wert() - 4.5).abs() < 1e-4);
}
