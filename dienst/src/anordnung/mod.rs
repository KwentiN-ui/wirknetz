//! Anordnung einer Ebene: wo jeder Kasten steht und wie jede Verbindung läuft. Die Anordnung
//! folgt allein aus den Elementen und ihren Verbindungen, ohne Zufall.
//!
//! 1. Jede zusammenhängende Gruppe bekommt ein Band; darin steht jedes Element in der
//!    Spalte seines Abstands vom ersten Element der Gruppe im Text ([`spalten`]). Die Enden
//!    jeder Verbindung liegen so in derselben oder in benachbarten Spalten.
//! 2. Jedes Ende einer Verbindung bekommt einen Anschlusspunkt (Stift) am linken oder
//!    rechten Rand seines Kastens, zur Seite des anderen Endes. Eine Größe hat je Seite
//!    einen Stift für alle Blöcke, die sie verwenden (die Linien treffen sich dort wie in
//!    `OMEdit`); ein Block hat je Verbindung einen eigenen, untereinander nach der Höhe des
//!    anderen Endes. Plätze eines Teils sitzen auf der Seite ihrer Ziele, ebenso geordnet.
//! 3. Die Höhen der Kästen folgen den Verbindungen ([`hoehen`]): Ein Kasten rückt auf die
//!    mittlere Höhe der Stifte, mit denen er verbunden ist, in der Reihenfolge seiner Spalte
//!    und ohne Überdeckung. So laufen viele Linien gerade.
//! 4. Zwischen zwei Spalten liegt ein Kanal ([`kanal`]). Jedes Netz (Linien, die sich an
//!    einem gemeinsamen Stift treffen) hat darin einen senkrechten Stamm auf einer eigenen
//!    Spur; die Reihenfolge der Spuren meidet Kreuzungen. Jede Linie läuft waagrecht aus
//!    ihrem Kasten zum Stamm, senkrecht auf ihm und waagrecht in den anderen Kasten: nur
//!    rechtwinklig, nie durch einen Kasten. Der Kanal ist so breit, wie seine Spuren
//!    brauchen.
//!
//! In Gruppen, in denen Plätze mit festem Ort im Symbol verbunden sind (Schaltpläne),
//! folgen die Spalten statt aus dem Abstand aus den Seiten dieser Plätze ([`schaltplan`]).
//!
//! Aufwand: fast linear in Elementen und Verbindungen; die Suche nach der besten
//! Reihenfolge ist je Spalte und je Kanal begrenzt.

mod fest;
mod frei;
mod hoehen;
mod kanal;
mod netzbild;
mod schaltplan;
mod spalten;

use protokoll::{Kasten, Platzlage, Wegpunkt};

/// Waagerechter Abstand zwischen Spalten mindestens (Kanal ohne Spur).
const KANAL_MINDESTENS: f64 = 40.0;
/// Abstand der Spuren im Kanal.
const SPUR: f64 = 10.0;
/// Senkrechter Abstand zwischen Kästen einer Spalte: Platz für eine Zeile Beschreibung
/// darunter.
const ZEILENABSTAND: f64 = 24.0;
/// Abstand zwischen den Bändern.
const BANDABSTAND: f64 = 48.0;
/// Rand der Lage.
const RAND: f64 = 12.0;
/// Elemente ohne Verbindung je Reihe.
const REIHE: usize = 6;
/// Abstand der Form eines Blocks vom Rand seines Kastens: Dort enden seine Linien.
pub(crate) const BLOCK_EINZUG: f64 = 5.0;
/// Abstand der Stifte am Rand eines Blocks mindestens; mehr Stifte machen ihn höher.
const BLOCK_STIFTABSTAND: f64 = 10.0;
/// Zeichen eines Platznamens außen am Symbol, ehe er gekürzt wird (wie in der Oberfläche).
const PLATZNAME_ZEICHEN: usize = 16;

/// Breite des Streifens, den der Name eines Platzes außen am Symbol braucht: Kein Stamm
/// soll durch ihn laufen.
pub(crate) fn namenszone(name: &str) -> f64 {
    let zeichen = name.chars().count().min(PLATZNAME_ZEICHEN);
    // Namen stehen in 10 px Schrift, etwa 6 px je Zeichen, dazu Abstand zum Platz.
    to_f64(zeichen) * 6.0 + 8.0
}

/// Wie ein Element aussieht, soweit es für die Anordnung zählt.
#[derive(Debug, Clone)]
pub(crate) enum Form {
    /// Größe, Auswahl, Werkzeug: Linien enden am Rand des Kastens.
    Kasten,
    /// Block: Linien enden am Rand seiner Form; mit vielen Linien wird er höher.
    Block,
    /// Teil mit seinen Plätzen.
    Teil(Teilform),
}

/// Ein Teil: Symbol oder Kasten mit Plätzen in Reihen.
#[derive(Debug, Clone)]
pub(crate) struct Teilform {
    /// Mit Symbol: Plätze ohne Ort verteilt über die ganze Höhe, Namen außen. Sonst Reihen
    /// unter dem Kopf; der Kasten wird so hoch, wie die Reihen brauchen.
    pub(crate) symbol: bool,
    /// Je Platz der Ort im Symbol (fest) und die Breite seines Namens außen.
    pub(crate) plaetze: Vec<Platzform>,
    /// Name des Bausteins: Im Schaltplan steht ein Teil, dessen Baustein sonst nicht
    /// vorkommt, als Quelle links ([`netzbild`]).
    pub(crate) baustein: String,
    /// Eine Variantentabelle: ihre Plätze sitzen auf der Höhe ihrer Spaltenzeile
    /// ([`Platzform::fest_dy`]), der Kasten hat seine Höhe schon, und ein `rotate` im Text
    /// verschiebt sie nicht (die Zeilen bleiben waagrecht).
    pub(crate) tabelle: bool,
}

/// Ein Platz eines Teils.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Platzform {
    /// Ort im Feld des Symbols (−100..100), wenn das Symbol ihn vorgibt.
    pub(crate) symbolort: Option<(i32, i32)>,
    /// Breite des Namens außen am Symbol (0 ohne Symbol).
    pub(crate) namenszone: f64,
    /// Feste Höhe über der Oberkante des Kastens (Zeile einer Tabelle).
    pub(crate) fest_dy: Option<f64>,
}

/// Platz und Drehung eines Elements aus dem Text.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Vorgabe {
    /// Die Mitte des Kastens (`@ x, y`).
    pub(crate) platz: Option<(f64, f64)>,
    /// Drehung und Spiegelung (`rotate`, `mirror`).
    pub(crate) drehung: Option<protokoll::Drehung>,
}

/// Ein Element: Breite und Höhe seines Kastens und seine Form.
#[derive(Debug, Clone)]
pub(crate) struct Knoten {
    pub(crate) breite: f64,
    pub(crate) hoehe: f64,
    pub(crate) form: Form,
    /// Fester Platz aus dem Text: die Mitte des Kastens ([`fest`]).
    pub(crate) platz: Option<(f64, f64)>,
    /// Drehung aus dem Text; die Anordnung wählt sie dann nicht selbst.
    pub(crate) drehung: Option<protokoll::Drehung>,
}

/// Ein Ende einer Verbindung.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Ende {
    /// Das Element.
    pub(crate) knoten: usize,
    /// Der Platz des Teils, an dem die Linie endet.
    pub(crate) platz: Option<usize>,
    /// Ob das Ende eine Größe ist, die andere verwenden: Alle Linien zu ihr auf einer Seite
    /// treffen sich an einem Stift.
    pub(crate) geteilt: bool,
}

/// Eine Verbindung.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Kante {
    pub(crate) a: Ende,
    pub(crate) b: Ende,
    /// Übergabe an ein Teil (Farbe der Knotenpunkte).
    pub(crate) uebergabe: bool,
}

/// Ein sichtbarer Knotenpunkt, an dem eine Linie vom Stamm abzweigt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Knotenpunkt {
    pub(crate) ort: Wegpunkt,
    /// Ob am Stamm eine Übergabe hängt.
    pub(crate) uebergabe: bool,
}

/// Das Ergebnis.
#[derive(Debug, Clone)]
pub(crate) struct Anordnung {
    /// Je Element sein Kasten.
    pub(crate) kaesten: Vec<Kasten>,
    /// Je Element (Teil) die Plätze am Rand.
    pub(crate) plaetze: Vec<Vec<Platzlage>>,
    /// Je Element die Drehung seines Symbols (Schaltpläne, [`netzbild`]).
    pub(crate) drehungen: Vec<protokoll::Drehung>,
    /// Je Verbindung der ganze Linienzug vom Rand von `a` zum Rand von `b` (leer, wenn
    /// beide Enden dasselbe Element sind).
    pub(crate) wege: Vec<Vec<Wegpunkt>>,
    /// Knotenpunkte.
    pub(crate) abzweige: Vec<Knotenpunkt>,
    pub(crate) breite: f64,
    pub(crate) hoehe: f64,
}

/// Links oder rechts am Kasten.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Seite {
    Links,
    Rechts,
}

/// Ordnet die Elemente `knoten` (in der Reihenfolge des Texts) mit den Verbindungen
/// `kanten` an. Feste Plätze und Drehungen aus dem Text gelten danach ([`fest`]).
pub(crate) fn ordne(knoten: &[Knoten], kanten: &[Kante]) -> Anordnung {
    let a = ordne_frei(knoten, kanten);
    if knoten
        .iter()
        .any(|k| k.platz.is_some() || k.drehung.is_some())
    {
        fest::wende_an(knoten, kanten, a)
    } else {
        a
    }
}

/// Die Anordnung aller Elemente, als gäbe es keine festen Plätze.
fn ordne_frei(knoten: &[Knoten], kanten: &[Kante]) -> Anordnung {
    let n = knoten.len();
    let mut nachbarn: Vec<Vec<usize>> = vec![Vec::new(); n];
    for k in kanten {
        let (a, b) = (k.a.knoten, k.b.knoten);
        if a == b || a >= n || b >= n {
            continue;
        }
        if let Some(l) = nachbarn.get_mut(a) {
            l.push(b);
        }
        if let Some(l) = nachbarn.get_mut(b) {
            l.push(a);
        }
    }
    for l in &mut nachbarn {
        l.sort_unstable();
        l.dedup();
    }
    let (gruppen, einzeln) = spalten::gruppen(&nachbarn);
    // Schaltpläne, die sich wie im Lehrbuch zeichnen lassen, stehen oben; der Rest wird
    // wie bisher angeordnet und darunter gesetzt.
    let bilder: Vec<netzbild::Netzbild> = gruppen
        .iter()
        .filter_map(|g| {
            let glieder: Vec<usize> = g.iter().flatten().copied().collect();
            netzbild::zeichne(knoten, kanten, &glieder)
        })
        .collect();
    if !bilder.is_empty() {
        return mit_netzbildern(knoten, kanten, bilder);
    }
    let mut ergebnis = if let Some(plan) = schaltplan::plane(knoten, kanten, &gruppen) {
        let mut lage = hoehen::Lage::neu(&plan.knoten, &plan.kanten, &plan.baender);
        lage.dicht.clone_from(&plan.dicht);
        lage.richte_aus();
        let gelegt = kanal::lege(&lage, &plan.kanten);
        plan.zurueck(gelegt)
    } else {
        let mut lage = hoehen::Lage::neu(knoten, kanten, &gruppen);
        lage.richte_aus();
        kanal::lege(&lage, kanten)
    };
    // Elemente ohne Verbindung in Reihen unter den Bändern.
    let mut y0 = if gruppen.is_empty() {
        RAND
    } else {
        ergebnis.hoehe - RAND + BANDABSTAND
    };
    for reihe in einzeln.chunks(REIHE) {
        let mut x = RAND;
        let mut hoehe: f64 = 0.0;
        for &u in reihe {
            if let (Some(k), Some(e)) = (ergebnis.kaesten.get_mut(u), knoten.get(u)) {
                *k = Kasten {
                    x,
                    y: y0,
                    breite: e.breite,
                    hoehe: e.hoehe,
                };
                x += e.breite + KANAL_MINDESTENS;
                hoehe = hoehe.max(e.hoehe);
                ergebnis.breite = ergebnis.breite.max(x - KANAL_MINDESTENS + RAND);
            }
            if let (Some(p), Some(Form::Teil(t)), Some(k)) = (
                ergebnis.plaetze.get_mut(u),
                knoten.get(u).map(|e| &e.form),
                ergebnis.kaesten.get(u),
            ) {
                *p = hoehen::plaetze_ohne_linien(t, k);
            }
        }
        y0 += hoehe + ZEILENABSTAND;
    }
    if !einzeln.is_empty() {
        ergebnis.hoehe = y0 - ZEILENABSTAND + RAND;
    }
    ergebnis
}

/// Setzt die Schaltpläne `bilder` untereinander und ordnet alle übrigen Elemente darunter
/// wie sonst an.
#[expect(
    clippy::too_many_lines,
    reason = "Bänder setzen und den Rest umnummern, ein Durchgang"
)]
fn mit_netzbildern(
    knoten: &[Knoten],
    kanten: &[Kante],
    bilder: Vec<netzbild::Netzbild>,
) -> Anordnung {
    let n = knoten.len();
    let mut im_bild = vec![false; n];
    for b in &bilder {
        for (u, ..) in &b.elemente {
            if let Some(x) = im_bild.get_mut(*u) {
                *x = true;
            }
        }
    }
    let rest: Vec<usize> = (0..n)
        .filter(|&u| !im_bild.get(u).copied().unwrap_or(true))
        .collect();
    let mut neu_nr = vec![usize::MAX; n];
    for (i, &u) in rest.iter().enumerate() {
        if let Some(x) = neu_nr.get_mut(u) {
            *x = i;
        }
    }
    let rest_knoten: Vec<Knoten> = rest
        .iter()
        .filter_map(|&u| knoten.get(u).cloned())
        .collect();
    let mut rest_kanten = Vec::new();
    let mut rest_kante_nr = Vec::new();
    for (i, k) in kanten.iter().enumerate() {
        let (Some(&a), Some(&b)) = (neu_nr.get(k.a.knoten), neu_nr.get(k.b.knoten)) else {
            continue;
        };
        if a == usize::MAX || b == usize::MAX {
            continue;
        }
        let mut k = *k;
        k.a.knoten = a;
        k.b.knoten = b;
        rest_kanten.push(k);
        rest_kante_nr.push(i);
    }
    let leer = Kasten {
        x: 0.0,
        y: 0.0,
        breite: 0.0,
        hoehe: 0.0,
    };
    let mut aus = Anordnung {
        kaesten: vec![leer; n],
        plaetze: vec![Vec::new(); n],
        drehungen: vec![protokoll::Drehung::default(); n],
        wege: vec![Vec::new(); kanten.len()],
        abzweige: Vec::new(),
        breite: 0.0,
        hoehe: 0.0,
    };
    let mut y = RAND;
    let verschiebe = |p: &mut Wegpunkt, dx: f64, dy: f64| {
        p.x += dx;
        p.y += dy;
    };
    for b in bilder {
        let dx = RAND;
        for (u, mut k, mut plaetze, d) in b.elemente {
            k.x += dx;
            k.y += y;
            for p in &mut plaetze {
                p.x += dx;
                p.y += y;
            }
            if let Some(x) = aus.kaesten.get_mut(u) {
                *x = k;
            }
            if let Some(x) = aus.plaetze.get_mut(u) {
                *x = plaetze;
            }
            if let Some(x) = aus.drehungen.get_mut(u) {
                *x = d;
            }
        }
        for (i, mut w) in b.wege {
            for p in &mut w {
                verschiebe(p, dx, y);
            }
            if let Some(x) = aus.wege.get_mut(i) {
                *x = w;
            }
        }
        for mut a in b.abzweige {
            verschiebe(&mut a.ort, dx, y);
            aus.abzweige.push(a);
        }
        aus.breite = aus.breite.max(b.breite + dx + RAND);
        y += b.hoehe + BANDABSTAND;
    }
    aus.hoehe = y - BANDABSTAND + RAND;
    if rest.is_empty() {
        return aus;
    }
    let r = ordne_frei(&rest_knoten, &rest_kanten);
    let dy = y - RAND;
    for (j, &u) in rest.iter().enumerate() {
        if let (Some(x), Some(mut k)) = (aus.kaesten.get_mut(u), r.kaesten.get(j).copied()) {
            k.y += dy;
            *x = k;
        }
        if let (Some(x), Some(p)) = (aus.plaetze.get_mut(u), r.plaetze.get(j)) {
            *x = p.iter().map(|q| Platzlage { y: q.y + dy, ..*q }).collect();
        }
    }
    for (j, &i) in rest_kante_nr.iter().enumerate() {
        if let (Some(x), Some(w)) = (aus.wege.get_mut(i), r.wege.get(j)) {
            *x = w
                .iter()
                .map(|p| Wegpunkt {
                    x: p.x,
                    y: p.y + dy,
                })
                .collect();
        }
    }
    for mut a in r.abzweige {
        a.ort.y += dy;
        aus.abzweige.push(a);
    }
    aus.breite = aus.breite.max(r.breite);
    aus.hoehe = r.hoehe + dy;
    aus
}

pub(crate) fn to_f64(n: usize) -> f64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "Zahlen von Elementen, weit unter 2^52"
    )]
    let x = n as f64;
    x
}
