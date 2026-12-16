//! M1 Teil 1: Platz `@ x, y` und Metadaten `{…}` am Ende einer Kopfzeile lesen: Wertarten,
//! Meldungen mit Korrektur und der Vertrag, dass die Rechnung nichts davon merkt.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::path::Path;

use wirknetz_kern::bild::Hinweisursache;
use wirknetz_kern::korrektur::Korrektur;
use wirknetz_kern::lesen::{LeseUrsache, lies_modell_alles, lies_modell_alles_in};
use wirknetz_kern::metadaten::{Atom, Drehwinkel, MetadatenHinweis, Platz, Spiegelung, Wert};
use wirknetz_kern::verzeichnis::Verzeichnis;
use wirknetz_kern::{Ort, STD, Struktur};

const KOPF: &str =
    "quantity F [N] \"Last\"\nquantity A [m^2] \"Fläche\"\nquantity s [Pa] \"Spannung\"\n";

fn mit_zeile(zeile: &str) -> String {
    format!("{KOPF}{zeile}\n")
}

/// Hinweise zu Platz und Metadaten.
fn metadaten_hinweise(g: &wirknetz_kern::Gelesen) -> Vec<&wirknetz_kern::bild::Hinweis> {
    g.hinweise
        .iter()
        .filter(|h| matches!(h.ursache, Hinweisursache::Metadaten { .. }))
        .collect()
}

fn ohne_meldung(text: &str) {
    let g = lies_modell_alles(text);
    assert!(g.fehler.is_empty(), "{text}\n{:?}", g.fehler);
    assert!(
        metadaten_hinweise(&g).is_empty(),
        "{text}\n{:?}",
        g.hinweise
    );
}

// --- Beispiele aus dem Konzept lesen ohne Meldung --------------------------------------

#[test]
fn beispiele_des_konzepts_lesen_ohne_meldung() {
    ohne_meldung(&mit_zeile(
        "block Spannung: s = F/A  @ 200, 480  {rotate: 90; mirror: yes}  # Notiz",
    ));
    ohne_meldung(
        "quantity F [N] \"Last\"  @ 40, 480\nquantity A [m^2] = pi*(0.1[m])^2/4 \"Querschnitt\"  @ 200, 400\nquantity s [Pa] \"Spannung\"\nblock B: s = F/A  @ -10, 20\n",
    );
    ohne_meldung(&mit_zeile(
        "block B: s = F/A  @ 10, 20 {\n    rotate: 180\n    mirror: no   # Notiz\n}",
    ));
}

#[test]
fn formel_platz_drehung_und_kommentar_getrennt() {
    let g = lies_modell_alles(&mit_zeile(
        "block X: s = F/A  @ 10, 20 {rotate: 90}  # Notiz",
    ));
    assert!(g.fehler.is_empty() && metadaten_hinweise(&g).is_empty());
    let modell = g.modell.unwrap();
    assert_eq!(modell.bloecke().iter().count(), 1);
    let k = g.metadaten.an_zeile(4).unwrap();
    assert_eq!(k.wort, "block");
    assert_eq!(k.name, "X");
    assert_eq!(k.anhang.platz, Some(Platz { x: 10, y: 20 }));
    assert_eq!(k.anhang.drehung(), Some(Drehwinkel::Neunzig));
    assert_eq!(k.anhang.spiegelung(), None);
}

#[test]
fn zeichen_in_der_beschreibung_sind_kein_anhang() {
    let g = lies_modell_alles("quantity F [N] \"a @ b {c}\"\n");
    assert!(g.fehler.is_empty() && metadaten_hinweise(&g).is_empty());
    assert!(g.metadaten.knoten.is_empty());
}

// --- Wertarten, inline und abgesetzt ---------------------------------------------------

fn block_von(zeile: &str) -> wirknetz_kern::metadaten::Block {
    let g = lies_modell_alles(&mit_zeile(zeile));
    g.metadaten.an_zeile(4).unwrap().anhang.block.clone()
}

#[test]
fn einfache_werte_inline_und_abgesetzt() {
    for zeile in [
        "block B: s = F/A {pin: -100, 0; label: below; text: \"a, b\"}",
        "block B: s = F/A {\n    pin: -100, 0\n    label: below\n    text: \"a, b\"\n}",
    ] {
        let b = block_von(zeile);
        assert_eq!(
            b.wert("pin"),
            Some(&Wert::Einfach(vec![Atom::Zahl(-100.0), Atom::Zahl(0.0)]))
        );
        assert_eq!(
            b.wert("label"),
            Some(&Wert::Einfach(vec![Atom::Wort("below".into())]))
        );
        assert_eq!(
            b.wert("text"),
            Some(&Wert::Einfach(vec![Atom::Text("a, b".into())]))
        );
    }
}

#[test]
fn block_wert_inline_und_abgesetzt() {
    for zeile in [
        "block B: s = F/A {farbe: {r: 1; g: 2}}",
        "block B: s = F/A {\n    farbe: {\n        r: 1\n        g: 2\n    }\n}",
    ] {
        let b = block_von(zeile);
        let Some(Wert::Block(innen)) = b.wert("farbe") else {
            panic!("Block erwartet: {b:?}");
        };
        assert_eq!(innen.paare.len(), 2);
    }
}

#[test]
fn auflistung_mit_objekten_und_block_dahinter() {
    for zeile in [
        "block B: s = F/A {symbol: [rect(-50, -15, 50, 15), text(0, -35, 16, \"{name}\") {color: red}]}",
        "block B: s = F/A {\n    symbol: [\n        rect(-50, -15, 50, 15)\n        text(0, -35, 16, \"{name}\") {color: red}\n    ]\n}",
    ] {
        let b = block_von(zeile);
        let Some(Wert::Liste(objekte)) = b.wert("symbol") else {
            panic!("Auflistung erwartet: {b:?}");
        };
        assert_eq!(objekte.len(), 2);
        assert_eq!(objekte[0].name, "rect");
        assert_eq!(objekte[0].argumente.len(), 4);
        assert_eq!(
            objekte[1].argumente.last(),
            Some(&Atom::Text("{name}".into()))
        );
        assert!(objekte[1].block.as_ref().unwrap().wert("color").is_some());
    }
}

#[test]
fn behaelter_und_datei_tragen_einen_eigenen_block() {
    let text = "component R\n    quantity v [V] \"U\"\n\n    {\n        symbol: [rect(-50, -15, 50, 15)]\n    }\nend\n\n{\n    ansicht: 1\n}\n";
    let g = lies_modell_alles(text);
    assert!(g.fehler.is_empty(), "{:?}", g.fehler);
    let namen: Vec<_> = g
        .metadaten
        .behaelter
        .iter()
        .map(|b| b.behaelter.clone())
        .collect();
    assert_eq!(namen, vec![Some("R".to_owned()), None]);
}

// --- Meldungen mit Korrektur ------------------------------------------------------------

/// Der Text nach der einzigen Korrektur des ersten Hinweises.
fn korrigiert(text: &str) -> (Hinweisursache, String) {
    let g = lies_modell_alles(text);
    let hinweis = metadaten_hinweise(&g)[0].clone();
    let korrekturen = Verzeichnis::neu("modell.wn", text, &HashMap::<String, String>::new())
        .korrekturen_zu_hinweis(&hinweis, &HashMap::<String, String>::new());
    let [k] = korrekturen.as_slice() else {
        panic!("eine Korrektur erwartet: {korrekturen:?}");
    };
    let neu = match k {
        Korrektur::Ersetze {
            stelle, text: neu, ..
        } => {
            let mut zeilen: Vec<String> = text.split('\n').map(str::to_owned).collect();
            let z = zeilen.get_mut(stelle.zeile - 1).unwrap();
            let zeichen: Vec<char> = z.chars().collect();
            *z = zeichen[..stelle.spalte - 1].iter().collect::<String>()
                + neu
                + &zeichen[stelle.spalte - 1 + stelle.laenge..]
                    .iter()
                    .collect::<String>();
            zeilen.join("\n")
        }
        Korrektur::ZeileEntfernen { zeile } => text
            .split_inclusive('\n')
            .enumerate()
            .filter(|(i, _)| i + 1 != *zeile)
            .map(|(_, z)| z)
            .collect(),
        andere => panic!("Ersetzung erwartet: {andere:?}"),
    };
    (hinweis.ursache, neu)
}

fn meldung(u: &Hinweisursache) -> MetadatenHinweis {
    match u {
        Hinweisursache::Metadaten { meldung, .. } => meldung.clone(),
        andere => panic!("Metadaten-Hinweis erwartet: {andere:?}"),
    }
}

/// Prüft Text der Meldung in beiden Sprachen, Textspanne, Korrektur und Wirkung.
fn pruefe(text: &str, erwartet: &MetadatenHinweis, de: &str, en: &str, spanne: &str, danach: &str) {
    let g = lies_modell_alles(text);
    assert!(g.fehler.is_empty(), "{:?}", g.fehler);
    let h = metadaten_hinweise(&g)[0];
    assert_eq!(&meldung(&h.ursache), erwartet);
    for (sprache, soll) in [
        (wirknetz_sprache::Sprache::De, de),
        (wirknetz_sprache::Sprache::En, en),
    ] {
        let satz = wirknetz_sprache::mit(sprache, || h.ursache.to_string());
        assert!(satz.contains(soll), "{satz:?} enthält nicht {soll:?}");
    }
    let zeile = text.lines().nth(h.stelle.zeile - 1).unwrap();
    let gefunden: String = zeile
        .chars()
        .skip(h.stelle.spalte - 1)
        .take(h.stelle.laenge)
        .collect();
    assert_eq!(gefunden, spanne);
    let (_, neu) = korrigiert(text);
    assert_eq!(neu, danach);
    let nach = lies_modell_alles(&neu);
    assert!(
        nach.fehler.is_empty()
            && !metadaten_hinweise(&nach)
                .iter()
                .any(|n| meldung(&n.ursache) == *erwartet),
        "{neu}\n{:?}",
        nach.hinweise
    );
}

#[test]
fn unbekannter_schluessel_bleibt_stehen() {
    let text = mit_zeile("block B: s = F/A {zukunft: 3}");
    let g = lies_modell_alles(&text);
    assert!(g.fehler.is_empty() && g.modell.is_some());
    let h = metadaten_hinweise(&g)[0];
    assert_eq!(
        meldung(&h.ursache),
        MetadatenHinweis::UnbekannterSchluessel {
            schluessel: "zukunft".into()
        }
    );
    assert_eq!(
        g.metadaten.an_zeile(4).unwrap().anhang.block.paare[0].schluessel,
        "zukunft"
    );
}

#[test]
fn kaputter_wert_eines_bekannten_schluessels() {
    pruefe(
        &mit_zeile("block B: s = F/A {rotate: 45; mirror: yes}"),
        &MetadatenHinweis::WertKaputt {
            schluessel: "rotate".into(),
            soll: "0, 90, 180, 270".into(),
        },
        "rotate",
        "rotate",
        "rotate: 45",
        &mit_zeile("block B: s = F/A {mirror: yes}"),
    );
}

#[test]
fn doppelter_schluessel() {
    pruefe(
        &mit_zeile("block B: s = F/A {rotate: 90; rotate: 180}"),
        &MetadatenHinweis::DoppelterSchluessel {
            schluessel: "rotate".into(),
        },
        "zweimal",
        "twice",
        "rotate: 180",
        &mit_zeile("block B: s = F/A {rotate: 90}"),
    );
    // abgesetzt: die ganze Zeile geht
    pruefe(
        &mit_zeile("block B: s = F/A {\n    rotate: 90\n    rotate: 180\n}"),
        &MetadatenHinweis::DoppelterSchluessel {
            schluessel: "rotate".into(),
        },
        "zweimal",
        "twice",
        "rotate: 180",
        &mit_zeile("block B: s = F/A {\n    rotate: 90\n}"),
    );
}

#[test]
fn platz_ohne_zwei_ganze_zahlen() {
    pruefe(
        &mit_zeile("block B: s = F/A  @ 10, x {rotate: 90}"),
        &MetadatenHinweis::PlatzUnlesbar,
        "zwei ganze Zahlen",
        "two whole numbers",
        "@ 10, x",
        &mit_zeile("block B: s = F/A {rotate: 90}"),
    );
    pruefe(
        &mit_zeile("block B: s = F/A  @ 10"),
        &MetadatenHinweis::PlatzUnlesbar,
        "zwei ganze Zahlen",
        "two whole numbers",
        "@ 10",
        &mit_zeile("block B: s = F/A"),
    );
}

#[test]
fn platz_nicht_im_raster_wird_gerundet() {
    pruefe(
        &mit_zeile("block B: s = F/A  @ 14, -26"),
        &MetadatenHinweis::PlatzNichtImRaster { x: 14, y: -26 },
        "Raster",
        "grid",
        "@ 14, -26",
        &mit_zeile("block B: s = F/A  @ 10, -30"),
    );
    // der Platz gilt, wie er dasteht
    let g = lies_modell_alles(&mit_zeile("block B: s = F/A  @ 14, -26"));
    assert_eq!(
        g.metadaten.an_zeile(4).unwrap().anhang.platz,
        Some(Platz { x: 14, y: -26 })
    );
}

#[test]
fn nicht_geschlossene_klammer() {
    pruefe(
        &mit_zeile("block B: s = F/A {rotate: 90"),
        &MetadatenHinweis::KlammerOffen {
            schliessen: "}".into(),
        },
        "nicht geschlossen",
        "not closed",
        "0",
        &mit_zeile("block B: s = F/A {rotate: 90}"),
    );
}

#[test]
fn anhang_an_zeile_ohne_knoten_ist_ein_fehler() {
    let text = "quantity F [N] \"Last\"\npoint P: F = 3[N]  @ 10, 20\n";
    let g = lies_modell_alles(text);
    let f = g
        .fehler
        .iter()
        .find(|f| matches!(f.ursache, LeseUrsache::AnhangOhneKnoten { .. }))
        .unwrap();
    for (sprache, soll) in [
        (wirknetz_sprache::Sprache::De, "kein Knoten"),
        (wirknetz_sprache::Sprache::En, "not a node"),
    ] {
        let satz = wirknetz_sprache::mit(sprache, || f.ursache.to_string());
        assert!(satz.contains(soll), "{satz}");
    }
    let zeile = text.lines().nth(f.stelle.zeile - 1).unwrap();
    let gefunden: String = zeile
        .chars()
        .skip(f.stelle.spalte - 1)
        .take(f.stelle.laenge)
        .collect();
    assert_eq!(gefunden, "  @ 10, 20");
    let ks = Verzeichnis::neu("modell.wn", text, &HashMap::<String, String>::new())
        .korrekturen(f, &HashMap::<String, String>::new());
    let [
        Korrektur::Ersetze {
            stelle, text: neu, ..
        },
    ] = ks.as_slice()
    else {
        panic!("{ks:?}");
    };
    assert_eq!(neu, "");
    let mut zeile: Vec<char> = text.lines().nth(1).unwrap().chars().collect();
    zeile.drain(stelle.spalte - 1..stelle.spalte - 1 + stelle.laenge);
    let neu = format!(
        "quantity F [N] \"Last\"\n{}\n",
        zeile.iter().collect::<String>()
    );
    assert!(
        !lies_modell_alles(&neu)
            .fehler
            .iter()
            .any(|f| matches!(f.ursache, LeseUrsache::AnhangOhneKnoten { .. })),
        "{neu}"
    );
}

#[test]
fn drehung_und_spiegelung_typisiert() {
    for (grad, d) in Drehwinkel::ALLE.iter().map(|d| (d.grad(), *d)) {
        let g = lies_modell_alles(&mit_zeile(&format!("block B: s = F/A {{rotate: {grad}}}")));
        assert_eq!(g.metadaten.an_zeile(4).unwrap().anhang.drehung(), Some(d));
    }
    let g = lies_modell_alles(&mit_zeile("block B: s = F/A {mirror: yes}"));
    assert_eq!(
        g.metadaten.an_zeile(4).unwrap().anhang.spiegelung(),
        Some(Spiegelung::Ja)
    );
}

// --- Vertrag: die Rechnung merkt nichts ------------------------------------------------

fn sammle(wurzel: &Path, ordner: &Path, aus: &mut BTreeMap<String, String>, std: bool) {
    for eintrag in std::fs::read_dir(ordner).unwrap() {
        let pfad = eintrag.unwrap().path();
        if pfad.is_dir() {
            sammle(wurzel, &pfad, aus, std);
        } else if pfad.extension().is_some_and(|e| e == "wn") {
            let rel: Vec<String> = pfad
                .strip_prefix(wurzel)
                .unwrap()
                .components()
                .map(|c| c.as_os_str().to_str().unwrap().to_owned())
                .collect();
            let name = if std {
                format!("{STD}{}", rel.join("/"))
            } else {
                rel.join("/")
            };
            aus.insert(name, std::fs::read_to_string(&pfad).unwrap());
        }
    }
}

/// Hängt an jede Kopfzeile eines Knotens einen Platz (vor einem Kommentar).
fn mit_plaetzen(text: &str) -> String {
    let mut zufall = 12345_u64;
    let mut naechste = move || {
        zufall = zufall
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        i64::try_from((zufall >> 33) % 100).unwrap() * 10 - 200
    };
    let mut abschnitt = 0_u32;
    let mut aus = String::new();
    for zeile in text.lines() {
        let wort = zeile.split_whitespace().next().unwrap_or_default();
        if matches!(wort, "symbol" | "question") {
            abschnitt += 1;
        } else if wort == "end" {
            abschnitt = abschnitt.saturating_sub(1);
        }
        let knoten = matches!(wort, "quantity" | "block" | "part" | "domain") && abschnitt == 0;
        if knoten {
            let mut in_text = false;
            let ende = zeile
                .char_indices()
                .find(|(_, z)| {
                    if *z == '"' {
                        in_text = !in_text;
                    }
                    *z == '#' && !in_text
                })
                .map_or(zeile.len(), |(i, _)| i);
            let (kopf, rest) = zeile.split_at(ende);
            let (x, y) = (naechste(), naechste());
            writeln!(aus, "{} @ {x}, {y} {rest}", kopf.trim_end()).unwrap();
        } else {
            aus.push_str(zeile);
            aus.push('\n');
        }
    }
    aus
}

fn antworten(text: &str, pfad: &str, dateien: &BTreeMap<String, String>) -> Vec<String> {
    let g = lies_modell_alles_in(text, pfad, dateien);
    let Some(modell) = g.modell else {
        return vec![format!(
            "{:?}",
            g.fehler
                .iter()
                .map(|f| f.ursache.to_string())
                .collect::<Vec<_>>()
        )];
    };
    let mut aus = Vec::new();
    for frage in modell.fragen() {
        let Some(stellung) = frage.stellung() else {
            aus.push(format!("{}: nicht stellbar", frage.name()));
            continue;
        };
        if !stellung.bereiche().is_empty() {
            continue;
        }
        let struktur = Struktur::neu(stellung.modell(&modell));
        let antwort = struktur
            .pruefe(stellung.frage())
            .map_err(|f| format!("{f:?}"))
            .and_then(|g| {
                Ort::neu(&g, stellung.belegung())
                    .map_err(|f| format!("{f:?}"))?
                    .loese()
                    .map(|l| {
                        let werte: Vec<Option<f64>> =
                            modell.groessen().ids().map(|id| l.wert(id)).collect();
                        format!("{werte:?}")
                    })
                    .map_err(|f| format!("{f:?}"))
            });
        aus.push(format!("{}: {antwort:?}", frage.name()));
    }
    aus
}

#[test]
fn plaetze_aendern_keine_antwort() {
    let wurzel = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut dateien = BTreeMap::new();
    sammle(
        &wurzel.join("bibliothek"),
        &wurzel.join("bibliothek"),
        &mut dateien,
        true,
    );
    let mut modelle = BTreeMap::new();
    sammle(
        &wurzel.join("modelle"),
        &wurzel.join("modelle"),
        &mut modelle,
        false,
    );
    assert!(!modelle.is_empty() && !dateien.is_empty());
    let mut alle: Vec<(String, String)> = dateien.clone().into_iter().collect();
    alle.extend(modelle);
    let mut geprueft = 0;
    let mut angehaengt = 0;
    for (pfad, text) in &alle {
        let neu = mit_plaetzen(text);
        angehaengt += usize::from(&neu != text);
        // Die Kurvenscheibe rechnet je Frage Sekunden (eigener Test in kurvenscheibe.rs);
        // Plätze sind nur Metadaten, hier genügt, dass der Text liest.
        if pfad != "kurvenscheibe.wn" {
            let ohne = antworten(text, pfad, &dateien);
            let mit = antworten(&neu, pfad, &dateien);
            assert_eq!(ohne, mit, "{pfad}: Antworten ändern sich durch Plätze");
            geprueft += ohne.len();
        }
        let g = lies_modell_alles_in(&neu, pfad, &dateien);
        assert!(
            g.fehler.is_empty(),
            "{pfad}: Fehler durch Plätze: {:?}",
            g.fehler
        );
    }
    assert!(geprueft > 0 && angehaengt * 2 > alle.len());
}
