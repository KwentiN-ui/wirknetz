//! Gitter der Punkte (GUI Scheibe 4, Teil B): Vertrag zwischen Oberfläche, Dienst und Kern.
//! Zellen zeigen den Wert, wie er im Text steht; eine Zelle ändern ändert nur ihr Paar;
//! „als Punkt speichern“ legt an oder überschreibt an Ort und Stelle.
#![expect(
    clippy::unwrap_used,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use dienst::{Ordner, Quelle};
use protokoll::{
    Befehl, BefehlAnfrage, Befehlsergebnis, DateiPfad, Ebenenwahl, GitterAnfrage, Gitterart,
    Punktgitter, Punktsetzung,
};

fn p(t: &str) -> DateiPfad {
    DateiPfad::neu(t).unwrap()
}

const MODELL: &str = "quantity F [N] 1..1000 \"Kraft\"\nquantity A [mm^2] 0.. \"Fläche\"\nquantity sig [MPa] 0.. \"Spannung\"\nvariants W\n    S235\n    S355\n\nblock Spannung: sig = F/A\n\npoint Entwurf: F = 50e1[N], A = 10[mm^2], W = S235  # erster\npoint Grenze: F = 2000[N]\n";

#[derive(Clone, Default)]
struct Speicher(std::sync::Arc<std::sync::Mutex<String>>);

impl dienst::Ablage for Speicher {
    fn schreibe(&self, _: &DateiPfad, text: &str) -> std::io::Result<()> {
        text.clone_into(&mut self.0.lock().unwrap());
        Ok(())
    }
    fn lege_an(&self, p: &DateiPfad, text: &str) -> std::io::Result<()> {
        self.schreibe(p, text)
    }
}

fn ordner() -> Ordner {
    Ordner::neu(
        [(p("m.wn"), Quelle::Text(MODELL.to_owned()))],
        Box::new(Speicher::default()),
    )
}

fn gitter(ord: &Ordner) -> Punktgitter {
    ord.bestand()
        .punktgitter(&GitterAnfrage { datei: p("m.wn") })
        .unwrap()
}

fn befehl(ord: &Ordner, b: Befehl) -> Befehlsergebnis {
    ord.befehl(&BefehlAnfrage {
        datei: p("m.wn"),
        ebene: Ebenenwahl::Oberste,
        stand: ord.stand(),
        befehl: b,
        nur_vorschau: false,
    })
    .unwrap()
}

fn text(ord: &Ordner) -> String {
    ord.bestand()
        .text(&protokoll::TextAnfrage { datei: p("m.wn") })
        .unwrap()
        .text
}

fn zelle(g: &Punktgitter, zeile: &str, punkt: usize) -> Option<(String, bool)> {
    g.zeilen
        .iter()
        .find(|z| z.art.name() == zeile)?
        .zellen
        .get(punkt)?
        .as_ref()
        .map(|c| (c.text.clone(), c.ausserhalb))
}

#[test]
fn gitter_zeigt_werte_wie_im_text() {
    let ord = ordner();
    let g = gitter(&ord);
    let namen: Vec<&str> = g.punkte.iter().map(|p| p.name.als_str()).collect();
    assert_eq!(namen, ["Entwurf", "Grenze"]);
    assert_eq!(zelle(&g, "F", 0), Some(("50e1".to_owned(), false)));
    assert_eq!(zelle(&g, "F", 1), Some(("2000".to_owned(), true)));
    assert_eq!(zelle(&g, "A", 1), None);
    assert_eq!(zelle(&g, "W", 0), Some(("S235".to_owned(), false)));
    // Kleines Modell: auch die Größe ohne Wert steht als Zeile da.
    assert!(
        g.zeilen
            .iter()
            .any(|z| matches!(&z.art, Gitterart::Groesse(i) if i.name.als_str() == "sig"))
    );
    assert_eq!(g.weitere, 0);
}

#[test]
fn zelle_aendern_aendert_nur_ihr_paar() {
    let ord = ordner();
    let erg = befehl(
        &ord,
        Befehl::PunktWerte {
            punkt: "Entwurf".to_owned(),
            aenderungen: vec![
                Punktsetzung::Wert {
                    groesse: "A".to_owned(),
                    wert: "12,5".to_owned(),
                },
                Punktsetzung::Wahl {
                    auswahl: "W".to_owned(),
                    zeile: "S355".to_owned(),
                },
            ],
        },
    );
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    assert!(text(&ord).contains("point Entwurf: F = 50e1[N], A = 12.5[mm^2], W = S355  # erster"));
    let erg = befehl(
        &ord,
        Befehl::PunktWerte {
            punkt: "Grenze".to_owned(),
            aenderungen: vec![Punktsetzung::Wert {
                groesse: "X".to_owned(),
                wert: "1".to_owned(),
            }],
        },
    );
    assert!(matches!(erg, Befehlsergebnis::Abgelehnt { .. }), "{erg:?}");
}

#[test]
fn als_punkt_speichern_legt_an_und_ueberschreibt() {
    let ord = ordner();
    let anlegen = |name: &str, ersetzen: bool| Befehl::PunktAnlegen {
        name: name.to_owned(),
        werte: vec![
            ("F".to_owned(), "300".to_owned()),
            ("sig".to_owned(), "30".to_owned()),
        ],
        wahlen: vec![("W".to_owned(), "S355".to_owned())],
        ersetzen,
    };
    // Vergebener Name ohne Ersetzen: der nächste freie.
    assert!(matches!(
        befehl(&ord, anlegen("Entwurf", false)),
        Befehlsergebnis::Gespeichert { .. }
    ));
    assert!(text(&ord).contains("point Entwurf2: F = 300[N], sig = 30[MPa], W = S355"));
    // Mit Ersetzen: an Ort und Stelle, genau diese Werte.
    assert!(matches!(
        befehl(&ord, anlegen("Grenze", true)),
        Befehlsergebnis::Gespeichert { .. }
    ));
    let t = text(&ord);
    assert!(
        t.contains("point Grenze: F = 300[N], sig = 30[MPa], W = S355"),
        "{t}"
    );
    assert!(t.find("point Grenze").unwrap() < t.find("point Entwurf2").unwrap());
    // Entfernen über den bestehenden Befehl.
    assert!(matches!(
        befehl(&ord, Befehl::Entfernen(vec!["punkt:Entwurf2".to_owned()])),
        Befehlsergebnis::Gespeichert { .. }
    ));
    assert!(!text(&ord).contains("Entwurf2"));
    // Ein leerer Punkt („+ Punkt“ im Gitter).
    let leer = Befehl::PunktAnlegen {
        name: String::new(),
        werte: Vec::new(),
        wahlen: Vec::new(),
        ersetzen: false,
    };
    let erg = befehl(&ord, leer);
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    assert_eq!(gitter(&ord).punkte.len(), 3);
}

fn ordner_mit(text: &str) -> Ordner {
    Ordner::neu(
        [(p("m.wn"), Quelle::Text(text.to_owned()))],
        Box::new(Speicher::default()),
    )
}

/// Scheibe 5, G7: Ein Wert, der im Punkt aus den übrigen folgt, ist als Folge markiert;
/// widerspricht er dem Modell, trägt die Zelle den Wert des Modells.
#[test]
fn folge_und_widerspruch_im_gitter() {
    let ord = ordner_mit(
        "quantity F [N] 1..1000 \"Kraft\"\nquantity A [mm^2] 0.. \"Fläche\"\nquantity sig [MPa] 0.. \"Spannung\"\n\nblock Spannung: sig = F/A\n\npoint Passt: F = 500[N], A = 10[mm^2], sig = 50[MPa]\npoint Falsch: F = 500[N], A = 10[mm^2], sig = 60[MPa]\n",
    );
    let g = gitter(&ord);
    let sig = g.zeilen.iter().find(|z| z.art.name() == "sig").unwrap();
    let passt = sig.zellen[0].as_ref().unwrap();
    let falsch = sig.zellen[1].as_ref().unwrap();
    assert!(passt.folge && falsch.folge);
    assert_eq!(passt.modellwert, None);
    assert!((falsch.modellwert.unwrap() - 50.0).abs() < 1e-9);
    let f = g.zeilen.iter().find(|z| z.art.name() == "F").unwrap();
    assert!(!f.zellen[0].as_ref().unwrap().folge);
}

/// Scheibe 5, H6: Vorschläge je Punkt und je Nachweis; ohne Punkt sagt der Einstieg, was
/// fehlt.
#[test]
fn einstieg_schlaegt_fragen_vor() {
    let ord = ordner_mit(
        "quantity F [N] 1..1000 \"Kraft\"\nquantity A [mm^2] 0.. \"Fläche\"\nquantity sig [MPa] 0.. \"Spannung\"\nquantity sig_zul [MPa] 0.. \"zulässige Spannung\"\n\nblock Spannung: sig = F/A\nblock Haelt: sig <= sig_zul\n\npoint Entwurf: F = 500[N], A = 10[mm^2], sig_zul = 100[MPa]\n",
    );
    let e = ord
        .bestand()
        .einstieg(&protokoll::FragenAnfrage { datei: p("m.wn") })
        .unwrap();
    let titel: Vec<&str> = e.vorschlaege.iter().map(|v| v.titel.as_str()).collect();
    assert_eq!(
        titel,
        [
            "Was folgt am Punkt Entwurf?",
            "Hält Nachweis Haelt am Punkt Entwurf?"
        ]
    );
    let erste = &e.vorschlaege[0].abfrage;
    assert!(erste.contains(&("gesucht".to_owned(), "sig".to_owned())));
    assert!(erste.contains(&("start".to_owned(), "Entwurf".to_owned())));
    let zweite = &e.vorschlaege[1].abfrage;
    assert!(zweite.contains(&("nachweis".to_owned(), "Haelt".to_owned())));
    // Die Größe des Nachweises ist gesucht; die Frage braucht alle drei Eingänge.
    assert!(
        zweite.contains(&("gesucht".to_owned(), "sig".to_owned())),
        "{zweite:?}"
    );
    assert_eq!(
        e.vorschlaege[1].erklaerung,
        "Spannung sig aus Kraft F, Fläche A, zulässige Spannung sig_zul"
    );
    // „Was folgt“ lässt sig_zul weg: sig hängt nicht daran.
    assert!(
        !erste
            .iter()
            .any(|(k, w)| k == "bekannt" && w.starts_with("sig_zul")),
        "{erste:?}"
    );
    assert_eq!(e.luecke, None);

    let ohne = ordner_mit("quantity F [N] 0.. \"Kraft\"\n");
    let e = ohne
        .bestand()
        .einstieg(&protokoll::FragenAnfrage { datei: p("m.wn") })
        .unwrap();
    assert!(e.vorschlaege.is_empty());
    assert_eq!(
        e.luecke,
        Some(protokoll::Einstiegsluecke::KeinPunktKeinNachweis)
    );
}

const KATALOG: &str = "quantity F [N] 0.. \"Kraft\"\n\n\nquantity sig [MPa] 0.. \"Spannung\"\n\nblock Spannung: sig = F/A\n\nvariants Gewinde: d [mm] 0.. \"Durchmesser\", A [mm^2] 0.. \"Fläche\"\n  M6: 6, 20.1\n  M8: 8, 36.6\n\nvariants Farbe\n    rot\n    blau\n\npoint Entwurf: F = 500[N], Gewinde = M8, Farbe = rot\n";

fn katalogbefehl(ord: &Ordner, a: protokoll::Katalogaenderung, vorschau: bool) -> Befehlsergebnis {
    ord.befehl(&BefehlAnfrage {
        datei: p("m.wn"),
        ebene: Ebenenwahl::Oberste,
        stand: ord.stand(),
        befehl: Befehl::Katalog(a),
        nur_vorschau: vorschau,
    })
    .unwrap()
}

/// Scheibe 5, Teil B: Kataloge im Gitter bearbeiten; jede Handlung ein Befehl.
#[test]
#[expect(clippy::too_many_lines, reason = "eine Klickfolge als Test")]
fn kataloge_im_gitter_bearbeiten() {
    use protokoll::Katalogaenderung as K;
    let ord = ordner_mit(KATALOG);
    let g = gitter(&ord);
    let mut namen: Vec<&str> = g
        .kataloge
        .iter()
        .map(|k| k.auswahl.name.als_str())
        .collect();
    namen.sort_unstable();
    assert_eq!(namen, ["Farbe", "Gewinde"]);
    assert!(g.kataloge.iter().all(|k| k.bearbeitbar));
    let gewinde = g
        .kataloge
        .iter()
        .find(|k| k.auswahl.name.als_str() == "Gewinde")
        .unwrap();
    assert_eq!(gewinde.stellen[1].name, (10, 3));
    assert_eq!(gewinde.stellen[1].werte, vec![(10, 7), (10, 10)]);

    let ok = |e: &Befehlsergebnis| matches!(e, Befehlsergebnis::Gespeichert { .. });
    let e = katalogbefehl(
        &ord,
        K::Zelle {
            katalog: "Gewinde".into(),
            zeile: "M8".into(),
            spalte: "A".into(),
            wert: "36,61".into(),
        },
        false,
    );
    assert!(ok(&e), "{e:?}");
    assert!(text(&ord).contains("M8: 8, 36.61"));

    let e = katalogbefehl(
        &ord,
        K::ZeileAnlegen {
            katalog: "Gewinde".into(),
            name: String::new(),
            werte: vec!["7".into(), "28".into()],
            nach: Some("M6".into()),
        },
        false,
    );
    assert!(ok(&e), "{e:?}");
    assert!(
        text(&ord).contains("  M6: 6, 20.1\n  Neu: 7, 28\n  M8:"),
        "{}",
        text(&ord)
    );

    let e = katalogbefehl(
        &ord,
        K::ZeileUmbenennen {
            katalog: "Gewinde".into(),
            zeile: "M8".into(),
            neu: "M8x1".into(),
        },
        false,
    );
    assert!(ok(&e), "{e:?}");
    assert!(text(&ord).contains("Gewinde = M8x1"), "{}", text(&ord));

    // Vorab: wer die Zeile verliert; danach entfernt, der Punkt bleibt lesbar.
    let e = katalogbefehl(
        &ord,
        K::ZeileEntfernen {
            katalog: "Gewinde".into(),
            zeile: "M8x1".into(),
        },
        true,
    );
    let Befehlsergebnis::Vorschau { hinweis, .. } = e else {
        panic!("{e:?}")
    };
    assert_eq!(hinweis, "Punkt Entwurf verliert seine Wahl.");
    let e = katalogbefehl(
        &ord,
        K::ZeileEntfernen {
            katalog: "Gewinde".into(),
            zeile: "M8x1".into(),
        },
        false,
    );
    assert!(ok(&e), "{e:?}");
    assert!(!text(&ord).contains("M8x1"));

    let e = katalogbefehl(
        &ord,
        K::SpalteAnlegen {
            katalog: "Gewinde".into(),
            groesse: "F".into(),
            werte: vec!["1".into(), "2".into()],
        },
        false,
    );
    assert!(ok(&e), "{e:?}");
    let e = katalogbefehl(
        &ord,
        K::SpalteEntfernen {
            katalog: "Gewinde".into(),
            groesse: "d".into(),
        },
        false,
    );
    assert!(ok(&e), "{e:?}");
    let e = katalogbefehl(
        &ord,
        K::ZeileUmbenennen {
            katalog: "Farbe".into(),
            zeile: "blau".into(),
            neu: "gruen".into(),
        },
        false,
    );
    assert!(ok(&e), "{e:?}");
    let e = katalogbefehl(
        &ord,
        K::Neu {
            name: String::new(),
            spalten: vec!["d".into()],
        },
        false,
    );
    assert!(ok(&e), "{e:?}");
    let t = text(&ord);
    assert!(t.contains("variants Farbe\n    rot\n    gruen"), "{t}");
    assert!(t.contains("variants Tabelle: d"), "{t}");
    assert_eq!(gitter(&ord).kataloge.len(), 3);
}

/// Scheibe 5, Teil C: Das Bild einer Ebene trägt die Hinweise vom Bauen und ihre Bilanz.
#[test]
fn bauzustand_im_ebenenbild() {
    let o = ordner_mit(
        "quantity F [N] 0.. \"Kraft\"\nquantity A [mm^2] 0.. \"Fläche\"\nquantity sig [MPa] 0.. \"Spannung\"\nquantity x [mm] 0.. \"Übrig\"\n\nblock Spannung: sig = F/A\n",
    );
    let bild = o
        .bestand()
        .ebene(&protokoll::EbenenAnfrage {
            datei: p("m.wn"),
            ebene: protokoll::Ebenenwahl::Oberste,
            fenster: None,
            frage: None,
            um: None,
            punkt: None,
            eingeklappt: Vec::new(),
        })
        .unwrap();
    assert_eq!(bild.bau.ohne_verwendung, vec!["x".to_owned()]);
    assert!(
        bild.bau
            .in_einem_block
            .contains(&("F".to_owned(), "Spannung".to_owned()))
    );
    assert_eq!(
        bild.bau.bilanz,
        Some(protokoll::Bilanz {
            groessen: 4,
            gleichungen: 1,
            nachweise: 0,
            vorzugeben: 3,
        })
    );
}

/// Kern M25: Zeilennamen in Anführungszeichen lassen sich im Gitter umbenennen, hin und
/// zurück, auch in einer einzeiligen Auswahl mit Komma im Namen.
#[test]
fn zeilennamen_in_anfuehrungszeichen_umbenennen() {
    use protokoll::Katalogaenderung as K;
    let ord = ordner_mit(KATALOG);
    let ok = |e: &Befehlsergebnis| matches!(e, Befehlsergebnis::Gespeichert { .. });
    let um = |katalog: &str, zeile: &str, neu: &str| {
        katalogbefehl(
            &ord,
            K::ZeileUmbenennen {
                katalog: katalog.into(),
                zeile: zeile.into(),
                neu: neu.into(),
            },
            false,
        )
    };
    let e = um("Gewinde", "M8", "M10x1,5");
    assert!(ok(&e), "{e:?}");
    assert!(
        text(&ord).contains("  \"M10x1,5\": 8, 36.6"),
        "{}",
        text(&ord)
    );
    assert!(
        text(&ord).contains("Gewinde = \"M10x1,5\""),
        "{}",
        text(&ord)
    );
    let e = um("Gewinde", "M10x1,5", "IPE 200");
    assert!(ok(&e), "{e:?}");
    assert!(
        text(&ord).contains("  \"IPE 200\": 8, 36.6"),
        "{}",
        text(&ord)
    );
    let e = um("Gewinde", "IPE 200", "M8");
    assert!(ok(&e), "{e:?}");
    assert!(text(&ord).contains("  M8: 8, 36.6"), "{}", text(&ord));

    let e = um("Farbe", "rot", "rot, matt");
    assert!(ok(&e), "{e:?}");
    assert!(
        text(&ord).contains("variants Farbe\n    \"rot, matt\"\n    blau"),
        "{}",
        text(&ord)
    );
    let e = um("Farbe", "blau", "8.8");
    assert!(ok(&e), "{e:?}");
    let e = um("Farbe", "rot, matt", "rot");
    assert!(ok(&e), "{e:?}");
    assert!(
        text(&ord).contains("variants Farbe\n    rot\n    \"8.8\""),
        "{}",
        text(&ord)
    );

    let e = um("Gewinde", "M8", "a\"b");
    assert!(
        matches!(&e, Befehlsergebnis::Abgelehnt { grund, .. } if grund.contains("Anführungszeichen")),
        "{e:?}"
    );
}

/// Eine leere Zelle, deren Größe aus den Eingängen des Punkts folgt, trägt den Wert des
/// Modells; eine Größe, die der Punkt nicht bestimmt, bleibt ohne.
#[test]
fn leere_zelle_zeigt_was_aus_dem_punkt_folgt() {
    let g = gitter(&ordner());
    let sig = g
        .zeilen
        .iter()
        .find(|z| matches!(&z.art, Gitterart::Groesse(i) if i.name.als_str() == "sig"))
        .unwrap();
    // Entwurf: F = 500, A = 10 -> sig = 50; Grenze: nur F, sig bleibt offen.
    assert!(sig.zellen.iter().all(Option::is_none));
    let w = sig.folgt.first().copied().flatten().unwrap();
    assert!((w - 50.0).abs() < 1e-9, "{w}");
    assert_eq!(sig.folgt.get(1).copied().flatten(), None);
}

/// R2: Die Größe einer Spalte steht nicht im Gitter (die Tabelle gehört ihr), und Größen,
/// die nur manche Zeilen brauchen, sind in Punkten grau, deren Zeile sie nicht braucht.
#[test]
fn spaltengroessen_sind_keine_zeilen_und_eingaben_je_zeile_grau() {
    let modell = "quantity d [mm] 0.. \"Durchmesser\"\nquantity b [mm] 0.. \"Breite\"\nquantity A [mm^2] 0.. \"Fläche\"\nquantity m [kg] 0.. \"Masse\"\n\nvariants Werkstoff: rho [kg/m^3] 0.. \"Dichte\"\n    Stahl: 7850\n    Alu: 2700\n\nvariants Form: k [1] 0.. \"Beiwert\", F [mm^2] 0.. \"Fläche\"\n    Kreis: 1, pi*d^2/4\n    Quadrat: 2, b^2\n\nblock Masse: m = rho*F*1[m]\n\npoint P1: Werkstoff = Stahl, Form = Kreis, d = 10[mm]\npoint P2: Werkstoff = Alu, Form = Quadrat, b = 8[mm]\n";
    let ord = Ordner::neu(
        [(p("m.wn"), Quelle::Text(modell.to_owned()))],
        Box::new(Speicher::default()),
    );
    let g = gitter(&ord);
    let namen: Vec<&str> = g.zeilen.iter().map(|z| z.art.name()).collect();
    assert!(
        !namen.contains(&"rho") && !namen.contains(&"k") && !namen.contains(&"F"),
        "{namen:?}"
    );
    assert!(namen.contains(&"d") && namen.contains(&"Werkstoff") && namen.contains(&"Form"));
    let grau = |n: &str| {
        g.zeilen
            .iter()
            .find(|z| z.art.name() == n)
            .unwrap()
            .nicht_gebraucht
            .clone()
    };
    assert_eq!(grau("d"), vec!["", "Form = Quadrat"]);
    assert_eq!(grau("b"), vec!["Form = Kreis", ""]);
}

/// Eine Spalte mit freier Zelle (`400..900`) steht im Gitter: Dort, wo die gewählte Zeile
/// sie setzt, ist die Zelle der Tabelle (`gesetzt_von`), wo sie frei lässt, ein Eingabefeld.
#[test]
fn freie_spaltenzelle_steht_im_gitter_und_ist_grau_wo_die_zeile_setzt() {
    let modell = "quantity m [kg] 0.. \"Masse\"\nquantity V [m^3] 0.. \"Volumen\"\n\nvariants Werkstoff: rho [kg/m^3] 0.. \"Dichte\"\n    Stahl: 7850\n    Holz: 400..900\n\nblock Masse: m = rho*V\n\npoint P1: Werkstoff = Stahl, V = 1[m^3]\npoint P2: Werkstoff = Holz, V = 1[m^3], rho = 600[kg/m^3]\n";
    let ord = Ordner::neu(
        [(p("m.wn"), Quelle::Text(modell.to_owned()))],
        Box::new(Speicher::default()),
    );
    let g = gitter(&ord);
    let rho = g.zeilen.iter().find(|z| z.art.name() == "rho").unwrap();
    assert_eq!(rho.gesetzt_von, vec!["Werkstoff = Stahl", ""]);
    // Die Spaltengröße steht direkt unter der Zeile ihrer Tabelle.
    let namen: Vec<&str> = g.zeilen.iter().map(|z| z.art.name()).collect();
    let w = namen.iter().position(|n| *n == "Werkstoff").unwrap();
    assert_eq!(namen.get(w + 1), Some(&"rho"), "{namen:?}");
    assert_eq!(zelle(&g, "rho", 1).map(|c| c.0).as_deref(), Some("600"));
}

/// Eine voll bestimmte Skizze macht ihre Größen schon im Punkt ohne Werte bekannt (Quentin,
/// 2026-12-18): Der Punkt braucht keine eigenen Eingänge, damit „folgt“ gerechnet wird.
#[test]
fn skizzengroesse_folgt_schon_im_leeren_punkt() {
    let skizze = include_str!("gitter_drehskizze.wn");
    for punkte in ["point Leer:\n", "point Mit: F = 5[N]\n"] {
        let ord = ordner_mit(&format!("quantity F [N] 0.. \"Kraft\"\n{skizze}\n{punkte}"));
        let g = gitter(&ord);
        let l = g
            .zeilen
            .iter()
            .find(|z| z.art.name() == "L_z")
            .unwrap_or_else(|| panic!("keine Zeile L_z"));
        let w = l.folgt.first().copied().flatten();
        assert!(
            w.is_some_and(|w| (w - 85.0).abs() < 1e-6),
            "{punkte}: {w:?}"
        );
    }
    let namen: Vec<_> = gitter(&ordner_mit(&format!("{skizze}\npoint Leer:\n")))
        .zeilen
        .iter()
        .map(|z| z.art.name().to_owned())
        .collect();
    assert!(namen.iter().any(|n| n == "L_z"));
    assert!(!namen.iter().any(|n| n.contains('(')), "{namen:?}");
}
