//! Die Schlüsselwörter für den Editor kommen aus den Listen, aus denen der Kern liest.

use wirknetz_kern::schluesselwoerter;

#[test]
fn schluesselwoerter_in_beiden_schreibweisen() {
    let w = schluesselwoerter();
    for wort in [
        "frage", "groesse", "größe", "bild", "symbol", "gesucht", "fälle",
    ] {
        assert!(
            w.zeilenanfang.contains(&wort),
            "{wort} fehlt am Zeilenanfang"
        );
    }
    for wort in ["waehlbar", "wählbar", "abhängig", "über", "abzudecken"] {
        assert!(w.ueberall.contains(&wort), "{wort} fehlt");
    }
}
