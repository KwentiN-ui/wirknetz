//! M19 Teil 1a: Formatieren. Der formatierte Text liest sich als dasselbe Modell, zweimal
//! formatiert ist einmal formatiert, und die Ersetzungen führen vom alten zum neuen Text.
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use std::collections::HashMap;
use std::fmt::Write as _;
use std::time::Instant;

use wirknetz_kern::formatieren::Ersetzung;
use wirknetz_kern::quelltext::{Elementart, Quelltext};
use wirknetz_kern::{Inhalt, Modell};

const STUFE: &str = include_str!("../../pruefung/modelle/bibliothek/stufe.wn");
const MESSGERAET: &str = include_str!("../../modelle/messgeraet.wn");

fn quelle() -> HashMap<String, String> {
    HashMap::from([("bibliothek/stufe.wn".to_owned(), STUFE.to_owned())])
}

fn dateien() -> Vec<(String, String)> {
    let wurzel = env!("CARGO_MANIFEST_DIR");
    let mut dateien = Vec::new();
    for ordner in [
        "../modelle",
        "../pruefung/modelle",
        "../pruefung/modelle/bibliothek",
    ] {
        let mut pfade: Vec<_> = std::fs::read_dir(format!("{wurzel}/{ordner}"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "wn"))
            .collect();
        pfade.sort();
        for pfad in pfade {
            let text = std::fs::read_to_string(&pfad).unwrap();
            dateien.push((pfad.display().to_string(), text));
        }
    }
    dateien
}

/// Ein Modell als Vergleichstext ohne Stellen: Größen, Blöcke, Auswahlen, Kataloge, Punkte,
/// Datenreihen, Teile und die Beschreibungen der Bausteine.
fn gestalt(m: &Modell) -> String {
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
    for (_, b) in m.bausteine().iter() {
        let innen = b.beschreibung();
        writeln!(s, "component {}", b.name()).unwrap();
        for (_, g) in innen.groessen().iter() {
            writeln!(s, "  {g:?}").unwrap();
        }
        for (_, b) in innen.bloecke().iter() {
            writeln!(s, "  {}", b.name()).unwrap();
        }
    }
    s
}

/// Byte eines Orts im Text.
fn byte(text: &str, zeile: usize, spalte: usize) -> usize {
    let anfang: usize = text
        .split_inclusive('\n')
        .take(zeile - 1)
        .map(str::len)
        .sum();
    let rest = text.get(anfang..).unwrap();
    anfang
        + rest
            .char_indices()
            .nth(spalte - 1)
            .map_or(rest.len(), |(i, _)| i)
}

fn angewandt(text: &str, ersetzungen: &[Ersetzung]) -> String {
    let mut neu = String::new();
    let mut bisher = 0;
    for e in ersetzungen {
        let von = byte(text, e.spanne.von.zeile, e.spanne.von.spalte);
        let bis = byte(text, e.spanne.bis.zeile, e.spanne.bis.spalte);
        assert!(bisher <= von && von <= bis, "aufsteigend, ohne Überlappung");
        neu.push_str(text.get(bisher..von).unwrap());
        neu.push_str(&e.text);
        bisher = bis;
    }
    neu.push_str(text.get(bisher..).unwrap());
    neu
}

#[test]
fn alle_modelle_gleich_und_idempotent() {
    for (pfad, text) in dateien() {
        let q = Quelltext::lies_mit(&text, &quelle());
        let vorher = q.modell();
        let f = q.formatiert();
        assert_eq!(
            angewandt(&text, &f.ersetzungen),
            f.text,
            "{pfad}: Ersetzungen"
        );
        let q2 = Quelltext::lies_mit(&f.text, &quelle());
        let nachher = q2.modell();
        assert_eq!(vorher.fehler.len(), nachher.fehler.len(), "{pfad}");
        if let (Some(a), Some(b)) = (&vorher.modell, &nachher.modell) {
            assert_eq!(gestalt(a), gestalt(b), "{pfad}\n{}", f.text);
        }
        let wieder = q2.formatiert();
        assert_eq!(wieder.text, f.text, "{pfad}: idempotent");
        assert!(wieder.ersetzungen.is_empty(), "{pfad}");
        assert!(
            f.text.ends_with('\n') && !f.text.ends_with("\n\n"),
            "{pfad}"
        );
        assert!(
            !f.text.contains(" \n") && !f.text.contains("\n\n\n"),
            "{pfad}"
        );
        if std::env::var("ZEIGE").is_ok_and(|z| pfad.contains(&z)) {
            println!("=== {pfad}\n{}", f.text);
        }
    }
}

#[test]
fn abnahme_gleich_und_idempotent() {
    let wurzel = env!("CARGO_MANIFEST_DIR");
    for name in [
        "modelle/getriebe_kette.wn",
        "pruefung/modelle/kran_frueh.wn",
        "modelle/messgeraet_nachweise.wn",
        "modelle/kran_katalog.wn",
    ] {
        let text = std::fs::read_to_string(format!("{wurzel}/../{name}")).unwrap();
        let f = Quelltext::lies(&text).formatiert();
        let vorher = wirknetz_kern::lies_modell(&text).unwrap();
        let nachher = wirknetz_kern::lies_modell(&f.text).unwrap();
        assert_eq!(gestalt(&vorher), gestalt(&nachher), "{name}");
        assert_eq!(Quelltext::lies(&f.text).formatiert().text, f.text, "{name}");
    }
}

/// `messgeraet.wn` von Hand verstellt: Tabulatoren, doppelte Leerzeilen, krumme Spalten,
/// Leerraum am Zeilenende, `\r\n`.
fn verstellt() -> String {
    let mut text = String::from("\r\n\r\n");
    for zeile in MESSGERAET.lines() {
        let zeile = if let Some(rest) = zeile.strip_prefix("quantity ") {
            let (name, rest) = rest.split_once(' ').unwrap();
            format!("quantity\t{name} {}", rest.trim_start().replace("  ", " "))
        } else if let Some(rest) = zeile.strip_prefix("block ") {
            let (name, formel) = rest.split_once(':').unwrap();
            let formel = formel.trim().replace(" = ", "=").replace('*', " * ");
            format!("  block {name}:{formel}  \t")
        } else if zeile.starts_with("point") {
            zeile.replace(", ", " ,").replace(" = ", "=")
        } else {
            zeile.to_owned()
        };
        text.push_str(&zeile);
        text.push_str("\r\n");
        if zeile.is_empty() {
            text.push_str(" \r\n\r\n");
        }
    }
    text.push_str("\r\n\r\n");
    text
}

#[test]
fn verstelltes_messgeraet_wird_zur_erwarteten_fassung() {
    let krumm = verstellt();
    assert!(krumm.contains('\t') && krumm.contains("\r\n\r\n \r\n"));
    let f = Quelltext::lies(&krumm).formatiert();
    // Die erwartete Fassung ist die formatierte der Datei im Repository, mit `\r\n`.
    let erwartet = Quelltext::lies(MESSGERAET)
        .formatiert()
        .text
        .replace('\n', "\r\n");
    assert_eq!(f.text, erwartet);
    assert_eq!(angewandt(&krumm, &f.ersetzungen), f.text);
    // Kommentare bleiben, die Spalten stehen.
    assert!(
        f.text
            .starts_with("# Seilkraft-Messgerät (Dreipunkt-Auslenkung)\r\n")
    );
    for zeile in [
        "quantity S      [N]       0..         \"Seilkraft\"",
        "quantity rho    [kg/m^3]  0..         \"Dichte des Rückens\"",
        "quantity alpha  [1]       0.001..1.5  \"Seilwinkel an der mittleren Rolle\"",
        "block Widerstandsmoment:    W = b*h^2/6",
        "block Durchbiegung Ruecken: w = P/k",
        "block Auslenkung:           d + w = c",
        "point Bezug: S = 50e3[N], L = 0.2[m], c = 0.01[m], b = 0.076[m], h = 0.0133[m], E = 210e9[Pa], rho = 7850[kg/m^3]",
    ] {
        assert!(
            f.text.contains(&format!("\r\n{zeile}\r\n")),
            "{zeile}\n{}",
            f.text
        );
    }
}

#[test]
fn fehlerhaftes_stueck_bleibt_zeichengenau() {
    let text = "quantity   a [m]\nquantity b  [m]\nblock  B:a=2*b\nblock   C:  a=2*c\nblock D :a   =b\n\n\n# Ende  \n";
    let q = Quelltext::lies(text);
    let fehler = q.modell().fehler;
    assert_eq!(fehler.len(), 1, "{fehler:?}");
    let f = q.formatiert_bei(&fehler);
    assert_eq!(
        f.text,
        "quantity a  [m]\nquantity b  [m]\nblock B: a = 2*b\nblock   C:  a=2*c\nblock D: a = b\n\n# Ende\n"
    );
    assert_eq!(angewandt(text, &f.ersetzungen), f.text);
    assert_eq!(f, q.formatiert());
    // Ein einzelnes Stück, wie es in der formatierten Datei steht.
    let platz = q.finde(Elementart::Block, "B", None).unwrap();
    let stueck = q.formatiert_stueck(platz).unwrap();
    assert_eq!(stueck.text, "block B: a = 2*b\n");
    assert_eq!(stueck.ersetzungen.len(), 1);
    assert_eq!(stueck.ersetzungen[0].spanne.von.zeile, 3);
    let platz = q.finde(Elementart::Block, "C", None).unwrap();
    assert!(q.formatiert_stueck(platz).unwrap().ersetzungen.is_empty());
}

#[test]
fn bausteine_tabellen_und_kommentare() {
    let text = "\
component B # der Baustein
# innen
quantity x [1]   # Eingang
  quantity yy [ m ] 1..8  integer \"mit # und  Leerraum\"
\tsteps T: yy over   x per Q
 per: Q8,Q10
   upto 100:2.95,3.22 # erste

      # dazwischen
   upto  1200 : 1 , 1
   else:0.5,-0.25
variants Q
    Q8
    Q10
end
part t:B(x=a ,Q = W)
part u : B
curve K: a over b
0.01:120
 2 : 2*pi
data D:a,b
uncertainty D: - , 0.5
row D: 21.5,0.030\u{b1}0.005
row D: 40,0.062+-0.001
";
    let f = Quelltext::lies(text).formatiert_bei(&[]);
    let erwartet = "\
component B  # der Baustein
    # innen
    quantity x   [1]  # Eingang
    quantity yy  [m]  1..8 integer  \"mit # und  Leerraum\"
    steps T: yy over x per Q
        per:       Q8,   Q10
        upto 100:  2.95, 3.22  # erste

        # dazwischen
        upto 1200: 1,    1
        else:      0.5,  -0.25
    variants Q
        Q8
        Q10
end
part t: B (x = a, Q = W)
part u: B
curve K: a over b
    0.01: 120
    2:    2*pi
data D: a, b
uncertainty D: -,    0.5
row D:         21.5, 0.030\u{b1}0.005
row D:         40,   0.062+-0.001
";
    assert_eq!(f.text, erwartet);
    assert_eq!(angewandt(text, &f.ersetzungen), f.text);
    assert_eq!(Quelltext::lies(&f.text).formatiert_bei(&[]).text, erwartet);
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
        writeln!(text, "# Ring {i}\nblock R{i}a: y{i}*z{i} = 2*x{p}").unwrap();
        writeln!(text, "block R{i}b: z{i}=y{i} + x{i}").unwrap();
        writeln!(text, "block R{i}c: 2*x{i}*y{i} = z{i}\n").unwrap();
    }
    text
}

#[test]
fn zeit_des_formatierens() {
    let gross = kette_als_text(33_334);
    let t = Instant::now();
    let q = Quelltext::lies(&gross);
    let gelesen = q.modell();
    let lesen = t.elapsed();
    assert!(gelesen.fehler.is_empty());
    let t = Instant::now();
    let f = q.formatiert_bei(&gelesen.fehler);
    let formatieren = t.elapsed();
    let t = Instant::now();
    let ganz = q.formatiert();
    let mit_lesen = t.elapsed();
    assert_eq!(f, ganz);
    assert!(f.ersetzungen.len() > 100_000);
    println!(
        "Formatieren 100 000 Blöcke: Modell lesen {lesen:?}, formatieren mit bekannten \
         Fehlern {formatieren:?}, formatieren mit eigenem Lesen {mit_lesen:?}"
    );
    if !cfg!(debug_assertions) {
        assert!(formatieren < lesen, "{formatieren:?} gegen {lesen:?}");
    }
}

// --- M1 Teil 2: Platz und Metadaten ----------------------------------------------------

mod metadaten {
    use std::collections::BTreeMap;
    use std::fmt::Write as _;
    use std::path::Path;

    use wirknetz_kern::STD;
    use wirknetz_kern::lesen::lies_modell_alles_in;
    use wirknetz_kern::metadaten::{Atom, Block, Metadaten, Wert};
    use wirknetz_kern::quelltext::Quelltext;

    fn formatiert(text: &str) -> String {
        Quelltext::lies(text).formatiert().text
    }

    const GROESSEN: &str = "quantity F [N] \"L\"\nquantity s [N] \"S\"\n\n";

    /// Formatiert Blockzeilen hinter zwei Größen, gibt nur die Blockzeilen zurück.
    fn bloecke(zeilen: &str) -> String {
        let neu = formatiert(&format!("{GROESSEN}{zeilen}"));
        neu.strip_prefix(&formatiert(GROESSEN).trim_end().to_owned())
            .unwrap()
            .trim_start_matches('\n')
            .to_owned()
    }

    fn spalte_von(zeile: &str, zeichen: char) -> usize {
        zeile.chars().position(|c| c == zeichen).unwrap()
    }

    /// Regel 1: Der Anhang steht in einer gemeinsamen Spalte, zwei Leerzeichen hinter der
    /// längsten Zeile der Gruppe; das `@` steht untereinander, ein `{` ohne `@` an derselben
    /// Stelle.
    #[test]
    fn regel_1_gemeinsame_spalte() {
        let neu = formatiert(
            "quantity F [N] \"Last\" @ 40,480\nquantity Aaaa [m^2] \"Fläche\" @ 200,400\nquantity s [Pa] \"Spannung\" {rotate: 90}\nquantity t [Pa] \"Spannung\"\n",
        );
        let zeilen: Vec<&str> = neu.lines().collect();
        assert_eq!(spalte_von(zeilen[0], '@'), spalte_von(zeilen[1], '@'));
        assert_eq!(spalte_von(zeilen[0], '@'), spalte_von(zeilen[2], '{'));
        // Zwei Leerzeichen hinter der längsten Zeile der Gruppe.
        let ohne_anhang = zeilen
            .iter()
            .map(|z| {
                z.split(" @")
                    .next()
                    .unwrap()
                    .split(" {")
                    .next()
                    .unwrap()
                    .trim_end()
                    .chars()
                    .count()
            })
            .max()
            .unwrap();
        assert_eq!(spalte_von(zeilen[0], '@'), ohne_anhang + 2);
        assert_eq!(zeilen[3].trim_end(), zeilen[3]);
    }

    /// Regel 2: Eine Zeile, die mit dem Anhang über 100 Zeichen käme, bleibt aus der Spalte.
    #[test]
    fn regel_2_ausnahme_ueber_100_zeichen() {
        let lang = format!("quantity Lang [N] \"{}\" @ 10, 20", "x".repeat(80));
        let neu = formatiert(&format!("quantity F [N] \"Last\" @ 40, 480\n{lang}\n"));
        let zeilen: Vec<&str> = neu.lines().collect();
        // Die kurze Zeile steht nicht in der Spalte der langen.
        assert!(zeilen[0].find('@').unwrap() < 40, "{neu}");
        // Die lange hat ihren Anhang zwei Leerzeichen hinter dem Zeilenende.
        assert!(zeilen[1].ends_with("\"  @ 10, 20"), "{neu}");
    }

    /// Regel 3: Inline bis 40 Zeichen, sonst abgesetzt; `@` bleibt in der Zeile.
    #[test]
    fn regel_3_inline_oder_abgesetzt() {
        let kurz = bloecke("block B: s = F  @ 10, 20 {rotate: 90; mirror: yes}\n");
        assert_eq!(kurz, "block B: s = F  @ 10, 20 {rotate: 90; mirror: yes}\n");
        let lang = bloecke(
            "block B: s = F @ 10,20 {rotate: 90; label: \"eine recht lange Beschriftung\"; mirror: yes}\n",
        );
        assert_eq!(
            lang,
            "block B: s = F  @ 10, 20 {\n    rotate: 90\n    mirror: yes\n    label: \"eine recht lange Beschriftung\"\n}\n"
        );
    }

    /// Regel 4: kein Leerraum an den Klammern, eines nach `@`, `:`, `;` und Komma; feste
    /// Reihenfolge `rotate`, `mirror`, `pin`, dann der Rest.
    #[test]
    fn regel_4_leerraum_und_reihenfolge() {
        let neu =
            bloecke("block B: s = F @10,20 { zukunft:3 ;pin:-100,0; mirror:yes;rotate:90 }\n");
        assert_eq!(
            neu,
            "block B: s = F  @ 10, 20 {\n    rotate: 90\n    mirror: yes\n    pin: -100, 0\n    zukunft: 3\n}\n"
        );
    }

    /// Regel 5: Ein leerer Block und Vorgabewerte verschwinden; ein Kommentar bleibt.
    #[test]
    fn regel_5_leerer_block_und_vorgaben() {
        assert_eq!(bloecke("block B: s = F {}\n"), "block B: s = F\n");
        assert_eq!(
            bloecke("block B: s = F {rotate: 0; mirror: no}  # Notiz\n"),
            "block B: s = F  # Notiz\n"
        );
        assert_eq!(
            bloecke("block B: s = F @ 10, 20 {rotate: 0}\n"),
            "block B: s = F  @ 10, 20\n"
        );
    }

    /// Regel 6: Der Block eines Behälters steht am Ende vor `end`, mit einer Leerzeile davor;
    /// der der Datei am Ende der Datei.
    #[test]
    fn regel_6_block_des_behaelters() {
        let neu = formatiert(
            "{ a: 1 }\ncomponent R\n    quantity v [V] \"U\"\n    {symbol: [rect(-50, -15, 50, 15)]}\n    block X: v = v\nend\n",
        );
        assert_eq!(
            neu,
            "component R\n    quantity v  [V]  \"U\"\n    block X: v = v\n\n    {symbol: [rect(-50, -15, 50, 15)]}\nend\n\n{a: 1}\n"
        );
    }

    #[test]
    fn kommentare_im_abgesetzten_block_bleiben() {
        let text = "block B: s = F  @ 10, 20 {\n    # davor\n    rotate: 90  # dahinter\n    mirror: yes\n}\n";
        assert_eq!(bloecke(text), text);
    }

    #[test]
    fn kaputter_anhang_bleibt_zeichengenau() {
        let text = "block B: s = F  @ 10, 20 {rotate: 90; rotate: 180}\nblock C: s = F  @ x {\n";
        assert_eq!(formatiert(text), text);
    }

    // --- Vertrag: formatieren ändert weder das Modell noch die Metadaten -----------------

    fn sammle(ordner: &Path, aus: &mut BTreeMap<String, String>, std: bool, wurzel: &Path) {
        for e in std::fs::read_dir(ordner).unwrap() {
            let pfad = e.unwrap().path();
            if pfad.is_dir() {
                sammle(&pfad, aus, std, wurzel);
            } else if pfad.extension().is_some_and(|x| x == "wn") {
                let rel = pfad
                    .strip_prefix(wurzel)
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .replace('\\', "/");
                aus.insert(
                    if std { format!("{STD}{rel}") } else { rel },
                    std::fs::read_to_string(&pfad).unwrap(),
                );
            }
        }
    }

    fn mit_plaetzen(text: &str) -> String {
        let mut zufall = 7_u64;
        let mut naechste = move || {
            zufall = zufall
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            i64::try_from((zufall >> 33) % 100).unwrap() * 10 - 200
        };
        let mut tiefe = 0_u32;
        let mut aus = String::new();
        for zeile in text.lines() {
            let wort = zeile.split_whitespace().next().unwrap_or_default();
            if matches!(wort, "symbol" | "question") {
                tiefe += 1;
            } else if wort == "end" {
                tiefe = tiefe.saturating_sub(1);
            }
            let knoten = matches!(wort, "quantity" | "block" | "part" | "domain") && tiefe == 0;
            let schnitt = zeile
                .char_indices()
                .scan(false, |in_text, (i, z)| {
                    if z == '"' {
                        *in_text = !*in_text;
                    }
                    Some((i, z, *in_text))
                })
                .find(|(_, z, in_text)| *z == '#' && !in_text)
                .map_or(zeile.len(), |(i, _, _)| i);
            if knoten {
                let (x, y) = (naechste(), naechste());
                let (kopf, rest) = zeile.split_at(schnitt);
                let anhang = if x % 20 == 0 { " {rotate: 90}" } else { "" };
                writeln!(aus, "{} @ {x}, {y}{anhang} {rest}", kopf.trim_end()).unwrap();
            } else {
                writeln!(aus, "{zeile}").unwrap();
            }
        }
        aus
    }

    fn block_norm(b: &Block) -> String {
        b.paare
            .iter()
            .map(|p| format!("{}={}", p.schluessel, wert_norm(&p.wert)))
            .collect::<Vec<_>>()
            .join(";")
    }

    fn wert_norm(w: &Wert) -> String {
        match w {
            Wert::Einfach(a) => a
                .iter()
                .map(|a| match a {
                    Atom::Zahl(z) => z.to_string(),
                    Atom::Wort(w) => w.clone(),
                    Atom::Text(t) => format!("\"{t}\""),
                })
                .collect::<Vec<_>>()
                .join(","),
            Wert::Block(b) => format!("{{{}}}", block_norm(b)),
            Wert::Liste(l) => l
                .iter()
                .map(|o| {
                    format!(
                        "{}({:?}){:?}",
                        o.name,
                        o.argumente,
                        o.block.as_ref().map(block_norm)
                    )
                })
                .collect::<Vec<_>>()
                .join(","),
        }
    }

    /// Metadaten ohne Zeilen und Spannen.
    fn norm(m: &Metadaten) -> Vec<String> {
        let mut aus: Vec<String> = m
            .knoten
            .iter()
            .map(|k| {
                format!(
                    "{} {} {:?} {}",
                    k.wort,
                    k.name,
                    k.anhang.platz,
                    block_norm(&k.anhang.block)
                )
            })
            .collect();
        aus.extend(
            m.behaelter
                .iter()
                .map(|b| format!("behaelter {:?} {}", b.behaelter, block_norm(&b.block))),
        );
        aus
    }

    #[test]
    fn formatieren_aendert_weder_modell_noch_metadaten() {
        let wurzel = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut bibliothek = BTreeMap::new();
        sammle(
            &wurzel.join("bibliothek"),
            &mut bibliothek,
            true,
            &wurzel.join("bibliothek"),
        );
        let mut modelle = BTreeMap::new();
        sammle(
            &wurzel.join("modelle"),
            &mut modelle,
            false,
            &wurzel.join("modelle"),
        );
        let mut alle: Vec<(String, String)> = bibliothek.clone().into_iter().collect();
        alle.extend(modelle);
        for (pfad, text) in &alle {
            let mit = mit_plaetzen(text);
            let q = Quelltext::lies_in(pfad, &mit, &bibliothek);
            let neu = q.formatiert().text;
            let zweimal = Quelltext::lies_in(pfad, &neu, &bibliothek)
                .formatiert()
                .text;
            assert_eq!(neu, zweimal, "{pfad}: zweimal formatieren ist einmal");
            let vorher = lies_modell_alles_in(&mit, pfad, &bibliothek);
            let nachher = lies_modell_alles_in(&neu, pfad, &bibliothek);
            assert_eq!(vorher.fehler.len(), nachher.fehler.len(), "{pfad}");
            assert_eq!(norm(&vorher.metadaten), norm(&nachher.metadaten), "{pfad}");
            assert!(
                !vorher.metadaten.knoten.is_empty() || !mit.contains('@'),
                "{pfad}"
            );
            let (Some(a), Some(b)) = (vorher.modell, nachher.modell) else {
                continue;
            };
            assert_eq!(
                a.groessen().iter().count(),
                b.groessen().iter().count(),
                "{pfad}"
            );
            assert_eq!(
                a.bloecke().iter().count(),
                b.bloecke().iter().count(),
                "{pfad}"
            );
        }
    }
}
