//! M26 Teil 1: Extrem über einem Kasten und Unschärfe der Antwort.
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "Tests: Abbruch bei verletzter Annahme, Namen wie im Modell"
)]

use std::time::Instant;

use wirknetz_kern::quelltext::{Aenderungsfehler, Quelltext};
use wirknetz_kern::{
    Antwort, Bandzustand, Belegung, Frage, GroesseId, KastenFehler, Kastengroesse, Kastenguete,
    Kastensuche, Kastenziel, Modell, Ort, Schlauchsuche, Struktur, Unschaerfesuche,
    extreme_im_kasten, lies_modell, unschaerfe,
};

const MESSGERAET: &str = include_str!("../../modelle/messgeraet_nachweise.wn");

fn id(modell: &Modell, name: &str) -> GroesseId {
    modell.groesse_id(name).unwrap()
}

fn belegung(modell: &Modell, werte: &[(&str, f64)]) -> Belegung {
    let mut b = Belegung::neu();
    for (name, wert) in werte {
        b.setze(id(modell, name), *wert);
    }
    b
}

fn nahe(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-3 * b.abs().max(1.0)
}

/// Ein Extrem im Inneren: `y` hat sein Maximum bei `x = 3`, beide Ecken geben 6. Der
/// Eckenweg allein gäbe das Band 6..9 (mit dem Wert); die Suche findet 10.
const PARABEL: &str = "quantity x [1] 1..5\n\
                       quantity a [1] 0.9..1.1\n\
                       quantity r [1] 0..\n\
                       quantity y [1] 0..\n\
                       quantity z [1] 0..\n\
                       block Y: y = 10 - (x - 3)^2\n\
                       block Z: z = a*y*r\n\
                       block Grenze: y <= 9.5\n\
                       block Weit: y <= 20\n\
                       block Nie: y <= 5\n";

/// In der Frage streuen x über 1..5 und a über 0.9..1.1.
fn streuung(modell: &Modell) -> [Kastengroesse; 2] {
    [
        Kastengroesse::neu(id(modell, "x"), 1.0, 5.0).unwrap(),
        Kastengroesse::neu(id(modell, "a"), 0.9, 1.1).unwrap(),
    ]
}

#[test]
fn extrem_im_inneren_und_drei_zustaende() {
    let modell = lies_modell(PARABEL).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = Frage::aus_namen(&modell, &["x", "a", "r"], &["y", "z"])
        .unwrap()
        .mit_nachweisen_aus_namen(&modell, &["Grenze", "Weit", "Nie"])
        .unwrap()
        .mit_streuung(streuung(&modell));
    let frage = struktur.pruefe(&frage).unwrap();
    let ort = belegung(&modell, &[("x", 2.0), ("a", 1.0), ("r", 1.0)]);
    let (x, a, y, z) = (
        id(&modell, "x"),
        id(&modell, "a"),
        id(&modell, "y"),
        id(&modell, "z"),
    );
    let u = unschaerfe(&frage, &ort).unwrap();

    // Band von y: kleinster Wert an den Ecken, größter im Inneren, ehrlich benannt.
    let band = u.band(y).unwrap();
    assert!(nahe(band.am_wert().unwrap(), 9.0));
    let b = band.band().unwrap();
    assert!(nahe(b.kleinster().wert(), 6.0), "{b:?}");
    assert_eq!(b.kleinster().guete(), Kastenguete::AlleEcken);
    assert!(nahe(b.groesster().wert(), 10.0), "{b:?}");
    assert!(nahe(b.groesster().stelle().wert(x).unwrap(), 3.0));
    assert!(matches!(
        b.groesster().guete(),
        Kastenguete::Gesucht { starts } if starts > 0
    ));
    // z läuft über beide: 6*0.9 bis 10*1.1; die Anteile sind die Bänder je Größe allein.
    let bz = u.band(z).unwrap().band().unwrap();
    assert!(nahe(bz.kleinster().wert(), 5.4) && nahe(bz.groesster().wert(), 11.0));
    let nur_a = u.anteil(Kastenziel::Groesse(z), a).unwrap();
    assert!(nahe(nur_a.kleinster(), 8.1) && nahe(nur_a.groesster(), 9.9));
    assert!(nahe(nur_a.bei_groesstem(), 1.1));
    let nur_x = u.anteil(Kastenziel::Groesse(z), x).unwrap();
    assert!(nahe(nur_x.kleinster(), 6.0) && nahe(nur_x.groesster(), 10.0));
    // a wirkt nicht auf y: Band ohne Breite.
    assert!(u.anteil(Kastenziel::Groesse(y), a).unwrap().breite() < 1e-9);
    // r streut nicht und läuft nicht mit.
    assert!(u.ohne_wert().is_empty());
    assert!(u.ausserhalb().is_empty());
    assert!(!u.gesamt().abgebrochen() && u.gesamt().nicht_rechenbar().is_none());

    // Die drei Zustände eines Nachweises.
    let block = |name: &str| modell.block_id(name).unwrap();
    assert_eq!(u.zustand(block("Weit")), Some(Bandzustand::HaeltImBand));
    assert_eq!(u.zustand(block("Nie")), Some(Bandzustand::HaeltNicht));
    let Some(Bandzustand::HaeltNurAmWert { kippt }) = u.zustand(block("Grenze")) else {
        panic!("{:?}", u.zustand(block("Grenze")));
    };
    assert!(nahe(kippt.wert(x).unwrap(), 3.0));
    // Der Nachweis hängt nur an x: Die Stelle nennt nur x als wirkend, a steht an seinem
    // Wert der Frage.
    assert_eq!(kippt.wirkende(), [x]);
    assert_eq!(kippt.wert(a), Some(1.0));
    let auslastung = u.nachweisband(block("Grenze")).unwrap();
    assert!(nahe(auslastung.schlechtestes().unwrap().wert(), 10.0 / 9.5));

    // Die Stützen der Antwort bekommen ihren Anteil; die Antwort rechnet dafür nichts.
    let loesung = Ort::neu(&frage, &ort).unwrap().loese().unwrap();
    let antwort = Antwort::aus(&loesung).unwrap();
    assert!(
        antwort
            .stuetzen_von(z)
            .unwrap()
            .liste()
            .iter()
            .all(|s| s.unschaerfe().is_none())
    );
    let antwort = antwort.mit_unschaerfe(&u);
    let stuetzen = antwort.stuetzen_von(z).unwrap();
    let von = |g| {
        stuetzen
            .liste()
            .iter()
            .find(|s| s.bekannt() == g)
            .unwrap()
            .unschaerfe()
    };
    assert_eq!(von(a), Some(nur_a));
    assert_eq!(von(x), Some(nur_x));
    assert_eq!(von(id(&modell, "r")), None);
}

#[test]
fn obergrenze_schritte_und_schlauch() {
    let modell = lies_modell(PARABEL).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = struktur
        .pruefe(
            &Frage::aus_namen(&modell, &["x", "a", "r"], &["z"])
                .unwrap()
                .mit_streuung(streuung(&modell)),
        )
        .unwrap();
    let ort = belegung(&modell, &[("x", 2.0), ("a", 1.0), ("r", 1.0)]);
    let z = id(&modell, "z");

    // Die Obergrenze beendet die Suche mit dem bisher Besten und sagt es.
    let knapp = Unschaerfesuche::neu(&frage, &ort, 6).unwrap().loese();
    assert!(knapp.gesamt().abgebrochen());
    assert!(knapp.gesamt().rechnungen() <= 6);
    assert!(knapp.band(z).unwrap().band().is_some());

    // In Schritten: Der Fortschritt wächst, das Ergebnis ist dasselbe wie am Stück.
    let mut suche = Unschaerfesuche::neu(&frage, &ort, 20_000).unwrap();
    let mut letzter = 0;
    let mut schritte = 0;
    while let wirknetz_kern::Kastenstand::Laeuft { gerechnet, geplant } = suche.schritt() {
        assert!(gerechnet >= letzter && geplant >= gerechnet);
        letzter = gerechnet;
        schritte += 1;
    }
    assert!(schritte > 3, "{schritte}");
    assert_eq!(suche.ergebnis(), unschaerfe(&frage, &ort).unwrap());

    // Der Schlauch: das Band je Stützstelle über x, x selbst läuft dabei nicht mit.
    let x = id(&modell, "x");
    let schlauch = Schlauchsuche::neu(&frage, &ort, x, &[1.0, 3.0, 5.0], 20_000)
        .unwrap()
        .loese();
    let baender: Vec<(f64, f64)> = schlauch
        .iter()
        .map(|p| {
            let b = p.ergebnis.groesse(z).unwrap().band().unwrap();
            (b.kleinster().wert(), b.groesster().wert())
        })
        .collect();
    for ((von, bis), y) in baender.iter().zip([6.0, 10.0, 6.0]) {
        assert!(nahe(*von, 0.9 * y) && nahe(*bis, 1.1 * y), "{baender:?}");
    }
}

#[test]
fn diskrete_groessen_und_nicht_rechenbare_stellen() {
    let text = "quantity n [1] 1..200 integer\n\
                quantity x [1] 1..5\n\
                quantity y [1]\n\
                block Y: y = n*sqrt(x - 2)\n";
    let modell = lies_modell(text).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = struktur
        .pruefe(&Frage::aus_namen(&modell, &["n", "x"], &["y"]).unwrap())
        .unwrap();
    let (n, x, y) = (id(&modell, "n"), id(&modell, "x"), id(&modell, "y"));
    let ort = belegung(&modell, &[("n", 2.0), ("x", 3.0)]);
    let kasten = |von: f64, bis: f64, x_von: f64| {
        [
            Kastengroesse::neu(n, von, bis).unwrap(),
            Kastengroesse::neu(x, x_von, 5.0).unwrap(),
        ]
    };
    // Zu viele ganze Zahlen: Ablehnung mit Grund.
    assert!(matches!(
        extreme_im_kasten(&frage, &ort, &kasten(1.0, 200.0, 3.0)),
        Err(KastenFehler::ZuVieleKombinationen { .. })
    ));
    // Wenige: alle Werte werden durchgegangen, das Extrem liegt an einer Ecke.
    let e = extreme_im_kasten(&frage, &ort, &kasten(1.5, 4.5, 3.0)).unwrap();
    let b = e.groesse(y).unwrap().band().unwrap();
    assert!(nahe(b.kleinster().wert(), 2.0) && nahe(b.groesster().wert(), 4.0 * 3.0_f64.sqrt()));
    assert_eq!(b.kleinster().stelle().wert(n), Some(2.0));
    assert_eq!(b.groesster().stelle().wert(n), Some(4.0));
    assert_eq!(b.groesster().guete(), Kastenguete::AlleEcken);
    assert!(e.nicht_rechenbar().is_none());
    // Unter x = 2 gibt es keine Wurzel: Das Ergebnis nennt die Stelle, die Bänder
    // stammen aus dem rechenbaren Teil.
    let e = extreme_im_kasten(&frage, &ort, &kasten(2.0, 2.0, 1.0)).unwrap();
    let (stelle, _) = e.nicht_rechenbar().unwrap();
    assert!(stelle.wert(x).unwrap() < 2.0);
    assert!(e.groesse(y).unwrap().band().is_some());
    // Eine Größe, die nicht bekannt ist, kann keine Spanne durchlaufen.
    assert!(matches!(
        Kastensuche::neu(
            &frage,
            &ort,
            &[Kastengroesse::neu(y, 1.0, 2.0).unwrap()],
            100
        ),
        Err(KastenFehler::NichtBekannt { .. })
    ));
    assert!(Kastengroesse::neu(x, 2.0, 1.0).is_err());
}

#[test]
fn bereich_im_text_setzen() {
    let text = "quantity mu [1]  \"Reibwert\"  # geschätzt\n\
                quantity n [1] 1..9 integer\n\
                quantity t [K]\n";
    let mut q = Quelltext::lies(text);
    let platz = |q: &Quelltext, name: &str| {
        q.finde(wirknetz_kern::quelltext::Elementart::Groesse, name, None)
            .unwrap()
    };
    q.setze_bereich(platz(&q, "mu"), Some(("0.10", "0.2")))
        .unwrap();
    q.setze_bereich(platz(&q, "t"), Some(("250", "3e2")))
        .unwrap();
    q.setze_bereich(platz(&q, "n"), Some(("2", "9"))).unwrap();
    assert_eq!(
        q.schreibe(),
        "quantity mu [1] 0.10..0.2  \"Reibwert\"  # geschätzt\n\
         quantity n [1] 2..9 integer\n\
         quantity t [K] 250..3e2\n"
    );
    assert!(q.modell().fehler.is_empty());
    // Ablehnungen ändern nichts: verkehrt, keine Zahl, `ganz` ohne Bereich.
    let vorher = q.schreibe();
    for (name, bereich) in [
        ("mu", Some(("0.3", "0.2"))),
        ("mu", Some(("a", "0.2"))),
        ("n", None),
    ] {
        assert!(matches!(
            q.setze_bereich(platz(&q, name), bereich),
            Err(Aenderungsfehler::BereichUngueltig { .. })
        ));
    }
    assert_eq!(q.schreibe(), vorher);
    // Wegnehmen lässt den Rest der Zeile stehen.
    q.setze_bereich(platz(&q, "mu"), None).unwrap();
    q.setze_bereich(platz(&q, "t"), None).unwrap();
    assert_eq!(q.schreibe().replace("2..9", "1..9"), text);
}

/// Probe am Messgerät: E-Modul und zulässige Spannung sind unsicher mit Bereich. Die
/// gespeicherte Frage `Toleranz` hat ein Band der Anzeige, und der Spannungsnachweis hält
/// nur am Wert.
#[test]
fn messgeraet_band_der_anzeige() {
    let gelesen = Quelltext::lies(MESSGERAET).modell();
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let modell = gelesen.modell.unwrap();
    let gespeichert = modell
        .fragen()
        .iter()
        .find(|f| f.name() == "Toleranz")
        .unwrap();
    let stellung = gespeichert.stellung().unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = struktur.pruefe(stellung.frage()).unwrap();
    let beginn = Instant::now();
    let u = unschaerfe(&frage, stellung.belegung()).unwrap();
    let dauer = beginn.elapsed();
    let (eps, e_modul) = (id(&modell, "eps"), id(&modell, "E"));
    let band = u.band(eps).unwrap();
    let b = band.band().unwrap();
    println!(
        "Messgerät: eps {:.4e} im Band {:.4e}..{:.4e}, {} Rechnungen in {dauer:?}",
        band.am_wert().unwrap(),
        b.kleinster().wert(),
        b.groesster().wert(),
        u.gesamt().rechnungen()
    );
    // Die Anzeige fällt mit dem E-Modul: größte Dehnung am kleinsten E.
    assert!(b.kleinster().wert() < band.am_wert().unwrap());
    assert!(band.am_wert().unwrap() < b.groesster().wert());
    assert_eq!(b.groesster().stelle().wert(e_modul), Some(200e9));
    assert_eq!(b.groesster().guete(), Kastenguete::AlleEcken);
    assert_eq!(u.unsichere().len(), 2);
    let nachweis = modell.block_id("Spannungsnachweis").unwrap();
    let auslastung = u.nachweisband(nachweis).unwrap();
    println!(
        "Spannungsnachweis: {:.3} am Wert, schlechtestes {:.3}",
        auslastung.am_wert().unwrap(),
        auslastung.schlechtestes().unwrap().wert()
    );
    assert!(matches!(
        u.zustand(nachweis),
        Some(Bandzustand::HaeltNurAmWert { .. })
    ));
}

/// Eine streuende Katalogspalte ist eine Vorgabe wie eine bekannte Größe: Sie läuft im
/// Kasten um den Wert der gewählten Zeile; ein Zeilenwert außerhalb der Spanne erweitert
/// sie und wird gemeldet. Eine streuende Größe ohne Wert trägt nichts bei.
#[test]
fn unsichere_katalogspalte_ist_eine_vorgabe() {
    let text = "quantity F [N] 0..\n\
             quantity A [mm^2] 0..\n\
             quantity R_p [MPa] 0..\n\
             quantity d [mm] 0..\n\
             quantity sig [MPa] 0..\n\
             quantity laenge [mm] 0..\n\
             block Spannung: sig = F / A\n\
             block Laenge: laenge = 3*d\n\
             block Fest: sig <= R_p\n\
             variants Klasse: R_p, d\n    \
             \"8.8\": 640, 8\n    \
             \"10.9\": 900, 10\n";
    let rechne = |name: &str, von: f64, bis: f64| {
        let modell = lies_modell(text).unwrap();
        let struktur = Struktur::neu(&modell);
        let frage = Frage::aus_namen(&modell, &["F", "A"], &["sig", "laenge"])
            .unwrap()
            .mit_nachweisen_aus_namen(&modell, &["Fest"])
            .unwrap()
            .mit_streuung([Kastengroesse::neu(id(&modell, name), von, bis).unwrap()]);
        let frage = struktur.pruefe(&frage).unwrap();
        let mut ort = belegung(&modell, &[("F", 30_000.0), ("A", 50.0)]);
        ort.waehle(modell.auswahl_id("Klasse").unwrap(), 0);
        let antwort = unschaerfe(&frage, &ort).unwrap();
        let fest = modell.block_id("Fest").unwrap();
        (id(&modell, "R_p"), id(&modell, "laenge"), fest, antwort)
    };

    // sig ist gesucht, hat also keinen Wert in der Frage: trägt nichts bei.
    let (_, _, _, ohne) = rechne("sig", 1.0, 2.0);
    assert_eq!(ohne.ohne_wert().len(), 1);

    // Auslastung 600/640 am Zeilenwert; im Band 600..700 kippt der Nachweis bei 600.
    let (r_p, laenge, fest, mit) = rechne("R_p", 600.0, 700.0);
    assert!(mit.ohne_wert().is_empty() && mit.ausserhalb().is_empty());
    let band = mit.nachweisband(fest).unwrap().band().unwrap();
    assert!(nahe(band.kleinster().wert(), 600.0 / 700.0));
    assert!(nahe(band.groesster().wert(), 1.0));
    assert_eq!(band.groesster().stelle().wert(r_p), Some(600.0));
    assert_eq!(band.groesster().stelle().wirkende(), [r_p]);
    // Auf die Länge wirkt die Spalte nicht: kein Band, die Stelle nennt sie nicht.
    let band = mit.band(laenge).unwrap().band().unwrap();
    assert!(nahe(band.breite(), 0.0));
    assert!(band.groesster().stelle().wirkende().is_empty());

    // Zeilenwert außerhalb der Spanne: gemeldet, die Spanne reicht bis zu ihm.
    let (r_p, _, fest, aussen) = rechne("R_p", 700.0, 800.0);
    assert_eq!(aussen.ausserhalb(), [r_p]);
    let band = aussen.nachweisband(fest).unwrap().band().unwrap();
    assert_eq!(band.groesster().stelle().wert(r_p), Some(640.0));
}
