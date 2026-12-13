//! Kurzform `quantity A [m^2] = Formel`: ein gleichnamiger Block in der Zeile der Größe.
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use wirknetz_kern::{
    Belegung, Frage, Inhalt, LeseUrsache, Modell, Ort, Struktur, lies_modell, lies_modell_alles,
};

const KURZ: &str = "\
quantity d   [mm]                       \"Durchmesser\"
quantity A   [mm^2] = pi*d^2/4          \"Querschnitt\"
quantity F   [N]    demand
quantity sig [MPa]  = F/A
";

const LANG: &str = "\
quantity d   [mm]   \"Durchmesser\"
quantity A   [mm^2] \"Querschnitt\"
quantity F   [N]    demand
quantity sig [MPa]
block A:   A = pi*d^2/4
block sig: sig = F/A
";

fn loese(modell: &Modell, bekannt: &[(&str, f64)], gesucht: &str) -> f64 {
    let namen: Vec<&str> = bekannt.iter().map(|(n, _)| *n).collect();
    let frage = Frage::aus_namen(modell, &namen, &[gesucht]).unwrap();
    let gepruefte = Struktur::neu(modell).pruefe(&frage).unwrap();
    let mut werte = Belegung::neu();
    for (name, wert) in bekannt {
        werte.setze(modell.groesse_id(name).unwrap(), *wert);
    }
    let loesung = Ort::neu(&gepruefte, &werte).unwrap().loese().unwrap();
    loesung.wert(modell.groesse_id(gesucht).unwrap()).unwrap()
}

#[test]
fn kurzform_ist_ein_gleichnamiger_block() {
    let kurz = lies_modell(KURZ).unwrap();
    let lang = lies_modell(LANG).unwrap();
    for name in ["A", "sig"] {
        let b = kurz.block_id(name).unwrap();
        let g = kurz.groesse_id(name).unwrap();
        assert_eq!(kurz.groesse_der_formel(b), Some(g));
        assert_eq!(kurz.formel_der_groesse(g), Some(b));
        assert!(matches!(
            kurz.block(b).unwrap().inhalt(),
            Inhalt::Gleichung { .. }
        ));
        assert_eq!(
            kurz.block(b).unwrap().inhalt(),
            lang.block(lang.block_id(name).unwrap()).unwrap().inhalt()
        );
    }
    assert_eq!(
        kurz.groesse(kurz.groesse_id("A").unwrap())
            .unwrap()
            .beschreibung(),
        Some("Querschnitt")
    );
    assert_eq!(
        kurz.formeltext(kurz.groesse_id("A").unwrap()),
        Some("pi*d^2/4")
    );
    // Vorwärts und rückwärts wie mit Blöcken.
    let sig = loese(&kurz, &[("F", 1000.0), ("d", 0.01)], "sig");
    assert!((sig - 1000.0 / (std::f64::consts::PI * 0.01_f64.powi(2) / 4.0)).abs() < 1.0);
    let d = loese(&kurz, &[("F", 1000.0), ("sig", sig)], "d");
    assert!((d - 0.01).abs() < 1e-9);
    // Die Ebene zeigt keinen eigenen Block.
    assert!(
        kurz.bildelemente()
            .all(|e| !matches!(e, wirknetz_kern::bild::Bildelement::Block(_)))
    );
}

#[test]
fn fehler_in_der_formel_trifft_die_formel() {
    let text = "quantity A [m^2] = pi*q^2/4 \"Fläche\"\n";
    let gelesen = lies_modell_alles(text);
    let f = &gelesen.fehler[0];
    assert!(f.ursache.fehlende_groesse() == Some("q"), "{f}");
    assert_eq!(f.stelle.spalte, 23, "{f}");
    // Die Größe selbst bleibt angelegt.
    assert!(gelesen.modell.unwrap().groesse_id("A").is_some());
    let leer = lies_modell_alles("quantity A [m^2] = \"Fläche\"\n");
    assert!(matches!(leer.fehler[0].ursache, LeseUrsache::FormelFehlt));
}

fn quelltext(text: &str) -> wirknetz_kern::quelltext::Quelltext {
    wirknetz_kern::quelltext::Quelltext::lies(text)
}

#[test]
fn formatieren_setzt_die_formel_in_eine_spalte() {
    let text = "quantity d [mm] \"Durchmesser\"\nquantity A [mm^2] =pi*d^2/4   \"Querschnitt\"\nquantity Fmax [N] demand 0..10   =  A*2[N/mm^2]\n";
    let f = quelltext(text).formatiert();
    assert_eq!(
        f.text,
        "quantity d     [mm]                                 \"Durchmesser\"\n\
         quantity A     [mm^2]                = pi*d^2/4     \"Querschnitt\"\n\
         quantity Fmax  [N]     demand 0..10  = A*2[N/mm^2]\n",
        "{}",
        f.text
    );
    // Formatiert liest sich als dasselbe Modell, und zweimal ist einmal.
    assert_eq!(quelltext(&f.text).formatiert().text, f.text);
    lies_modell(&f.text).unwrap();
}

#[test]
fn umbenennen_erfasst_formeln_in_groessenzeilen() {
    let mut q = quelltext(KURZ);
    q.benenne_um(
        wirknetz_kern::quelltext::Umbenennung::Groesse(None),
        "d",
        "D",
    )
    .unwrap();
    let text = q.schreibe();
    assert!(text.contains("quantity D "), "{text}");
    assert!(text.contains("= pi*D^2/4"), "{text}");
    lies_modell(&text).unwrap();
    // Umbenennen der Größe mit Formel benennt ihren Block mit.
    q.benenne_um(
        wirknetz_kern::quelltext::Umbenennung::Groesse(None),
        "A",
        "Aq",
    )
    .unwrap();
    let m = lies_modell(&q.schreibe()).unwrap();
    assert!(m.block_id("Aq").is_some());
    assert!(m.formel_der_groesse(m.groesse_id("Aq").unwrap()).is_some());
}

#[test]
fn umwandeln_in_block_und_zurueck() {
    use wirknetz_kern::quelltext::Elementart;
    let text = "\
component Stab
    port     d [mm]
    quantity A [mm^2] = pi*d^2/4  \"Querschnitt\"  # Kreis
end
part s: Stab
";
    let mut q = quelltext(text);
    let platz = q.finde(Elementart::Groesse, "A", Some("Stab")).unwrap();
    q.formel_als_block(platz).unwrap();
    let block = q.schreibe();
    assert_eq!(
        block,
        "\
component Stab
    port     d [mm]
    quantity A [mm^2] \"Querschnitt\"  # Kreis
    block A: A = pi*d^2/4
end
part s: Stab
",
    );
    let platz = q.finde(Elementart::Block, "A", Some("Stab")).unwrap();
    q.block_als_formel(platz).unwrap();
    assert_eq!(
        q.schreibe(),
        "\
component Stab
    port     d [mm]
    quantity A [mm^2] = pi*d^2/4 \"Querschnitt\"  # Kreis
end
part s: Stab
"
    );
    // Ohne Formel oder ohne passenden Block geht es nicht, der Text bleibt.
    let vorher = q.schreibe();
    let d = q.finde(Elementart::Groesse, "d", Some("Stab")).unwrap();
    assert!(q.formel_als_block(d).is_err());
    let mut q2 = quelltext("quantity a [1]\nquantity b [1]\nblock B: a = 2*b\n");
    let b = q2.finde(Elementart::Block, "B", None).unwrap();
    assert!(q2.block_als_formel(b).is_err());
    assert_eq!(q.schreibe(), vorher);
}

#[test]
fn kurzform_in_der_frage() {
    let text = "\
quantity d [m]
quantity A [m^2] = pi*d^2/4
question Volumen
    quantity V [m^3] = A*2[m]
    known d = 0.1[m]
    find  V
end
";
    let m = lies_modell(text).unwrap();
    let f = m.frage("Volumen").unwrap();
    assert!(f.ist_stellbar(), "{f:?}");
    let bloecke: Vec<_> = f
        .eintraege()
        .iter()
        .filter_map(|e| match e.inhalt {
            wirknetz_kern::Frageinhalt::Zusatzblock(id) => f.zusatzblock(id),
            _ => None,
        })
        .collect();
    assert_eq!(bloecke.len(), 1);
    assert_eq!(bloecke[0].name(), "V");
}

#[test]
fn formel_setzen_ersetzen_und_wegnehmen() {
    use wirknetz_kern::quelltext::Elementart;
    let mut q = quelltext("quantity d [mm]\nquantity A [mm^2] demand  \"Fläche\"  # Kommentar\n");
    let a = q.finde(Elementart::Groesse, "A", None).unwrap();
    assert_eq!(q.groessenformel(a), None);
    q.setze_groessenformel(a, Some("pi*d^2/4")).unwrap();
    assert!(
        q.schreibe()
            .contains("demand = pi*d^2/4  \"Fläche\"  # Kommentar"),
        "{}",
        q.schreibe()
    );
    assert_eq!(q.groessenformel(a), Some("pi*d^2/4"));
    q.setze_groessenformel(a, Some("d^2")).unwrap();
    assert!(
        q.schreibe().contains("demand = d^2  \"Fläche\""),
        "{}",
        q.schreibe()
    );
    // Eine unbekannte Größe in der Formel verhindert die Änderung.
    assert!(q.setze_groessenformel(a, Some("q^2")).is_err());
    q.setze_groessenformel(a, None).unwrap();
    assert_eq!(
        q.schreibe(),
        "quantity d [mm]\nquantity A [mm^2] demand \"Fläche\"  # Kommentar\n"
    );
}
