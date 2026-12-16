//! M19 Teil 3: Umbenennen über alle Dateien eines Modellordners.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::collections::BTreeMap;
use std::time::Instant;

use wirknetz_kern::lesen::lies_modell_mit;
use wirknetz_kern::textstelle::Textort;
use wirknetz_kern::umbenennen::{Hindernis, Umbenannt, Umbenennfehler, benenne_um};
use wirknetz_kern::verzeichnis::{Auskunft, Verzeichnis, Ziel};

const KETTE_GETEILT: &str = include_str!("../../pruefung/modelle/kette_mit_nutze.wn");
const STUFE: &str = include_str!("../../pruefung/modelle/bibliothek/stufe.wn");

/// Eine zweite Datei, die dieselbe Bibliothek nutzt, mit einer eigenen Größe `n`.
const ZWEITE: &str = "\
import \"bibliothek/stufe.wn\": *
# n bleibt, Stufe im Kommentar auch
quantity n [1/s] 0.. \"Drehzahl am Eingang\"
quantity m_ges [kg] 0.. \"Masse\"
part g: Stufe (n = n)
block Masse: m_ges = 100[kg/m]*g.a + n*0
";

/// Eine Bibliothek im Unterordner, die eine zweite nutzt, und ihr Nutzer: zwei Ebenen.
const GETRIEBE: &str = "\
import \"stufe.wn\": *
component Getriebe
    quantity i [1] 0.. \"Übersetzung\"
    port n [1/s] 0.. \"Drehzahl\"
    part a: Stufe (n = n)
    block Uebersetzung: i = a.u*a.n/a.n
end
";
const DOPPELT: &str = "\
import \"bibliothek/getriebe.wn\": *
quantity x [1/s] 0.. \"Drehzahl\"
part g: Getriebe
block Drehzahl: x = g.n
point P: g.a.n = 25[1/s]
";

type Dateien = BTreeMap<String, String>;

/// Die Stufe mit dem Achsabstand `a` als Anschluss: Die zweite Datei nennt `g.a`.
fn stufe_mit_a() -> String {
    STUFE.replace("    quantity a ", "    port a ")
}

fn ordner() -> Dateien {
    [
        ("modell.wn", KETTE_GETEILT),
        ("zweite.wn", ZWEITE),
        ("doppelt.wn", DOPPELT),
        ("bibliothek/stufe.wn", stufe_mit_a().as_str()),
        ("bibliothek/getriebe.wn", GETRIEBE),
    ]
    .into_iter()
    .map(|(p, t)| (p.to_owned(), t.to_owned()))
    .collect()
}

/// Das Ziel des `vorkommen`-ten `wort` in der ersten Zeile der Datei, die `zeile` enthält.
fn ziel(dateien: &Dateien, pfad: &str, zeile: &str, wort: &str, vorkommen: usize) -> Ziel {
    let text = dateien.get(pfad).unwrap();
    let (nummer, inhalt) = text
        .lines()
        .enumerate()
        .find(|(_, z)| z.contains(zeile))
        .unwrap();
    let (byte, _) = inhalt.match_indices(wort).nth(vorkommen).unwrap();
    let ort = Textort {
        zeile: nummer + 1,
        spalte: inhalt.get(..byte).unwrap().chars().count() + 1,
    };
    match Verzeichnis::neu(pfad, text, dateien).auskunft(ort) {
        Auskunft::Name(n) => n.ziel,
        andere => panic!("kein Name: {andere:?}"),
    }
}

/// Der Ordner mit den geänderten Dateien.
fn danach(dateien: &Dateien, umbenannt: &Umbenannt) -> Dateien {
    let mut neu = dateien.clone();
    for datei in &umbenannt.dateien {
        neu.insert(datei.pfad.clone(), datei.text.clone());
    }
    neu
}

/// Die Modelle der Dateien an der Wurzel, als Text; `neu` steht für `alt`.
fn modelle(dateien: &Dateien, neu: &str, alt: &str) -> Vec<String> {
    dateien
        .iter()
        .filter(|(pfad, _)| !pfad.contains('/'))
        .map(|(pfad, text)| {
            let modell = lies_modell_mit(text, dateien).unwrap_or_else(|f| panic!("{pfad}: {f:?}"));
            // Größen, Blöcke, Punkte, Auswahlen, Kataloge und Teile in ihrer Reihenfolge;
            // die Fundorte im Text ändern sich mit der Länge des Namens.
            format!(
                "{:?}\n{:?}\n{:?}\n{:?}\n{:?}\n{:?}",
                modell.groessen(),
                modell.bloecke(),
                modell.punkte(),
                modell.auswahlen(),
                modell.kataloge(),
                modell.teile()
            )
            .replace(neu, alt)
        })
        .collect()
}

/// Prüft, dass die Modelle beider Ordner bis auf den Namen gleich sind.
fn gleich(neu: &Dateien, alt: &Dateien, neuer_name: &str, alter_name: &str) {
    let (a, b) = (
        modelle(neu, neuer_name, alter_name),
        modelle(alt, neuer_name, alter_name),
    );
    assert_eq!(a.len(), b.len());
    for (nummer, (a, b)) in a.iter().zip(&b).enumerate() {
        assert!(
            a == b,
            "Modell {nummer} ist nach dem Umbenennen ein anderes"
        );
    }
}

fn geaendert(umbenannt: &Umbenannt) -> Vec<(&str, usize)> {
    umbenannt
        .dateien
        .iter()
        .map(|d| (d.pfad.as_str(), d.stellen.len()))
        .collect()
}

fn hindernisse(fehler: Umbenennfehler) -> Vec<Hindernis> {
    match fehler {
        Umbenennfehler::Verhindert(h) => h.alle().cloned().collect(),
        andere => panic!("{andere:?}"),
    }
}

#[test]
fn baustein_einer_bibliothek() {
    let dateien = ordner();
    let stufe = ziel(
        &dateien,
        "bibliothek/stufe.wn",
        "component Stufe",
        "Stufe",
        0,
    );
    let umbenannt = benenne_um(&dateien, &stufe, "Zahnradstufe").unwrap();
    assert_eq!(
        geaendert(&umbenannt),
        [
            ("bibliothek/getriebe.wn", 1),
            ("bibliothek/stufe.wn", 1),
            ("modell.wn", 3),
            ("zweite.wn", 1)
        ]
    );
    let neu = danach(&dateien, &umbenannt);
    gleich(&neu, &dateien, "Zahnradstufe", "Stufe");
    let zweite = neu.get("zweite.wn").unwrap();
    assert!(zweite.contains("part g: Zahnradstufe (n = n)"));
    assert!(zweite.contains("# n bleibt, Stufe im Kommentar auch"));
    assert!(
        umbenannt
            .dateien
            .iter()
            .all(|d| d.eingesetzt == "Zahnradstufe")
    );
    // Dasselbe Ziel von der Nutzerseite aus.
    let von_aussen = ziel(&dateien, "modell.wn", "part s1:", "Stufe", 0);
    assert_eq!(von_aussen, stufe);
}

#[test]
fn groesse_eines_bausteins() {
    let dateien = ordner();
    // Von der Nutzerseite: `s1.n` im Block der Kette.
    let n = ziel(&dateien, "modell.wn", "block Drehzahl 1-2", "n/s1", 0);
    assert!(matches!(&n, Ziel::Groesse { bereich, name }
        if bereich.datei == "bibliothek/stufe.wn" && name == "n"));
    let umbenannt = benenne_um(&dateien, &n, "drehzahl").unwrap();
    let neu = danach(&dateien, &umbenannt);
    gleich(&neu, &dateien, "drehzahl", "n");
    let modell = neu.get("modell.wn").unwrap();
    assert!(modell.contains("x_max = x_max, drehzahl = n2)"));
    assert!(modell.contains("n2 = s1.drehzahl/s1.u"));
    assert!(modell.contains("s1.drehzahl = 25"));
    // Die gleichnamige Größe der Ebene bleibt, die Übergabe ändert nur ihre linke Seite.
    let zweite = neu.get("zweite.wn").unwrap();
    assert!(zweite.contains("quantity n [1/s]"));
    assert!(zweite.contains("part g: Stufe (drehzahl = n)"));
    assert!(zweite.contains("100[kg/m]*g.a + n*0"));
    assert!(zweite.contains("# n bleibt"));
    // Über zwei Ebenen (der Punkt) und im Baustein, der die Stufe einsetzt; der Block
    // nennt den Anschluss des Getriebes und bleibt.
    assert!(neu.get("doppelt.wn").unwrap().contains("x = g.n"));
    assert!(
        neu.get("doppelt.wn")
            .unwrap()
            .contains("point P: g.a.drehzahl = 25")
    );
    assert!(
        neu.get("bibliothek/getriebe.wn")
            .unwrap()
            .contains("part a: Stufe (drehzahl = n)")
    );
    assert!(
        neu.get("bibliothek/getriebe.wn")
            .unwrap()
            .contains("i = a.u*a.drehzahl/a.drehzahl")
    );
    let stufe = neu.get("bibliothek/stufe.wn").unwrap();
    assert!(stufe.contains("port drehzahl "));
    assert!(stufe.contains("v = d1*pi*drehzahl"));

    // Die Größe der Ebene der zweiten Datei: nur diese Datei.
    let aussen = ziel(&dateien, "zweite.wn", "quantity n ", "n ", 0);
    let umbenannt = benenne_um(&dateien, &aussen, "n_ein").unwrap();
    assert_eq!(geaendert(&umbenannt), [("zweite.wn", 3)]);
    let zweite = &umbenannt.dateien.first().unwrap().text;
    assert!(zweite.contains("part g: Stufe (n = n_ein)"));
    assert!(zweite.contains("100[kg/m]*g.a + n_ein*0"));
}

#[test]
fn hindernisse_aendern_nichts() {
    let dateien = ordner();
    let n = ziel(&dateien, "bibliothek/stufe.wn", "port n ", "n ", 0);
    // Im Baustein vergeben.
    let h = hindernisse(benenne_um(&dateien, &n, "u").unwrap_err());
    let zeile = STUFE.lines().position(|z| z.contains("port u ")).unwrap() + 1;
    assert!(
        matches!(h.as_slice(), [Hindernis::NameVergeben { datei, stelle }]
        if datei == "bibliothek/stufe.wn" && stelle.zeile == zeile)
    );

    // In einer Nutzerdatei vergeben: Sie hat selbst einen Baustein dieses Namens.
    let mut mit_welle = dateien.clone();
    mit_welle
        .get_mut("zweite.wn")
        .unwrap()
        .push_str("component Welle\n    quantity d [m] 0.. \"Durchmesser\"\nend\n");
    let stufe = ziel(
        &mit_welle,
        "bibliothek/stufe.wn",
        "component Stufe",
        "Stufe",
        0,
    );
    let h = hindernisse(benenne_um(&mit_welle, &stufe, "Welle").unwrap_err());
    assert!(
        matches!(h.as_slice(), [Hindernis::NameVergeben { datei, stelle }]
        if datei == "zweite.wn" && stelle.zeile == 7 && stelle.spalte == 11)
    );

    // Eine Nutzerdatei mit eigenem Lesefehler; eine Datei mit Fehler, die den Namen nicht
    // nennt, hindert nicht.
    let mut kaputt = dateien.clone();
    kaputt
        .get_mut("zweite.wn")
        .unwrap()
        .push_str("grosse y [1]\n");
    kaputt.insert("fremd.wn".to_owned(), "grosse z [1]\n".to_owned());
    let stufe = ziel(
        &kaputt,
        "bibliothek/stufe.wn",
        "component Stufe",
        "Stufe",
        0,
    );
    let h = hindernisse(benenne_um(&kaputt, &stufe, "Zahnradstufe").unwrap_err());
    assert!(
        matches!(h.as_slice(), [Hindernis::Lesefehler { datei, fehler }]
        if datei == "zweite.wn" && fehler.stelle.zeile == 7)
    );
    // Alle Hindernisse zusammen.
    let h = hindernisse(benenne_um(&kaputt, &n, "u").unwrap_err());
    assert_eq!(h.len(), 2);

    // Ungültige Namen und ein Ziel, das es nicht gibt.
    for name in ["sqrt", "quantity", "", "a b", "is", "pi"] {
        assert_eq!(
            benenne_um(&dateien, &n, name),
            Err(Umbenennfehler::UngueltigerName {
                name: name.to_owned()
            }),
        );
    }
    let fehlt = Ziel::Baustein {
        datei: "bibliothek/stufe.wn".to_owned(),
        name: "Welle".to_owned(),
    };
    assert_eq!(
        benenne_um(&dateien, &fehlt, "Achse"),
        Err(Umbenennfehler::UnbekanntesZiel)
    );
}

#[test]
fn datei_eines_nutze() {
    let dateien = ordner();
    let datei = Ziel::Datei {
        pfad: "bibliothek/stufe.wn".to_owned(),
    };
    assert_eq!(
        ziel(&dateien, "modell.wn", "import \"", "bibliothek/stufe.wn", 0),
        datei
    );
    let umbenannt = benenne_um(&dateien, &datei, "teile/zahnrad.wn").unwrap();
    assert_eq!(
        umbenannt
            .dateien
            .iter()
            .map(|d| (d.pfad.as_str(), d.eingesetzt.as_str()))
            .collect::<Vec<_>>(),
        [
            ("bibliothek/getriebe.wn", "../teile/zahnrad.wn"),
            ("modell.wn", "teile/zahnrad.wn"),
            ("zweite.wn", "teile/zahnrad.wn")
        ]
    );
    // Der Aufrufer verschiebt die Datei; danach sind die Modelle dieselben.
    let mut neu = danach(&dateien, &umbenannt);
    let text = neu.remove("bibliothek/stufe.wn").unwrap();
    neu.insert("teile/zahnrad.wn".to_owned(), text);
    gleich(&neu, &dateien, "\u{0}", "");
    assert!(
        neu.get("bibliothek/getriebe.wn")
            .unwrap()
            .starts_with("import \"../teile/zahnrad.wn\": *\n")
    );

    // Die Bibliothek im Unterordner nutzt die zweite jetzt mit `../`: Als gelesene Datei
    // geht sie richtig auf, der Baustein wird auch dort umbenannt.
    let stufe = ziel(&neu, "teile/zahnrad.wn", "component Stufe", "Stufe", 0);
    let umbenannt = benenne_um(&neu, &stufe, "Zahnradstufe").unwrap();
    assert_eq!(
        geaendert(&umbenannt),
        [
            ("bibliothek/getriebe.wn", 1),
            ("modell.wn", 3),
            ("teile/zahnrad.wn", 1),
            ("zweite.wn", 1)
        ]
    );

    // Unter dem neuen Pfad liegt schon eine Datei; `..` und absolute Pfade sind ungültig.
    let h = hindernisse(benenne_um(&dateien, &datei, "zweite.wn").unwrap_err());
    assert_eq!(
        h,
        [Hindernis::DateiVorhanden {
            pfad: "zweite.wn".to_owned()
        }]
    );
    for pfad in ["../stufe.wn", "/stufe.wn", "a\\b.wn"] {
        assert!(matches!(
            benenne_um(&dateien, &datei, pfad),
            Err(Umbenennfehler::UngueltigerName { .. })
        ));
    }
}

#[test]
fn auswahl_wert_und_katalog_eines_bausteins() {
    let bibliothek = "component Traeger\n\
\n\
\x20   quantity k [1] 0.. \"Zuschlag\"\n\
\x20   variants Guete\n\
\x20       fein\n\
\x20       grob\n\
\x20   variants Werkstoff: sig_y [Pa] 0.. \"Streckgrenze\"\n\
\x20       S235: 235e6\n\
\x20       S355: 355e6\n\
\x20   cases Zuschlag:\n\
\x20       if Guete is fein: k = 1\n\
\x20       else: k = 2\n\
end\n\
";
    let nutzer = "\
import \"traeger.wn\": *
part t: Traeger
point P: t.Werkstoff = S235, t.Guete = fein
";
    let dateien: Dateien = [("traeger.wn", bibliothek), ("kran.wn", nutzer)]
        .into_iter()
        .map(|(p, t)| (p.to_owned(), t.to_owned()))
        .collect();
    let wert = ziel(&dateien, "traeger.wn", "S235:", "S235", 0);
    let neu = danach(&dateien, &benenne_um(&dateien, &wert, "St37").unwrap());
    assert!(
        neu.get("traeger.wn")
            .unwrap()
            .contains("        St37: 235e6")
    );
    assert!(neu.get("kran.wn").unwrap().contains("t.Werkstoff = St37,"));
    gleich(&neu, &dateien, "St37", "S235");

    let katalog = ziel(&dateien, "kran.wn", "point P", "Werkstoff", 0);
    let neu = danach(&dateien, &benenne_um(&dateien, &katalog, "Stahl").unwrap());
    assert!(
        neu.get("traeger.wn")
            .unwrap()
            .contains("variants Stahl: sig_y")
    );
    assert!(neu.get("kran.wn").unwrap().contains("t.Stahl = S235"));
    gleich(&neu, &dateien, "Stahl", "Werkstoff");

    let auswahl = ziel(&dateien, "traeger.wn", "variants Guete", "Guete", 0);
    let neu = danach(&dateien, &benenne_um(&dateien, &auswahl, "Klasse").unwrap());
    assert!(neu.get("traeger.wn").unwrap().contains("if Klasse is fein"));
    assert!(neu.get("kran.wn").unwrap().contains("t.Klasse = fein"));
    let fein = ziel(&dateien, "kran.wn", "point P", "fein", 0);
    let neu = danach(&dateien, &benenne_um(&dateien, &fein, "glatt").unwrap());
    assert!(
        neu.get("traeger.wn")
            .unwrap()
            .contains("variants Guete\n        glatt\n        grob")
    );
    assert!(neu.get("traeger.wn").unwrap().contains("is glatt: k = 1"));
    assert!(neu.get("kran.wn").unwrap().contains("t.Guete = glatt"));
    // Ein Wert, den die Auswahl schon hat.
    assert!(matches!(
        benenne_um(&dateien, &fein, "grob"),
        Err(Umbenennfehler::Verhindert(_))
    ));
}

/// Zeitmaß des Auftrags: Vorschau über einen Ordner mit 30 Dateien unter 50 ms.
#[test]
fn zeitmass() {
    let mut dateien: Dateien = (0..29)
        .map(|i| (format!("modell{i:02}.wn"), KETTE_GETEILT.to_owned()))
        .collect();
    dateien.insert("bibliothek/stufe.wn".to_owned(), STUFE.to_owned());
    let n = ziel(&dateien, "bibliothek/stufe.wn", "port n ", "n ", 0);
    let beginn = Instant::now();
    let umbenannt = benenne_um(&dateien, &n, "drehzahl").unwrap();
    let dauer = beginn.elapsed();
    assert_eq!(umbenannt.dateien.len(), 30);
    println!("Vorschau über 30 Dateien: {dauer:?}");
    if !cfg!(debug_assertions) {
        assert!(dauer.as_millis() < 50, "{dauer:?}");
    }
}
