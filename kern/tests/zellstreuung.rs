//! R1 Teil 3a: Eine Zelle `210±5` (`±2%`, tippbar `+-`) macht die Größe der gewählten Zeile
//! unscharf wie `uncertain`; `fixed Tabelle` schaltet das ab.
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::textstelle::Element;
use wirknetz_kern::{
    Belegung, Frage, Kastengroesse, Modell, Streuart, Struktur, lies_modell, lies_modell_alles,
    unschaerfe,
};

const KOPF: &str = "quantity F [N] 0..\n\
             quantity A [mm^2] 0..\n\
             quantity sig [MPa] 0..\n\
             block Spannung: sig = F / A\n\
             block Fest: sig <= R_p\n";

fn modell(zellen: [&str; 2]) -> String {
    format!(
        "{KOPF}variants Klasse: R_p [MPa] 0.., d [mm] 0..\n  \"8.8\": {}, 8\n  \"10.9\": {}, 10\n",
        zellen[0], zellen[1]
    )
}

fn nahe(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

/// Das Band der Auslastung von `Fest` bei Zeile `"8.8"`; `mit` ergänzt die Frage.
fn band(text: &str, mit: impl Fn(Frage, &Modell) -> Frage) -> Option<(f64, f64)> {
    let m = lies_modell(text).unwrap();
    let struktur = Struktur::neu(&m);
    let frage = Frage::aus_namen(&m, &["F", "A"], &["sig"])
        .unwrap()
        .mit_nachweisen_aus_namen(&m, &["Fest"])
        .unwrap();
    let frage = mit(frage, &m);
    let frage = struktur.pruefe(&frage).unwrap();
    let mut ort = Belegung::neu();
    ort.setze(m.groesse_id("F").unwrap(), 30_000.0);
    ort.setze(m.groesse_id("A").unwrap(), 50.0);
    ort.waehle(m.auswahl_id("Klasse").unwrap(), 0);
    let antwort = unschaerfe(&frage, &ort).unwrap();
    antwort
        .nachweisband(m.block_id("Fest").unwrap())?
        .band()
        .map(|b| (b.kleinster().wert(), b.groesster().wert()))
}

#[test]
fn zellstreuung_gibt_dasselbe_band_wie_uncertain() {
    let ohne = |f: Frage, _: &Modell| f;
    let mit_zelle = band(&modell(["640±40", "900"]), ohne).unwrap();
    let wie_uncertain = band(&modell(["640", "900"]), |f, m| {
        f.mit_streuung([Kastengroesse::neu(m.groesse_id("R_p").unwrap(), 600.0, 680.0).unwrap()])
    })
    .unwrap();
    assert!(nahe(mit_zelle.0, wie_uncertain.0) && nahe(mit_zelle.1, wie_uncertain.1));
    assert!(mit_zelle.1 > mit_zelle.0);
    // Prozent und `+-` sind dieselbe Spanne.
    for zelle in ["640±6.25%", "640+-40", "640 ± 40"] {
        let b = band(&modell([zelle, "900"]), ohne).unwrap();
        assert!(nahe(b.0, mit_zelle.0) && nahe(b.1, mit_zelle.1), "{zelle}");
    }
}

#[test]
fn nur_die_gewaehlte_zeile_streut_und_fixed_schaltet_ab() {
    let ohne = |f: Frage, _: &Modell| f;
    // Zeile "8.8" ohne Streuung, die andere streut: Kein Band bei der gewählten.
    let ruhig = band(&modell(["640", "900±50"]), ohne).unwrap();
    assert!(nahe(ruhig.0, ruhig.1));
    // `fixed Klasse` rechnet mit dem Nennwert.
    let fest = band(&modell(["640±40", "900"]), |f, m| {
        f.mit_festen_tabellen([m.auswahl_id("Klasse").unwrap()])
    })
    .unwrap();
    assert!(nahe(fest.0, fest.1) && nahe(fest.0, 600.0 / 640.0));
}

#[test]
fn zelle_liest_schreibt_und_formatiert_stabil() {
    let text = modell(["640±40", "900±5%"]);
    let m = lies_modell(&text).unwrap();
    let k = &m.kataloge()[0];
    assert_eq!(k.streuung(0, 0), Some(Streuart::Absolut(40.0)));
    assert_eq!(k.streuung(0, 1), Some(Streuart::Prozent(5.0)));
    assert_eq!(k.streuung(1, 0), None);
    let geschrieben = m
        .schreibe(Element::Auswahl(m.auswahl_id("Klasse").unwrap()))
        .unwrap();
    assert!(
        geschrieben.contains("640±40") && geschrieben.contains("900±5%"),
        "{geschrieben}"
    );
    let neu = lies_modell(&geschrieben).unwrap();
    assert_eq!(
        neu.kataloge()[0].streuung(0, 1),
        Some(Streuart::Prozent(5.0))
    );
    let formatiert = Quelltext::lies(&text).formatiert().text;
    assert_eq!(Quelltext::lies(&formatiert).formatiert().text, formatiert);
    // Die Einheit des Kopfs gilt auch für die Abweichung.
    let gpa = lies_modell("variants W: E [GPa] 0..\n  a: 210±5\n").unwrap();
    assert_eq!(
        gpa.kataloge()[0].streuung(0, 0),
        Some(Streuart::Absolut(5.0))
    );
}

#[test]
fn meldungen_nennen_die_zelle_und_bieten_eine_korrektur() {
    use wirknetz_kern::LeseUrsache as U;
    let melde = |zelle: &str| {
        let text = modell([zelle, "900"]);
        let r = lies_modell_alles(&text);
        let f = r.fehler.into_iter().next().expect("eine Meldung");
        (text, f)
    };
    let (_, f) = melde("640±-40");
    assert!(matches!(f.ursache, U::StreuungNegativ { .. }), "{f:?}");
    let (_, f) = melde("640±x");
    assert!(
        matches!(
            f.ursache,
            U::StreuungInFormelzelle { .. } | U::Formel { .. }
        ),
        "{f:?}"
    );
    let (text, f) = melde("2*F±3");
    assert!(
        matches!(f.ursache, U::StreuungInFormelzelle { .. }),
        "{f:?} in {text}"
    );
    let de = format!("{}", f.ursache);
    assert!(de.contains("2*F±3"), "{de}");
    // Mischspalte: eine Formel und eine streuende Zahl in einer Spalte.
    let text = "quantity b [mm] 0..\nquantity A [mm^2] 0..\n\
                variants T: A [mm^2] 0..\n  x: 10±1\n  y: b*2\n";
    let r = lies_modell_alles(text);
    assert!(
        r.fehler
            .iter()
            .any(|f| matches!(f.ursache, U::StreuungInFormelspalte { .. })),
        "{:?}",
        r.fehler
    );
}

/// Eine Frage über alle Zeilen: Der Nachweis hält in Zeile "8.8" nur am Nennwert, in "10.9"
/// sicher; mit `fixed Klasse` meldet die Liste keine Streuung mehr.
#[test]
fn range_markiert_zeilen_die_nur_am_nennwert_halten() {
    let kopf = "quantity F [N] 0..\nquantity A [mm^2] 0..\nquantity sig [MPa] 0..\n\
                block Spannung: sig = F / A\nblock Fest: sig <= R_p\n\
                variants Klasse: R_p [MPa] 0..\n  \"8.8\": 610±40\n  \"10.9\": 900±40\n";
    let sicher = |fixed: &str| {
        let text = format!(
            "{kopf}question Q \"q\"\n    known F = 30000[N], A = 50[mm^2]\n    range Klasse\n{fixed}    find sig\n    checks Fest\nend\n"
        );
        let m = lies_modell(&text).unwrap();
        let q = m.fragen().iter().find(|f| f.name() == "Q").unwrap();
        assert!(q.ist_stellbar(), "{:?}", q.hindernisse());
        let s = q.stellung().unwrap();
        let geprueft = Struktur::neu(&m).pruefe(s.frage()).unwrap();
        let liste = s.varianten(&geprueft).unwrap().unwrap().loese();
        liste
            .varianten()
            .iter()
            .map(|v| {
                let n = &v.ergebnis().unwrap().nachweise()[0];
                (n.haelt(), n.sicher)
            })
            .collect::<Vec<_>>()
    };
    // 600 MPa Spannung: "8.8" (610±40) hält am Nennwert, kippt im Band; "10.9" hält sicher.
    assert_eq!(sicher(""), [(true, Some(false)), (true, Some(true))]);
    assert_eq!(sicher("    fixed Klasse\n"), [(true, None), (true, None)]);
}

/// Eine Spalte darf streuende, freie und gesetzte Zellen mischen: Die gewählte streuende Zeile
/// gibt dasselbe Band wie in einer Spalte nur aus Zahlen, die freien Zeilen sind frei.
#[test]
fn streuung_und_freie_zellen_teilen_eine_spalte() {
    let gemischt = format!(
        "{KOPF}variants Klasse: R_p [MPa] 0.., d [mm] 0..\n  \"8.8\": 640±40, 8\n  \"10.9\": 100..300, 10\n  \"12.9\": -, 12\n  \"4.6\": 240, 6\n"
    );
    let lesen = lies_modell_alles(&gemischt);
    assert!(lesen.fehler.is_empty(), "{:?}", lesen.fehler);
    let rein = band(&modell(["640±40", "900"]), |f, _| f).unwrap();
    let mix = band(&gemischt, |f, _| f).unwrap();
    assert!(
        nahe(mix.0, rein.0) && nahe(mix.1, rein.1),
        "{mix:?} {rein:?}"
    );
    let m = lies_modell(&gemischt).unwrap();
    let r = m.groesse_id("R_p").unwrap();
    assert!(m.zelle_frei(r, 1).is_some() && m.zelle_frei(r, 2).is_some());
    assert!(m.zelle_frei(r, 0).is_none() && m.zelle_frei(r, 3).is_none());
    // Der Text kommt unverändert zurück.
    let neu = Quelltext::lies(&gemischt).formatiert().text;
    assert!(neu.contains("640±40") && neu.contains("100..300"), "{neu}");
    // Eine Formelzelle in derselben Spalte lehnt ± weiter ab.
    let mit_formel =
        format!("{KOPF}variants Klasse: R_p [MPa] 0.., d [mm] 0..\n  a: 640±40, 8\n  b: 2*d, 10\n");
    assert!(!lies_modell_alles(&mit_formel).fehler.is_empty());
}
