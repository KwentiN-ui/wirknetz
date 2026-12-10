//! M16 Teil 1: Stellen im Text. Jeder Lesefehler trifft das fehlerhafte Stück, alle Fehler
//! einer Datei auf einmal, Folgefehler als Folge erkennbar, jedes Element kennt seine
//! Herkunft im Text.
#![expect(
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    clippy::format_collect,
    reason = "Tests: Abbruch bei verletzter Annahme, eine Tabelle je Fehlertyp"
)]

use wirknetz_kern::textstelle::{Element, Stelle};
use wirknetz_kern::{
    BausteinFehler as B, Fehlerart, FormelFehler, HOECHSTENS_FEHLER, LeseFehler, LeseUrsache as L,
    Modell, ModellFehler as M, gefaltet, lies_modell, lies_modell_alles,
};
use wirknetz_kern::{Belegung, Frage, Ort, Struktur};

/// Der Text an einer Stelle.
fn an(text: &str, stelle: Stelle) -> String {
    text.lines()
        .nth(stelle.zeile - 1)
        .unwrap_or_else(|| panic!("keine Zeile {}", stelle.zeile))
        .chars()
        .skip(stelle.spalte - 1)
        .take(stelle.laenge)
        .collect()
}

/// Liest `text`, erwartet einen Fehler in Zeile `zeile`, der genau `stueck` trifft.
fn trifft(text: &str, zeile: usize, stueck: &str) -> LeseFehler {
    let fehler = lies_modell(text).expect_err(text);
    assert_eq!(fehler.stelle.zeile, zeile, "{text}\n{fehler}");
    assert_eq!(an(text, fehler.stelle), stueck, "{text}\n{fehler}");
    fehler
}

macro_rules! fall {
    ($text:expr, $zeile:expr, $stueck:expr, $muster:pat) => {{
        let text: &str = &$text;
        let f = trifft(text, $zeile, $stueck);
        assert!(matches!(f.ursache, $muster), "{text}\n{f:?}");
    }};
}

const K: &str = "groesse a [m]\ngroesse b [m]\n";

fn k(rest: &str) -> String {
    format!("{K}{rest}")
}

#[test]
fn jede_leseursache_trifft_ihr_stueck() {
    fall!("foo bar\n", 1, "foo", L::UnbekannteZeile { .. });
    fall!("groesse\n", 1, "", L::NameFehlt);
    fall!("groesse a m\n", 1, "m", L::EinheitFehlt);
    fall!("groesse a [ ]\n", 1, " ", L::EinheitLeer);
    fall!("groesse a [m] 1..x\n", 1, "1..x", L::BereichUnlesbar { .. });
    fall!("groesse a [m] \"abc\n", 1, "\"abc", L::BeschreibungOffen);
    fall!("groesse a [m] xyz\n", 1, "xyz", L::UnerwarteterText { .. });
    fall!(
        "groesse s [Pa] 320e6 \"Zulässig\"\n",
        1,
        "320e6",
        L::WertInGroesse { .. }
    );
    fall!(k("block B a = b\n"), 3, "B a = b", L::DoppelpunktFehlt);
    fall!(k("block B: a b\n"), 3, "a b", L::UnbekannterInhalt { .. });
    fall!(k("block B: waage a, b\n"), 3, "a, b", L::WaageOhneTrenner);
    fall!(
        k("block B: staerke a^x * b\n"),
        3,
        "a^x",
        L::StaerkeUnlesbar { .. }
    );
    fall!(
        k("block B: abhaengig a, q\n"),
        3,
        "q",
        L::UnbekannteGroesse { .. }
    );
    fall!(
        k("punkt P: q = 1\n"),
        3,
        "q",
        L::UnbekannteGroesseImPunkt { .. }
    );
    fall!(
        k("punkt P: a = x1, b = 2[m]\n"),
        3,
        "x1",
        L::PunktwertUnlesbar { .. }
    );
    fall!(k("punkt P: a 1\n"), 3, "a 1", L::PunktwertUnlesbar { .. });
    fall!(
        k("daten D: a, b\nunschaerfe D: 1, y\n"),
        4,
        "y",
        L::DatenwertUnlesbar { .. }
    );
    fall!(
        k("daten D: a, b\nzeile D: 1, 2±z\n"),
        4,
        "z",
        L::DatenwertUnlesbar { .. }
    );
    fall!(
        k("kennlinie L: a ueber b\n  1: 2\n  +x: 3\n"),
        5,
        "x",
        L::Formel { .. }
    );
    fall!(
        k("kennlinie L: a ueber b\n  1: 2\n  2: 3y\n"),
        5,
        "y",
        L::Formel { .. }
    );
    fall!(k("katalog W: a, b\n  x: 1, 2q\n"), 4, "q", L::Formel { .. });
    fall!(k("zeile D: 1, 2\n"), 3, "D", L::UnbekannteDatenreihe { .. });
    fall!(
        k("daten D: a, b\nzeile D: 1, x\n"),
        4,
        "x",
        L::DatenwertUnlesbar { .. }
    );
    fall!(
        k("faelle F:\nblock B: a = b\n"),
        3,
        "F",
        L::FallblockLeer { .. }
    );
    fall!(
        k("faelle F:\n  sonst: a = b\n  wenn a > b: a = 2*b\n"),
        4,
        "sonst:",
        L::SonstNichtZuletzt
    );
    fall!(
        k("stufen S: a ueber b\n  bis 2: 1\n  bis 1: 2\n"),
        5,
        "1",
        L::StufenNichtSteigend { .. }
    );
    fall!(
        k("faelle F:\n  wenn a = 1: a = b\n"),
        4,
        "a = 1",
        L::BedingungUnlesbar { .. }
    );
    fall!(
        k("faelle F:\n  wenn a > b oder a < b: a = b\n"),
        4,
        "oder",
        L::BedingungUnlesbar { .. }
    );
    fall!(
        k("faelle F:\n  wenn a > b: a <= b\n"),
        4,
        "a <= b",
        L::FallOhneGleichung { .. }
    );
    fall!(
        k("wenn a > b: a = b\n"),
        3,
        "wenn",
        L::FallzeileOhneBlock { .. }
    );
    fall!(
        k("stufen S: a b\n  bis 1: 1\n"),
        3,
        "a b",
        L::StufenKopfUnlesbar { .. }
    );
    fall!(
        k("kennlinie L: a ueber b\n  1: 2\n"),
        3,
        "L",
        L::Kennlinie(_)
    );
    fall!(
        k("kennlinie L: a ueber b\n  1: 2\n  1: 3\n"),
        5,
        "1: 3",
        L::Kennlinie(_)
    );
    fall!(k("1: 2\n"), 3, "1: 2", L::StuetzpunktOhneKennlinie { .. });
    fall!(
        "groesse a [m] aus 1, x\n",
        1,
        "1, x",
        L::ListeUnlesbar { .. }
    );
    fall!(
        k("katalog W: a\n  S235 1\n"),
        4,
        "S235 1",
        L::KatalogzeileUnlesbar { .. }
    );
    fall!(
        k("auswahl W: x, y\npunkt P: W = z\n"),
        4,
        "z",
        L::UnbekannteAuswahlzeile { .. }
    );
    fall!(
        k("faelle F:\n  wenn Q ist x: a = b\n"),
        4,
        "Q",
        L::KeineAuswahl { .. }
    );
    let je = "auswahl W: x, y\nstufen S: a ueber b je W\n";
    fall!(
        k(&format!("{je}  je: x, x\n  bis 1: 1, 2\n")),
        5,
        "x",
        L::SpaltenUngleichAuswahl { .. }
    );
    fall!(
        k(&format!("{je}  bis 1: 1, 2\n")),
        5,
        "bis 1: 1, 2",
        L::JeZeileFehlt { .. }
    );
    fall!(
        k(&format!("{je}  je: x, y\n  bis 1: 1\n")),
        6,
        "1",
        L::StufenzeileUnvollstaendig { .. }
    );
}

#[test]
fn fehler_in_formeln_nennen_die_stelle_in_der_formel() {
    fall!(
        k("block B: a = 2*q + b\n"),
        3,
        "q",
        L::Formel {
            fehler: FormelFehler::UnbekannteGroesse { .. },
            ..
        }
    );
    fall!(k("block B: a = sin(b\n"), 3, "", L::Formel { .. });
    fall!(k("block B: a = 2 $ b\n"), 3, "$", L::Formel { .. });
    // In Fällen, Bedingungen und Tabellen.
    fall!(
        k("faelle F:\n  wenn a > 2*q: a = b\n"),
        4,
        "q",
        L::Formel { .. }
    );
    fall!(k("faelle F:\n  sonst: a = q\n"), 4, "q", L::Formel { .. });
    fall!(
        k("stufen S: a ueber b\n  bis 1: 2*q\n"),
        4,
        "q",
        L::Formel { .. }
    );
    fall!(k("katalog W: a\n  x: 1*q\n"), 4, "q", L::Formel { .. });
    // Umlaute und zusammengesetzte Zeichen: Spalten in Zeichen.
    let text = "groesse Größe [m]\nblock Bä: Größe = 2*q\n";
    let f = trifft(text, 2, "q");
    assert_eq!(f.stelle.spalte, 21);
    let text = "groesse u\u{308}x [m]\n";
    let f = trifft(text, 1, "u\u{308}x");
    assert_eq!((f.stelle.spalte, f.stelle.laenge), (9, 3));
}

#[test]
fn jeder_modellfehler_trifft_sein_stueck() {
    fall!(
        "groesse 1a [m]\n",
        1,
        "1a",
        L::Modell(M::UngueltigerName { .. })
    );
    fall!(
        "groesse u\u{308} [m]\n",
        1,
        "u\u{308}",
        L::Modell(M::ZusammengesetztesZeichen { .. })
    );
    fall!(
        "groesse pi [1]\n",
        1,
        "pi",
        L::Modell(M::ReservierterName { .. })
    );
    fall!(
        k("groesse a [s]\n"),
        3,
        "a",
        L::Modell(M::DoppelteGroesse { .. })
    );
    fall!(
        k("block B: a = b\nblock B: a = 2*b\n"),
        4,
        "B",
        L::Modell(M::DoppelterBlock { .. })
    );
    fall!(
        k("punkt P: a = 1[m]\npunkt P: a = 2[m]\n"),
        4,
        "P",
        L::Modell(M::DoppelterPunkt { .. })
    );
    fall!(
        k("block B: abhaengig\n"),
        3,
        "abhaengig",
        L::Modell(M::LeererBlock { .. })
    );
    fall!(
        k("block B: abhaengig a, a\n"),
        3,
        "a",
        L::Modell(M::DoppelterPort { .. })
    );
    fall!(
        "groesse a [m] 2..1\n",
        1,
        "2..1",
        L::Modell(M::BereichVerkehrt { .. })
    );
    fall!(
        "groesse a [m] 1..inf\n",
        1,
        "1..inf",
        L::Modell(M::NichtEndlich)
    );
    fall!(
        k("punkt P: a = 1[m], a = 2[m]\n"),
        3,
        "a",
        L::Modell(M::DoppelterPunktwert { .. })
    );
    fall!(
        k("daten D: a\ndaten D: b\n"),
        4,
        "D",
        L::Modell(M::DoppelteDatenreihe { .. })
    );
    fall!(
        k("daten D:\n"),
        3,
        "D",
        L::Modell(M::DatenreiheOhneSpalte { .. })
    );
    fall!(
        k("daten D: a, a\n"),
        3,
        "a",
        L::Modell(M::DoppelteSpalte { .. })
    );
    fall!(
        k("daten D: a, b\nzeile D: 1\n"),
        4,
        "1",
        L::Modell(M::FalscheWertezahl { .. })
    );
    fall!(
        k("daten D: a, b\nzeile D: 1, -2\n"),
        4,
        "-2",
        L::Modell(M::DatenNichtPositiv { .. })
    );
    fall!(
        k("daten D: a\nunschaerfe D: 1\nunschaerfe D: 2\n"),
        5,
        "2",
        L::Modell(M::DoppelteUnschaerfe { .. })
    );
    fall!(
        "groesse a [m] -1..1\ngroesse b [m]\nblock B: staerke a * b\n",
        3,
        "a",
        L::Modell(M::StaerkeMitVorzeichen { .. })
    );
    fall!(
        "groesse a [1] ganz\n",
        1,
        "ganz",
        L::Modell(M::GanzOhneBereich { .. })
    );
    fall!(
        "groesse a [1] 0.1..0.9 ganz\n",
        1,
        "ganz",
        L::Modell(M::MengeLeer { .. })
    );
    fall!(
        "groesse a [1] aus 2, 1\n",
        1,
        "2, 1",
        L::Modell(M::ListeNichtSteigend { .. })
    );
    fall!(
        "groesse a [1] 1..2 aus 1, 3\n",
        1,
        "1, 3",
        L::Modell(M::ListeAusserhalbBereich { .. })
    );
    fall!(
        "auswahl W: x\nauswahl W: y\n",
        2,
        "W",
        L::Modell(M::DoppelteAuswahl { .. })
    );
    fall!("auswahl W:\n", 1, "", L::Modell(M::AuswahlOhneZeile { .. }));
    fall!(
        "auswahl W: x, y, x\n",
        1,
        "x",
        L::Modell(M::DoppelteZeile { .. })
    );
    // Seit M25: ohne Anführungszeichen ein Bezeichner, mit ihnen jeder Text ohne
    // kombinierende Zeichen.
    fall!(
        "auswahl W: x, 1y\n",
        1,
        "1y",
        L::Zeilenname(wirknetz_kern::zeilenname::Zeilennamenfehler::OhneAnfuehrungszeichen { .. })
    );
    fall!(
        "auswahl W: x, \"a\u{301}\"\n",
        1,
        "\"a\u{301}\"",
        L::Modell(M::UngueltigeZeile { .. })
    );
    fall!(
        k("katalog W: a, a\n  x: 1, 2\n"),
        3,
        "a",
        L::Modell(M::DoppelteKatalogspalte { .. })
    );
    fall!(
        k("katalog W: a, b\n  x: 1\n"),
        4,
        "x",
        L::Modell(M::KatalogzeileUnvollstaendig { .. })
    );
    fall!(
        k("katalog W: a\n  x: 1\n  x: 2\n"),
        5,
        "x",
        L::Modell(M::DoppelteZeile { .. })
    );
    // FremdeKennung, FremdeDatenreihe, FremdeAuswahl, FalscheWahl und ZuVieleEintraege
    // entstehen nur über den ModellBauer mit fremden Kennungen, nie aus einem Text.
}

const STUFE: &str = "baustein S\ngroesse x [m] waehlbar 1..2\nauswahl W: p, q\nende\n";

#[test]
fn jeder_bausteinfehler_trifft_sein_stueck() {
    let s = |rest: &str| format!("{STUFE}{rest}");
    fall!(
        k("teil s: Nix\n"),
        3,
        "Nix",
        L::Baustein(B::UnbekannterBaustein { .. })
    );
    let spaeter = format!("teil t: S\n{STUFE}");
    fall!(spaeter, 1, "S", L::Baustein(B::BausteinSpaeter { .. }));
    fall!(
        s("baustein S\nende\n"),
        5,
        "S",
        L::Baustein(B::BausteinDoppelt { .. })
    );
    fall!(
        "baustein S\ngroesse x [1]\n",
        1,
        "S",
        L::Baustein(B::EndeFehlt { .. })
    );
    fall!("ende\n", 1, "ende", L::Baustein(B::EndeAllein));
    fall!(
        "baustein S\npunkt P: x = 1\nende\n",
        2,
        "punkt",
        L::Baustein(B::VerbotenImBaustein { .. })
    );
    fall!(
        "baustein A\nteil b: B\nende\nbaustein B\nteil a: A\nende\n",
        5,
        "A",
        L::Baustein(B::BausteinKreis { .. })
    );
    fall!(
        s("groesse y [m]\nteil t: S (q = y)\n"),
        6,
        "q",
        L::Baustein(B::GleichsetzenInnenUnbekannt { .. })
    );
    fall!(
        s("teil t: S (x = q)\n"),
        5,
        "q",
        L::Baustein(B::GleichsetzenAussenUnbekannt { .. })
    );
    fall!(
        s("groesse y [s]\nteil t: S (x = y)\n"),
        6,
        "x = y",
        L::Baustein(B::EinheitUngleich { .. })
    );
    fall!(
        s("groesse y [m] 3..4\nteil t: S (x = y)\n"),
        6,
        "x = y",
        L::Baustein(B::BereichLeer { .. })
    );
    fall!(
        s("groesse y [m] -1..3\nteil t: S (x = y)\n"),
        6,
        "x = y",
        L::Baustein(B::WertartUngleich { .. })
    );
    fall!(
        s("groesse y [m] unsicher\nteil t: S (x = y)\n"),
        6,
        "x = y",
        L::Baustein(B::ArtWiderspruch { .. })
    );
    fall!(
        s("groesse y [m]\ngroesse z [m]\nteil t: S (x = y, x = z)\n"),
        7,
        "x",
        L::Baustein(B::InnenDoppelt { .. })
    );
    fall!(
        s("groesse t [m]\nteil t: S\n"),
        6,
        "t",
        L::Baustein(B::TeilWieGroesse { .. })
    );
    fall!(
        s("teil t: S\nteil t: S\n"),
        6,
        "t",
        L::Baustein(B::TeilDoppelt { .. })
    );
    fall!(
        s("teil t: S (x)\n"),
        5,
        "x",
        L::Baustein(B::TeilUnlesbar { .. })
    );
    fall!(
        s("auswahl V: p, r\nteil t: S (W = V)\n"),
        6,
        "W = V",
        L::Baustein(B::AuswahlUngleich { .. })
    );
    fall!(
        "baustein S\ngroesse x [1] 1..5 ganz\nende\ngroesse y [1] aus 1, 2\nteil t: S (x = y)\n",
        5,
        "x = y",
        L::Baustein(B::WertemengeUngleich { .. })
    );
    // Ein Fehler im Baustein steht im Baustein.
    fall!(
        "baustein S\ngroesse x [m]\nblock V: x = 2*q\nende\n",
        3,
        "q",
        L::Formel { .. }
    );
}

#[test]
fn fuenf_unabhaengige_fehler_und_ein_rechenbares_modell() {
    let text = "\
groesse a [m]
groesse b [m] 2..1
block B1: a = 2*q
groesse c [m]
punkt P: c = x
block B2: a = c
foo
groesse d [m]
block B3: d = 3*c
daten D: a, a
";
    let gelesen = lies_modell_alles(text);
    let zeilen: Vec<usize> = gelesen.fehler.iter().map(|f| f.stelle.zeile).collect();
    assert_eq!(zeilen, [2, 3, 5, 7, 10], "{:#?}", gelesen.fehler);
    assert!(gelesen.fehler.iter().all(|f| f.art == Fehlerart::Eigen));
    let modell = gelesen.modell.expect("Modell aus dem Rest");
    assert_eq!(modell.bloecke().len(), 2);
    assert!(modell.block_id("B2").is_some() && modell.block_id("B3").is_some());
    let struktur = Struktur::neu(&modell);
    let a = modell.groesse_id("a").unwrap();
    let c = modell.groesse_id("c").unwrap();
    let geprueft = struktur.pruefe(&Frage::neu(vec![a], vec![c])).unwrap();
    let mut belegung = Belegung::neu();
    for g in geprueft.groessen_im_ausschnitt() {
        belegung.setze(g, 1.0);
    }
    belegung.setze(a, 6.0);
    let loesung = Ort::neu(&geprueft, &belegung).unwrap().loese().unwrap();
    assert!((loesung.wert(c).unwrap() - 6.0).abs() < 1e-9);
    // `lies_modell` gibt den ersten Fehler wie bisher.
    assert_eq!(lies_modell(text).unwrap_err().stelle.zeile, 2);
}

#[test]
fn folgen_einer_fehlerhaften_groesse_sind_als_folge_erkennbar() {
    let text = "\
groesse a [m]
groesse b [m] 2..1
block B1: a = 2*b
block B2: abhaengig a, b
punkt P: b = 1[m]
";
    let gelesen = lies_modell_alles(text);
    let arten: Vec<(usize, Fehlerart)> = gelesen
        .fehler
        .iter()
        .map(|f| (f.stelle.zeile, f.art))
        .collect();
    assert_eq!(
        arten,
        [
            (2, Fehlerart::Eigen),
            (3, Fehlerart::Folge),
            (4, Fehlerart::Folge),
            (5, Fehlerart::Folge)
        ]
    );
    assert!(
        gelesen.fehler[0]
            .to_string()
            .starts_with("Zeile 2, Spalte 15")
    );
    assert!(gelesen.fehler[1].to_string().ends_with("(Folgefehler)"));
    // Eine wirklich unbekannte Größe bleibt ein eigener Fehler.
    let gelesen = lies_modell_alles("groesse a [m]\nblock B: a = 2*q\n");
    assert_eq!(gelesen.fehler[0].art, Fehlerart::Eigen);
}

#[test]
fn fehlerhafter_baustein_faellt_ganz_weg_seine_teile_sind_folgen() {
    let text = "\
baustein S
groesse x [m]
block V: x = 2*q
ende
groesse y [m]
teil s1: S (x = y)
block A: y = 2*s1.x
";
    let gelesen = lies_modell_alles(text);
    let arten: Vec<(usize, Fehlerart)> = gelesen
        .fehler
        .iter()
        .map(|f| (f.stelle.zeile, f.art))
        .collect();
    assert_eq!(
        arten,
        [
            (3, Fehlerart::Eigen),
            (6, Fehlerart::Folge),
            (7, Fehlerart::Folge)
        ],
        "{:#?}",
        gelesen.fehler
    );
    let modell = gelesen.modell.unwrap();
    assert!(modell.teile().is_empty());
}

#[test]
fn hoechstens_tausend_fehler() {
    let text: String = (0..1200)
        .map(|i| format!("block B{i}: q{i} = 1\n"))
        .collect();
    let gelesen = lies_modell_alles(&text);
    assert_eq!(gelesen.fehler.len(), HOECHSTENS_FEHLER + 1);
    assert_eq!(
        gelesen.fehler.last().unwrap().ursache,
        L::WeitereAusgelassen
    );
    assert!(gelesen.modell.is_none());
}

/// Prüft für jedes Element: Das Stück an seiner Stelle ist sein Name (für Elemente aus
/// Bausteinen der Name im Baustein, für Katalogspalten der Name des Katalogs) und liegt in
/// seinen Zeilen.
fn pruefe_stellen(text: &str, modell: &Modell) -> usize {
    let mut geprueft = 0;
    let mut pruefe = |element: Element<'_>, name: &str| {
        let fundort = modell
            .stelle(element)
            .unwrap_or_else(|| panic!("{element:?} {name} ohne Stelle"));
        let stueck = an(text, fundort.name);
        // Elemente aus Bausteinen heißen im Baustein ohne die Teilpfade.
        let lokal = name
            .splitn(fundort.teile.len() + 1, '.')
            .last()
            .unwrap_or(name);
        assert!(!stueck.is_empty(), "{name}");
        assert!(
            gefaltet(lokal).starts_with(gefaltet(&stueck).as_ref()),
            "{element:?}: {lokal} an {:?} ist {stueck:?}",
            fundort.name
        );
        assert!(fundort.zeilen.erste <= fundort.name.zeile);
        assert!(fundort.name.zeile <= fundort.zeilen.letzte);
        for teil in &fundort.teile {
            assert!(!an(text, *teil).is_empty());
        }
        geprueft += 1;
    };
    for (id, g) in modell.groessen().iter() {
        pruefe(Element::Groesse(id), g.name());
    }
    for (id, b) in modell.bloecke().iter() {
        pruefe(Element::Block(id), b.name());
    }
    for (id, a) in modell.auswahlen().iter() {
        pruefe(Element::Auswahl(id), a.name());
    }
    for (id, t) in modell.teile().iter() {
        pruefe(Element::Teil(id), t.name());
    }
    for (i, p) in modell.punkte().iter().enumerate() {
        pruefe(Element::Punkt(i), p.name());
    }
    for (id, d) in modell.datenreihen().iter() {
        pruefe(Element::Datenreihe(id), d.name());
    }
    geprueft
}

#[test]
fn stellen_aller_elemente_beginnen_mit_ihrem_namen() {
    for datei in [
        "getriebestufe_diskret.wn",
        "getriebe_kette.wn",
        "messgerät_umlaute.wn",
    ] {
        let pfad = format!("{}/../modelle/{datei}", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(&pfad).unwrap();
        let modell = lies_modell(&text).unwrap();
        let zahl = pruefe_stellen(&text, &modell);
        assert!(zahl > 10, "{datei}: {zahl}");
    }
    // Teile der Kette: Elemente aus dem Baustein nennen das Teil, Bausteine ihre Zeilen.
    let pfad = format!(
        "{}/../modelle/getriebe_kette.wn",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&pfad).unwrap();
    let modell = lies_modell(&text).unwrap();
    let teil = modell.teile().iter().next().unwrap().1;
    let g = teil.groessen()[0];
    let fundort = modell.stelle(Element::Groesse(g)).unwrap();
    assert_eq!(fundort.teile.len(), 1);
    assert_eq!(an(&text, fundort.teile[0]), teil.name());
    let baustein = teil.baustein();
    let fundort = modell.stelle(Element::Baustein(baustein)).unwrap();
    assert_eq!(an(&text, fundort.name), baustein);
    assert!(fundort.zeilen.letzte > fundort.zeilen.erste);
    let ende = text.lines().nth(fundort.zeilen.letzte - 1).unwrap().trim();
    assert!(ende.starts_with("ende"), "{ende}");
}

#[test]
fn folge_nur_bei_fehlerhaftem_element_derselben_art() {
    // Ein fehlerhafter Block `a1` macht eine fehlende Größe `a1` nicht zur Folge.
    let text = "groesse b [m]\nblock a1: q = 2\npunkt P: a1 = 1\n";
    let gelesen = lies_modell_alles(text);
    let arten: Vec<Fehlerart> = gelesen.fehler.iter().map(|f| f.art).collect();
    assert_eq!(
        arten,
        [Fehlerart::Eigen, Fehlerart::Eigen],
        "{:?}",
        gelesen.fehler
    );
}
