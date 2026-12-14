//! V3: Fragen über diskrete Achsen. `range` über Tabellen und Größen mit Wertemenge rechnet
//! jede Kombination und gibt eine Variantenliste; jede Zeile stimmt mit der einzeln
//! gestellten Frage überein, eine Kombination, der etwas fehlt, nennt den Grund.
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use wirknetz_kern::bild::Hinweisursache;
use wirknetz_kern::{
    AchsenFehler, Achswert, Fragehindernis, Frageinhalt, Fragestellung, Fragewort, Modell, Ort,
    Struktur, Variantenauftrag, Variantengrund, Variantenliste, Variantenschritt, lies_modell,
    lies_modell_alles,
};

const FORMEN: &str = include_str!("../../modelle/kragarm_formen.wn");

/// Die Stellung einer gespeicherten Frage.
fn stellung<'m>(m: &'m Modell, name: &str) -> &'m Fragestellung {
    let f = m.fragen().iter().find(|f| f.name() == name).unwrap();
    assert!(f.ist_stellbar(), "{:?}", f.hindernisse());
    f.stellung().unwrap()
}

/// Die Variantenliste einer gespeicherten Frage über diskrete Achsen.
fn liste(m: &Modell, name: &str) -> Variantenliste {
    let s = stellung(m, name);
    let geprueft = Struktur::neu(m).pruefe(s.frage()).unwrap();
    s.varianten(&geprueft).unwrap().unwrap().loese()
}

/// Die Werte der gesuchten Größen einer gewöhnlichen Frage aus dem Text.
fn einzeln(text: &str, frage: &str, gesucht: &[&str]) -> Vec<f64> {
    let m = lies_modell(text).unwrap();
    let s = stellung(&m, frage);
    let geprueft = Struktur::neu(&m).pruefe(s.frage()).unwrap();
    let l = Ort::neu(&geprueft, s.belegung())
        .and_then(Ort::loese)
        .unwrap();
    gesucht
        .iter()
        .map(|g| l.wert(m.groesse_id(g).unwrap()).unwrap())
        .collect()
}

fn nah(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-9 * a.abs().max(b.abs()), "{a} != {b}");
}

/// Die Hindernisse einer Frage.
fn hindernisse(m: &Modell, name: &str) -> Vec<Fragehindernis> {
    m.fragen()
        .iter()
        .find(|f| f.name() == name)
        .unwrap()
        .hindernisse()
        .iter()
        .filter_map(|h| match &h.ursache {
            Hinweisursache::Frage { hindernis, .. } => Some(hindernis.clone()),
            _ => None,
        })
        .collect()
}

/// Abnahme 1: drei Formen mal drei Werkstoffe; jede Zeile wie die einzeln gestellte Frage,
/// dem Kreis fehlt sein Durchmesser.
#[test]
fn abnahme_1_formen_mal_werkstoffe() {
    let m = lies_modell(FORMEN).unwrap();
    let liste = liste(&m, "Vergleich");
    assert_eq!(liste.kombinationen(), 9);
    assert!(liste.vollstaendig());
    assert_eq!(liste.achsen().len(), 2);
    let form = m.auswahl(m.auswahl_id("Form").unwrap()).unwrap();
    let werkstoff = m.auswahl(m.auswahl_id("Werkstoff").unwrap()).unwrap();
    let f = m.groesse_id("f").unwrap();
    let masse = m.groesse_id("m").unwrap();
    for (k, v) in liste.varianten().iter().enumerate() {
        assert_eq!(v.nummer(), k, "Aufzählreihenfolge");
        let [Achswert::Zeile(zf), Achswert::Zeile(zw)] = v.wahl() else {
            panic!("zwei Zeilen")
        };
        // Die letzte Achse läuft am schnellsten.
        assert_eq!((*zf, *zw), (k / 3, k % 3));
        let fname = form.zeilenname(*zf).unwrap();
        let wname = werkstoff.zeilenname(*zw).unwrap();
        if fname == "Kreis" {
            let Err(Variantengrund::Struktur(grund)) = v.ergebnis() else {
                panic!("Kreis ohne d: {:?}", v.ergebnis())
            };
            assert!(grund.to_string().contains('d'), "{grund}");
            continue;
        }
        let stand = v.ergebnis().unwrap();
        let text = format!(
            "{FORMEN}\nquestion Einzeln\n    known F = 1[kN], L = 1.5[m], E = 210[GPa], b = \
             80[mm], h = 50[mm], t = 4[mm]\n    known Form = {fname}, Werkstoff = {wname}\n    find f, \
             m\nend\n"
        );
        let erwartet = einzeln(&text, "Einzeln", &["f", "m"]);
        nah(stand.wert(f).unwrap(), erwartet[0]);
        nah(stand.wert(masse).unwrap(), erwartet[1]);
    }
}

/// Eine Tabelle mit Teilmenge und eine ganze Größe mit Spanne: Produkt der Teilmengen.
#[test]
fn teilmenge_und_ganze_groesse() {
    let text = "\
quantity n [1] 1..10 integer \"Zahl\"
quantity k [1] 0.. \"Faktor\"
quantity y [1] 0.. \"Ergebnis\"
variants W: k
    A: 1
    B: 2
    C: 3
block Y: y = n*k
question Q
    range W = C, A
    range n = 2..4
    find  y
end
";
    let m = lies_modell(text).unwrap();
    let s = stellung(&m, "Q");
    assert_eq!(s.bereichsachsen().len(), 2);
    let liste = liste(&m, "Q");
    let y = m.groesse_id("y").unwrap();
    let werte: Vec<f64> = liste
        .varianten()
        .iter()
        .map(|v| (v.ergebnis().unwrap().wert(y).unwrap() * 1e9).round() / 1e9)
        .collect();
    // C, dann A (in der angegebenen Reihenfolge), je n = 2, 3, 4.
    assert_eq!(werte, [6.0, 9.0, 12.0, 2.0, 3.0, 4.0]);
}

/// Abnahme 5: Fehler der Frage. Achse in zwei Wörtern, leere Teilmenge, unbekannte Zeile,
/// über der Grenze.
#[test]
fn abnahme_5_fehler() {
    let text = "\
quantity n [1] 1..15000 integer \"Zahl\"
quantity k [1] 0.. \"Faktor\"
quantity y [1] 0.. \"Ergebnis\"
quantity x [1] 0..10 \"Stetig\"
variants W: k
    A: 1
    B: 2
block Y: y = n*k + x
question Zweimal
    known W = A, x = 1
    range W
    find  y
end
question Leer
    known x = 1, W = A
    range n = 2.2..2.8
    find  y
end
question Zeile
    known x = 1
    range W = A, D
    find  y
end
question Gemischt
    range W, x
    find  y
end
question Gross
    known x = 1
    range W, n
    find  y
end
";
    let m = lies_modell_alles(text).modell.unwrap();
    assert!(
        hindernisse(&m, "Zweimal").contains(&Fragehindernis::AchseZweimal {
            name: "W".into(),
            wort: Fragewort::Bekannt,
        })
    );
    assert!(hindernisse(&m, "Leer").contains(&Fragehindernis::Achse {
        fehler: AchsenFehler::Leer { name: "n".into() },
    }));
    assert!(
        hindernisse(&m, "Zeile").contains(&Fragehindernis::UnbekannteZeile {
            auswahl: "W".into(),
            zeile: "D".into(),
        })
    );
    assert!(
        hindernisse(&m, "Gemischt").contains(&Fragehindernis::BereichGemischt { name: "x".into() })
    );
    // Über der Grenze: 2 × 15000 Kombinationen; der Fehler nennt Produkt und Achsen.
    let s = stellung(&m, "Gross");
    let geprueft = Struktur::neu(&m).pruefe(s.frage()).unwrap();
    let fehler = s.varianten(&geprueft).unwrap().unwrap_err();
    let text = fehler.to_string();
    assert!(text.contains("30000") && text.contains("W (2)"), "{text}");
}

/// Abnahme 6: Abbruch mitten in der Aufzählung gibt den Stand bis dahin als gültige Liste.
#[test]
fn abnahme_6_abbruch() {
    let m = lies_modell(FORMEN).unwrap();
    let s = stellung(&m, "Vergleich");
    let geprueft = Struktur::neu(&m).pruefe(s.frage()).unwrap();
    let mut suche = s.varianten(&geprueft).unwrap().unwrap();
    for _ in 0..4 {
        assert!(matches!(suche.schritt(), Variantenschritt::Laeuft { .. }));
    }
    let liste = suche.abbrechen();
    assert!(liste.abgebrochen() && !liste.vollstaendig());
    assert_eq!(liste.varianten().len(), 4);
    assert_eq!(liste.kombinationen(), 9);
    assert!(matches!(liste.auftrag(), Variantenauftrag::Bereich));
    // Wiederholbar: Dieselbe Frage gibt dieselbe Liste.
    assert_eq!(
        liste.varianten(),
        &self::liste(&m, "Vergleich").varianten()[..4]
    );
}

/// Der Entwurf schreibt Teilmengen so, dass das nächste Glied keine Zeile wird, und liest
/// sie zurück.
#[test]
fn entwurf_mit_teilmengen() {
    let text = "\
question Q
    range    Form, Werkstoff = S235, \"6204 2RS\", n = 2..4
    optimize Werkstoff = S235, h 0.8..1.5[m], m
    find     y
end
";
    let e = wirknetz_kern::Frageentwurf::aus_text(text).unwrap();
    assert_eq!(
        e.bereichszeilen,
        [(
            "Werkstoff".to_owned(),
            vec!["S235".to_owned(), "6204 2RS".to_owned()]
        )]
    );
    assert_eq!(e.suchzeilen.len(), 1);
    assert_eq!(e.optimiert.len(), 3);
    let geschrieben = e.text("\n");
    assert!(
        geschrieben
            .contains("range    Form, Werkstoff = S235, \"6204 2RS\"\n    range    n = 2..4"),
        "{geschrieben}"
    );
    assert_eq!(
        wirknetz_kern::Frageentwurf::aus_text(&geschrieben).unwrap(),
        e
    );
}

/// Eine gespeicherte Frage nennt ihre Achsen als Einträge.
#[test]
fn eintraege_der_achsen() {
    let m = lies_modell(FORMEN).unwrap();
    let f = m.fragen().iter().find(|f| f.name() == "Vergleich").unwrap();
    let achsen = f
        .eintraege()
        .iter()
        .filter(|e| matches!(e.inhalt, Frageinhalt::Bereichsachse(_)))
        .count();
    assert_eq!(achsen, 2);
}
