//! M2: das Symbol eines Bausteins in den Metadaten (Auflistung `symbol` im Block des
//! Bausteins, `pin` an den `port`-Zeilen). Der Kern liest die Formen und die Plätze der
//! Anschlüsse, reicht sie durch und ändert sie am Quelltext; an der Rechnung ändert das
//! Symbol nichts.
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Instant;

use wirknetz_kern::bild::Hinweisursache;
use wirknetz_kern::gliederung::Eintragsart;
use wirknetz_kern::metadaten::MetadatenHinweis;
use wirknetz_kern::quelltext::{
    Aenderungsfehler, Elementart, Quelltext, Reihung, Umbaunamen, Umbenennung,
};
use wirknetz_kern::symbol::{Form, Punkte};
use wirknetz_kern::textstelle::Textort;
use wirknetz_kern::umbenennen::benenne_um;
use wirknetz_kern::verzeichnis::{Auskunft, Verzeichnis};
use wirknetz_kern::vorschlag::Vorschlagsort;
use wirknetz_kern::{
    Belegung, Bildart, Feldmass, Feldpunkt, Frage, LeseUrsache, Modell, Ort, Struktur,
    SymbolFehler, Symboltext, Textstueck, lies_modell, lies_modell_alles, lies_modell_alles_mit,
};

const KETTE: &str = include_str!("../../modelle/getriebe_kette.wn");
const STUFE: &str = include_str!("../../pruefung/modelle/bibliothek/stufe.wn");
const MIT_NUTZE: &str = include_str!("../../pruefung/modelle/kette_mit_nutze.wn");

/// Das Symbol aus dem Auftrag, mit Größen der Stufe: der Block des Bausteins.
const SYMBOL: &str = "    {
        symbol: [
            rect(-100, -60, 100, 60)
            ellipse(-30, 0, 40, 40)
            line(-100, 0, -70, 0)
            polygon(60, -20, 90, 0, 60, 20, filled)
            text(0, -80, 14, \"{name}\")
            text(0, 80, 10, \"u = {u}\")
        ]
    }
";

/// Die Plätze der beiden Anschlüsse, die das Symbol nennt.
const PLAETZE: [(&str, &str); 2] = [("T", "-100, 0"), ("n", "100, 0")];

fn p(x: i32, y: i32) -> Feldpunkt {
    Feldpunkt::neu(x, y).unwrap()
}

fn mass(wert: i32) -> Feldmass {
    Feldmass::neu(wert).unwrap()
}

fn textform(x: i32, y: i32, hoehe: i32, inhalt: &str) -> Form {
    Form::Text {
        mitte: p(x, y),
        hoehe: mass(hoehe),
        inhalt: Symboltext::lies(inhalt).unwrap(),
    }
}

/// Die sechs Formen von [`SYMBOL`].
fn formen() -> Vec<Form> {
    vec![
        Form::Rechteck {
            von: p(-100, -60),
            bis: p(100, 60),
            gefuellt: false,
        },
        Form::Ellipse {
            mitte: p(-30, 0),
            rx: mass(40),
            ry: mass(40),
            gefuellt: false,
        },
        Form::Linie {
            punkte: Punkte::neu([p(-100, 0), p(-70, 0)], Vec::new()),
        },
        Form::Vieleck {
            punkte: Punkte::neu([p(60, -20), p(90, 0), p(60, 20)], Vec::new()),
            gefuellt: true,
        },
        textform(0, -80, 14, "{name}"),
        textform(0, 80, 10, "u = {u}"),
    ]
}

/// Was die Kette von außen an der Stufe benutzt, dazu das Drehmoment: die Anschlüsse.
const ANSCHLUESSE: [&str; 8] = ["T", "n", "alpha", "KA", "ZE", "sigHzul", "x_max", "u"];

/// Ein Text mit dem Baustein `Stufe`, in dem [`ANSCHLUESSE`] Anschlüsse sind, ohne Symbol.
fn ohne_symbol(vorlage: &str) -> String {
    let mut text = vorlage.to_owned();
    for name in ANSCHLUESSE {
        let alt = format!("    quantity {name} ");
        let neu = format!("    port {name} ");
        assert!(text.contains(&alt) || text.contains(&neu), "{name}");
        text = text.replace(&alt, &neu);
    }
    text
}

/// Wie [`ohne_symbol`], mit den Plätzen von `T` und `n` und `block` vor `end`, durch eine
/// Leerzeile abgesetzt. Ohne Block gibt es auch keine Plätze.
fn mit_symbol(vorlage: &str, block: &str) -> String {
    let text = ohne_symbol(vorlage);
    if block.is_empty() {
        return text;
    }
    mit_plaetzen(&text, &PLAETZE, block)
}

/// Setzt `pin` an die Zeilen der Anschlüsse und `block` vor das `end` des Bausteins.
fn mit_plaetzen(text: &str, plaetze: &[(&str, &str)], block: &str) -> String {
    let mut text = text.to_owned();
    for (name, ort) in plaetze {
        let kopf = format!("    port {name} ");
        let zeile = text
            .lines()
            .find(|z| z.starts_with(&kopf))
            .unwrap()
            .to_owned();
        text = text.replace(&zeile, &format!("{zeile}  {{pin: {ort}}}"));
    }
    let ende = text.find("\nend\n").unwrap() + 1;
    let abstand = if text[..ende].ends_with("\n\n") {
        ""
    } else {
        "\n"
    };
    format!("{}{abstand}{block}{}", &text[..ende], &text[ende..])
}

/// Ein Block mit den Einträgen `zeilen` in der Auflistung.
fn block(zeilen: &[&str]) -> String {
    let mut aus = String::from("    {\n        symbol: [\n");
    for z in zeilen {
        writeln!(aus, "            {z}").unwrap();
    }
    aus.push_str("        ]\n    }\n");
    aus
}

fn heil(text: &str) -> Modell {
    let mut gelesen = lies_modell_alles(text);
    gelesen.hinweise.retain(|h| !h.ursache.ist_bauhinweis());
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    assert!(gelesen.hinweise.is_empty(), "{:?}", gelesen.hinweise);
    gelesen.modell.unwrap()
}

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

fn dateien(stufe: String) -> BTreeMap<String, String> {
    [
        ("modell.wn", MIT_NUTZE.to_owned()),
        ("bibliothek/stufe.wn", stufe),
    ]
    .into_iter()
    .map(|(p, t)| (p.to_owned(), t))
    .collect()
}

#[test]
fn symbol_der_stufe_wird_gelesen_geteilt_und_aendert_nichts() {
    let text = mit_symbol(KETTE, SYMBOL);
    let modell = heil(&text);
    let stufe = modell
        .baustein(modell.baustein_id("Stufe").unwrap())
        .unwrap();
    let symbol = stufe.symbol();
    let gelesene: Vec<Form> = symbol.formen().iter().map(|f| f.form.clone()).collect();
    assert_eq!(gelesene, formen());
    // Die Stelle jeder Form ist ihr Eintrag.
    let zeile_symbol = text.lines().position(|z| z.trim() == "symbol: [").unwrap() + 1;
    assert_eq!(symbol.formen()[0].stelle.zeile, zeile_symbol + 1);
    assert_eq!(symbol.formen()[0].stelle.spalte, 13);
    assert_eq!(
        symbol.formen()[0].stelle.laenge,
        "rect(-100, -60, 100, 60)".len()
    );
    // Die Plätze tragen die Kennung des Anschlusses in der Beschreibung.
    let netz = stufe.beschreibung();
    let plaetze: Vec<_> = symbol
        .plaetze()
        .iter()
        .map(|p| (netz.name(p.anschluss).unwrap(), p.ort))
        .collect();
    assert_eq!(plaetze, [("T", p(-100, 0)), ("n", p(100, 0))]);
    assert_eq!(symbol.platz(netz.groesse_id("n").unwrap()), Some(p(100, 0)));
    assert_eq!(symbol.platz(netz.groesse_id("u").unwrap()), None);
    assert_eq!(stufe.anschluesse().count(), 8);
    // Der Platzhalter `{u}` ist die Größe `u` des Bausteins; `{name}` ist keiner.
    assert_eq!(symbol.groesse("u"), netz.groesse_id("u"));
    assert_eq!(symbol.groesse("name"), None);
    let Form::Text { inhalt, .. } = &gelesene[5] else {
        panic!()
    };
    assert_eq!(
        inhalt.stuecke(),
        [
            Textstueck::Fest("u = ".into()),
            Textstueck::Groesse("u".into())
        ]
    );
    // `s1` und `s2` teilen das Symbol: Beide sind Teile desselben Bausteins.
    let teile: Vec<_> = modell
        .teile()
        .iter()
        .map(|(_, t)| t.baustein_id())
        .collect();
    assert_eq!(teile, [stufe.id(), stufe.id()]);
    // Modell und Antwort sind mit und ohne Symbol dieselben.
    let ohne = heil(&mit_symbol(KETTE, ""));
    assert!(ohne.bausteine().iter().all(|(_, b)| b.symbol().ist_leer()));
    assert_eq!(antwort(&modell).to_bits(), antwort(&ohne).to_bits());
    assert_eq!(modell.groessen().len(), ohne.groessen().len());

    // Aus der genutzten Datei kommt das Symbol im nutzenden Modell an.
    let dateien = dateien(mit_symbol(STUFE, SYMBOL));
    let gelesen = lies_modell_alles_mit(MIT_NUTZE, &dateien);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    assert!(gelesen.hinweise.is_empty(), "{:?}", gelesen.hinweise);
    let modell = gelesen.modell.unwrap();
    let stufe = modell
        .baustein(modell.baustein_id("Stufe").unwrap())
        .unwrap();
    assert_eq!(stufe.symbol().formen().len(), 6);
    assert_eq!(stufe.symbol().plaetze().len(), 2);
    assert_eq!(stufe.symbol().formen()[0].stelle.datei.nummer(), 1);
}

#[test]
fn lesefehler_und_hinweise_lassen_den_baustein_lesbar() {
    // Drei unlesbare Einträge: je ein Lesefehler mit Stelle; der Baustein bleibt.
    let eintraege = [
        "rect(-100, -60, 100, 60)",
        "bogen(0, 0, 10)",
        "ellipse(120, 0, 40, 40)",
        "text(0, 0, 10, ohne)",
    ];
    let text = mit_symbol(KETTE, &block(&eintraege));
    let zeile = text.lines().position(|z| z.trim() == "symbol: [").unwrap() + 1;
    let gelesen = lies_modell_alles(&text);
    let fehler: Vec<_> = gelesen
        .fehler
        .iter()
        .map(|f| {
            (
                f.stelle.zeile - zeile,
                f.stelle.spalte,
                f.stelle.laenge,
                &f.ursache,
            )
        })
        .collect();
    assert_eq!(
        fehler,
        [
            (
                2,
                13,
                eintraege[1].len(),
                &LeseUrsache::Symbol(SymbolFehler::UnbekannteForm {
                    wort: "bogen".into()
                })
            ),
            (
                3,
                13,
                eintraege[2].len(),
                &LeseUrsache::Symbol(SymbolFehler::AusserhalbFeld { zahl: 120 })
            ),
            (
                4,
                13,
                eintraege[3].len(),
                &LeseUrsache::Symbol(SymbolFehler::TextFehlt)
            ),
        ]
    );
    let modell = gelesen.modell.unwrap();
    let stufe = modell
        .baustein(modell.baustein_id("Stufe").unwrap())
        .unwrap();
    assert_eq!(stufe.symbol().formen().len(), 1);
    assert_eq!(modell.teile().len(), 2);
    assert_eq!(
        antwort(&modell).to_bits(),
        antwort(&gelesen_ohne()).to_bits()
    );

    // Weitere Fehler eines Eintrags, jeder für sich.
    for (eintrag, ursache) in [
        ("rect(1, 2, 3)", "vier Zahlen"),
        ("line(0, 0)", "mindestens zwei Punkte"),
        ("line(0, 0, 1, 1, filled)", "keine Fläche"),
        ("polygon(0, 0, 1, 1)", "mindestens drei Punkte"),
        ("ellipse(0, 0, 0, 5)", "kein Maß"),
        ("rect(0, 0, 1.5, 2)", "keine ganze Zahl"),
        ("text(0, 0, 10, \"a {b\")", "geschweifte Klammer"),
    ] {
        let text = mit_symbol(KETTE, &block(&[eintrag]));
        let gelesen = lies_modell_alles(&text);
        assert_eq!(gelesen.fehler.len(), 1, "{eintrag}: {:?}", gelesen.fehler);
        let meldung = gelesen.fehler[0].to_string();
        assert!(meldung.contains(ursache), "{eintrag}: {meldung}");
        assert!(gelesen.modell.is_some());
    }
    // Ein `pin`, der kein Platz ist, und eine Auflistung, die keine ist.
    for (pin, ursache) in [
        ("1", "kein Platz"),
        ("1, 2, 3", "kein Platz"),
        ("0, 200", "außerhalb"),
    ] {
        let text = mit_plaetzen(
            &ohne_symbol(KETTE),
            &[("T", pin)],
            &block(&["rect(0, 0, 1, 1)"]),
        );
        let gelesen = lies_modell_alles(&text);
        assert_eq!(gelesen.fehler.len(), 1, "{pin}: {:?}", gelesen.fehler);
        let meldung = gelesen.fehler[0].to_string();
        assert!(meldung.contains(ursache), "{pin}: {meldung}");
        assert!(gelesen.modell.is_some());
    }
    let text = mit_symbol(KETTE, "    {\n        symbol: 5\n    }\n");
    let gelesen = lies_modell_alles(&text);
    assert_eq!(
        gelesen.fehler[0].ursache,
        LeseUrsache::Symbol(SymbolFehler::AuflistungErwartet)
    );
    assert!(gelesen.modell.is_some());
}

#[test]
fn hinweise_statt_fehlern() {
    // Ein Platzhalter ohne Größe; `pin` an einer Größe, die kein Anschluss ist; `symbol`
    // im Block der Datei statt im Block eines Bausteins.
    let ohne = ohne_symbol(KETTE);
    let zeile = ohne.lines().position(|z| z.trim() == "end").unwrap() + 1;
    let mut text = mit_plaetzen(
        &ohne,
        &[("T", "-100, 0")],
        &block(&["text(0, 0, 10, \"{gibtsnicht} {{fest}}\")"]),
    );
    let z1 = text
        .lines()
        .find(|z| z.starts_with("    quantity z1 "))
        .unwrap()
        .to_owned();
    text = text.replace(&z1, &format!("{z1}  {{pin: 0, 50}}"));
    text.push_str("\n{\n    symbol: [rect(0, 0, 1, 1)]\n}\n");
    let mut gelesen = lies_modell_alles(&text);
    gelesen.hinweise.retain(|h| !h.ursache.ist_bauhinweis());
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let zeilen: Vec<_> = gelesen.hinweise.iter().map(|h| h.stelle.zeile).collect();
    let z1_zeile = text
        .lines()
        .position(|z| z.starts_with("    quantity z1 "))
        .unwrap()
        + 1;
    let ende = text.lines().count();
    assert_eq!(zeilen, [z1_zeile, zeile + 3, ende - 1].map(|z| z));
    assert!(matches!(
        &gelesen.hinweise[0].ursache,
        Hinweisursache::Metadaten { meldung, aenderung: Some(_) }
            if *meldung == MetadatenHinweis::PinOhnePort
    ));
    assert_eq!(
        gelesen.hinweise[1].ursache,
        Hinweisursache::SymbolOhneGroesse {
            name: "gibtsnicht".into()
        }
    );
    assert!(matches!(
        &gelesen.hinweise[2].ursache,
        Hinweisursache::Metadaten { meldung, aenderung: Some(_) }
            if *meldung == MetadatenHinweis::SymbolOhneBaustein
    ));
    // `{{fest}}` ist fester Text.
    let modell = gelesen.modell.unwrap();
    let stufe = modell
        .baustein(modell.baustein_id("Stufe").unwrap())
        .unwrap();
    assert_eq!(stufe.symbol().plaetze()[0].ort, p(-100, 0));
    let Form::Text { inhalt, .. } = &stufe.symbol().formen()[0].form else {
        panic!()
    };
    assert_eq!(inhalt.stuecke()[1], Textstueck::Fest(" {fest}".into()));
    assert_eq!(inhalt.to_string(), "{gibtsnicht} {{fest}}");
}

/// Die Kette ohne Symbol, gelesen.
fn gelesen_ohne() -> Modell {
    lies_modell(&mit_symbol(KETTE, "")).unwrap()
}

#[test]
fn block_ausserhalb_doppelt_und_alter_abschnitt() {
    // Der Block der Datei mit `symbol`: ein Hinweis, kein Fehler; das Modell bleibt.
    let aussen = format!("{KETTE}\n{{\n    symbol: [rect(0, 0, 10, 10)]\n}}\n");
    let gelesen = lies_modell_alles(&aussen);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    assert!(gelesen.modell.is_some());
    // Ein zweiter Block im Baustein: Der erste gilt, der zweite ist ein Hinweis.
    let doppelt = mit_symbol(KETTE, &format!("{SYMBOL}{}", block(&["line(0, 0, 1, 1)"])));
    let mut gelesen = lies_modell_alles(&doppelt);
    gelesen.hinweise.retain(|h| !h.ursache.ist_bauhinweis());
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    assert!(matches!(
        &gelesen.hinweise[0].ursache,
        Hinweisursache::Metadaten { meldung, .. } if *meldung == MetadatenHinweis::ZweiterBlock
    ));
    let modell = gelesen.modell.unwrap();
    let stufe = modell
        .baustein(modell.baustein_id("Stufe").unwrap())
        .unwrap();
    assert_eq!(stufe.symbol().formen().len(), 6);
    // Der alte Abschnitt `symbol … end` ist ein gewöhnlicher Lesefehler.
    let alt = mit_symbol(
        KETTE,
        "    symbol\n        rect -100, -60, 100, 60\n    end\n",
    );
    let gelesen = lies_modell_alles(&alt);
    assert!(!gelesen.fehler.is_empty());
    assert!(matches!(
        gelesen.fehler[0].ursache,
        LeseUrsache::UnbekannteZeile { .. }
    ));
}

#[test]
fn symbol_setzen_und_einzelne_formen_aendern() {
    // Symbol setzen legt den Block vor `end` an; wieder gelesen ist es dasselbe.
    let ohne = mit_symbol(KETTE, "");
    let mut q = Quelltext::lies(&ohne);
    let plaetze = [("T", p(-100, 0)), ("n", p(100, 0))];
    q.setze_symbol("Stufe", &formen(), &plaetze).unwrap();
    assert_eq!(q.schreibe(), mit_symbol(KETTE, SYMBOL));
    // So schreibt ihn auch der Formatierer.
    assert!(q.formatiert().text.contains(SYMBOL));
    // Leere Listen entfernen Auflistung und Plätze wieder, zeichengenau.
    q.setze_symbol("Stufe", &[], &[]).unwrap();
    assert_eq!(q.schreibe(), ohne);
    // Ein Platz für etwas, das kein Anschluss ist; ein Baustein, den es nicht gibt.
    assert_eq!(
        q.setze_symbol("Stufe", &[], &[("z1", p(0, 0))]),
        Err(Aenderungsfehler::KeinAnschluss { name: "z1".into() })
    );
    assert!(matches!(
        q.setze_symbol("Welle", &formen(), &[]),
        Err(Aenderungsfehler::UnbekannterBaustein { .. })
    ));
    assert_eq!(q.schreibe(), ohne);

    // Jede Form: anfügen, wieder lesen, gleich.
    for (nummer, form) in formen().iter().enumerate() {
        assert_eq!(q.fuege_form_an("Stufe", form), Ok(nummer));
    }
    q.setze_platz("Stufe", "T", Some(p(-100, 0))).unwrap();
    q.setze_platz("Stufe", "n", Some(p(100, 0))).unwrap();
    let modell = heil(&q.schreibe());
    let stufe = modell
        .baustein(modell.baustein_id("Stufe").unwrap())
        .unwrap();
    let gelesene: Vec<Form> = stufe
        .symbol()
        .formen()
        .iter()
        .map(|f| f.form.clone())
        .collect();
    assert_eq!(gelesene, formen());
    assert_eq!(stufe.symbol().plaetze().len(), 2);
    assert_eq!(q.schreibe(), mit_symbol(KETTE, SYMBOL));

    // Ersetzen ändert genau einen Eintrag; eine Datei mit `\r\n` bleibt sonst zeichengenau.
    let dos = mit_symbol(KETTE, SYMBOL).replace('\n', "\r\n");
    let mut q = Quelltext::lies(&dos);
    let neu = Form::Ellipse {
        mitte: p(-20, 5),
        rx: mass(50),
        ry: mass(30),
        gefuellt: true,
    };
    q.ersetze_form("Stufe", 1, &neu).unwrap();
    assert_eq!(
        q.schreibe(),
        dos.replace("ellipse(-30, 0, 40, 40)", "ellipse(-20, 5, 50, 30, filled)")
    );
    // Ein Kommentar in der Auflistung lässt sich nicht ohne Verlust neu schreiben: Der
    // Befehl lehnt ab und lässt den Text, wie er ist (wie bei den Metadaten der Knoten).
    let mit_kommentar = mit_symbol(KETTE, SYMBOL)
        .replace("ellipse(-30, 0, 40, 40)", "ellipse(-30, 0, 40, 40)  # Rad");
    let mut q = Quelltext::lies(&mit_kommentar);
    assert!(matches!(
        q.ersetze_form("Stufe", 1, &neu),
        Err(Aenderungsfehler::AnhangUnlesbar { .. })
    ));
    assert_eq!(q.schreibe(), mit_kommentar);
    let mut q = Quelltext::lies(&dos);
    assert_eq!(
        q.ersetze_form("Stufe", 6, &neu),
        Err(Aenderungsfehler::KeineForm { nummer: 6 })
    );
}

#[test]
fn reihenfolge_verschieben_entfernen_und_plaetze() {
    let ohne = mit_symbol(KETTE, "");
    let neu = Form::Ellipse {
        mitte: p(-20, 5),
        rx: mass(50),
        ry: mass(30),
        gefuellt: true,
    };
    let mut q = Quelltext::lies(&mit_symbol(KETTE, SYMBOL));
    assert_eq!(q.reihe_form("Stufe", 0, Reihung::NachVorn), Ok(1));
    assert_eq!(q.reihe_form("Stufe", 1, Reihung::GanzNachVorn), Ok(5));
    assert_eq!(q.reihe_form("Stufe", 5, Reihung::NachVorn), Ok(5));
    assert_eq!(q.reihe_form("Stufe", 5, Reihung::GanzNachHinten), Ok(0));
    assert_eq!(q.reihe_form("Stufe", 1, Reihung::NachHinten), Ok(0));
    assert_eq!(q.reihe_form("Stufe", 0, Reihung::NachVorn), Ok(1));
    assert_eq!(q.schreibe(), mit_symbol(KETTE, SYMBOL));
    q.verschiebe_formen("Stufe", &[2, 3, 2], 5, -10).unwrap();
    let text = q.schreibe();
    assert!(
        text.contains("            line(-95, -10, -65, -10)\n"),
        "{text}"
    );
    assert!(text.contains("            polygon(65, -30, 95, -10, 65, 10, filled)\n"));
    assert!(text.contains("            ellipse(-30, 0, 40, 40)\n"));
    // Verließe eine Form das Feld, ist keine verschoben.
    assert_eq!(
        q.verschiebe_formen("Stufe", &[1, 0], 1, 0),
        Err(Aenderungsfehler::AusserhalbFeld { nummer: 0 })
    );
    assert_eq!(q.schreibe(), text);
    q.entferne_form("Stufe", 2).unwrap();
    assert!(!q.schreibe().contains("line("));
    q.setze_platz("Stufe", "n", Some(p(100, 20))).unwrap();
    q.setze_platz("Stufe", "T", None).unwrap();
    q.setze_platz("Stufe", "T", None).unwrap();
    let text = q.schreibe();
    assert!(
        text.contains("\"Drehzahl des Ritzels\"  {pin: 100, 20}\n"),
        "{text}"
    );
    assert!(!text.contains("pin: -100"));
    assert_eq!(
        q.setze_platz("Stufe", "z1", Some(p(0, 0))),
        Err(Aenderungsfehler::KeinAnschluss { name: "z1".into() })
    );
    // Die letzte Form entfernen nimmt die Auflistung und den Block mit.
    for _ in 0..5 {
        q.entferne_form("Stufe", 0).unwrap();
    }
    q.setze_platz("Stufe", "n", None).unwrap();
    assert_eq!(q.schreibe(), ohne);

    // Das Symbol eines Bausteins einer genutzten Datei ändert man in dieser Datei.
    let dateien = dateien(mit_symbol(STUFE, SYMBOL));
    let mut q = Quelltext::lies_in("modell.wn", MIT_NUTZE, &dateien);
    assert!(matches!(
        q.fuege_form_an("Stufe", &neu),
        Err(Aenderungsfehler::InAndererDatei { .. })
    ));
}

#[test]
fn umbenennen_entfernen_und_anschluss_fuehren_das_symbol_mit() {
    let block = SYMBOL.replace("\"u = {u}\"", "\"T = {T}, u = {u}\"");
    let text = mit_symbol(KETTE, &block);
    // Umbenennen in der Datei: der Platz geht mit der Zeile, der Platzhalter wird nachgezogen.
    let mut q = Quelltext::lies(&text);
    q.benenne_um(Umbenennung::Groesse(Some("Stufe")), "T", "M1")
        .unwrap();
    let neu = q.schreibe();
    assert!(
        neu.contains("            text(0, 80, 10, \"T = {M1}, u = {u}\")\n"),
        "{neu}"
    );
    assert!(neu.contains("    port M1 "), "{neu}");
    assert!(
        neu.contains("\"Drehmoment am Ritzel\"  {pin: -100, 0}"),
        "{neu}"
    );
    heil(&neu);

    // Über Dateien, von der Nutzerseite aus.
    let dateien = dateien(mit_symbol(STUFE, &block));
    let haupt = dateien.get("modell.wn").unwrap();
    let (nummer, zeile) = haupt
        .lines()
        .enumerate()
        .find(|(_, z)| z.contains("s1.n/"))
        .unwrap();
    let ort = Textort {
        zeile: nummer + 1,
        spalte: zeile.find("s1.n/").unwrap() + 4,
    };
    let Auskunft::Name(name) = Verzeichnis::neu("modell.wn", haupt, &dateien).auskunft(ort) else {
        panic!()
    };
    let umbenannt = benenne_um(&dateien, &name.ziel, "n1").unwrap();
    let stufe = &umbenannt
        .dateien
        .iter()
        .find(|d| d.pfad == "bibliothek/stufe.wn")
        .unwrap()
        .text;
    assert!(stufe.contains("    port n1 "), "{stufe}");
    assert!(stufe.contains("{pin: 100, 0}"), "{stufe}");

    // Auskunft: Der Name im Platzhalter ist die Größe.
    let v = Verzeichnis::neu("modell.wn", &text, &BTreeMap::new());
    let (nummer, zeile) = text
        .lines()
        .enumerate()
        .find(|(_, z)| z.contains("{T}"))
        .unwrap();
    let ort = Textort {
        zeile: nummer + 1,
        spalte: zeile.find("{T}").unwrap() + 2,
    };
    let Auskunft::Name(name) = v.auskunft(ort) else {
        panic!()
    };
    assert_eq!(name.name, "T");
    // Die Verwendungen im Baustein: der Platzhalter in seiner Zeile.
    assert!(name.verwendungen.iter().any(|s| s.zeile == nummer + 1));

    // Eine Größe, die kein Anschluss mehr ist, verliert ihren Platz mit der Zeile; der
    // Platzhalter bleibt und wird Hinweis.
    let mut q = Quelltext::lies(&text);
    let platz = q.finde(Elementart::Groesse, "n", Some("Stufe")).unwrap();
    q.setze_anschluss(platz, false).unwrap();
    let neu = q.schreibe();
    assert!(!neu.contains("port n ") && neu.contains("{pin: -100, 0}"));
    assert!(!neu.contains("{pin: 100, 0}"));
    assert!(neu.contains("    quantity n "));
    let mut q = Quelltext::lies(&text);
    let platz = q.finde(Elementart::Groesse, "u", Some("Stufe")).unwrap();
    q.entferne(platz).unwrap();
    assert!(q.schreibe().contains("\"T = {T}, u = {u}\""));
    let mut q = Quelltext::lies(
        "component B\n    quantity a [1]\n    quantity b [1]\n    block R: a = 2*b\nend\n",
    );
    q.setze_symbol("B", &[textform(0, 0, 10, "{a}")], &[])
        .unwrap();
    let platz = q.finde(Elementart::Block, "R", Some("B")).unwrap();
    q.entferne(platz).unwrap();
    let platz = q.finde(Elementart::Groesse, "a", Some("B")).unwrap();
    q.entferne(platz).unwrap();
    let mut gelesen = lies_modell_alles(&q.schreibe());
    gelesen.hinweise.retain(|h| !h.ursache.ist_bauhinweis());
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    assert_eq!(
        gelesen.hinweise[0].ursache,
        Hinweisursache::SymbolOhneGroesse { name: "a".into() }
    );
    // Ein Anschluss geht mit seinem Platz: Der steht in derselben Zeile.
    let mut q = Quelltext::lies(
        "component B\n    port a [1]  {pin: 0, 0}\n    port b [1]  {pin: 1, 1}\nend\n",
    );
    let platz = q.finde(Elementart::Groesse, "a", Some("B")).unwrap();
    q.entferne(platz).unwrap();
    assert_eq!(
        q.schreibe(),
        "component B\n    port b [1]  {pin: 1, 1}\nend\n"
    );
}

#[test]
fn formatieren_gliederung_und_vorschlaege() {
    // Unformatiert: der Block vor den Größen, ohne Spalten.
    let wirr = "component B\n  {\n   symbol:[\n   text(0,0 , 10,   \"a  {a}\")\n   rect(-100,-60,100,60 , filled)\n  ]\n  }\n    port a [1] {pin:0,0}\n    port lang [1]   { pin : 10 ,10 }\nend\n";
    let q = Quelltext::lies(wirr);
    let einmal = q.formatiert().text;
    assert_eq!(
        einmal,
        "component B\n    port a     [1]  {pin: 0, 0}\n    port lang  [1]  {pin: 10, 10}\n\n    {\n        symbol: [\n            text(0, 0, 10, \"a  {a}\")\n            rect(-100, -60, 100, 60, filled)\n        ]\n    }\nend\n"
    );
    assert_eq!(Quelltext::lies(&einmal).formatiert().text, einmal);
    heil(&einmal);
    // Ein Block mit Kommentar in der Liste bleibt, wie er ist (der Formatierer schreibt
    // nur um, was er verlustfrei umschreiben kann).
    let mit_kommentar = "component B\n    port a  [1]\n\n    {\n        symbol: [\n            text(0, 0, 10, \"a\")  # Titel\n            rect(-100, -60, 100, 60)\n        ]\n    }\nend\n";
    assert_eq!(
        Quelltext::lies(mit_kommentar).formatiert().text,
        mit_kommentar
    );

    // Gliederung: der Block als eigener Eintrag ohne Namen im Baustein.
    let text = mit_symbol(KETTE, SYMBOL);
    let q = Quelltext::lies(&text);
    let zeile = text.lines().position(|z| z == "    {").unwrap() + 1;
    let gliederung = q.gliederung();
    let stufe = gliederung
        .iter()
        .find(|e| e.name.as_ref().is_some_and(|n| n.text == "Stufe"))
        .unwrap();
    let eintrag = stufe
        .kinder
        .iter()
        .find(|e| e.art == Eintragsart::Element(Elementart::Metadaten))
        .unwrap();
    assert!(eintrag.name.is_none());
    assert_eq!(
        (eintrag.zeilen.erste, eintrag.zeilen.letzte),
        (zeile, zeile + 9)
    );

    // Vervollständigen: am Anfang einer Zeile in der Auflistung die Formen, hinter `{` in
    // einem Text die Größen des Bausteins.
    let abschnitt = "    {\n        symbol: [\n            r\n            text(0, 0, 10, \"{\n        ]\n    }\n";
    let text = mit_symbol(KETTE, abschnitt);
    let zeile = text.lines().position(|z| z.trim() == "symbol: [").unwrap() + 1;
    let keine = BTreeMap::new();
    let v = Verzeichnis::neu("modell.wn", &text, &keine);
    let woerter = |zeile: usize, spalte: usize| {
        let vorschlaege = v.vorschlaege(Textort { zeile, spalte }, &keine);
        (
            vorschlaege.ort,
            vorschlaege
                .liste
                .iter()
                .map(|v| v.text.clone())
                .collect::<Vec<_>>(),
        )
    };
    let (ort, liste) = woerter(zeile + 1, 14);
    assert_eq!(ort, Vorschlagsort::Zeilenanfang);
    assert_eq!(liste, ["rect", "ellipse", "line", "polygon", "text"]);
    let (ort, liste) = woerter(zeile + 2, 31);
    assert_eq!(ort, Vorschlagsort::Platzhalter);
    assert_eq!(&liste[..4], ["name", "component", "T", "n"]);
    assert!(liste.contains(&"u".to_owned()));
    // Im Baustein und außerhalb schlägt der Zeilenanfang kein `symbol` mehr vor.
    let (_, liste) = woerter(zeile - 2, 5);
    assert!(!liste.contains(&"symbol".to_owned()));
    let (_, liste) = woerter(text.lines().count(), 1);
    assert!(!liste.contains(&"symbol".to_owned()) && liste.contains(&"part".to_owned()));
}

#[test]
fn aufloesen_laesst_das_symbol_des_bausteins_weg() {
    let text = mit_symbol(KETTE, SYMBOL);
    let aufgeloest = Quelltext::lies(&text).loese_auf(None, "s2").unwrap();
    let neu = aufgeloest.quelltext.schreibe();
    // Der Baustein behält sein Symbol, auf der Ebene steht keines.
    assert_eq!(neu.matches("symbol:").count(), 1);
    let gelesen = lies_modell_alles(&neu);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);

    // Zusammenfassen in einem Baustein mit Symbol: Das Symbol bleibt an seinem Baustein,
    // der neue Baustein hat keines.
    let menge = [
        (Bildart::Block, "Teilkreis Ritzel"),
        (Bildart::Groesse, "d1"),
    ];
    let namen = Umbaunamen {
        baustein: Some("Ritzel"),
        teil: Some("ritzel"),
    };
    let zusammen = Quelltext::lies(&text)
        .fasse_zusammen(Some("Stufe"), &menge, namen)
        .unwrap();
    let modell = heil(&zusammen.quelltext.schreibe());
    let symbol = |name: &str| {
        modell
            .baustein(modell.baustein_id(name).unwrap())
            .unwrap()
            .symbol()
            .formen()
            .len()
    };
    assert_eq!((symbol("Stufe"), symbol("Ritzel")), (6, 0));
    let neu = zusammen.quelltext.schreibe();
    assert!(neu.contains("    part ritzel: Ritzel ("), "{neu}");
    let teil = neu.find("    part ritzel:").unwrap();
    assert!(teil < neu.find("    {\n        symbol: [").unwrap());
}

fn grosses_symbol(formen: usize) -> String {
    let mut eintraege = Vec::new();
    for i in 0..formen {
        let x = i32::try_from(i % 180).unwrap() - 90;
        eintraege.push(format!("rect({x}, -50, {}, 50)", x + 10));
    }
    block(&eintraege.iter().map(String::as_str).collect::<Vec<_>>())
}

fn kette_als_text(ringe: usize) -> String {
    let mut text = String::from("quantity x0 [1]\n");
    for i in 1..=ringe {
        let p = i - 1;
        writeln!(
            text,
            "quantity x{i} [1]\nquantity y{i} [1]\nquantity z{i} [1]"
        )
        .unwrap();
        writeln!(text, "block R{i}a: y{i}*z{i} = 2*x{p}").unwrap();
        writeln!(text, "block R{i}b: z{i} = y{i} + x{i}").unwrap();
        writeln!(text, "block R{i}c: 2*x{i}*y{i} = z{i}").unwrap();
    }
    text
}

#[test]
fn zeit_lesen_und_form_ersetzen() {
    let ohne = kette_als_text(33_334);
    let baustein = format!(
        "component B\n    port a [1]  {{pin: 0, 0}}\n\n{}end\n\n",
        grosses_symbol(200)
    );
    let mit = format!("{baustein}{ohne}");
    let miss = |text: &str| {
        (0..3)
            .map(|_| {
                let t = Instant::now();
                let m = lies_modell(text).unwrap();
                (t.elapsed(), m.bausteine().len())
            })
            .min()
            .unwrap()
            .0
    };
    let lesen_ohne = miss(&ohne);
    let lesen_mit = miss(&mit);
    let t = Instant::now();
    let modell = lies_modell(&baustein).unwrap();
    let nur_symbol = t.elapsed();
    let b = modell.baustein(modell.baustein_id("B").unwrap()).unwrap();
    assert_eq!(b.symbol().formen().len(), 200);
    let mut q = Quelltext::lies(&mit);
    let neu = Form::Rechteck {
        von: p(-1, -1),
        bis: p(1, 1),
        gefuellt: true,
    };
    let t = Instant::now();
    q.ersetze_form("B", 150, &neu).unwrap();
    let ersetzen = t.elapsed();
    assert!(
        q.schreibe()
            .contains("            rect(-1, -1, 1, 1, filled)\n")
    );
    let t = Instant::now();
    q.setze_symbol("B", &[neu], &[("a", p(0, 0))]).unwrap();
    let setzen = t.elapsed();
    println!(
        "Symbol, 100 000 Blöcke: Lesen ohne Symbol {lesen_ohne:?}, mit einem Baustein mit 200 \
         Formen {lesen_mit:?}; der Baustein mit 200 Formen allein {nur_symbol:?}; eine Form \
         ersetzen {ersetzen:?}, Symbol setzen {setzen:?}"
    );
    if !cfg!(debug_assertions) {
        assert!(ersetzen < lesen_ohne, "{ersetzen:?} gegen {lesen_ohne:?}");
    }
}

#[test]
fn zwei_bloecke_bleiben_wo_sie_sind() {
    // Der zweite Block ist ein Hinweis.
    let text = "component B\n    port a  [1]\n\n    {\n        symbol: [rect(-100, -60, 100, 60)]\n    }\n\n    {\n        symbol: [ellipse(0, 0, 5, 5)]\n    }\nend\n";
    // Die Befehle treffen den ersten Block, den auch der Leser nimmt.
    let mut q = Quelltext::lies(text);
    assert_eq!(
        q.symbol_von("B"),
        q.finde(Elementart::Metadaten, "", Some("B"))
    );
    let linie = Form::Linie {
        punkte: Punkte::neu([p(0, 0), p(1, 1)], Vec::new()),
    };
    assert_eq!(q.fuege_form_an("B", &linie), Ok(1));
    assert_eq!(
        q.schreibe(),
        text.replace(
            "    {\n        symbol: [rect(-100, -60, 100, 60)]\n    }\n",
            "    {\n        symbol: [\n            rect(-100, -60, 100, 60)\n            line(0, 0, 1, 1)\n        ]\n    }\n"
        )
    );
    q.setze_symbol("B", &[linie], &[]).unwrap();
    assert_eq!(
        q.schreibe(),
        "component B\n    port a  [1]\n\n    {symbol: [line(0, 0, 1, 1)]}\n\n    {\n        symbol: [ellipse(0, 0, 5, 5)]\n    }\nend\n"
    );

    // `filled` wird gelesen, und der Formatierer lässt es stehen.
    let text = "component B\n\n    {symbol: [rect(0, 0, 1, 1, filled)]}\nend\n";
    heil(text);
    assert_eq!(Quelltext::lies(text).formatiert().text, text);
}
