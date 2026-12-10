//! M23 Teil 2: Fragen im Modelltext. Der Abschnitt `frage` wird gelesen, das Modell gibt
//! seine Fragen heraus, und eine gespeicherte Frage antwortet wie dieselbe von Hand
//! gebaute. Was eine Frage nennt, wird beim Umbenennen und Umbauen mitgeführt; was ihr
//! fehlt, ist ein Hinweis und nie ein Lesefehler.
#![expect(
    clippy::unwrap_used,
    clippy::too_many_lines,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Instant;

use wirknetz_kern::bibliothek::KeineQuelle;
use wirknetz_kern::bild::Hinweisursache;
use wirknetz_kern::korrektur::Korrektur;
use wirknetz_kern::quelltext::{Aenderungsfehler, Elementart, Quelltext};
use wirknetz_kern::textstelle::{Stelle, Textort};
use wirknetz_kern::umbenennen::benenne_um;
use wirknetz_kern::verzeichnis::{Auskunft, Bedeutung, Ziel as Namensziel};
use wirknetz_kern::vorschlag::{Vorschlaege, Vorschlagsort};
use wirknetz_kern::{
    Belegung, BestesFrage, Frage, Frageentwurf, Fragehindernis, Frageinhalt, FragenFehler,
    GroesseId, Lastfall, LeseUrsache, Mehrstart, Modell, Ort, Struktur, Suchbereich, Variiert,
    Ziel, Zielrichtung, lies_modell, lies_modell_alles,
};

/// Name, bekannte Werte, gesuchte Größen und Nachweise einer Frage.
type Fall<'a> = (&'a str, &'a [(&'a str, f64)], &'a [&'a str], &'a [&'a str]);

const KRAN: &str = include_str!("../../modelle/kran_katalog.wn");
const MESSGERAET: &str = include_str!("../../modelle/messgeraet_nachweise.wn");

fn id(m: &Modell, name: &str) -> GroesseId {
    m.groesse_id(name).unwrap()
}

/// Das Stück des Texts an einer Stelle.
fn stueck(text: &str, stelle: Stelle) -> String {
    text.lines()
        .nth(stelle.zeile - 1)
        .unwrap()
        .chars()
        .skip(stelle.spalte - 1)
        .take(stelle.laenge)
        .collect()
}

/// Das Modell eines Quelltexts ohne Fehler.
fn modell(q: &Quelltext) -> Modell {
    let gelesen = q.modell();
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    gelesen.modell.unwrap()
}

/// Die Werte der gesuchten Größen einer gewöhnlichen Frage, in der Reihenfolge `gesucht`.
fn antwort(m: &Modell, frage: &Frage, start: &Belegung, gesucht: &[&str]) -> Vec<u64> {
    let struktur = Struktur::neu(m);
    let geprueft = struktur.pruefe(frage).unwrap();
    let loesung = Ort::neu(&geprueft, start).unwrap().loese().unwrap();
    gesucht
        .iter()
        .map(|g| loesung.wert(id(m, g)).unwrap().to_bits())
        .collect()
}

/// Die Vorschläge am Ende der Zeile, die mit `anfang` beginnt.
fn vorschlaege(text: &str, anfang: &str) -> Vorschlaege {
    let (nummer, zeile) = text
        .lines()
        .enumerate()
        .find(|(_, z)| *z == anfang)
        .unwrap();
    Quelltext::lies(text).verzeichnis().vorschlaege(
        Textort {
            zeile: nummer + 1,
            spalte: zeile.chars().count() + 1,
        },
        &KeineQuelle,
    )
}

fn texte(v: &Vorschlaege) -> Vec<&str> {
    v.liste.iter().map(|k| k.text.as_str()).collect()
}

/// Abnahme: Jede gespeicherte Frage des Messgeräts antwortet bitgleich wie dieselbe Frage
/// von Hand; ihr Text ist der des Entwurfs, und der Formatierer lässt ihn stehen.
#[test]
fn messgeraet_fragen_antworten_wie_von_hand() {
    let q = Quelltext::lies(MESSGERAET);
    let m = modell(&q);
    let namen: Vec<&str> = m
        .fragen()
        .iter()
        .map(wirknetz_kern::GespeicherteFrage::name)
        .collect();
    assert_eq!(namen, ["Analyse", "Auslegung", "Betrieb", "Toleranz"]);
    assert_eq!(
        m.frage("Auslegung").unwrap().beschreibung(),
        Some("Rücken für Seilkraft, Dehnung und Nichtlinearität auslegen")
    );
    let punkt = m.punkt("Bezug").unwrap();
    let faelle: [Fall<'_>; 3] = [
        (
            "Analyse",
            &[
                ("S", 50e3),
                ("L", 0.2),
                ("c", 0.01),
                ("b", 0.076),
                ("h", 0.0133),
                ("E", 210e9),
                ("rho", 7850.0),
            ],
            &["eps", "N", "m"],
            &[],
        ),
        (
            "Auslegung",
            &[
                ("S", 50e3),
                ("L", 0.2),
                ("c", 0.01),
                ("E", 210e9),
                ("rho", 7850.0),
                ("eps", 1e-3),
                ("N", 0.05),
                ("sig_zul", 250e6),
                ("b_min", 0.030),
            ],
            &["b", "h", "m"],
            &["Spannungsnachweis", "Mindestbreite"],
        ),
        (
            "Betrieb",
            &[
                ("L", 0.2),
                ("c", 0.01),
                ("b", 0.076),
                ("h", 0.0133),
                ("E", 210e9),
                ("eps", 0.8e-3),
            ],
            &["S"],
            &[],
        ),
    ];
    for (name, bekannt, gesucht, nachweise) in faelle {
        let gespeichert = m.frage(name).unwrap();
        assert!(gespeichert.ist_stellbar(), "{name}");
        let stellung = gespeichert.stellung().unwrap();
        // Von Hand: Namen, Werte, Nachweise und Startpunkt wie im Text.
        let bekannte: Vec<&str> = bekannt.iter().map(|(n, _)| *n).collect();
        let von_hand = Frage::aus_namen(&m, &bekannte, gesucht)
            .unwrap()
            .mit_nachweisen_aus_namen(&m, nachweise)
            .unwrap()
            .mit_bezug(punkt);
        let mut start = Belegung::aus_punkt(punkt);
        for (n, wert) in bekannt {
            start.setze(id(&m, n), *wert);
        }
        assert_eq!(
            antwort(&m, stellung.frage(), stellung.belegung(), gesucht),
            antwort(&m, &von_hand, &start, gesucht),
            "{name}"
        );
        assert!(stellung.ziel().is_none());
        // Text: Entwurf und Formatierer geben, was dasteht.
        let platz = q.finde(Elementart::Frage, name, None).unwrap();
        let text = q.stueck(platz).unwrap().text();
        assert_eq!(q.frage_entwurf(name).unwrap().text("\n"), text);
        assert_eq!(q.formatiert_stueck(platz).unwrap().text, text);
    }
    // Die Einträge tragen aufgelöste Kennungen und ihre Stellen im Text.
    let analyse = m.frage("Analyse").unwrap();
    assert_eq!(stueck(MESSGERAET, analyse.stelle().name), "Analyse");
    let bekannt: Vec<(String, String)> = analyse
        .eintraege()
        .iter()
        .filter_map(|e| match e.inhalt {
            Frageinhalt::Bekannt { groesse, .. } => Some((
                m.groesse(groesse).unwrap().name().to_owned(),
                stueck(MESSGERAET, e.wert.unwrap()),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(bekannt[0], ("S".to_owned(), "50e3[N]".to_owned()));
    assert_eq!(bekannt.len(), 7);
    assert!(analyse.eintraege().iter().any(|e| {
        matches!(e.inhalt, Frageinhalt::Start(0)) && stueck(MESSGERAET, e.name) == "Bezug"
    }));
}

/// Abnahme: Die Frage des Krans mit Wahl, Ziel, Optimieren und Lastfall sucht wie von Hand.
#[test]
fn kran_frage_sucht_wie_von_hand() {
    let m = lies_modell(KRAN).unwrap();
    let struktur = Struktur::neu(&m);
    let gespeichert = m.frage("Kosten").unwrap();
    let stellung = gespeichert.stellung().unwrap();
    let geprueft = struktur.pruefe(stellung.frage()).unwrap();
    let aus_text = Mehrstart::neu(&stellung.bestes(&geprueft).unwrap().unwrap())
        .unwrap()
        .loese()
        .unwrap();

    let punkt = m.punkt("Beispielkran").unwrap();
    let werte = [
        ("Q", 10000.0),
        ("L", 22.0),
        ("HK", 1.0),
        ("v_h", 0.13),
        ("H_max", 2.0),
        ("R_zul", 80000.0),
        ("h", 1.0),
        ("b", 0.5),
        ("t_w", 0.005_757_585_914_120_929),
        ("t_f", 0.005_864_510_794_860_668_5),
        ("a", 2.0),
        ("n_R", 2.0),
        ("D_R", 0.4),
    ];
    let bekannte: Vec<&str> = werte.iter().map(|(n, _)| *n).collect();
    let frage = Frage::aus_namen(&m, &bekannte, &["K", "eta_R"])
        .unwrap()
        .mit_nachweisen_aus_namen(&m, &["Radlast zulaessig"])
        .unwrap()
        .mit_bezug(punkt);
    let mut start = Belegung::aus_punkt(punkt);
    for (n, wert) in werte {
        start.setze(id(&m, n), wert);
    }
    start.waehle(m.auswahl_id("Werkstoff").unwrap(), 1);
    let von_hand = struktur.pruefe(&frage).unwrap();
    let frei = [("h", 0.8, 1.5), ("b", 0.3, 0.8)].map(|(n, von, bis)| Variiert {
        groesse: id(&m, n),
        suchbereich: Some(Suchbereich::neu(von, bis).unwrap()),
    });
    let ziel = Ziel {
        groesse: id(&m, "K"),
        richtung: Zielrichtung::Kleinstes,
    };
    let bestes = BestesFrage::neu(&von_hand, ziel, &frei, start)
        .unwrap()
        .mit_lastfaellen(vec![
            Lastfall::neu("Arbeitspunkt", Vec::new()),
            Lastfall::neu("schwer", vec![(id(&m, "Q"), 12500.0)]),
        ])
        .unwrap();
    let erwartet = Mehrstart::neu(&bestes).unwrap().loese().unwrap();
    assert_eq!(aus_text, erwartet);
    assert_eq!(stellung.ziel(), Some(ziel));
    assert_eq!(stellung.lastfaelle().len(), 1);
    assert!(aus_text.bestes.ort().ziel() < 3565.0);
}

/// Abnahme: Ein Block, den eine Frage als Nachweis nennt, wird entfernt. Das Modell bleibt
/// heil, die Frage ist nicht stellbar, der Hinweis steht am Namen, und zu einem Tippfehler
/// gibt es den ähnlichen Namen.
#[test]
fn entfernter_nachweis_ist_ein_hinweis_an_der_frage() {
    let mut q = Quelltext::lies(MESSGERAET);
    let platz = q.finde(Elementart::Block, "Mindestbreite", None).unwrap();
    q.entferne(platz).unwrap();
    let text = q.schreibe();
    let mut gelesen = q.modell();
    gelesen.hinweise.retain(|h| !h.ursache.ist_bauhinweis());
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let m = gelesen.modell.unwrap();
    assert_eq!(m.fragen().len(), 4);
    assert!(m.frage("Analyse").unwrap().ist_stellbar());
    let auslegung = m.frage("Auslegung").unwrap();
    assert!(!auslegung.ist_stellbar() && auslegung.stellung().is_none());
    assert_eq!(gelesen.hinweise.len(), 1);
    let hinweis = &gelesen.hinweise[0];
    assert_eq!(auslegung.hindernisse(), std::slice::from_ref(hinweis));
    assert_eq!(stueck(&text, hinweis.stelle), "Mindestbreite");
    assert!(
        text.lines()
            .nth(hinweis.stelle.zeile - 1)
            .unwrap()
            .trim_start()
            .starts_with("nachweise")
    );
    assert_eq!(
        hinweis.ursache,
        Hinweisursache::Frage {
            frage: "Auslegung".to_owned(),
            hindernis: Fragehindernis::UnbekannterNachweis {
                name: "Mindestbreite".to_owned()
            }
        }
    );
    // Die übrigen Einträge der Frage sind weiter da.
    assert!(
        auslegung
            .eintraege()
            .iter()
            .any(|e| matches!(e.inhalt, Frageinhalt::Nachweis(_)))
    );

    // Tippfehler in Nachweis, Größe und Punkt: je ein Hinweis mit dem ähnlichen Namen.
    let vertippt = MESSGERAET
        .replace(
            "nachweise Spannungsnachweis, Mindestbreite",
            "nachweise Spannungsnachweis, Mindesbreite",
        )
        .replace("gesucht eps, N, m", "gesucht epss, N, m")
        .replace(
            "gesucht S\n    start   Bezug",
            "gesucht S\n    start   Bezugg",
        );
    let q = Quelltext::lies(&vertippt);
    let mut gelesen = q.modell();
    gelesen.hinweise.retain(|h| !h.ursache.ist_bauhinweis());
    assert!(gelesen.fehler.is_empty());
    let v = q.verzeichnis();
    let ersatz: Vec<(String, Vec<String>)> = gelesen
        .hinweise
        .iter()
        .map(|h| {
            let neu = v
                .korrekturen_zu_hinweis(h, &KeineQuelle)
                .into_iter()
                .map(|k| match k {
                    Korrektur::Ersetze { stelle, text, .. } => {
                        assert_eq!(stelle, h.stelle);
                        text
                    }
                    Korrektur::ErsetzeAlle { .. } | Korrektur::Anlegen { .. } => {
                        panic!("nichts anzulegen")
                    }
                })
                .collect();
            (stueck(&vertippt, h.stelle), neu)
        })
        .collect();
    assert_eq!(
        ersatz,
        [
            ("epss".to_owned(), vec!["eps".to_owned()]),
            ("Mindesbreite".to_owned(), vec!["Mindestbreite".to_owned()]),
            ("Bezugg".to_owned(), vec!["Bezug".to_owned()]),
        ]
    );
}

const TRAEGER: &str = "\
baustein Traeger
    anschluss F     [N]   \"Last\"
    anschluss sig   [Pa]  \"Spannung\"
    groesse   W     [m^3] \"Widerstandsmoment\"
    groesse   l     [m]   \"Länge\"
    block Spannung: sig = F*l/(4*W)
ende
";

const HALLE: &str = "\
nutze \"traeger.wn\"

groesse Last [N]  \"Last\"
groesse sig  [Pa] \"Spannung\"
groesse zul  [Pa] \"Zulässige Spannung\"

teil t: Traeger (F = Last, sig = sig)

block Festigkeit: sig <= zul

punkt Anfang: Last = 1e3[N], t.W = 1e-5[m^3], t.l = 2[m], zul = 200e6[Pa]

frage Nachrechnen \"Spannung für die Last\"
    bekannt   Last = 2e3[N], t.W = 1e-5[m^3], t.l = 2[m], zul = 200e6[Pa]
    gesucht   sig
    nachweise Festigkeit
    start     Anfang
ende
";

/// Abnahme: Umbenennen über zwei Dateien schreibt die Frage mit um; die Frage selbst, ihr
/// Nachweis und ihr Startpunkt heißen über dieselben Wege neu.
#[test]
fn umbenennen_fuehrt_die_frage_mit() {
    let dateien: BTreeMap<String, String> = [("traeger.wn", TRAEGER), ("halle.wn", HALLE)]
        .map(|(p, t)| (p.to_owned(), t.to_owned()))
        .into();
    let lies = |dateien: &BTreeMap<String, String>| {
        let q = Quelltext::lies_in("halle.wn", &dateien["halle.wn"], dateien);
        let mut gelesen = q.modell();
        gelesen.hinweise.retain(|h| !h.ursache.ist_bauhinweis());
        assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
        assert!(gelesen.hinweise.is_empty(), "{:?}", gelesen.hinweise);
        (q, gelesen.modell.unwrap())
    };
    let (q, m) = lies(&dateien);
    assert!(m.frage("Nachrechnen").unwrap().ist_stellbar());
    // Die Auskunft am Namen in der Frage nennt die Größe im Baustein der anderen Datei.
    let zeile = HALLE.lines().position(|z| z.contains("bekannt")).unwrap() + 1;
    let spalte = HALLE.lines().nth(zeile - 1).unwrap().find("t.W").unwrap() + 3;
    let Auskunft::Name(auskunft) = q.verzeichnis().auskunft(Textort { zeile, spalte }) else {
        panic!("kein Name");
    };
    assert!(matches!(auskunft.bedeutung, Bedeutung::Groesse(Some(_))));
    assert_eq!(auskunft.verwendungen.len(), 2);

    // Die Größe im Baustein: beide Dateien ändern sich, die Frage nennt den neuen Namen.
    let umbenannt = benenne_um(&dateien, &auskunft.ziel, "W_y").unwrap();
    let pfade: Vec<&str> = umbenannt.dateien.iter().map(|d| d.pfad.as_str()).collect();
    assert_eq!(pfade, ["halle.wn", "traeger.wn"]);
    let mut neu = dateien.clone();
    for datei in umbenannt.dateien {
        neu.insert(datei.pfad, datei.text);
    }
    assert!(
        neu["halle.wn"].contains("    bekannt   Last = 2e3[N], t.W_y = 1e-5[m^3], t.l = 2[m], zul")
    );
    assert!(neu["traeger.wn"].contains("sig = F*l/(4*W_y)"));
    let (q, m) = lies(&neu);
    let frage = m.frage("Nachrechnen").unwrap();
    let stellung = frage.stellung().unwrap();
    let sig = antwort(&m, stellung.frage(), stellung.belegung(), &["sig"]);
    assert!((f64::from_bits(sig[0]) / 1e8 - 1.0).abs() < 1e-9);

    // Größe der Ebene, Nachweis, Punkt und die Frage selbst, jede über das Verzeichnis.
    let v = q.verzeichnis();
    let ziel_an = |text: &str, wort: &str, nach: &str| {
        let (zeile, inhalt) = text
            .lines()
            .enumerate()
            .find(|(_, z)| z.contains(nach))
            .unwrap();
        let spalte = inhalt.find(wort).unwrap() + 1;
        match v.auskunft(Textort {
            zeile: zeile + 1,
            spalte,
        }) {
            Auskunft::Name(a) => a.ziel,
            anders => panic!("{anders:?}"),
        }
    };
    let halle = neu["halle.wn"].clone();
    let frage_ziel = ziel_an(&halle, "Nachrechnen", "frage ");
    assert_eq!(
        frage_ziel,
        Namensziel::Frage {
            datei: "halle.wn".to_owned(),
            name: "Nachrechnen".to_owned()
        }
    );
    let mut text = halle;
    for (ziel, name) in [
        (ziel_an(&text, "Last", "    bekannt"), "Kraft"),
        (
            ziel_an(&text, "Festigkeit", "    nachweise"),
            "Spannung zulaessig",
        ),
        (ziel_an(&text, "Anfang", "    start"), "Beginn"),
        (frage_ziel, "Pruefen"),
    ] {
        let mut stand = neu.clone();
        stand.insert("halle.wn".to_owned(), text.clone());
        let umbenannt = benenne_um(&stand, &ziel, name).unwrap();
        assert_eq!(umbenannt.dateien.len(), 1);
        text.clone_from(&umbenannt.dateien[0].text);
    }
    assert!(
        text.ends_with(
            "frage Pruefen \"Spannung für die Last\"\n    \
             bekannt   Kraft = 2e3[N], t.W_y = 1e-5[m^3], t.l = 2[m], zul = 200e6[Pa]\n    \
             gesucht   sig\n    \
             nachweise Spannung zulaessig\n    \
             start     Beginn\nende\n"
        ),
        "{text}"
    );
    neu.insert("halle.wn".to_owned(), text);
    let (mut q, m) = lies(&neu);
    assert!(m.frage("Pruefen").unwrap().ist_stellbar());
    // Der Name einer anderen Frage ist vergeben; ein freier Name zählt weiter.
    assert_eq!(
        q.freier_name(None, Elementart::Frage, "Pruefen").as_deref(),
        Some("Pruefen2")
    );
    // Auch in der Formel eines eigenen Blocks der Frage und unter `faelle` zieht der Name mit.
    let mit_block = neu["halle.wn"].replace(
        "    start     Beginn\n",
        "    start     Beginn\n    groesse   k [1]\n    block     Reserve: k = zul/sig\n    \
         faelle    Stufe:\n        wenn Kraft < 1: k = zul\n        sonst:          k = 2*zul\n",
    );
    let mut stand = neu.clone();
    stand.insert("halle.wn".to_owned(), mit_block);
    let zul = Namensziel::Groesse {
        bereich: wirknetz_kern::verzeichnis::Sichtbereich {
            datei: "halle.wn".to_owned(),
            baustein: None,
        },
        name: "zul".to_owned(),
    };
    let umbenannt = benenne_um(&stand, &zul, "grenze").unwrap();
    let text = &umbenannt.dateien[0].text;
    assert!(
        text.contains("    block     Reserve: k = grenze/sig\n")
            && text.contains("        wenn Kraft < 1: k = grenze\n")
            && text.contains("        sonst:          k = 2*grenze\n"),
        "{text}"
    );
    // Umbenennen in der einen Datei (der ältere Weg) führt die Frage ebenso mit.
    q.benenne_um(
        wirknetz_kern::quelltext::Umbenennung::Groesse(None),
        "zul",
        "sig_zul",
    )
    .unwrap();
    assert!(
        q.schreibe()
            .contains("t.l = 2[m], sig_zul = 200e6[Pa]\n    gesucht")
    );
    // Entfernen über den bestehenden Weg, mit dem Kommentar darüber.
    let platz = q.finde(Elementart::Frage, "Pruefen", None).unwrap();
    q.entferne(platz).unwrap();
    assert!(modell(&q).fragen().is_empty());
    assert!(!q.schreibe().contains("frage"));
}

/// Zusammenfassen und Auflösen behandeln, was eine Frage nennt, wie in einem Punkt: Die
/// Frage nennt die gewanderte Größe über das Teil und bleibt stellbar; nach dem Auflösen
/// steht wieder der alte Name da.
#[test]
fn umbau_fuehrt_die_frage_mit() {
    let q = Quelltext::lies(MESSGERAET);
    let menge = [
        (wirknetz_kern::bild::Bildart::Groesse, "rho"),
        (wirknetz_kern::bild::Bildart::Groesse, "m"),
        (wirknetz_kern::bild::Bildart::Block, "Masse Ruecken"),
    ];
    let namen = wirknetz_kern::quelltext::Umbaunamen {
        baustein: Some("Masse"),
        teil: Some("masse"),
    };
    let zusammen = q.fasse_zusammen(None, &menge, namen).unwrap();
    let text = zusammen.quelltext.schreibe();
    assert!(
        text.contains(
            "E = 210e9[Pa]\n    bekannt masse.rho = 7850[kg/m^3]\n    gesucht eps, N, masse.m\n"
        ),
        "{text}"
    );
    let mut gelesen = zusammen.quelltext.modell();
    gelesen.hinweise.retain(|h| !h.ursache.ist_bauhinweis());
    assert!(gelesen.fehler.is_empty() && gelesen.hinweise.is_empty());
    let m = gelesen.modell.unwrap();
    let vorher = modell(&q);
    for (neu, alt) in m.fragen().iter().zip(vorher.fragen()) {
        assert!(neu.ist_stellbar(), "{}", neu.name());
        assert_eq!(neu.eintraege().len(), alt.eintraege().len());
    }
    // Ein Nachweis der Menge: Die Frage nennt ihn danach über das Teil, ohne Hinweis.
    let menge = [
        (wirknetz_kern::bild::Bildart::Groesse, "b_min"),
        (wirknetz_kern::bild::Bildart::Block, "Mindestbreite"),
    ];
    let namen = wirknetz_kern::quelltext::Umbaunamen {
        baustein: Some("Breite"),
        teil: Some("br"),
    };
    let mit_nachweis = q.fasse_zusammen(None, &menge, namen).unwrap();
    let text = mit_nachweis.quelltext.schreibe();
    assert!(
        text.contains("    bekannt   sig_zul = 250e6[Pa], br.b_min = 0.030[m]\n")
            && text.contains("    nachweise Spannungsnachweis, br.Mindestbreite\n"),
        "{text}"
    );
    // Die Vorschläge hinter `nachweise` nennen auch den Nachweis im Teil.
    let offen = text.replace(
        "    nachweise Spannungsnachweis, br.Mindestbreite\n",
        "    nachweise \n",
    );
    let v = vorschlaege(&offen, "    nachweise ");
    assert_eq!(v.ort, Vorschlagsort::Nachweise);
    assert!(
        texte(&v).contains(&"br.Mindestbreite") && texte(&v).contains(&"Spannungsnachweis"),
        "{:?}",
        texte(&v)
    );
    let mut gelesen = mit_nachweis.quelltext.modell();
    gelesen.hinweise.retain(|h| !h.ursache.ist_bauhinweis());
    assert!(gelesen.fehler.is_empty() && gelesen.hinweise.is_empty());
    assert!(
        gelesen
            .modell
            .unwrap()
            .frage("Auslegung")
            .unwrap()
            .ist_stellbar()
    );
    let text = mit_nachweis
        .quelltext
        .loese_auf(None, "br")
        .unwrap()
        .quelltext
        .schreibe();
    assert!(
        text.contains("    bekannt   sig_zul = 250e6[Pa], b_min = 0.030[m]\n")
            && text.contains("    nachweise Spannungsnachweis, Mindestbreite\n"),
        "{text}"
    );
    let zurueck = zusammen.quelltext.loese_auf(None, "masse").unwrap();
    let text = zurueck.quelltext.schreibe();
    assert!(
        text.contains("E = 210e9[Pa]\n    bekannt rho = 7850[kg/m^3]\n    gesucht eps, N, m\n"),
        "{text}"
    );
    assert!(
        modell(&zurueck.quelltext)
            .fragen()
            .iter()
            .all(wirknetz_kern::GespeicherteFrage::ist_stellbar)
    );
}

/// Frage setzen: Eine neue Frage kommt hinter den letzten Punkt, eine vorhandene wird
/// ersetzt und behält den Kommentar über ihrer Kopfzeile; der Entwurf liest sich zurück.
#[test]
fn frage_setzen_und_zuruecklesen() {
    let (ohne, _) = MESSGERAET.split_once("\n\n# Gespeicherte Fragen").unwrap();
    let ohne = format!("{ohne}\n");
    let mut q = Quelltext::lies(&ohne);
    let paare = |liste: &[(&str, &str)]| -> Vec<(String, String)> {
        liste
            .iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect()
    };
    let mut entwurf = Frageentwurf {
        name: "Leicht".to_owned(),
        beschreibung: Some("Leichtesten Rücken finden".to_owned()),
        bekannt: paare(&[
            ("S", "50e3"),
            ("L", "0.2"),
            ("c", "0.01"),
            ("E", "210e9"),
            ("rho", "7850"),
            ("h", "0.0133"),
            ("sig_zul", "250e6"),
            ("b_min", "0.030"),
        ]),
        gesucht: vec!["m".to_owned(), "vol".to_owned(), "eps".to_owned()],
        nachweise: vec!["Spannungsnachweis".to_owned(), "Schlank".to_owned()],
        start: Some("Bezug".to_owned()),
        zusatzgroessen: vec!["vol [m^3] 1e-9..1 \"Bauvolumen\"".to_owned()],
        zusatzbloecke: vec![
            "Volumen: vol=b*h*L".to_owned(),
            "Schlank: h<=0.5*b".to_owned(),
        ],
        ziel: Some(("m".to_owned(), Zielrichtung::Kleinstes)),
        optimiert: vec![("b".to_owned(), Some(("0.03".to_owned(), "0.1".to_owned())))],
        lastfaelle: vec![("schwer".to_owned(), paare(&[("S", "60e3")]))],
        ..Frageentwurf::default()
    };
    let platz = q.setze_frage(&entwurf).unwrap();
    let erwartet = "\
frage Leicht \"Leichtesten Rücken finden\"
    bekannt   S = 50e3[N], L = 0.2[m], c = 0.01[m], E = 210e9[Pa], rho = 7850[kg/m^3], h = 0.0133[m]
    bekannt   sig_zul = 250e6[Pa], b_min = 0.030[m]
    gesucht   m, vol, eps
    nachweise Spannungsnachweis, Schlank
    start     Bezug
    groesse   vol [m^3] 1e-9..1 \"Bauvolumen\"
    block     Volumen: vol = b*h*L
    block     Schlank: h <= 0.5*b
    ziel      m kleinstes
    optimiere b 0.03..0.1[m]
    lastfall  schwer: S = 60e3[N]
ende
";
    assert_eq!(q.schreibe(), format!("{ohne}\n{erwartet}"));
    assert_eq!(q.stueck(platz).unwrap().text(), erwartet);
    assert_eq!(q.formatiert_stueck(platz).unwrap().text, erwartet);
    let m = modell(&q);
    let frage = m.frage("Leicht").unwrap();
    assert!(frage.ist_stellbar(), "{:?}", frage.hindernisse());
    let stellung = frage.stellung().unwrap();
    // `b` wird optimiert und hat keinen Wert: Es startet nur aus dem Raster.
    assert_eq!(stellung.variiert().len(), 1);
    assert_eq!(stellung.belegung().wert(id(&m, "b")), Some(0.076));
    let struktur = Struktur::neu(&m);
    let geprueft = struktur.pruefe(stellung.frage()).unwrap();
    let bestes = Mehrstart::neu(&stellung.bestes(&geprueft).unwrap().unwrap())
        .unwrap()
        .loese()
        .unwrap();
    assert!(matches!(bestes.bestes, wirknetz_kern::Bestes::Gefunden(_)));
    assert!(bestes.bestes.ort().ziel() < 2.0);

    // Der Entwurf aus dem Text ist der gesetzte, in der Schreibweise des Formatierers.
    let gelesen = q.frage_entwurf("Leicht").unwrap();
    entwurf.zusatzbloecke = vec![
        "Volumen: vol = b*h*L".to_owned(),
        "Schlank: h <= 0.5*b".to_owned(),
    ];
    // Die Werte tragen danach die Einheit ihrer Größe.
    entwurf.bekannt = paare(&[
        ("S", "50e3[N]"),
        ("L", "0.2[m]"),
        ("c", "0.01[m]"),
        ("E", "210e9[Pa]"),
        ("rho", "7850[kg/m^3]"),
        ("h", "0.0133[m]"),
        ("sig_zul", "250e6[Pa]"),
        ("b_min", "0.030[m]"),
    ]);
    entwurf.optimiert = vec![(
        "b".to_owned(),
        Some(("0.03".to_owned(), "0.1[m]".to_owned())),
    )];
    entwurf.lastfaelle = vec![("schwer".to_owned(), paare(&[("S", "60e3[N]")]))];
    assert_eq!(gelesen, entwurf);

    // Ersetzen: der Kommentar über der Kopfzeile bleibt, eine zweite Frage kommt dahinter.
    let mit_kommentar = q
        .schreibe()
        .replace("frage Leicht", "# Vom Versuch 3\nfrage Leicht");
    let mut q = Quelltext::lies(&mit_kommentar);
    let zweite = Frageentwurf {
        name: "Dehnung".to_owned(),
        gesucht: vec!["eps".to_owned()],
        zusatzbloecke: vec![
            "faelle Zustellung:\n wenn S<60e3: c=0.05*L\nsonst:   c=0.04*L".to_owned(),
        ],
        bekannt: paare(&[("S", "50e3"), ("L", "0.2"), ("b", "0.076")]),
        ..Frageentwurf::default()
    };
    q.setze_frage(&zweite).unwrap();
    entwurf.beschreibung = None;
    entwurf.lastfaelle.clear();
    let platz = q.setze_frage(&entwurf).unwrap();
    let text = q.schreibe();
    assert!(
        text.contains("# Vom Versuch 3\nfrage Leicht\n    bekannt"),
        "{text}"
    );
    assert!(!text.contains("lastfall"));
    assert!(
        text.ends_with(
            "ende\n\nfrage Dehnung\n    bekannt S = 50e3[N], L = 0.2[m], b = 0.076[m]\n    \
             gesucht eps\n    faelle  Zustellung:\n        wenn S < 60e3: c = 0.05*L\n        \
             sonst:         c = 0.04*L\nende\n"
        ),
        "{text}"
    );
    assert_eq!(q.finde(Elementart::Frage, "Leicht", None), Some(platz));
    assert_eq!(q.frage_entwurf("Dehnung").unwrap().text("\n"), {
        let platz = q.finde(Elementart::Frage, "Dehnung", None).unwrap();
        q.stueck(platz).unwrap().text().to_owned()
    });
    assert_eq!(q.formatiert().text.matches("frage ").count(), 2);

    // Schreibfehler verhindern das Setzen, der Quelltext bleibt; Inhaltliches nicht.
    let vorher = q.clone();
    let mut kaputt = zweite.clone();
    kaputt.bekannt.push(("h".to_owned(), "viel".to_owned()));
    assert!(matches!(
        q.setze_frage(&kaputt),
        Err(Aenderungsfehler::Lesen(f))
            if matches!(f.ursache, LeseUrsache::Frage(FragenFehler::KeineZahl { .. }))
    ));
    kaputt.bekannt.pop();
    kaputt.name = "zwei worte".to_owned();
    assert!(matches!(
        q.setze_frage(&kaputt),
        Err(Aenderungsfehler::Lesen(_))
    ));
    kaputt.name = "Dehnung".to_owned();
    kaputt.gesucht.push("eps\nende".to_owned());
    assert!(matches!(
        q.setze_frage(&kaputt),
        Err(Aenderungsfehler::Zeilenumbruch { .. })
    ));
    assert_eq!(q, vorher);
    let mut unstellbar = zweite;
    unstellbar.gesucht.push("S".to_owned());
    q.setze_frage(&unstellbar).unwrap();
    let gelesen = q.modell();
    assert!(gelesen.fehler.is_empty());
    assert!(gelesen.hinweise.iter().any(|h| matches!(
        &h.ursache,
        Hinweisursache::Frage {
            hindernis: Fragehindernis::BekanntUndGesucht { .. },
            ..
        }
    )));
}

/// Schreibfehler im Abschnitt sind Lesefehler an der Frage: Das Modell bleibt lesbar, die
/// Frage fehlt. Eine Frage steht nur auf der obersten Ebene der gelesenen Datei.
#[test]
fn schreibfehler_treffen_nur_die_frage() {
    let fehler_von = |text: &str| -> Vec<(usize, LeseUrsache)> {
        let gelesen = lies_modell_alles(text);
        let m = gelesen.modell.unwrap();
        assert!(m.groesse_id("eps").is_some());
        gelesen
            .fehler
            .into_iter()
            .map(|f| (f.stelle.zeile, f.ursache))
            .collect()
    };
    let zeile = |text: &str, anfang: &str| {
        text.lines()
            .position(|z| z.trim_start().starts_with(anfang))
            .unwrap()
            + 1
    };
    // Ein unbekanntes Wort: der Fehler steht an seiner Zeile, ähnliche Wörter als Korrektur.
    let text = MESSGERAET.replace("    gesucht eps, N, m", "    gesuch eps, N, m");
    let fehler = fehler_von(&text);
    assert_eq!(fehler.len(), 1);
    assert_eq!(fehler[0].0, zeile(&text, "gesuch "));
    assert!(matches!(
        &fehler[0].1,
        LeseUrsache::Frage(FragenFehler::UnbekanntesWort { wort }) if wort == "gesuch"
    ));
    let q = Quelltext::lies(&text);
    let gelesen = q.modell();
    let namen: Vec<&str> = gelesen
        .modell
        .as_ref()
        .unwrap()
        .fragen()
        .iter()
        .map(wirknetz_kern::GespeicherteFrage::name)
        .collect();
    assert_eq!(namen, ["Auslegung", "Betrieb", "Toleranz"]);
    let korrekturen = q
        .verzeichnis()
        .korrekturen(&gelesen.fehler[0], &KeineQuelle);
    assert!(
        matches!(korrekturen.first(), Some(Korrektur::Ersetze { text, .. }) if text == "gesucht"),
        "{korrekturen:?}"
    );
    // Der Formatierer lässt die Frage mit Fehler zeichengenau stehen.
    assert!(q.formatiert().text.contains("    gesuch eps, N, m\n"));

    for (alt, neu, ursache) in [
        (
            "frage Betrieb \"",
            "frage Analyse \"",
            FragenFehler::Doppelt {
                name: "Analyse".to_owned(),
            },
        ),
        (
            "    start   Bezug\nende\n\nfrage Aus",
            "    start   Bezug\n\nfrage Aus",
            FragenFehler::EndeFehlt,
        ),
    ] {
        let text = MESSGERAET.replacen(alt, neu, 1);
        let fehler = fehler_von(&text);
        assert_eq!(fehler.len(), 1, "{fehler:?}");
        assert_eq!(fehler[0].1, LeseUrsache::Frage(ursache));
    }
    // In einem Baustein und in einer genutzten Datei steht keine Frage.
    let im_baustein =
        "baustein B\n    groesse x [1]\n    frage F\n        gesucht x\n    ende\nende\n";
    let gelesen = lies_modell_alles(im_baustein);
    assert!(matches!(
        &gelesen.fehler[0].ursache,
        LeseUrsache::Frage(FragenFehler::ImBaustein { baustein }) if baustein == "B"
    ));
    assert_eq!(gelesen.fehler[0].stelle.zeile, 3);
    let dateien: BTreeMap<String, String> = [(
        "b.wn".to_owned(),
        "baustein B\n    groesse x [1]\nende\nfrage F\n    gesucht x\nende\n".to_owned(),
    )]
    .into();
    let gelesen = Quelltext::lies_in("a.wn", "nutze \"b.wn\"\n", &dateien).modell();
    assert!(!gelesen.fehler.is_empty());

    // Wunsch der Durchsicht von Teil 1: ein Punktwert außerhalb des Bereichs ist ein Hinweis.
    let text = MESSGERAET.replace("b_min = 0.030[m]\n", "b_min = 0.030[m], w = 0.5[m]\n");
    let mut gelesen = lies_modell_alles(&text);
    gelesen.hinweise.retain(|h| !h.ursache.ist_bauhinweis());
    assert!(gelesen.fehler.is_empty());
    assert_eq!(gelesen.hinweise.len(), 1);
    assert_eq!(
        gelesen.hinweise[0].ursache,
        Hinweisursache::PunktwertAusserhalb {
            punkt: "Bezug".to_owned(),
            groesse: "w".to_owned()
        }
    );
    assert_eq!(stueck(&text, gelesen.hinweise[0].stelle), "0.5[m]");
}

/// Vorschläge im Abschnitt: am Zeilenanfang die Wörter, dahinter je nach Wort Größen,
/// Nachweise, Punkte, Auswahlen und ihre Zeilen.
#[test]
fn vorschlaege_im_abschnitt() {
    let mit = |zeile: &str| KRAN.replace("    ziel      K kleinstes\n", &format!("{zeile}\n"));
    let v = vorschlaege(&mit("    "), "    ");
    assert_eq!(v.ort, Vorschlagsort::Zeilenanfang);
    assert_eq!(
        texte(&v),
        [
            "bekannt",
            "bereich",
            "gesucht",
            "nachweise",
            "start",
            "wahl",
            "groesse",
            "block",
            "faelle",
            "stufen",
            "kennlinie",
            "ziel",
            "optimiere",
            "lastfall",
            "ende"
        ]
    );
    let v = vorschlaege(&mit("    gesucht   K, eta"), "    gesucht   K, eta");
    assert_eq!(v.ort, Vorschlagsort::Groessen);
    assert_eq!(v.ersetzt.laenge, 3);
    assert!(texte(&v).contains(&"eta_R") && !texte(&v).contains(&"K"));
    assert!(!texte(&v).contains(&"Werkstoff"));
    let v = vorschlaege(
        &mit("    nachweise Radlast zul"),
        "    nachweise Radlast zul",
    );
    assert_eq!(v.ort, Vorschlagsort::Nachweise);
    assert_eq!(texte(&v), ["Radlast zulaessig"]);
    assert_eq!(v.ersetzt.laenge, "Radlast zul".len());
    let v = vorschlaege(&mit("    start "), "    start ");
    assert_eq!(
        (v.ort, texte(&v)),
        (Vorschlagsort::Punkte, vec!["Beispielkran"])
    );
    let v = vorschlaege(&mit("    wahl "), "    wahl ");
    assert_eq!(
        (v.ort, texte(&v)),
        (Vorschlagsort::Auswahlen, vec!["Werkstoff"])
    );
    let v = vorschlaege(&mit("    wahl Werkstoff = "), "    wahl Werkstoff = ");
    assert_eq!(
        (v.ort, texte(&v)),
        (Vorschlagsort::Werte, vec!["S235", "S355", "S460"])
    );
    let v = vorschlaege(&mit("    ziel K "), "    ziel K ");
    assert_eq!(
        (v.ort, texte(&v)),
        (Vorschlagsort::Richtung, vec!["kleinstes", "groesstes"])
    );
    let v = vorschlaege(&mit("    block X: K <= "), "    block X: K <= ");
    assert_eq!(v.ort, Vorschlagsort::Formel);
    assert!(texte(&v).contains(&"m_ges"));
    // Außerhalb einer Frage beginnt eine Zeile auch mit `frage`, im Baustein nicht.
    let v = vorschlaege(&format!("{KRAN}fr"), "fr");
    assert!(texte(&v).contains(&"frage"));
}

/// Der Formatierer richtet nur die Spalte hinter dem Wort aus und setzt den Leerraum;
/// Kommentare, Reihenfolge und Zahlen bleiben. `größtes` wird `groesstes`.
#[test]
fn formatierer_richtet_die_frage_aus() {
    let roh = "\
groesse a [1] 0.1..10
groesse b [1]
block B: b=a^2
frage   Klein   \"Kleinstes b\"   # wozu
  bekannt a=2   # Start
  # frei
  gesucht b
  ziel b größtes
  optimiere a   0.5 .. 4
  stufen T: b ueber a
      bis 1 : 2
     sonst: 3
ende
";
    let q = Quelltext::lies(roh);
    assert!(q.modell().fehler.is_empty(), "{:?}", q.modell().fehler);
    let formatiert = q.formatiert().text;
    assert!(
        formatiert.ends_with(
            "\
frage Klein \"Kleinstes b\"  # wozu
    bekannt   a = 2  # Start
    # frei
    gesucht   b
    ziel      b groesstes
    optimiere a 0.5 .. 4
    stufen    T: b ueber a
        bis 1: 2
        sonst: 3
ende
"
        ),
        "{formatiert}"
    );
    let nochmal = Quelltext::lies(&formatiert);
    assert_eq!(nochmal.formatiert().text, formatiert);
}

/// Abnahme: Das Lesen der großen Kette (100 002 Blöcke) wird durch den Abschnitt nicht
/// messbar langsamer. Die Zahl steht in der Ausgabe; geprüft wird nur grob.
#[test]
fn grosse_kette_liest_mit_frage_gleich_schnell() {
    let ringe = 33_334;
    let mut text = String::from("groesse x0 [1]\n");
    for i in 1..=ringe {
        let p = i - 1;
        writeln!(text, "groesse x{i} [1]\ngroesse y{i} [1]\ngroesse z{i} [1]").unwrap();
        writeln!(text, "block R{i}a: y{i}*z{i} = 2*x{p}").unwrap();
        writeln!(text, "block R{i}b: z{i} = y{i} + x{i}").unwrap();
        writeln!(text, "block R{i}c: 2*x{i}*y{i} = z{i}").unwrap();
    }
    let mit = format!(
        "{text}\nfrage Anfang \"Erster Ring\"\n    bekannt x0 = 1\n    gesucht x1, y1, z1\nende\n"
    );
    let lies = |text: &str| {
        let beginn = Instant::now();
        let m = lies_modell(text).unwrap();
        (beginn.elapsed(), m.fragen().len())
    };
    let mut ohne_zeit = Vec::new();
    let mut mit_zeit = Vec::new();
    for _ in 0..3 {
        let (zeit, fragen) = lies(&text);
        assert_eq!(fragen, 0);
        ohne_zeit.push(zeit);
        let (zeit, fragen) = lies(&mit);
        assert_eq!(fragen, 1);
        mit_zeit.push(zeit);
    }
    let (ohne, mit) = (
        ohne_zeit.iter().min().unwrap(),
        mit_zeit.iter().min().unwrap(),
    );
    println!("große Kette lesen: ohne Frage {ohne:?}, mit Frage {mit:?}");
    assert!(mit.as_secs_f64() < 1.5 * ohne.as_secs_f64() + 0.05);
}
