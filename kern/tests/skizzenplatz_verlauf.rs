//! A1b Teil 1: Ein Skizzenplatz einer Variantentabelle mit Laufgröße als Stelle
//! (`I(z) = revolve_inertia(Profil, z)`). Die Zeilenwahl bestimmt, welche Skizze Maße braucht.
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{Loesung, Modell, Ort, Struktur};

const SKIZZEN: &str = "\
sketch Zylinder [mm] \"Zylinder\"
    point O 0, 0
    point A 0, 15
    point B 160, 15
    point C 160, 0
    line O A
    line A B
    line B C
    line C O
    fix O = 0, 0
    horizontal O C
    vertical A O
    vertical B C
    horizontal A B
    distance O A = r1
    distance O C = L
end

sketch Stufe [mm] \"Zylinder mit Bund\"
    point O 0, 0
    point A 0, 15
    point B 80, 15
    point C 80, 20
    point D 160, 20
    point E 160, 0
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
    vertical B C
    horizontal C D
    distance O A = r1
    distance A B = l1
    distance B C = r2 - r1
    distance O E = L
end
";

fn kopf(variante: &str) -> String {
    format!(
        "{SKIZZEN}
domain z [m] 0..L \"Ort\"

quantity r1 [m] 0.001..0.1 \"Radius\"
quantity r2 [m] 0.001..0.1 \"Radius Bund\"
quantity l1 [m] 0.. \"Länge\"
quantity L [m] 0..10 \"Länge\"
quantity E [Pa] 0.. \"E-Modul\"
quantity F [N] -1e7..1e7 \"Last\"
quantity f [m] \"Durchbiegung am Ende\"
quantity I(z) [m^4] \"Flächenmoment\"
quantity w(z) [m] \"Durchbiegung\"
quantity phi(z) [1] \"Neigung\"
quantity M(z) [N*m] \"Moment\"
quantity V(z) [N] \"Querkraft\"

{variante}
block Balken:
    Biegelinie: der(w) = phi
    Krümmung: der(phi) = -M/(E*I)
    Momentenverlauf: der(M) = V
    Gleichgewicht: der(V) = 0[N/m]
block Einspannung:
    Weg: w(0[m]) = 0[m]
    Neigung: phi(0[m]) = 0[1]
    Moment: M(L) = 0[N*m]
    Kraft: V(L) = -F
block Ende: f = w(L)
"
    )
}

/// Mit Skizzenplatz.
fn mit_platz() -> String {
    kopf(
        "variants Form: sketch Profil \"Skizze\"\n    Zylinder: Zylinder\n    Stufe: Stufe\n\nquantity I(z) [m^4] = revolve_inertia(Profil, z)\n",
    )
    .replace("quantity I(z) [m^4] \"Flächenmoment\"\n", "")
}

/// Direkt mit einer Skizze.
fn direkt(skizze: &str) -> String {
    kopf(&format!(
        "block Flächenmoment: I = revolve_inertia({skizze}, z)\n"
    ))
}

fn modell(text: &str) -> &'static Modell {
    let gelesen = Quelltext::lies(text).modell();
    assert!(gelesen.fehler.is_empty(), "{:#?}", gelesen.fehler);
    Box::leak(Box::new(gelesen.modell.unwrap()))
}

fn frage_loese(m: &'static Modell, name: &str) -> Result<Loesung<'static, 'static>, String> {
    let f = m.fragen().iter().find(|f| f.name() == name).unwrap();
    if !f.ist_stellbar() {
        return Err(format!("nicht stellbar: {:?}", f.hindernisse()));
    }
    let s = f.stellung().unwrap();
    let s: &'static _ = Box::leak(Box::new(s));
    let st: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(m)));
    let gf = Box::leak(Box::new(
        st.pruefe(s.frage()).map_err(|e| format!("{e:?}"))?,
    ));
    Ort::neu(gf, s.belegung())
        .map_err(|e| format!("{e:?}"))?
        .loese()
        .map_err(|e| format!("{e:?}"))
}

const FRAGEN: &str = "
question Z
    known r1 = 15[mm], L = 160[mm], E = 210[GPa], F = 1[kN], Form = Zylinder
    find f
end

question S
    known r1 = 15[mm], r2 = 20[mm], l1 = 80[mm], L = 160[mm], E = 210[GPa], F = 1[kN], Form = Stufe
    find f
end

question Alle
    known r1 = 15[mm], r2 = 20[mm], l1 = 80[mm], L = 160[mm], E = 210[GPa], F = 1[kN]
    range Form
    find f
end
";

/// Die Durchbiegung der Frage `name` im Modell `m`.
fn durchbiegung(m: &'static Modell, name: &str) -> f64 {
    let l = frage_loese(m, name).unwrap();
    l.wert(m.groesse_id("f").unwrap()).unwrap()
}

/// Dieselbe Frage mit der Skizze ohne Tabelle: `I(z)` aus einer festen Skizze.
fn direkt_mit(skizze: &str, bekannt: &str) -> f64 {
    let frage = format!("\nquestion Q\n    known {bekannt}\n    find f\nend\n");
    durchbiegung(modell(&(direkt(skizze) + &frage)), "Q")
}

#[test]
fn known_zeile_braucht_nur_die_masse_ihrer_skizze() {
    let m = modell(&(mit_platz() + FRAGEN));
    // Der Zylinder braucht r2 und l1 nicht: Die Frage Z nennt sie nicht und rechnet.
    let z = durchbiegung(m, "Z");
    let soll = direkt_mit(
        "Zylinder",
        "r1 = 15[mm], L = 160[mm], E = 210[GPa], F = 1[kN]",
    );
    assert!((z - soll).abs() < 1e-9 * soll.abs(), "{z} {soll}");
    let s = durchbiegung(m, "S");
    let soll = direkt_mit(
        "Stufe",
        "r1 = 15[mm], r2 = 20[mm], l1 = 80[mm], L = 160[mm], E = 210[GPa], F = 1[kN]",
    );
    assert!((s - soll).abs() < 1e-9 * soll.abs(), "{s} {soll}");
    assert!(
        (z - s).abs() > 1e-3 * z.abs(),
        "die Zeilen unterscheiden sich"
    );
}

#[test]
fn range_rechnet_jede_zeile_wie_die_skizze_allein() {
    let m = modell(&(mit_platz() + FRAGEN));
    let f = m.fragen().iter().find(|f| f.name() == "Alle").unwrap();
    assert!(f.ist_stellbar(), "{:?}", f.hindernisse());
    let s = f.stellung().unwrap();
    let g = Struktur::neu(m).pruefe(s.frage()).unwrap();
    let liste = s.varianten(&g).unwrap().unwrap().loese();
    assert_eq!(liste.varianten().len(), 2);
    let fg = m.groesse_id("f").unwrap();
    let wert = |i: usize| liste.varianten()[i].ergebnis().unwrap().wert(fg).unwrap();
    let z = durchbiegung(m, "Z");
    let st = durchbiegung(m, "S");
    assert!((wert(0) - z).abs() < 1e-9 * z.abs(), "{} {z}", wert(0));
    assert!((wert(1) - st).abs() < 1e-9 * st.abs(), "{} {st}", wert(1));
}

#[test]
fn zahl_als_stelle_rechnet_je_zeile() {
    let text = mit_platz()
        + "\nquantity H [m] 0.. = top(Profil, 10[mm])\nquestion T\n    known r1 = 15[mm], r2 = 20[mm], l1 = 80[mm], L = 160[mm], Form = Stufe\n    find H\nend\n";
    let m = modell(&text);
    let l = frage_loese(m, "T").unwrap();
    let h = l.wert(m.groesse_id("H").unwrap()).unwrap();
    assert!((h - 0.015).abs() < 1e-12, "{h}");
}
