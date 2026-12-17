//! Eigenschaftstests an der Textgrenze des Kerns: Lesen, Formatieren und Einheiten dürfen
//! für keinen Text paniken; Formatieren ist idempotent, ändert das Gelesene nicht und
//! liefert Ersetzungen, die den alten Text in den neuen verwandeln.
//!
//! Die Eingaben sind die Dateien des Repositorys, durch wenige zufällige Änderungen
//! verfälscht (Zeichen einfügen, löschen, ersetzen, Stück löschen, Stück kopieren,
//! abschneiden) mit einem Alphabet aus Mehrbyte-Zeichen und Zeichen des Formats.
//!
//! Die Fallzahl ist klein und der Startwert fest, damit die CI schnell und stabil bleibt.
//! Von Hand: `WN_FAELLE=300000 cargo test -p wirknetz-kern --release --test eigenschaften`
//! (`WN_STARTWERT=…` wählt einen anderen Startwert). Was ein solcher Lauf findet, gehört als
//! gezielter Test in diese Datei, nicht in eine Regressionsdatei.
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::OnceLock;

use proptest::prelude::*;
use proptest::test_runner::{Config, RngAlgorithm, RngSeed};
use wirknetz_kern::formatieren::Ersetzung;
use wirknetz_kern::metadaten::Metadaten;
use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{Inhalt, Modell, lies_modell_alles_mit};

/// Zeichen und Wörter, die Fehler am ehesten auslösen: Mehrbyte-Zeichen, Leerraum, Zeilenenden
/// und die Schlüsselwörter und Satzzeichen des Formats.
const ALPHABET: &[&str] = &[
    "ä",
    "²",
    "·",
    "°",
    "⁻",
    "µ",
    "Δ",
    "é",
    "\u{301}",
    "\u{1F600}",
    "\u{feff}",
    "\0",
    "\t",
    "\n",
    "\r\n",
    "\r",
    " ",
    "(",
    ")",
    "[",
    "]",
    "{",
    "}",
    "\"",
    ":",
    ",",
    ";",
    "=",
    "^",
    "*",
    "/",
    "-",
    "+",
    ".",
    "..",
    "@",
    "±",
    "+-",
    "%",
    "0",
    "1e",
    "9",
    "e309",
    "_",
    "|",
    "<",
    ">",
    "#",
    "!",
    "quantity",
    "block",
    "component",
    "part",
    "end",
    "en",
    "variants",
    "cases",
    "steps",
    "curve",
    "field",
    "domain",
    "sketch",
    "question",
    "import",
    "point",
    "catalog",
    "symbol",
    "der",
    "integral",
    "de ",
    "en ",
];

/// Wörter für Einheiten.
const EINHEITEN: &[&str] = &[
    "N/mm^2",
    "MPa^0.5",
    "m^(1/3)",
    "1/min",
    "kg·m²",
    "°C",
    "µm",
    "m/s^2",
    "W/(m·K)",
    "1",
    "mm^-1",
    "kN·m",
    "rad/s",
    "Pa·s",
    "%",
    "ä",
    "²",
    "⁻¹",
    "·",
    "/",
    "^",
    "(",
    ")",
    "-",
    "0",
    "9",
    ".",
    "e",
    "\u{301}",
    "\u{1F600}",
    " ",
    "\0",
];

/// Die Dateien des Repositorys als Ausgangstexte.
fn dateien() -> &'static [(String, String)] {
    static DATEIEN: OnceLock<Vec<(String, String)>> = OnceLock::new();
    DATEIEN.get_or_init(|| {
        fn sammle(ordner: &std::path::Path, aus: &mut Vec<(String, String)>) {
            let mut pfade: Vec<_> = std::fs::read_dir(ordner)
                .unwrap()
                .map(|e| e.unwrap().path())
                .collect();
            pfade.sort();
            for pfad in pfade {
                if pfad.is_dir() {
                    sammle(&pfad, aus);
                } else if pfad.extension().is_some_and(|e| e == "wn") {
                    let text = std::fs::read_to_string(&pfad).unwrap();
                    aus.push((pfad.display().to_string(), text));
                }
            }
        }
        let wurzel = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut aus = Vec::new();
        for ordner in ["modelle", "pruefung/modelle", "bibliothek"] {
            sammle(&wurzel.join(ordner), &mut aus);
        }
        assert!(aus.len() > 20, "Dateien des Repositorys gefunden");
        aus
    })
}

/// Die Dateien, die ein Text mit `import` nutzen kann, unter ihrem Pfad ab der Wurzel.
fn quelle() -> &'static HashMap<String, String> {
    static QUELLE: OnceLock<HashMap<String, String>> = OnceLock::new();
    QUELLE.get_or_init(|| {
        let wurzel = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .canonicalize()
            .unwrap();
        dateien()
            .iter()
            .filter_map(|(pfad, text)| {
                let pfad = std::path::Path::new(pfad).canonicalize().ok()?;
                let relativ = pfad.strip_prefix(&wurzel).ok()?.display().to_string();
                Some((relativ.replace('\\', "/"), text.clone()))
            })
            .chain([(
                "bibliothek/stufe.wn".to_owned(),
                std::fs::read_to_string(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../pruefung/modelle/bibliothek/stufe.wn"
                ))
                .unwrap(),
            )])
            .collect()
    })
}

/// Entfernt aus einem Debug-Text die Stellen im Text (`Stelle { … }`, `Fundort { … }`), die sich
/// beim Formatieren verschieben dürfen.
fn ohne_stellen(text: &str) -> String {
    let mut aus = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = [
        "Stelle {",
        "Fundort {",
        "Textspanne {",
        "Textort {",
        "Spanne {",
        "Zeilenort {",
    ]
    .iter()
    .filter_map(|w| rest.find(w))
    .min()
    {
        aus.push_str(rest.get(..i).unwrap());
        let ab = rest.get(i..).unwrap();
        let mut tiefe = 0_usize;
        let mut ende = ab.len();
        for (k, z) in ab.char_indices() {
            match z {
                '{' => tiefe += 1,
                '}' => {
                    tiefe -= 1;
                    if tiefe == 0 {
                        ende = k + 1;
                        break;
                    }
                }
                _ => {}
            }
        }
        rest = ab.get(ende..).unwrap();
    }
    aus.push_str(rest);
    // Zeilennummern (`zeile: 18`) verschieben sich mit dem Text.
    let mut ohne = String::with_capacity(aus.len());
    let mut rest = aus.as_str();
    while let Some(i) = rest.find("zeile: ") {
        let (vor, nach) = rest.split_at(i + "zeile: ".len());
        ohne.push_str(vor);
        rest = nach.trim_start_matches(|z: char| z.is_ascii_digit());
    }
    ohne.push_str(rest);
    // Ein fehlerhafter Eintrag einer gespeicherten Frage hält seinen Text in der Meldung
    // (`hindernis: … { name: "…" }`); der ist Fehlertext und kein Modell: Er bleibt aus dem
    // Vergleich, die Art des Hindernisses nicht.
    let marke = "hindernis: ";
    let mut fertig = String::with_capacity(ohne.len());
    let mut rest = ohne.as_str();
    while let Some(i) = rest.find(marke) {
        let (vor, nach) = rest.split_at(i + marke.len());
        fertig.push_str(vor);
        let art_ende = nach.find(" {").unwrap_or(nach.len());
        let (art, nach) = nach.split_at(art_ende);
        fertig.push_str(art);
        // Der Rest des Hindernisses reicht bis zur Klammer der Meldung davor: `} } }`.
        rest = nach
            .find(" } }")
            .map_or("", |k| nach.get(k..).unwrap_or(""));
    }
    fertig.push_str(rest);
    // Der Name eines Zusatzblocks ist die Zeile, wie sie steht; sein Leerraum darf sich ändern.
    let marke = "Zusatzblock { name: \"";
    let (mut aus, mut rest) = (String::with_capacity(fertig.len()), fertig.as_str());
    while let Some(i) = rest.find(marke) {
        let (vor, nach) = rest.split_at(i + marke.len());
        aus.push_str(vor);
        let ende = nach.find('"').unwrap_or(nach.len());
        let (name, nach) = nach.split_at(ende);
        aus.push_str(
            &name
                .replace("\\t", " ")
                .replace("\\r", " ")
                .replace("\\n", " ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
        );
        rest = nach;
    }
    aus.push_str(rest);
    // Ebenso sein Formeltext, den der Formatierer mit dem Leerraum der Regeln schreibt.
    let marke = "formel: \"";
    let (mut fertig, mut rest) = (String::with_capacity(aus.len()), aus.as_str());
    while let Some(i) = rest.find(marke) {
        let (vor, nach) = rest.split_at(i + marke.len());
        fertig.push_str(vor);
        let ende = nach.find('"').unwrap_or(nach.len());
        let (text, nach) = nach.split_at(ende);
        fertig.push_str(
            &text
                .replace("\\t", "")
                .replace("\\r", "")
                .replace("\\n", "")
                .split_whitespace()
                .collect::<String>(),
        );
        rest = nach;
    }
    fertig.push_str(rest);
    fertig
}

/// Die Umgebung des ersten Unterschieds zweier Texte, kurz.
fn unterschied(a: &str, b: &str) -> String {
    let k = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    let um = |g: &str| -> String { g.chars().skip(k.saturating_sub(80)).take(200).collect() };
    format!("{:?} gegen {:?}", um(a), um(b))
}

/// Sortiert die Einträge von Abbildungen und Mengen im Debug-Text (`{G1: 2, G0: 3}`), deren
/// Reihenfolge nicht festliegt. Strukturen (`Name { … }`) bleiben, wie sie sind.
fn geordnet(text: &str) -> String {
    let z: Vec<char> = text.chars().collect();
    let mut aus = String::new();
    let mut i = 0;
    while let Some(&c) = z.get(i) {
        let struktur = i >= 2
            && z.get(i - 1) == Some(&' ')
            && z.get(i - 2)
                .is_some_and(|v| v.is_alphanumeric() || *v == '_');
        if c != '{' || struktur || z.get(i + 1) == Some(&'}') {
            aus.push(c);
            i += 1;
            continue;
        }
        let (mut tiefe, mut j, mut in_text, mut anfang) = (0_i32, i, false, i + 1);
        let mut eintraege: Vec<String> = Vec::new();
        while let Some(&d) = z.get(j) {
            match d {
                '\\' if in_text => j += 1,
                '"' => in_text = !in_text,
                '{' | '[' | '(' if !in_text => tiefe += 1,
                '}' | ']' | ')' if !in_text => {
                    tiefe -= 1;
                    if tiefe == 0 {
                        eintraege.push(z.get(anfang..j).unwrap().iter().collect());
                        break;
                    }
                }
                ',' if !in_text && tiefe == 1 => {
                    eintraege.push(z.get(anfang..j).unwrap().iter().collect());
                    anfang = j + 1;
                }
                _ => {}
            }
            j += 1;
        }
        let mut eintraege: Vec<String> = eintraege.iter().map(|e| geordnet(e.trim())).collect();
        eintraege.sort();
        aus.push('{');
        aus.push_str(&eintraege.join(", "));
        aus.push('}');
        i = j + 1;
    }
    aus
}

/// Ein Modell als Vergleichstext ohne Stellen (wie in `formatieren.rs`).
fn gestalt(m: &Modell, meta: &Metadaten) -> String {
    let mut s = String::new();
    for (_, g) in m.groessen().iter() {
        writeln!(s, "{g:?}").unwrap();
    }
    for (_, b) in m.bloecke().iter() {
        let inhalt = match b.inhalt() {
            Inhalt::Faelle(f) => {
                let faelle: Vec<String> = f
                    .faelle()
                    .iter()
                    .map(|x| format!("{:?} {:?} {:?}", x.bedingung(), x.links(), x.rechts()))
                    .collect();
                format!("{:?} {faelle:?}", f.stufentabelle())
            }
            andere => format!("{andere:?}"),
        };
        writeln!(s, "{} {inhalt}", b.name()).unwrap();
    }
    for (_, a) in m.auswahlen().iter() {
        writeln!(s, "{a:?}").unwrap();
    }
    for p in m.punkte() {
        writeln!(s, "{p:?}").unwrap();
    }
    for (_, d) in m.datenreihen().iter() {
        writeln!(s, "{d:?}").unwrap();
    }
    writeln!(s, "{:?}", m.kataloge()).unwrap();
    // Fragen, Werkzeuge, Anschlüsse, Teile und was sonst der Quelltext je Element hält.
    writeln!(s, "{:?}", m.fragen()).unwrap();
    writeln!(s, "{:?}", m.werkzeuge()).unwrap();
    writeln!(s, "{:?}", m.anschlussarten()).unwrap();
    writeln!(s, "{:?}", m.buendel()).unwrap();
    writeln!(s, "{:?}", m.gruppen()).unwrap();
    writeln!(s, "{:?}", m.ketten()).unwrap();
    // Die Beschreibung eines Skizzenplatzes ist die Zeile, wie sie steht; ihr Leerraum
    // darf sich ändern.
    let plaetze = format!("{:?}", m.skizzenplaetze())
        .replace("\\t", " ")
        .replace("\\r", " ")
        .replace("\\n", " ");
    writeln!(
        s,
        "{}",
        plaetze.split_whitespace().collect::<Vec<_>>().join(" ")
    )
    .unwrap();
    writeln!(s, "{:?}", m.abtastungen()).unwrap();
    for (_, t) in m.teile().iter() {
        writeln!(s, "{t:?}").unwrap();
    }
    // Platz, Metadaten und Blöcke der Behälter, ohne die Zeile; in einer festen Reihenfolge,
    // denn der Formatierer ordnet die Blöcke neu.
    let mut anhaenge: Vec<String> = meta
        .knoten
        .iter()
        .map(|k| format!("{} {} {:?}", k.wort, k.name, k.anhang))
        .collect();
    // Ein leerer Block `{}` trägt nichts; der Formatierer lässt ihn weg.
    anhaenge.extend(
        meta.behaelter
            .iter()
            .map(|b| format!("Behälter {:?} {:?}", b.behaelter, b.block))
            .filter(|t| !t.ends_with("Block { paare: [] }")),
    );
    anhaenge.sort();
    writeln!(s, "{anhaenge:#?}").unwrap();
    for (_, b) in m.bausteine().iter() {
        let innen = b.beschreibung();
        writeln!(
            s,
            "component {} {:?} {:?}",
            b.name(),
            b.symbol(),
            b.beispiele()
        )
        .unwrap();
        for t in innen.teile().iter() {
            writeln!(s, "  {t:?}").unwrap();
        }
        for (_, a) in innen.auswahlen().iter() {
            writeln!(s, "  {a:?}").unwrap();
        }
        writeln!(s, "  {:?}", innen.kataloge()).unwrap();
        writeln!(s, "  {:?}", innen.punkte()).unwrap();
        for (_, g) in innen.groessen().iter() {
            writeln!(s, "  {g:?}").unwrap();
        }
        for (_, b) in innen.bloecke().iter() {
            writeln!(s, "  {}", b.name()).unwrap();
        }
    }
    // `-0` und `0` sind dieselbe Zahl; der Block schreibt `0`.
    let s = ["-0.0)", "-0.0,", "-0.0]", "-0.0 ", "-0.0}"]
        .iter()
        .fold(s, |s, w| s.replace(w, &w.replacen("-0.0", "0.0", 1)));
    // Der Name einer Formel ohne eigenen Namen ist ihr Text (`L= 0`); der Formatierer setzt
    // darin den Leerraum um `=`.
    let s = s.replace(" = ", "=").replace("= ", "=").replace(" =", "=");
    geordnet(&ohne_stellen(&s))
}

/// Byte eines Orts (Zeile und Spalte ab 1, in Zeichen) im Text; `None` für einen Ort, den es
/// nicht gibt.
fn byte(text: &str, zeile: usize, spalte: usize) -> Option<usize> {
    let anfang: usize = text
        .split_inclusive('\n')
        .take(zeile.checked_sub(1)?)
        .map(str::len)
        .sum();
    if zeile > text.split_inclusive('\n').count() + 1 {
        return None;
    }
    let rest = text.get(anfang..)?;
    let zeile_bis = rest.find('\n').map_or(rest.len(), |i| i + 1);
    let rest = rest.get(..zeile_bis)?;
    let zeichen = spalte.checked_sub(1)?;
    if zeichen > rest.chars().count() {
        return None;
    }
    Some(
        anfang
            + rest
                .char_indices()
                .nth(zeichen)
                .map_or(rest.len(), |(i, _)| i),
    )
}

/// Wendet die Ersetzungen auf den alten Text an; `Err` bei verletzter Zusage.
fn angewandt(text: &str, ersetzungen: &[Ersetzung]) -> Result<String, String> {
    let mut neu = String::new();
    let mut bisher = 0;
    for e in ersetzungen {
        let von = byte(text, e.spanne.von.zeile, e.spanne.von.spalte)
            .ok_or_else(|| format!("Anfang außerhalb des Texts: {e:?}"))?;
        let bis = byte(text, e.spanne.bis.zeile, e.spanne.bis.spalte)
            .ok_or_else(|| format!("Ende außerhalb des Texts: {e:?}"))?;
        if !(bisher <= von && von <= bis) {
            return Err(format!("nicht aufsteigend oder überlappend: {e:?}"));
        }
        neu.push_str(text.get(bisher..von).ok_or("keine Zeichengrenze")?);
        neu.push_str(&e.text);
        bisher = bis;
    }
    neu.push_str(text.get(bisher..).ok_or("keine Zeichengrenze")?);
    Ok(neu)
}

/// Prüft die Eigenschaften 1, 2, 3 und 5 für einen Text.
fn pruefe(text: &str) -> Result<(), TestCaseError> {
    // Lesen ohne und mit Quelle, das Modell mit allen Fehlern.
    let _ = Quelltext::lies(text).formatiert();
    let _ = wirknetz_kern::lies_modell_alles(text);
    let quell = Quelltext::lies_mit(text, quelle());
    let vorher = quell.modell();
    let f = quell.formatiert();
    // 5: Ersetzungen.
    match angewandt(text, &f.ersetzungen) {
        Ok(neu) => prop_assert_eq!(&neu, &f.text, "Ersetzungen führen zum neuen Text"),
        Err(grund) => prop_assert!(false, "Ersetzungen: {}", grund),
    }
    // 3: dieselben Fehler und dasselbe Modell.
    let q2 = Quelltext::lies_mit(&f.text, quelle());
    let nachher = q2.modell();
    let arten = |g: &wirknetz_kern::Gelesen| -> Vec<String> {
        g.fehler.iter().map(|e| format!("{:?}", e.art)).collect()
    };
    if arten(&vorher) != arten(&nachher) {
        let ursachen = |g: &wirknetz_kern::Gelesen| -> Vec<String> {
            g.fehler
                .iter()
                .map(|e| format!("{:?}", e.ursache))
                .collect()
        };
        let (v, n) = (ursachen(&vorher), ursachen(&nachher));
        let k = v.iter().zip(&n).position(|(a, b)| a != b);
        prop_assert!(
            false,
            "Fehler nach dem Formatieren: {} statt {}, erster Unterschied {:?} gegen {:?}",
            n.len(),
            v.len(),
            k.and_then(|k| v.get(k)),
            k.and_then(|k| n.get(k)),
        );
    }
    prop_assert_eq!(vorher.modell.is_some(), nachher.modell.is_some());
    if let (Some(a), Some(b)) = (&vorher.modell, &nachher.modell) {
        let (ga, gb) = (
            gestalt(a, &vorher.metadaten),
            gestalt(b, &nachher.metadaten),
        );
        if ga != gb {
            prop_assert!(
                false,
                "Modell nach dem Formatieren, erster Unterschied: {}",
                unterschied(&ga, &gb)
            );
        }
    }
    // 2: idempotent, und ohne weitere Ersetzungen.
    let wieder = q2.formatiert();
    prop_assert_eq!(&wieder.text, &f.text, "idempotent");
    prop_assert!(wieder.ersetzungen.is_empty(), "{:?}", wieder.ersetzungen);
    Ok(())
}

/// Eine Änderung: Art, Ort und Größen als rohe Zahlen; erst beim Anwenden werden sie auf den
/// Text bezogen, damit das Schrumpfen kleine Änderungen findet.
#[derive(Debug, Clone)]
struct Aenderung {
    art: u8,
    ort: usize,
    laenge: usize,
    ziel: usize,
}

fn aenderung() -> impl Strategy<Value = Aenderung> {
    (0u8..6, any::<u32>(), 0usize..80, any::<u32>()).prop_map(|(art, ort, laenge, ziel)| {
        Aenderung {
            art,
            ort: ort as usize,
            laenge,
            ziel: ziel as usize,
        }
    })
}

fn aendere(text: &str, aenderungen: &[Aenderung]) -> String {
    let mut c: Vec<char> = text.chars().collect();
    for a in aenderungen {
        let i = a.ort % (c.len() + 1);
        let wort = ALPHABET.get(a.ziel % ALPHABET.len()).copied().unwrap_or("");
        match a.art {
            0 => {
                let rest = c.split_off(i);
                c.extend(wort.chars());
                c.extend(rest);
            }
            1 => {
                if i < c.len() {
                    c.remove(i);
                }
            }
            2 => {
                let j = (i + a.laenge).min(c.len());
                c.drain(i..j);
            }
            3 => c.truncate(i),
            4 => {
                let j = (i + a.laenge).min(c.len());
                let stueck: Vec<char> = c.get(i..j).unwrap_or_default().to_vec();
                let k = a.ziel % (c.len() + 1);
                let rest = c.split_off(k);
                c.extend(stueck);
                c.extend(rest);
            }
            _ => {
                if let (Some(z), Some(neu)) = (c.get_mut(i), wort.chars().next()) {
                    *z = neu;
                }
            }
        }
    }
    c.into_iter().collect()
}

fn faelle(standard: u32) -> Config {
    let faelle = std::env::var("WN_FAELLE")
        .ok()
        .and_then(|f| f.parse().ok())
        .unwrap_or(standard);
    let start = std::env::var("WN_STARTWERT")
        .ok()
        .and_then(|f| f.parse().ok())
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    Config {
        cases: faelle,
        rng_algorithm: RngAlgorithm::ChaCha,
        rng_seed: RngSeed::Fixed(start),
        failure_persistence: None,
        max_shrink_iters: 2000,
        ..Config::default()
    }
}

proptest! {
    #![proptest_config(faelle(120))]

    /// 1, 2, 3, 5 für verfälschte Dateien des Repositorys.
    #[test]
    fn verfaelschte_dateien(
        datei in 0..dateien().len(),
        aenderungen in prop::collection::vec(aenderung(), 1..=4),
    ) {
        let text = aendere(&dateien()[datei].1, &aenderungen);
        pruefe(&text)?;
    }
}

proptest! {
    #![proptest_config(faelle(400))]

    /// 1, 2, 3, 5 für Texte, die nur aus Wörtern des Formats bestehen.
    #[test]
    fn zufaellige_woerter(woerter in prop::collection::vec(0..ALPHABET.len(), 0..60)) {
        let text: String = woerter.iter().map(|i| ALPHABET[*i]).collect();
        pruefe(&text)?;
    }

    /// 1 für Einheiten: kein Text lässt den Leser der Einheiten paniken.
    #[test]
    fn einheiten_ohne_panik(
        woerter in prop::collection::vec(0..EINHEITEN.len(), 0..12),
        seed in 0..EINHEITEN.len(),
        aenderungen in prop::collection::vec(aenderung(), 0..=3),
    ) {
        let frei: String = woerter.iter().map(|i| EINHEITEN[*i]).collect();
        let _ = wirknetz_einheit::lies(&frei);
        let verfaelscht = aendere(EINHEITEN[seed], &aenderungen);
        let _ = wirknetz_einheit::lies(&verfaelscht);
    }
}

/// 4: Die unverfälschten Dateien lesen sich nach dem Schreiben als dasselbe Modell, ebenso
/// ihre formatierte Fassung, und das Formatieren ist idempotent.
#[test]
fn unveraenderte_dateien() {
    for (pfad, text) in dateien() {
        let q = Quelltext::lies_mit(text, quelle());
        assert_eq!(
            &q.schreibe(),
            text,
            "{pfad}: Schreiben gibt den Text zurück"
        );
        let a = lies_modell_alles_mit(text, quelle());
        let b = lies_modell_alles_mit(&q.schreibe(), quelle());
        assert_eq!(a.fehler.len(), b.fehler.len(), "{pfad}");
        if let (Some(x), Some(y)) = (&a.modell, &b.modell) {
            let (gx, gy) = (gestalt(x, &a.metadaten), gestalt(y, &b.metadaten));
            assert!(gx == gy, "{pfad}: {}", unterschied(&gx, &gy));
        }
        if let Err(e) = pruefe(text) {
            panic!("{pfad}: {e}");
        }
    }
}

/// Fund der Eigenschaftstests (Probelauf): Fehlt einem Baustein das `end`, ordnete der
/// Formatierer seinen Block `{symbol: …}` dem nächsten Baustein zu und vertauschte beim
/// nächsten Lauf die Symbolzeilen. Der Block bleibt jetzt, wo er steht.
#[test]
fn block_ohne_end_wandert_nicht() {
    let text = "component A\n    quantity T0 [K] de \"a\" en \"a\"\n\n    {\n        symbol: [\n            rect(-40, -30, 40, 30)\n        ]\n    }\nen\n\ncomponent B\n    quantity Q0 [W] de \"b\" en \"b\"\n\n    {\n        symbol: [\n            line(-60, 0, 40, 0)\n        ]\n    }\nend\n";
    let eins = Quelltext::lies(text).formatiert().text;
    let zwei = Quelltext::lies(&eins).formatiert().text;
    let drei = Quelltext::lies(&zwei).formatiert().text;
    assert_eq!(eins, zwei);
    assert_eq!(zwei, drei);
    let (a, b) = eins.split_once("component B").unwrap();
    assert!(a.contains("rect(") && !a.contains("line("), "{eins}");
    assert!(b.contains("line(") && !b.contains("rect("), "{eins}");
    pruefe(text).unwrap();
}

/// Fund (Lauf mit 300.000 Fällen): Ein einzelnes `\r` am Ende der Datei bekam beim Formatieren
/// das `\n` angehängt; das neue `\r\n` machte beim nächsten Lauf aus allen Zeilenenden `\r\n`.
#[test]
fn einzelnes_cr_am_ende_ist_stabil() {
    pruefe("ä\n\nä\r").unwrap();
    pruefe("a\r").unwrap();
}

/// Fund (Lauf mit 300.000 Fällen): Ein Block, der schon am Ende der Datei oder vor `end`
/// steht, wurde als Ersetzung gemeldet, die den Text nicht ändert (jeder Lauf von Neuem).
#[test]
fn block_an_seinem_platz_ist_keine_ersetzung() {
    let text = "(component R\n    quantity R [Ohm] 0.. de \"w\" en \"w\"\n\n    {\n        symbol: [\n            rect(-50, -15, 50, 15)\n        ]\n    }\nend\n";
    let eins = Quelltext::lies(text).formatiert();
    let zwei = Quelltext::lies(&eins.text).formatiert();
    assert_eq!(zwei.text, eins.text);
    assert!(zwei.ersetzungen.is_empty(), "{:?}", zwei.ersetzungen);
    pruefe(text).unwrap();
}

/// Fund (Lauf mit 300.000 Fällen): Zwei Blöcke in einem Baustein tauschten bei jedem
/// Formatieren die Plätze.
#[test]
fn zwei_bloecke_behalten_ihre_reihenfolge() {
    let text = "component R\n    quantity R [Ohm] 0.. de \"w\" en \"w\"\n\n    {pin: 1, 2}\n    {symbol: [rect(-50, -15, 50, 15)]}\nend\n";
    let eins = Quelltext::lies(text).formatiert().text;
    let (pin, symbol) = (eins.find("{pin").unwrap(), eins.find("symbol").unwrap());
    assert!(pin < symbol, "{eins}");
    pruefe(text).unwrap();
}

/// Fund (Lauf mit 300.000 Fällen): Der Block der Datei wanderte ans Ende hinter einen
/// Abschnitt ohne `end` und gehörte danach zu diesem (neuer Lesefehler).
#[test]
fn block_der_datei_wandert_nicht_hinter_offenen_abschnitt() {
    let text = "{\n    symbol: [\n        rect(-50, -15, 50, 15)\n    ]\n}\n\nquestion\n";
    pruefe(text).unwrap();
    let text = "{\n    symbol: [\n        rect(-50, -15, 50, 15)\n    ]\n}\n\ncomponent A\n";
    pruefe(text).unwrap();
}

/// Fund (Lauf mit 300.000 Fällen): Der Block der Datei wanderte hinter einen Abschnitt mit
/// Lesefehler und gehörte danach zu diesem (neuer Lesefehler).
#[test]
fn block_der_datei_wandert_nicht_hinter_fehlerhaften_abschnitt() {
    let text = "{\n    symbol: [\n        rect(-50, -15, 50, 15)\n    ]\n}\n\nquestion Q\n    find nichts\n    start P\nend\n";
    pruefe(text).unwrap();
}

/// Fund (Lauf mit 300.000 Fällen): Leerraum in der Einheit einer Zahl (`kg\t/m^3`) fiel beim
/// Formatieren weg, das Modell hielt danach einen anderen Text der Einheit.
#[test]
fn einheit_in_klammern_bleibt_zeichengenau() {
    let text =
        "quantity a [kg] 0.. \"a\"\nquantity b [kg] 0.. \"b\"\nblock B: b = 7850[kg\t/m^3] * a\n";
    pruefe(text).unwrap();
    assert!(
        Quelltext::lies(text)
            .formatiert()
            .text
            .contains("[kg\t/m^3]")
    );
}

/// Fund (Lauf mit 300.000 Fällen): Aus `balance ,, a | b` machte das Formatieren `balance,,`;
/// der Leser trennt das Schlüsselwort am Leerraum und las die Zeile danach als Fehler.
#[test]
fn leerraum_hinter_dem_schluesselwort_der_waage_bleibt() {
    let text = "quantity a [1] \"a\"\nquantity b [1] \"b\"\nblock W: balance ,, a | b\n";
    pruefe(text).unwrap();
}

/// Fund (Lauf mit 300.000 Fällen): `upto : 3` (ohne Grenze) wurde zu `upto:   3`, einer
/// unbekannten Zeile statt des alten Fehlers.
#[test]
fn schluesselwort_ohne_argument_behaelt_den_leerraum_vor_dem_doppelpunkt() {
    let text = "quantity q [1] 0.. \"Last\"\nquantity f [1] 0.. \"Faktor\"\nsteps F: f over q\n    upto 1: 2\n    upto : 3\n";
    pruefe(text).unwrap();
    let text = "quantity q [1] 0.. \"Last\"\nquantity f [1] 0.. \"Faktor\"\ncases F: f\n    if : 2\n    else: 3\n";
    pruefe(text).unwrap();
}

/// Fund (Lauf mit 300.000 Fällen): `2+-10` in einer Zelle (Streuung) wurde zu `2 + -10`
/// (Summe), und das Modell hielt danach einen anderen Wert.
#[test]
fn streuung_mit_plus_minus_bleibt_zusammen() {
    let text = "variants W: E [GPa] 0.. \"E\", rho [kg/m^3] 0.. \"d\"\n    Stahl: 2+-10, 7850\n    Alu:   70, 2700\n";
    pruefe(text).unwrap();
    assert!(Quelltext::lies(text).formatiert().text.contains("2+-10"));
}

/// Fund (Lauf mit 300.000 Fällen): `scaling *A^-1` wurde zu `scaling*A^-1`, und der Leser
/// trennt das Schlüsselwort am Leerraum.
#[test]
fn leerraum_hinter_scaling_bleibt() {
    let text = "quantity A [m^2] 0.. \"A\"\nquantity g [N/m] 0.. \"g\"\nblock S: scaling *A^-1\n";
    pruefe(text).unwrap();
    assert!(
        Quelltext::lies(text)
            .formatiert()
            .text
            .contains("scaling *A^-1")
    );
}

/// Fund (Lauf mit 300.000 Fällen): Hat die Datei Lesefehler, bleibt der Block der Datei, wo er
/// steht; hinter einem unklaren Aufbau gehörte er sonst zu einem anderen Abschnitt.
#[test]
fn block_der_datei_bleibt_bei_lesefehlern() {
    let text = "{\n    symbol: [\n        rect(-50, -15, 50, 15)\n    ]\n}\n\nquestion Q\ncomponent\n    start P\nend\n";
    pruefe(text).unwrap();
}

/// Fund (Lauf mit 300.000 Fällen): Aus `= a -ea "…"` machte das Formatieren `= a - ea "…"`;
/// der Leser nimmt ein Wort aus zwei Buchstaben vor der Beschreibung dann als Sprachkennung.
#[test]
fn formel_endet_nicht_in_einer_sprachkennung() {
    let text =
        "quantity ea [1] \"e\"\nquantity a [1] \"a\"\nquantity b [1] = a -ea \"Beschreibung\"\n";
    pruefe(text).unwrap();
}

/// Fund (Lauf mit 300.000 Fällen): Aus `0+02: 300` in einer Kurve wurde `0 + 02: 300`, und der
/// Leser nahm die Zeile nicht mehr als Punkt der Kurve.
#[test]
fn kurvenpunkt_mit_plus_behaelt_seine_gestalt() {
    let text = "quantity s [m] 0..1 \"s\"\nquantity F [N] 0..9 \"F\"\ncurve K: F over s\n    0: 0\n    0+2: 3\n";
    pruefe(text).unwrap();
}

/// Fund (Lauf mit 300.000 Fällen): Ein Kopf `variants …,` mit Komma am Ende verlor es beim
/// Formatieren, und die nächste Zeile gehörte nicht mehr zu ihm.
#[test]
fn kopf_mit_komma_am_ende_bleibt() {
    let text = "variants W: E [GPa] 0.. \"E\",\n  rho [kg/m^3] 0.. \"d\"\n    Stahl: 210, 7850\n";
    pruefe(text).unwrap();
    let text =
        "variants W: E [GPa] 0.. \"E\",\nblock  rho [kg/m^3] 0.. \"d\"\n    Stahl: 210, 7850\n";
    pruefe(text).unwrap();
}

/// Fund (Lauf mit erweitertem Vergleich): `checks Nachweis  Beulen` (zwei Leerzeichen) wurde
/// zu `Nachweis Beulen` und fand danach die Gruppe, die es vorher nicht fand.
#[test]
fn nachweisname_behaelt_seinen_leerraum() {
    let text = "quantity a [1] \"a\"\nquantity b [1] \"b\"\nblock Nachweis Beulen: a <= b\nquestion F\n    known a = 1[1]\n    checks Nachweis  Beulen\nend\n";
    pruefe(text).unwrap();
}

/// Fund (Lauf mit erweitertem Vergleich): Im Symbol wurde `1e-100` beim Formatieren zu `0`.
#[test]
fn kleine_zahl_im_symbol_bleibt() {
    let text =
        "component A\n    quantity T [K] \"a\"\n\n    {symbol: [line(1e-100, 0, 5, 0)]}\nend\n";
    pruefe(text).unwrap();
}
