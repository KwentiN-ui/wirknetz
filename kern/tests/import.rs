//! Gezielter Import: `import "datei.wn": A, B` holt Bausteine auch aus ganzen Modellen.

use std::collections::{BTreeMap, HashMap};

use wirknetz_kern::korrektur::Korrektur;
use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::textstelle::Textort;
use wirknetz_kern::umbenennen::benenne_um;
use wirknetz_kern::verzeichnis::{Auskunft, Verzeichnis};
use wirknetz_kern::vorschlag::Vorschlagsort;
use wirknetz_kern::{Gelesen, LeseUrsache, NutzeFehler, lies_modell_alles_mit};

/// Ein ganzes Modell mit Größen, Blöcken, Punkt und Frage, dazu drei Bausteine: `Stufe`
/// braucht `Welle`, `Lager` braucht keinen. `Fehlerhaft` hat einen Fehler, den niemand
/// liest, solange ihn keiner importiert.
const GETRIEBE: &str = "\
component Welle
    port d [m] 0.. \"Durchmesser\"
    port M [N*m] 0.. \"Moment\"
    quantity tau [Pa] 0.. \"Spannung\"
    block Torsion: tau = 16*M/(3.14159*d^3)
end

component Stufe
    port M_an [N*m] 0.. \"Moment an\"
    port M_ab [N*m] 0.. \"Moment ab\"
    quantity i [1] 0.. \"Übersetzung\"
    part w: Welle (M = M_an)
    block Moment: M_ab = i*M_an
end

component Lager
    port F [N] 0.. \"Kraft\"
end

component Fehlerhaft
    block B: x = gibtsnicht
end

quantity M0 [N*m] 0.. \"Antrieb\"
quantity M1 [N*m] 0.. \"Abtrieb\"
part s: Stufe (M_an = M0, M_ab = M1)
block kaputt: M0 = unbekannt

point P: M0 = 10[N*m], s.i = 3, s.w.d = 0.02[m]

question Q \"Abtrieb\"
    known M0 = 10[N*m], s.i = 3, s.w.d = 0.02[m]
    find M1
end
";

fn dateien(haupt: &str) -> BTreeMap<String, String> {
    BTreeMap::from([
        ("haupt.wn".to_owned(), haupt.to_owned()),
        ("getriebe.wn".to_owned(), GETRIEBE.to_owned()),
    ])
}

fn lies(haupt: &str) -> Gelesen {
    let q: HashMap<String, String> = dateien(haupt).into_iter().collect();
    lies_modell_alles_mit(haupt, &q)
}

#[test]
fn baustein_aus_ganzem_modell() {
    let haupt = "import \"getriebe.wn\": Stufe\n\nquantity A [N*m] 0..\nquantity B [N*m] 0..\npart s1: Stufe (M_an = A, M_ab = B)\n";
    let gelesen = lies(haupt);
    // Der Rest von getriebe.wn (kaputter Block, Punkt, Frage, Fehlerhaft) zählt nicht.
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let modell = gelesen.modell.unwrap();
    // Stufe und, weil sie es braucht, Welle; Lager und Fehlerhaft nicht.
    let mut namen: Vec<&str> = modell.bausteine().iter().map(|(_, b)| b.name()).collect();
    namen.sort_unstable();
    assert_eq!(namen, ["Stufe", "Welle"]);
    let sichtbar = |n: &str| {
        modell
            .bausteine()
            .iter()
            .find(|(_, b)| b.name() == n)
            .unwrap()
            .1
            .sichtbar()
    };
    assert!(sichtbar("Stufe"));
    // Welle ist nur über Stufe dabei: Die gelesene Datei sieht sie nicht.
    assert!(!sichtbar("Welle"));
    assert!(modell.groesse_id("s1.w.tau").is_some());
    assert!(modell.groesse_id("M0").is_none());
    assert!(modell.punkt("P").is_none());

    // Ohne Import ist Welle unbekannt.
    let gelesen = lies(&format!("{haupt}part w: Welle\n"));
    assert!(matches!(
        &gelesen.fehler[0].ursache,
        LeseUrsache::Baustein(wirknetz_kern::BausteinFehler::UnbekannterBaustein { name }) if name == "Welle"
    ));
    // Mit Import zwei Namen in einer Zeile.
    let gelesen = lies(&format!(
        "{}part w: Welle\n",
        haupt.replacen(": Stufe", ": Stufe, Welle", 1)
    ));
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
}

#[test]
fn eigener_baustein_gleichen_namens_wie_ein_nicht_importierter() {
    // getriebe.wn hat ein Lager; die gelesene Datei hat ihr eigenes und holt nur Stufe.
    let haupt =
        "import \"getriebe.wn\": Stufe\ncomponent Lager\n    port G [N] 0..\nend\npart l: Lager\n";
    let gelesen = lies(haupt);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    assert!(gelesen.modell.unwrap().groesse_id("l.G").is_some());
    // Holt sie Lager auch, ist es zweimal da.
    let gelesen = lies(&haupt.replacen(": Stufe", ": Stufe, Lager", 1));
    assert!(matches!(
        gelesen.fehler[0].ursache,
        LeseUrsache::Nutze(NutzeFehler::BausteinInZweiDateien { .. })
    ));
}

#[test]
fn unbekannter_name_mit_korrektur() {
    let haupt = "import \"getriebe.wn\": Stufe, Lagr\n";
    let gelesen = lies(haupt);
    assert_eq!(gelesen.fehler.len(), 1, "{:?}", gelesen.fehler);
    let fehler = &gelesen.fehler[0];
    assert_eq!(
        fehler.ursache,
        LeseUrsache::Nutze(NutzeFehler::UnbekannterBaustein {
            name: "Lagr".into(),
            pfad: "getriebe.wn".into()
        })
    );
    assert_eq!((fehler.stelle.zeile, fehler.stelle.spalte), (1, 30));
    let alle = dateien(haupt);
    let v = Verzeichnis::neu("haupt.wn", haupt, &alle);
    let korrekturen = v.korrekturen(fehler, &alle);
    assert!(
        korrekturen
            .iter()
            .any(|k| matches!(k, Korrektur::Ersetze { text, .. } if text == "Lager")),
        "{korrekturen:?}"
    );
}

#[test]
fn ohne_namen() {
    let haupt = "import \"getriebe.wn\"\n";
    let gelesen = lies(haupt);
    let fehler = &gelesen.fehler[0];
    assert!(matches!(
        fehler.ursache,
        LeseUrsache::Nutze(NutzeFehler::NamenFehlen { .. })
    ));
    let alle = dateien(haupt);
    let v = Verzeichnis::neu("haupt.wn", haupt, &alle);
    let texte: Vec<String> = v
        .korrekturen(fehler, &alle)
        .into_iter()
        .filter_map(|k| match k {
            Korrektur::Ersetze { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(texte, [": *", ": Welle", ": Stufe", ": Lager"]);
}

#[test]
fn vervollstaendigung_auskunft_und_umbenennen() {
    let haupt = "import \"getriebe.wn\": Stufe, \npart s1: Stufe\n";
    let alle = dateien(haupt);
    let v = Verzeichnis::neu("haupt.wn", haupt, &alle);
    let vorschlaege = v.vorschlaege(
        Textort {
            zeile: 1,
            spalte: 30,
        },
        &alle,
    );
    assert_eq!(vorschlaege.ort, Vorschlagsort::Bausteine);
    let namen: Vec<&str> = vorschlaege.liste.iter().map(|k| k.text.as_str()).collect();
    assert_eq!(namen, ["Welle", "Lager", "Fehlerhaft"]);

    // Der Name in der Zeile import meint den Baustein in getriebe.wn (hier ohne Fehler,
    // sonst verhindert die Datei das Umbenennen).
    let haupt = "import \"getriebe.wn\": Stufe\npart s1: Stufe\n";
    let mut alle = dateien(haupt);
    let sauber = GETRIEBE
        .replace(
            "component Fehlerhaft\n    block B: x = gibtsnicht\nend\n",
            "",
        )
        .replace("block kaputt: M0 = unbekannt\n", "");
    alle.insert("getriebe.wn".into(), sauber);
    let v = Verzeichnis::neu("haupt.wn", haupt, &alle);
    let Auskunft::Name(n) = v.auskunft(Textort {
        zeile: 1,
        spalte: 25,
    }) else {
        panic!("kein Name");
    };
    assert_eq!(n.verwendungen.len(), 2, "{:?}", n.verwendungen);

    // Umbenennen in getriebe.wn ändert die Zeile import und das Teil.
    let umbenannt = benenne_um(&alle, &n.ziel, "Gang").unwrap();
    let neu: BTreeMap<&str, &str> = umbenannt
        .dateien
        .iter()
        .map(|d| (d.pfad.as_str(), d.text.as_str()))
        .collect();
    assert_eq!(
        neu["haupt.wn"],
        "import \"getriebe.wn\": Gang\npart s1: Gang\n"
    );
    assert!(neu["getriebe.wn"].contains("component Gang"));
    assert!(neu["getriebe.wn"].contains("part s: Gang (M_an"));
}

#[test]
fn einsetzen_ergaenzt_die_zeile() {
    use wirknetz_kern::entwurf::Entwurf;
    let haupt = "# Kopf\n\nimport \"getriebe.wn\": Stufe\n\nquantity x [1] 0..\n";
    let alle = dateien(haupt);
    let mut q = Quelltext::lies_in("haupt.wn", haupt, &alle);
    let teil = |name: &str, baustein: &str| Entwurf::Teil {
        name: name.into(),
        baustein: baustein.into(),
        uebergaben: Vec::new(),
    };
    let e = q
        .fuege_teil_ein(None, &teil("l", "Lager"), "getriebe.wn", &alle)
        .unwrap();
    assert_eq!(e.nutze.as_deref(), Some("getriebe.wn"));
    assert!(
        q.schreibe()
            .starts_with("# Kopf\n\nimport \"getriebe.wn\": Stufe, Lager\n"),
        "{}",
        q.schreibe()
    );
    // Schon importiert: nichts dazu.
    let e = q
        .fuege_teil_ein(None, &teil("l2", "Lager"), "getriebe.wn", &alle)
        .unwrap();
    assert_eq!(e.nutze, None);
    assert!(q.modell().fehler.is_empty(), "{:?}", q.modell().fehler);
}

#[test]
fn kreis_ueber_modelle() {
    let q: HashMap<String, String> = [
        (
            "a.wn".to_owned(),
            "import \"b.wn\": B\ncomponent A\nend\n".to_owned(),
        ),
        (
            "b.wn".to_owned(),
            "import \"a.wn\": A\ncomponent B\nend\n".to_owned(),
        ),
    ]
    .into();
    let gelesen = lies_modell_alles_mit("import \"a.wn\": A\n", &q);
    assert!(
        gelesen
            .fehler
            .iter()
            .any(|f| matches!(f.ursache, LeseUrsache::Nutze(NutzeFehler::Kreis { .. }))),
        "{:?}",
        gelesen.fehler
    );
}

#[test]
fn weitergereicht_mit_namen() {
    // mitte.wn importiert Welle aus getriebe.wn; die gelesene Datei holt sie über mitte.wn.
    let q: HashMap<String, String> = [
        ("getriebe.wn".to_owned(), GETRIEBE.to_owned()),
        (
            "mitte.wn".to_owned(),
            "import \"getriebe.wn\": Welle\nquantity z [1] 0..\n".to_owned(),
        ),
    ]
    .into();
    let gelesen = lies_modell_alles_mit("import \"mitte.wn\": Welle\npart w: Welle\n", &q);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    // `*` holt nur die eigenen Bausteine von mitte.wn: keine.
    let gelesen = lies_modell_alles_mit("import \"mitte.wn\": *\npart w: Welle\n", &q);
    assert!(!gelesen.fehler.is_empty());
}

#[test]
fn alias_neben_eigenem_baustein_gleichen_namens() {
    // Die gelesene Datei hat ihr eigenes Lager und holt das aus getriebe.wn als GLager.
    let haupt = "import \"getriebe.wn\": Lager as GLager\ncomponent Lager\n    port G [N] 0.. \"eigen\"\nend\npart l: Lager\npart g: GLager\n";
    let gelesen = lies(haupt);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let modell = gelesen.modell.unwrap();
    assert!(modell.groesse_id("l.G").is_some());
    assert!(modell.groesse_id("g.F").is_some());
    let mut namen: Vec<&str> = modell.bausteine().iter().map(|(_, b)| b.name()).collect();
    namen.sort_unstable();
    assert_eq!(namen, ["GLager", "Lager"]);
    // Unter dem eigenen Namen kennt die Datei nur ihr eigenes Lager.
    let gelesen = lies("import \"getriebe.wn\": Lager as GLager\npart g: Lager\n");
    assert!(!gelesen.fehler.is_empty());

    // Auskunft und Umbenennen: Der Alias ist ein Name der gelesenen Datei.
    let haupt = "import \"getriebe.wn\": Lager as GLager\npart g: GLager\n";
    let mut alle = dateien(haupt);
    let sauber = GETRIEBE
        .replace(
            "component Fehlerhaft\n    block B: x = gibtsnicht\nend\n",
            "",
        )
        .replace("block kaputt: M0 = unbekannt\n", "");
    alle.insert("getriebe.wn".into(), sauber);
    let v = Verzeichnis::neu("haupt.wn", haupt, &alle);
    let Auskunft::Name(n) = v.auskunft(Textort {
        zeile: 2,
        spalte: 10,
    }) else {
        panic!("kein Name");
    };
    // Der Alias in der Zeile import ist seine Stelle, das Teil seine Verwendung.
    assert_eq!(n.verwendungen.len(), 1, "{:?}", n.verwendungen);
    let umbenannt = benenne_um(&alle, &n.ziel, "Lagerung").unwrap();
    let neu: BTreeMap<&str, &str> = umbenannt
        .dateien
        .iter()
        .map(|d| (d.pfad.as_str(), d.text.as_str()))
        .collect();
    assert_eq!(
        neu["haupt.wn"],
        "import \"getriebe.wn\": Lager as Lagerung\npart g: Lagerung\n"
    );
    assert!(!neu.contains_key("getriebe.wn") || neu["getriebe.wn"].contains("component Lager\n"));

    // Vervollständigung hinter `part x:` nennt den Alias, nicht den Namen dort.
    let haupt = "import \"getriebe.wn\": Lager as GLager\npart g: \n";
    let v = Verzeichnis::neu("haupt.wn", haupt, &alle);
    let vorschlaege = v.vorschlaege(
        Textort {
            zeile: 2,
            spalte: 9,
        },
        &alle,
    );
    let namen: Vec<&str> = vorschlaege.liste.iter().map(|k| k.text.as_str()).collect();
    assert_eq!(namen, ["GLager"]);
}

#[test]
fn alias_fehler() {
    // Zwei Bausteine unter einem Namen.
    let gelesen = lies("import \"getriebe.wn\": Lager as L, Welle as L\n");
    assert!(
        gelesen
            .fehler
            .iter()
            .any(|f| matches!(&f.ursache, LeseUrsache::Nutze(NutzeFehler::NameDoppelt { name }) if name == "L")),
        "{:?}",
        gelesen.fehler
    );
    // Kein Name hinter `as`.
    let gelesen = lies("import \"getriebe.wn\": Lager as\n");
    assert!(matches!(
        gelesen.fehler[0].ursache,
        LeseUrsache::Nutze(NutzeFehler::UngueltigerName { .. })
    ));
}

#[test]
fn standardbibliothek_pfade() {
    use wirknetz_kern::entwurf::Entwurf;
    let q: HashMap<String, String> = [
        (
            "@std/werkstoffe/stahl.wn".to_owned(),
            "component Stahl\n    port E [GPa] 0.. \"E-Modul\"\nend\n".to_owned(),
        ),
        (
            "@std/maschinenelemente/welle.wn".to_owned(),
            "import \"../werkstoffe/stahl.wn\": Stahl\ncomponent Welle\n    port d [mm] 0.. \"d\"\n    part w: Stahl\nend\n".to_owned(),
        ),
    ]
    .into();
    // Aus einem Unterordner: `@std/` gilt nicht relativ.
    let haupt = "import \"@std/maschinenelemente/welle.wn\": Welle\npart w: Welle\n";
    let gelesen = wirknetz_kern::lies_modell_alles_mit(haupt, &q);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    assert!(
        gelesen
            .dateien
            .iter()
            .any(|d| d == "@std/werkstoffe/stahl.wn")
    );
    let v = Verzeichnis::neu("modelle/haupt.wn", haupt, &q);
    assert!(
        v.dateien()
            .iter()
            .any(|d| d == "@std/maschinenelemente/welle.wn")
    );

    // `..` aus @std heraus und @std mitten im Pfad.
    for falsch in [
        "import \"@std/../x.wn\": X\n",
        "import \"a/@std/x.wn\": X\n",
        "import \"@1x/x.wn\": X\n",
    ] {
        let gelesen = wirknetz_kern::lies_modell_alles_mit(falsch, &q);
        assert!(
            matches!(
                gelesen.fehler[0].ursache,
                LeseUrsache::Nutze(NutzeFehler::Bibliothekspfad { .. })
            ),
            "{falsch}: {:?}",
            gelesen.fehler
        );
    }

    // Unbekannte Datei: Korrektur auf die nächste bekannte.
    let haupt = "import \"@std/werkstoffe/stal.wn\": Stahl\n";
    let gelesen = wirknetz_kern::lies_modell_alles_mit(haupt, &q);
    let v = Verzeichnis::neu("modelle/haupt.wn", haupt, &q);
    let korrekturen = v.korrekturen(&gelesen.fehler[0], &q);
    assert!(
        korrekturen.iter().any(
            |k| matches!(k, Korrektur::Ersetze { text, .. } if text == "@std/werkstoffe/stahl.wn")
        ),
        "{korrekturen:?}"
    );

    // Einsetzen schreibt den @std-Pfad, wie er ist.
    let mut quelltext = Quelltext::lies_in("modelle/haupt.wn", "quantity x [1] 0..\n", &q);
    let e = quelltext
        .fuege_teil_ein(
            None,
            &Entwurf::Teil {
                name: "s".into(),
                baustein: "Stahl".into(),
                uebergaben: Vec::new(),
            },
            "@std/werkstoffe/stahl.wn",
            &q,
        )
        .unwrap();
    assert_eq!(e.nutze.as_deref(), Some("@std/werkstoffe/stahl.wn"));
    assert!(
        quelltext
            .schreibe()
            .contains("import \"@std/werkstoffe/stahl.wn\": Stahl"),
        "{}",
        quelltext.schreibe()
    );
}

/// Eine Bibliothek, die das Projekt nicht nennt (S3): Die Meldung sagt, wie man sie in
/// `wirknetz.toml` einträgt, und die Korrektur bietet dieselbe Datei in einer bekannten.
#[test]
fn unbekannte_bibliothek_nennt_die_bekannten() {
    let haupt = "import \"@foo/v.wn\": V\n";
    let dateien = BTreeMap::from([
        ("haupt.wn".to_owned(), haupt.to_owned()),
        ("@std/x.wn".to_owned(), String::new()),
        (
            "@werk/v.wn".to_owned(),
            "component V\n    port a [m] 0.. \"a\"\nend\n".to_owned(),
        ),
    ]);
    let gelesen = wirknetz_kern::lies_modell_alles_in(haupt, "haupt.wn", &dateien);
    let [fehler] = gelesen.fehler.as_slice() else {
        panic!("{:?}", gelesen.fehler);
    };
    assert_eq!(
        fehler.ursache,
        LeseUrsache::Nutze(NutzeFehler::BibliothekUnbekannt {
            pfad: "@foo/v.wn".into(),
            bekannte: vec!["std".into(), "werk".into()],
        })
    );
    let v = Verzeichnis::neu("haupt.wn", haupt, &dateien);
    let texte: Vec<String> = v
        .korrekturen(fehler, &dateien)
        .into_iter()
        .filter_map(|k| match k {
            Korrektur::Ersetze { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(texte, ["@werk/v.wn"]);
}
