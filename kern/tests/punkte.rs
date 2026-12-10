//! M23 Teil 1: Punkte bearbeiten. Einzelne Werte und Wahlen eines Punkts ändern nur ihre
//! Paare, ein neuer Punkt entsteht aus einem Entwurf, und das Modell sagt, wo jedes Paar
//! im Text steht.
#![expect(
    clippy::unwrap_used,
    clippy::too_many_lines,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::LazyLock;
use std::time::Instant;

use wirknetz_kern::bild::Bildort;
use wirknetz_kern::entwurf::Entwurf;
use wirknetz_kern::quelltext::{Aenderungsfehler, Elementart, Punktaenderung, Quelltext};
use wirknetz_kern::textstelle::{Punkteintrag, Stelle};
use wirknetz_kern::umbenennen::benenne_um;
use wirknetz_kern::verzeichnis::Ziel;
use wirknetz_kern::{Belegung, Frage, LeseUrsache, Modell, Ort, Struktur};

/// Die Modelle ohne ihre gespeicherten Fragen (M23 Teil 2): Der Punkt ist die letzte Zeile.
static KRAN: LazyLock<String> =
    LazyLock::new(|| ohne_fragen(include_str!("../../modelle/kran_katalog.wn")));
static MESSGERAET: LazyLock<String> =
    LazyLock::new(|| ohne_fragen(include_str!("../../modelle/messgeraet_nachweise.wn")));

fn ohne_fragen(text: &str) -> String {
    let (davor, _) = text.split_once("\n\n# Gespeicherte Frage").unwrap();
    format!("{davor}\n")
}

/// Die Zeilen, in denen sich zwei Texte unterscheiden (alt, neu); beide haben gleich viele.
fn unterschiede<'a>(alt: &'a str, neu: &'a str) -> Vec<(&'a str, &'a str)> {
    assert_eq!(alt.lines().count(), neu.lines().count());
    alt.lines()
        .zip(neu.lines())
        .filter(|(a, n)| a != n)
        .collect()
}

/// Das Modell eines Quelltexts ohne Fehler; Schreiben und Lesen geben dasselbe.
fn modell(q: &Quelltext) -> Modell {
    let gelesen = q.modell();
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    assert_eq!(Quelltext::lies(&q.schreibe()), *q);
    gelesen.modell.unwrap()
}

/// Das Stück des Texts an einer Stelle.
fn stueck(text: &str, stelle: Stelle) -> String {
    text.lines()
        .nth(stelle.zeile - 1)
        .unwrap()
        .chars()
        .skip(stelle.spalte - 1)
        .take(stelle.laenge)
        .collect()
}

/// Die Paare eines Punkts, wie das Modell sie im Text findet: (Name, Wert) als Text.
fn paare(m: &Modell, text: &str, punkt: &str) -> Vec<(String, String)> {
    let platz = m.punkte().iter().position(|p| p.name() == punkt).unwrap();
    m.punktpaare(platz)
        .iter()
        .map(|p| {
            let (name, wert) = (stueck(text, p.name), stueck(text, p.wert));
            assert_eq!(stueck(text, p.paar), format!("{name} = {wert}"));
            match p.eintrag {
                Punkteintrag::Wert(g) => assert_eq!(m.name(g), Some(name.as_str())),
                Punkteintrag::Wahl(a) => {
                    assert_eq!(m.auswahl(a).unwrap().name(), name);
                }
            }
            (name, wert)
        })
        .collect()
}

#[test]
fn kran_werte_und_wahl_aendern_nur_ihre_paare() {
    let mut q = Quelltext::lies(&KRAN);
    let platz = q
        .setze_punktwerte(
            "Beispielkran",
            &[
                Punktaenderung::Wert {
                    groesse: "Q",
                    wert: "12.5e3",
                },
                Punktaenderung::Wahl {
                    auswahl: "Werkstoff",
                    zeile: "S355",
                },
                Punktaenderung::OhneWert { groesse: "n_R" },
                Punktaenderung::OhneWert { groesse: "eta_H" },
                Punktaenderung::Wert {
                    groesse: "sig_y",
                    wert: "355e6",
                },
            ],
        )
        .unwrap();
    assert_eq!(
        q.finde(Elementart::Punkt, "Beispielkran", None),
        Some(platz)
    );
    let text = q.schreibe();
    let alt = KRAN.lines().last().unwrap();
    let soll = alt
        .replace(
            "Werkstoff = S235, Q = 10000.0[kg],",
            "Werkstoff = S355, Q = 12.5e3[kg],",
        )
        .replace(", eta_H = 0.735", "")
        .replace(", n_R = 2.0", ", sig_y = 355e6[Pa]");
    assert_eq!(unterschiede(&KRAN, &text), [(alt, soll.as_str())]);

    let m = modell(&q);
    let punkt = m.punkt("Beispielkran").unwrap();
    let id = |name: &str| m.groesse_id(name).unwrap();
    assert_eq!(punkt.wert(id("Q")), Some(12.5e3));
    assert_eq!(punkt.wert(id("sig_y")), Some(355e6));
    assert_eq!(punkt.wert(id("n_R")), None);
    assert_eq!(punkt.wahl(m.auswahl_id("Werkstoff").unwrap()), Some(1));
    // Das Modell führt von jedem Paar in den Text, in der Reihenfolge der Zeile.
    let im_text = paare(&m, &text, "Beispielkran");
    assert_eq!(im_text.len(), punkt.werte().len() + punkt.wahlen().len());
    assert_eq!(im_text[0], ("Werkstoff".to_owned(), "S355".to_owned()));
    assert_eq!(im_text[1], ("Q".to_owned(), "12.5e3[kg]".to_owned()));
    assert_eq!(im_text.last().unwrap().0, "sig_y");
}

#[test]
fn messgeraet_aendern_anhaengen_entfernen_bis_leer() {
    let mut q = Quelltext::lies(
        &MESSGERAET.replace("b_min = 0.030[m]", "b_min = 0.030[m]   # Stand der Messung"),
    );
    q.setze_punktwerte(
        "Bezug",
        &[
            Punktaenderung::Wert {
                groesse: " S ",
                wert: " 80e3 ",
            },
            Punktaenderung::Wert {
                groesse: "alpha",
                wert: "0.1",
            },
            Punktaenderung::OhneWert { groesse: "L" },
        ],
    )
    .unwrap();
    assert_eq!(
        q.schreibe().lines().last().unwrap(),
        "point Bezug: S = 80e3[N], c = 0.01[m], b = 0.076[m], h = 0.0133[m], E = 210e9[Pa], rho = 7850[kg/m^3], \
         sig_zul = 250e6[Pa], b_min = 0.030[m], alpha = 0.1   # Stand der Messung"
    );
    let m = modell(&q);
    assert_eq!(
        m.punkt("Bezug").unwrap().wert(m.groesse_id("S").unwrap()),
        Some(80e3)
    );

    // Das erste und das einzige Paar entfernen; in den leeren Punkt kommt wieder eins.
    let namen: Vec<String> = paare(&m, &q.schreibe(), "Bezug")
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    let alle: Vec<Punktaenderung<'_>> = namen
        .iter()
        .map(|n| Punktaenderung::OhneWert { groesse: n })
        .collect();
    q.setze_punktwerte("Bezug", &alle).unwrap();
    assert_eq!(
        q.schreibe().lines().last().unwrap(),
        "point Bezug:   # Stand der Messung"
    );
    assert!(modell(&q).punkt("Bezug").unwrap().werte().is_empty());
    q.setze_punktwerte(
        "Bezug",
        &[Punktaenderung::Wert {
            groesse: "S",
            wert: "50e3",
        }],
    )
    .unwrap();
    assert_eq!(
        q.schreibe().lines().last().unwrap(),
        "point Bezug: S = 50e3[N]   # Stand der Messung"
    );
    modell(&q);
}

#[test]
fn ablehnungen_aendern_nichts() {
    let mut q = Quelltext::lies(&KRAN);
    let gut = Punktaenderung::Wert {
        groesse: "Q",
        wert: "1",
    };
    let faelle: [(&str, Punktaenderung<'_>, Aenderungsfehler); 8] = [
        (
            "Kran",
            gut,
            Aenderungsfehler::UnbekannterName {
                name: "Kran".to_owned(),
            },
        ),
        (
            "Beispielkran",
            Punktaenderung::Wert {
                groesse: "Q2",
                wert: "1",
            },
            Aenderungsfehler::UnbekannterName {
                name: "Q2".to_owned(),
            },
        ),
        (
            "Beispielkran",
            Punktaenderung::Wert {
                groesse: "Q",
                wert: "1, L = 2",
            },
            Aenderungsfehler::KeineZahl {
                groesse: "Q".to_owned(),
                wert: "1, L = 2".to_owned(),
            },
        ),
        (
            "Beispielkran",
            Punktaenderung::Wert {
                groesse: "Q",
                wert: "inf",
            },
            Aenderungsfehler::KeineZahl {
                groesse: "Q".to_owned(),
                wert: "inf".to_owned(),
            },
        ),
        (
            "Beispielkran",
            Punktaenderung::Wahl {
                auswahl: "Werkstoff",
                zeile: "S999",
            },
            Aenderungsfehler::KeineZeile {
                auswahl: "Werkstoff".to_owned(),
                zeile: "S999".to_owned(),
            },
        ),
        (
            "Beispielkran",
            Punktaenderung::Wert {
                groesse: "Werkstoff",
                wert: "1",
            },
            Aenderungsfehler::FalscherPunkteintrag {
                name: "Werkstoff".to_owned(),
                ist_auswahl: true,
            },
        ),
        (
            "Beispielkran",
            Punktaenderung::Wahl {
                auswahl: "Q",
                zeile: "S235",
            },
            Aenderungsfehler::FalscherPunkteintrag {
                name: "Q".to_owned(),
                ist_auswahl: false,
            },
        ),
        (
            "Beispielkran",
            Punktaenderung::OhneWert { groesse: "sig_y" },
            Aenderungsfehler::KeinPunktwert {
                punkt: "Beispielkran".to_owned(),
                name: "sig_y".to_owned(),
            },
        ),
    ];
    for (punkt, schlecht, fehler) in faelle {
        // Auch hinter einer Änderung, die allein ginge: alles oder nichts.
        assert_eq!(q.setze_punktwerte(punkt, &[gut, schlecht]), Err(fehler));
        assert_eq!(q.schreibe(), *KRAN);
    }
    // Ein Punkt gehört auf die oberste Ebene und hat keine Lage im Bild.
    let entwurf = Entwurf::Punkt {
        name: "Neu".to_owned(),
        werte: vec![("Q".to_owned(), "eins".to_owned())],
        wahlen: Vec::new(),
    };
    let Err(Aenderungsfehler::Lesen(fehler)) = q.fuege_entwurf_ein(None, &entwurf, None) else {
        panic!("ein Wert, der keine Zahl ist, wird abgelehnt");
    };
    assert!(matches!(
        fehler.ursache,
        LeseUrsache::PunktwertUnlesbar { .. }
    ));
    let entwurf = Entwurf::Punkt {
        name: "Neu".to_owned(),
        werte: vec![("Q".to_owned(), "1".to_owned())],
        wahlen: Vec::new(),
    };
    assert_eq!(
        q.fuege_entwurf_ein(None, &entwurf, Some(Bildort { x: 0, y: 0 })),
        Err(Aenderungsfehler::OhneLage {
            name: "Neu".to_owned()
        })
    );
    assert_eq!(q.schreibe(), *KRAN);
}

#[test]
fn werte_in_teilen_ueber_pfade() {
    let text = "\
component Feder
    quantity c [N/m] \"Steifigkeit\"
    choice Draht: rund, flach
end
quantity F [N] \"Kraft\"
part f1: Feder
block Kraft: F = f1.c*0.01[m]
point P: F = 1[N]
";
    let mut q = Quelltext::lies(text);
    q.setze_punktwerte(
        "P",
        &[
            Punktaenderung::Wert {
                groesse: "f1.c",
                wert: "2e3",
            },
            Punktaenderung::Wahl {
                auswahl: "f1.Draht",
                zeile: "flach",
            },
        ],
    )
    .unwrap();
    assert_eq!(
        q.schreibe().lines().last().unwrap(),
        "point P: F = 1[N], f1.c = 2e3[N/m], f1.Draht = flach"
    );
    let m = modell(&q);
    assert_eq!(
        paare(&m, &q.schreibe(), "P")[1],
        ("f1.c".to_owned(), "2e3[N/m]".to_owned())
    );
    assert_eq!(
        q.setze_punktwerte(
            "P",
            &[Punktaenderung::Wert {
                groesse: "f2.c",
                wert: "1"
            }]
        ),
        Err(Aenderungsfehler::UnbekannterName {
            name: "f2.c".to_owned()
        })
    );
}

/// Der Text einer Zahl, die beim Lesen wieder genau diese Zahl gibt.
fn zahl(wert: f64) -> String {
    format!("{wert:e}")
}

#[test]
fn neuer_punkt_aus_allen_werten_einer_loesung() {
    let mut q = Quelltext::lies(&MESSGERAET);
    let m = modell(&q);
    let bekannt = ["S", "L", "c", "b", "h", "E", "rho"];
    let gesucht = ["P", "w", "d", "eps", "g", "N", "m"];
    let struktur = Struktur::neu(&m);
    let frage = struktur
        .pruefe(&Frage::aus_namen(&m, &bekannt, &gesucht).unwrap())
        .unwrap();
    let mut start = Belegung::aus_punkt(m.punkt("Bezug").unwrap());
    for (name, wert) in [
        ("W", 2e-6),
        ("I", 1.5e-8),
        ("alpha", 0.1),
        ("d", 0.009),
        ("P", 9e3),
        ("w", 5e-4),
        ("eps", 1e-3),
        ("k", 2e7),
        ("g", 0.05),
        ("N", 0.05),
        ("m", 1.5),
    ] {
        start.setze(m.groesse_id(name).unwrap(), wert);
    }
    let loesung = Ort::neu(&frage, &start).unwrap().loese().unwrap();
    // Alle Werte der Lösung in der Reihenfolge der Größen des Modells.
    let werte: Vec<(String, String)> = m
        .groessen()
        .iter()
        .filter_map(|(id, g)| Some((g.name().to_owned(), zahl(loesung.wert(id)?))))
        .collect();
    assert!(werte.len() >= bekannt.len() + gesucht.len());
    let entwurf = Entwurf::Punkt {
        name: "Analyse 50 kN".to_owned(),
        werte: werte.clone(),
        wahlen: Vec::new(),
    };
    let platz = q.fuege_entwurf_ein(None, &entwurf, None).unwrap();
    // Hinter dem letzten Punkt, eine neue Zeile, sonst nichts.
    let text = q.schreibe();
    // Die Werte tragen die Einheit ihrer Größe.
    let neu = text.strip_prefix(MESSGERAET.as_str()).unwrap();
    assert_eq!(neu.lines().count(), 1, "{neu}");
    assert!(
        neu.starts_with("point Analyse 50 kN: S = 5e4[N], L = 2e-1[m], c = 1e-2[m],"),
        "{neu}"
    );
    assert_eq!(
        q.finde(Elementart::Punkt, "Analyse 50 kN", None),
        Some(platz)
    );
    let neu = modell(&q);
    let punkt = neu.punkt("Analyse 50 kN").unwrap();
    for (id, wert) in punkt.werte() {
        assert_eq!(loesung.wert(*id).map(f64::to_bits), Some(wert.to_bits()));
    }
    let ohne_einheit: Vec<(String, String)> = paare(&neu, &text, "Analyse 50 kN")
        .into_iter()
        .map(|(n, w)| (n, wirknetz_kern::wertangabe::teile(&w).0.to_owned()))
        .collect();
    assert_eq!(ohne_einheit, werte);

    // Am Kran mit Wahl: der Punkt steht bei den Punkten, die Wahl hinter den Werten.
    let mut kran = Quelltext::lies(&KRAN);
    let entwurf = Entwurf::Punkt {
        name: "Leicht".to_owned(),
        werte: vec![("Q".to_owned(), "5e3".to_owned())],
        wahlen: vec![("Werkstoff".to_owned(), "S460".to_owned())],
    };
    kran.fuege_entwurf_ein(None, &entwurf, None).unwrap();
    assert_eq!(
        kran.schreibe().strip_prefix(KRAN.as_str()).unwrap(),
        "point Leicht: Q = 5e3[kg], Werkstoff = S460\n"
    );
    let m = modell(&kran);
    let punkt = m.punkt("Leicht").unwrap();
    assert_eq!(punkt.wahl(m.auswahl_id("Werkstoff").unwrap()), Some(2));
}

#[test]
fn entfernen_und_umbenennen_gehen_ueber_die_bestehenden_wege() {
    // Entfernen nimmt den Kommentar direkt über dem Punkt mit.
    let mut q = Quelltext::lies(&KRAN);
    let platz = q.finde(Elementart::Punkt, "Beispielkran", None).unwrap();
    q.entferne(platz).unwrap();
    let text = q.schreibe();
    assert_eq!(KRAN.lines().count() - text.lines().count(), 3);
    assert!(text.ends_with("S460: 460e6, 1.35\n\n"));
    assert!(modell(&q).punkte().is_empty());

    // Umbenennen über das Verzeichnis: nur der Name in der Kopfzeile ändert sich.
    let dateien: BTreeMap<String, String> = [("kran.wn".to_owned(), KRAN.to_owned())]
        .into_iter()
        .collect();
    let ziel = Ziel::Punkt {
        datei: "kran.wn".to_owned(),
        name: "Beispielkran".to_owned(),
    };
    let umbenannt = benenne_um(&dateien, &ziel, "Hallenkran").unwrap();
    let [datei] = umbenannt.dateien.as_slice() else {
        panic!("eine Datei ändert sich");
    };
    assert_eq!(
        unterschiede(&KRAN, &datei.text),
        [(
            KRAN.lines().last().unwrap(),
            KRAN.lines()
                .last()
                .unwrap()
                .replace("point Beispielkran:", "point Hallenkran:")
                .as_str()
        )]
    );
}

/// Zeit mit `cargo test --release --test punkte -- --nocapture`.
#[test]
fn werte_setzen_an_der_grossen_kette_liest_kein_modell() {
    // 33 334 Ringe = 100 002 Blöcke, der Punkt am Ende nennt 300 Größen.
    let ringe = 33_334;
    let mut text = String::from("quantity x0 [1]\n");
    for i in 1..=ringe {
        let p = i - 1;
        writeln!(
            text,
            "quantity x{i} [1]\nquantity y{i} [1]\nquantity z{i} [1]"
        )
        .unwrap();
        writeln!(text, "block R{i}a: y{i}*z{i} = 2*x{p}").unwrap();
        writeln!(text, "block R{i}b: z{i} = y{i} + x{i}").unwrap();
        writeln!(text, "block R{i}c: 2*x{i}*y{i} = z{i}").unwrap();
    }
    let werte: Vec<String> = (1..=300).map(|i| format!("x{i} = 1")).collect();
    writeln!(text, "point Start: {}", werte.join(", ")).unwrap();
    let mut q = Quelltext::lies(&text);
    let namen: Vec<String> = (20_000..20_040).map(|i| format!("y{i}")).collect();
    let viele: Vec<Punktaenderung<'_>> = namen
        .iter()
        .map(|n| Punktaenderung::Wert {
            groesse: n,
            wert: "1.5",
        })
        .collect();
    let vorher = wirknetz_kern::loesungen_im_thread();
    let t = Instant::now();
    q.setze_punktwerte(
        "Start",
        &[Punktaenderung::Wert {
            groesse: "x150",
            wert: "2.5",
        }],
    )
    .unwrap();
    let eine = t.elapsed();
    let t = Instant::now();
    q.setze_punktwerte("Start", &viele).unwrap();
    let vierzig = t.elapsed();
    let t = Instant::now();
    let gelesen = q.modell();
    let lesen = t.elapsed();
    println!(
        "100 002 Blöcke: eine Zelle setzen {eine:.2?}, 40 Werte anhängen {vierzig:.2?}, \
         zum Vergleich das Modell lesen {lesen:.2?}"
    );
    assert_eq!(wirknetz_kern::loesungen_im_thread(), vorher);
    let m = gelesen.modell.unwrap();
    let punkt = m.punkt("Start").unwrap();
    assert_eq!(punkt.werte().len(), 340);
    assert_eq!(punkt.wert(m.groesse_id("x150").unwrap()), Some(2.5));
    // Ohne Lesen des Modells: weit unter der Zeit eines Lesens.
    assert!(eine * 4 < lesen, "{eine:?} gegen {lesen:?}");
}
