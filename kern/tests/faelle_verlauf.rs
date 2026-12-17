//! Abnahme M12 Teil 2: Fallwechsel im Verlauf und Tragweite bis zum ersten Wechsel.
#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::many_single_char_names,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen"
)]

use wirknetz_kern::{
    Belegung, Blockkennung, Blockname, Ende, Fallwechsel, Frage, GepruefteFrage, GroesseId, Modell,
    Ort, RechenFehler, Stelle, Struktur, Tragweitengrenze, Verlauf, Verlaufsfrage, lies_modell,
    verlauf,
};

const TABELLEN: &str = include_str!("../../pruefung/modelle/getriebestufe_tabellen.wn");

fn id(modell: &Modell, name: &str) -> GroesseId {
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

fn faktor(stelle: Stelle) -> f64 {
    stelle.faktor().unwrap()
}

/// Frage am Punkt `AP2_Stufe1` mit allen Werten des Punkts als bekannt.
fn getriebe<'m>(struktur: &Struktur<'m>, gesucht: &[&str]) -> (GepruefteFrage<'m>, Belegung) {
    let modell = struktur.modell();
    let punkt = modell.punkt("AP2_Stufe1").unwrap();
    let bekannt: Vec<&str> = punkt
        .werte()
        .iter()
        .map(|(g, _)| modell.name(*g).unwrap())
        .collect();
    let frage = struktur
        .pruefe(&Frage::aus_namen(modell, &bekannt, gesucht).unwrap())
        .unwrap();
    (frage, Belegung::aus_punkt(punkt))
}

/// Linienlast am Punkt wie im alten Rechengang: `T*1e-3/(bw*d1)*KA`.
const LINIENLAST: f64 = 205.0593e-3 / (0.035 * 0.063) * 1.1;

/// Die beiden Punkte direkt an einem Wechsel, unterhalb und oberhalb.
fn an_der_stelle(v: &Verlauf, w: &Fallwechsel) -> (usize, usize) {
    let f = faktor(w.stelle());
    let (unten, oben) = (w.punkt_unten(), w.punkt_oben());
    assert_eq!(oben, unten + 1);
    assert!(faktor(v.punkte()[unten].stelle()) <= f && f <= faktor(v.punkte()[oben].stelle()));
    let breite = faktor(v.punkte()[oben].stelle()) / faktor(v.punkte()[unten].stelle()) - 1.0;
    assert!(breite < 1e-6, "Punkte am Wechsel {breite} auseinander");
    (unten, oben)
}

#[test]
fn abnahme_13_fallwechsel_ueber_bw() {
    let modell = lies_modell(TABELLEN).unwrap();
    let struktur = Struktur::neu(&modell);
    let (frage, belegung) = getriebe(&struktur, &["sigH1", "fF"]);
    let bw = id(&modell, "bw");
    let (sig, ff) = (id(&modell, "sigH1"), id(&modell, "fF"));
    let stufen = block(&modell, "Linienlastfaktor");
    let v = verlauf(
        &frage,
        &belegung,
        &Verlaufsfrage::neu(bw).mit_faktoren(0.3, 3.0),
    )
    .unwrap();
    assert_eq!(v.ende_unten(), &Ende::Vollstaendig);
    assert_eq!(v.ende_oben(), &Ende::Vollstaendig);
    // Linienlast 102.3 am Ort, 34 bis 341 im Verlauf: Grenzen 200 und 100.
    let wechsel = v.fallwechsel();
    assert_eq!(wechsel.len(), 2, "{wechsel:?}");
    for (w, grenze, von, nach) in [(&wechsel[0], 200.0, 2, 1), (&wechsel[1], 100.0, 1, 0)] {
        assert_eq!(w.block(), stufen);
        assert_eq!((w.von(), w.nach()), (von, nach), "Grenze {grenze}");
        relativ(
            faktor(w.stelle()),
            LINIENLAST / grenze,
            1e-6,
            "Stelle des Wechsels",
        );
        // Sprung mit Wert davor und danach.
        let (unten, oben) = an_der_stelle(&v, w);
        let (pu, po) = (&v.punkte()[unten], &v.punkte()[oben]);
        assert_eq!(pu.fall(stufen), Some(von));
        assert_eq!(po.fall(stufen), Some(nach));
        let werte_ff = [3.22, 1.67, 1.0];
        relativ(
            pu.wert(ff).unwrap().wert(),
            werte_ff[von],
            1e-12,
            "fF davor",
        );
        relativ(
            po.wert(ff).unwrap().wert(),
            werte_ff[nach],
            1e-12,
            "fF danach",
        );
        let sprung = po.wert(sig).unwrap().wert() / pu.wert(sig).unwrap().wert() - 1.0;
        assert!(sprung.abs() > 1e-3, "kein Sprung in sigH1: {sprung}");
    }
    // Jeder Punkt liegt im Fall seiner Linienlast.
    for p in v.punkte() {
        let last = LINIENLAST / faktor(p.stelle());
        let soll = if last <= 100.0 {
            0
        } else if last <= 200.0 {
            1
        } else {
            2
        };
        let am_rand = (last / 100.0 - 1.0).abs() < 1e-6 || (last / 200.0 - 1.0).abs() < 1e-6;
        if !am_rand {
            assert_eq!(p.fall(stufen), Some(soll), "Linienlast {last}");
        }
    }
    // Werte gegen direkte Rechnung an einigen Punkten.
    for p in v.punkte().iter().step_by(7) {
        let mut b = belegung.clone();
        b.setze(bw, p.x());
        let l = Ort::neu(&frage, &b).unwrap().loese().unwrap();
        relativ(
            p.wert(sig).unwrap().wert(),
            l.wert(sig).unwrap(),
            1e-9,
            "sigH1",
        );
    }
}

#[test]
fn abnahme_17_tragweite_bis_zum_ersten_fallwechsel() {
    let modell = lies_modell(TABELLEN).unwrap();
    let struktur = Struktur::neu(&modell);
    let (frage, belegung) = getriebe(&struktur, &["sigH1"]);
    let bw = id(&modell, "bw");
    let v = verlauf(
        &frage,
        &belegung,
        &Verlaufsfrage::neu(bw).mit_faktoren(0.3, 3.0),
    )
    .unwrap();
    let t = v.tragweite(id(&modell, "sigH1")).unwrap();
    // Oberhalb liegt der erste Wechsel nach 2.3 %, die Kurzform weicht bis dahin kaum ab.
    let Tragweitengrenze::Bei(oben) = t.oben() else {
        panic!("{t:?}");
    };
    relativ(faktor(oben), LINIENLAST / 100.0, 1e-6, "Tragweite oben");
    // Unterhalb endet sie spätestens am Wechsel bei 200.
    let Tragweitengrenze::Bei(unten) = t.unten() else {
        panic!("{t:?}");
    };
    assert!(faktor(unten) >= LINIENLAST / 200.0 * (1.0 - 1e-6), "{t:?}");
}

const SPRUNG: &str = "quantity x [1] 0.01..20\nquantity y [1] -20..20\nquantity s [1] 0..\n\
quantity z [1] 0..\ncases S:\n  if x < 1: y = 0\n  else: y = 10\nblock X: x = s\n\
block Z: z = x + y\n";

#[test]
fn abnahme_14_zwei_kurvenstuecke() {
    let modell = lies_modell(SPRUNG).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = struktur
        .pruefe(&Frage::aus_namen(&modell, &["s"], &["z"]).unwrap())
        .unwrap();
    let (s, z) = (id(&modell, "s"), id(&modell, "z"));
    let mut belegung = Belegung::neu();
    belegung.setze(s, 0.5);
    let v = verlauf(
        &frage,
        &belegung,
        &Verlaufsfrage::neu(s).mit_faktoren(0.3, 3.0),
    )
    .unwrap();
    assert_eq!(v.ende_unten(), &Ende::Vollstaendig);
    assert_eq!(v.ende_oben(), &Ende::Vollstaendig);
    let [w] = v.fallwechsel() else {
        panic!("{:?}", v.fallwechsel());
    };
    assert_eq!(w.block(), block(&modell, "S"));
    assert_eq!((w.von(), w.nach()), (0, 1));
    relativ(faktor(w.stelle()), 2.0, 1e-6, "Stelle");
    // Zwei Kurvenstücke: z = s unterhalb, z = s + 10 oberhalb.
    for p in v.punkte() {
        let (fall, soll) = if p.x() < 1.0 {
            (0, p.x())
        } else {
            (1, p.x() + 10.0)
        };
        assert_eq!(p.fall(block(&modell, "S")), Some(fall), "s = {}", p.x());
        relativ(p.wert(z).unwrap().wert(), soll, 1e-9, "z");
    }
    let (unten, oben) = an_der_stelle(&v, w);
    relativ(
        v.punkte()[unten].wert(z).unwrap().wert(),
        1.0,
        1e-6,
        "z davor",
    );
    relativ(
        v.punkte()[oben].wert(z).unwrap().wert(),
        11.0,
        1e-6,
        "z danach",
    );
    // Die Kurzform von z trägt höchstens bis zum Wechsel.
    let t = v.tragweite(z).unwrap();
    let Tragweitengrenze::Bei(grenze) = t.oben() else {
        panic!("{t:?}");
    };
    assert!(faktor(grenze) <= 2.0 * (1.0 + 1e-6), "{t:?}");
}

#[test]
fn ende_jenseits_des_wechsels_nennt_den_fallblock() {
    // Ohne Lösung zwischen s = 1 und s = 11 (Abnahme 6).
    let modell = lies_modell(
        "quantity x [1] 0..20\nquantity y [1] -20..20\nquantity s [1] 0..\n\
         cases S:\n  if x < 1: y = 0\n  else: y = 10\nblock Summe: x + y = s\n",
    )
    .unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = struktur
        .pruefe(&Frage::aus_namen(&modell, &["s"], &["x"]).unwrap())
        .unwrap();
    let s = id(&modell, "s");
    let mut belegung = Belegung::neu();
    belegung.setze(s, 0.5);
    let v = verlauf(
        &frage,
        &belegung,
        &Verlaufsfrage::neu(s).mit_faktoren(0.3, 3.0),
    )
    .unwrap();
    assert_eq!(v.ende_unten(), &Ende::Vollstaendig);
    let Ende::NichtLoesbar {
        erreicht, fehler, ..
    } = v.ende_oben()
    else {
        panic!("{:?}", v.ende_oben());
    };
    let RechenFehler::Fallsprung { block, .. } = fehler else {
        panic!("{fehler}");
    };
    assert_eq!(block, &Blockname::Modell("S".into()));
    relativ(faktor(*erreicht), 2.0, 1e-3, "erreicht");
    assert!(v.fallwechsel().is_empty());
}
