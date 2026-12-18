//! M30: Werkzeugabschnitte im Editor. Ein Werkzeug (hier die Skizze) läuft durch Lesen,
//! Gliederung, Formatierer, Verzeichnis und Vorschläge, ohne dass dort ein Sonderfall für
//! die Skizze steht.

use std::collections::HashMap;

use wirknetz_kern::bibliothek::KeineQuelle;
use wirknetz_kern::bild::Hinweisursache;
use wirknetz_kern::gliederung::Eintragsart;
use wirknetz_kern::quelltext::{Elementart, Quelltext};
use wirknetz_kern::textstelle::Textort;
use wirknetz_kern::verzeichnis::Verzeichnis;
use wirknetz_kern::vorschlag::Vorschlagsart;
use wirknetz_kern::{
    Belegung, Bestes, Frage, Mehrstart, Modell, Ort, Struktur, Werkzeugart, Werkzeugblock,
    lies_modell, lies_modell_alles,
};

const SKIZZE: &str = "\
quantity b [mm] 0.. \"Breite\"

sketch Profil [mm]   \"Winkel\"
    point A 0,   0   # Ursprung
    point B 60, 0
    point M 60, 20
    point R 40, 20
    line   A B
    line R A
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
    assert_eq!(skizze.elemente().len(), 4);
    assert!(skizze.elemente()[2].konstruktion);
    let y = modell.groesse_id("Profil.B.x").unwrap();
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

/// In Formeln schlägt der Editor die Ergebnisfunktionen der Werkzeuge im Modell vor, in
/// ihren Klammern die Werkzeuge; das Überfahren erkennt sie als Funktion.
#[test]
fn ergebnisfunktionen_vorschlagen() {
    let vorschlag = |zeile: &str| {
        let text = format!("{SKIZZE}{zeile}");
        let ort = Textort {
            zeile: text.lines().count(),
            spalte: zeile.chars().count() + 1,
        };
        Verzeichnis::neu("", &text, &KeineQuelle).vorschlaege(ort, &KeineQuelle)
    };
    let texte = |v: &wirknetz_kern::vorschlag::Vorschlaege| -> Vec<String> {
        v.liste.iter().map(|v| v.text.clone()).collect()
    };
    // Lose Ergebnisfunktionen gibt es nicht mehr im Vorschlag: Die Skizze selbst steht da,
    // ihre Funktionen kommen hinter dem Punkt (`Profil.area`).
    let formel = vorschlag("block X: b = ");
    let woerter = texte(&formel);
    assert!(woerter.iter().any(|w| w == "Profil"), "{woerter:?}");
    assert!(woerter.iter().any(|w| w == "sqrt"), "{woerter:?}");
    assert!(!woerter.iter().any(|w| w == "area"), "{woerter:?}");
    let methoden = texte(&vorschlag("block X: b = Profil."));
    for f in ["area", "inertia_x", "section_modulus_y"] {
        assert!(methoden.iter().any(|w| w == f), "{f} fehlt: {methoden:?}");
    }
    // In der Klammer der Methode: die Punkte der Skizze als Bezugspunkt.
    let klammer = vorschlag("block X: b = 2*Profil.inertia_x(");
    assert!(
        texte(&klammer).iter().any(|w| w == "A"),
        "{:?}",
        texte(&klammer)
    );
    assert_eq!(klammer.liste[0].art, Vorschlagsart::Punkt);
    assert_eq!(
        texte(&vorschlag("block X: b = Profil.A.distance(")),
        ["Profil"]
    );
    // Hinter der geschlossenen Klammer wieder Größen und Funktionen.
    assert!(texte(&vorschlag("block X: b = Profil.area()/")).len() > 1);
    // Ohne Skizze keine Skizze in der Liste.
    let ohne = Verzeichnis::neu("", "quantity b [mm] 0.. \"B\"\nblock X: b = ", &KeineQuelle)
        .vorschlaege(
            Textort {
                zeile: 2,
                spalte: 14,
            },
            &KeineQuelle,
        );
    assert!(
        !texte(&ohne).iter().any(|w| w == "Profil"),
        "{:?}",
        texte(&ohne)
    );

    let text = format!("{SKIZZE}quantity A [mm^2] \"A\"\nblock F: A = Profil.area()\n");
    let auskunft = Verzeichnis::neu("", &text, &KeineQuelle).auskunft(Textort {
        zeile: text.lines().count(),
        spalte: 22,
    });
    assert!(
        matches!(&auskunft, wirknetz_kern::verzeichnis::Auskunft::Funktion { name, .. } if name == "area"),
        "{auskunft:?}"
    );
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
quantity b [mm] 0.. \"Breite\"
quantity h [mm] 0.. \"Höhe\"
quantity t [mm] 0.. \"Wanddicke\"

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
        &["Profil.F.x", "Profil.F.y", "Profil.G.y", "Profil.A.x"],
    )
    .unwrap();
    for (w, soll) in werte.iter().zip([76.0, 4.0, 46.0, 0.0]) {
        assert!((w - soll).abs() < 1e-9, "{werte:?}");
    }
    // Ungerichtet: aus der Lage der Innenecke die Wanddicke.
    let t = loese(
        &modell,
        &[("b", 80.0), ("h", 50.0), ("Profil.F.x", 77.0)],
        &["t"],
    )
    .unwrap();
    assert!((t[0] - 3.0).abs() < 1e-9, "{t:?}");

    // Innere Größen und Blöcke gehören zum Werkzeug.
    let f_y = modell.groesse_id("Profil.F.x").unwrap();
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
        "    distance B C = h\n    distance D C = 60[mm]\n    distance C D = 60[mm]\n",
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
    assert_eq!(hinweis.stelle.zeile, 29);
    assert!(hinweis.ursache.to_string().contains("distance C D"));
}

/// Eine Bemaßung, die an eine Größe des Modells gebunden ist, gibt keinen Wert vor: Auch
/// überzählig ist sie nicht überbestimmt, die Größe wird berechnet.
#[test]
fn gebundene_bemassung_ist_nicht_ueberbestimmt() {
    let doppelt = ROHR.replace(
        "    distance B C = h\n",
        "    distance B C = h\n    distance D C = b\n    distance A D = h\n",
    );
    let gelesen = lies_modell_alles(&doppelt);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let modell = gelesen.modell.unwrap();
    let eintrag = modell.werkzeug("Profil").unwrap();
    let freiheit = eintrag.freiheit(&modell);
    assert_eq!(freiheit.frei, 0);
    assert!(freiheit.abhaengige.is_empty(), "{:?}", freiheit.abhaengige);
    assert!(
        !gelesen
            .hinweise
            .iter()
            .any(|h| matches!(h.ursache, Hinweisursache::WerkzeugUeberbestimmt { .. }))
    );
}

/// Eine Zeichnung, die die Bedingungen nicht erfüllen können, scheitert vom Startwert aus
/// ohne Umklappen; die Meldung nennt die verletzte Bedingung.
#[test]
fn unerfuellbar_nennt_die_bedingung() {
    let text = "\
quantity x [mm] 0.. \"Spitze\"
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
block Spitze: x = Dreieck.C.y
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
quantity b [mm] 0.. \"Außenradius\"
quantity r [mm] 0.. \"Innenradius\"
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
quantity b [mm] 0.. \"Breite\"
quantity d [mm] 0.. \"Lochdurchmesser\"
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

/// Das Rechteckrohr mit Flächenwerten als Formeln des Modells.
fn rohr_mit_werten() -> String {
    format!(
        "{ROHR}\
quantity A [mm^2] 0.. \"Fläche\"
quantity I [mm^4] 0.. \"Flächenmoment\"
quantity Iz [mm^4] 0.. \"Flächenmoment z\"
quantity e [mm] 0.. \"Diagonale\"
block Flaeche: A = Profil.area()
block Moment: I = Profil.inertia_x()
block Moment_z: Iz = Profil.inertia_y()
block Diagonale: e = Profil.A.distance(Profil.C)
"
    )
}

fn relativ(ist: f64, soll: f64) -> f64 {
    ((ist - soll) / soll).abs()
}

/// Querschnittswerte exakt: Rechteckrohr, Rohr aus zwei Kreisen, L-Profil.
#[test]
#[expect(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    reason = "drei Profile von Hand"
)]
fn querschnittswerte() {
    let modell = lies_modell(&rohr_mit_werten()).unwrap();
    let (b, h, t) = (80.0_f64, 50.0_f64, 4.0_f64);
    let w = loese(
        &modell,
        &[("b", b), ("h", h), ("t", t)],
        &[
            "A",
            "I",
            "Iz",
            "e",
            "Profil.centroid_y",
            "Profil.section_modulus_x",
        ],
    )
    .unwrap();
    let (bi, hi) = (b - 2.0 * t, h - 2.0 * t);
    let i_soll = (b * h.powi(3) - bi * hi.powi(3)) / 12.0;
    assert!(relativ(w[0], b * h - bi * hi) < 1e-14, "{w:?}");
    assert!(relativ(w[1], i_soll) < 1e-14, "{w:?}");
    assert!(
        relativ(w[2], (h * b.powi(3) - hi * bi.powi(3)) / 12.0) < 1e-14,
        "{w:?}"
    );
    assert!(relativ(w[3], b.hypot(h)) < 1e-14, "{w:?}");
    assert!(relativ(w[4], h / 2.0) < 1e-14, "{w:?}");
    assert!(relativ(w[5], i_soll / (h / 2.0)) < 1e-14, "{w:?}");

    let rohr = "\
quantity D [mm] 0.. \"Außendurchmesser\"
quantity d [mm] 0.. \"Innendurchmesser\"
sketch R [mm]
    point M 0, 0
    point P 30, 0
    point Q 25, 0
    circle M P
    circle M Q
    diameter M P = D
    diameter M Q = d
end
";
    let modell = lies_modell(rohr).unwrap();
    let (gd, kd) = (60.0_f64, 50.0_f64);
    let w = loese(
        &modell,
        &[("D", gd), ("d", kd)],
        &["R.area", "R.inertia_x", "R.inertia_1", "R.perimeter"],
    )
    .unwrap();
    let pi = std::f64::consts::PI;
    assert!(
        relativ(w[0], pi * (gd * gd - kd * kd) / 4.0) < 1e-14,
        "{w:?}"
    );
    assert!(
        relativ(w[1], pi * (gd.powi(4) - kd.powi(4)) / 64.0) < 1e-14,
        "{w:?}"
    );
    assert!(relativ(w[2], w[1]) < 1e-14, "{w:?}");
    assert!(relativ(w[3], pi * (gd + kd)) < 1e-14, "{w:?}");

    let l_profil = "\
quantity b [mm] 0.. \"Schenkel unten\"
quantity h [mm] 0.. \"Schenkel oben\"
quantity t [mm] 0.. \"Dicke\"
sketch L [mm]
    point A 0, 0
    point B 60, 0
    point C 60, 8
    point D 8, 8
    point E 8, 80
    point F 0, 80
    line A B
    line B C
    line C D
    line D E
    line E F
    line F A
    horizontal A B
    vertical B C
    horizontal C D
    vertical D E
    horizontal E F
    vertical F A
    distance A B = b
    distance F A = h
    distance B C = t
    distance E F = t
end
";
    let modell = lies_modell(l_profil).unwrap();
    let (b, h, t) = (60.0_f64, 80.0_f64, 8.0_f64);
    let w = loese(
        &modell,
        &[("b", b), ("h", h), ("t", t)],
        &[
            "L.area",
            "L.centroid_x",
            "L.centroid_y",
            "L.inertia_x",
            "L.inertia_y",
            "L.inertia_xy",
            "L.inertia_1",
            "L.inertia_2",
        ],
    )
    .unwrap();
    // Von Hand: zwei Rechtecke (Breite, Höhe, Schwerpunkt).
    let teile = [
        (b, t, b / 2.0, t / 2.0),
        (t, h - t, t / 2.0, t + (h - t) / 2.0),
    ];
    let a: f64 = teile.iter().map(|r| r.0 * r.1).sum();
    let cy = teile.iter().map(|r| r.0 * r.1 * r.2).sum::<f64>() / a;
    let cz = teile.iter().map(|r| r.0 * r.1 * r.3).sum::<f64>() / a;
    let iy: f64 = teile
        .iter()
        .map(|r| r.0 * r.1.powi(3) / 12.0 + r.0 * r.1 * (r.3 - cz).powi(2))
        .sum();
    let iz: f64 = teile
        .iter()
        .map(|r| r.1 * r.0.powi(3) / 12.0 + r.0 * r.1 * (r.2 - cy).powi(2))
        .sum();
    let iyz: f64 = teile
        .iter()
        .map(|r| r.0 * r.1 * (r.2 - cy) * (r.3 - cz))
        .sum();
    let mitte = f64::midpoint(iy, iz);
    let r = ((iy - iz) / 2.0).hypot(iyz);
    for (ist, soll) in w.iter().zip([a, cy, cz, iy, iz, iyz, mitte + r, mitte - r]) {
        assert!(relativ(*ist, soll) < 1e-12, "{ist} {soll} {w:?}");
    }
}

/// Die Wirkung von b, h und t auf das Flächenmoment (adjungiert, exakt abgeleitet) stimmt
/// mit Differenzen überein; ungerichtet: aus dem Flächenmoment die Wanddicke.
#[test]
fn einfluss_und_umkehr() {
    let modell = lies_modell(&rohr_mit_werten()).unwrap();
    let id = |n: &str| modell.groesse_id(n).unwrap();
    let basis = [("b", 80.0), ("h", 50.0), ("t", 4.0)];
    let struktur = Struktur::neu(&modell);
    let frage = struktur
        .pruefe(&Frage::neu(
            basis.iter().map(|(n, _)| id(n)).collect(),
            vec![id("I")],
        ))
        .unwrap();
    let mut belegung = Belegung::default();
    for (n, w) in basis {
        belegung.setze(id(n), w);
    }
    let loesung = Ort::neu(&frage, &belegung).unwrap().loese().unwrap();
    for (k, (name, wert)) in basis.iter().enumerate() {
        let exponent = loesung.exponent(id("I"), id(name)).unwrap();
        let schritt: f64 = 1e-5;
        let mut werte = basis;
        let mut ln_i = |faktor: f64| {
            werte[k].1 = wert * faktor;
            loese(&modell, &werte, &["I"]).unwrap()[0].ln()
        };
        let differenz = (ln_i(schritt.exp()) - ln_i((-schritt).exp())) / (2.0 * schritt);
        assert!(
            (exponent - differenz).abs() < 1e-8,
            "{name}: {exponent} {differenz}"
        );
    }
    let i = loese(&modell, &basis, &["I"]).unwrap()[0];
    let t = loese(&modell, &[("b", 80.0), ("h", 50.0), ("I", i)], &["t"]).unwrap();
    assert!(relativ(t[0], 4.0) < 1e-12, "{t:?}");
}

/// Bögen: Halbkreis aus Bogen und Strecke; offene und sich kreuzende Konturen sind Fehler.
#[test]
fn boegen_und_konturfehler() {
    let halbkreis = "\
quantity r [mm] 0.. \"Radius\"
sketch H [mm]
    point M 0, 0
    point P 20, 0
    point Q -20, 0
    arc M P Q
    line Q P
    on M, Q P
    horizontal Q P
    radius M P = r
end
";
    let modell = lies_modell(halbkreis).unwrap();
    let r = 20.0_f64;
    let w = loese(
        &modell,
        &[("r", r)],
        &[
            "H.area",
            "H.centroid_y",
            "H.inertia_y",
            "H.perimeter",
            "H.section_modulus_x",
        ],
    )
    .unwrap();
    let pi = std::f64::consts::PI;
    let cz = 4.0 * r / (3.0 * pi);
    let iy = pi * r.powi(4) / 8.0 - pi * r * r / 2.0 * cz * cz;
    for (ist, soll) in w.iter().zip([
        pi * r * r / 2.0,
        cz,
        pi * r.powi(4) / 8.0,
        pi * r + 2.0 * r,
        iy / (r - cz),
    ]) {
        assert!(relativ(*ist, soll) < 1e-12, "{ist} {soll} {w:?}");
    }

    // Offene Ketten sind ein Hinweis, kein Fehler: Ein halb gezeichnetes Rechteck liest
    // sich, hat keine Kontur; `area(Profil)` ist dann die Fläche unter den Ketten.
    let halb = ROHR
        .replace("    line H E\n", "")
        .replace("    line D A\n", "");
    let gelesen = lies_modell_alles(&halb);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let offen: Vec<_> = gelesen
        .hinweise
        .iter()
        .filter_map(|h| match &h.ursache {
            Hinweisursache::KonturOffen { von, bis, .. } => {
                Some((h.stelle.zeile, von.as_str(), bis.as_str()))
            }
            _ => None,
        })
        .collect();
    // Die Kette A-B-C-D endet an A und D, die Kette E-F-G-H an E und H; der Hinweis
    // steht am ersten Ende in der Zeile seines Elements.
    assert_eq!(
        offen,
        [(14, "A", "D"), (17, "E", "H")],
        "{:?}",
        gelesen.hinweise
    );
    let modell = gelesen.modell.unwrap();
    let Werkzeugblock::Skizze(skizze) = &modell.werkzeug("Profil").unwrap().block;
    assert!(skizze.konturen().is_empty());
    // Seit A3 gilt die Fläche zwischen offenen Ketten und der x-Achse (nur ohne Kontur);
    // die Größen, die beide Achsen mischen, gibt es nicht.
    assert!(modell.groesse_id("Profil.area").is_some());
    assert!(modell.groesse_id("Profil.perimeter").is_none());

    // Eine zusätzliche offene Kette neben dem Rohr ändert die Fläche nicht.
    let mit_kette = rohr_mit_werten().replace(
        "    line A B\n",
        "    point X 80, 0\n    point Y 80, 40\n    point Z 90, 40\n    line X Y\n    line Y Z\n    line A B\n",
    );
    let gelesen = lies_modell_alles(&mit_kette);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    assert!(gelesen.hinweise.iter().any(|h| matches!(
        &h.ursache,
        Hinweisursache::KonturOffen { von, bis, .. } if von == "X" && bis == "Z"
    )));
    let modell = gelesen.modell.unwrap();
    let w = loese(&modell, &[("b", 60.0), ("h", 40.0), ("t", 5.0)], &["A"]).unwrap();
    assert!(relativ(w[0], 60.0 * 40.0 - 50.0 * 30.0) < 1e-12, "{w:?}");

    let kreuz = ROHR.replace("point C  60,  40", "point C  -20,  40");
    let gelesen = lies_modell_alles(&kreuz);
    assert!(
        gelesen
            .fehler
            .iter()
            .any(|f| f.ursache.to_string().contains("kreuzt")),
        "{:?}",
        gelesen.fehler
    );
}

/// Befehle der Oberfläche: Punkte setzen, Zeilen einfügen und entfernen, Bemaßung binden;
/// nur die betroffenen Zeilen ändern sich.
#[test]
fn befehle_am_werkzeug() {
    let mut q = Quelltext::lies(ROHR);
    q.setze_skizzenpunkte("Profil", &[("F", 56.25, 5.0), ("A", 0.0, 0.0)])
        .unwrap();
    let text = q.schreibe();
    assert!(text.contains("    point F  56.25, 5\n"), "{text}");
    assert!(text.contains("    point A   0,   0\n"), "{text}");
    assert_eq!(
        q.fuege_werkzeugzeile_ein("Profil", "point K 10, 10")
            .unwrap(),
        8
    );
    assert_eq!(
        q.fuege_werkzeugzeile_ein("Profil", "construction line K A")
            .unwrap(),
        17
    );
    assert_eq!(
        q.fuege_werkzeugzeile_ein("Profil", "distance A K = 5[mm]")
            .unwrap(),
        28
    );
    assert!(
        q.fuege_werkzeugzeile_ein("Profil", "quantity x [m] 0..")
            .is_err()
    );
    q.setze_bedingungswert("Profil", 28, "t").unwrap();
    let text = q.schreibe();
    assert!(
        text.contains("    point H   5,  35\n    point K 10, 10\n    line A B\n"),
        "{text}"
    );
    assert!(
        text.contains("    line H E\n    construction line K A\n"),
        "{text}"
    );
    assert!(
        text.contains("    distance D A, H E = t\n    distance A K = t\nend\n"),
        "{text}"
    );
    for nummer in [28, 17, 8] {
        q.entferne_werkzeugzeile("Profil", nummer).unwrap();
    }
    assert_eq!(
        q.schreibe(),
        ROHR.replace("point F  55,   5", "point F  56.25, 5")
    );
    // Den Wert einer Bedingung binden.
    q.setze_bedingungswert("Profil", 21, "2*t").unwrap();
    assert!(q.schreibe().contains("    distance B C = 2*t\n"));
}

/// Ziehen: Mit allen Maßen bewegt sich die Skizze als Ganzes; ist eine Bemaßung ohne
/// Wert, ändert das Ziehen sie mit, und der Rest bleibt stehen. Eine Größe ohne Wert in
/// mehreren Bemaßungen (t) ist eine Unbekannte. Ohne gezogenen Punkt hält es die Lage.
#[test]
#[expect(clippy::many_single_char_names, reason = "Punkte wie in der Zeichnung")]
fn ziehen() {
    let modell = lies_modell(ROHR).unwrap();
    let eintrag = modell.werkzeug("Profil").unwrap();
    let Werkzeugblock::Skizze(skizze) = &eintrag.block;
    let id = |n: &str| modell.groesse_id(n).unwrap();
    let belegt = |werte: &[(&str, f64)]| {
        let mut belegung = Belegung::default();
        for &(n, w) in werte {
            belegung.setze(id(n), w);
        }
        belegung
    };
    let nahe = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).abs() + (p[1] - q[1]).abs() < 1e-6;
    let p = |n: &str| skizze.punkt_nr(n).unwrap();

    let belegung = belegt(&[("b", 60.0), ("h", 40.0), ("t", 5.0)]);
    let zug = skizze
        .ziehe(&modell, eintrag, &belegung, Some((p("C"), [70.0, 45.0])))
        .unwrap();
    let lagen = &zug.punkte;
    assert!(nahe(lagen[2], [70.0, 45.0]), "{lagen:?}");
    assert!(nahe(lagen[0], [10.0, 5.0]), "{lagen:?}");
    assert!(nahe(lagen[5], [65.0, 10.0]), "{lagen:?}");
    assert!(zug.frei.is_empty());

    // Ohne Wert für h: Die Höhe zieht mit.
    let ohne_hoehe = belegt(&[("b", 60.0), ("t", 5.0)]);
    let zug = skizze
        .ziehe(&modell, eintrag, &ohne_hoehe, Some((p("C"), [60.0, 50.0])))
        .unwrap();
    let lagen = &zug.punkte;
    assert!(nahe(lagen[2], [60.0, 50.0]), "{lagen:?}");
    assert!(nahe(lagen[0], [0.0, 0.0]), "{lagen:?}");
    assert!(nahe(lagen[6], [55.0, 45.0]), "{lagen:?}");
    assert_eq!(zug.frei.len(), 1);
    assert!((zug.frei[0].1 - 50.0).abs() < 1e-6, "{:?}", zug.frei);

    // Ohne Wert für t: t ist eine Größe, alle vier Wände bleiben gleich dick.
    let ohne_t = belegt(&[("b", 60.0), ("h", 40.0)]);
    let zug = skizze
        .ziehe(&modell, eintrag, &ohne_t, Some((p("G"), [50.0, 30.0])))
        .unwrap();
    let l = |n: &str| zug.punkte[p(n).nummer()];
    let (a, c, e, g) = (l("A"), l("C"), l("E"), l("G"));
    let waende = [e[1] - a[1], c[0] - g[0], c[1] - g[1], e[0] - a[0]];
    let [(groesse, t)] = zug.frei.as_slice() else {
        panic!("{:?}", zug.frei);
    };
    assert_eq!(*groesse, id("t"));
    for wand in waende {
        assert!((wand - t).abs() < 1e-9, "{waende:?} {t}");
    }
    assert!(nahe(g, [50.0, 30.0]), "{g:?}");
    // Das Rohr darf als Ganzes mitgehen: t wächst, aber nicht um den ganzen Weg.
    assert!(*t > 5.5 && *t < 10.0, "{t}");

    // Ohne gezogenen Punkt: nur lösen, die Lage im Ganzen bleibt.
    let zug = skizze.ziehe(&modell, eintrag, &ohne_t, None).unwrap();
    assert!(nahe(zug.punkte[0], [0.0, 0.0]), "{:?}", zug.punkte);
    assert!(nahe(zug.punkte[2], [60.0, 40.0]), "{:?}", zug.punkte);
    assert!((zug.frei[0].1 - 5.0).abs() < 1e-9, "{:?}", zug.frei);
    let zug = skizze
        .ziehe(
            &modell,
            eintrag,
            &belegt(&[("b", 80.0), ("h", 40.0), ("t", 5.0)]),
            None,
        )
        .unwrap();
    assert!(nahe(zug.punkte[0], [0.0, 0.0]), "{:?}", zug.punkte);
    assert!(nahe(zug.punkte[1], [80.0, 0.0]), "{:?}", zug.punkte);
}

/// Das Beispiel modelle/rechteckrohr.wn: Biegung aus dem Flächenmoment der Skizze und
/// umgekehrt die Wanddicke aus der Biegung.
#[test]
#[expect(clippy::many_single_char_names, reason = "Formelzeichen wie im Modell")]
fn beispiel_rechteckrohr() {
    let gelesen = lies_modell_alles(include_str!("../../modelle/rechteckrohr.wn"));
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let modell = gelesen.modell.unwrap();
    assert_eq!(modell.fragen().len(), 3);
    let bekannt = [
        ("F", 1000.0),
        ("L", 1.5),
        ("E", 210e9),
        ("rho", 7850.0),
        ("b", 80.0),
        ("h", 50.0),
    ];
    let mit_t: Vec<(&str, f64)> = bekannt.iter().copied().chain([("t", 4.0)]).collect();
    let w = loese(&modell, &mit_t, &["f", "m", "I"]).unwrap();
    let i = (80.0 * 50.0_f64.powi(3) - 72.0 * 42.0_f64.powi(3)) / 12.0;
    assert!(relativ(w[2], i) < 1e-14, "{w:?}");
    let f = 1000.0 * 1.5_f64.powi(3) / (3.0 * 210e9 * i * 1e-12) * 1e3;
    assert!(relativ(w[0], f) < 1e-12, "{w:?}");
    assert!(relativ(w[1], 7850.0 * 976e-6 * 1.5) < 1e-12, "{w:?}");
    let mit_f: Vec<(&str, f64)> = bekannt.iter().copied().chain([("f", f)]).collect();
    let t = loese(&modell, &mit_f, &["t"]).unwrap();
    assert!(relativ(t[0], 4.0) < 1e-10, "{t:?}");

    // Das leichteste Rohr: Die Suche bleibt auf dem Ast der Skizze und endet an der
    // zulässigen Durchbiegung.
    let stellung = modell.frage("Leichtestes").unwrap().stellung().unwrap();
    let struktur = Struktur::neu(&modell);
    let geprueft = struktur.pruefe(stellung.frage()).unwrap();
    let bestes = Mehrstart::neu(&stellung.bestes(&geprueft).unwrap().unwrap())
        .unwrap()
        .loese()
        .unwrap();
    let Bestes::Gefunden(g) = &bestes.bestes else {
        panic!("{:?}", bestes.bestes);
    };
    assert!(g.ort.zulaessig());
    assert!(g.ort.ziel() < 7850.0 * 976e-6 * 1.5, "{}", g.ort.ziel());
}

/// Klappt die Skizze beim Lösen um (die Innenkontur dreht ihren Umlaufsinn), ist das ein
/// Fehler und kein Wert; die Suche nach dem Besten meidet solche Stellen.
#[test]
fn umklappen_ist_ein_fehler() {
    let modell = lies_modell(include_str!("../../modelle/rechteckrohr.wn")).unwrap();
    let bekannt = |t: f64| {
        [
            ("F", 1000.0),
            ("L", 1.5),
            ("E", 210e9),
            ("rho", 7850.0),
            ("b", 80.0),
            ("h", 30.0),
            ("t", t),
        ]
    };
    let fehler = loese(&modell, &bekannt(20.0), &["A", "I"]).unwrap_err();
    assert!(
        fehler.contains("klappt um") && fehler.contains("Profil"),
        "{fehler}"
    );
    let w = loese(&modell, &bekannt(14.0), &["A"]).unwrap();
    assert!(relativ(w[0], 80.0 * 30.0 - 52.0 * 2.0) < 1e-12, "{w:?}");

    let text = include_str!("../../modelle/rechteckrohr.wn")
        .replace("h 30..100[mm], t 2..8[mm]", "h 20..100[mm], t 2..20[mm]");
    let modell = lies_modell(&text).unwrap();
    let stellung = modell.frage("Leichtestes").unwrap().stellung().unwrap();
    let struktur = Struktur::neu(&modell);
    let geprueft = struktur.pruefe(stellung.frage()).unwrap();
    let ergebnis = Mehrstart::neu(&stellung.bestes(&geprueft).unwrap().unwrap())
        .unwrap()
        .loese()
        .unwrap();
    let Bestes::Gefunden(g) = &ergebnis.bestes else {
        panic!("{:?}", ergebnis.bestes);
    };
    assert!(g.ort.zulaessig());
    let werte: HashMap<String, f64> = g
        .ort
        .frei()
        .iter()
        .map(|(id, w)| (modell.groesse(*id).unwrap().name().to_owned(), *w))
        .collect();
    let (h, t) = (werte["h"], werte["t"]);
    assert!(2.0 * t < h, "{werte:?}");
    // Der gefundene Ort rechnet ohne Umklappen.
    let mut nach = bekannt(t).to_vec();
    nach[5] = ("h", h);
    nach[4] = ("b", werte["b"]);
    loese(&modell, &nach, &["A"]).unwrap();
}

/// Das Werkzeug ist im Bild ein Knoten: Die Kanten führen zu den Größen, die es bindet, und zu den Blöcken, die seine Ergebnisse
/// nutzen. Seine inneren Größen und Blöcke sind keine eigenen Knoten.
#[test]
fn werkzeug_im_bild() {
    use wirknetz_kern::bild::{Bildart, Bildelement};
    let text = include_str!("../../modelle/rechteckrohr.wn");
    let gelesen = lies_modell_alles(text);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let modell = gelesen.modell.unwrap();
    let id = modell.werkzeug_id("Profil").unwrap();
    let knoten = Bildelement::Werkzeug(id);
    assert_eq!(
        modell.bildname(knoten),
        Some((Bildart::Werkzeug(Werkzeugart::Skizze), "Profil"))
    );
    let elemente: Vec<_> = modell.bildelemente().collect();
    assert!(elemente.contains(&knoten));
    let innen = modell.groesse_id("Profil.C.x").unwrap();
    assert!(!elemente.contains(&Bildelement::Groesse(innen)));

    let kanten = modell.werkzeugkanten(id).unwrap();
    let namen: Vec<&str> = kanten
        .gebunden
        .iter()
        .map(|&g| modell.groesse(g).unwrap().name())
        .collect();
    assert_eq!(namen, ["b", "h", "t"]);
    let nutzer: Vec<&str> = kanten
        .nutzer
        .iter()
        .map(|&b| modell.block(b).unwrap().name())
        .collect();
    assert_eq!(nutzer, ["Flächenmoment", "Fläche"]);
}

/// Ein Werkzeug umbenennen: Kopfzeile, `f(Name)`, die Pfade seiner inneren Größen
/// (`Name.P.x`), gleich von welcher Stelle aus.
#[test]
fn werkzeug_umbenennen() {
    use std::collections::BTreeMap;
    use wirknetz_kern::textstelle::Textort;
    use wirknetz_kern::umbenennen::benenne_um;
    use wirknetz_kern::verzeichnis::{Auskunft, Bedeutung, Verzeichnis};

    let text = format!(
        "{}\nquantity zc [mm] 0.. \"Höhe der Ecke C\"\nblock Ecke: zc = Profil.C.y\n",
        include_str!("../../modelle/rechteckrohr.wn")
    );
    let dateien: BTreeMap<String, String> = BTreeMap::from([("rohr.wn".to_owned(), text.clone())]);
    let auskunft = |zeile: &str, wort: &str| {
        let (nummer, inhalt) = text
            .lines()
            .enumerate()
            .find(|(_, z)| z.trim_start().starts_with(zeile))
            .unwrap();
        let byte = inhalt.find(wort).unwrap();
        let ort = Textort {
            zeile: nummer + 1,
            spalte: inhalt.get(..byte).unwrap().chars().count() + 1,
        };
        let Auskunft::Name(n) = Verzeichnis::neu("rohr.wn", &text, &dateien).auskunft(ort) else {
            panic!("kein Name bei {wort}");
        };
        n
    };
    let kopf = auskunft("sketch Profil [mm]", "Profil");
    assert_eq!(kopf.bedeutung, Bedeutung::Werkzeug(Werkzeugart::Skizze));
    // Kopf (Festlegung), zwei Funktionen, ein Pfad.
    assert_eq!(kopf.verwendungen.len(), 3, "{:?}", kopf.verwendungen);
    for (zeile, wort) in [
        ("sketch Profil [mm]", "Profil"),
        ("block Flächenmoment", "Profil"),
        ("block Ecke", "Profil"),
    ] {
        let n = auskunft(zeile, wort);
        let neu = benenne_um(&dateien, &n.ziel, "Rohr").unwrap();
        let neu = &neu.dateien.first().unwrap().text;
        assert!(neu.contains("sketch Rohr [mm] \"Rechteckrohr\""), "{neu}");
        assert!(neu.contains("I = Rohr.inertia_x()"), "{neu}");
        assert!(neu.contains("A = Rohr.area()"), "{neu}");
        assert!(neu.contains("zc = Rohr.C.y"), "{neu}");
        assert_eq!(neu.matches("Profil").count(), 1, "{neu}"); // nur im Kommentar
        let gelesen = lies_modell_alles(neu);
        assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
        assert!(gelesen.modell.unwrap().werkzeug("Rohr").is_some());
    }
    // Der Name einer Größe ist vergeben.
    assert!(benenne_um(&dateien, &kopf.ziel, "b").is_err());
}

/// Schwerpunkt und Flächenmomente um einen Punkt der Skizze (`inertia_x(S, P)`, Steiner):
/// am Rechteck von Hand; der Punkt darf `P` oder `S.P` heißen; Widerstandsmoment und
/// unbekannte Punkte sind Fehler; ein Punkt der Skizze ist keine Größe des Modells, auch wenn
/// eine Größe gleich heißt.
#[test]
#[expect(clippy::many_single_char_names, reason = "Rechteck von Hand")]
fn werte_um_einen_punkt() {
    use wirknetz_kern::umbenennen::benenne_um;
    use wirknetz_kern::verzeichnis::{Auskunft, Verzeichnis};

    let text = "\
quantity b [mm] 0.. \"Breite\"
quantity h [mm] 0.. \"Höhe\"
quantity A [mm^2] 0.. \"eine Größe, die wie ein Punkt heißt\"
quantity IyA [mm^4] 0.. \"um A\"
quantity IzA [mm^4] 0.. \"um A, z\"
quantity IyzB [mm^4] ..1e12 \"Deviation um B\"
quantity cyA [mm] 0.. \"Schwerpunkt von A aus\"
quantity I1A [mm^4] 0.. \"Hauptmoment um A\"
quantity IyC [mm^4] 0.. \"um C, mit Pfad\"
sketch R [mm]
    point A 0, 0
    point B 60, 0
    point C 60, 8
    point D 0, 8
    line A B
    line B C
    line C D
    line D A
    fix A = 0[mm], 0[mm]
    horizontal A B
    vertical B C
    horizontal C D
    vertical D A
    distance A B = b
    distance B C = h
end
block Fläche: A = R.area()
block Um_A: IyA = R.inertia_x(A)
block Um_A_z: IzA = R.inertia_y(A)
block Um_B: IyzB = R.inertia_xy(B)
block Abstand: cyA = R.centroid_x(A)
block Haupt: I1A = R.inertia_1(A)
block Um_C: IyC = R.inertia_x(R.C)
";
    let modell = lies_modell(text).unwrap();
    let (b, h) = (60.0_f64, 8.0_f64);
    let w = loese(
        &modell,
        &[("b", b), ("h", h)],
        &["IyA", "IzA", "IyzB", "cyA", "I1A", "IyC", "A"],
    )
    .unwrap();
    let (iy, iz, iyz) = (
        b * h.powi(3) / 3.0,
        h * b.powi(3) / 3.0,
        b * b * h * h / 4.0,
    );
    let mitte = f64::midpoint(iy, iz);
    let r = ((iy - iz) / 2.0).hypot(iyz);
    for (ist, soll) in w.iter().zip([iy, iz, -iyz, b / 2.0, mitte + r, iy, b * h]) {
        assert!(relativ(*ist, soll) < 1e-12, "{ist} {soll} {w:?}");
    }

    // Fehler: ein Widerstandsmoment nimmt keinen Punkt; ein unbekannter Punkt.
    for (zeile, teil) in [
        ("W = R.section_modulus_y(A)", "section_modulus_y"),
        ("W = R.inertia_x(X)", "R.X"),
    ] {
        let falsch = format!("{text}quantity W [mm^3] \"W\"\nblock Falsch: {zeile}\n");
        let gelesen = lies_modell_alles(&falsch);
        assert!(
            gelesen.fehler.iter().any(|f| f.to_string().contains(teil)),
            "{:?}",
            gelesen.fehler
        );
    }

    // Das `A` in `inertia_x(R, A)` ist der Punkt, nicht die Größe A: Umbenennen der Größe
    // lässt es stehen.
    let dateien: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::from([("r.wn".to_owned(), text.to_owned())]);
    let ort = Textort {
        zeile: 3,
        spalte: 10,
    };
    let Auskunft::Name(n) = Verzeichnis::neu("r.wn", text, &dateien).auskunft(ort) else {
        panic!("keine Auskunft zur Größe A");
    };
    let neu = benenne_um(&dateien, &n.ziel, "Fl").unwrap();
    let neu = &neu.dateien.first().unwrap().text;
    assert!(neu.contains("Fl = R.area()"), "{neu}");
    assert!(neu.contains("IyA = R.inertia_x(A)"), "{neu}");
    assert!(neu.contains("point A 0, 0"), "{neu}");
    let gelesen = lies_modell_alles(neu);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);

    // Vorschläge im zweiten Argument: die Punkte der Skizze.
    let zeile = "block X: IyA = R.inertia_x(";
    let mit = format!("{text}{zeile}");
    let vorschlaege = Verzeichnis::neu("", &mit, &KeineQuelle).vorschlaege(
        Textort {
            zeile: mit.lines().count(),
            spalte: zeile.chars().count() + 1,
        },
        &KeineQuelle,
    );
    let namen: Vec<&str> = vorschlaege.liste.iter().map(|v| v.text.as_str()).collect();
    assert_eq!(namen, ["A", "B", "C", "D"]);
    assert_eq!(vorschlaege.liste[0].art, Vorschlagsart::Punkt);
}

/// `midpoint P, A B` setzt `P` in die Mitte der Strecke und nimmt zwei Freiheitsgrade.
#[test]
fn mittelpunktbedingung() {
    let text = "\
sketch S [mm]
    point A 0, 0
    point B 10, 4
    point P 4, 1
    line A B
    fix A = 0[mm], 0[mm]
    fix B = 10[mm], 4[mm]
    midpoint P, A B
end
";
    let gelesen = lies_modell_alles(text);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let modell = gelesen.modell.unwrap();
    let eintrag = modell.werkzeug("S").unwrap();
    assert_eq!(eintrag.freiheit(&modell).frei, 0);
    let w = loese(&modell, &[], &["S.P.x", "S.P.y"]).unwrap();
    assert!(
        relativ(w[0], 5.0) < 1e-9 && relativ(w[1], 2.0) < 1e-9,
        "{w:?}"
    );

    let falsch = text.replace("midpoint P, A B", "midpoint P Q, A B");
    assert!(!lies_modell_alles(&falsch).fehler.is_empty());
}

/// Die Skizze lässt sich auch weit von der Zeichnung lösen (Maße 1 bis 500 mm statt 60 × 40):
/// Der Löser setzt erst die Lage und rechnet Fläche und Momente daraus, statt alles in einem
/// Newtonschritt zu verschieben. Früher scheiterte so ein Rohr (500 × 80, Wand 1) mit
/// „Zeichnung nicht erfüllbar“, obwohl die Werte stimmig sind.
#[test]
fn skizze_loest_weit_von_der_zeichnung() {
    let text = std::fs::read_to_string("../modelle/rechteckrohr.wn").unwrap();
    let modell = lies_modell(&text).unwrap();
    let eintrag = modell.werkzeug("Profil").unwrap();
    let Werkzeugblock::Skizze(skizze) = &eintrag.block;
    let id = |n: &str| modell.groesse_id(n).unwrap();
    for (b, h, t) in [
        (500.0, 80.0, 1.0),
        (2000.0, 150.0, 1.0),
        (150.0, 500.0, 2.0),
        (1.0, 1.0, 0.1),
        (500.0, 40.0, 5.0),
        (40.0, 10.0, 1.0),
    ] {
        let mut belegung = Belegung::default();
        for (n, w) in [("b", b), ("h", h), ("t", t)] {
            belegung.setze(id(n), w);
        }
        let zug = skizze
            .ziehe(&modell, eintrag, &belegung, None)
            .unwrap_or_else(|| panic!("{b} x {h} x {t} nicht lösbar"));
        let p = |n: &str| zug.punkte[skizze.punkt_nr(n).unwrap().nummer()];
        assert!((p("B")[0] - p("A")[0] - b).abs() < 1e-6 * b, "{b} {h} {t}");
        assert!((p("C")[1] - p("B")[1] - h).abs() < 1e-6 * h, "{b} {h} {t}");
        assert!(
            (p("E")[1] - p("A")[1] - t).abs() < 1e-6 * t.max(1.0),
            "{b} {h} {t}"
        );
    }
}
