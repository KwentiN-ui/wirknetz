//! Abnahme M9 Teil A: Bausteine und Teile. Zwei Getriebestufen als Teile des Bausteins
//! `Stufe` rechnen wie das flache Modell `getriebestufe_gerade.wn`.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::similar_names,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use wirknetz_kern::{
    BausteinFehler, Belegung, Frage, GroesseId, LeseUrsache, Modell, Ort, Struktur, Verlaufsfrage,
    Zusatzblock, lies_modell, verlauf,
};

const FLACH: &str = include_str!("../../modelle/getriebestufe_gerade.wn");
const KETTE: &str = include_str!("../../modelle/getriebe_kette.wn");

/// Größen, die in der Kette außerhalb der Teile stehen und gleichgesetzt sind.
const GETEILT: [&str; 5] = ["alpha", "KA", "ZE", "sigHzul", "x_max"];

fn id(modell: &Modell, name: &str) -> GroesseId {
    modell
        .groesse_id(name)
        .unwrap_or_else(|| panic!("Größe {name} fehlt"))
}

/// Name einer Größe der Stufe im Teil `teil` der Kette.
fn in_teil(teil: &str, name: &str) -> String {
    if GETEILT.contains(&name) {
        name.to_owned()
    } else {
        format!("{teil}.{name}")
    }
}

fn relativ(ist: f64, soll: f64, toleranz: f64, was: &str) {
    assert!(
        ((ist - soll) / soll).abs() <= toleranz,
        "{was}: {ist:.15e} statt {soll:.15e}"
    );
}

/// Löst die Frage mit den bekannten Werten und gibt die gesuchten Werte zurück.
fn loese(modell: &Modell, bekannt: &[(String, f64)], gesucht: &[String]) -> Vec<f64> {
    let struktur = Struktur::neu(modell);
    let b: Vec<&str> = bekannt.iter().map(|(n, _)| n.as_str()).collect();
    let g: Vec<&str> = gesucht.iter().map(String::as_str).collect();
    let frage = Frage::aus_namen(modell, &b, &g).unwrap();
    let frage = struktur.pruefe(&frage).unwrap();
    let mut belegung = Belegung::default();
    for (name, wert) in bekannt {
        belegung.setze(id(modell, name), *wert);
    }
    let loesung = Ort::neu(&frage, &belegung).unwrap().loese().unwrap();
    gesucht
        .iter()
        .map(|n| loesung.wert(id(modell, n)).unwrap())
        .collect()
}

/// Werte des Punkts `AP2_Stufe1` im flachen Modell.
fn ap2() -> Vec<(String, f64)> {
    let modell = lies_modell(FLACH).unwrap();
    modell
        .punkt("AP2_Stufe1")
        .unwrap()
        .werte()
        .iter()
        .map(|(g, w)| (modell.name(*g).unwrap().to_owned(), *w))
        .collect()
}

const GESUCHT_1: [&str; 5] = ["sigH1", "x1", "x2", "epsa", "KV"];

#[test]
fn fall_1_erste_stufe_wie_flach() {
    let flach = lies_modell(FLACH).unwrap();
    let kette = lies_modell(KETTE).unwrap();
    let gesucht: Vec<String> = GESUCHT_1.iter().map(|n| (*n).to_owned()).collect();
    let soll = loese(&flach, &ap2(), &gesucht);

    // Der Punkt der Kette trägt dieselben Werte unter den Pfadnamen.
    let punkt = kette.punkt("AP2_Stufe1").unwrap();
    let bekannt: Vec<(String, f64)> = punkt
        .werte()
        .iter()
        .map(|(g, w)| (kette.name(*g).unwrap().to_owned(), *w))
        .collect();
    let mut erwartet: Vec<(String, f64)> = ap2()
        .into_iter()
        .map(|(n, w)| (in_teil("s1", &n), w))
        .collect();
    let mut gelesen = bekannt.clone();
    erwartet.sort_by(|a, b| a.0.cmp(&b.0));
    gelesen.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(gelesen, erwartet);

    let gesucht_kette: Vec<String> = GESUCHT_1.iter().map(|n| in_teil("s1", n)).collect();
    let ist = loese(&kette, &bekannt, &gesucht_kette);
    for ((name, ist), soll) in gesucht_kette.iter().zip(&ist).zip(&soll) {
        relativ(*ist, *soll, 1e-12, name);
    }
    println!("Fall 1: {gesucht_kette:?} = {ist:?}");
}

/// Werte der zweiten Stufe; `a`, `bw`, `fK`, `KHb` frei gewählt.
const STUFE_2: [(&str, f64); 8] = [
    ("m", 0.004),
    ("z1", 17.0),
    ("z2", 43.0),
    ("T", 498.09),
    ("a", 0.122),
    ("bw", 0.04),
    ("fK", 290.58),
    ("KHb", 1.6),
];

/// Bekannte Werte der Kette für eine Frage an `s2`: Drehzahl und Zähnezahlen von `s1`
/// (für `n2`), die Werte von `STUFE_2` und die geteilten Größen. `ohne` bleibt weg.
fn bekannt_fuer_s2(ohne: &str) -> Vec<(String, f64)> {
    let ap2 = ap2();
    let wert = |n: &str| ap2.iter().find(|(name, _)| name == n).unwrap().1;
    let mut bekannt: Vec<(String, f64)> = ["n", "z1", "z2"]
        .iter()
        .map(|n| (format!("s1.{n}"), wert(n)))
        .collect();
    bekannt.extend(STUFE_2.iter().map(|(n, w)| (format!("s2.{n}"), *w)));
    bekannt.extend(GETEILT.iter().map(|n| ((*n).to_owned(), wert(n))));
    bekannt.retain(|(n, _)| n != ohne);
    bekannt
}

/// `sigH1` des flachen Modells mit den Werten der zweiten Stufe und dieser Drehzahl.
fn flach_s2(n: f64) -> f64 {
    let flach = lies_modell(FLACH).unwrap();
    let ap2 = ap2();
    let mut bekannt: Vec<(String, f64)> = STUFE_2
        .iter()
        .map(|(name, w)| ((*name).to_owned(), *w))
        .collect();
    bekannt.push(("n".to_owned(), n));
    for g in GETEILT {
        bekannt.push((g.to_owned(), ap2.iter().find(|(n, _)| n == g).unwrap().1));
    }
    loese(&flach, &bekannt, &["sigH1".to_owned()])[0]
}

#[test]
fn fall_2_zweite_stufe_ueber_die_drehzahl() {
    let kette = lies_modell(KETTE).unwrap();
    let bekannt = bekannt_fuer_s2("");
    let ist = loese(&kette, &bekannt, &["s2.sigH1".to_owned()])[0];
    let soll = flach_s2(8.75);
    relativ(ist, soll, 1e-12, "s2.sigH1");
    println!("Fall 2: s2.sigH1 = {ist} (flach {soll})");

    // Der Ausschnitt braucht den Drehzahlblock und Blöcke beider Teile.
    let struktur = Struktur::neu(&kette);
    let b: Vec<&str> = bekannt.iter().map(|(n, _)| n.as_str()).collect();
    let frage = Frage::aus_namen(&kette, &b, &["s2.sigH1"]).unwrap();
    let frage = struktur.pruefe(&frage).unwrap();
    let namen: Vec<String> = frage
        .teile()
        .iter()
        .flat_map(wirknetz_kern::Teil::bloecke)
        .map(|b| frage.blockname(b).to_string())
        .collect();
    assert!(namen.iter().any(|n| n == "Drehzahl 1-2"), "{namen:?}");
    assert!(namen.iter().any(|n| n == "s1.Zaehnezahlverhaeltnis"));
    assert!(namen.iter().any(|n| n == "s2.Pressung Ritzel"));
    // Die gleichgesetzte Drehzahl ist dieselbe Größe unter zwei Namen.
    assert_eq!(id(&kette, "s2.n"), id(&kette, "n2"));
}

#[test]
fn fall_3_rueckwaerts_ueber_die_teilgrenze() {
    let kette = lies_modell(KETTE).unwrap();
    // Ziel: sigH1 der zweiten Stufe, wie es bei z2 = 66 in der ersten Stufe wäre.
    let mut vorwaerts = bekannt_fuer_s2("s1.z2");
    vorwaerts.push(("s1.z2".to_owned(), 66.0));
    let ziel = loese(&kette, &vorwaerts, &["s2.sigH1".to_owned()])[0];

    let mut rueckwaerts = bekannt_fuer_s2("s1.z2");
    rueckwaerts.push(("s2.sigH1".to_owned(), ziel));
    let struktur = Struktur::neu(&kette);
    let b: Vec<&str> = rueckwaerts.iter().map(|(n, _)| n.as_str()).collect();
    let frage = Frage::aus_namen(&kette, &b, &["s1.z2"]).unwrap();
    let frage = struktur.pruefe(&frage).unwrap();
    let mut start = Belegung::default();
    for (name, wert) in &rueckwaerts {
        start.setze(id(&kette, name), *wert);
    }
    start.setze(id(&kette, "s1.z2"), 60.0);
    let z2 = Ort::neu(&frage, &start)
        .unwrap()
        .loese()
        .unwrap()
        .wert(id(&kette, "s1.z2"))
        .unwrap();

    // Einsetzen: vorwärts mit dem gefundenen z2 ergibt das vorgegebene sigH1.
    let mut probe = bekannt_fuer_s2("s1.z2");
    probe.push(("s1.z2".to_owned(), z2));
    let sig = loese(&kette, &probe, &["s2.sigH1".to_owned()])[0];
    relativ(sig, ziel, 1e-10, "s2.sigH1 beim Einsetzen");
    relativ(z2, 66.0, 1e-6, "s1.z2");
    println!("Fall 3: s1.z2 = {z2} für s2.sigH1 = {ziel}");
}

/// Der Baustein `Stufe` aus der Kette als Text.
fn stufe_text() -> &'static str {
    let start = KETTE.find("component Stufe").unwrap();
    let ende = KETTE[start..].find("\nend").unwrap() + start + "\nend\n".len();
    &KETTE[start..ende]
}

const PAAR: &str = "
component Paar
quantity alpha   [1]
quantity KA      [1]
quantity ZE      [1000*MPa^0.5]
quantity sigHzul [MPa]
quantity x_max   [1]
quantity n2      [1/s]
part s1: Stufe (alpha = alpha, KA = KA, ZE = ZE, sigHzul = sigHzul, x_max = x_max)
part s2: Stufe (alpha = alpha, KA = KA, ZE = ZE, sigHzul = sigHzul, x_max = x_max, n = n2)
block Drehzahl 1-2: n2 = s1.n/s1.u
end

part p: Paar
";

#[test]
fn fall_4_geschachtelt() {
    let text = format!("{}{PAAR}", stufe_text());
    let modell = lies_modell(&text).unwrap();
    let bekannt: Vec<(String, f64)> = ap2()
        .into_iter()
        .map(|(n, w)| (format!("p.{}", in_teil("s1", &n)), w))
        .collect();
    let gesucht = vec!["p.s1.sigH1".to_owned()];
    let ist = loese(&modell, &bekannt, &gesucht)[0];
    let kette = lies_modell(KETTE).unwrap();
    let bekannt_kette: Vec<(String, f64)> = ap2()
        .into_iter()
        .map(|(n, w)| (in_teil("s1", &n), w))
        .collect();
    let soll = loese(&kette, &bekannt_kette, &["s1.sigH1".to_owned()])[0];
    relativ(ist, soll, 1e-12, "p.s1.sigH1");

    // Baum der Teile und Herkunft.
    let oberste: Vec<_> = modell.oberste_teile().collect();
    assert_eq!(oberste.len(), 1);
    let p = modell.teil(oberste[0]).unwrap();
    assert_eq!((p.name(), p.baustein(), p.eltern()), ("p", "Paar", None));
    let kinder: Vec<&str> = p
        .kinder()
        .iter()
        .map(|k| modell.teil(*k).unwrap().name())
        .collect();
    assert_eq!(kinder, ["s1", "s2"]);
    assert_eq!(p.groessen().len(), 6);
    assert_eq!(p.bloecke().len(), 1);
    let s2 = modell.teil(p.kinder()[1]).unwrap();
    assert_eq!(s2.eltern(), Some(oberste[0]));
    assert_eq!(s2.gleichgesetzt().len(), 6);
    assert!(
        s2.gleichgesetzt()
            .any(|(innen, aussen)| innen == "n" && aussen == id(&modell, "p.n2"))
    );
    let sig = id(&modell, "p.s1.sigH1");
    let herkunft = modell.herkunft(sig).unwrap();
    assert_eq!(herkunft.name(), "sigH1");
    assert_eq!(herkunft.pfad(), [oberste[0], p.kinder()[0]]);
    assert!(
        modell
            .teil(p.kinder()[0])
            .unwrap()
            .groessen()
            .contains(&sig)
    );
    let block = modell.block_id("p.s1.Pressung Ritzel").unwrap();
    let herkunft = modell.block_herkunft(block).unwrap();
    assert_eq!(
        (herkunft.name(), herkunft.teil()),
        ("Pressung Ritzel", Some(p.kinder()[0]))
    );
    // Eine Größe direkt im Modell hat einen leeren Pfad.
    let flach = lies_modell(FLACH).unwrap();
    assert!(flach.herkunft(id(&flach, "u")).unwrap().pfad().is_empty());
}

#[test]
fn fall_5_verlauf_und_zusatzblock() {
    let flach = lies_modell(FLACH).unwrap();
    let kette = lies_modell(KETTE).unwrap();
    let ap2 = ap2();

    // Verlauf von sigH1 über a.
    let verlauf_von = |modell: &Modell, teil: &str| {
        let bekannt: Vec<(String, f64)> = ap2.iter().map(|(n, w)| (name_in(teil, n), *w)).collect();
        let b: Vec<&str> = bekannt.iter().map(|(n, _)| n.as_str()).collect();
        let sig = name_in(teil, "sigH1");
        let struktur = Struktur::neu(modell);
        let frage = Frage::aus_namen(modell, &b, &[sig.as_str()]).unwrap();
        let frage = struktur.pruefe(&frage).unwrap();
        let mut start = Belegung::default();
        for (name, wert) in &bekannt {
            start.setze(id(modell, name), *wert);
        }
        let auftrag = Verlaufsfrage::neu(id(modell, &name_in(teil, "a")));
        let v = verlauf(&frage, &start, &auftrag).unwrap();
        let sig = id(modell, &sig);
        v.punkte()
            .iter()
            .map(|p| (p.stelle().faktor().unwrap(), p.wert(sig).unwrap().wert()))
            .collect::<Vec<_>>()
    };
    let soll = verlauf_von(&flach, "");
    let ist = verlauf_von(&kette, "s1");
    assert_eq!(ist.len(), soll.len());
    for ((fi, wi), (fs, ws)) in ist.iter().zip(&soll) {
        relativ(*fi, *fs, 1e-12, "Faktor");
        relativ(*wi, *ws, 1e-12, "sigH1 im Verlauf");
    }

    // Zusatzblock x1 = x2, dafür ist a frei.
    let mit_zusatz = |modell: &Modell, teil: &str| {
        let bekannt: Vec<(String, f64)> = ap2
            .iter()
            .filter(|(n, _)| n != "a")
            .map(|(n, w)| (name_in(teil, n), *w))
            .collect();
        let b: Vec<&str> = bekannt.iter().map(|(n, _)| n.as_str()).collect();
        let gesucht = [name_in(teil, "a"), name_in(teil, "sigH1")];
        let g: Vec<&str> = gesucht.iter().map(String::as_str).collect();
        let zusatz = Zusatzblock::lies(
            modell,
            &format!("Gleich: {} = {}", name_in(teil, "x1"), name_in(teil, "x2")),
        )
        .unwrap();
        let frage = Frage::aus_namen(modell, &b, &g)
            .unwrap()
            .mit_zusatzbloecken(vec![zusatz])
            .unwrap();
        let struktur = Struktur::neu(modell);
        let frage = struktur.pruefe(&frage).unwrap();
        let mut start = Belegung::default();
        for (name, wert) in &bekannt {
            start.setze(id(modell, name), *wert);
        }
        start.setze(id(modell, &name_in(teil, "a")), 0.125);
        let loesung = Ort::neu(&frage, &start).unwrap().loese().unwrap();
        gesucht
            .iter()
            .map(|n| loesung.wert(id(modell, n)).unwrap())
            .collect::<Vec<_>>()
    };
    let soll = mit_zusatz(&flach, "");
    let ist = mit_zusatz(&kette, "s1");
    relativ(ist[0], soll[0], 1e-12, "a mit x1 = x2");
    relativ(ist[1], soll[1], 1e-12, "sigH1 mit x1 = x2");
    println!("Fall 5: a = {}, sigH1 = {} mit x1 = x2", ist[0], ist[1]);
}

/// Name im flachen Modell (`teil` leer) oder im Teil der Kette.
fn name_in(teil: &str, name: &str) -> String {
    if teil.is_empty() {
        name.to_owned()
    } else {
        in_teil(teil, name)
    }
}

/// Ein kleiner Baustein für die Fehlerfälle.
const GLIED: &str = "component Glied
  quantity x [m] design 1..10
  quantity y [m]
  block R: y = 2*x
end
";

fn fehler(text: &str) -> (usize, LeseUrsache) {
    let f = lies_modell(text).unwrap_err();
    assert!(!f.to_string().is_empty());
    (f.stelle.zeile, f.ursache)
}

fn baustein_fehler(text: &str) -> (usize, BausteinFehler) {
    match fehler(text) {
        (zeile, LeseUrsache::Baustein(f)) => (zeile, f),
        (zeile, andere) => panic!("Zeile {zeile}: Bausteinfehler erwartet, nicht {andere:?}"),
    }
}

#[test]
fn fall_6_lesefehler_mit_zeile() {
    use BausteinFehler as B;
    let mit = |rest: &str| format!("{GLIED}{rest}");
    // Zeilen 1 bis 5 sind der Baustein, ab Zeile 6 steht `rest`.
    assert!(matches!(
        baustein_fehler(&mit("part g: Nix")),
        (6, B::UnbekannterBaustein { name }) if name == "Nix"
    ));
    assert!(matches!(
        baustein_fehler(&format!("part g: Glied\n{GLIED}")),
        (1, B::BausteinSpaeter { name, zeile: 2 }) if name == "Glied"
    ));
    assert!(matches!(
        baustein_fehler(&mit("component Glied\nend")),
        (6, B::BausteinDoppelt { name }) if name == "Glied"
    ));
    assert!(matches!(
        baustein_fehler("quantity a [m]\ncomponent Offen\nquantity b [m]\n"),
        (2, B::EndeFehlt { baustein }) if baustein == "Offen"
    ));
    assert!(matches!(baustein_fehler(&mit("end")), (6, B::EndeAllein)));
    assert!(matches!(
        baustein_fehler("component A\nquantity a [m]\npoint P: a = 1[m]\nend"),
        (3, B::VerbotenImBaustein { wort, .. }) if wort == "point"
    ));
    assert!(matches!(
        baustein_fehler("component A\ncomponent B\nend\nend"),
        (2, B::VerbotenImBaustein { wort, .. }) if wort == "component"
    ));
    assert!(matches!(
        baustein_fehler(&mit("part g: Glied (z = y)")),
        (6, B::GleichsetzenInnenUnbekannt { teil, name }) if &*teil == "g" && name == "z"
    ));
    assert!(matches!(
        baustein_fehler(&mit("part g: Glied (x = q)")),
        (6, B::GleichsetzenAussenUnbekannt { teil, name }) if &*teil == "g" && name == "q"
    ));
    assert!(matches!(
        baustein_fehler(&mit("quantity q [s]\npart g: Glied (x = q)")),
        (7, B::EinheitUngleich { innen, aussen, .. }) if innen == "x" && aussen == "q"
    ));
    assert!(matches!(
        baustein_fehler(&mit("quantity q [m] 20..30\npart g: Glied (x = q)")),
        (7, B::BereichLeer { .. })
    ));
    assert!(matches!(
        baustein_fehler(&mit("quantity q [m] uncertain\npart g: Glied (x = q)")),
        (7, B::ArtWiderspruch { .. })
    ));
    assert!(matches!(
        baustein_fehler(&mit("quantity q [m]\npart g: Glied (x = q, x = q)")),
        (7, B::InnenDoppelt { name, .. }) if name == "x"
    ));
    assert!(matches!(
        baustein_fehler(&mit("quantity g [m]\npart g: Glied")),
        (7, B::TeilWieGroesse { name }) if name == "g"
    ));
    assert!(matches!(
        baustein_fehler(&mit("part g: Glied\npart g: Glied")),
        (7, B::TeilDoppelt { name }) if name == "g"
    ));
    assert!(matches!(
        baustein_fehler(&mit("part g: Glied (x = )")),
        (6, B::TeilUnlesbar { .. })
    ));
    assert!(matches!(
        baustein_fehler(&mit("part g: Glied (x = y")),
        (6, B::TeilUnlesbar { .. })
    ));
}

#[test]
fn fall_6_kreis_nennt_die_bausteine() {
    let (zeile, f) = baustein_fehler(
        "component A\nquantity a [m]\npart b: B\nend\ncomponent B\nquantity b [m]\npart a: A\nend",
    );
    assert_eq!(zeile, 7);
    let BausteinFehler::BausteinKreis { kreis } = f else {
        panic!("Kreis erwartet");
    };
    assert_eq!(kreis, ["A", "B", "A"]);
    let (zeile, f) = baustein_fehler("component A\nquantity a [m]\npart s: A\nend");
    assert_eq!(zeile, 3);
    assert!(matches!(f, BausteinFehler::BausteinKreis { kreis } if kreis == ["A", "A"]));
}

#[test]
fn fall_6_fehler_im_baustein_und_bei_der_verwendung() {
    // Im Baustein: die Zeile im Baustein, auch wenn er nie verwendet wird.
    let (zeile, f) =
        fehler("quantity a [m]\ncomponent A\n  quantity x [m]\n  block B: x = 2*a\nend");
    assert_eq!(zeile, 4);
    assert!(
        matches!(f, LeseUrsache::Formel { .. }),
        "kein Zugriff nach außen: {f:?}"
    );
    let (zeile, f) = fehler("component A\nquantity x [m]\nquantity x [m]\nend");
    assert_eq!(zeile, 3);
    assert!(matches!(f, LeseUrsache::Modell(_)));
    // Bei der Verwendung: zwei Anschlüsse eines Blocks fallen durch Gleichsetzen zusammen.
    let (zeile, f) = fehler(
        "component W\nquantity x [m]\nquantity y [m]\nblock A: depends x, y\nend\n\
         quantity q [m]\npart w: W (x = q, y = q)",
    );
    assert_eq!(zeile, 7);
    assert!(matches!(f, LeseUrsache::Modell(_)), "{f:?}");
    // Pfade: ein Abschnitt hinter dem Punkt beginnt mit einem Buchstaben.
    let (zeile, _) = fehler(&format!("{GLIED}part g: Glied\nblock X: g.y = g.5"));
    assert_eq!(zeile, 7);
    let modell = lies_modell(&format!("{GLIED}part g: Glied\nblock X: g.y = 1.5*g.x")).unwrap();
    assert!(modell.block_id("X").is_some());
    // Unbekanntes Wort im Baustein.
    let (zeile, f) = fehler("component A\ngruesse x [m]\nend");
    assert_eq!(zeile, 2);
    assert!(matches!(f, LeseUrsache::UnbekannteZeile { .. }));
}

#[test]
fn gleichsetzen_schneidet_bereiche_und_uebernimmt_die_art_von_aussen() {
    let modell = lies_modell(&format!(
        "{GLIED}quantity q [m] design 5..20\nquantity r [m]\npart g: Glied (x = q)\npart h: Glied (x = g.y, y = r)"
    ))
    .unwrap();
    let q = modell.groesse(id(&modell, "g.x")).unwrap();
    assert_eq!(q.name(), "q");
    let bereich = q.bereich().unwrap();
    assert_eq!((bereich.untere(), bereich.obere()), (5.0, 10.0));
    // h.x ist g.y: ohne Art außen bleibt sie ohne Art, obwohl x im Baustein waehlbar ist.
    assert_eq!(id(&modell, "h.x"), id(&modell, "g.y"));
    let gy = modell.groesse(id(&modell, "g.y")).unwrap();
    assert_eq!(
        (gy.art(), gy.bereich().map(|b| b.obere())),
        (None, Some(10.0))
    );
    assert_eq!(id(&modell, "h.y"), id(&modell, "r"));
    assert_eq!(modell.groessen().len(), 3);
    assert_eq!(modell.bloecke().len(), 2);
}

/// Kette aus `anzahl` Teilen eines Bausteins mit einem Block und zwei Größen, verbunden
/// über Gleichsetzen: `g_i.x = g_(i-1).y`.
fn kette_aus_teilen(anzahl: usize) -> String {
    let mut text = String::from(
        "component Glied\nquantity x [1]\nquantity y [1]\nblock R: y^2 = x\nend\n\
         quantity x0 [1]\npart g1: Glied (x = x0)\n",
    );
    for i in 2..=anzahl {
        let _ = writeln!(text, "part g{i}: Glied (x = g{}.y)", i - 1);
    }
    text
}

/// Dieselbe Kette flach: `y_i^2 = y_(i-1)`, mit `y0` für `x0`.
fn kette_flach(anzahl: usize) -> String {
    let mut text = String::from("quantity y0 [1]\n");
    for i in 1..=anzahl {
        let _ = writeln!(text, "quantity y{i} [1]\nblock R{i}: y{i}^2 = y{}", i - 1);
    }
    text
}

/// Lösezeit (Median aus 50 Läufen) für `y` an Glied 166 aus Glied 100 und Lesezeit
/// (Median aus fünf Läufen, ohne das Aufräumen des gelesenen Modells).
fn miss_kette(text: &str, name: &dyn Fn(usize) -> String) -> (Duration, Duration) {
    let modell = lies_modell(text).unwrap();
    let struktur = Struktur::neu(&modell);
    let bekannt = id(&modell, &name(100));
    let gesucht = id(&modell, &name(166));
    let frage = struktur
        .pruefe(&Frage::neu(vec![bekannt], vec![gesucht]))
        .unwrap();
    let mut start = Belegung::default();
    for g in frage.groessen_im_ausschnitt() {
        start.setze(g, 1.1);
    }
    start.setze(bekannt, 1.0);
    let mut loesen = Vec::new();
    for _ in 0..50 {
        let t = Instant::now();
        let loesung = Ort::neu(&frage, &start).unwrap().loese().unwrap();
        loesen.push(t.elapsed());
        relativ(loesung.wert(gesucht).unwrap(), 1.0, 1e-10, "Ende der Kette");
    }
    let mut lesen = Vec::new();
    for _ in 0..5 {
        let t = Instant::now();
        let gelesen = lies_modell(text).unwrap();
        lesen.push(t.elapsed());
        drop(gelesen);
    }
    lesen.sort();
    loesen.sort();
    (lesen[2], loesen[25])
}

#[test]
fn zeit_kette_aus_100000_teilen() {
    // Im Debug-Bau nur ein Zehntel, dort wird die Zeit nicht verglichen.
    const ANZAHL: usize = if cfg!(debug_assertions) {
        10_000
    } else {
        100_000
    };
    let teile = kette_aus_teilen(ANZAHL);
    let flach = kette_flach(ANZAHL);
    let (lesen_t, loesen_t) = miss_kette(&teile, &|i| format!("g{i}.y"));
    let (lesen_f, loesen_f) = miss_kette(&flach, &|i| format!("y{i}"));
    let modell = lies_modell(&teile).unwrap();
    assert_eq!(modell.bloecke().len(), ANZAHL);
    assert_eq!(modell.groessen().len(), ANZAHL + 1);
    assert_eq!(modell.teile().len(), ANZAHL);
    println!(
        "{ANZAHL} Teile: Lesen {lesen_t:.2?}, Lösen {loesen_t:.2?}; flach: Lesen {lesen_f:.2?}, \
         Lösen {loesen_f:.2?}"
    );
    // Zeitvergleich nur im optimierten Bau, ungeprüft im Debug-Bau.
    if !cfg!(debug_assertions) {
        assert!(
            lesen_t <= lesen_f * 2,
            "Lesen {lesen_t:?} gegen {lesen_f:?}"
        );
        assert!(
            loesen_t <= loesen_f * 2,
            "Lösen {loesen_t:?} gegen {loesen_f:?}"
        );
    }
}
