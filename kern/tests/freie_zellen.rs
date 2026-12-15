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

/// Das Modell der Rollen mit den Fragen A bis E.
fn rollen() -> Modell {
    let fragen = "\
question A \"frei und bekannt\"\n    known Radsatz = klein, z = 20\n    find y\nend\n\
question B \"außerhalb\"\n    known Radsatz = klein, z = 50\n    find y\nend\n\
question C \"setzt\"\n    known Radsatz = gross, z = 17\n    find y\nend\n\
question D \"suchen\"\n    known Radsatz = klein\n    goal y max\n    optimize z\n    find y\nend\n\
question E \"Bereich außerhalb\"\n    known Radsatz = klein\n    range z = 10..20\n    find y\nend\n\
question F \"Bereich in der Zelle\"\n    known Radsatz = klein\n    range z = 15..20\n    find y\nend\n";
    lies_modell(&format!("{TEXT}{fragen}")).unwrap()
}

fn hindernisse(m: &Modell, frage: &str) -> Vec<wirknetz_kern::Fragehindernis> {
    use wirknetz_kern::bild::Hinweisursache;
    m.fragen()
        .iter()
        .find(|f| f.name() == frage)
        .unwrap()
        .hindernisse()
        .iter()
        .filter_map(|h| match &h.ursache {
            Hinweisursache::Frage { hindernis, .. } => Some(hindernis.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn rollen_der_freien_groesse_in_der_frage() {
    use wirknetz_kern::Fragehindernis as H;
    let m = rollen();
    // Frei in `klein`: `known z` gilt, in den Grenzen der Zelle.
    assert!(
        hindernisse(&m, "A").is_empty(),
        "{:?}",
        hindernisse(&m, "A")
    );
    // Außerhalb von 12..40: gemeldet, mit der Zelle im Text.
    let b = hindernisse(&m, "B");
    assert!(
        matches!(b.as_slice(), [H::ZelleAusserhalb { zelle, zeile, .. }] if zelle == "12..40" && zeile == "klein"),
        "{b:?}"
    );
    assert!(format!("{}", b[0]).contains("12..40"));
    // `gross` setzt z = 17: ein Wert dafür ist doppelt.
    // Die Spalte hat Formeln: Das Lesen lässt `known` zu, die Prüfung der Struktur nicht.
    let c = m.fragen().iter().find(|f| f.name() == "C").unwrap();
    assert!(c.hindernisse().is_empty(), "{:?}", c.hindernisse());
    assert!(matches!(
        Struktur::neu(&m).pruefe(c.stellung().unwrap().frage()),
        Err(StrukturFehler::Ueberzaehlig { .. })
    ));
    // Eine Spanne über den Rand hinaus ist außerhalb, eine darin nicht.
    assert!(matches!(
        hindernisse(&m, "E").as_slice(),
        [H::ZelleAusserhalb { .. }]
    ));
    assert!(
        hindernisse(&m, "F").is_empty(),
        "{:?}",
        hindernisse(&m, "F")
    );
}

#[test]
fn optimize_sucht_nur_in_den_grenzen_der_zeile() {
    let m = rollen();
    let f = m.fragen().iter().find(|f| f.name() == "D").unwrap();
    assert!(f.ist_stellbar(), "{:?}", f.hindernisse());
    let stellung = f.stellung().unwrap();
    let geprueft = Struktur::neu(&m).pruefe(stellung.frage()).unwrap();
    let best = wirknetz_kern::Mehrstart::neu(&stellung.bestes(&geprueft).unwrap().unwrap())
        .unwrap()
        .loese()
        .unwrap();
    // y = z*D wird mit z = 40 am größten (die Zelle `12..40`), nicht mit dem Bereich 0..100.
    assert!(
        (best.bestes.ort().ziel() - 8000.0).abs() < 1.0,
        "{}",
        best.bestes.ort().ziel()
    );
}

#[test]
fn punkt_nennt_die_freie_groesse_in_den_grenzen_der_zeile() {
    let melde = |punkt: &str| {
        lies_modell_alles(&format!("{TEXT}{punkt}\n"))
            .fehler
            .into_iter()
            .map(|f| f.ursache)
            .collect::<Vec<_>>()
    };
    // Frei in `klein`: gewöhnlicher Wert, in 12..40.
    assert!(melde("point P: Radsatz = klein, z = 20").is_empty());
    let aussen = melde("point P: Radsatz = klein, z = 50");
    assert!(
        matches!(aussen.as_slice(), [LeseUrsache::PunktAusserhalbDerZelle { zelle, .. }] if zelle == "12..40"),
        "{aussen:?}"
    );
    assert!(format!("{}", aussen[0]).contains("12..40"));
    // `gross` setzt z: der Punkt wählt die Zeile, der Wert gehört der Tabelle.
    let setzt = melde("point P: Radsatz = gross, z = 17");
    assert!(
        matches!(
            setzt.as_slice(),
            [LeseUrsache::SpaltengroesseImPunkt { .. }]
        ),
        "{setzt:?}"
    );
}

#[test]
fn integer_ohne_bereich_im_kopf_nimmt_die_grenzen_der_zeilen() {
    use wirknetz_kern::Wertemenge;
    let text = "variants R: z [1] integer \"Zähne\"\n  a: 12..40\n  b: 17..80\n  c: 25\n";
    let m = lies_modell(text).unwrap();
    let z = m.groesse(m.groesse_id("z").unwrap()).unwrap();
    assert!(matches!(z.wertemenge(), Wertemenge::Ganz));
    let b = z.bereich().unwrap();
    assert_eq!((b.untere(), b.obere()), (Some(12.0), Some(80.0)));
    // Eine offene Zelle lässt den Kopf ohne Bereich: der bisherige Fehler.
    let offen = lies_modell_alles("variants R: z [1] integer\n  a: 12..\n  b: 17..80\n");
    assert!(
        offen.fehler.iter().any(|f| matches!(
            f.ursache,
            LeseUrsache::Modell(wirknetz_kern::ModellFehler::GanzOhneBereich { .. })
        )),
        "{:?}",
        offen.fehler
    );
}

/// Die Angabe zu einer Spalte ohne Formelzelle gilt für die Zeilen, die sie frei lassen; Zeilen,
/// die die Größe setzen, bleiben in der Liste und rechnen mit ihrem Wert.
#[test]
fn range_ueber_die_tabelle_setzende_zeilen_rechnen_mit_ihrem_wert() {
    let text = format!(
        "{TEXT}question R \"alle\"\n    known z = 20\n    range Radsatz\n    find y\nend\n"
    );
    let m = lies_modell(&text).unwrap();
    let f = m.fragen().iter().find(|f| f.name() == "R").unwrap();
    assert!(f.ist_stellbar(), "{:?}", f.hindernisse());
    let s = f.stellung().unwrap();
    let geprueft = Struktur::neu(&m).pruefe(s.frage()).unwrap();
    let liste = s.varianten(&geprueft).unwrap().unwrap().loese();
    let y = m.groesse_id("y").unwrap();
    let werte: Vec<Option<f64>> = liste
        .varianten()
        .iter()
        .map(|v| v.ergebnis().ok().and_then(|st| st.wert(y)))
        .collect();
    // klein (frei, 12..40): z = 20, y = 20*200; gross setzt z = 17: y = 17*400;
    // mittel (frei, ..30): z = 20, y = 20*300.
    let erwartet = [4000.0, 6800.0, 6000.0];
    for (w, e) in werte.iter().zip(erwartet) {
        assert!(w.is_some_and(|w| (w - e).abs() < 1e-6), "{werte:?}");
    }
}

/// `optimize z` über die Tabelle: freie Zeilen suchen in ihren Grenzen, die setzende Zeile
/// rechnet mit 17.
#[test]
fn optimize_ueber_die_tabelle_sucht_nur_in_den_freien_zeilen() {
    // Eine Suche braucht eine positive untere Grenze: `mittel` bekommt `5..30`.
    let text = format!(
        "{}question O \"alle\"\n    goal y max\n    optimize Radsatz\n    optimize z\n    find y\nend\n",
        TEXT.replace(": ..30", ": 5..30")
    );
    let m = lies_modell(&text).unwrap();
    let f = m.fragen().iter().find(|f| f.name() == "O").unwrap();
    assert!(f.ist_stellbar(), "{:?}", f.hindernisse());
    let s = f.stellung().unwrap();
    let geprueft = Struktur::neu(&m).pruefe(s.frage()).unwrap();
    let liste = s.varianten(&geprueft).unwrap().unwrap().loese();
    let y = m.groesse_id("y").unwrap();
    let werte: Vec<Option<f64>> = liste
        .varianten()
        .iter()
        .map(|v| v.ergebnis().ok().and_then(|st| st.wert(y)))
        .collect();
    // Die Liste ist nach dem Ziel geordnet: mittel (z bis 30, y = 9000), klein (z bis 40,
    // y = 8000), gross (setzt z = 17: 17*400).
    let erwartet = [9000.0, 8000.0, 6800.0];
    for (w, e) in werte.iter().zip(erwartet) {
        assert!(w.is_some_and(|w| (w - e).abs() < 1.0), "{werte:?}");
    }
}

/// Eine Reihe `from (…)` in der Zelle der gewählten Zeile macht die Größe unter `range` und
/// `optimize` zur Achse über die Werte der Reihe; in einer Zeile ohne Reihe bleibt sie stetig.
#[test]
fn reihe_der_zelle_ist_achse_in_dieser_zeile() {
    let text = TEXT
        .replace("m [mm]", "m [1]")
        .replace("y = z*D", "y = z*D*m");
    let liste = |frage: &str| {
        let m = lies_modell(&format!("{text}{frage}")).unwrap();
        let f = m.fragen().iter().find(|f| f.name() == "Q").unwrap();
        assert!(f.ist_stellbar(), "{:?}", f.hindernisse());
        let s = f.stellung().unwrap();
        let geprueft = Struktur::neu(&m).pruefe(s.frage()).unwrap();
        let y = m.groesse_id("y").unwrap();
        let l = s.varianten(&geprueft).unwrap().unwrap().loese();
        let werte: Vec<Option<f64>> = l
            .varianten()
            .iter()
            .map(|v| v.ergebnis().ok().and_then(|st| st.wert(y)))
            .collect();
        werte
    };
    let werte = liste(
        "question Q \"x\"\n    known Radsatz = klein, z = 20\n    range m\n    find y\nend\n",
    );
    // m = 1, 1.5, 2 bei y = 20 * 200 * m.
    let erwartet = [4000.0, 6000.0, 8000.0];
    assert_eq!(werte.len(), 3, "{werte:?}");
    for (w, e) in werte.iter().zip(erwartet) {
        assert!(w.is_some_and(|w| (w - e).abs() < 1e-6), "{werte:?}");
    }
    // Eingegrenzt auf 1.5..2: nur zwei Werte.
    let werte = liste(
        "question Q \"x\"\n    known Radsatz = klein, z = 20\n    range m = 1.5..2\n    find y\nend\n",
    );
    assert_eq!(werte.len(), 2, "{werte:?}");
    // `optimize m` wählt den besten Wert der Reihe.
    let werte = liste(
        "question Q \"x\"\n    known Radsatz = klein, z = 20\n    goal y max\n    optimize m\n    find y\nend\n",
    );
    assert!(
        werte.iter().flatten().any(|w| (w - 8000.0).abs() < 1e-6),
        "{werte:?}"
    );
}
