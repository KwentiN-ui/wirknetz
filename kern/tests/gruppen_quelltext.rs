//! G1 Teil 3: Blöcke mit mehreren Zeilen schreiben, umbenennen und im Verzeichnis.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::collections::BTreeMap;

use wirknetz_kern::quelltext::{Aenderungsfehler, Elementart, Platz, Quelltext};
use wirknetz_kern::textstelle::Textort;
use wirknetz_kern::umbenennen::benenne_um;
use wirknetz_kern::verzeichnis::{Auskunft, Verzeichnis};

const KOPF: &str = "quantity F [N]\nquantity d [mm] 0..\nquantity A [mm^2] 0..\nquantity sig [MPa]\nquantity sig_zul [MPa]\n";
const FRAGE: &str = "question Q\n    known  F = 1[kN], d = 10[mm], sig_zul = 200[MPa]\n    find   sig\n    checks Nachweis\nend\n";

/// Drei einzelne Blöcke, eine Zeile davor und danach, und die Frage.
fn einzeln() -> String {
    format!(
        "{KOPF}# davor\nblock Flaeche: A = pi*d^2/4\nblock Spannung: sig = F/A\nblock Nachweis: sig <= sig_zul\n# danach\n{FRAGE}"
    )
}

fn gruppe() -> String {
    format!(
        "{KOPF}# davor\nblock System:\n    Flaeche:  A = pi*d^2/4\n    Spannung: sig = F/A\n    Nachweis: sig <= sig_zul\n# danach\n{FRAGE}"
    )
}

fn platz(q: &Quelltext, name: &str) -> Platz {
    q.finde(Elementart::Block, name, None).unwrap()
}

/// Der Text liest ohne Fehler.
fn liest(q: &Quelltext) {
    let fehler = q.modell().fehler;
    assert!(fehler.is_empty(), "{fehler:?}\n{}", q.schreibe());
}

#[test]
fn zeilen_anfuegen_aendern_verschieben_entfernen() {
    let mut q = Quelltext::lies(&gruppe());
    let p = platz(&q, "System");
    q.fuege_gruppenzeile_ein(p, 3, Some("Reserve"), "sig_zul = 200[MPa]  ")
        .unwrap();
    assert!(
        q.schreibe()
            .contains("    Nachweis: sig <= sig_zul\n    Reserve: sig_zul = 200[MPa]\n# danach"),
        "{}",
        q.schreibe()
    );
    q.setze_gruppenzeile(p, 3, None, "sig_zul = 250[MPa]")
        .unwrap();
    assert!(q.schreibe().contains("    sig_zul = 250[MPa]\n# danach"));
    q.verschiebe_gruppenzeile(p, 3, 0).unwrap();
    assert!(
        q.schreibe()
            .contains("block System:\n    sig_zul = 250[MPa]\n    Flaeche:")
    );
    q.entferne_gruppenzeile(p, 0).unwrap();
    assert_eq!(q.schreibe(), gruppe());
    // Nachbarzeilen außerhalb des Stücks blieben zeichengenau.
    assert!(q.schreibe().starts_with(&format!("{KOPF}# davor\n")));
    assert!(q.schreibe().ends_with(&format!("# danach\n{FRAGE}")));
    // Fehler: falsche Zeile, Zeilenumbruch im Inhalt, leerer Inhalt.
    assert!(matches!(
        q.entferne_gruppenzeile(p, 9),
        Err(Aenderungsfehler::KeineGruppenzeile { .. })
    ));
    assert!(
        q.fuege_gruppenzeile_ein(p, 0, None, "a = 1\nb = 2")
            .is_err()
    );
    assert!(q.fuege_gruppenzeile_ein(p, 0, None, "  ").is_err());
    assert_eq!(q.schreibe(), gruppe());
}

#[test]
fn zeile_aendern_zieht_checks_mit() {
    let mut q = Quelltext::lies(&gruppe().replace("checks Nachweis", "checks System: Nachweis"));
    let p = platz(&q, "System");
    q.setze_gruppenzeile(p, 2, Some("Pruefung"), "sig <= sig_zul")
        .unwrap();
    assert!(
        q.schreibe().contains("checks System: Pruefung\n"),
        "{}",
        q.schreibe()
    );
    liest(&q);
}

#[test]
fn einzeiligen_block_mehrzeilig_machen_und_zurueck() {
    let text = format!("{KOPF}block Flaeche: A = pi*d^2/4  # k\n{FRAGE}");
    let mut q = Quelltext::lies(&text);
    q.block_mehrzeilig(platz(&q, "Flaeche")).unwrap();
    assert_eq!(
        q.schreibe(),
        format!("{KOPF}block Flaeche:  # k\n    A = pi*d^2/4\n{FRAGE}")
    );
    liest(&q);
    // Entfernen der vorletzten Zeile macht sie nicht von selbst einzeilig.
    let p = platz(&q, "Flaeche");
    q.fuege_gruppenzeile_ein(p, 1, None, "d = 10[mm]").unwrap();
    q.entferne_gruppenzeile(p, 1).unwrap();
    assert!(
        q.schreibe()
            .contains("block Flaeche:  # k\n    A = pi*d^2/4\n")
    );
    q.gruppe_einzeilig(p).unwrap();
    assert!(
        q.schreibe().contains("block Flaeche: A = pi*d^2/4  # k\n"),
        "{}",
        q.schreibe()
    );
    // Mit zwei Zeilen geht es nicht.
    q.block_mehrzeilig(platz(&q, "Flaeche")).unwrap();
    q.fuege_gruppenzeile_ein(platz(&q, "Flaeche"), 1, None, "d = 10[mm]")
        .unwrap();
    assert!(matches!(
        q.gruppe_einzeilig(platz(&q, "Flaeche")),
        Err(Aenderungsfehler::NichtUmwandelbar { .. })
    ));
}

#[test]
fn zusammenfassen_und_aufteilen_geben_den_ausgangstext() {
    let mut q = Quelltext::lies(&einzeln());
    let plaetze = [
        platz(&q, "Flaeche"),
        platz(&q, "Spannung"),
        platz(&q, "Nachweis"),
    ];
    q.fasse_bloecke_zusammen(&plaetze, "System").unwrap();
    assert_eq!(
        q.schreibe(),
        gruppe()
            .replace("Flaeche:  A", "Flaeche: A")
            .replace("checks Nachweis", "checks System: Nachweis")
    );
    liest(&q);
    // Die Frage meint dieselbe Ungleichung wie vorher.
    let nachweise = |q: &Quelltext| -> Vec<String> {
        let m = q.modell().modell.unwrap();
        let frage = m
            .fragen()
            .first()
            .unwrap()
            .stellung()
            .unwrap()
            .frage()
            .clone();
        frage
            .nachweise()
            .iter()
            .map(|k| match k {
                wirknetz_kern::Blockkennung::Modell(b) => {
                    format!("{:?}", m.block(*b).unwrap().inhalt())
                }
                wirknetz_kern::Blockkennung::Zusatz(_) => String::new(),
            })
            .collect()
    };
    let vorher = nachweise(&Quelltext::lies(&einzeln()));
    assert_eq!(vorher.len(), 1);
    assert_eq!(nachweise(&q), vorher);
    q.teile_gruppe_auf(platz(&q, "System")).unwrap();
    assert_eq!(q.schreibe(), einzeln());
    liest(&q);
    assert_eq!(nachweise(&q), vorher);
}

#[test]
fn zusammenfassen_von_gruppen_und_blocken_und_herausloesen() {
    let text = format!(
        "{KOPF}block Teil:\n    Flaeche: A = pi*d^2/4\n    sig = F/A\nblock Nachweis: sig <= sig_zul\n{FRAGE}"
    );
    let mut q = Quelltext::lies(&text);
    q.fasse_bloecke_zusammen(&[platz(&q, "Teil"), platz(&q, "Nachweis")], "Alles")
        .unwrap();
    assert_eq!(
        q.schreibe(),
        format!(
            "{KOPF}block Alles:\n    Flaeche: A = pi*d^2/4\n    sig = F/A\n    Nachweis: sig <= sig_zul\n{}",
            FRAGE.replace("checks Nachweis", "checks Alles: Nachweis")
        )
    );
    liest(&q);
    q.loese_zeile_heraus(platz(&q, "Alles"), 2).unwrap();
    assert!(q.schreibe().contains("block Alles:\n    Flaeche: A = pi*d^2/4\n    sig = F/A\nblock Nachweis: sig <= sig_zul\n"), "{}", q.schreibe());
    assert!(q.schreibe().contains("checks Nachweis\n"));
    liest(&q);
    // Unbenannte Zeilen heißen beim Aufteilen nach der Gruppe.
    q.teile_gruppe_auf(platz(&q, "Alles")).unwrap();
    assert!(
        q.schreibe()
            .contains("block Flaeche: A = pi*d^2/4\nblock Alles 1: sig = F/A\n"),
        "{}",
        q.schreibe()
    );
    liest(&q);
}

#[test]
fn was_sich_nicht_zusammenfassen_laesst() {
    let text = format!(
        "{KOPF}block Flaeche: A = pi*d^2/4\ncases Fall:\n    if d > 5: sig = 1\n    else: sig = 2\n{FRAGE}"
    );
    let q = Quelltext::lies(&text);
    let mut k = q.clone();
    let faelle = q.finde(Elementart::Block, "Fall", None).unwrap();
    let r = k.fasse_bloecke_zusammen(&[platz(&q, "Flaeche"), faelle], "G");
    assert!(
        matches!(r, Err(Aenderungsfehler::NichtZusammenfassbar { .. })),
        "{r:?}"
    );
    assert_eq!(k.schreibe(), text);
}

fn ziel_bei(text: &str, zeile: &str, wort: &str, n: usize) -> wirknetz_kern::verzeichnis::Ziel {
    let dateien: BTreeMap<String, String> = BTreeMap::new();
    let (nummer, inhalt) = text
        .lines()
        .enumerate()
        .find(|(_, z)| z.contains(zeile))
        .unwrap();
    let (byte, _) = inhalt.match_indices(wort).nth(n).unwrap();
    let ort = Textort {
        zeile: nummer + 1,
        spalte: inhalt.get(..byte).unwrap().chars().count() + 1,
    };
    match Verzeichnis::neu("m.wn", text, &dateien).auskunft(ort) {
        Auskunft::Name(a) => a.ziel,
        andere => panic!("kein Name: {andere:?}"),
    }
}

fn umbenannt(text: &str, ziel: &wirknetz_kern::verzeichnis::Ziel, neu: &str) -> String {
    let dateien: BTreeMap<String, String> = [("m.wn".to_owned(), text.to_owned())].into();
    let r = benenne_um(&dateien, ziel, neu).unwrap();
    r.dateien.into_iter().next().unwrap().text
}

#[test]
fn gruppe_und_zeile_umbenennen_zieht_checks_mit() {
    let text = gruppe().replace(
        "checks Nachweis",
        "checks System: Nachweis, System: Spannung",
    );
    // Die Zeile: im Kopf der Zeile.
    let zeile = ziel_bei(&text, "    Nachweis: sig", "Nachweis", 0);
    let neu = umbenannt(&text, &zeile, "Pruefung");
    assert!(neu.contains("    Pruefung: sig <= sig_zul\n"), "{neu}");
    assert!(
        neu.contains("checks System: Pruefung, System: Spannung\n"),
        "{neu}"
    );
    // Auch von der Zeile `checks` aus.
    let in_frage = ziel_bei(&text, "checks System", "Nachweis", 0);
    assert_eq!(in_frage, zeile);
    // Die Gruppe: Kopf und alle Nennungen in `checks`.
    let kopf = ziel_bei(&text, "block System:", "System", 0);
    let neu = umbenannt(&text, &kopf, "Gesamt");
    assert!(neu.contains("block Gesamt:\n"), "{neu}");
    assert!(
        neu.contains("checks Gesamt: Nachweis, Gesamt: Spannung\n"),
        "{neu}"
    );
    assert!(Quelltext::lies(&neu).modell().fehler.is_empty());
    // Vergeben: ein Name, den eine andere Zeile der Gruppe trägt.
    let dateien: BTreeMap<String, String> = [("m.wn".to_owned(), text.clone())].into();
    assert!(benenne_um(&dateien, &zeile, "Spannung").is_err());
}

use std::collections::HashMap;

use wirknetz_kern::vorschlag::Vorschlagsort;

/// Die Vorschläge am Ende der Zeile `zeile` (Teil des Texts, eine Zeile des Texts darf
/// sie enthalten); der Text ist `text` ohne die Zeile, die am Ort `zeile` ersetzt.
fn vorschlaege_hinter(text: &str, zeile: &str) -> (Vorschlagsort, Vec<String>) {
    let nummer = text.lines().position(|z| z == zeile).unwrap() + 1;
    let ort = Textort {
        zeile: nummer,
        spalte: zeile.chars().count() + 1,
    };
    let dateien: HashMap<String, String> = HashMap::new();
    let v = Verzeichnis::neu("modell.wn", text, &dateien).vorschlaege(ort, &dateien);
    (v.ort, v.liste.into_iter().map(|v| v.text).collect())
}

#[test]
fn vorschlaege_in_folgezeilen_und_hinter_checks() {
    // In einer Folgezeile wie hinter `block X:`: Größen des Modells.
    let text = format!("{KOPF}block System:\n    Flaeche: A = pi*d^2/4\n    Spannung: sig = F/\n");
    let (_, liste) = vorschlaege_hinter(&text, "    Spannung: sig = F/");
    assert!(
        liste.iter().any(|n| n == "A") && liste.iter().any(|n| n == "sig_zul"),
        "{liste:?}"
    );
    // Hinter `checks` stehen die Gruppe und ihre Nachweise als `Gruppe: Zeile`.
    let text = format!(
        "{KOPF}block System:\n    Flaeche: A = pi*d^2/4\n    Nachweis: sig <= sig_zul\n    Zwei: sig >= 0\nquestion Q\n    known F = 1[kN]\n    find sig\n    checks \nend\n"
    );
    let (ort, liste) = vorschlaege_hinter(&text, "    checks ");
    assert_eq!(ort, Vorschlagsort::Nachweise);
    for erwartet in ["System", "System: Nachweis", "System: Zwei"] {
        assert!(liste.iter().any(|n| n == erwartet), "{erwartet}: {liste:?}");
    }
    assert!(!liste.iter().any(|n| n == "System: Flaeche"), "{liste:?}");
}

#[test]
fn auswahl_zu_baustein_und_aufloesen_nehmen_die_gruppe_ganz_mit() {
    use wirknetz_kern::bild::Bildart;
    use wirknetz_kern::quelltext::Umbaunamen;
    let text = format!(
        "{KOPF}block System:\n    Flaeche: A = pi*d^2/4\n    Spannung: sig = F/A\n    Nachweis: sig <= sig_zul\n"
    );
    let q = Quelltext::lies(&text);
    let z = q
        .fasse_zusammen(None, &[(Bildart::Gruppe, "System")], Umbaunamen::default())
        .unwrap();
    let neu = z.quelltext.schreibe();
    assert!(neu.contains("    block System:\n        Flaeche: A = pi*d^2/4\n        Spannung: sig = F/A\n        Nachweis: sig <= sig_zul\n"), "{neu}");
    assert!(
        z.quelltext.modell().fehler.is_empty(),
        "{:?}",
        z.quelltext.modell().fehler
    );
    let teil = z.teil;
    let auf = z.quelltext.loese_auf(None, &teil).unwrap();
    let wieder = auf.quelltext.schreibe();
    assert!(wieder.contains("block "), "{wieder}");
    assert!(auf.quelltext.modell().fehler.is_empty(), "{wieder}");
    // Entfernen einer Gruppe entfernt alle Zeilen.
    let mut k = Quelltext::lies(&text);
    let p = platz(&k, "System");
    k.entferne(p).unwrap();
    assert_eq!(k.schreibe(), KOPF);
}
