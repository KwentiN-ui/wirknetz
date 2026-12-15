//! Verläufe über einer Laufgröße (Scheibe 7): Vertrag zwischen Dienst und Oberfläche für den
//! Balken aus `modelle/balken.wn` (Kurven, Kennzahl `f`, Nachweis für alle Stellen,
//! Bedingungen an Stellen).
#![expect(
    clippy::many_single_char_names,
    reason = "kurze Namen für Bild, Marke, Nachweis"
)]

use dienst::{Bestand, Quelle};
use protokoll::{
    BandAnfrage, Bandherkunft, Bereichsangabe, BlockName, Eintrag, Frage, GeisterAnfrage,
    GroesseName, Laufbewertung, Markenart, ModellName, Rolle,
};

fn frage(bekannt: &[(&str, &str)], gesucht: &[&str], nachweise: &[&str]) -> Frage {
    Frage {
        modell: ModellName::neu("balken"),
        groessen: bekannt
            .iter()
            .map(|(g, w)| Eintrag {
                groesse: GroesseName::neu(*g),
                rolle: Rolle::Bekannt((*w).to_owned()),
            })
            .chain(gesucht.iter().map(|g| Eintrag {
                groesse: GroesseName::neu(*g),
                rolle: Rolle::Gesucht,
            }))
            .collect(),
        nachweise: nachweise.iter().map(|n| BlockName::neu(*n)).collect(),
        start: None,
        zusatz: Vec::new(),
        wahlen: Vec::new(),
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
        spanne: None,
        achsen: Vec::new(),
    }
}

#[test]
fn balken_liefert_laufbild() {
    let b = Bestand::aus_quellen([(
        ModellName::neu("balken"),
        Quelle::Text(include_str!("../../modelle/balken.wn").to_owned()),
    )]);
    let f = frage(
        &[
            ("q", "10000"),
            ("F", "20000"),
            ("a", "1.2"),
            ("L", "2"),
            ("E", "210e9"),
            ("b", "0.05"),
            ("h", "0.1"),
            ("sig_zul", "160e6"),
        ],
        &["f", "w", "M", "V"],
        &["Nachweise: Durchbiegung", "Nachweise: Spannung"],
    );
    let a = b.frage(&f).unwrap();
    assert!(a.einfluss_offen.is_none());
    // Nur f ist eine Zahl; w und M sind Kurven.
    assert_eq!(a.ergebnisse.len(), 1);
    let [bild] = a.laeufe.as_slice() else {
        panic!("ein Laufbild erwartet: {:?}", a.laeufe.len());
    };
    assert_eq!(bild.lauf.als_str(), "x");
    let namen: Vec<&str> = bild.kurven.iter().map(|k| k.feld.als_str()).collect();
    assert_eq!(
        namen,
        ["w", "M", "V"],
        "nur die gesuchten Verläufe: {namen:?}"
    );
    assert!(bild.kurven.iter().all(|k| k.werte.len() == bild.x.len()));
    // Kette der Ableitungen: w, phi, M, V (phi nicht gesucht, also nicht im Bild).
    let stufe = |n: &str| bild.kurve(&GroesseName::neu(n)).unwrap().stufe;
    assert_eq!([stufe("w"), stufe("V")], [Some(0), Some(3)]);
    assert_eq!(bild.bereich(), Some((0.0, 2.0)));
    // Bruchstelle an der Einzellast.
    assert!(
        bild.bruchstellen.iter().any(|x| (x - 1.2).abs() < 1e-9),
        "{:?}",
        bild.bruchstellen
    );
    // Vier Bedingungen: w(0), phi(0), w(L), M(L).
    let mut bed: Vec<(String, u8, f64)> = bild
        .bedingungen
        .iter()
        .map(|c| (c.feld.als_str().to_owned(), c.ordnung, c.stelle))
        .collect();
    bed.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.total_cmp(&b.2)));
    assert_eq!(
        bed,
        [
            ("M".to_owned(), 0, 2.0),
            ("phi".to_owned(), 0, 0.0),
            ("w".to_owned(), 0, 0.0),
            ("w".to_owned(), 0, 2.0)
        ]
    );
    // Kennzahl f = max(abs(w)) sitzt auf w, im Innern, mit dem Wert von f.
    let m = bild
        .marken
        .iter()
        .find(|m| m.art == Markenart::Groesster)
        .unwrap();
    assert_eq!(m.feld.as_ref().unwrap().als_str(), "w");
    let (g, wert) = m.groesse.as_ref().unwrap();
    assert_eq!(g.als_str(), "f");
    let w = bild.kurve(&GroesseName::neu("w")).unwrap();
    let (i, groesster) = w.groesster_betrag().unwrap();
    assert!((groesster.abs() / wert - 1.0).abs() < 1e-3);
    assert!((bild.x[i] - m.stelle).abs() < 1e-9);
    // Der Sprung der Querkraft bei a.
    assert!(
        bild.marken
            .iter()
            .any(|m| m.art == Markenart::Sprung && (m.stelle - 1.2).abs() < 1e-9)
    );
    // Spannung für alle Stellen: Auslastungskurve, größter Wert an der Stelle des Kerns.
    let n = bild
        .nachweise
        .iter()
        .find(|n| n.block.name().als_str() == "Nachweise: Spannung")
        .unwrap();
    assert_eq!(n.bewertung, Laufbewertung::Auslastung);
    let groesste = n
        .werte
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, v)| v.is_finite())
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();
    assert!((bild.x[groesste.0] - n.stelle.unwrap()).abs() < 0.05);
    // Der Nachweis über f ist kein Lauf-Nachweis.
    assert_eq!(bild.nachweise.len(), 1);

    // Warmer Start beim Ziehen: nach einer Frage mit anderem h liefert dieselbe Frage
    // dieselbe Durchbiegung wie kalt.
    let mut gezogen = f.clone();
    for e in &mut gezogen.groessen {
        if e.groesse.als_str() == "h" {
            e.rolle = Rolle::Bekannt("0.12".to_owned());
        }
    }
    let kalt = m.groesse.as_ref().unwrap().1;
    let bei_h12 = durchbiegung(&b.frage(&gezogen).unwrap()).unwrap();
    let warm = durchbiegung(&b.frage(&f).unwrap()).unwrap();
    assert!(bei_h12 < kalt);
    assert!((warm / kalt - 1.0).abs() < 1e-9, "warm {warm}, kalt {kalt}");
}

/// Ohne gesuchten Verlauf kein Laufbild, außer ein Nachweis der Frage gilt für alle
/// Stellen: Dann steht nur er im Bild.
#[test]
fn balken_zeigt_nur_gesuchte_verlaeufe() {
    let b = Bestand::aus_quellen([(
        ModellName::neu("balken"),
        Quelle::Text(include_str!("../../modelle/balken.wn").to_owned()),
    )]);
    let bekannt = [
        ("q", "10000"),
        ("F", "20000"),
        ("a", "1.2"),
        ("L", "2"),
        ("E", "210e9"),
        ("b", "0.05"),
        ("h", "0.1"),
        ("sig_zul", "160e6"),
    ];
    let a = b.frage(&frage(&bekannt, &["f"], &[])).unwrap();
    assert!(a.laeufe.is_empty(), "{:?}", a.laeufe);
    let a = b
        .frage(&frage(&bekannt, &["f"], &["Nachweise: Spannung"]))
        .unwrap();
    let [bild] = a.laeufe.as_slice() else {
        panic!("ein Laufbild erwartet: {:?}", a.laeufe.len());
    };
    assert!(bild.kurven.is_empty());
    assert!(bild.marken.is_empty());
    assert_eq!(bild.nachweise.len(), 1);
    assert!(bild.nachweise[0].werte.iter().any(|w| w.is_finite()));
    // `checks Nachweise` nennt die Gruppe: Beide Ungleichungen gehören zur Frage (die Frage
    // wird gestellt statt „Block Nachweise gibt es nicht“); ein Laufbild hat nur die über dem
    // Verlauf, hier die Spannung.
    let a = b.frage(&frage(&bekannt, &["f"], &["Nachweise"])).unwrap();
    let [bild] = a.laeufe.as_slice() else {
        panic!("ein Laufbild erwartet: {:?}", a.laeufe.len());
    };
    assert_eq!(bild.nachweise.len(), 1);
}

fn durchbiegung(a: &protokoll::Antwort) -> Option<f64> {
    let m = a
        .laeufe
        .first()?
        .marken
        .iter()
        .find(|m| m.art == Markenart::Groesster)?;
    Some(m.groesse.as_ref()?.1)
}

#[test]
fn balken_liefert_geisterkurven() {
    let b = Bestand::aus_quellen([(
        ModellName::neu("balken"),
        Quelle::Text(include_str!("../../modelle/balken.wn").to_owned()),
    )]);
    let f = frage(
        &[
            ("q", "10000"),
            ("F", "20000"),
            ("a", "1.2"),
            ("L", "2"),
            ("E", "210e9"),
            ("b", "0.05"),
            ("h", "0.1"),
            ("sig_zul", "160e6"),
        ],
        &["f", "w", "M"],
        &["Nachweise: Spannung"],
    );
    let a = b.frage(&f).unwrap();
    let bild = a.laeufe.first().unwrap();
    let w = bild.kurve(&GroesseName::neu("w")).unwrap();
    let (i, _) = w.groesster_betrag().unwrap();
    let geister = |g: &str| {
        b.geister(&GeisterAnfrage {
            frage: f.clone(),
            bekannt: GroesseName::neu(g),
        })
        .unwrap()
    };
    // w ~ h^-3: +10 % h ändert w um -0,3 w; die Stützstellen bleiben; M hängt nicht von h ab
    // und bekommt keinen Geist.
    let h = geister("h");
    let gh = h.laeufe.first().unwrap();
    assert_eq!(gh.lauf, bild.lauf);
    let dw = gh.kurven.iter().find(|k| k.feld.als_str() == "w").unwrap();
    assert_eq!(dw.dwerte.len(), bild.x.len());
    assert!((dw.dwerte[i] / w.werte[i] + 0.3).abs() < 1e-6);
    assert!(dw.dx.iter().all(|d| d.abs() < 1e-12));
    assert!(gh.kurven.iter().all(|k| k.feld.als_str() != "M"));
    // Auslastung ~ 1/W ~ h^-2: +10 % h ändert sie um -0,2 je Stelle.
    let n = bild.nachweise.first().unwrap();
    let gn = gh.nachweise.first().unwrap();
    assert_eq!(gn.block, n.block);
    assert_eq!(gn.dwerte.len(), bild.x.len());
    for (d, w) in gn.dwerte.iter().zip(&n.werte) {
        assert!((d + 0.2 * w).abs() < 1e-6 * w.abs().max(1e-3), "{d} {w}");
    }
    // +10 % L: das Ende wandert um 0,2 m mit.
    let l = geister("L");
    let dl = l.laeufe.first().unwrap().kurven.first().unwrap();
    assert!((dl.dx.last().unwrap() - 0.2).abs() < 1e-9);
}

/// Band um die Verläufe und den Nachweis für alle Stellen (Scheibe 7 Teil B): Mit `F = 0` ist `w` linear in `q`, über
/// `q = 5..15 kN/m` also zwischen 0,5 und 1,5 mal dem Verlauf am Arbeitspunkt. Ohne
/// Bereich und ohne unsichere Größen gibt es keinen Kasten.
#[test]
fn balken_liefert_band_ueber_bereich() {
    let b = Bestand::aus_quellen([(
        ModellName::neu("balken"),
        Quelle::Text(include_str!("../../modelle/balken.wn").to_owned()),
    )]);
    let mut f = frage(
        &[
            ("q", "10000"),
            ("F", "0"),
            ("a", "1"),
            ("L", "2"),
            ("E", "210e9"),
            ("b", "0.05"),
            ("h", "0.1"),
            ("sig_zul", "160e6"),
        ],
        &["w", "M"],
        &["Nachweise: Spannung", "Nachweise: Durchbiegung"],
    );
    let leer = b.band(&BandAnfrage { frage: f.clone() }).unwrap();
    assert!(leer.kasten.is_empty());
    assert_eq!(leer.baender, Ok(Vec::new()));

    f.bereiche.push(Bereichsangabe {
        groesse: GroesseName::neu("q"),
        von: "5000".to_owned(),
        bis: "15000".to_owned(),
    });
    let antwort = b.band(&BandAnfrage { frage: f }).unwrap();
    assert_eq!(antwort.kasten.len(), 1);
    assert_eq!(antwort.kasten[0].herkunft, Bandherkunft::Bereich);
    let laeufe = antwort.baender.unwrap();
    let w = laeufe[0]
        .kurven
        .iter()
        .find(|k| k.feld.als_str() == "w")
        .unwrap();
    assert_eq!(w.wirkende, [GroesseName::neu("q")]);
    assert!((w.x.last().unwrap() - 2.0).abs() < 1e-12);
    let skala = w
        .oben
        .iter()
        .chain(&w.unten)
        .fold(0.0_f64, |m, v| m.max(v.abs()));
    for (u, o) in w.unten.iter().zip(&w.oben) {
        // Mitte des Bands = Wert am Arbeitspunkt, halbe Breite = halber Wert.
        let mitte = (u + o) / 2.0;
        assert!(((o - u) - mitte.abs()).abs() < 1e-6 * skala, "{u} {o}");
    }
    // Der Nachweis für alle Stellen bekommt sein Band (Auslastung ∝ q), der über die
    // Kennzahl f nicht.
    assert_eq!(laeufe[0].nachweise.len(), 1);
    let n = &laeufe[0].nachweise[0];
    assert_eq!(n.block.name().als_str(), "Nachweise: Spannung");
    for (u, o) in n.unten.iter().zip(&n.oben) {
        assert!((o - 3.0 * u).abs() < 1e-6 * o.abs().max(1e-3), "{u} {o}");
    }
}
