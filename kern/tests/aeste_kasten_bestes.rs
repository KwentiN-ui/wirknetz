//! L3 Teil B: Unschärfe (Kasten) und Bestes bleiben auf dem Ast des Arbeitspunkts. Probefall
//! ist das Rechteck `A = x*(10 m - x)`: zu jedem A unter 25 m² gibt es zwei Breiten, der
//! obere Ast hat x > 5 m, der untere x < 5 m, beide laufen bei A = 25 m² zusammen.
#![expect(
    clippy::unwrap_used,
    reason = "Tests: Abbruch bei verletzter Annahme, Formelzeichen wie im Modell"
)]
use wirknetz_kern::{
    Belegung, Bestes, BestesFrage, Frage, Kastengroesse, Kastensuche, Struktur, Suche, Ziel,
    Zielrichtung, lies_modell,
};

const RECHTECK: &str = "quantity x [m] 0.1..9.9\nquantity A [m^2] 0..\n\
block Flaeche: A = x*(10[m] - x)\n";

/// Band von x über A in `von..bis`, Arbeitspunkt A = `a`, mit oder ohne Startwert für x.
fn band_x(a: f64, start_x: Option<f64>, von: f64, bis: f64) -> (f64, f64, bool) {
    let modell = lies_modell(RECHTECK).unwrap();
    let struktur = Struktur::neu(&modell);
    let (x, aa) = (
        modell.groesse_id("x").unwrap(),
        modell.groesse_id("A").unwrap(),
    );
    let kasten = [Kastengroesse::neu(aa, von, bis).unwrap()];
    let frage = Frage::aus_namen(&modell, &["A"], &["x"])
        .unwrap()
        .mit_streuung(kasten);
    let frage = struktur.pruefe(&frage).unwrap();
    let mut b = Belegung::neu();
    b.setze(aa, a);
    if let Some(s) = start_x {
        b.setze(x, s);
    }
    let erg = Kastensuche::neu(&frage, &b, &kasten, 1000).unwrap().loese();
    let band = erg.groesse(x).unwrap().band().unwrap();
    (
        band.kleinster().wert(),
        band.groesster().wert(),
        erg.anderer_ast().is_some(),
    )
}

#[test]
fn kasten_bleibt_auf_dem_oberen_ast() {
    // A = 16 +-25 %: x läuft von 5 + sqrt(25 - 20) = 7,24 bis 5 + sqrt(25 - 12) = 8,61.
    let (lo, hi, andere) = band_x(16.0, Some(8.0), 12.0, 20.0);
    assert!(
        (lo - 7.236).abs() < 1e-2 && (hi - 8.606).abs() < 1e-2,
        "{lo} {hi}"
    );
    assert!(!andere);
}

#[test]
fn kasten_bleibt_auf_dem_unteren_ast() {
    let (lo, hi, andere) = band_x(16.0, Some(2.0), 12.0, 20.0);
    assert!(
        (lo - 1.394).abs() < 1e-2 && (hi - 2.764).abs() < 1e-2,
        "{lo} {hi}"
    );
    assert!(!andere);
}

/// Reicht der Kasten über den Umkehrpunkt (A = 25) hinaus, ist die Ecke dahinter nicht
/// rechenbar; im Band stehen nur Werte des oberen Asts (x >= 5), keine vom unteren.
#[test]
fn kasten_ueber_den_umkehrpunkt_mischt_keine_aeste() {
    let modell = lies_modell(RECHTECK).unwrap();
    let struktur = Struktur::neu(&modell);
    let (x, aa) = (
        modell.groesse_id("x").unwrap(),
        modell.groesse_id("A").unwrap(),
    );
    let kasten = [Kastengroesse::neu(aa, 20.0, 30.0).unwrap()];
    let frage = struktur
        .pruefe(
            &Frage::aus_namen(&modell, &["A"], &["x"])
                .unwrap()
                .mit_streuung(kasten),
        )
        .unwrap();
    let mut b = Belegung::neu();
    b.setze(aa, 22.0);
    b.setze(x, 8.0);
    let erg = Kastensuche::neu(&frage, &b, &kasten, 1000).unwrap().loese();
    assert!(
        erg.nicht_rechenbar().is_some(),
        "Ecke A = 30 hat keine Lösung"
    );
    let band = erg.groesse(x).unwrap().band().unwrap();
    assert!(
        band.kleinster().wert() >= 5.0 - 1e-6,
        "{}",
        band.kleinster().wert()
    );
    assert!(
        band.groesster().wert() <= 8.0,
        "{}",
        band.groesster().wert()
    );
}

/// Das Kleinste x, wenn A frei in 1..30 läuft und bei A = 16, x = 8 beginnt: auf dem oberen
/// Ast sinkt x bis zum Umkehrpunkt (5 m); der untere Ast reichte weit darunter.
#[test]
fn bestes_bleibt_auf_dem_oberen_ast() {
    let modell = lies_modell(
        "quantity x [m] 0.1..9.9\nquantity A [m^2] 1..30\n\
block Flaeche: A = x*(10[m] - x)\n",
    )
    .unwrap();
    let struktur = Struktur::neu(&modell);
    let (x, aa) = (
        modell.groesse_id("x").unwrap(),
        modell.groesse_id("A").unwrap(),
    );
    let frage = struktur
        .pruefe(&Frage::aus_namen(&modell, &["A"], &["x"]).unwrap())
        .unwrap();
    let mut start = Belegung::neu();
    start.setze(aa, 16.0);
    start.setze(x, 8.0);
    let bestes = BestesFrage::neu(
        &frage,
        Ziel {
            groesse: x,
            richtung: Zielrichtung::Kleinstes,
        },
        &[aa],
        start,
    )
    .unwrap();
    let erg = Suche::neu(&bestes).unwrap().loese();
    let z = match &erg {
        Bestes::Gefunden(g) => g.ort.ziel(),
        anders => panic!("{anders:?}"),
    };
    assert!((5.0 - 1e-6..5.6).contains(&z), "x = {z}");
}
