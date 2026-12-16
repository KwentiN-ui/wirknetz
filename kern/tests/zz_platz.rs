use wirknetz_kern::lies_modell;
const FORMEN: &str = include_str!("../../modelle/kragarm_formen.wn");
#[test]
fn platz() {
    let t = FORMEN.replace("quantity A [mm^2] 0.. = area(Profil)       \"Fläche\"\n", "quantity A [mm^2] 0.. = area(Profil)       \"Fläche\"\nquantity H [mm] 0.. = top(Profil, 5[mm]) \"Höhe\"\n");
    eprintln!(
        "{:?}",
        lies_modell(&t).map(|_| ()).map_err(|e| e.to_string())
    );
    let t = FORMEN.replace("quantity A [mm^2] 0.. = area(Profil)       \"Fläche\"\n", "quantity A [mm^2] 0.. = area(Profil)       \"Fläche\"\nquantity H [mm] 0.. = max_x(Profil) \"Breite\"\n");
    eprintln!(
        "{:?}",
        lies_modell(&t).map(|_| ()).map_err(|e| e.to_string())
    );
}

#[test]
fn feld() {
    let t = FORMEN.replace("quantity A [mm^2] 0.. = area(Profil)       \"Fläche\"\n", "quantity A [mm^2] 0.. = area(Profil)       \"Fläche\"\ndomain z [mm] 0..max_x(Profil)\nquantity H(z) [mm] 0.. = top(Profil, z) \"Höhe\"\n");
    eprintln!(
        "FELD {:?}",
        lies_modell(&t).map(|_| ()).map_err(|e| e.to_string())
    );
}
