//! A1b Teil 4: Tauschen zwei Eckpunkte der abgetasteten Skizze nach dem Lösen die Reihenfolge,
//! meldet die Rechnung das in Worten statt einer Zahl.
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{Modell, Ort, RechenFehler, Struktur};

/// Der Bund `C D` ist `l2` lang und endet bei 120 mm; `B` liegt bei 40 mm. Über 80 mm läge `C`
/// vor `B`.
fn rechne(l2: &str) -> Result<f64, RechenFehler> {
    let text = format!(
        "\
sketch S [mm] \"Bund\"
    point O 0, 0
    point A 0, 15
    point B 40, 15
    point C 60, 20
    point D 120, 20
    point E 120, 0
    line O A
    line A B
    line B C
    line C D
    line D E
    line E O
    fix O = 0, 0
    horizontal O E
    vertical D E
    vertical O A
    horizontal A B
    horizontal C D
    distance O A = 15[mm]
    distance A B = 40[mm]
    distance D E = 20[mm]
    distance O E = 120[mm]
    distance C D = l2
end

domain z [m] 0..0.1 \"Ort\"
quantity l2 [mm] 0..200 \"Länge des Bunds\"
quantity y(z) [m] \"Oberkante\"
quantity h [m] \"Höhe bei 10 mm\"
block Kante: y = top(S, z)
block Hoehe: h = top(S, 10[mm])

question F
    known l2 = {l2}[mm]
    find h
end
"
    );
    let gelesen = Quelltext::lies(&text).modell();
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let m: &'static Modell = Box::leak(Box::new(gelesen.modell.unwrap()));
    let f = m.fragen().iter().find(|f| f.name() == "F").unwrap();
    let s = f.stellung().unwrap();
    let st: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(m)));
    let g = Box::leak(Box::new(st.pruefe(s.frage()).unwrap()));
    let l = Ort::neu(g, s.belegung()).unwrap().loese()?;
    Ok(l.wert(m.groesse_id("h").unwrap()).unwrap())
}

#[test]
fn vertauschte_ecken_melden_sich_in_worten() {
    assert!((rechne("50").unwrap() - 0.015).abs() < 1e-9);
    assert!((rechne("70").unwrap() - 0.015).abs() < 1e-9);
    let Err(fehler) = rechne("90") else {
        panic!("keine Meldung");
    };
    assert!(
        matches!(&fehler, RechenFehler::AbtastungVertauscht { links, rechts, .. }
            if links == "B" && rechts == "C"),
        "{fehler:?}"
    );
    let text = fehler.to_string();
    assert!(text.contains('B') && text.contains('C') && text.contains("Reihenfolge"));
}

/// Ein knapper Tausch (0,05 mm bei 120 mm Länge) in einer Skizze in mm wird bemerkt: Schwelle
/// und gelöste Werte stehen in derselben Einheit.
#[test]
fn knapper_tausch_in_mm_wird_bemerkt() {
    assert!(rechne("79.9").is_ok());
    assert!(matches!(
        rechne("80.05"),
        Err(RechenFehler::AbtastungVertauscht { .. })
    ));
}
