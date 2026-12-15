//! Bausteine (M9 Teil B): Herkunft, Baum der Teile, Suche über Teile und Blockbild mit
//! auf- und zugeklappten Teilen.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use dienst::{Bestand, Quelle};
use protokoll::{
    BildAnfrage, Blockbild, Eintrag, Frage, GroesseName, Herkunft, KnotenArt, Lage, ModellName,
    PunktName, Rolle, SuchAnfrage, TeilName, TeilPfad,
};

const KETTE: &str = include_str!("../../modelle/getriebe_kette.wn");
const PAAR: &str = include_str!("../../pruefung/modelle/getriebe_paar.wn");

fn bestand() -> Bestand {
    Bestand::aus_quellen([
        (ModellName::neu("kette"), Quelle::Text(KETTE.into())),
        (ModellName::neu("paar"), Quelle::Text(PAAR.into())),
    ])
}

/// Frage nach `<vorne>s2.sigH1` mit den Werten von `AP2_Stufe1` für die erste Stufe und
/// eigenen Werten für die zweite.
fn frage(modell: &str, vorne: &str) -> Frage {
    let stufe1 = [
        ("s1.T", "205.0593"),
        ("s1.n", "25"),
        ("s1.z1", "21"),
        ("s1.z2", "60"),
        ("s1.m", "0.003"),
        ("s1.a", "0.125"),
        ("s1.bw", "0.035"),
        ("s1.KHb", "1.7"),
        ("s1.fK", "290.58"),
        ("alpha", "0.3490658503988659"),
        ("KA", "1.1"),
        ("ZE", "0.1898"),
        ("sigHzul", "1200"),
        ("x_max", "1.5"),
    ];
    let stufe2 = [
        ("s2.T", "585.9"),
        ("s2.z1", "21"),
        ("s2.z2", "60"),
        ("s2.m", "0.004"),
        ("s2.a", "0.165"),
        ("s2.bw", "0.045"),
        ("s2.KHb", "1.7"),
        ("s2.fK", "290.58"),
    ];
    let mut groessen: Vec<Eintrag> = stufe1
        .iter()
        .chain(&stufe2)
        .map(|(n, w)| Eintrag {
            groesse: GroesseName::neu(format!("{vorne}{n}")),
            rolle: Rolle::Bekannt((*w).into()),
        })
        .collect();
    groessen.push(Eintrag {
        groesse: GroesseName::neu(format!("{vorne}s2.sigH1")),
        rolle: Rolle::Gesucht,
    });
    Frage {
        modell: ModellName::neu(modell),
        groessen,
        nachweise: vec![],
        start: Some(PunktName::neu("AP2_Stufe1")),
        zusatz: vec![],
        wahlen: vec![],
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
        spanne: None,
        achsen: Vec::new(),
    }
}

fn suche(b: &Bestand, modell: &str, text: &str) -> Vec<String> {
    b.suche_groessen(&SuchAnfrage {
        modell: ModellName::neu(modell),
        text: text.into(),
        ohne: Vec::new(),
        ohne_bloecke: Vec::new(),
    })
    .unwrap()
    .eintraege()
    .iter()
    .map(|g| g.name.to_string())
    .collect()
}

fn lage(b: &Bestand, frage: &Frage, offen: &[&str]) -> Lage {
    match b
        .blockbild(&BildAnfrage {
            frage: frage.clone(),
            offen: offen.iter().map(|o| TeilPfad::neu(*o)).collect(),
        })
        .unwrap()
    {
        Blockbild::Bild(lage) => lage,
        Blockbild::ZuGross { knoten, .. } => panic!("kein Bild bei {knoten} Knoten"),
    }
}

fn kaesten(lage: &Lage) -> Vec<String> {
    lage.knoten
        .iter()
        .filter_map(|k| match &k.art {
            KnotenArt::Teil { pfad, .. } => Some(pfad.to_string()),
            KnotenArt::Groesse { .. } | KnotenArt::Block { .. } | KnotenArt::Auswahl { .. } => None,
        })
        .collect()
}

#[test]
fn herkunft_und_baum() {
    let b = bestand();
    let kette = ModellName::neu("kette");
    let infos = b
        .beschreibe_groessen(
            &kette,
            &[GroesseName::neu("s1.sigH1"), GroesseName::neu("alpha")],
        )
        .unwrap();
    assert_eq!(
        infos[0].herkunft,
        Herkunft {
            pfad: vec![TeilName::neu("s1")],
            name: "sigH1".to_owned()
        }
    );
    assert_eq!(infos[1].herkunft, Herkunft::direkt("alpha"));
    let bloecke = b
        .beschreibe_bloecke(&kette, &[protokoll::BlockName::neu("s2.Flanke Ritzel")])
        .unwrap();
    assert_eq!(bloecke[0].herkunft.teil(), Some(TeilPfad::neu("s2")));
    assert_eq!(bloecke[0].herkunft.name, "Flanke Ritzel");

    let teile = b.teile(&kette).unwrap();
    let namen: Vec<_> = teile
        .iter()
        .map(|t| (t.pfad.als_str(), t.baustein.as_str()))
        .collect();
    assert_eq!(namen, [("s1", "Stufe"), ("s2", "Stufe")]);
    let s2 = &teile[1];
    assert!(
        s2.gleichgesetzt
            .iter()
            .any(|g| g.innen == "n" && g.aussen.als_str() == "n2")
    );
    assert_eq!(s2.groessen + s2.gleichgesetzt.len(), 35);

    let paar = b.teile(&ModellName::neu("paar")).unwrap();
    assert_eq!(paar.len(), 1);
    let kinder: Vec<&str> = paar[0].kinder.iter().map(|k| k.pfad.als_str()).collect();
    assert_eq!(kinder, ["p.s1", "p.s2"]);
    let tief = b
        .beschreibe_groessen(&ModellName::neu("paar"), &[GroesseName::neu("p.s1.m")])
        .unwrap();
    assert_eq!(tief[0].herkunft.teil(), Some(TeilPfad::neu("p.s1")));
    assert_eq!(tief[0].herkunft.name, "m");
}

#[test]
fn suche_ueber_teile() {
    let b = bestand();
    let treffer = suche(&b, "kette", "sigH1");
    assert!(treffer.contains(&"s1.sigH1".to_owned()) && treffer.contains(&"s2.sigH1".to_owned()));
    // Ein Teil listet seine Größen, gleichgesetzte unter ihrem einen Namen.
    let s1 = suche(&b, "kette", "s1.");
    assert!(s1.contains(&"s1.T".to_owned()));
    assert!(s1.contains(&"alpha".to_owned()), "{s1:?}");
    assert!(!s1.iter().any(|n| n.starts_with("s2.")));
    assert_eq!(suche(&b, "kette", "s1.alpha"), ["alpha"]);
    assert!(suche(&b, "kette", "s2.n").contains(&"n2".to_owned()));
    assert!(suche(&b, "paar", "p.s2.alpha").contains(&"p.alpha".to_owned()));
}

#[test]
fn blockbild_mit_teilen() {
    let b = bestand();
    let f = frage("kette", "");
    // Die Antwort nennt Herkunft für Größen und Blöcke in ihrem Verzeichnis.
    let a = b.frage(&f).unwrap();
    let sig = a
        .verzeichnis
        .groesse(&GroesseName::neu("s2.sigH1"))
        .unwrap();
    assert_eq!(sig.herkunft.teil(), Some(TeilPfad::neu("s2")));
    assert_eq!(sig.herkunft.name, "sigH1");
    assert!(
        a.verzeichnis
            .bloecke
            .iter()
            .any(|bl| bl.herkunft.teil() == Some(TeilPfad::neu("s2")))
    );

    // Zugeklappt: beide Teile als Kasten, s2 mit Blöcken des Ausschnitts.
    let zu = lage(&b, &f, &[]);
    assert_eq!(kaesten(&zu), ["s1", "s2"]);
    assert!(zu.rahmen.is_empty());
    for k in &zu.knoten {
        if let KnotenArt::Teil { pfad, bloecke, .. } = &k.art
            && pfad.als_str() == "s2"
        {
            assert!(*bloecke > 10);
        }
    }
    for kante in &zu.kanten {
        assert_ne!(kante.block, kante.groesse);
    }

    // s1 aufgeklappt: Rahmen um seinen Inhalt, s2 bleibt Kasten.
    let auf = lage(&b, &f, &["s1"]);
    assert_eq!(kaesten(&auf), ["s2"]);
    assert_eq!(auf.rahmen.len(), 1);
    let r = auf.rahmen[0].kasten;
    let mut innen = 0;
    for k in &auf.knoten {
        let drin = k.x > r.x && k.x < r.x + r.breite && k.y > r.y && k.y < r.y + r.hoehe;
        let im_teil = match &k.art {
            KnotenArt::Groesse { name, kurz, .. } => {
                name.als_str().starts_with("s1.") && name.als_str().ends_with(kurz.as_str())
            }
            KnotenArt::Block { name, .. } => name.to_string().starts_with("s1."),
            KnotenArt::Teil { .. } | KnotenArt::Auswahl { .. } => false,
        };
        assert_eq!(drin, im_teil, "{:?}", k.art);
        innen += usize::from(im_teil);
    }
    // Für n2 trägt s1 nur n und u bei: u = z2/z1 mit z1, z2 und n bekannt.
    assert_eq!(innen, 5);
    assert!(auf.knoten.len() > zu.knoten.len());
    assert_eq!(
        lage(&b, &f, &["s1"]),
        auf,
        "zweimal gezeichnet ist es gleich"
    );
}

#[test]
fn geschachtelt_zwei_ebenen() {
    let b = bestand();
    let f = frage("paar", "p.");
    b.frage(&f).unwrap();
    assert_eq!(kaesten(&lage(&b, &f, &[])), ["p"]);
    // Ein inneres Teil zählt nur mit offenem äußeren.
    assert_eq!(kaesten(&lage(&b, &f, &["p.s1"])), ["p"]);
    let eins = lage(&b, &f, &["p"]);
    assert_eq!(kaesten(&eins), ["p.s1", "p.s2"]);
    let zwei = lage(&b, &f, &["p", "p.s2"]);
    assert_eq!(kaesten(&zwei), ["p.s1"]);
    let rahmen: Vec<&str> = zwei.rahmen.iter().map(|r| r.pfad.als_str()).collect();
    assert_eq!(rahmen, ["p", "p.s2"]);
    let (aussen, innen) = (zwei.rahmen[0].kasten, zwei.rahmen[1].kasten);
    assert!(innen.x > aussen.x && innen.x + innen.breite < aussen.x + aussen.breite);
    assert!(innen.y > aussen.y && innen.y + innen.hoehe < aussen.y + aussen.hoehe);
}
