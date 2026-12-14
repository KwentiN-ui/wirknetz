//! Abnahme M13 Teil 1: Stärke-Blöcke rechnen relativ zum Punkt der Frage.
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::fmt::Write as _;

use wirknetz_kern::{
    Antwort, Belegung, Blockkennung, Blockname, Eingesetzt, Frage, GepruefteFrage, Gueltigkeit,
    LeseUrsache, Modell, ModellFehler, Ort, RechenFehler, Rechengang, Schritt, Struktur,
    Wissensform, lies_modell,
};

const GETRIEBE: &str = include_str!("../../modelle/getriebestufe_gerade.wn");

fn id(modell: &Modell, name: &str) -> wirknetz_kern::GroesseId {
    modell.groesse_id(name).unwrap()
}

fn block(modell: &Modell, name: &str) -> Blockkennung {
    Blockkennung::Modell(modell.block_id(name).unwrap())
}

fn relativ(ist: f64, soll: f64, toleranz: f64, was: &str) {
    assert!(
        ((ist - soll) / soll).abs() <= toleranz,
        "{was}: {ist:.15e} statt {soll:.15e}"
    );
}

/// Frage mit dem Punkt als Bezug, wenn einer genannt ist.
fn frage<'m>(
    struktur: &Struktur<'m>,
    bekannt: &[&str],
    gesucht: &[&str],
    punkt: Option<&str>,
) -> GepruefteFrage<'m> {
    let modell = struktur.modell();
    let mut f = Frage::aus_namen(modell, bekannt, gesucht).unwrap();
    if let Some(p) = punkt {
        f = f.mit_bezug(modell.punkt(p).unwrap());
    }
    struktur.pruefe(&f).unwrap()
}

const POTENZ: &str = "quantity x [1] 0..\nquantity y [1] 0..\nblock Gesetz: scaling y^1 * x^-2\n\
point P: x = 2, y = 8\n";

#[test]
fn abnahme_1_staerke_am_bezug() {
    let modell = lies_modell(POTENZ).unwrap();
    let struktur = Struktur::neu(&modell);
    let (x, y) = (id(&modell, "x"), id(&modell, "y"));
    let f = frage(&struktur, &["x"], &["y"], Some("P"));
    let mut b = Belegung::neu();
    b.setze(x, 3.0);
    let l = Ort::neu(&f, &b).unwrap().loese().unwrap();
    relativ(l.wert(y).unwrap(), 18.0, 1e-12, "y(3)");
    relativ(l.einfluss(y, x).unwrap().wert(), 2.0, 1e-9, "Exponent");
    let antwort = Antwort::aus(&l).unwrap();
    let k = antwort.ergebnis(y).unwrap().kennzeichnung();
    assert_eq!(k.form(), Wissensform::Staerke);
    assert_eq!(k.bloecke(), &[block(&modell, "Gesetz")]);
    assert_eq!(antwort.bezug(), Some("P"));

    // Ohne Punkt: der eigene Fehler mit Block und fehlenden Größen.
    let ohne = frage(&struktur, &["x"], &["y"], None);
    let fehler = Ort::neu(&ohne, &b).unwrap().loese().unwrap_err();
    let RechenFehler::OhneBezug {
        block: name,
        punkt,
        fehlend,
    } = &fehler
    else {
        panic!("{fehler}");
    };
    assert_eq!(name, &Blockname::Modell("Gesetz".into()));
    assert_eq!(punkt, &None);
    assert_eq!(fehlend, &["y", "x"], "in der Reihenfolge des Blocks");
    // Ein Punkt, der eine Größe des Blocks nicht belegt.
    let modell = lies_modell(&format!("{POTENZ}point Q: x = 2\n")).unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, &["x"], &["y"], Some("Q"));
    let fehler = Ort::neu(&f, &b).unwrap().loese().unwrap_err();
    assert!(
        matches!(&fehler, RechenFehler::OhneBezug { punkt: Some(p), fehlend, .. }
            if p == "Q" && fehlend == &["y"]),
        "{fehler}"
    );
    assert!(
        fehler.to_string().contains("\"Q\" belegt y nicht"),
        "{fehler}"
    );
}

/// Baut den Text eines Stärke-Blocks aus den gelösten Werten am Punkt.
type Ersatz = dyn Fn(&dyn Fn(&str) -> f64) -> String;

/// Löst das Getriebe am Punkt `AP2_Stufe1` mit Formeln und gibt den Modelltext zurück, in
/// dem `block` durch `ersatz` ersetzt ist und der Punkt zusätzlich die gelösten Werte
/// trägt, die der Stärke-Block als Bezug braucht.
fn getriebe_mit_staerke(block: &str, ersatz: &Ersatz) -> String {
    let modell = lies_modell(GETRIEBE).unwrap();
    let struktur = Struktur::neu(&modell);
    let punkt = modell.punkt("AP2_Stufe1").unwrap();
    let bekannt: Vec<&str> = punkt
        .werte()
        .iter()
        .map(|(g, _)| modell.name(*g).unwrap())
        .collect();
    let f = frage(&struktur, &bekannt, &["sigH1"], None);
    let l = Ort::neu(&f, &Belegung::aus_punkt(punkt))
        .unwrap()
        .loese()
        .unwrap();
    let wert = |n: &str| l.wert(id(&modell, n)).unwrap();
    let mut text = String::new();
    for zeile in GETRIEBE.lines() {
        if zeile.starts_with(&format!("block {block}:")) {
            let _ = writeln!(text, "block {block}: scaling {}", ersatz(&wert));
        } else if zeile.starts_with("point AP2_Stufe1:") {
            let _ = write!(text, "{zeile}");
            for n in ["u", "d1", "Ft", "v", "KV", "ZH", "Zeps", "sigH1"] {
                let einheit = modell.groesse(id(&modell, n)).unwrap().einheit();
                let w = wirknetz_kern::wertangabe::mit_einheit(&wert(n).to_string(), einheit);
                let _ = write!(text, ", {n} = {w}");
            }
            text.push('\n');
        } else {
            text.push_str(zeile);
            text.push('\n');
        }
    }
    text
}

/// `sigH1` am Punkt und mit einer geänderten bekannten Größe, aus dem Getriebe mit Formeln
/// und mit dem Stärke-Block, dazu die Antwort mit Stärke an der geänderten Stelle.
fn vergleich(text: &str, groesse: &str, faktor: f64) -> ([f64; 2], [f64; 2], Antwort) {
    let mit_formel = lies_modell(GETRIEBE).unwrap();
    let mit_staerke = lies_modell(text).unwrap();
    let rechne = |modell: &Modell, faktor: f64| {
        let struktur = Struktur::neu(modell);
        let punkt = modell.punkt("AP2_Stufe1").unwrap();
        let bekannt: Vec<&str> = mit_formel
            .punkt("AP2_Stufe1")
            .unwrap()
            .werte()
            .iter()
            .map(|(g, _)| mit_formel.name(*g).unwrap())
            .collect();
        let f = frage(&struktur, &bekannt, &["sigH1"], Some("AP2_Stufe1"));
        let mut b = Belegung::aus_punkt(punkt);
        let g = id(modell, groesse);
        b.setze(g, b.wert(g).unwrap() * faktor);
        let l = Ort::neu(&f, &b).unwrap().loese().unwrap();
        (
            l.wert(id(modell, "sigH1")).unwrap(),
            Antwort::aus(&l).unwrap(),
        )
    };
    let (formel_am_punkt, _) = rechne(&mit_formel, 1.0);
    let (formel_weg, _) = rechne(&mit_formel, faktor);
    let (staerke_am_punkt, _) = rechne(&mit_staerke, 1.0);
    let (staerke_weg, antwort) = rechne(&mit_staerke, faktor);
    (
        [formel_am_punkt, formel_weg],
        [staerke_am_punkt, staerke_weg],
        antwort,
    )
}

#[test]
fn abnahme_2_pressung_als_staerke() {
    // sigH1 = sqrt(Ft/(bw*d1)*(u+1)/u*KA*KV*KHb)*ZE*ZH*Zeps; (u+1)/u ist kein Potenzgesetz,
    // sein Exponent am Punkt ist -1/(u+1).
    let text = getriebe_mit_staerke("Pressung Ritzel", &|wert| {
        format!(
            "sigH1^1 * Ft^-0.5 * bw^0.5 * d1^0.5 * u^{} * KA^-0.5 * KV^-0.5 * KHb^-0.5 * \
             ZE^-1 * ZH^-1 * Zeps^-1",
            0.5 / (wert("u") + 1.0)
        )
    });
    let ([formel_punkt, formel_weg], [staerke_punkt, staerke_weg], antwort) =
        vergleich(&text, "bw", 1.1);
    relativ(staerke_punkt, formel_punkt, 1e-12, "am Punkt");
    // In bw ist die Formel ein Potenzgesetz.
    relativ(staerke_weg, formel_weg, 1e-9, "bw mal 1.1");
    relativ(
        formel_weg / formel_punkt,
        1.1_f64.powf(-0.5),
        1e-9,
        "Probe der Formel",
    );
    let modell = lies_modell(&text).unwrap();
    let k = antwort
        .ergebnis(id(&modell, "sigH1"))
        .unwrap()
        .kennzeichnung();
    assert_eq!(k.form(), Wissensform::Staerke);
    assert_eq!(k.bloecke(), &[block(&modell, "Pressung Ritzel")]);
    assert_eq!(antwort.bezug(), Some("AP2_Stufe1"));
}

#[test]
fn abnahme_3_dynamikfaktor_als_staerke() {
    // KV = 1 + A mit A = fK*z1*v*sqrt(u^2/(1+u^2))*1e-5: Exponent von fK, z1 und v am Punkt
    // ist A/(1+A), von u zusätzlich mal 1/(1+u^2). Kein Potenzgesetz.
    let text = getriebe_mit_staerke("Dynamikfaktor", &|wert| {
        let c = (wert("KV") - 1.0) / wert("KV");
        let u = wert("u");
        format!(
            "KV^1 * fK^{} * z1^{} * v^{} * u^{}",
            -c,
            -c,
            -c,
            -c / (1.0 + u * u)
        )
    });
    let ([formel_punkt, formel_weg], [staerke_punkt, staerke_weg], antwort) =
        vergleich(&text, "n", 1.5);
    relativ(staerke_punkt, formel_punkt, 1e-12, "am Punkt");
    let abweichung = staerke_weg / formel_weg - 1.0;
    println!("Dynamikfaktor als Stärke, n mal 1.5: sigH1 weicht um {abweichung:e} ab");
    // Festgehalten: Die Stärke unterschätzt sigH1 um 0.76 % (-7.5898e-3), denn sie
    // schreibt KV = 1.285 mit dem Exponenten 0.222 fort: 1.406 statt 1.428.
    assert!(
        (-7.60e-3..-7.58e-3).contains(&abweichung),
        "Abweichung {abweichung:e}"
    );
    let modell = lies_modell(&text).unwrap();
    let k = antwort
        .ergebnis(id(&modell, "sigH1"))
        .unwrap()
        .kennzeichnung();
    assert!(k.ist_naeherung());
    assert_eq!(k.bloecke(), &[block(&modell, "Dynamikfaktor")]);
    assert_eq!(antwort.bezug(), Some("AP2_Stufe1"));
}

#[test]
fn abnahme_4_rechengang_mit_staerke() {
    let modell = lies_modell(
        "quantity x [1] 0..\nquantity y [1] 0..\nquantity z [1] 0..\nblock Gesetz: scaling y^1 * x^-2\n\
         block Doppelt: z = 2*y\npoint P: x = 2, y = 8\n",
    )
    .unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, &["x"], &["z"], Some("P"));
    let mut b = Belegung::neu();
    b.setze(id(&modell, "x"), 3.0);
    let l = Ort::neu(&f, &b).unwrap().loese().unwrap();
    let gang = Rechengang::aus(&l);
    let nahe = Gueltigkeit::NaheBezug {
        faelle: Vec::new(),
        segmente: Vec::new(),
        ast_des_orts: false,
    };
    let [
        Schritt::Formel {
            block: b0,
            gueltigkeit: g0,
            ..
        },
        Schritt::Formel {
            gueltigkeit: g1, ..
        },
    ] = gang.schritte()
    else {
        panic!("{:?}", gang.schritte());
    };
    assert_eq!(*b0, block(&modell, "Gesetz"));
    assert_eq!(g0, &nahe);
    assert_eq!(g1, &Gueltigkeit::Allgemein);
    let text = gang.text(&f);
    assert!(text.contains("y = 8*(x/2)^2 (nahe dem Bezug P)"), "{text}");
    // Eingesetzt trägt die Nähe zum Bezug weiter.
    let Some(Eingesetzt::Geschlossen {
        ausdruck,
        gueltigkeit,
    }) = gang.eingesetzt(id(&modell, "z"))
    else {
        panic!("{:?}", gang.eingesetzt(id(&modell, "z")));
    };
    assert_eq!(gueltigkeit, nahe);
    relativ(
        ausdruck.wert(&|g| b.wert(g)).unwrap(),
        36.0,
        1e-12,
        "z eingesetzt",
    );
    assert_eq!(Gueltigkeit::Allgemein.und(nahe.clone()), nahe);
}

#[test]
fn abnahme_5_staerke_mit_vorzeichen() {
    let fehler =
        lies_modell("quantity x [1] -1..1\nquantity y [1] 0..\nblock Gesetz: scaling y * x^2\n")
            .unwrap_err();
    assert!(
        matches!(
            &fehler.ursache,
            LeseUrsache::Modell(ModellFehler::StaerkeMitVorzeichen { block, groesse })
                if block == "Gesetz" && groesse == "x"
        ),
        "{fehler}"
    );
}

#[test]
fn wissensform_ist_geordnet() {
    assert!(Wissensform::Abhaengigkeit < Wissensform::Richtung);
    assert!(Wissensform::Richtung < Wissensform::Staerke);
    assert!(Wissensform::Staerke < Wissensform::Verlauf);
    let modell = lies_modell(
        "quantity a [1] 0..\nquantity b [1] 0..\nquantity c [1] 0..\nblock A: depends a, b\n\
         block W: balance a | b\nblock S: scaling a * b^2\nblock G: c = a\n",
    )
    .unwrap();
    let form = |n: &str| {
        modell
            .bloecke()
            .iter()
            .find(|(_, b)| b.name() == n)
            .unwrap()
            .1
    };
    assert_eq!(form("A").wissensform(), Wissensform::Abhaengigkeit);
    assert_eq!(form("W").wissensform(), Wissensform::Richtung);
    assert_eq!(form("S").wissensform(), Wissensform::Staerke);
    assert_eq!(form("G").wissensform(), Wissensform::Verlauf);
}
