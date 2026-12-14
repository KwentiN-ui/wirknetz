//! Vertrag für die Unschärfe der Antwort (Scheibe 6, Teil B, Kern M26 Teil 1): Bänder,
//! Zustand der Nachweise, Anteile über die Protokoll-Typen.

use dienst::{Bestand, Quelle};
use protokoll::{
    Bandzustand, BlockName, Frage, GroesseName, Kastenguete, ModellName, UnschaerfeAnfrage,
};

const NACHWEISE: &str = include_str!("../../modelle/messgeraet_nachweise.wn");

/// Die gespeicherte Frage `Toleranz` des Messgeräts als Frage der Adresse.
fn toleranz() -> Frage {
    let mut paare: Vec<(&str, &str)> = Vec::new();
    let bekannt: Vec<String> = [
        "S:56e3",
        "L:0.2",
        "c:0.01",
        "b:0.076",
        "h:0.0133",
        "E:210e9",
        "sig_zul:250e6",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    for b in &bekannt {
        paare.push(("bekannt", b));
    }
    paare.push(("streut", "E:200e9..215e9"));
    paare.push(("streut", "sig_zul:230e6..260e6"));
    paare.push(("gesucht", "eps"));
    paare.push(("nachweis", "Spannungsnachweis"));
    paare.push(("start", "Bezug"));
    Frage::aus_abfrage(ModellName::neu("nachweise"), paare)
}

#[test]
fn band_der_anzeige_und_nachweis_haelt_nur_am_wert() {
    let b = Bestand::aus_quellen([(ModellName::neu("nachweise"), Quelle::Text(NACHWEISE.into()))]);
    let u = b
        .unschaerfe(&UnschaerfeAnfrage { frage: toleranz() })
        .unwrap();
    let eps = GroesseName::neu("eps");
    let band = u.gesamt.gesucht(&eps).unwrap();
    let (klein, gross) = (
        band.kleinster.as_ref().unwrap(),
        band.groesster.as_ref().unwrap(),
    );
    let am = band.am_wert.unwrap();
    assert!(
        klein.wert < am && am < gross.wert,
        "{klein:?} {am} {gross:?}"
    );
    // Größte Dehnung am kleinsten E-Modul, an einer Ecke.
    assert!(
        gross
            .stelle
            .werte
            .iter()
            .any(|(g, w)| g.als_str() == "E" && (*w - 200e9).abs() < 1.0)
    );
    assert_eq!(gross.guete, Kastenguete::AlleEcken);
    assert_eq!(u.gesamt.kasten.len(), 2);
    let n = BlockName::neu("Spannungsnachweis");
    assert!(matches!(
        u.zustand(&n),
        Some(Bandzustand::HaeltNurAmWert { .. })
    ));
    // Anteile: je unsichere Größe ein eigenes Band; der E-Modul bewegt die Anzeige.
    assert_eq!(u.einzeln.len(), 2);
    let nur_e = &u
        .einzeln
        .iter()
        .find(|(g, _)| g.als_str() == "E")
        .unwrap()
        .1;
    assert!(nur_e.gesucht(&eps).unwrap().groesster.is_some());
    assert!(u.verzeichnis.groesse(&eps).is_some());
}
