//! R1 Teil 3b-1: Eine Zelle darf die Größe frei lassen (`-`, `12..40`, `12..`, `..40`,
//! `from (1, 1.5, 2)`). In dieser Zeile ist die Größe eine gewöhnliche Größe, in den anderen
//! gesetzt und nur lesbar.
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::textstelle::Element;
use wirknetz_kern::{
    Belegung, Frage, LeseUrsache, Modell, Ort, Struktur, StrukturFehler, lies_modell,
    lies_modell_alles,
};

const TEXT: &str = "quantity y [mm] 0..\n\
    variants Radsatz: z [1] 0..100 \"Zähne\", D [mm] 0.., m [mm] 0.. \"Modul\"\n  \
    klein: 12..40, 200, from (1, 1.5, 2)\n  \
    gross: 17, 400, -\n  \
    mittel: ..30, 300, 2\n\
    block Y: y = z*D\n";

fn modell() -> Modell {
    lies_modell(TEXT).unwrap()
}

fn tabellentext(m: &Modell) -> String {
    m.schreibe(Element::Auswahl(m.auswahl_id("Radsatz").unwrap()))
        .unwrap()
}

#[test]
fn freie_zellen_lesen_schreiben_formatieren() {
    let m = modell();
    let z = m.groesse_id("z").unwrap();
    let mm = m.groesse_id("m").unwrap();
    let f = m.zelle_frei(z, 0).unwrap();
    assert_eq!((f.von, f.bis), (Some(12.0), Some(40.0)));
    assert!(m.zelle_frei(z, 1).is_none());
    assert_eq!(m.zelle_frei(z, 2).unwrap().bis, Some(30.0));
    assert_eq!(m.zelle_frei(z, 2).unwrap().von, None);
    assert_eq!(m.zelle_frei(mm, 0).unwrap().reihe, [1.0, 1.5, 2.0]);
    assert!(m.zelle_frei(mm, 1).unwrap().ist_leer());
    assert!(m.zelle_frei(mm, 2).is_none());
    let text = tabellentext(&m);
    for stueck in ["12..40", "..30", "from (1, 1.5, 2)", "gross: 17, 400, -"] {
        assert!(text.contains(stueck), "{stueck} in {text}");
    }
    let neu = lies_modell(&format!("quantity y [mm] 0..\n{text}\nblock Y: y = z*D\n")).unwrap();
    assert_eq!(tabellentext(&neu), text);
    let formatiert = Quelltext::lies(TEXT).formatiert().text;
    assert_eq!(Quelltext::lies(&formatiert).formatiert().text, formatiert);
}

/// Das Ergebnis `y` einer Frage mit festem Radsatz; `bekannt` sind die bekannten Größen.
fn frage(m: &Modell, zeile: usize, bekannt: &[&str]) -> Result<f64, String> {
    let q = Frage::aus_namen(m, bekannt, &["y"])
        .unwrap()
        .mit_festen_wahlen(vec![(m.auswahl_id("Radsatz").unwrap(), zeile)]);
    let g = Struktur::neu(m).pruefe(&q).map_err(|e| format!("{e:?}"))?;
    let mut b = Belegung::neu();
    for n in bekannt {
        b.setze(m.groesse_id(n).unwrap(), 20.0);
    }
    b.waehle(m.auswahl_id("Radsatz").unwrap(), zeile);
    let l = Ort::neu(&g, &b)
        .and_then(Ort::loese)
        .map_err(|e| format!("{e:?}"))?;
    Ok(l.wert(m.groesse_id("y").unwrap()).unwrap())
}

#[test]
fn frei_in_der_einen_zeile_gesetzt_in_der_anderen() {
    let m = modell();
    // klein lässt z frei: z ist bekannt, D und die Zelle setzen den Rest.
    assert!((frage(&m, 0, &["z"]).unwrap() - 4000.0).abs() < 1e-6);
    assert!(frage(&m, 0, &[]).unwrap_err().contains("Unbestimmt"));
    // gross setzt z = 17: z bekannt wäre doppelt.
    assert!((frage(&m, 1, &[]).unwrap() - 6800.0).abs() < 1e-6);
    assert!(frage(&m, 1, &["z"]).unwrap_err().contains("Ueberzaehlig"));
    // Die Struktur nennt den Block der Spalte.
    let q = Frage::aus_namen(&m, &["z"], &["y"])
        .unwrap()
        .mit_festen_wahlen(vec![(m.auswahl_id("Radsatz").unwrap(), 1)]);
    assert!(matches!(
        Struktur::neu(&m).pruefe(&q),
        Err(StrukturFehler::Ueberzaehlig { .. })
    ));
}

#[test]
fn meldung_nennt_was_eine_zelle_sein_darf() {
    let melde = |zelle: &str| {
        let text = format!("variants T: z [1] 0..\n  a: {zelle}\n  b: 1\n");
        lies_modell_alles(&text).fehler
    };
    for schlecht in ["..", "from ()", "12..x", "x.."] {
        let f = melde(schlecht);
        assert!(
            f.iter()
                .any(|f| matches!(f.ursache, LeseUrsache::ZelleUnlesbar { .. })),
            "{schlecht}: {f:?}"
        );
    }
    let f = melde("40..12");
    assert!(
        f.iter()
            .any(|f| matches!(f.ursache, LeseUrsache::ZelleGrenzenVertauscht { .. })),
        "{f:?}"
    );
    let text = melde("..")
        .into_iter()
        .find(|f| matches!(f.ursache, LeseUrsache::ZelleUnlesbar { .. }))
        .map(|f| format!("{}", f.ursache))
        .unwrap();
    assert!(text.contains("12..40") && text.contains("from (1, 1.5, 2)") && text.contains('-'));
}

#[test]
fn kopf_nimmt_integer_und_reihe_in_klammern() {
    use wirknetz_kern::Wertemenge;
    let m = lies_modell(
        "variants R: z [1] 1..100 integer \"Zähne\", m [mm] from (1, 1.5, 2) \"Modul\"\n  a: 12, 1\n  b: 17, 2\n",
    )
    .unwrap();
    let menge = |n: &str| {
        m.groesse(m.groesse_id(n).unwrap())
            .unwrap()
            .wertemenge()
            .clone()
    };
    assert!(matches!(menge("z"), Wertemenge::Ganz));
    assert!(matches!(menge("m"), Wertemenge::Liste(l) if *l == [1.0, 1.5, 2.0]));
}
