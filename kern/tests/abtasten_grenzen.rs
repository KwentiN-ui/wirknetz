//! A1b Teil 3: Punkte, die in der Zeichnung auf einer Abschnittsgrenze zusammenfielen und nach
//! dem Lösen auseinanderliegen, geben einen Hinweis an der Antwort.
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{Antwort, Frage, Modell, Ort, Struktur};

/// Ein Bund ohne `vertical B C`: `C` liegt über `B`, solange `l1 + l2` die Länge ergibt.
fn text(senkrecht: &str, l2: &str) -> String {
    // Mit `vertical B C` ist die Länge des Bunds schon durch `A B` und `O E` bestimmt.
    let bund = if senkrecht.is_empty() {
        "distance C D = l2"
    } else {
        ""
    };
    format!(
        "\
sketch S [mm] \"Bund\"
    point O 0, 0
    point A 0, 15
    point B 40, 15
    point C 40, 20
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
    {senkrecht}
    distance O A = 15[mm]
    distance A B = 40[mm]
    distance D E = 20[mm]
    distance O E = 120[mm]
    {bund}
end

domain z [m] 0..0.12 \"Ort\"
quantity l2 [mm] 0..200 \"Länge des Bunds\"
quantity y(z) [m] \"Oberkante\"
block Kante: y = top(S, z)

question F
    known l2 = {l2}[mm]
    find y
end
"
    )
}

fn hinweise(senkrecht: &str, l2: &str) -> Vec<String> {
    let gelesen = Quelltext::lies(&text(senkrecht, l2)).modell();
    assert!(
        gelesen.fehler.is_empty(),
        "{:?}",
        gelesen
            .fehler
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
    );
    let m: &'static Modell = Box::leak(Box::new(gelesen.modell.unwrap()));
    let f = m.fragen().iter().find(|f| f.name() == "F").unwrap();
    let s = f.stellung().unwrap();
    let _: &Frage = s.frage();
    let st: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(m)));
    let g = Box::leak(Box::new(st.pruefe(s.frage()).unwrap()));
    let l = Ort::neu(g, s.belegung()).unwrap().loese().unwrap();
    let a = Antwort::aus(&l).unwrap();
    a.abtasthinweise().iter().map(ToString::to_string).collect()
}

#[test]
fn zusammenfallende_punkte_ohne_senkrechte_geben_einen_hinweis() {
    // l1 + l2 = 120: C liegt über B, kein Hinweis.
    assert!(hinweise("", "80").is_empty());
    // 70: C wandert nach rechts, der Abschnitt zwischen B und C fehlt.
    let h = hinweise("", "70");
    assert_eq!(h.len(), 1, "{h:?}");
    assert!(h[0].contains('B') && h[0].contains('C') && h[0].contains("vertical"));
}

#[test]
fn mit_senkrechter_bedingung_kein_hinweis() {
    assert!(hinweise("vertical B C", "80").is_empty());
}

/// Der Hinweis kennt die Bedingung schon, wenn die Skizze sie hat (der Klick legt sie nicht
/// doppelt an), und rundet den Abstand auf drei gültige Stellen.
#[test]
fn hinweis_weiss_ob_die_bedingung_schon_steht() {
    let h = hinweise("", "70");
    assert!(h[0].contains("10 mm"), "{h:?}");
    assert!(h[0].contains("entfallen"), "{h:?}");
}
