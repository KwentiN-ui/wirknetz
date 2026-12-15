//! R1 Teil 2: Die Spalten einer Variantentabelle gehören ihr. Ein Punkt oder eine Frage, die
//! den Wert einer Spaltengröße setzen, sind ein Fehler mit Korrektur (statt erst beim Rechnen);
//! die Auskunft sagt je Größe, zu welcher Tabelle sie gehört.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use wirknetz_kern::bibliothek::KeineQuelle;
use wirknetz_kern::bild::Hinweisursache;
use wirknetz_kern::korrektur::{Ersetzungsart, Korrektur};
use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{
    BausteinFehler, Fragehindernis, Hinweis, LeseFehler, LeseUrsache, Zellenart, lies_modell,
    lies_modell_alles,
};

/// Eine Zahlspalte (`Re`), eine Formelspalte (`A`) und eine freie Größe `s`.
const MODELL: &str = "quantity s [MPa] 0..\n\
quantity b [mm] 0..\n\
variants Werkstoff: Re [MPa] 0.. \"Streckgrenze\", p [1] 0..\n\
\x20   S235: 235, 1\n\
\x20   S355: 355, 1.15\n\
\x20   S275: 235, 1.05\n\
variants Form: A [mm^2] 0..\n\
\x20   Quadrat: b^2\n\
\x20   Fest: 100\n\
block Last: s = Re\n\
point P: Werkstoff = S235, Form = Fest, b = 10[mm]\n";

fn mit(zeilen: &str) -> String {
    format!("{MODELL}{zeilen}")
}

/// Wendet die Ersetzung (oder Zeilenentfernung) an.
fn angewendet(text: &str, k: &Korrektur) -> String {
    match k {
        Korrektur::Ersetze {
            stelle, text: neu, ..
        } => {
            let mut zeilen: Vec<String> = text.lines().map(str::to_owned).collect();
            let z = zeilen.get_mut(stelle.zeile - 1).unwrap();
            let vorn: String = z.chars().take(stelle.spalte - 1).collect();
            let hinten: String = z.chars().skip(stelle.spalte - 1 + stelle.laenge).collect();
            *z = format!("{vorn}{neu}{hinten}");
            zeilen.join("\n") + "\n"
        }
        Korrektur::ZeileEntfernen { zeile } => text
            .split_inclusive('\n')
            .enumerate()
            .filter(|(i, _)| i + 1 != *zeile)
            .map(|(_, z)| z)
            .collect(),
        andere => panic!("nicht erwartet: {andere:?}"),
    }
}

fn hinweise(text: &str) -> Vec<Hinweis> {
    let q = Quelltext::lies(text);
    let mut g = q.modell();
    assert!(g.fehler.is_empty(), "{:?}", g.fehler);
    g.hinweise.retain(|h| !h.ursache.ist_bauhinweis());
    g.hinweise
}

fn spalten_hinweis(text: &str) -> Hinweis {
    hinweise(text)
        .into_iter()
        .find(|h| {
            matches!(
                &h.ursache,
                Hinweisursache::Frage {
                    hindernis: Fragehindernis::Spaltengroesse { .. },
                    ..
                }
            )
        })
        .unwrap_or_else(|| panic!("kein Hinweis zu {text}"))
}

fn korrekturen(text: &str, h: &Hinweis) -> Vec<Korrektur> {
    Quelltext::lies(text)
        .verzeichnis()
        .korrekturen_zu_hinweis(h, &KeineQuelle)
}

#[test]
fn auskunft_je_groesse_nennt_tabelle_und_art() {
    let m = lies_modell(MODELL).unwrap();
    let re = m.groesse_id("Re").unwrap();
    let (tabelle, art) = m.spalte_von(re).unwrap();
    assert_eq!(m.auswahl(tabelle).unwrap().name(), "Werkstoff");
    assert_eq!(art, Zellenart::Zahl);
    let (tabelle, art) = m.spalte_von(m.groesse_id("A").unwrap()).unwrap();
    assert_eq!(m.auswahl(tabelle).unwrap().name(), "Form");
    assert_eq!(art, Zellenart::Formel);
    assert!(m.spalte_von(m.groesse_id("s").unwrap()).is_none());
    // Die Zeilen mit einem Wert in der Zahlspalte.
    assert_eq!(m.zeilen_mit_wert(re, 235.0), [0, 2]);
    assert_eq!(m.zeilen_mit_wert(re, 355.0), [1]);
}

#[test]
fn auskunft_fuer_groessen_in_teilen() {
    let text = "component Traeger\nport M [N*m] 0..\nquantity eta [m^3] 0..\n\
variants Werkstoff: sig_y [MPa] 0..\n\x20   S235: 235\n\x20   S355: 355\n\
block Auslastung: eta = M/sig_y\nend\n\
quantity M [N*m] 0..\npart s1: Traeger (M = M)\n";
    let m = lies_modell(text).unwrap();
    let (tabelle, art) = m.spalte_von(m.groesse_id("s1.sig_y").unwrap()).unwrap();
    assert_eq!(m.auswahl(tabelle).unwrap().name(), "s1.Werkstoff");
    assert_eq!(art, Zellenart::Zahl);
}

#[test]
fn punkt_mit_spaltenwert_ist_ein_fehler_mit_korrektur() {
    let text = MODELL.replace("b = 10[mm]", "b = 10[mm], Re = 235[MPa]");
    let fehler: Vec<LeseFehler> = lies_modell_alles(&text).fehler;
    let [f] = fehler.as_slice() else {
        panic!("{fehler:?}");
    };
    assert!(
        matches!(&f.ursache, LeseUrsache::SpaltengroesseImPunkt { name, tabelle } if name == "Re" && tabelle == "Werkstoff"),
        "{f:?}"
    );
    let satz = f.ursache.to_string();
    assert!(
        satz.contains("Variantentabelle") || satz.contains("variant table"),
        "{satz}"
    );
    assert_eq!(
        (f.stelle.zeile, f.stelle.laenge),
        (11, 2),
        "Stelle des Namens"
    );
    let liste = Quelltext::lies(&text)
        .verzeichnis()
        .korrekturen(f, &KeineQuelle);
    let [k] = liste.as_slice() else {
        panic!("{liste:?}");
    };
    let neu = angewendet(&text, k);
    assert!(
        neu.contains("point P: Werkstoff = S235, Form = Fest, b = 10[mm]\n"),
        "{neu}"
    );
    assert!(lies_modell(&neu).is_ok());
}

#[test]
fn known_einer_zahlspalte_nennt_die_zeile() {
    // Genau eine Zeile hat 355: Die Korrektur wählt sie.
    let text = mit("\nquestion F\n    known b = 10[mm], Re = 355[MPa]\n    find  s\nend\n");
    let h = spalten_hinweis(&text);
    let satz = h.ursache.to_string();
    assert!(satz.contains("Werkstoff"), "{satz}");
    let liste = korrekturen(&text, &h);
    assert_eq!(liste.len(), 2, "{liste:?}");
    assert!(matches!(
        &liste[0],
        Korrektur::Ersetze { art: Ersetzungsart::ZeileWaehlen, text, .. } if text == "Werkstoff = S355"
    ));
    let gewaehlt = angewendet(&text, &liste[0]);
    assert!(
        gewaehlt.contains("    known b = 10[mm], Werkstoff = S355\n"),
        "{gewaehlt}"
    );
    assert!(
        hinweise(&gewaehlt).iter().all(|h| !matches!(
            &h.ursache,
            Hinweisursache::Frage {
                hindernis: Fragehindernis::Spaltengroesse { .. },
                ..
            }
        )),
        "{:?}",
        hinweise(&gewaehlt)
    );
    let weg = angewendet(&text, &liste[1]);
    assert!(weg.contains("    known b = 10[mm]\n"), "{weg}");
    // 235 haben zwei Zeilen: nur „entfernen“.
    let text = text.replace("355[MPa]", "235[MPa]");
    let h = spalten_hinweis(&text);
    let liste = korrekturen(&text, &h);
    assert_eq!(liste.len(), 1, "{liste:?}");
    // Allein in der Zeile: die Zeile geht.
    let text = mit("\nquestion F\n    known Re = 355[MPa]\n    find  s\nend\n");
    let h = spalten_hinweis(&text);
    let liste = korrekturen(&text, &h);
    let weg = angewendet(&text, liste.last().unwrap());
    assert!(!weg.contains("known Re"), "{weg}");
}

#[test]
fn range_optimize_und_uncertain_einer_spaltengroesse() {
    for (zeile, wort) in [
        ("range Re = 200..400[MPa]", "range"),
        ("uncertain Re = 200..400[MPa]", "uncertain"),
        ("optimize Re 200..400[MPa]", "optimize"),
    ] {
        let text = mit(&format!(
            "\nquestion F\n    known b = 10[mm], Werkstoff = S235\n    {zeile}\n    goal s min\n    find  s\nend\n"
        ));
        let h = spalten_hinweis(&text);
        assert!(h.ursache.to_string().contains(wort), "{}", h.ursache);
        let liste = korrekturen(&text, &h);
        assert_eq!(liste.len(), 1, "{liste:?}");
        let weg = angewendet(&text, &liste[0]);
        assert!(!weg.contains(zeile), "{weg}");
    }
}

#[test]
fn formelspalte_darf_unter_known_aber_nicht_unter_range() {
    let text = mit("\nquestion F\n    known A = 100[mm^2], Werkstoff = S235\n    find  s\nend\n");
    assert!(
        hinweise(&text).iter().all(|h| !matches!(
            &h.ursache,
            Hinweisursache::Frage {
                hindernis: Fragehindernis::Spaltengroesse { .. },
                ..
            }
        )),
        "{:?}",
        hinweise(&text)
    );
    let text = mit(
        "\nquestion F\n    known Werkstoff = S235\n    range A = 50..200[mm^2]\n    find  s\nend\n",
    );
    let h = spalten_hinweis(&text);
    assert!(
        matches!(
            &h.ursache,
            Hinweisursache::Frage {
                hindernis: Fragehindernis::Spaltengroesse { formel: true, .. },
                ..
            }
        ),
        "{h:?}"
    );
}

const STAB: &str = "component Stab\n    quantity F [N] 0..\n    variants Werkstoff: E [GPa] 0.., rho [kg/m^3] 0..\n        S235: 210, 7850\n        S355: 210, 7850\nend\n\n";

#[test]
fn spaltengroesse_eines_bausteins_laesst_sich_nicht_binden() {
    // Ohne gleichnamige Tabelle außen: nur die Meldung.
    let text = format!("{STAB}quantity Ea [GPa] 0..\npart s1: Stab (E = Ea)\n");
    let fehler = lies_modell(&text).unwrap_err();
    let f = &fehler;
    assert!(
        matches!(
            f.ursache,
            LeseUrsache::Baustein(BausteinFehler::SpaltengroesseGebunden { .. })
        ),
        "{f:?}"
    );
    let de = f.ursache.to_string();
    assert!(de.contains("Spalte der Variantentabelle"), "{de}");
    assert!(korrekturen_zu_fehler(&text, f).is_empty());
    // Mit gleichnamiger Tabelle außen: „Tabelle binden“.
    let text = format!(
        "{STAB}variants Werkstoff: E [GPa] 0.., rho [kg/m^3] 0..\n    S235: 210, 7850\n    S355: 210, 7850\npart s1: Stab (E = E)\n"
    );
    let fehler = lies_modell(&text).unwrap_err();
    let f = &fehler;
    let k = korrekturen_zu_fehler(&text, f);
    let k = k.first().unwrap();
    assert!(
        matches!(
            k,
            Korrektur::Ersetze {
                art: Ersetzungsart::TabelleBinden,
                ..
            }
        ),
        "{k:?}"
    );
    let neu = angewendet(&text, k);
    assert!(
        neu.contains("part s1: Stab (Werkstoff = Werkstoff)"),
        "{neu}"
    );
    lies_modell(&neu).unwrap();
}

fn korrekturen_zu_fehler(text: &str, f: &LeseFehler) -> Vec<Korrektur> {
    Quelltext::lies(text)
        .verzeichnis()
        .korrekturen(f, &KeineQuelle)
}
