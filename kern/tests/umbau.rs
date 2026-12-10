//! M22 Teil 2: eine Auswahl zu einem Baustein machen und ein Teil auflösen. Das Modell
//! rechnet danach dasselbe; hin und zurück gibt bis auf die Reihenfolge das alte Modell.
#![expect(
    clippy::unwrap_used,
    clippy::float_cmp,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Instant;

use wirknetz_kern::quelltext::{
    Aenderungsfehler, Quelltext, Umbaufehler, Umbauhindernis, Umbaunamen,
};
use wirknetz_kern::{
    Art, Belegung, Bildart, Frage, LeseUrsache, Modell, Ort, Punktrolle, Struktur, Wissensform,
    lies_modell,
};

const KETTE: &str = include_str!("../../modelle/getriebe_kette.wn");
const MESSGERAET: &str = include_str!("../../modelle/messgeraet_nachweise.wn");
const KRAN: &str = include_str!("../../modelle/kran_frueh.wn");
const STUFE: &str = include_str!("../../pruefung/modelle/bibliothek/stufe.wn");
const MIT_NUTZE: &str = include_str!("../../pruefung/modelle/kette_mit_nutze.wn");

const G: Bildart = Bildart::Groesse;
const B: Bildart = Bildart::Block;
const T: Bildart = Bildart::Teil;

/// Das Modell eines Quelltexts ohne Fehler und ohne Hinweise.
fn modell(q: &Quelltext) -> Modell {
    let mut gelesen = q.modell();
    gelesen.hinweise.retain(|h| !h.ursache.ist_bauhinweis());
    assert!(
        gelesen.fehler.is_empty(),
        "{:?}\n{}",
        gelesen.fehler,
        q.schreibe()
    );
    assert!(gelesen.hinweise.is_empty(), "{:?}", gelesen.hinweise);
    assert_eq!(Quelltext::lies(&q.schreibe()).schreibe(), q.schreibe());
    gelesen.modell.unwrap()
}

/// Löst das Modell am Punkt `punkt` (alle seine Werte bekannt) und gibt `gesucht`.
fn antwort(m: &Modell, punkt: &str, gesucht: &str) -> f64 {
    let punkt = m.punkt(punkt).unwrap();
    let bekannt: Vec<_> = punkt.werte().iter().map(|(g, _)| *g).collect();
    let gesucht = m.groesse_id(gesucht).unwrap();
    let struktur = Struktur::neu(m);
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

/// Größen, Blöcke und Punkte eines Modells, sortiert: gleich bis auf die Reihenfolge.
fn gestalt(m: &Modell) -> Vec<String> {
    let mut zeilen = Vec::new();
    for (_, g) in m.groessen().iter() {
        zeilen.push(format!(
            "{} [{}] {:?} {:?} {:?} {:?}",
            g.name(),
            g.einheit(),
            g.art(),
            g.bereich(),
            g.wertemenge(),
            g.beschreibung()
        ));
    }
    for (_, b) in m.bloecke().iter() {
        let mut ports: Vec<&str> = b.ports().into_iter().map(|p| m.name(p).unwrap()).collect();
        ports.sort_unstable();
        zeilen.push(format!("{} {:?} {ports:?}", b.name(), b.wissensform()));
    }
    for punkt in m.punkte() {
        let mut werte: Vec<String> = punkt
            .werte()
            .iter()
            .map(|(g, w)| format!("{} = {w}", m.name(*g).unwrap()))
            .collect();
        werte.sort();
        zeilen.push(format!("{} {werte:?}", punkt.name()));
    }
    zeilen.sort();
    zeilen
}

/// Die Art jeder Größe unter ihrem Namen im Baustein (ohne Pfad), sortiert.
fn arten(m: &Modell) -> Vec<(String, Option<Art>)> {
    let mut arten: Vec<(String, Option<Art>)> = m
        .groessen()
        .iter()
        .map(|(_, g)| (g.name().rsplit('.').next().unwrap().to_owned(), g.art()))
        .collect();
    arten.sort_by(|a, b| a.0.cmp(&b.0));
    arten
}

/// Die Rolle jedes Werts des Punkts `punkt` unter dem Namen ohne Pfad, sortiert.
fn rollen(m: &Modell, punkt: &str) -> Vec<(String, Punktrolle)> {
    let rollen = Struktur::neu(m)
        .rollen(m.punkt(punkt).unwrap(), &[])
        .unwrap();
    let mut rollen: Vec<(String, Punktrolle)> = rollen
        .alle()
        .iter()
        .map(|(g, r)| {
            (
                m.name(*g).unwrap().rsplit('.').next().unwrap().to_owned(),
                *r,
            )
        })
        .collect();
    rollen.sort_by(|a, b| a.0.cmp(&b.0));
    rollen
}

fn namen<'a>(baustein: &'a str, teil: &'a str) -> Umbaunamen<'a> {
    Umbaunamen {
        baustein: Some(baustein),
        teil: Some(teil),
    }
}

#[test]
fn ruecken_des_messgeraets_wird_baustein() {
    let q = Quelltext::lies(MESSGERAET);
    let vorher = modell(&q);
    let eps = antwort(&vorher, "Bezug", "eps");
    let menge = [
        (B, "Widerstandsmoment"),
        (B, "Flaechenmoment"),
        (B, "Steifigkeit Ruecken"),
        (B, "Durchbiegung Ruecken"),
        (B, "Masse Ruecken"),
        (G, "W"),
        (G, "I"),
        (G, "k"),
        (G, "w"),
        (G, "m"),
        (G, "rho"),
    ];
    let ergebnis = q
        .fasse_zusammen(None, &menge, namen("Ruecken", "ruecken"))
        .unwrap();
    assert_eq!(
        (ergebnis.baustein.as_str(), ergebnis.teil.as_str()),
        ("Ruecken", "ruecken")
    );
    // Anschlüsse sind genau die Größen, die außen noch gebraucht werden (W, k, w aus der
    // Menge; b, h, E, L, P von außen), jede sich selbst übergeben.
    let mut anschluesse: Vec<&str> = ergebnis
        .anschluesse
        .iter()
        .map(|(i, _)| i.as_str())
        .collect();
    anschluesse.sort_unstable();
    assert_eq!(anschluesse, ["E", "L", "P", "W", "b", "h", "k", "w"]);
    assert!(ergebnis.anschluesse.iter().all(|(i, a)| i == a));
    // Gewandert: die Blöcke und die Größen, die nur innen gebraucht werden.
    let gewandert: Vec<&str> = ergebnis.gewandert.iter().map(|(_, n)| n.as_str()).collect();
    assert_eq!(
        gewandert,
        [
            "rho",
            "I",
            "m",
            "Widerstandsmoment",
            "Flaechenmoment",
            "Steifigkeit Ruecken",
            "Durchbiegung Ruecken",
            "Masse Ruecken"
        ]
    );
    let text = ergebnis.quelltext.schreibe();
    // Der Punkt nennt die hineingewanderte Dichte über das Teil, sonst ist er unverändert;
    // ebenso die gespeicherten Fragen Analyse und Auslegung Dichte und Masse.
    assert_eq!(ergebnis.umgeschrieben.len(), 5);
    assert!(
        text.contains(
            "E = 210e9[Pa]\n    bekannt ruecken.rho = 7850[kg/m^3]\n    gesucht eps, N, ruecken.m\n"
        ),
        "{text}"
    );
    assert!(
        text.contains("E = 210e9[Pa], ruecken.rho = 7850[kg/m^3], sig_zul = 250e6[Pa]"),
        "{text}"
    );
    // Die Anschlüsse tragen keine Art, sie bleibt an der Größe der Ebene; die Spalten
    // bleiben stehen.
    assert!(text.contains(
        "baustein Ruecken\n    anschluss L      [m]                              \"Stützweite der äußeren Rollen\"\n"
    ), "{text}");
    let innen = text.split("\nende\n").next().unwrap();
    assert!(
        !innen.contains("waehlbar") && !innen.contains("abzudecken"),
        "{innen}"
    );
    assert!(
        text.contains(
            "\ngroesse L      [m]       waehlbar               \"Stützweite der äußeren Rollen\"\n"
        ),
        "{text}"
    );
    assert!(text.contains("    anschluss W      [m^3]                            \"Widerstandsmoment\"\n    groesse I      [m^4]                            \"Flächenmoment\"\n"), "{text}");
    // Ohne Teilzeile auf der Ebene: hinter ihrer letzten Größe, nicht mitten in der Liste.
    assert!(
        text.contains(
            "\"Mindestbreite des Rückens\"\nteil ruecken: Ruecken (L = L, b = b, h = h, E = E, P = P, W = W, w = w, k = k)\n"
        ),
        "{text}"
    );
    assert!(
        text.contains(
            "\ngroesse W      [m^3]                            \"Widerstandsmoment\"\ngroesse alpha"
        ),
        "{text}"
    );
    let nachher = modell(&ergebnis.quelltext);
    assert_eq!(antwort(&nachher, "Bezug", "eps"), eps);
    // Art und Rollen wie vorher: Die Art kommt von der Größe außen.
    assert_eq!(arten(&nachher), arten(&vorher));
    assert_eq!(rollen(&nachher, "Bezug"), rollen(&vorher, "Bezug"));
    assert!(nachher.groesse_id("ruecken.I").is_some());
    assert!(nachher.groesse_id("I").is_none());
    assert_eq!(nachher.bloecke().len(), vorher.bloecke().len());

    // Und zurück: bis auf die Reihenfolge dasselbe Modell.
    let zurueck = ergebnis.quelltext.loese_auf(None, "ruecken").unwrap();
    assert!(zurueck.baustein_ohne_verwendung);
    assert_eq!(gestalt(&modell(&zurueck.quelltext)), gestalt(&vorher));
    assert!(
        zurueck
            .quelltext
            .schreibe()
            .contains("E = 210e9[Pa], rho = 7850[kg/m^3], sig_zul")
    );
}

#[test]
fn kran_gruppe_behaelt_die_wissensformen() {
    let q = Quelltext::lies(KRAN);
    let vorher = modell(&q);
    let menge = [
        (B, "Querschnittsflaeche"),
        (B, "Eigengewicht"),
        (B, "Flaechenmoment"),
        (G, "A"),
        (G, "q"),
    ];
    let ergebnis = q
        .fasse_zusammen(None, &menge, Umbaunamen::default())
        .unwrap();
    assert_eq!(
        (ergebnis.baustein.as_str(), ergebnis.teil.as_str()),
        ("Gruppe", "gruppe")
    );
    let nachher = modell(&ergebnis.quelltext);
    let formen = |m: &Modell| {
        let mut formen: Vec<(String, Wissensform)> = m
            .bloecke()
            .iter()
            .map(|(_, b)| {
                let name = b.name().rsplit('.').next().unwrap().to_owned();
                (name, b.wissensform())
            })
            .collect();
        formen.sort();
        formen
    };
    assert_eq!(formen(&nachher), formen(&vorher));
    let zurueck = ergebnis.quelltext.loese_auf(None, "gruppe").unwrap();
    assert_eq!(gestalt(&modell(&zurueck.quelltext)), gestalt(&vorher));
}

#[test]
fn kette_teil_im_teil_und_aufloesen() {
    let q = Quelltext::lies(KETTE);
    let vorher = modell(&q);
    let pressung = antwort(&vorher, "AP2_Stufe1", "s1.sigH1");
    let drehzahl = antwort(&vorher, "AP2_Stufe1", "n2");
    let menge = [(T, "s1"), (B, "Drehzahl 1-2")];
    let ergebnis = q
        .fasse_zusammen(None, &menge, namen("Vorstufe", "vor"))
        .unwrap();
    let text = ergebnis.quelltext.schreibe();
    assert!(
        text.contains(
            "ende\n\nbaustein Vorstufe\n    anschluss alpha    [1]    \"Eingriffswinkel\"\n"
        ),
        "{text}"
    );
    assert!(text.contains("    teil s1: Stufe (alpha = alpha, KA = KA, ZE = ZE, sigHzul = sigHzul, x_max = x_max)\n\n    block Drehzahl 1-2: n2 = s1.n/s1.u\nende\n"), "{text}");
    // Das neue Teil steht hinter der letzten Teilzeile der Ebene.
    assert!(text.contains(", n = n2)\nteil vor: Vorstufe (alpha = alpha, KA = KA, ZE = ZE, sigHzul = sigHzul, x_max = x_max, n2 = n2)\n\n"), "{text}");
    assert!(
        text.contains("punkt AP2_Stufe1: vor.s1.T = 205.0593[N*m], vor.s1.n = 25[1/s],"),
        "{text}"
    );
    assert_eq!(ergebnis.umgeschrieben.len(), 9);
    let nachher = modell(&ergebnis.quelltext);
    assert_eq!(antwort(&nachher, "AP2_Stufe1", "vor.s1.sigH1"), pressung);
    assert_eq!(antwort(&nachher, "AP2_Stufe1", "n2"), drehzahl);

    // Danach s2 auflösen: der Inhalt der Stufe steht auf der Ebene, übergebene Größen
    // sind eingesetzt, der Baustein Stufe bleibt in Verwendung.
    let aufgeloest = ergebnis.quelltext.loese_auf(None, "s2").unwrap();
    assert!(!aufgeloest.baustein_ohne_verwendung);
    let text = aufgeloest.quelltext.schreibe();
    assert!(!text.contains("teil s2"));
    assert!(
        text.contains(
            "\ngroesse T        [N*m]  abzudecken  \"Drehmoment am Ritzel\"\ngroesse z1 "
        ),
        "{text}"
    );
    assert!(
        text.contains("\nblock Geschwindigkeit:       v = d1*pi*n2\n"),
        "{text}"
    );
    assert!(
        text.contains("\nblock Flanke Ritzel:       sigH1 <= sigHzul\n"),
        "{text}"
    );
    let m = modell(&aufgeloest.quelltext);
    assert_eq!(antwort(&m, "AP2_Stufe1", "vor.s1.sigH1"), pressung);
    assert_eq!(m.groesse_id("n"), None);
    assert!(m.groesse_id("sigH1").is_some());
    assert_eq!(m.groessen().len(), nachher.groessen().len());
    assert_eq!(m.bloecke().len(), nachher.bloecke().len());

    // Hin und zurück an der Kette.
    let zurueck = ergebnis.quelltext.loese_auf(None, "vor").unwrap();
    assert!(zurueck.baustein_ohne_verwendung);
    assert_eq!(zurueck.umgeschrieben.len(), 9);
    assert_eq!(gestalt(&modell(&zurueck.quelltext)), gestalt(&vorher));

    // Nur der Block: Die Größen des Teils außerhalb kommen als Anschlüsse über den Pfad.
    let ergebnis = q
        .fasse_zusammen(None, &[(B, "Drehzahl 1-2")], namen("Regel", "regel"))
        .unwrap();
    assert_eq!(
        ergebnis.anschluesse,
        [
            ("s1_n".to_owned(), "s1.n".to_owned()),
            ("s1_u".to_owned(), "s1.u".to_owned()),
            ("n2".to_owned(), "n2".to_owned())
        ]
    );
    let text = ergebnis.quelltext.schreibe();
    assert!(text.contains("baustein Regel\n    anschluss s1_n [1/s] \"Drehzahl des Ritzels\"\n    anschluss s1_u [1] \"Zähnezahlverhältnis\"\n    anschluss n2       [1/s]  \"Drehzahl der Zwischenwelle\"\n    block Drehzahl 1-2: n2 = s1_n/s1_u\nende\n"), "{text}");
    let m = modell(&ergebnis.quelltext);
    assert_eq!(antwort(&m, "AP2_Stufe1", "n2"), drehzahl);
    let zurueck = ergebnis.quelltext.loese_auf(None, "regel").unwrap();
    assert!(
        zurueck
            .quelltext
            .schreibe()
            .contains("\nblock Drehzahl 1-2: n2 = s1.n/s1.u\n")
    );
    assert_eq!(gestalt(&modell(&zurueck.quelltext)), gestalt(&vorher));
}

#[test]
fn ebene_im_baustein_lage_und_namensvorsatz() {
    // Zusammenfassen in einem Baustein: der neue steht davor; die Lage wandert mit.
    let text = "# Kopf\n\nbaustein Feder\n    anschluss F [N] \"Kraft\"\n    anschluss s [m] \"Weg\"\n    groesse c [N/m] \"Rate\"\n    groesse G [N/m^5] \"Schubmodul\"\n    groesse d [m] \"Draht\"\n    # Rate aus dem Draht\n    block Rate: c = G*d^4\n    block Kennlinie: F = c*s\n    bild\n        groesse c: 100, 100\n        block Rate: 200, 100\n        groesse d: 300, 200\n        block Kennlinie: 0, 0\n    ende\nende\n\ngroesse F [N] \"Kraft\"\ngroesse s [m] \"Weg\"\ngroesse c [N/m] \"Rate außen\"\nteil f: Feder (F = F, s = s)\nblock Rate: c = F/s\npunkt P: F = 10[N], f.G = 80e9[N/m^5], f.d = 0.002[m]\n\nbild\n    teil f: 500, 500\nende\n";
    let q = Quelltext::lies(text);
    let vorher = modell(&q);
    let weg = antwort(&vorher, "P", "s");
    let menge = [(B, "Rate"), (G, "G"), (G, "d")];
    let ergebnis = q
        .fasse_zusammen(Some("Feder"), &menge, namen("Draht", "draht"))
        .unwrap();
    assert_eq!(
        ergebnis.quelltext.schreibe(),
        "# Kopf\n\nbaustein Draht\n    anschluss c [N/m] \"Rate\"\n    groesse G [N/m^5] \"Schubmodul\"\n    groesse d [m] \"Draht\"\n    # Rate aus dem Draht\n    block Rate: c = G*d^4\n    bild\n        block Rate: 200, 100\n        groesse d: 300, 200\n    ende\nende\n\nbaustein Feder\n    anschluss F [N] \"Kraft\"\n    anschluss s [m] \"Weg\"\n    groesse c [N/m] \"Rate\"\n    teil draht: Draht (c = c)\n    block Kennlinie: F = c*s\n    bild\n        groesse c: 100, 100\n        block Kennlinie: 0, 0\n        teil draht:      250, 150\n    ende\nende\n\ngroesse F [N] \"Kraft\"\ngroesse s [m] \"Weg\"\ngroesse c [N/m] \"Rate außen\"\nteil f: Feder (F = F, s = s)\nblock Rate: c = F/s\npunkt P: F = 10[N], f.draht.G = 80e9[N/m^5], f.draht.d = 0.002[m]\n\nbild\n    teil f: 500, 500\nende\n"
    );
    let nachher = modell(&ergebnis.quelltext);
    assert_eq!(antwort(&nachher, "P", "s"), weg);
    // Zurück im Baustein: Lage wieder an ihrem Ort.
    let zurueck = ergebnis
        .quelltext
        .loese_auf(Some("Feder"), "draht")
        .unwrap();
    assert_eq!(gestalt(&modell(&zurueck.quelltext)), gestalt(&vorher));
    let zurueck_text = zurueck.quelltext.schreibe();
    assert!(
        zurueck_text
            .contains("        block Rate:      200, 100\n        groesse d:       300, 200\n"),
        "{zurueck_text}"
    );
    assert!(!zurueck_text.contains("teil draht"));

    // Auflösen auf der obersten Ebene: `c` und der Block `Rate` sind dort vergeben und
    // bekommen den Vorsatz; Verweise von außen nennen die neuen Namen; Anschlüsse werden
    // Größen; der Inhalt liegt um die Mitte des Teils.
    let aufgeloest = q.loese_auf(None, "f").unwrap();
    assert!(aufgeloest.baustein_ohne_verwendung);
    let neu = aufgeloest.quelltext.schreibe();
    assert!(neu.ends_with("groesse F [N] \"Kraft\"\ngroesse s [m] \"Weg\"\ngroesse c [N/m] \"Rate außen\"\ngroesse f_c [N/m] \"Rate\"\ngroesse G [N/m^5] \"Schubmodul\"\ngroesse d [m] \"Draht\"\n# Rate aus dem Draht\nblock f Rate: f_c = G*d^4\nblock Kennlinie: F = f_c*s\nblock Rate: c = F/s\npunkt P: F = 10[N], G = 80e9[N/m^5], d = 0.002[m]\n\nbild\n    groesse f_c:     450, 500\n    block f Rate:    550, 500\n    groesse d:       650, 600\n    block Kennlinie: 350, 400\nende\n"), "{neu}");
    assert_eq!(
        aufgeloest
            .eingesetzt
            .iter()
            .filter(|(_, alt, neu)| alt != neu)
            .map(|(art, alt, neu)| (*art, alt.as_str(), neu.as_str()))
            .collect::<Vec<_>>(),
        [(G, "c", "f_c"), (B, "Rate", "f Rate")]
    );
    assert_eq!(aufgeloest.umgeschrieben.len(), 2);
    assert_eq!(antwort(&modell(&aufgeloest.quelltext), "P", "s"), weg);

    // Ein Anschluss der Ebene bleibt an ihr, auch wenn er in der Auswahl liegt: der neue
    // Baustein bekommt eine eigene Größe, die übergeben wird.
    let menge = [(B, "Kennlinie"), (G, "F")];
    let mit_anschluss = q
        .fasse_zusammen(Some("Feder"), &menge, namen("Linie", "linie"))
        .unwrap();
    let text = mit_anschluss.quelltext.schreibe();
    assert!(
        text.contains("baustein Feder\n    anschluss F [N] \"Kraft\"\n"),
        "{text}"
    );
    assert!(text.contains("F = F"), "{text}");
    assert_eq!(antwort(&modell(&mit_anschluss.quelltext), "P", "s"), weg);
}

#[test]
fn baustein_aus_genutzter_datei_wird_als_kopie_aufgeloest() {
    let bibliothek: BTreeMap<String, String> =
        [("bibliothek/stufe.wn".to_owned(), STUFE.to_owned())].into();
    let q = Quelltext::lies_mit(MIT_NUTZE, &bibliothek);
    let vorher = modell(&q);
    let pressung = antwort(&vorher, "AP2_Stufe1", "s1.sigH1");
    let aufgeloest = q.loese_auf(None, "s2").unwrap();
    assert!(!aufgeloest.baustein_ohne_verwendung);
    let text = aufgeloest.quelltext.schreibe();
    assert!(
        text.contains("\nblock Geschwindigkeit:       v = d1*pi*n2\n"),
        "{text}"
    );
    assert!(text.contains("nutze \"bibliothek/stufe.wn\""));
    let m = modell(&aufgeloest.quelltext);
    assert_eq!(antwort(&m, "AP2_Stufe1", "s1.sigH1"), pressung);
    assert_eq!(m.groessen().len(), vorher.groessen().len());
    // Ein Baustein einer genutzten Datei ist keine Ebene dieser Datei.
    assert!(matches!(
        q.fasse_zusammen(Some("Stufe"), &[(G, "T")], Umbaunamen::default()),
        Err(Umbaufehler::Befehl(Aenderungsfehler::InAndererDatei { .. }))
    ));
    assert!(matches!(
        q.loese_auf(None, "s9"),
        Err(Umbaufehler::Befehl(
            Aenderungsfehler::UnbekannterName { .. }
        ))
    ));
}

#[test]
fn ablehnungen_nennen_alle_hindernisse() {
    let q = Quelltext::lies(KETTE);
    let hindernisse = |ergebnis: Result<_, Umbaufehler>| match ergebnis {
        Err(Umbaufehler::Verhindert(liste)) => liste,
        anderes => panic!(
            "{:?}",
            anderes.map(|_: wirknetz_kern::quelltext::Zusammengefasst| ())
        ),
    };
    // Leere Menge.
    assert_eq!(
        hindernisse(q.fasse_zusammen(None, &[], Umbaunamen::default())),
        [Umbauhindernis::Leer]
    );
    // Unbekanntes Element und beide Namen vergeben, alle auf einmal mit Stellen.
    let liste =
        hindernisse(q.fasse_zusammen(None, &[(T, "s1"), (G, "gibtsnicht")], namen("Stufe", "s2")));
    assert_eq!(liste.len(), 3, "{liste:?}");
    assert!(
        matches!(&liste[0], Umbauhindernis::Unbekannt { art: Bildart::Groesse, name } if name == "gibtsnicht")
    );
    assert!(
        matches!(&liste[1], Umbauhindernis::NameVergeben { name, stelle } if name == "Stufe" && stelle.zeile == 6)
    );
    assert!(
        matches!(&liste[2], Umbauhindernis::NameVergeben { name, stelle } if name == "s2" && stelle.zeile == 80)
    );
    // Ungültiger Name.
    let liste = hindernisse(q.fasse_zusammen(None, &[(T, "s1")], namen("1x", "block")));
    assert_eq!(liste.len(), 2, "{liste:?}");
    assert!(
        liste
            .iter()
            .all(|h| matches!(h, Umbauhindernis::UngueltigerName { .. }))
    );
    // Die Ebene hat einen eigenen Lesefehler; ein Fehler in einem anderen Baustein stört
    // die oberste Ebene nicht.
    let kaputt = KETTE.replace(
        "block Drehzahl 1-2: n2 = s1.n/s1.u",
        "block Drehzahl 1-2: n2 = s1.n/gibtsnicht",
    );
    let liste = hindernisse(Quelltext::lies(&kaputt).fasse_zusammen(
        None,
        &[(T, "s1")],
        Umbaunamen::default(),
    ));
    assert!(
        matches!(&liste[..], [Umbauhindernis::Lesefehler(f)] if matches!(f.ursache, LeseUrsache::Formel { .. })),
        "{liste:?}"
    );
    // Ein Block außen nennt eine Größe eines Teils der Menge, und der Baustein hätte
    // Anschlüsse: der Zugriff ginge an ihnen vorbei.
    let liste = hindernisse(q.fasse_zusammen(None, &[(T, "s1")], Umbaunamen::default()));
    assert_eq!(liste.len(), 2, "{liste:?}");
    assert!(
        liste
            .iter()
            .all(|h| matches!(h, Umbauhindernis::VerweisInTeil { stelle } if stelle.zeile == 82))
    );
    // Ein Katalog über die Grenze.
    let text = "groesse p [1]\ngroesse x [1]\nkatalog Sorte: p\n    a: 1\n    b: 2\nblock R: x = 2*p\npunkt P: Sorte = a\n";
    let q = Quelltext::lies(text);
    assert!(q.modell().fehler.is_empty(), "{:?}", q.modell().fehler);
    let liste =
        hindernisse(q.fasse_zusammen(None, &[(Bildart::Katalog, "Sorte")], Umbaunamen::default()));
    assert!(
        matches!(&liste[..], [Umbauhindernis::KatalogUeberGrenze { name, stelle }] if name == "Sorte" && stelle.zeile == 7),
        "{liste:?}"
    );
}

/// Die Kette aus `ringe` Ringen.
fn kette_als_text(ringe: usize) -> String {
    let mut text = String::from("groesse x0 [1]\n");
    for i in 1..=ringe {
        let p = i - 1;
        writeln!(text, "groesse x{i} [1]\ngroesse y{i} [1]\ngroesse z{i} [1]").unwrap();
        writeln!(text, "block R{i}a: y{i}*z{i} = 2*x{p}").unwrap();
        writeln!(text, "block R{i}b: z{i} = y{i} + x{i}").unwrap();
        writeln!(text, "block R{i}c: 2*x{i}*y{i} = z{i}").unwrap();
    }
    text
}

#[test]
fn zeit_an_der_grossen_kette() {
    let text = kette_als_text(33_334);
    let t = Instant::now();
    lies_modell(&text).unwrap();
    let lesen = t.elapsed();
    let q = Quelltext::lies(&text);
    // Zehn Elemente: zwei Ringe ohne ihre Übergänge.
    let menge = [
        (G, "y20000"),
        (G, "z20000"),
        (B, "R20000a"),
        (B, "R20000b"),
        (B, "R20000c"),
        (G, "y20001"),
        (G, "z20001"),
        (B, "R20001a"),
        (B, "R20001b"),
        (B, "R20001c"),
    ];
    let t = Instant::now();
    let ergebnis = q
        .fasse_zusammen(None, &menge, Umbaunamen::default())
        .unwrap();
    let zusammen = t.elapsed();
    let mut anschluesse: Vec<&str> = ergebnis
        .anschluesse
        .iter()
        .map(|(i, _)| i.as_str())
        .collect();
    anschluesse.sort_unstable();
    assert_eq!(anschluesse, ["x19999", "x20000", "x20001"]);
    let t = Instant::now();
    let zurueck = ergebnis.quelltext.loese_auf(None, "gruppe").unwrap();
    let aufloesen = t.elapsed();
    assert_eq!(zurueck.eingesetzt.len(), 10);
    println!(
        "Umbau, 100 000 Blöcke: Lesen {lesen:?}; 10 Elemente zusammenfassen {zusammen:?}, \
         auflösen {aufloesen:?}"
    );
}

#[test]
fn aufloesen_meldet_einen_engeren_bereich() {
    // Der Anschluss im Baustein ist enger begrenzt als die Größe außen: Nach dem Auflösen
    // gilt sein Bereich nicht mehr; der Bericht nennt es, verhindert wird nichts.
    let text = "baustein Feder\n    anschluss F [N] 1..100 \"Kraft\"\n    anschluss s [m] 0.001..0.1 \"Weg\"\n    groesse c [N/m] \"Rate\"\n    block Kennlinie: F = c*s\n    bild\n        groesse c: 0, 0\n        block Kennlinie: 100, 0\n    ende\nende\n\ngroesse F [N] 1..1000 \"Kraft\"\ngroesse s [m] 0.001..0.1 \"Weg\"\nteil f: Feder (F = F, s = s)\n\nbild\n    groesse F: 0, 0\n    groesse s: 100, 0\n    teil f: 50, 100\nende\n";
    let aufgeloest = Quelltext::lies(text).loese_auf(None, "f").unwrap();
    let [verlust] = aufgeloest.bereich_verloren.as_slice() else {
        panic!("{:?}", aufgeloest.bereich_verloren);
    };
    assert_eq!(
        (verlust.innen.as_str(), verlust.aussen.as_str()),
        ("F", "F")
    );
    assert_eq!(
        (
            verlust.bereich_innen.untere(),
            verlust.bereich_innen.obere()
        ),
        (1.0, 100.0)
    );
    assert_eq!(verlust.bereich_aussen.map(|b| b.obere()), Some(1000.0));
    // Der Abschnitt `bild` steht danach in Spalten, alte wie neue Zeilen.
    let neu = aufgeloest.quelltext.schreibe();
    assert!(
        neu.ends_with("bild\n    groesse F:       0, 0\n    groesse s:       100, 0\n    groesse c:       0, 100\n    block Kennlinie: 100, 100\nende\n"),
        "{neu}"
    );
}
