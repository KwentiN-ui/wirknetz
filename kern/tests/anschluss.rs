//! M21 Teil 2: `anschluss` statt `groesse` im Baustein. An der Rechnung ändert es nichts;
//! der Kern sagt, was von außen benutzt wird, und gibt einen Hinweis, wenn eine Verwendung
//! an den Anschlüssen vorbeigreift.
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use std::collections::BTreeMap;
use std::time::Instant;

use wirknetz_kern::bild::Hinweisursache;
use wirknetz_kern::entwurf::Entwurf;
use wirknetz_kern::korrektur::{Ersetzungsart, Korrektur};
use wirknetz_kern::quelltext::{Aenderungsfehler, Elementart, Quelltext};
use wirknetz_kern::textstelle::{Element, Textort};
use wirknetz_kern::umbenennen::benenne_um;
use wirknetz_kern::verzeichnis::{Auskunft, Verzeichnis};
use wirknetz_kern::{
    Aussennutzung, BausteinFehler, Belegung, Frage, Groesse, LeseUrsache, Modell, Ort, Struktur,
    lies_modell_alles, lies_modell_alles_mit,
};

const KETTE: &str = include_str!("../../modelle/getriebe_kette.wn");
const STUFE: &str = include_str!("../../pruefung/modelle/bibliothek/stufe.wn");
const MIT_NUTZE: &str = include_str!("../../pruefung/modelle/kette_mit_nutze.wn");

/// Was die Kette von außen an `s1` benutzt, in der Reihenfolge des Bausteins: Übergaben
/// und der Block `Drehzahl 1-2`. Die Werte des Punkts zählen nicht.
const AN_S1: [&str; 7] = ["n", "alpha", "KA", "ZE", "sigHzul", "x_max", "u"];
/// Was sie an `s2` benutzt: nur Übergaben.
const AN_S2: [&str; 6] = ["n", "alpha", "KA", "ZE", "sigHzul", "x_max"];

/// Die Flankenpressung der ersten Stufe am Punkt `AP2_Stufe1`: die feste Frage.
fn antwort(modell: &Modell) -> f64 {
    let punkt = modell.punkt("AP2_Stufe1").unwrap();
    let bekannt: Vec<_> = punkt.werte().iter().map(|(g, _)| *g).collect();
    let gesucht = modell.groesse_id("s1.sigH1").unwrap();
    let struktur = Struktur::neu(modell);
    let frage = struktur
        .pruefe(&Frage::neu(bekannt, vec![gesucht]))
        .unwrap();
    let mut belegung = Belegung::default();
    for (g, w) in punkt.werte() {
        belegung.setze(*g, *w);
    }
    let loesung = Ort::neu(&frage, &belegung).unwrap().loese().unwrap();
    loesung.wert(gesucht).unwrap()
}

/// Die Namen der Größen einer Nutzung im Baustein `Stufe`: Anschlüsse und andere.
fn namen(modell: &Modell, nutzung: &Aussennutzung) -> (Vec<String>, Vec<String>) {
    let stufe = modell.baustein_id("Stufe").unwrap();
    let netz = modell.baustein(stufe).unwrap().beschreibung();
    let name = |liste: &[_]| {
        liste
            .iter()
            .map(|g| netz.groesse(*g).unwrap().name().to_owned())
            .collect()
    };
    (name(&nutzung.anschluesse), name(&nutzung.andere))
}

/// Die Nutzung eines Teils der obersten Ebene.
fn am_teil(modell: &Modell, teil: &str) -> (Vec<String>, Vec<String>) {
    let (id, _) = modell
        .teile()
        .iter()
        .find(|(_, t)| t.name() == teil)
        .unwrap();
    namen(modell, modell.aussennutzung().teil(id))
}

/// Die Kette, in der die Größen aus `AN_S1` per Befehl Anschlüsse sind.
fn kette_mit_anschluessen() -> String {
    let mut q = Quelltext::lies(KETTE);
    for name in AN_S1 {
        let platz = q.finde(Elementart::Groesse, name, Some("Stufe")).unwrap();
        q.setze_anschluss(platz, true).unwrap();
    }
    q.schreibe()
}

#[test]
fn unveraenderte_kette_nennt_die_aussen_benutzten_groessen() {
    let gelesen = lies_modell_alles(KETTE);
    // Nur der leise Hinweis zu einer Größe in einem einzigen Block darf stehen.
    assert!(gelesen.fehler.is_empty());
    assert!(gelesen.hinweise.iter().all(|h| h.ursache.ist_leise()));
    let modell = gelesen.modell.unwrap();
    let stufe = modell.baustein_id("Stufe").unwrap();
    assert_eq!(modell.baustein(stufe).unwrap().anschluesse().count(), 0);
    let (anschluesse, andere) = am_teil(&modell, "s1");
    assert!(anschluesse.is_empty());
    assert_eq!(andere, AN_S1);
    let (anschluesse, andere) = am_teil(&modell, "s2");
    assert!(anschluesse.is_empty());
    assert_eq!(andere, AN_S2);
    // Je Baustein über alle Verwendungen: dasselbe wie an `s1`, das alles von `s2` enthält.
    let (_, andere) = namen(&modell, modell.aussennutzung().baustein(stufe));
    assert_eq!(andere, AN_S1);
}

#[test]
fn anschluesse_per_befehl_aendern_die_antwort_nicht() {
    let text = kette_mit_anschluessen();
    // Nur das Wort am Zeilenanfang ändert sich, der Rest bleibt zeichengenau.
    assert_eq!(text.replace("    anschluss ", "    groesse "), KETTE);
    assert!(text.contains("    anschluss n        [1/s]  abzudecken  \"Drehzahl des Ritzels\"\n"));
    let gelesen = lies_modell_alles(&text);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    assert!(
        gelesen.hinweise.iter().all(|h| h.ursache.ist_leise()),
        "{:?}",
        gelesen.hinweise
    );
    let modell = gelesen.modell.unwrap();
    let stufe = modell.baustein_id("Stufe").unwrap();
    let liste: Vec<_> = modell
        .baustein(stufe)
        .unwrap()
        .anschluesse()
        .map(|(_, g)| g.name().to_owned())
        .collect();
    assert_eq!(liste, AN_S1);
    assert_eq!(
        am_teil(&modell, "s1"),
        (AN_S1.map(str::to_owned).to_vec(), Vec::new())
    );
    assert_eq!(
        am_teil(&modell, "s2"),
        (AN_S2.map(str::to_owned).to_vec(), Vec::new())
    );
    // Dieselbe Antwort wie ohne Anschlüsse, auf das letzte Bit.
    let ohne = lies_modell_alles(KETTE).modell.unwrap();
    assert_eq!(antwort(&modell).to_bits(), antwort(&ohne).to_bits());

    // Ein Pfad von außen auf eine Größe, die kein Anschluss ist: ein Hinweis am Block,
    // kein Fehler, und die Größe steht bei den anderen.
    let vorbei = format!("{text}groesse d [m]\nblock Durchmesser: d = s1.d1\n");
    let mut gelesen = lies_modell_alles(&vorbei);
    gelesen.hinweise.retain(|h| !h.ursache.ist_bauhinweis());
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    assert_eq!(gelesen.hinweise.len(), 1, "{:?}", gelesen.hinweise);
    let hinweis = &gelesen.hinweise[0];
    assert_eq!(
        hinweis.ursache,
        Hinweisursache::VorbeiAmAnschluss {
            baustein: "Stufe".into(),
            teil: "s1".into(),
            groesse: "d1".into()
        }
    );
    assert_eq!(hinweis.stelle.zeile, vorbei.lines().count());
    assert!(hinweis.to_string().contains("s1.d1"));
    let modell = gelesen.modell.unwrap();
    assert_eq!(am_teil(&modell, "s1").1, ["d1"]);
    assert_eq!(antwort(&modell).to_bits(), antwort(&ohne).to_bits());

    // Der Befehl zurück gibt die Datei zeichengenau wieder.
    let mut q = Quelltext::lies(&text);
    for name in AN_S1 {
        let platz = q.finde(Elementart::Groesse, name, Some("Stufe")).unwrap();
        q.setze_anschluss(platz, false).unwrap();
    }
    assert_eq!(q.schreibe(), KETTE);
    // Außerhalb eines Bausteins und an einem Platz ohne Größe lehnt der Befehl ab.
    let oben = q.finde(Elementart::Groesse, "n2", None).unwrap();
    assert_eq!(
        q.setze_anschluss(oben, true),
        Err(Aenderungsfehler::AnschlussAusserhalb)
    );
    let block = q.finde(Elementart::Block, "Drehzahl 1-2", None).unwrap();
    assert!(matches!(
        q.setze_anschluss(block, true),
        Err(Aenderungsfehler::KeinPlatz { .. })
    ));
    assert_eq!(q.schreibe(), KETTE);
}

#[test]
fn anschluss_ausserhalb_eines_bausteins() {
    let text = "groesse a [1]\nanschluss b [1] \"Kraft\"\nblock B: a = 2*b\n";
    let gelesen = lies_modell_alles(text);
    assert_eq!(gelesen.fehler.len(), 1, "{:?}", gelesen.fehler);
    let fehler = &gelesen.fehler[0];
    assert_eq!(
        fehler.ursache,
        LeseUrsache::Baustein(BausteinFehler::AnschlussAusserhalb)
    );
    assert_eq!(
        (
            fehler.stelle.zeile,
            fehler.stelle.spalte,
            fehler.stelle.laenge
        ),
        (2, 1, 9)
    );
    // Die Korrektur macht eine Größe daraus; danach liest die Datei ohne Fehler.
    let dateien = BTreeMap::new();
    let liste = Verzeichnis::neu("modell.wn", text, &dateien).korrekturen(fehler, &dateien);
    let [
        Korrektur::Ersetze {
            art,
            stelle,
            text: neu,
        },
    ] = liste.as_slice()
    else {
        panic!("eine Ersetzung erwartet: {liste:?}");
    };
    assert_eq!(*art, Ersetzungsart::Zeilenanfang);
    assert_eq!(*stelle, fehler.stelle);
    let behoben = text.replace("anschluss b", &format!("{neu} b"));
    let gelesen = lies_modell_alles(&behoben);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    assert!(gelesen.modell.unwrap().groesse_id("b").is_some());
}

#[test]
fn schreiben_formatieren_umbenennen_und_entwurf() {
    let text = kette_mit_anschluessen();
    let modell = lies_modell_alles(&text).modell.unwrap();
    // Schreiben und wieder Lesen: Der Kern schreibt einen Anschluss als `anschluss`, eine
    // andere Größe als `groesse`, und liest beides wieder so.
    let stufe = modell.baustein_id("Stufe").unwrap();
    let netz = modell.baustein(stufe).unwrap().beschreibung();
    let zeile = |name: &str| {
        netz.schreibe(Element::Groesse(netz.groesse_id(name).unwrap()))
            .unwrap()
    };
    assert!(zeile("n").starts_with("anschluss n "), "{}", zeile("n"));
    assert!(zeile("d1").starts_with("groesse d1 "), "{}", zeile("d1"));
    let wieder = format!(
        "baustein B\n    {}\n    {}\nende\n",
        zeile("n"),
        zeile("d1")
    );
    let gelesen = lies_modell_alles(&wieder);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let wieder = gelesen.modell.unwrap();
    let b = wieder.baustein(wieder.baustein_id("B").unwrap()).unwrap();
    let liste: Vec<_> = b.anschluesse().map(|(_, g)| g.name()).collect();
    assert_eq!(liste, ["n"]);
    // Formatieren zweimal ist gleich einmal und lässt die Anschlüsse stehen.
    let einmal = Quelltext::lies(&text).formatiert().text;
    assert_eq!(Quelltext::lies(&einmal).formatiert().text, einmal);
    assert_eq!(einmal.matches("    anschluss ").count(), AN_S1.len());
    let formatiert = lies_modell_alles(&einmal).modell.unwrap();
    assert_eq!(am_teil(&formatiert, "s1"), am_teil(&modell, "s1"));

    // Umbenennen eines Anschlusses über Dateien, von der Nutzerseite aus (`s1.n`).
    let stufe = STUFE.replace("groesse n ", "anschluss n ");
    assert!(stufe.contains("anschluss n "));
    let dateien: BTreeMap<String, String> = [
        ("modell.wn", MIT_NUTZE.to_owned()),
        ("bibliothek/stufe.wn", stufe),
    ]
    .into_iter()
    .map(|(p, t)| (p.to_owned(), t))
    .collect();
    let haupt = dateien.get("modell.wn").unwrap();
    let (nummer, zeile) = haupt
        .lines()
        .enumerate()
        .find(|(_, z)| z.contains("s1.n/"))
        .unwrap();
    let spalte = zeile.find("s1.n/").unwrap() + 4;
    let ort = Textort {
        zeile: nummer + 1,
        spalte,
    };
    let Auskunft::Name(a) = Verzeichnis::neu("modell.wn", haupt, &dateien).auskunft(ort) else {
        panic!("kein Name am Pfad");
    };
    assert_eq!(a.name, "n");
    let umbenannt = benenne_um(&dateien, &a.ziel, "drehzahl").unwrap();
    let mut neu = dateien.clone();
    for datei in &umbenannt.dateien {
        neu.insert(datei.pfad.clone(), datei.text.clone());
    }
    assert!(
        neu.get("bibliothek/stufe.wn")
            .unwrap()
            .contains("anschluss drehzahl ")
    );
    let haupt = neu.get("modell.wn").unwrap();
    assert!(haupt.contains("s1.drehzahl/s1.u"));
    let gelesen = lies_modell_alles_mit(haupt, &neu);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    // `Stufe` hat jetzt genau einen Anschluss; alles andere, was die Kette benutzt, geht
    // an ihm vorbei und gibt Hinweise, die nichts blockieren.
    assert!(!gelesen.hinweise.is_empty());
    assert!(gelesen.hinweise.iter().all(|h| matches!(
        &h.ursache,
        Hinweisursache::VorbeiAmAnschluss { groesse, .. } if groesse != "drehzahl"
    )));
    let modell = gelesen.modell.unwrap();
    assert_eq!(am_teil(&modell, "s2").0, ["drehzahl"]);

    // Der Entwurf einer Größe trägt den Schalter und schreibt das Schlüsselwort.
    let mut q = Quelltext::lies(KETTE);
    let entwurf = Entwurf::Groesse(Groesse::neu("P", "W").mit_anschluss(true));
    q.fuege_entwurf_ein(Some("Stufe"), &entwurf, None).unwrap();
    assert!(
        q.schreibe().contains("    anschluss P      [W]\n"),
        "{}",
        q.schreibe()
    );
    // Auf der obersten Ebene gibt es keinen Anschluss: Fehler, nichts eingefügt.
    let vorher = q.schreibe();
    assert!(q.fuege_entwurf_ein(None, &entwurf, None).is_err());
    assert_eq!(q.schreibe(), vorher);
}

#[test]
fn zeit_der_kette() {
    // Lesen der Kette mit Anschlüssen (und damit mit der Suche nach Hinweisen) gegen die
    // unveränderte Datei, abwechselnd; die Zahlen stehen im PR-Text.
    let mit = kette_mit_anschluessen();
    let messe = |text: &str| {
        let beginn = Instant::now();
        for _ in 0..20 {
            assert!(lies_modell_alles(text).modell.is_some());
        }
        beginn.elapsed()
    };
    let (mut ohne_zeit, mut mit_zeit) = (Vec::new(), Vec::new());
    for _ in 0..5 {
        ohne_zeit.push(messe(KETTE));
        mit_zeit.push(messe(&mit));
    }
    let ohne = ohne_zeit.iter().min().unwrap();
    let mit = mit_zeit.iter().min().unwrap();
    println!("20-mal Kette lesen: ohne Anschlüsse {ohne:?}, mit {mit:?}");
    assert!(mit.as_secs_f64() < 2.0 * ohne.as_secs_f64() + 0.05);
}
