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
    let rest = &text[anfang..];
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
        neu.push_str(&text[bisher..von]);
        neu.push_str(&e.text);
        bisher = bis;
    }
    neu.push_str(&text[bisher..]);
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
        "getriebe_kette.wn",
        "kran_frueh.wn",
        "messgeraet_nachweise.wn",
        "kran_katalog.wn",
    ] {
        let text = std::fs::read_to_string(format!("{wurzel}/../modelle/{name}")).unwrap();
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
