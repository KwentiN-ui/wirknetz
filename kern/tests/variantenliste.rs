//! V3: Fragen über diskrete Achsen. `range` über Tabellen und Größen mit Wertemenge rechnet
//! jede Kombination und gibt eine Variantenliste; jede Zeile stimmt mit der einzeln
//! gestellten Frage überein, eine Kombination, der etwas fehlt, nennt den Grund.
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use std::fmt::Write as _;

use wirknetz_kern::bild::Hinweisursache;
use wirknetz_kern::{
    AchsenFehler, Achswert, Fragehindernis, Frageinhalt, Fragestellung, Fragewort, Modell, Ort,
    Struktur, Variante, Variantenauftrag, Variantengrund, Variantenliste, Variantenschritt,
    lies_modell, lies_modell_alles,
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
    let text = "quantity n [1] 1..10 integer \"Zahl\"\n\
\n\
quantity y [1] 0.. \"Ergebnis\"\n\
variants W: k [1] 0.. \"Faktor\"\n\
\x20   A: 1\n\
\x20   B: 2\n\
\x20   C: 3\n\
block Y: y = n*k\n\
question Q\n\
\x20   range W = C, A\n\
\x20   range n = 2..4\n\
\x20   find  y\n\
end\n\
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
    let text = "quantity n [1] 1..15000 integer \"Zahl\"\n\
\n\
quantity y [1] 0.. \"Ergebnis\"\n\
quantity x [1] 0..10 \"Stetig\"\n\
variants W: k [1] 0.. \"Faktor\"\n\
\x20   A: 1\n\
\x20   B: 2\n\
block Y: y = n*k + x\n\
question Zweimal\n\
\x20   known W = A, x = 1\n\
\x20   range W\n\
\x20   find  y\n\
end\n\
question Leer\n\
\x20   known x = 1, W = A\n\
\x20   range n = 2.2..2.8\n\
\x20   find  y\n\
end\n\
question Zeile\n\
\x20   known x = 1\n\
\x20   range W = A, D\n\
\x20   find  y\n\
end\n\
question Gemischt\n\
\x20   range W, x\n\
\x20   find  y\n\
end\n\
question Gross\n\
\x20   known x = 1\n\
\x20   range W, n\n\
\x20   find  y\n\
end\n\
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

const KRAN: &str = include_str!("../../modelle/kran_katalog.wn");

/// Der Kran mit einer eigenen Frage statt der gespeicherten: gleiche Vorgaben, Werkstoff und
/// Radzahl aus `achsen` (eine `optimize`- oder `known`-Zeile), Höhe und Breite gesucht.
fn kran_mit(achsen: &str, ziel: bool) -> String {
    let ohne = KRAN.get(..KRAN.find("question Kosten").unwrap()).unwrap();
    let goal = if ziel { "    goal       K min\n" } else { "" };
    format!(
        "{ohne}question Probe\n    \
         known      Q = 10000[kg], L = 22[m], HK = 1, v_h = 0.13[m/s], H_max = 2[m], R_zul = 80000[N]\n    \
         known      t_w = 0.005757585914120929[m], t_f = 0.0058645107948606685[m], a = 2[m], D_R = 0.4[m]\n    \
         {achsen}\n    \
         find       K, eta_R\n    \
         checks     Radlast zulaessig\n    \
         start      Beispielkran\n\
         {goal}    \
         optimize   h 0.8..1.5[m], b 0.3..0.8[m]\n    \
         designcase schwer: Q = 12500[kg]\n\
         end\n"
    )
}

/// Das einzeln optimierte Ziel einer Kombination, `None` ohne zulässigen Ort.
fn kran_einzeln(werkstoff: &str, n_r: usize) -> Option<f64> {
    let text = kran_mit(
        &format!("known      Werkstoff = {werkstoff}, n_R = {n_r}"),
        true,
    );
    let m = lies_modell(&text).unwrap();
    let s = stellung(&m, "Probe");
    let geprueft = Struktur::neu(&m).pruefe(s.frage()).unwrap();
    let e = wirknetz_kern::Mehrstart::neu(&s.bestes(&geprueft).unwrap().unwrap())
        .unwrap()
        .loese()
        .unwrap();
    e.bestes.ort().zulaessig().then(|| e.bestes.ort().ziel())
}

/// Abnahme 2: Werkstoff mal Radzahl unter `optimize` mit Höhe und Breite stetig: das Beste
/// wie das beste der zwölf einzeln optimierten Fragen, die Rangliste vollständig und sortiert,
/// unzulässige mit dem verletzten Nachweis.
#[test]
fn abnahme_2_kran_werkstoff_mal_raeder() {
    let text = kran_mit("optimize   Werkstoff, n_R = 1..4", true);
    let m = lies_modell(&text).unwrap();
    let beginn = std::time::Instant::now();
    let liste = liste(&m, "Probe");
    eprintln!("Abnahme 2: {:?}", beginn.elapsed());
    assert_eq!(liste.kombinationen(), 12);
    assert!(liste.vollstaendig());
    assert_eq!(liste.varianten().len(), 12);
    let werkstoff = m.auswahl(m.auswahl_id("Werkstoff").unwrap()).unwrap();
    let radlast = wirknetz_kern::Blockkennung::Modell(m.block_id("Radlast zulaessig").unwrap());
    let mut einzeln_bestes: Option<f64> = None;
    for v in liste.varianten() {
        let [Achswert::Zeile(w), Achswert::Wert(n)] = v.wahl() else {
            panic!("Zeile und Zahl")
        };
        let name = werkstoff.zeilenname(*w).unwrap();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "1..4"
        )]
        let erwartet = kran_einzeln(name, *n as usize);
        let stand = v.ergebnis().unwrap();
        if let Some(z) = erwartet {
            assert!(v.zulaessig(), "{name} {n}: einzeln zulässig");
            let ziel = stand.ziel().unwrap();
            assert!(
                (ziel - z).abs() <= 1e-6 * z.abs(),
                "{name} {n}: {ziel} != {z}"
            );
            einzeln_bestes = Some(einzeln_bestes.map_or(z, |b: f64| b.min(z)));
        } else {
            assert!(!v.zulaessig(), "{name} {n}: einzeln unzulässig");
            assert!(
                stand.verletzt().any(|s| s.block == radlast),
                "{name} {n}: verletzter Nachweis genannt"
            );
        }
    }
    // Rangliste: zulässige nach Ziel, dann unzulässige nach Verletzung.
    let ziele: Vec<f64> = liste
        .varianten()
        .iter()
        .filter(|v| v.zulaessig())
        .map(|v| v.ergebnis().unwrap().ziel().unwrap())
        .collect();
    assert!(ziele.windows(2).all(|w| w[0] <= w[1]), "{ziele:?}");
    let erste_unzulaessig = liste.varianten().iter().position(|v| !v.zulaessig());
    if let Some(i) = erste_unzulaessig {
        assert!(liste.varianten()[i..].iter().all(|v| !v.zulaessig()));
        let verletzungen: Vec<f64> = liste.varianten()[i..]
            .iter()
            .filter_map(|v| v.ergebnis().ok()?.groesste_verletzung())
            .collect();
        assert!(verletzungen.windows(2).all(|w| w[0] <= w[1]));
    }
    let beste = liste.beste().unwrap();
    nah(
        beste.ergebnis().unwrap().ziel().unwrap(),
        einzeln_bestes.unwrap(),
    );
    assert_eq!(beste.nummer(), liste.varianten()[0].nummer());
    // Je Zeile des Werkstoffs das beste Ziel über die Radzahlen.
    let je = liste.beste_je_wert(0);
    assert_eq!(je.len(), 3);
}

/// Ein Lagerkatalog mit steigender Tragzahl; gesucht ist die erste Zeile, die hält.
fn lager(p: &str) -> String {
    format!(
        "\n\
         quantity C_erf [kN] 0.. \"Erforderliche Tragzahl\"\n\
         quantity P [kN] 0..     \"Lagerlast\"\n\
         quantity L10 [1] 0..    \"Lebensdauer in Millionen Umdrehungen\"\n\
         block Erforderlich: C_erf = P*L10^(1/3)\n\
         block Haelt:        C >= C_erf\n\
         variants Lager: C [kN] 0..     \"Tragzahl\"\n\
         \x20   \"6204\": 13.5\n\
         \x20   \"6205\": 14.8\n\
         \x20   \"6206\": 20.3\n\
         \x20   \"6207\": 27\n\
         question Wahl\n\
         \x20   known    P = {p}[kN], L10 = 500\n\
         \x20   find     C_erf\n\
         \x20   checks   Haelt\n\
         \x20   optimize Lager\n\
         end\n\
"
    )
}

/// Abnahme 3: ohne `goal` ist die beste Zeile die erste zulässige in Aufzählreihenfolge;
/// die Liste bleibt in dieser Reihenfolge. Hält keine, gibt es keine beste, und die Zeile
/// mit der kleinsten Verletzung ist genannt.
#[test]
fn abnahme_3_erste_passende_zeile() {
    let m = lies_modell(&lager("2")).unwrap();
    let erste = liste(&m, "Wahl");
    let tabelle = m.auswahl(m.auswahl_id("Lager").unwrap()).unwrap();
    let nummern: Vec<usize> = erste.varianten().iter().map(Variante::nummer).collect();
    assert_eq!(nummern, [0, 1, 2, 3], "Aufzählreihenfolge");
    let zulaessig: Vec<bool> = erste.varianten().iter().map(Variante::zulaessig).collect();
    assert_eq!(zulaessig, [false, false, true, true]);
    let beste = erste.beste().unwrap();
    assert_eq!(beste.wahl(), [Achswert::Zeile(2)]);
    assert_eq!(tabelle.zeilenname(2), Some("6206"));
    assert!(beste.ergebnis().unwrap().ziel().is_none());

    let m = lies_modell(&lager("5")).unwrap();
    let keine = liste(&m, "Wahl");
    assert!(keine.varianten().iter().all(|v| !v.zulaessig()));
    assert!(keine.beste().is_none());
    let naechste = keine.kleinste_verletzung().unwrap();
    assert_eq!(naechste.wahl(), [Achswert::Zeile(3)]);
    assert!(naechste.ergebnis().unwrap().groesste_verletzung().unwrap() > 0.0);
}

/// Abnahme 4: dieselbe Tabelle in einem Baustein, zwei Teile, beide Tabellen unter
/// `optimize`: das Produkt beider Achsen, die beste Kombination die günstigste haltende.
#[test]
fn abnahme_4_tabelle_im_baustein() {
    let text = "quantity F_ges [N] 0.. \"Gesamtlast\"\n\
quantity F_l [N] 0..   \"Last links\"\n\
quantity F_r [N] 0..   \"Last rechts\"\n\
quantity k_l [1] 0..   \"Kosten links\"\n\
quantity k_r [1] 0..   \"Kosten rechts\"\n\
quantity K_ges [1] 0.. \"Gesamtkosten\"\n\
\n\
component Stab\n\
\x20   port F [N] 0..         \"Last\"\n\
\x20   port k [1] 0..         \"Kosten\"\n\
\n\
\x20   block Haelt: F <= F_zul\n\
\x20   variants Profil: F_zul [kN] 0.. \"Tragfähigkeit\", k\n\
\x20       klein:  10, 1\n\
\x20       mittel: 20, 2\n\
\x20       gross:  40, 5\n\
end\n\
\n\
part links: Stab (F = F_l, k = k_l)\n\
part rechts: Stab (F = F_r, k = k_r)\n\
\n\
block Aufteilung links:  F_l = 0.3*F_ges\n\
block Aufteilung rechts: F_r = 0.7*F_ges\n\
block Kosten:            K_ges = k_l + k_r\n\
\n\
question Paar\n\
\x20   known    F_ges = 30[kN]\n\
\x20   find     K_ges\n\
\x20   checks   links.Haelt, rechts.Haelt\n\
\x20   goal     K_ges min\n\
\x20   optimize links.Profil, rechts.Profil\n\
end\n\
";
    let m = lies_modell(text).unwrap();
    let liste = liste(&m, "Paar");
    assert_eq!(liste.kombinationen(), 9);
    assert_eq!(liste.achsen().len(), 2);
    let beste = liste.beste().unwrap();
    // links 9 kN: klein; rechts 21 kN: gross.
    assert_eq!(beste.wahl(), [Achswert::Zeile(0), Achswert::Zeile(2)]);
    nah(beste.ergebnis().unwrap().ziel().unwrap(), 6.0);
    assert_eq!(
        liste.varianten().iter().filter(|v| v.zulaessig()).count(),
        3
    );
}

/// Zeit: Werkstoff (3) mal Radzahl (8) mal Raddurchmesser (83 Zeilen) = 1 992 Kombinationen
/// am Kran, je mit stetiger Suche über Höhe und Breite. Läuft nur auf Wunsch
/// (`cargo test --release -- --ignored`), die Zeit steht im PR-Text.
#[test]
#[ignore = "Zeitmessung"]
fn zeit_2000_kombinationen_am_kran() {
    let mut rad = String::from("variants Rad: D_R [m] 0..\n");
    for k in 0..83 {
        writeln!(rad, "    r{k}: {}", 0.3 + 0.005 * f64::from(k)).unwrap();
    }
    let text = kran_mit("optimize   Werkstoff, n_R = 1..8, Rad", true)
        .replace(", D_R = 0.4[m]", "")
        .replace("quantity D_R ", "# D_R ")
        .replace("# Beispielkran aus", &format!("{rad}\n# Beispielkran aus"));
    let m = lies_modell(&text).unwrap();
    let beginn = std::time::Instant::now();
    let liste = liste(&m, "Probe");
    let zeit = beginn.elapsed();
    assert_eq!(liste.kombinationen(), 3 * 8 * 83);
    assert!(liste.vollstaendig());
    let zulaessig = liste.varianten().iter().filter(|v| v.zulaessig()).count();
    eprintln!(
        "{} Kombinationen in {zeit:?}, {zulaessig} zulässig, bestes {:?}",
        liste.kombinationen(),
        liste.beste().map(|v| v.wahl().to_vec())
    );
}

/// Abnahme 5 für `optimize`: über [`wirknetz_kern::GRENZE_AUFZAEHLEN`] Kombinationen ein
/// eigener Fehler mit Produkt und Achsen.
#[test]
fn suche_ueber_der_grenze() {
    let mut rad = String::from("variants Rad: D_R [m] 0..\n");
    for k in 0..84 {
        writeln!(rad, "    r{k}: {}", 0.3 + 0.005 * f64::from(k)).unwrap();
    }
    let text = kran_mit("optimize   Werkstoff, n_R = 1..8, Rad", true)
        .replace(", D_R = 0.4[m]", "")
        .replace("quantity D_R ", "# D_R ")
        .replace("# Beispielkran aus", &format!("{rad}\n# Beispielkran aus"));
    let m = lies_modell(&text).unwrap();
    let s = stellung(&m, "Probe");
    let geprueft = Struktur::neu(&m).pruefe(s.frage()).unwrap();
    let Err(fehler) = s.varianten(&geprueft).unwrap() else {
        panic!("über der Grenze")
    };
    let text = fehler.to_string();
    assert!(text.contains("2016") && text.contains("Rad (84)"), "{text}");
}

/// Hinter einer Teilmenge liest sich ein Glied als Zeile; ist es eine Tabelle oder Größe,
/// sagt der Hinweis das, und die Klick-Korrektur setzt es in eine eigene Zeile desselben
/// Worts. Danach ist die Frage stellbar.
#[test]
fn neue_achse_nach_teilmenge() {
    use wirknetz_kern::bibliothek::KeineQuelle;
    use wirknetz_kern::korrektur::Korrektur;
    use wirknetz_kern::quelltext::Quelltext;
    let text = FORMEN.replace(
        "    range Form, Werkstoff\n",
        "    range Werkstoff = Stahl, Titan, Form  # zwei Werkstoffe\n",
    );
    let q = Quelltext::lies(&text);
    let gelesen = q.modell();
    let hinweis = gelesen
        .hinweise
        .iter()
        .find(|h| {
            matches!(
                &h.ursache,
                Hinweisursache::Frage {
                    hindernis: Fragehindernis::NeueAchseNachTeilmenge { tabelle: true, .. },
                    ..
                }
            )
        })
        .unwrap_or_else(|| panic!("kein Hinweis: {:?}", gelesen.hinweise));
    assert!(
        hinweis.ursache.to_string().contains("Variantentabelle")
            || hinweis.ursache.to_string().contains("variant table")
    );
    let korrekturen = q
        .verzeichnis()
        .korrekturen_zu_hinweis(hinweis, &KeineQuelle);
    let [
        Korrektur::Ersetze {
            stelle, text: neu, ..
        },
    ] = korrekturen.as_slice()
    else {
        panic!("eine Ersetzung erwartet: {korrekturen:?}");
    };
    let mut zeilen: Vec<String> = text.lines().map(str::to_owned).collect();
    let zeile = &mut zeilen[stelle.zeile - 1];
    let vorn: String = zeile.chars().take(stelle.spalte - 1).collect();
    let hinten: String = zeile
        .chars()
        .skip(stelle.spalte - 1 + stelle.laenge)
        .collect();
    *zeile = format!("{vorn}{neu}{hinten}");
    let behoben = zeilen.join("\n") + "\n";
    assert!(
        behoben.contains("    range Werkstoff = Stahl, Titan\n    range Form  # zwei Werkstoffe\n"),
        "{behoben}"
    );
    let m = lies_modell(&behoben).unwrap();
    assert_eq!(liste(&m, "Vergleich").kombinationen(), 6);
}

/// Eine Tabelle als Spalte einer anderen: Aufgezählt wird nur die freie äußere, ihre Zeile
/// legt die inneren fest; die innere als Achse ist ein Fehler, der die äußere nennt.
#[test]
fn nur_freie_tabellen() {
    let modell = "\n\
\n\
\n\
quantity F [N] 0..\n\
variants Werkstoff: Re [MPa] 0..\n\
\x20   S235: 235\n\
\x20   S355: 355\n\
variants Form: A [mm^2] 0..\n\
\x20   Rohr:  10[mm]*t\n\
\x20   Platte: 20[mm]*t\n\
variants Ausführung: Form, Werkstoff, t [mm] 0..\n\
\x20   leicht: Rohr,   S355, 2\n\
\x20   schwer: Platte, S235, 10\n\
block Last: F = Re*A\n\
";
    let m = lies_modell(&format!(
        "{modell}question Alle\n    range Ausführung\n    find F\nend\n"
    ))
    .unwrap();
    let liste = liste(&m, "Alle");
    assert_eq!(liste.kombinationen(), 2);
    let f = m.groesse_id("F").unwrap();
    let werte: Vec<f64> = liste
        .varianten()
        .iter()
        .map(|v| v.ergebnis().unwrap().wert(f).unwrap())
        .collect();
    // leicht: 355 MPa · 10 mm · 2 mm; schwer: 235 MPa · 20 mm · 10 mm.
    nah(werte[0], 355e6 * 20e-6);
    nah(werte[1], 235e6 * 200e-6);

    let m = lies_modell(&format!(
        "{modell}question Innen\n    range Form\n    find F\nend\n"
    ))
    .unwrap();
    let h = hindernisse(&m, "Innen");
    assert!(
        h.iter().any(|h| matches!(
            h,
            Fragehindernis::Achse {
                fehler: AchsenFehler::Bestimmt { durch, .. }
            } if durch == "Ausführung"
        )),
        "{h:?}"
    );
}
