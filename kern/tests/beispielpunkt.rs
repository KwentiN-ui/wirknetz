//! Beispielpunkt im Baustein: `point` im `component` ist eine Vorlage für Werte, die beim
//! Einsetzen mit dem Namen des Teils in einen Punkt des Modells kommt.

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{Beispielwert, lies_modell_alles};

const FEDER: &str = "\
component Feder
    port F [N] 0.. \"Kraft\"
    port s [mm] 0.. \"Weg\"
    quantity c [N/mm] 0.. \"Federrate\"
    variants Art
        Druck
        Zug
    block Hooke: F = c*s
    point Beispiel: c = 12[N/mm], s = 5[mm], Art = Zug
end
";

#[test]
fn beispielpunkt_im_baustein() {
    let text = format!("{FEDER}part f1: Feder\n");
    let gelesen = lies_modell_alles(&text);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let modell = gelesen.modell.unwrap();
    // Kein Punkt des Modells.
    assert!(modell.punkte().is_empty());
    let (_, feder) = modell.bausteine().iter().next().unwrap();
    let beispiele = feder.beispiele();
    assert_eq!(beispiele.len(), 1);
    assert_eq!(beispiele[0].name, "Beispiel");
    assert_eq!(
        beispiele[0].werte[0],
        Beispielwert {
            name: "c".into(),
            wert: "12[N/mm]".into()
        }
    );
    assert_eq!(beispiele[0].werte[2].wert, "Zug");

    // Ein Beispielpunkt nennt nur Größen des Bausteins.
    let falsch = FEDER.replace("Art = Zug", "x = 1");
    let gelesen = lies_modell_alles(&falsch);
    assert!(!gelesen.fehler.is_empty());
}

#[test]
fn beispiel_uebernehmen() {
    let text = format!("{FEDER}\npart f1: Feder\npoint P: f1.c = 20[N/mm]\n");
    let mut q = Quelltext::lies(&text);
    let beispiel = {
        let modell = q.modell().modell.unwrap();
        modell.bausteine().iter().next().unwrap().1.beispiele()[0].clone()
    };
    let u = q.uebernimm_beispiel("P", "f1", &beispiel).unwrap();
    assert!(!u.angelegt);
    assert_eq!(u.uebersprungen, ["f1.c"]);
    assert!(
        q.schreibe()
            .contains("point P: f1.c = 20[N/mm], f1.s = 5[mm], f1.Art = Zug"),
        "{}",
        q.schreibe()
    );
    assert!(q.modell().fehler.is_empty(), "{:?}", q.modell().fehler);

    // Ohne Punkt: angelegt.
    let mut q = Quelltext::lies(&format!("{FEDER}\npart f2: Feder\n"));
    let u = q.uebernimm_beispiel("Beispiel", "f2", &beispiel).unwrap();
    assert!(u.angelegt);
    assert!(u.uebersprungen.is_empty());
    let gelesen = q.modell();
    assert!(
        gelesen.fehler.is_empty(),
        "{:?}\n{}",
        gelesen.fehler,
        q.schreibe()
    );
    assert_eq!(gelesen.modell.unwrap().punkte().len(), 1);
}
