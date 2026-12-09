//! M22 Teil 1: Teile im Bild verbinden, trennen und über Dateien einsetzen. Jeder Befehl
//! ändert nur seine Zeilen, und das Modell sagt, was wo hängt.
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    clippy::too_many_lines,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Instant;

use wirknetz_kern::bild::Bildort;
use wirknetz_kern::entwurf::Entwurf;
use wirknetz_kern::quelltext::{Aenderungsfehler, Quelltext, Teilgroesse};
use wirknetz_kern::{
    Art, Groesse, LeseUrsache, Modell, NutzeFehler, Uebergeben, lies_modell, lies_modell_alles,
};

const KETTE: &str = include_str!("../../modelle/getriebe_kette.wn");
const STUFE: &str = include_str!("../../pruefung/modelle/bibliothek/stufe.wn");
const MIT_NUTZE: &str = include_str!("../../pruefung/modelle/kette_mit_nutze.wn");
const STUFE_WN: &str = "bibliothek/stufe.wn";
/// Die Zeile des Teils `s2` der Kette ohne die schließende Klammer.
const S2: &str =
    "teil s2: Stufe (alpha = alpha, KA = KA, ZE = ZE, sigHzul = sigHzul, x_max = x_max, n = n2";

/// Die Zeilen, in denen sich zwei Texte unterscheiden (alt, neu); beide haben gleich viele.
fn unterschiede<'a>(alt: &'a str, neu: &'a str) -> Vec<(&'a str, &'a str)> {
    assert_eq!(alt.lines().count(), neu.lines().count());
    alt.split_inclusive('\n')
        .zip(neu.split_inclusive('\n'))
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

/// Woran die Größe `innen` des Teils `teil` hängt: Name der Größe der Ebene.
fn haengt_an(m: &Modell, teil: &str, innen: &str) -> Option<String> {
    let (id, knoten) = m.teile().iter().find(|(_, t)| t.name() == teil).unwrap();
    let netz = m.baustein(knoten.baustein_id()).unwrap().beschreibung();
    let innen = Uebergeben::Groesse(netz.groesse_id(innen).unwrap());
    let uebergaben = m.uebergaben();
    let paar = uebergaben.teil(id).iter().find(|u| u.innen == innen)?;
    match paar.aussen {
        Uebergeben::Groesse(g) => Some(m.name(g).unwrap().to_owned()),
        Uebergeben::Auswahl(_) => None,
    }
}

fn neue_groesse(q: &mut Quelltext, name: &str) {
    let groesse = Groesse::neu(name, "N*m").mit_beschreibung("Moment der Zwischenwelle");
    q.fuege_entwurf_ein(None, &Entwurf::Groesse(groesse), None)
        .unwrap();
}

#[test]
fn verbinden_umhaengen_trennen_an_der_kette() {
    let mut q = Quelltext::lies(KETTE);
    neue_groesse(&mut q, "T2");
    neue_groesse(&mut q, "T3");
    let basis = q.schreibe();

    // Mit einer neuen Größe verbinden: ein weiteres Paar in der Zeile des Teils.
    let verbunden = q.verbinde(None, "s2", "T", "T2").unwrap();
    assert_eq!(verbunden.vorher, None);
    let text = q.schreibe();
    assert_eq!(
        unterschiede(&basis, &text),
        [(&*format!("{S2})\n"), &*format!("{S2}, T = T2)\n"))]
    );
    let m = modell(&q);
    assert_eq!(haengt_an(&m, "s2", "T").as_deref(), Some("T2"));
    assert_eq!(m.groesse_id("s2.T"), m.groesse_id("T2"));
    // Die Stelle der Übergabe ist das Paar im Text.
    let (s2, _) = m.teile().iter().find(|(_, t)| t.name() == "s2").unwrap();
    let uebergaben = m.uebergaben();
    let stelle = uebergaben.teil(s2).last().unwrap().stelle.unwrap();
    let zeile = text.lines().nth(stelle.zeile - 1).unwrap();
    let paar: String = zeile
        .chars()
        .skip(stelle.spalte - 1)
        .take(stelle.laenge)
        .collect();
    assert_eq!(paar, "T = T2");
    // Je Größe der Ebene, was an ihr hängt.
    let anhang = uebergaben.groesse(m.groesse_id("alpha").unwrap());
    assert_eq!(anhang.len(), 2);
    assert_eq!(uebergaben.groesse(m.groesse_id("T2").unwrap()).len(), 1);
    assert!(uebergaben.groesse(m.groesse_id("T3").unwrap()).is_empty());

    // Mit einer bestehenden Größe eines anderen Teils (Pfad) und umhängen.
    let verbunden = q.verbinde(None, "s2", "T", "T3").unwrap();
    assert_eq!(verbunden.vorher.as_deref(), Some("T2"));
    assert_eq!(
        unterschiede(&basis, &q.schreibe()),
        [(&*format!("{S2})\n"), &*format!("{S2}, T = T3)\n"))]
    );
    assert_eq!(haengt_an(&modell(&q), "s2", "T").as_deref(), Some("T3"));
    let verbunden = q.verbinde(None, "s2", "n", "s1.n").unwrap();
    assert_eq!(verbunden.vorher.as_deref(), Some("n2"));
    assert!(q.schreibe().contains("x_max = x_max, n = s1.n, T = T3)\n"));
    assert_eq!(haengt_an(&modell(&q), "s2", "n").as_deref(), Some("s1.n"));
    q.verbinde(None, "s2", "n", "n2").unwrap();

    // Trennen: das Paar geht, T3 bleibt ohne Verwendung stehen; n2 nennt noch ein Block.
    let getrennt = q.trenne(None, "s2", "T").unwrap();
    assert_eq!(getrennt.aussen, "T3");
    assert!(getrennt.ohne_verwendung);
    assert_eq!(q.schreibe(), basis);
    let getrennt = q.trenne(None, "s2", "n").unwrap();
    assert_eq!(getrennt.aussen, "n2");
    assert!(!getrennt.ohne_verwendung);
    assert_eq!(haengt_an(&modell(&q), "s2", "n"), None);

    // Mit der letzten Übergabe gehen die Klammern; die erste kommt mit ihnen wieder.
    for innen in ["alpha", "KA", "ZE", "sigHzul"] {
        assert!(!q.trenne(None, "s1", innen).unwrap().ohne_verwendung);
    }
    let vorher = q.schreibe();
    q.trenne(None, "s1", "x_max").unwrap();
    assert_eq!(
        unterschiede(&vorher, &q.schreibe()),
        [("teil s1: Stufe (x_max = x_max)\n", "teil s1: Stufe\n")]
    );
    modell(&q);
    q.verbinde(None, "s1", "x_max", "x_max").unwrap();
    assert_eq!(q.schreibe(), vorher);
}

#[test]
fn zwei_teile_verbinden() {
    // Ohne bestehende Größe: eine neue mit Einheit, Art und Beschreibung von innen.
    let mut q = Quelltext::lies(KETTE);
    let a = Teilgroesse {
        teil: "s1",
        groesse: "T",
    };
    let b = Teilgroesse {
        teil: "s2",
        groesse: "T",
    };
    let verbindung = q.verbinde_teile(None, a, b, None).unwrap();
    assert_eq!(verbindung.groesse, "T");
    assert_eq!(verbindung.ersetzt, None);
    let platz = verbindung.angelegt.unwrap();
    assert_eq!(
        q.stueck(platz).unwrap().text(),
        "groesse T        [N*m]           abzudecken  \"Drehmoment am Ritzel\"\n"
    );
    let text = q.schreibe();
    assert!(text.contains("teil s1: Stufe (alpha = alpha, KA = KA, ZE = ZE, sigHzul = sigHzul, x_max = x_max, T = T)\n"));
    assert!(text.contains("x_max = x_max, n = n2, T = T)\n"));
    assert!(!text.contains("bild"));
    assert_eq!(text.lines().count(), KETTE.lines().count() + 1);
    let m = modell(&q);
    assert_eq!(m.groesse_id("s1.T"), m.groesse_id("s2.T"));
    let t = m.groesse(m.groesse_id("T").unwrap()).unwrap();
    assert_eq!(
        (t.einheit(), t.art(), t.beschreibung()),
        ("N*m", Some(Art::Abzudecken), Some("Drehmoment am Ritzel"))
    );
    assert_eq!(m.uebergaben().groesse(m.groesse_id("T").unwrap()).len(), 2);

    // Mit Ort: die Lagezeile der neuen Größe dazu.
    let ort = Bildort { x: 250, y: 90 };
    let u = |teil| Teilgroesse { teil, groesse: "u" };
    let verbindung = q.verbinde_teile(None, u("s1"), u("s2"), Some(ort)).unwrap();
    assert_eq!(verbindung.groesse, "u");
    assert!(
        q.schreibe()
            .ends_with("\nbild\n    groesse u: 250, 90\nende\n")
    );
    let alpha = |teil| Teilgroesse {
        teil,
        groesse: "alpha",
    };
    // Beide hängen schon an derselben Größe: nichts ändert sich.
    let vorher = q.clone();
    let verbindung = q
        .verbinde_teile(None, alpha("s1"), alpha("s2"), Some(ort))
        .unwrap();
    assert_eq!(
        (verbindung.groesse.as_str(), verbindung.angelegt),
        ("alpha", None)
    );
    assert_eq!(q, vorher);

    // Eine hängt schon: die andere hängt dazu, in beiden Richtungen.
    let n = |teil| Teilgroesse { teil, groesse: "n" };
    let mut q = Quelltext::lies(KETTE);
    let verbindung = q.verbinde_teile(None, n("s1"), n("s2"), Some(ort)).unwrap();
    assert_eq!(
        (verbindung.groesse.as_str(), verbindung.angelegt),
        ("n2", None)
    );
    assert_eq!(
        unterschiede(KETTE, &q.schreibe()).len(),
        1,
        "nur die Zeile von s1"
    );
    assert!(q.schreibe().contains("teil s1: Stufe (alpha = alpha, KA = KA, ZE = ZE, sigHzul = sigHzul, x_max = x_max, n = n2)\n"));
    let mut q = Quelltext::lies(KETTE);
    q.verbinde_teile(None, n("s2"), n("s1"), None).unwrap();
    assert!(q.schreibe().contains("x_max = x_max, n = n2)\nteil s2"));

    // Beide hängen an verschiedenen Größen: die zweite kommt zur Größe der ersten.
    let mut q = Quelltext::lies(KETTE);
    neue_groesse(&mut q, "T2");
    neue_groesse(&mut q, "T3");
    q.verbinde(None, "s1", "T", "T2").unwrap();
    q.verbinde(None, "s2", "T", "T3").unwrap();
    let t = |teil| Teilgroesse { teil, groesse: "T" };
    let verbindung = q.verbinde_teile(None, t("s1"), t("s2"), None).unwrap();
    assert_eq!(verbindung.groesse, "T2");
    assert_eq!(verbindung.ersetzt.as_deref(), Some("T3"));
    let m = modell(&q);
    assert_eq!(haengt_an(&m, "s2", "T").as_deref(), Some("T2"));
}

#[test]
fn teile_in_einem_baustein_und_zeilenenden() {
    // Eine Ebene im Baustein, mit \r\n und Kommentar hinter der Zeile.
    let text = "baustein Rad\r\n    groesse d [m] \"Durchmesser\"\r\nende\r\n\r\nbaustein Paar\r\n    teil r1: Rad   # Ritzel\r\n    teil r2: Rad\r\nende\r\n\r\nteil p: Paar\r\n";
    let mut q = Quelltext::lies(text);
    let d = |teil| Teilgroesse { teil, groesse: "d" };
    let verbindung = q
        .verbinde_teile(Some("Paar"), d("r1"), d("r2"), None)
        .unwrap();
    assert_eq!(verbindung.groesse, "d");
    assert_eq!(
        q.schreibe(),
        "baustein Rad\r\n    groesse d [m] \"Durchmesser\"\r\nende\r\n\r\nbaustein Paar\r\n    teil r1: Rad (d = d)   # Ritzel\r\n    teil r2: Rad (d = d)\r\n    groesse d  [m]  \"Durchmesser\"\r\nende\r\n\r\nteil p: Paar\r\n"
    );
    let m = modell(&q);
    assert_eq!(m.groesse_id("p.r1.d"), m.groesse_id("p.d"));
    let paar = m.baustein_id("Paar").unwrap();
    let innen = m.uebergaben_im_baustein(paar).unwrap();
    let netz = m.baustein(paar).unwrap().beschreibung();
    assert_eq!(innen.groesse(netz.groesse_id("d").unwrap()).len(), 2);
    let getrennt = q.trenne(Some("Paar"), "r1", "d").unwrap();
    assert!(!getrennt.ohne_verwendung, "r2 hängt noch daran");
    let getrennt = q.trenne(Some("Paar"), "r2", "d").unwrap();
    assert!(getrennt.ohne_verwendung);
    assert!(
        q.schreibe()
            .contains("    teil r1: Rad   # Ritzel\r\n    teil r2: Rad\r\n")
    );
}

#[test]
fn ablehnungen_lassen_den_text_unveraendert() {
    let bibliothek: BTreeMap<String, String> =
        [("bibliothek/stufe.wn".to_owned(), STUFE.to_owned())].into();
    let mut q = Quelltext::lies_mit(MIT_NUTZE, &bibliothek);
    let vorher = q.clone();
    let unbekannt = |name: &str| Aenderungsfehler::UnbekannterName {
        name: name.to_owned(),
    };
    // Eine Ebene in einer genutzten Datei.
    assert_eq!(
        q.verbinde(Some("Stufe"), "x", "T", "T"),
        Err(Aenderungsfehler::InAndererDatei {
            name: "Stufe".into(),
            datei: "bibliothek/stufe.wn".into()
        })
    );
    assert!(matches!(
        q.trenne(Some("Stufe"), "x", "T"),
        Err(Aenderungsfehler::InAndererDatei { .. })
    ));
    assert_eq!(
        q.verbinde(Some("Gibtsnicht"), "x", "T", "T"),
        Err(Aenderungsfehler::UnbekannterBaustein {
            name: "Gibtsnicht".into()
        })
    );
    // Teil, Größe innen (im Baustein der genutzten Datei), Größe außen.
    assert_eq!(q.verbinde(None, "s3", "T", "n2"), Err(unbekannt("s3")));
    assert_eq!(q.verbinde(None, "s2", "Tx", "n2"), Err(unbekannt("Tx")));
    assert_eq!(q.verbinde(None, "s2", "T", "nx"), Err(unbekannt("nx")));
    assert_eq!(
        q.verbinde(None, "s2", "T", "s1.nx"),
        Err(unbekannt("s1.nx"))
    );
    assert_eq!(q.verbinde(None, "s2", "T", "s1"), Err(unbekannt("s1")));
    assert_eq!(
        q.trenne(None, "s2", "T"),
        Err(Aenderungsfehler::KeineUebergabe {
            teil: "s2".into(),
            name: "T".into()
        })
    );
    let t = |teil| Teilgroesse { teil, groesse: "T" };
    assert_eq!(
        q.verbinde_teile(None, t("s1"), t("s9"), None),
        Err(unbekannt("s9"))
    );
    assert_eq!(q, vorher);
    // Innen liegt in der genutzten Datei: Verbinden geht, auch über sie hinweg.
    q.verbinde(None, "s2", "T", "s1.T").unwrap();
    assert!(q.modell().fehler.is_empty());

    // Verschiedene Einheiten: an einer Größe der Ebene, über einen Pfad, zwischen zwei
    // Teilen mit und ohne bestehende Größe.
    let ungleich = |innen: &str, aussen: &str, e: [&str; 2]| Aenderungsfehler::EinheitUngleich {
        innen: innen.to_owned(),
        aussen: aussen.to_owned(),
        einheiten: Box::new(e.map(str::to_owned)),
    };
    let vorher = q.clone();
    assert_eq!(
        q.verbinde(None, "s2", "T", "n2"),
        Err(ungleich("T", "n2", ["N*m", "1/s"]))
    );
    assert_eq!(
        q.verbinde(None, "s2", "T", "s1.u"),
        Err(ungleich("T", "s1.u", ["N*m", "1"]))
    );
    let an = |teil, groesse| Teilgroesse { teil, groesse };
    assert_eq!(
        q.verbinde_teile(None, an("s1", "T"), an("s2", "u"), None),
        Err(ungleich("T", "u", ["N*m", "1"]))
    );
    assert_eq!(
        q.verbinde_teile(None, an("s2", "n"), an("s1", "T"), None),
        Err(ungleich("T", "n2", ["N*m", "1/s"]))
    );
    assert_eq!(q, vorher);

    // Größe gegen Auswahl; eine unlesbare Zeile.
    let text = "baustein B\n    groesse x [1]\n    auswahl w: a, b\nende\ngroesse y [1]\nauswahl v: a, b\nteil t: B\nteil u: B\nteil kaputt: B (x\n";
    let mut q = Quelltext::lies(text);
    assert_eq!(
        q.verbinde(None, "t", "x", "v"),
        Err(Aenderungsfehler::UngleicheArt {
            innen: "x".into(),
            aussen: "v".into()
        })
    );
    assert!(matches!(
        q.verbinde(None, "t", "w", "y"),
        Err(Aenderungsfehler::UngleicheArt { .. })
    ));
    let w = |teil| Teilgroesse { teil, groesse: "w" };
    assert_eq!(
        q.verbinde_teile(None, w("t"), w("u"), None),
        Err(Aenderungsfehler::NurGroessen { name: "w".into() })
    );
    assert_eq!(
        q.verbinde(None, "kaputt", "x", "y"),
        Err(Aenderungsfehler::TeilUnlesbar {
            name: "kaputt".into()
        })
    );
    assert_eq!(q.schreibe(), text);
    // Eine Auswahl an eine Auswahl, und zwei Teile über die bestehende.
    q.verbinde(None, "t", "w", "v").unwrap();
    let verbindung = q.verbinde_teile(None, w("t"), w("u"), None).unwrap();
    assert_eq!(verbindung.groesse, "v");
    assert!(
        q.schreibe()
            .contains("teil t: B (w = v)\nteil u: B (w = v)\n")
    );
}

fn dateien(liste: &[(&str, &str)]) -> BTreeMap<String, String> {
    liste
        .iter()
        .map(|(p, t)| ((*p).to_owned(), (*t).to_owned()))
        .collect()
}

fn teil(name: &str) -> Entwurf {
    Entwurf::Teil {
        name: name.to_owned(),
        baustein: "Stufe".to_owned(),
        uebergaben: Vec::new(),
    }
}

#[test]
fn teil_aus_anderer_datei_bringt_nutze_mit() {
    let ordner = dateien(&[
        ("bibliothek/stufe.wn", STUFE),
        ("bibliothek/kreis.wn", "nutze \"../projekte/neu.wn\"\n"),
    ]);

    // Datei ohne `nutze` und ohne Kopfkommentar: die Zeile an den Anfang.
    let alt = "groesse x [1]\n";
    let mut q = Quelltext::lies_in("modell.wn", alt, &ordner);
    let eingesetzt = q
        .fuege_teil_ein(None, &teil("s1"), None, STUFE_WN, &ordner)
        .unwrap();
    assert_eq!(eingesetzt.nutze.as_deref(), Some("bibliothek/stufe.wn"));
    assert_eq!(
        q.schreibe(),
        "nutze \"bibliothek/stufe.wn\"\n\ngroesse x [1]\nteil s1: Stufe\n"
    );
    assert_eq!(
        q.stueck(eingesetzt.platz).unwrap().text(),
        "teil s1: Stufe\n"
    );
    let m = modell_in(&q, "modell.wn", &ordner);
    assert!(m.groesse_id("s1.sigH1").is_some());
    // Das zweite Teil braucht keine Zeile mehr.
    let eingesetzt = q
        .fuege_teil_ein(None, &teil("s2"), None, STUFE_WN, &ordner)
        .unwrap();
    assert_eq!(eingesetzt.nutze, None);
    assert_eq!(q.schreibe().matches("nutze").count(), 1);

    // Aus einem Unterordner, hinter den Kopfkommentar.
    let alt = "# Ein Versuch.\n# Zweite Zeile.\n\ngroesse x [1]\n";
    let mut q = Quelltext::lies_in("projekte/neu.wn", alt, &ordner);
    let eingesetzt = q
        .fuege_teil_ein(None, &teil("s1"), None, STUFE_WN, &ordner)
        .unwrap();
    assert_eq!(eingesetzt.nutze.as_deref(), Some("../bibliothek/stufe.wn"));
    assert_eq!(
        q.schreibe(),
        "# Ein Versuch.\n# Zweite Zeile.\n\nnutze \"../bibliothek/stufe.wn\"\n\ngroesse x [1]\nteil s1: Stufe\n"
    );
    modell_in(&q, "projekte/neu.wn", &ordner);

    // Ein Kommentar direkt über dem ersten Element gehört zu ihm, nicht an den Kopf.
    let mut q = Quelltext::lies_in("a.wn", "# zu x\r\ngroesse x [1]\r\n", &ordner);
    q.fuege_teil_ein(None, &teil("s1"), None, STUFE_WN, &ordner)
        .unwrap();
    assert_eq!(
        q.schreibe(),
        "nutze \"bibliothek/stufe.wn\"\r\n\r\n# zu x\r\ngroesse x [1]\r\nteil s1: Stufe\r\n"
    );

    // Hinter die übrigen `nutze`-Zeilen.
    let alt = "# Kopf\n\nnutze \"bibliothek/kreis2.wn\"\n\ngroesse x [1]\n";
    let mut ordner2 = ordner.clone();
    ordner2.insert(
        "bibliothek/kreis2.wn".into(),
        "baustein Leer\nende\n".into(),
    );
    let mut q = Quelltext::lies_in("modell.wn", alt, &ordner2);
    q.fuege_teil_ein(None, &teil("s1"), None, STUFE_WN, &ordner2)
        .unwrap();
    assert_eq!(
        q.schreibe(),
        "# Kopf\n\nnutze \"bibliothek/kreis2.wn\"\nnutze \"bibliothek/stufe.wn\"\n\ngroesse x [1]\nteil s1: Stufe\n"
    );

    // Der Baustein liegt in der Datei selbst: wie `fuege_entwurf_ein`.
    let mut q = Quelltext::lies_in("kette.wn", KETTE, &ordner);
    let eingesetzt = q
        .fuege_teil_ein(None, &teil("s3"), None, "kette.wn", &ordner)
        .unwrap();
    assert_eq!(eingesetzt.nutze, None);
    assert_eq!(q.schreibe().lines().count(), KETTE.lines().count() + 1);

    // Abgelehnt, nichts geändert: Kreis, fehlende Datei, unbekannter Baustein.
    let mut q = Quelltext::lies_in("projekte/neu.wn", "groesse x [1]\n", &ordner);
    let vorher = q.clone();
    let fehler = q
        .fuege_teil_ein(None, &teil("s1"), None, "bibliothek/kreis.wn", &ordner)
        .unwrap_err();
    let Aenderungsfehler::Lesen(fehler) = fehler else {
        panic!("{fehler:?}");
    };
    assert!(
        matches!(&fehler.ursache, LeseUrsache::Nutze(NutzeFehler::Kreis { dateien }) if dateien.len() == 3),
        "{fehler:?}"
    );
    let fehler = q
        .fuege_teil_ein(None, &teil("s1"), None, "bibliothek/fehlt.wn", &ordner)
        .unwrap_err();
    assert!(
        matches!(
            &fehler,
            Aenderungsfehler::Lesen(f) if f.ursache == LeseUrsache::Nutze(NutzeFehler::DateiFehlt {
                pfad: "bibliothek/fehlt.wn".into()
            }) && f.stelle.zeile == 1
        ),
        "{fehler:?}"
    );
    let anderer = Entwurf::Teil {
        name: "s1".into(),
        baustein: "Gibtsnicht".into(),
        uebergaben: Vec::new(),
    };
    assert!(matches!(
        q.fuege_teil_ein(None, &anderer, None, STUFE_WN, &ordner),
        Err(Aenderungsfehler::Lesen(_))
    ));
    assert_eq!(q, vorher);
}

/// Das Modell eines Quelltexts mit Pfad, gelesen wie von der Platte.
fn modell_in(q: &Quelltext, pfad: &str, ordner: &BTreeMap<String, String>) -> Modell {
    let gelesen = q.modell();
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let neu = Quelltext::lies_in(pfad, &q.schreibe(), ordner);
    assert_eq!(neu, *q);
    assert!(neu.modell().fehler.is_empty());
    gelesen.modell.unwrap()
}

/// Die Kette aus `ringe` Ringen mit einem Baustein und zwei Teilen am Ende.
fn kette_mit_teilen(ringe: usize) -> String {
    let mut text = String::from(
        "baustein Glied\n    groesse ein [1] \"Eingang\"\n    groesse ab [1] \"Ausgang\"\n    block Regel: ab = 2*ein\nende\n\ngroesse x0 [1]\n",
    );
    for i in 1..=ringe {
        let p = i - 1;
        writeln!(text, "groesse x{i} [1]\ngroesse y{i} [1]\ngroesse z{i} [1]").unwrap();
        writeln!(text, "block R{i}a: y{i}*z{i} = 2*x{p}").unwrap();
        writeln!(text, "block R{i}b: z{i} = y{i} + x{i}").unwrap();
        writeln!(text, "block R{i}c: 2*x{i}*y{i} = z{i}").unwrap();
    }
    text.push_str("teil g1: Glied (ein = x7)\nteil g2: Glied\n");
    text
}

#[test]
fn zeit_an_der_grossen_kette() {
    let text = kette_mit_teilen(33_334);
    let lesen = (0..3)
        .map(|_| {
            let t = Instant::now();
            lies_modell(&text).unwrap();
            t.elapsed()
        })
        .min()
        .unwrap();
    let q = Quelltext::lies(&text);
    let miss = |befehl: &dyn Fn(&mut Quelltext)| {
        (0..3)
            .map(|_| {
                let mut q = q.clone();
                let t = Instant::now();
                befehl(&mut q);
                t.elapsed()
            })
            .min()
            .unwrap()
    };
    let verbinden = miss(&|q| {
        q.verbinde(None, "g2", "ein", "x20000").unwrap();
    });
    let umhaengen = miss(&|q| {
        q.verbinde(None, "g1", "ein", "x20000").unwrap();
    });
    let aus = |teil| Teilgroesse {
        teil,
        groesse: "ab",
    };
    let zwei = miss(&|q| {
        let v = q.verbinde_teile(None, aus("g1"), aus("g2"), None).unwrap();
        assert!(v.angelegt.is_some());
    });
    let trennen = miss(&|q| {
        assert!(!q.trenne(None, "g1", "ein").unwrap().ohne_verwendung);
    });
    println!(
        "Teile, 100 000 Blöcke: Lesen {lesen:?}; verbinden {verbinden:?}, umhängen \
         {umhaengen:?}, zwei Teile über eine neue Größe {zwei:?}, trennen {trennen:?}"
    );
    if !cfg!(debug_assertions) {
        for zeit in [verbinden, umhaengen, zwei, trennen] {
            assert!(zeit < lesen, "{zeit:?} gegen {lesen:?}");
        }
    }
    // Was die Befehle schreiben, liest sich ohne Fehler.
    let mut q = q;
    q.verbinde_teile(None, aus("g1"), aus("g2"), None).unwrap();
    q.verbinde(None, "g2", "ein", "x20000").unwrap();
    assert!(lies_modell_alles(&q.schreibe()).fehler.is_empty());
}
