//! M30: Werkzeugabschnitte im Editor. Ein Werkzeug (hier die Skizze) läuft durch Lesen,
//! Gliederung, Formatierer, Verzeichnis und Vorschläge, ohne dass dort ein Sonderfall für
//! die Skizze steht.

use wirknetz_kern::bibliothek::KeineQuelle;
use wirknetz_kern::bild::Hinweisursache;
use wirknetz_kern::gliederung::Eintragsart;
use wirknetz_kern::quelltext::{Elementart, Quelltext};
use wirknetz_kern::textstelle::Textort;
use wirknetz_kern::verzeichnis::Verzeichnis;
use wirknetz_kern::{
    Belegung, Frage, Modell, Ort, Struktur, Werkzeugart, Werkzeugblock, lies_modell,
    lies_modell_alles,
};

const SKIZZE: &str = "\
quantity b [mm] \"Breite\"

sketch Profil [mm]   \"Winkel\"
    point A 0,   0   # Ursprung
    point B 60, 0
    point M 30, 20
    point R 40, 20
    line   A B

    construction circle M R
    arc M R B
end

block Breite: b = 60[mm]
";

/// Das Modell kennt die Skizze mit ihren Punkten und Elementen; ihre Punktzeilen sind
/// keine Punkte des Modells.
#[test]
fn skizze_wird_gelesen() {
    let modell = lies_modell(SKIZZE).unwrap();
    assert!(modell.punkte().is_empty());
    let eintrag = modell.werkzeug("Profil").unwrap();
    assert_eq!(eintrag.kopf.art, Werkzeugart::Skizze);
    let Werkzeugblock::Skizze(skizze) = &eintrag.block;
    assert_eq!(skizze.punkte().len(), 4);
    assert_eq!(skizze.elemente().len(), 3);
    assert!(skizze.elemente()[1].konstruktion);
    let y = modell.groesse_id("Profil.B.y").unwrap();
    assert_eq!(modell.groesse(y).unwrap().start(), Some(60.0));
    assert!(modell.block_id("Profil: arc M R B").is_some());
}

/// Gliederung, Formatierer und Verzeichnis behandeln den Abschnitt als ein Element.
#[test]
fn skizze_im_editor() {
    let q = Quelltext::lies(SKIZZE);
    let gliederung = q.gliederung();
    let skizze = gliederung
        .iter()
        .find(|e| e.art == Eintragsart::Element(Elementart::Werkzeug))
        .unwrap();
    assert_eq!(skizze.name.as_ref().unwrap().text, "Profil");
    assert_eq!((skizze.zeilen.erste, skizze.zeilen.letzte), (3, 12));
    assert!(q.finde(Elementart::Werkzeug, "Profil", None).is_some());
    let formatiert = q.formatiert().text;
    assert!(
        formatiert.contains(
            "sketch Profil [mm] \"Winkel\"\n    point A 0, 0  # Ursprung\n    point B 60, 0\n"
        ),
        "{formatiert}"
    );
    assert!(formatiert.contains("    construction circle M R\n    arc M R B\nend\n"));
    // Formatieren ändert nichts mehr am formatierten Text.
    assert_eq!(Quelltext::lies(&formatiert).formatiert().text, formatiert);
    // Die Zeilen der Skizze sind keine Punkte des Modells.
    let verzeichnis = Verzeichnis::neu("", SKIZZE, &KeineQuelle);
    let auskunft = verzeichnis.auskunft(Textort {
        zeile: 4,
        spalte: 11,
    });
    assert!(
        !matches!(auskunft, wirknetz_kern::verzeichnis::Auskunft::Name(_)),
        "{auskunft:?}"
    );
}

/// In einer Skizze schlägt der Editor ihre Zeilenwörter vor, außerhalb das Wort `sketch`.
#[test]
fn vorschlaege() {
    let text = SKIZZE.replace("    line   A B\n", "    li\n");
    let verzeichnis = Verzeichnis::neu("", &text, &KeineQuelle);
    let innen = verzeichnis.vorschlaege(
        Textort {
            zeile: 8,
            spalte: 7,
        },
        &KeineQuelle,
    );
    let woerter: Vec<&str> = innen.liste.iter().map(|v| v.text.as_str()).collect();
    assert!(
        woerter.contains(&"line") && woerter.contains(&"end"),
        "{woerter:?}"
    );
    assert!(!woerter.contains(&"quantity"), "{woerter:?}");
    let aussen = verzeichnis.vorschlaege(
        Textort {
            zeile: 13,
            spalte: 1,
        },
        &KeineQuelle,
    );
    assert!(aussen.liste.iter().any(|v| v.text == "sketch"));
}

/// Fehler: unbekannte Zeile, unbekannter Punkt, falsche Lage, keine Längeneinheit.
#[test]
fn fehler_in_der_skizze() {
    let text = SKIZZE
        .replace("line   A B", "line A X")
        .replace("point B 60, 0", "point B 60")
        .replace("construction circle", "konstruktion circle");
    let gelesen = lies_modell_alles(&text);
    let zeilen: Vec<usize> = gelesen.fehler.iter().map(|f| f.stelle.zeile).collect();
    assert_eq!(zeilen, vec![5, 8, 10], "{:?}", gelesen.fehler);
    let gelesen = lies_modell_alles(&SKIZZE.replace("[mm]   \"Winkel\"", "\"Winkel\""));
    assert_eq!(gelesen.fehler.len(), 1, "{:?}", gelesen.fehler);
    assert_eq!(gelesen.fehler[0].stelle.zeile, 3);
}

/// Das Rechteckrohr aus dem Konzept (4.2): außen b × h, Wand t.
const ROHR: &str = "\
quantity b [mm] \"Breite\"
quantity h [mm] \"Höhe\"
quantity t [mm] \"Wanddicke\"

sketch Profil [mm] \"Rechteckrohr\"
    point A   0,   0
    point B  60,   0
    point C  60,  40
    point D   0,  40
    point E   5,   5
    point F  55,   5
    point G  55,  35
    point H   5,  35
    line A B
    line B C
    line C D
    line D A
    line E F
    line F G
    line G H
    line H E
    horizontal A B
    vertical   B C
    horizontal C D
    vertical   D A
    distance A B = b
    distance B C = h
    distance A B, E F = t
    distance B C, F G = t
    distance C D, G H = t
    distance D A, H E = t
end
";

/// Löst eine Frage: bekannte Werte in der Einheit ihrer Größe, gesucht sind `gesucht`.
fn loese(modell: &Modell, bekannt: &[(&str, f64)], gesucht: &[&str]) -> Result<Vec<f64>, String> {
    let id = |n: &str| modell.groesse_id(n).ok_or_else(|| format!("{n} fehlt"));
    let struktur = Struktur::neu(modell);
    let frage = struktur
        .pruefe(&Frage::neu(
            bekannt
                .iter()
                .map(|(n, _)| id(n))
                .collect::<Result<_, _>>()?,
            gesucht.iter().map(|n| id(n)).collect::<Result<_, _>>()?,
        ))
        .map_err(|f| format!("{f:?}"))?;
    let mut belegung = Belegung::default();
    for (n, w) in bekannt {
        belegung.setze(id(n)?, *w);
    }
    let loesung = Ort::neu(&frage, &belegung)
        .map_err(|f| f.to_string())?
        .loese()
        .map_err(|f| f.to_string())?;
    gesucht
        .iter()
        .map(|n| loesung.wert(id(n)?).ok_or_else(|| format!("{n} ohne Wert")))
        .collect()
}

/// Die Bedingungen legen die Skizze fest, die Lage im Ganzen bleibt wie gezeichnet. Die
/// Richtung ist frei: aus einer Koordinate die Bemaßung.
#[test]
fn rechteckrohr_wird_geloest() {
    let gelesen = lies_modell_alles(ROHR);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let modell = gelesen.modell.unwrap();
    let werkzeug_hinweise = gelesen
        .hinweise
        .iter()
        .filter(|h| {
            matches!(
                h.ursache,
                Hinweisursache::WerkzeugFrei { .. } | Hinweisursache::WerkzeugUeberbestimmt { .. }
            )
        })
        .count();
    assert_eq!(werkzeug_hinweise, 0, "{:?}", gelesen.hinweise);
    let eintrag = modell.werkzeug("Profil").unwrap();
    assert!(eintrag.freiheit(&modell).ist_bestimmt());

    let werte = loese(
        &modell,
        &[("b", 80.0), ("h", 50.0), ("t", 4.0)],
        &["Profil.F.y", "Profil.F.z", "Profil.G.z", "Profil.A.y"],
    )
    .unwrap();
    for (w, soll) in werte.iter().zip([76.0, 4.0, 46.0, 0.0]) {
        assert!((w - soll).abs() < 1e-9, "{werte:?}");
    }
    // Ungerichtet: aus der Lage der Innenecke die Wanddicke.
    let t = loese(
        &modell,
        &[("b", 80.0), ("h", 50.0), ("Profil.F.y", 77.0)],
        &["t"],
    )
    .unwrap();
    assert!((t[0] - 3.0).abs() < 1e-9, "{t:?}");

    // Innere Größen und Blöcke gehören zum Werkzeug.
    let f_y = modell.groesse_id("Profil.F.y").unwrap();
    assert!(modell.groesse(f_y).unwrap().ist_innen());
    assert_eq!(modell.werkzeug_von_groesse(f_y), Some(eintrag));
    let block = modell.block_id("Profil: distance A B").unwrap();
    assert!(modell.ist_innenblock(block));
    assert_eq!(modell.werkzeug_von_block(block), Some(eintrag));
    let b = modell.groesse_id("b").unwrap();
    assert!(!modell.groesse(b).unwrap().ist_innen());
}

/// Fehlt eine Bedingung, nennt ein Hinweis die freien Punkte; eine doppelte Bedingung
/// steht als überbestimmt an ihrer Zeile.
#[test]
fn freiheitsgrade_der_skizze() {
    let ohne_hoehe = ROHR.replace("    distance B C = h\n", "");
    let gelesen = lies_modell_alles(&ohne_hoehe);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let modell = gelesen.modell.unwrap();
    let eintrag = modell.werkzeug("Profil").unwrap();
    let freiheit = eintrag.freiheit(&modell);
    assert_eq!(freiheit.frei, 1);
    let Werkzeugblock::Skizze(skizze) = &eintrag.block;
    let freie: Vec<&str> = skizze
        .freie_punkte(eintrag, &freiheit)
        .into_iter()
        .map(|p| skizze.punkt(p).unwrap().name.as_str())
        .collect();
    assert_eq!(freie, ["C", "D", "G", "H"]);
    let hinweis = gelesen
        .hinweise
        .iter()
        .find(|h| matches!(h.ursache, Hinweisursache::WerkzeugFrei { .. }))
        .unwrap();
    assert_eq!(hinweis.stelle.zeile, 5);

    let doppelt = ROHR.replace(
        "    distance B C = h\n",
        "    distance B C = h\n    distance D C = b\n",
    );
    let gelesen = lies_modell_alles(&doppelt);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let modell = gelesen.modell.unwrap();
    let eintrag = modell.werkzeug("Profil").unwrap();
    let freiheit = eintrag.freiheit(&modell);
    assert_eq!(freiheit.frei, 0);
    let Werkzeugblock::Skizze(skizze) = &eintrag.block;
    let ueber = skizze.ueberbestimmte(eintrag, &freiheit);
    assert_eq!(ueber.len(), 1);
    assert_eq!(skizze.bedingungen()[ueber[0]].art.wort(), "distance");
    let hinweis = gelesen
        .hinweise
        .iter()
        .find(|h| matches!(h.ursache, Hinweisursache::WerkzeugUeberbestimmt { .. }))
        .unwrap();
    assert_eq!(hinweis.stelle.zeile, 28);
    assert!(hinweis.ursache.to_string().contains("distance D C"));
}

/// Eine Zeichnung, die die Bedingungen nicht erfüllen können, scheitert vom Startwert aus
/// ohne Umklappen; die Meldung nennt die verletzte Bedingung.
#[test]
fn unerfuellbar_nennt_die_bedingung() {
    let text = "\
quantity x [mm] \"Spitze\"
sketch Dreieck [mm]
    point A 0, 0
    point B 10, 0
    point C 5, 3
    line A B
    line B C
    line C A
    distance A B = 10[mm]
    distance B C = 3[mm]
    distance C A = 4[mm]
end
block Spitze: x = Dreieck.C.z
";
    let modell = lies_modell(text).unwrap();
    let fehler = loese(&modell, &[], &["x"]).unwrap_err();
    assert!(fehler.contains("distance"), "{fehler}");
    assert!(!fehler.contains("Dreieck: A y"), "{fehler}");
}

/// Der Winkel eines Randpunkts, der nur seinen Kreis trägt, ist keine Freiheit: Rohr und
/// Lochplatte sind ohne Hinweis bestimmt. Innere Größen geben keine Bauhinweise.
#[test]
fn randpunkte_von_kreisen() {
    let rohr = "\
quantity b [mm] \"Außenradius\"
quantity r [mm] \"Innenradius\"
sketch P [mm]
    point M 0, 0
    point R 30, 0
    point Q 25, 0
    circle M R
    circle M Q
    radius M R = b
    radius M Q = r
end
";
    let platte = "\
quantity b [mm] \"Breite\"
quantity d [mm] \"Lochdurchmesser\"
sketch P [mm]
    point A 0, 0
    point B 80, 0
    point C 80, 40
    point D 0, 40
    point M 40, 20
    point R 50, 20
    line A B
    line B C
    line C D
    line D A
    circle M R
    horizontal A B
    vertical B C
    horizontal C D
    vertical D A
    distance A B = b
    distance B C = 40[mm]
    distance_x A M = 40[mm]
    distance_y A M = 20[mm]
    diameter M R = d
end
";
    for text in [rohr, platte] {
        let gelesen = lies_modell_alles(text);
        assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
        let modell = gelesen.modell.unwrap();
        let eintrag = modell.werkzeug("P").unwrap();
        assert!(eintrag.freiheit(&modell).ist_bestimmt(), "{text}");
        let unnoetig: Vec<_> = gelesen
            .hinweise
            .iter()
            .filter(|h| match &h.ursache {
                Hinweisursache::WerkzeugFrei { .. }
                | Hinweisursache::WerkzeugUeberbestimmt { .. } => true,
                Hinweisursache::GroesseInEinemBlock { groesse, .. } => groesse.contains('.'),
                _ => false,
            })
            .collect();
        assert!(unnoetig.is_empty(), "{unnoetig:?}");
    }
}
