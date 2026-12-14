//! Die Schlüsselwörter für den Editor kommen aus den Listen, aus denen der Kern liest.

use wirknetz_kern::schluesselwoerter;

#[test]
fn schluesselwoerter_in_beiden_schreibweisen() {
    let w = schluesselwoerter();
    for wort in [
        "question", "quantity", "quantity", "symbol", "find", "cases",
    ] {
        assert!(
            w.zeilenanfang.contains(&wort),
            "{wort} fehlt am Zeilenanfang"
        );
    }
    // Die Anordnung steht nicht im Text: `layout` ist kein Schlüsselwort.
    assert!(!w.zeilenanfang.contains(&"layout"));
    for wort in ["design", "design", "depends", "over", "demand"] {
        assert!(w.ueberall.contains(&wort), "{wort} fehlt");
    }
}
