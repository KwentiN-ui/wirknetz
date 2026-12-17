//! M16 Teil 2: Quelltext verlustfrei lesen und schreiben, die vier Grundhandlungen, Text
//! eines Elements aus seinen Werten.
#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::fmt::Write as _;
use std::time::Instant;

use wirknetz_kern::quelltext::{Aenderungsfehler, Einfuegeort, Elementart, Quelltext, Umbenennung};
use wirknetz_kern::textstelle::Element;
use wirknetz_kern::{Belegung, Frage, Inhalt, Modell, Ort, Struktur, lies_modell};

fn dateien() -> Vec<(String, String)> {
    let wurzel = env!("CARGO_MANIFEST_DIR");
    let mut dateien = Vec::new();
    for ordner in ["../modelle", "../pruefung/modelle"] {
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

const DISKRET: &str = include_str!("../../pruefung/modelle/getriebestufe_diskret.wn");
const KETTE: &str = include_str!("../../modelle/getriebe_kette.wn");

/// Eine Datei mit `\r\n`, Tabulatoren, Umlauten und Kommentaren an jeder Art von Stelle.
const BUNT: &str = "# Kopfkommentar\r\n\r\nquantity\ta [m]\t\"mit # im Text\" # danach\r\n  quantity b [m]   \r\n\
# vor dem Block\r\nblock B: a = 2*b # hinter dem Block\r\n\
cases F:\r\n  # zwischen den Fällen\r\n\r\n  if a > b: a = 3*b\r\n  else: a = 4*b\r\n\
\t\r\ncomponent S # Baustein\r\n\tquantity x [m]\r\nend # Ende\r\n# Schluss ohne Zeilenende";

#[test]
fn lesen_und_schreiben_aendert_kein_zeichen() {
    for (pfad, text) in dateien() {
        assert_eq!(Quelltext::lies(&text).schreibe(), text, "{pfad}");
    }
    let q = Quelltext::lies(BUNT);
    assert_eq!(q.schreibe(), BUNT);
    // Der Fallblock nimmt den Kommentar und die Leerzeile zwischen seinen Fällen mit.
    let f = q.finde(Elementart::Block, "F", None).unwrap();
    assert!(q.stueck(f).unwrap().text().contains("else: a = 4*b\r\n"));
    assert!(q.stueck(f).unwrap().text().contains("# zwischen"));
    assert!(q.finde(Elementart::Groesse, "x", Some("S")).is_some());
    assert!(q.modell().fehler.is_empty(), "{:?}", q.modell().fehler);
}

/// Die Zeilen, in denen sich zwei Texte unterscheiden (nach gemeinsamem Anfang und Ende).
fn geaendert(alt: &str, neu: &str) -> (Vec<String>, Vec<String>) {
    let a: Vec<&str> = alt.lines().collect();
    let b: Vec<&str> = neu.lines().collect();
    let vorn = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let hinten = a[vorn..]
        .iter()
        .rev()
        .zip(b[vorn..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let teil = |z: &[&str]| z.iter().map(|s| (*s).to_owned()).collect();
    (
        teil(&a[vorn..a.len() - hinten]),
        teil(&b[vorn..b.len() - hinten]),
    )
}

#[test]
fn ersetzen_aendert_nur_seine_zeile() {
    let mut q = Quelltext::lies(DISKRET);
    let platz = q.finde(Elementart::Block, "Linienlast", None).unwrap();
    q.ersetze(
        platz,
        "block Linienlast:            linienlast = T*1e-3/(bw*d1)*KA*2",
    )
    .unwrap();
    let neu = q.schreibe();
    let (alt, ersetzt) = geaendert(DISKRET, &neu);
    assert_eq!(alt.len(), 1);
    assert_eq!(
        ersetzt,
        ["block Linienlast:            linienlast = T*1e-3/(bw*d1)*KA*2"]
    );
    let modell = lies_modell(&neu).unwrap();
    let block = modell
        .block(modell.block_id("Linienlast").unwrap())
        .unwrap();
    assert!(matches!(block.inhalt(), Inhalt::Gleichung { .. }));
    assert!(format!("{:?}", block.inhalt()).contains("Zahl(2.0)"));
}

#[test]
fn ersetzen_mit_fehler_nennt_die_stelle_im_neuen_text() {
    let mut q = Quelltext::lies(DISKRET);
    let platz = q.finde(Elementart::Block, "Linienlast", None).unwrap();
    let fehler = q
        .ersetze(platz, "block Linienlast: linienlast = T*q")
        .unwrap_err();
    let Aenderungsfehler::Lesen(f) = &fehler else {
        panic!("{fehler:?}");
    };
    assert_eq!(
        (f.stelle.zeile, f.stelle.spalte, f.stelle.laenge),
        (1, 34, 1)
    );
    assert_eq!(q.schreibe(), DISKRET, "unverändert");
    // Mehrzeilig: Fehler in der dritten Zeile des neuen Texts.
    let platz = q.finde(Elementart::Block, "Linienlast", None).unwrap();
    let fehler = q
        .ersetze(
            platz,
            "cases Linienlast:\n  if T > 1: linienlast = T\n  else: linienlast = q",
        )
        .unwrap_err();
    let Aenderungsfehler::Lesen(f) = &fehler else {
        panic!("{fehler:?}");
    };
    assert_eq!((f.stelle.zeile, f.stelle.spalte), (3, 22));
    assert_eq!(q.schreibe(), DISKRET);
    // Kein einzelnes Element.
    assert!(matches!(
        q.ersetze(platz, "quantity u1 [1]\nquantity u2 [1]"),
        Err(Aenderungsfehler::KeinElement { stuecke: 2 })
    ));
}

#[test]
fn einfuegen_und_entfernen() {
    let mut q = Quelltext::lies(DISKRET);
    let nach = q.finde(Elementart::Groesse, "bw", None).unwrap();
    q.fuege_ein(Einfuegeort::Nach(nach), "quantity neu [m] \"Neu\"")
        .unwrap();
    let neu = q.schreibe();
    let (alt, dazu) = geaendert(DISKRET, &neu);
    assert!(alt.is_empty());
    assert_eq!(dazu, ["quantity neu [m] \"Neu\""]);
    let modell = lies_modell(&neu).unwrap();
    assert!(modell.groesse_id("neu").is_some());

    // Entfernen nimmt den Kommentar direkt darüber mit, nicht aber über eine Leerzeile.
    let text = "quantity a [m]\n\n# weg\n# auch weg\nquantity b [m]\n# bleibt\n\n# bleibt auch\n\nquantity c [m]\n";
    let mut q = Quelltext::lies(text);
    q.entferne(q.finde(Elementart::Groesse, "b", None).unwrap())
        .unwrap();
    assert_eq!(
        q.schreibe(),
        "quantity a [m]\n\n# bleibt\n\n# bleibt auch\n\nquantity c [m]\n"
    );
    q.entferne(q.finde(Elementart::Groesse, "c", None).unwrap())
        .unwrap();
    assert_eq!(
        q.schreibe(),
        "quantity a [m]\n\n# bleibt\n\n# bleibt auch\n\n"
    );

    // Am Ende eines Bausteins und am Ende der Datei ohne Zeilenende.
    let mut q = Quelltext::lies("component S\nquantity x [m]\nend\nquantity y [m]");
    q.fuege_ein(Einfuegeort::EndeVon("S"), "quantity z [m]")
        .unwrap();
    q.fuege_ein(Einfuegeort::Dateiende, "quantity w [m]")
        .unwrap();
    assert_eq!(
        q.schreibe(),
        "component S\nquantity x [m]\nquantity z [m]\nend\nquantity y [m]\nquantity w [m]\n"
    );
    assert!(q.finde(Elementart::Groesse, "z", Some("S")).is_some());
    // Fehlerhafter Text wird nicht eingefügt.
    let vorher = q.schreibe();
    assert!(q.fuege_ein(Einfuegeort::Dateiende, "quantity v m").is_err());
    assert_eq!(q.schreibe(), vorher);
    // Ein Baustein geht ganz.
    q.entferne(q.finde(Elementart::Baustein, "S", None).unwrap())
        .unwrap();
    assert_eq!(q.schreibe(), "quantity y [m]\nquantity w [m]\n");
}

#[test]
fn umbenennen_im_diskreten_getriebe() {
    let mut q = Quelltext::lies(DISKRET);
    q.benenne_um(Umbenennung::Groesse(None), "bw", "breite")
        .unwrap();
    let neu = q.schreibe();
    let (alt, umbenannt) = geaendert(DISKRET, &neu);
    assert!(!alt.is_empty());
    for (a, n) in DISKRET.lines().zip(neu.lines()) {
        if a == n {
            continue;
        }
        // Kommentare bleiben, Code ändert sich nur an `bw`.
        let ohne = |z: &str| z.split_once('#').map_or(z, |(c, _)| c).to_owned();
        assert_eq!(
            a.split_once('#').map(|(_, k)| k),
            n.split_once('#').map(|(_, k)| k)
        );
        assert_eq!(ohne(a).replace("bw", "breite"), ohne(n), "{a}");
    }
    assert!(umbenannt.iter().any(|z| z.contains("breite = 0.035")));
    let modell = lies_modell(&neu).unwrap();
    assert!(modell.groesse_id("breite").is_some() && modell.groesse_id("bw").is_none());
    // Vergebene und ungültige Namen.
    assert!(matches!(
        q.benenne_um(Umbenennung::Groesse(None), "breite", "d1"),
        Err(Aenderungsfehler::NameVergeben { .. })
    ));
    assert!(matches!(
        q.benenne_um(Umbenennung::Groesse(None), "breite", "block"),
        Err(Aenderungsfehler::UngueltigerName { .. })
    ));
    assert!(matches!(
        q.benenne_um(Umbenennung::Groesse(None), "gibtsnicht", "neu"),
        Err(Aenderungsfehler::UnbekannterName { .. })
    ));
    assert_eq!(q.schreibe(), neu);
}

/// Löst die Kette mit den Werten des Punkts `AP2_Stufe1` und gibt `gesucht` zurück.
fn kette_ap2(text: &str, gesucht: &[&str]) -> Vec<f64> {
    let modell = lies_modell(text).unwrap();
    let punkt = modell.punkt("AP2_Stufe1").unwrap();
    let bekannt: Vec<&str> = punkt
        .werte()
        .iter()
        .map(|(g, _)| modell.name(*g).unwrap())
        .collect();
    let frage = Frage::aus_namen(&modell, &bekannt, gesucht).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = struktur.pruefe(&frage).unwrap();
    let mut belegung = Belegung::default();
    for (g, w) in punkt.werte() {
        belegung.setze(*g, *w);
    }
    let loesung = Ort::neu(&frage, &belegung).unwrap().loese().unwrap();
    gesucht
        .iter()
        .map(|n| loesung.wert(modell.groesse_id(n).unwrap()).unwrap())
        .collect()
}

#[test]
fn umbenennen_in_der_kette() {
    let vorher = kette_ap2(KETTE, &["s1.sigH1", "s1.epsa"]);
    let mut q = Quelltext::lies(KETTE);
    q.benenne_um(Umbenennung::Groesse(Some("Stufe")), "sigH1", "sigma_H1")
        .unwrap();
    let neu = q.schreibe();
    let rest: Vec<&str> = neu.lines().filter(|z| z.contains("sigH1")).collect();
    assert!(rest.is_empty(), "{rest:?}");
    let nachher = kette_ap2(&neu, &["s1.sigma_H1", "s1.epsa"]);
    assert_eq!(vorher, nachher);

    // Teil und Baustein umbenennen: Pfade im Punkt und Übergaben ändern sich mit.
    q.benenne_um(Umbenennung::Teil(None), "s1", "erste")
        .unwrap();
    q.benenne_um(Umbenennung::Baustein, "Stufe", "Zahnradstufe")
        .unwrap();
    // Eine Größe außen, die einem Teil übergeben wird.
    q.benenne_um(Umbenennung::Groesse(None), "KA", "K_A")
        .unwrap();
    // Eine Größe im Baustein, die in einer Übergabe innen steht.
    q.benenne_um(Umbenennung::Groesse(Some("Zahnradstufe")), "x_max", "xmax")
        .unwrap();
    let neu = q.schreibe();
    assert!(
        neu.contains("part erste: Zahnradstufe (alpha = alpha, KA = K_A"),
        "{neu}"
    );
    assert!(neu.contains("xmax = x_max"), "{neu}");
    assert!(
        neu.contains("point AP2_Stufe1: erste.T = 205.0593[N*m]"),
        "{neu}"
    );
    assert!(neu.contains("# Stufe 1 mit den Werten von AP2_Stufe1 aus getriebestufe_gerade.wn"));
    assert_eq!(kette_ap2(&neu, &["erste.sigma_H1", "erste.epsa"]), vorher);
    // Kommentare sind unberührt: Die Kommentarzeilen sind dieselben.
    let kommentare = |t: &str| -> Vec<String> {
        t.lines()
            .filter_map(|z| z.split_once('#').map(|(_, k)| k.to_owned()))
            .collect()
    };
    assert_eq!(kommentare(KETTE), kommentare(&neu));
}

/// Ein Modell als Vergleichstext: alle Elemente mit Debug-Ausgabe, Fälle ohne ihren aus
/// dem Text abgeleiteten Namen.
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
    s
}

/// Schreibt alle Elemente eines Modells, die außerhalb von Bausteinen stehen, und dazu die
/// Bausteine und Werkzeuge aus dem Quelltext wörtlich.
fn neu_geschrieben(text: &str, m: &Modell) -> String {
    let q = Quelltext::lies(text);
    let mut neu = String::new();
    let mut im_baustein = false;
    for stueck in q.stuecke() {
        if let wirknetz_kern::quelltext::Stueckart::Element(k) = stueck.art() {
            if k.art == Elementart::Baustein {
                im_baustein = true;
            }
            if im_baustein || k.art == Elementart::Werkzeug {
                neu.push_str(stueck.text());
            }
            if k.art == Elementart::Ende {
                im_baustein = false;
            }
        }
    }
    let mut zeile = |t: Option<String>| {
        if let Some(t) = t {
            neu.push_str(&t);
            neu.push('\n');
        }
    };
    for (id, _) in m.groessen().iter() {
        zeile(m.schreibe(Element::Groesse(id)));
    }
    for (id, _) in m.auswahlen().iter() {
        zeile(m.schreibe(Element::Auswahl(id)));
    }
    for (id, _) in m.teile().iter() {
        zeile(m.schreibe(Element::Teil(id)));
    }
    for (id, _) in m.bloecke().iter() {
        // Eine Gruppe steht an der Stelle ihres ersten Blocks, ihre Zeilen darin.
        match m.gruppe_von_block(id) {
            Some(gruppe) => {
                let erster = m.gruppe(gruppe).and_then(|g| g.bloecke().next());
                if erster == Some(id) {
                    zeile(m.schreibe(Element::Gruppe(gruppe)));
                }
            }
            None => zeile(m.schreibe(Element::Block(id))),
        }
    }
    for i in 0..m.punkte().len() {
        zeile(m.schreibe(Element::Punkt(i)));
    }
    for (id, _) in m.datenreihen().iter() {
        zeile(m.schreibe(Element::Datenreihe(id)));
    }
    neu
}

#[test]
fn geschriebene_elemente_lesen_sich_gleich() {
    for (pfad, text) in dateien() {
        let Ok(modell) = lies_modell(&text) else {
            continue;
        };
        let neu = neu_geschrieben(&text, &modell);
        let wieder = lies_modell(&neu).unwrap_or_else(|f| panic!("{pfad}: {f}\n{neu}"));
        assert_eq!(gestalt(&modell), gestalt(&wieder), "{pfad}\n{neu}");
        // Zweimal geschrieben ist derselbe Text.
        assert_eq!(neu_geschrieben(&neu, &wieder), neu, "{pfad}");
    }
}

#[test]
fn zahlen_kurz_und_genau() {
    use wirknetz_kern::modell::zahl;
    for x in [
        0.1,
        1e-9,
        1.5e20,
        0.349_065_850_398_865_9,
        -2.0,
        1000.0,
        123_456.789,
        5e-324,
    ] {
        let text = zahl(x);
        assert_eq!(
            text.parse::<f64>().unwrap().to_bits(),
            x.to_bits(),
            "{text}"
        );
    }
    assert_eq!(zahl(1e-9), "1e-9");
    assert_eq!(zahl(1000.0), "1000");
    assert_eq!(zahl(0.035), "0.035");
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
        writeln!(text, "block R{i}b: z{i} = y{i} + x{i}").unwrap();
        writeln!(text, "block R{i}c: 2*x{i}*y{i} = z{i}\n").unwrap();
    }
    text
}

#[test]
fn zeit_linear() {
    let klein = kette_als_text(3_334);
    let gross = kette_als_text(33_334);
    let miss = |text: &str| {
        let t = Instant::now();
        let q = Quelltext::lies(text);
        let lesen = t.elapsed();
        let t = Instant::now();
        let wieder = q.schreibe();
        let schreiben = t.elapsed();
        assert_eq!(wieder, text);
        (lesen, schreiben, q)
    };
    let (l1, s1, _) = miss(&klein);
    let (l2, s2, mut q) = miss(&gross);
    let t = Instant::now();
    let platz = q.finde(Elementart::Block, "R20000b", None).unwrap();
    let finden = t.elapsed();
    let t = Instant::now();
    q.ersetze(platz, "block R20000b: z20000 = y20000 + 2*x20000")
        .unwrap();
    let ersetzen = t.elapsed();
    println!(
        "Quelltext 10 000 / 100 000 Blöcke: lesen {l1:?} / {l2:?}, schreiben {s1:?} / {s2:?}; \
         finden {finden:?}, ersetzen mit Prüfung {ersetzen:?}"
    );
    // Linear: zehnfache Größe, nicht mehr als etwa zwanzigfache Zeit.
    assert!(l2 < l1 * 25 + std::time::Duration::from_millis(50));
    assert!(s2 < s1 * 25 + std::time::Duration::from_millis(50));
}

#[test]
fn funktionsnamen_werden_nie_umbenannt() {
    let text = "quantity s [1]\nquantity a1 [1]\nquantity a [1]\nblock B: a1 = a*sin(s)\n";
    let mut q = Quelltext::lies(text);
    assert!(matches!(
        q.benenne_um(Umbenennung::Groesse(None), "s", "sin"),
        Err(Aenderungsfehler::UngueltigerName { .. })
    ));
    assert_eq!(q.schreibe(), text);
    // Eine Größe, die (heute erlaubt) wie eine Funktion heißt: Der Aufruf bleibt.
    let text = "quantity sin [1]\nquantity a [1]\nblock B: a = sin(sin) + sin\n";
    let mut q = Quelltext::lies(text);
    q.benenne_um(Umbenennung::Groesse(None), "sin", "s")
        .unwrap();
    assert_eq!(
        q.schreibe(),
        "quantity s [1]\nquantity a [1]\nblock B: a = sin(s) + s\n"
    );
    assert!(q.modell().fehler.is_empty());
}

#[test]
fn entferntes_kommt_mit_seinem_kommentar_in_einem_zug_zurueck() {
    let text = "quantity a [m]\n# zu b\n# noch zu b\nquantity b [m]\nquantity c [m]\n";
    let mut q = Quelltext::lies(text);
    q.entferne(q.finde(Elementart::Groesse, "b", None).unwrap())
        .unwrap();
    let nach = q.finde(Elementart::Groesse, "a", None).unwrap();
    q.fuege_ein(
        Einfuegeort::Nach(nach),
        "# zu b\n# noch zu b\nquantity b [m]",
    )
    .unwrap();
    assert_eq!(q.schreibe(), text);
    // Ersetzen nimmt Kommentare davor ebenso, Leerzeilen nicht.
    let platz = q.finde(Elementart::Groesse, "c", None).unwrap();
    q.ersetze(platz, "# neu\nquantity c [s]").unwrap();
    assert!(q.schreibe().ends_with("# neu\nquantity c [s]\n"));
    let platz = q.finde(Elementart::Groesse, "c", None).unwrap();
    assert!(matches!(
        q.ersetze(platz, "\nquantity c [s]"),
        Err(Aenderungsfehler::KeinElement { .. })
    ));
    assert!(matches!(
        q.ersetze(platz, "quantity c [s]\n# danach"),
        Err(Aenderungsfehler::KeinElement { .. })
    ));
}
