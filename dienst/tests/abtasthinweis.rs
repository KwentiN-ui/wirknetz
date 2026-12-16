//! Der Hinweis des Kerns zu auseinanderlaufenden Eckpunkten einer abgetasteten Skizze kommt mit
//! der Zeile zum Einfügen (`vertical B C`) in der Antwort des Dienstes an.

#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use dienst::{Bestand, Quelle};
use protokoll::{Eintrag, Frage, GroesseName, ModellName, Rolle};

const MODELL: &str = "\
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
    distance O A = 15[mm]
    distance A B = 40[mm]
    distance D E = 20[mm]
    distance O E = 120[mm]
    distance C D = l2
end

domain z [m] 0..0.12 \"Ort\"
quantity l2 [mm] 0..200 \"Länge des Bunds\"
quantity y(z) [m] \"Oberkante\"
block Kante: y = top(S, z)
";

fn antwort(l2: &str) -> protokoll::Antwort {
    let b = Bestand::aus_quellen([(ModellName::neu("bund"), Quelle::Text(MODELL.to_owned()))]);
    let f = Frage {
        modell: ModellName::neu("bund"),
        groessen: vec![
            Eintrag {
                groesse: GroesseName::neu("l2"),
                rolle: Rolle::Bekannt(l2.to_owned()),
            },
            Eintrag {
                groesse: GroesseName::neu("y"),
                rolle: Rolle::Gesucht,
            },
        ],
        nachweise: Vec::new(),
        start: None,
        zusatz: Vec::new(),
        wahlen: Vec::new(),
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
        spanne: None,
        achsen: Vec::new(),
    };
    b.frage(&f).unwrap()
}

#[test]
fn hinweis_mit_zeile_zum_einfuegen() {
    assert!(antwort("80").abtasthinweise.is_empty());
    let a = antwort("70");
    let [h] = a.abtasthinweise.as_slice() else {
        panic!("ein Hinweis erwartet: {:?}", a.abtasthinweise);
    };
    assert_eq!(h.skizze, "S");
    assert_eq!(h.zeile, "vertical B C");
    assert!(h.text.contains('B') && h.text.contains('C'));
}
