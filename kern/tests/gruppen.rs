//! G1 Teil 1: Blöcke mit mehreren Zeilen (`block Name:` mit eingerückten Folgezeilen). Der
//! Kern senkt jede Zeile zu einem gewöhnlichen Block `Gruppe: Zeile` ab.
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use std::collections::HashMap;

use wirknetz_kern::bild::Bildelement;
use wirknetz_kern::korrektur::{Ersetzungsart, Korrektur};
use wirknetz_kern::mehrsprachig::Sprache;
use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::verzeichnis::Verzeichnis;
use wirknetz_kern::{
    Belegung, Frage, Frageentwurf, Frageinhalt, Inhalt, LeseUrsache, Modell, Ort, Struktur,
    lies_modell, lies_modell_alles,
};

const BALKEN: &str = include_str!("../../modelle/balken.wn");
const BALKEN_EINZELN: &str = include_str!("daten/balken_einzeln.wn");

/// Die Größen für die kleinen Modelle; die Blöcke stehen im Test.
const GROESSEN: &str = "\
quantity F [N]
quantity d [mm] 0..
quantity A [mm^2] 0..
quantity sig [MPa]
quantity sig_zul [MPa]
";

fn modell(blocke: &str) -> Modell {
    let text = format!("{GROESSEN}{blocke}");
    let gelesen = lies_modell_alles(&text);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    gelesen.modell.unwrap()
}

fn namen(modell: &Modell) -> Vec<String> {
    modell
        .bloecke()
        .iter()
        .map(|(_, b)| b.name().to_owned())
        .collect()
}

fn loese(modell: &Modell, bekannt: &[(&str, f64)], gesucht: &str) -> f64 {
    let namen: Vec<&str> = bekannt.iter().map(|(n, _)| *n).collect();
    let frage = Frage::aus_namen(modell, &namen, &[gesucht]).unwrap();
    let gepruefte = Struktur::neu(modell).pruefe(&frage).unwrap();
    let mut werte = Belegung::neu();
    for (name, wert) in bekannt {
        werte.setze(modell.groesse_id(name).unwrap(), *wert);
    }
    let loesung = Ort::neu(&gepruefte, &werte).unwrap().loese().unwrap();
    loesung.wert(modell.groesse_id(gesucht).unwrap()).unwrap()
}

/// Der erste Fehler des Modells aus den Größen und diesen Blöcken, mit seiner Zeile.
fn fehler(blocke: &str) -> (wirknetz_kern::LeseFehler, String) {
    let text = format!("{GROESSEN}{blocke}");
    let f = lies_modell_alles(&text).fehler.into_iter().next().unwrap();
    let zeile = text.lines().nth(f.stelle.zeile - 1).unwrap().to_owned();
    (f, zeile)
}

/// Die Meldung in der Sprache.
fn meldung(f: &wirknetz_kern::LeseFehler, sprache: Sprache) -> String {
    wirknetz_sprache::mit(sprache, || f.ursache.to_string())
}

#[test]
fn beispiel_des_auftrags_liest_ohne_meldung() {
    let text = "\
domain x [m] 0..L
quantity L [m] 0..
quantity E [Pa] 0..
quantity I [m^4] 0..
quantity q [N/m]
quantity w(x) [m]
quantity phi(x) [1]
quantity M(x) [N*m]
quantity V(x) [N]
block Balken:                       # Kopf: hinter dem Doppelpunkt steht nichts
    Biegelinie: der(w) = phi        # Zeile mit Namen
    Krümmung:   der(phi) = M/(E*I)
    der(M) = V                      # Zeile ohne Namen
    der(V) = -q
";
    let gelesen = lies_modell_alles(text);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let m = gelesen.modell.unwrap();
    assert_eq!(
        namen(&m),
        [
            "Balken: Biegelinie",
            "Balken: Krümmung",
            "Balken: der(M) = V",
            "Balken: der(V) = -q"
        ]
    );
    let gruppe = m.gruppe(m.gruppe_id("Balken").unwrap()).unwrap();
    assert_eq!(gruppe.name(), "Balken");
    let bloecke: Vec<_> = gruppe.bloecke().collect();
    assert_eq!(bloecke.len(), 4);
    for (platz, id) in bloecke.iter().enumerate() {
        assert_eq!(m.block(*id).unwrap().name(), namen(&m)[platz]);
        assert_eq!(m.gruppe_von_block(*id), m.gruppe_id("Balken"));
    }
    let zeilennamen: Vec<_> = gruppe.zeilen().iter().map(|z| z.name.as_deref()).collect();
    assert_eq!(
        zeilennamen,
        [Some("Biegelinie"), Some("Krümmung"), None, None]
    );
}

#[test]
fn einzeiliger_block_gehoert_zu_keiner_gruppe() {
    let m = modell("block Fläche: A = d^2");
    let id = m.block_id("Fläche").unwrap();
    assert!(m.gruppe_von_block(id).is_none());
    assert!(m.gruppen().is_empty());
}

#[test]
fn gruppe_und_einzelne_bloecke_geben_zahlengleiche_antworten() {
    let gruppe = lies_modell(BALKEN).unwrap();
    let einzeln = lies_modell(BALKEN_EINZELN).unwrap();
    assert_eq!(gruppe.groessen().len(), einzeln.groessen().len());
    let bekannt = [
        ("q", 10e3),
        ("F", 20e3),
        ("a", 1.2),
        ("L", 2.0),
        ("E", 210e9),
        ("b", 0.05),
        ("h", 0.1),
        ("sig_zul", 160e6),
    ];
    for gesucht in ["f", "m"] {
        let mut bekannt = bekannt.to_vec();
        if gesucht == "m" {
            bekannt.push(("rho", 7850.0));
        }
        let a = loese(&gruppe, &bekannt, gesucht);
        let b = loese(&einzeln, &bekannt, gesucht);
        assert!(
            (a - b).abs() <= 1e-12 * b.abs().max(1.0),
            "{gesucht}: {a} {b}"
        );
    }
    // Die Fragen der Datei lesen sich mit `checks Nachweise`.
    let fragen = gruppe.fragen();
    let frage = fragen.iter().find(|f| f.name() == "Durchbiegung").unwrap();
    assert!(frage.hindernisse().is_empty(), "{:?}", frage.hindernisse());
}

#[test]
fn gruppe_in_baustein_und_als_zusatzblock_einer_frage() {
    let text = format!(
        "\
{GROESSEN}component Stab
    port F2 [N]
    port A2 [mm^2] 0..
    port s2 [MPa]
    block Rechnung:
        Spannung: s2 = F2/A2
        depends F2
end

part s1: Stab (F2 = F, A2 = A, s2 = sig)
block Fläche: A = pi*d^2/4

question Mit_Zusatz
    known F = 1[kN], d = 10[mm]
    find sig
    block Grenze:
        Zulässig: sig_zul = 100[MPa]
        Nachweis: sig <= sig_zul
    checks Grenze
end
"
    );
    let gelesen = lies_modell_alles(&text);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let m = gelesen.modell.unwrap();
    // Der Baustein trägt seine Gruppe; im Modell liegen die Blöcke einzeln und mit Pfad.
    assert!(
        m.bloecke()
            .iter()
            .any(|(_, b)| b.name().contains("Rechnung: Spannung"))
    );
    assert!(m.gruppen().is_empty(), "die Ebene selbst hat keine Gruppe");
    let frage = m.fragen().first().unwrap();
    assert!(frage.hindernisse().is_empty(), "{:?}", frage.hindernisse());
    let zusatz = frage
        .eintraege()
        .iter()
        .filter(|e| matches!(e.inhalt, Frageinhalt::Zusatzblock(_)))
        .count();
    assert_eq!(zusatz, 2);
    // `checks Grenze` meint die Ungleichung der Gruppe, nicht die Gleichung.
    let nachweise = frage
        .eintraege()
        .iter()
        .filter(|e| matches!(e.inhalt, Frageinhalt::Nachweis(_)))
        .count();
    assert_eq!(nachweise, 1);
}

#[test]
fn gemischte_zeilen_kommentare_und_leerzeilen() {
    let m = modell(
        "\
block Alles:
    Fläche: A = pi*d^2/4   # Gleichung

    # Ein Kommentar mitten im Block
    Nachweis: sig <= sig_zul
    depends F, d
    sig = F/A
block Danach: sig_zul = 100[MPa]
",
    );
    assert_eq!(
        namen(&m),
        [
            "Alles: Fläche",
            "Alles: Nachweis",
            "Alles: depends F, d",
            "Alles: sig = F/A",
            "Danach"
        ]
    );
    let art = |name: &str| m.block(m.block_id(name).unwrap()).unwrap().inhalt().clone();
    assert!(matches!(art("Alles: Fläche"), Inhalt::Gleichung { .. }));
    assert!(matches!(art("Alles: Nachweis"), Inhalt::Ungleichung { .. }));
    assert!(matches!(
        art("Alles: depends F, d"),
        Inhalt::Abhaengigkeit { .. }
    ));
    assert!(matches!(art("Alles: sig = F/A"), Inhalt::Gleichung { .. }));
}

#[test]
fn einheitenfehler_nennt_gruppe_und_zeile_und_liegt_in_ihr() {
    let (f, zeile) = fehler("block G:\n    Fläche: A = d\n");
    assert_eq!(zeile.trim(), "Fläche: A = d");
    assert!(matches!(
        f.ursache,
        LeseUrsache::Modell(wirknetz_kern::ModellFehler::DimensionUnstimmig { ref block, .. })
            if block == "G: Fläche"
    ));
    assert!(meldung(&f, Sprache::De).contains("G: Fläche"));
    assert!(meldung(&f, Sprache::En).contains("G: Fläche"));
}

#[test]
fn ueberzaehlige_zeile_steht_in_was_fehlt_mit_ihrem_namen() {
    let m = modell(
        "block G:\n    Fläche: A = pi*d^2/4\n    Spannung: sig = F/A\n    Doppelt: sig = 2*F/A\n",
    );
    let frage = Frage::aus_namen(&m, &["F", "d"], &["sig"]).unwrap();
    let fehler = Struktur::neu(&m).pruefe(&frage).unwrap_err();
    let text = wirknetz_sprache::mit(Sprache::De, || fehler.to_string());
    assert!(
        text.contains("G: Doppelt") || text.contains("G: Spannung"),
        "{text}"
    );
    assert!(matches!(
        fehler,
        wirknetz_kern::StrukturFehler::Ueberzaehlig { .. }
    ));
}

#[test]
fn namen_sind_eindeutig_und_zeilen_muessen_lesbar_sein() {
    // Zwei Zeilen gleichen Namens: Fehler an der zweiten Zeile.
    let (f, zeile) = fehler("block G:\n    Fläche: A = d^2\n    Fläche: sig = F/A\n");
    assert!(matches!(
        f.ursache,
        LeseUrsache::Modell(wirknetz_kern::ModellFehler::DoppelterBlock { .. })
    ));
    assert_eq!((f.stelle.zeile, zeile.trim()), (8, "Fläche: sig = F/A"));
    // Gleicher Text ohne Namen.
    let (f, _) = fehler("block G:\n    A = d^2\n    A = d^2\n");
    assert_eq!(f.stelle.zeile, 8);
    // Gruppe und Block teilen den Namensraum, in beiden Reihenfolgen.
    for blocke in [
        "block G: A = d^2\nblock G:\n    sig = F/A\n",
        "block G:\n    sig = F/A\nblock G: A = d^2\n",
    ] {
        let (f, zeile) = fehler(blocke);
        assert!(matches!(
            f.ursache,
            LeseUrsache::Modell(wirknetz_kern::ModellFehler::DoppelterBlock { .. })
        ));
        assert!(zeile.starts_with("block G:"), "{zeile}");
    }
    // Doppelpunkt ohne Namen oder ohne Inhalt.
    for zeile in ["    : A = d^2", "    Fläche:"] {
        let (f, gelesen) = fehler(&format!("block G:\n{zeile}\n"));
        assert!(matches!(f.ursache, LeseUrsache::GruppenzeileLeer { .. }));
        assert_eq!(gelesen, zeile);
        for sprache in [Sprache::De, Sprache::En] {
            assert!(meldung(&f, sprache).contains(zeile.trim()));
        }
    }
    // Ein Schlüsselwort ist keine Zeile; die übrigen Zeilen gelten weiter.
    let text = format!("{GROESSEN}block G:\n    quantity x [1]\n    A = d^2\n");
    let gelesen = lies_modell_alles(&text);
    assert!(matches!(
        gelesen.fehler.first().map(|f| &f.ursache),
        Some(LeseUrsache::ZeileNichtImBlock { .. })
    ));
    assert_eq!(gelesen.fehler.len(), 1);
    let m = gelesen.modell.unwrap();
    assert!(m.block_id("G: A = d^2").is_some());
}

#[test]
fn leere_gruppe_hat_die_korrektur_zu_depends() {
    let text = format!("{GROESSEN}block G:\n");
    let gelesen = lies_modell_alles(&text);
    let f = gelesen.fehler.first().unwrap();
    assert!(matches!(f.ursache, LeseUrsache::LeereGruppe { .. }));
    for sprache in [Sprache::De, Sprache::En] {
        assert!(meldung(f, sprache).contains("block G:"));
    }
    let v = Verzeichnis::neu("", &text, &HashMap::<String, String>::new());
    let korrekturen = v.korrekturen(f, &HashMap::<String, String>::new());
    let Some(Korrektur::Ersetze {
        art,
        stelle,
        text: neu,
    }) = korrekturen.first()
    else {
        panic!("{korrekturen:?}");
    };
    assert_eq!(*art, Ersetzungsart::ZuAbhaengigkeit);
    // Angewandt: `block G: depends`, ohne diese Meldung.
    let zeilen: Vec<&str> = text.lines().collect();
    let zeile = zeilen.get(stelle.zeile - 1).unwrap();
    let vor: String = zeile.chars().take(stelle.spalte - 1).collect();
    let nach: String = zeile
        .chars()
        .skip(stelle.spalte - 1 + stelle.laenge)
        .collect();
    let korrigiert = text.replace(zeile, &format!("{vor}{neu}{nach}"));
    assert!(korrigiert.contains("block G: depends"), "{korrigiert}");
    assert!(lies_modell_alles(&korrigiert).fehler.is_empty());
}

#[test]
fn bildelemente_zeigen_die_gruppe_und_keinen_ihrer_bloecke() {
    let m =
        modell("block G:\n    A = pi*d^2/4\n    sig = F/A\nblock Einzeln: sig_zul = 100[MPa]\n");
    let elemente: Vec<_> = m.bildelemente().collect();
    let gruppe = m.gruppe_id("G").unwrap();
    assert!(elemente.contains(&Bildelement::Gruppe(gruppe)));
    for id in m.gruppe(gruppe).unwrap().bloecke() {
        assert!(!elemente.contains(&Bildelement::Block(id)));
    }
    assert!(elemente.contains(&Bildelement::Block(m.block_id("Einzeln").unwrap())));
    let (art, name) = m.bildname(Bildelement::Gruppe(gruppe)).unwrap();
    assert_eq!((art, name), (wirknetz_kern::bild::Bildart::Gruppe, "G"));
    assert!(
        m.schreibe(wirknetz_kern::textstelle::Element::Gruppe(gruppe))
            .unwrap()
            .starts_with("block G:\n    A = pi*d^2/4")
    );
}

const NACHWEISE: &str = "\
block Flaeche: A = pi*d^2/4
block Spannung: sig = F/A
block Nachweise:
    Spannung: sig <= sig_zul
    Flaeche: A >= 10[mm^2]
    Gleichung: sig_zul = 100[MPa]
";

fn nachweise_der_frage(zeilen: &str) -> (Modell, usize, Vec<String>) {
    let text = format!(
        "{GROESSEN}{NACHWEISE}\nquestion Q\n    known F = 1[kN], d = 10[mm]\n    find sig\n{zeilen}end\n"
    );
    let gelesen = lies_modell_alles(&text);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let m = gelesen.modell.unwrap();
    let frage = m.fragen().first().unwrap();
    let anzahl = frage
        .eintraege()
        .iter()
        .filter(|e| matches!(e.inhalt, Frageinhalt::Nachweis(_)))
        .count();
    let hindernisse = frage
        .hindernisse()
        .iter()
        .map(|h| format!("{:?}", h.ursache))
        .collect();
    (m, anzahl, hindernisse)
}

#[test]
fn checks_nennt_die_gruppe_oder_eine_zeile() {
    let (_, alle, hindernisse) = nachweise_der_frage("    checks Nachweise\n");
    assert_eq!((alle, hindernisse.len()), (2, 0), "{hindernisse:?}");
    let (_, eine, hindernisse) = nachweise_der_frage("    checks Nachweise: Spannung\n");
    assert_eq!((eine, hindernisse.len()), (1, 0), "{hindernisse:?}");
    // Eine Gruppe ohne Ungleichung ist als Nachweis ein Hindernis wie ein Block ohne.
    let text = format!(
        "{GROESSEN}block Nur:\n    A = d^2\n\nquestion Q\n    known d = 1[mm]\n    find A\n    checks Nur\nend\n"
    );
    let gelesen = lies_modell_alles(&text);
    let frage = gelesen.modell.unwrap();
    let frage = frage.fragen().first().unwrap();
    assert!(!frage.hindernisse().is_empty());
}

#[test]
fn frage_schreiben_buendelt_die_gruppe_und_liest_sich_gleich() {
    let (m, _, _) = nachweise_der_frage("    checks Nachweise\n");
    let text = format!(
        "{GROESSEN}{NACHWEISE}\nquestion Q\n    known F = 1[kN], d = 10[mm]\n    find sig\n    checks Nachweise: Spannung, Nachweise: Flaeche\nend\n"
    );
    let abschnitt = text.get(text.find("question Q").unwrap()..).unwrap();
    let mut entwurf = Frageentwurf::aus_text(abschnitt).unwrap();
    entwurf.nachweise_buendeln(&m);
    assert_eq!(entwurf.nachweise, ["Nachweise"]);
    let neu = entwurf.text("\n");
    assert!(neu.contains("checks Nachweise\n"), "{neu}");
    // Ist nur eine gewählt, bleibt die einzelne Zeile.
    let mut eine = Frageentwurf::aus_text(abschnitt).unwrap();
    eine.nachweise = vec!["Nachweise: Spannung".to_owned()];
    eine.nachweise_buendeln(&m);
    assert_eq!(eine.nachweise, ["Nachweise: Spannung"]);
    // Gelesen geben beide Schreibweisen dieselben Nachweise.
    let gelesen = lies_modell_alles(&format!("{GROESSEN}{NACHWEISE}\n{neu}"));
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let kurz = gelesen.modell.unwrap();
    let a = kurz
        .fragen()
        .first()
        .unwrap()
        .stellung()
        .unwrap()
        .frage()
        .nachweise()
        .to_vec();
    let b = m
        .fragen()
        .first()
        .unwrap()
        .stellung()
        .unwrap()
        .frage()
        .nachweise()
        .to_vec();
    assert_eq!(a, b);
}

#[test]
fn anhang_gehoert_der_kopfzeile_und_nicht_den_zeilen() {
    let kopf = format!("{GROESSEN}block G:   @ 420, 300\n    A = pi*d^2/4\n    sig = F/A\n");
    let gelesen = lies_modell_alles(&kopf);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let m = gelesen.modell.unwrap();
    let g = m.gruppe_id("G").unwrap();
    let zeile = wirknetz_kern::textstelle::Element::Gruppe(g);
    let kopfzeile = m.stelle(zeile).unwrap().zeilen.erste;
    let anhang = gelesen.metadaten.an_zeile(kopfzeile).unwrap();
    assert_eq!(anhang.anhang.platz.map(|p| (p.x, p.y)), Some((420, 300)));
    // An einer Zeile des Blocks ist ein Anhang ein Fehler, den der Editor entfernen kann.
    let zeile = format!("{GROESSEN}block G:\n    A = pi*d^2/4   @ 10, 10\n    sig = F/A\n");
    let f = lies_modell_alles(&zeile).fehler;
    assert!(matches!(
        f.first().map(|f| &f.ursache),
        Some(LeseUrsache::AnhangOhneKnoten { .. })
    ));
}

#[test]
fn frage_mit_mehrzeiligem_zusatzblock_kommt_als_entwurf_zeichengleich_zurueck() {
    let abschnitt = "question Q\n    known  F = 1[kN]\n    find   sig\n    checks Spannung\n    block  Extra:\n        A = pi*d^2/4\n        Spannung: sig = F/A\nend\n";
    let entwurf = Frageentwurf::aus_text(abschnitt).unwrap();
    assert_eq!(
        entwurf.zusatzbloecke,
        ["Extra:\nA = pi*d^2/4\nSpannung: sig = F/A"]
    );
    assert_eq!(entwurf.text("\n"), abschnitt);
}

fn gruppenhinweise(blocke: &str) -> Vec<wirknetz_kern::Hinweisursache> {
    lies_modell_alles(&format!("{GROESSEN}{blocke}"))
        .hinweise
        .into_iter()
        .map(|h| h.ursache)
        .filter(|u| matches!(u, wirknetz_kern::Hinweisursache::GruppeUeberbestimmt { .. }))
        .collect()
}

#[test]
fn ueberbestimmte_gruppe_gibt_den_hinweis_und_eine_heile_keinen() {
    // Drei Gleichungen, drei Größen (A, d, sig): kein Hinweis; die Ungleichung zählt nicht.
    let heil = "block G:\n    A = pi*d^2/4\n    sig = F/A\n    sig <= sig_zul\n";
    assert!(gruppenhinweise(heil).is_empty());
    // Zwei Gleichungen in nur einer Größe.
    let zu_viel = "block G:\n    A = 2\n    A = 3\n";
    let h = gruppenhinweise(zu_viel);
    assert!(
        matches!(
            h.as_slice(),
            [wirknetz_kern::Hinweisursache::GruppeUeberbestimmt {
                gleichungen: 2,
                groessen: 1,
                ..
            }]
        ),
        "{h:?}"
    );
}

#[test]
fn randbedingungen_eines_verlaufs_sind_nicht_ueberbestimmt() {
    let text = "domain x [m] 0..L\nquantity L [m] 0..\nquantity w(x) [m]\nblock Rand:\n    w(0) = 0\n    w(L) = 0\n    der(w)(0) = 0\n";
    let gelesen = lies_modell_alles(text);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    assert!(
        !gelesen.hinweise.iter().any(|h| matches!(
            h.ursache,
            wirknetz_kern::Hinweisursache::GruppeUeberbestimmt { .. }
        )),
        "{:?}",
        gelesen.hinweise
    );
}

#[test]
fn balken_liest_ohne_gruppenhinweise() {
    let gelesen = lies_modell_alles(BALKEN);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    assert!(
        !gelesen.hinweise.iter().any(|h| matches!(
            h.ursache,
            wirknetz_kern::Hinweisursache::GruppeUeberbestimmt { .. }
        )),
        "{:?}",
        gelesen.hinweise
    );
}

/// Die Nachweise der ersten gespeicherten Frage; der Text muss ohne Fehler lesen.
fn nachweise_aus(text: &str) -> Vec<wirknetz_kern::Blockkennung> {
    let gelesen = lies_modell_alles(text);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let m = gelesen.modell.unwrap();
    let frage = m
        .fragen()
        .first()
        .unwrap()
        .stellung()
        .unwrap()
        .frage()
        .clone();
    assert!(!frage.nachweise().is_empty());
    frage.nachweise().to_vec()
}

#[test]
fn zeilen_ohne_namen_gelten_ohne_leerraum_und_ueberstehen_das_formatieren() {
    let kopf = "quantity sig [MPa]\nquantity sig_zul [MPa]\nblock N:\n    sig<=sig_zul\n    sig_zul = 200[MPa]\n";
    for schreibweise in ["sig <= sig_zul", "sig<=sig_zul", "sig  <=sig_zul"] {
        let text = format!(
            "{kopf}question Q\n    known sig_zul = 200[MPa]\n    find sig\n    checks N: {schreibweise}\nend\n"
        );
        let vorher = nachweise_aus(&text);
        let formatiert = Quelltext::lies(&text).formatiert().text;
        assert_eq!(nachweise_aus(&formatiert), vorher, "{formatiert}");
    }
}
