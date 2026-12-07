//! Die Gliederung einer `.wn`-Datei für Faltbereiche und Sprunglisten.
//!
//! [`Quelltext::gliederung`] gibt die Datei als Liste von Einträgen, die ihre Zeilen ohne
//! Lücke und ohne Überlappung decken: jedes Element mit Art, Name und Zeilen, dazwischen
//! Kommentarblöcke und Leerzeilen als Einträge ohne Namen. Ein Baustein reicht von
//! `baustein` bis `ende` und trägt, was dazwischen steht, als Kinder; der Abschnitt `bild`
//! einer Ebene und der Abschnitt `symbol` eines Bausteins sind eigene Einträge ohne Namen
//! vom Kopf bis zu ihrem `ende`, eine gespeicherte Frage ein Eintrag mit ihrem Namen von
//! `frage` bis `ende`; die Kinder decken
//! die Zeilen zwischen Kopf und `ende` ebenso lückenlos. Tiefer geht der Baum nicht.
//!
//! Die Gliederung liest kein Modell und gilt für jeden Text. Eine Zeile, die mit keinem
//! Schlüsselwort beginnt, und ein Element ohne lesbaren Namen sind
//! [`Eintragsart::Unlesbar`]; ob ein benanntes Element einen Lesefehler hat, sagen die
//! Fehler des Modells über ihre Zeile.

use crate::lesen::{erstes_wort, ohne_kommentar};
use crate::quelltext::{Elementart, Quelltext, Stueckart, kopfname_stueck};
use crate::textstelle::{Datei, Spanne, Stelle};

/// Was ein Eintrag der Gliederung ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Eintragsart {
    /// Ein Element dieser Art, mit Namen (`ende` ausgenommen: Es gehört zum Baustein).
    Element(Elementart),
    /// Aufeinanderfolgende Kommentarzeilen.
    Kommentar,
    /// Aufeinanderfolgende Leerzeilen.
    Leerzeilen,
    /// Zeilen, die kein Element mit Namen ergeben.
    Unlesbar,
}

/// Der Name eines Eintrags, wie er im Text steht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Benennung {
    /// Der Name (bei `nutze` der Pfad ohne Anführungszeichen).
    pub text: String,
    /// Wo er steht.
    pub stelle: Stelle,
}

/// Ein Eintrag der Gliederung.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Eintrag {
    /// Was er ist.
    pub art: Eintragsart,
    /// Sein Name; `None` für Kommentare, Leerzeilen und Unlesbares.
    pub name: Option<Benennung>,
    /// Seine Zeilen. Bei einem Baustein von `baustein` bis `ende` (fehlt es: bis vor den
    /// nächsten Baustein oder zum Ende der Datei).
    pub zeilen: Spanne,
    /// Bei einem Baustein die Einträge zwischen Kopf und `ende`, sonst leer.
    pub kinder: Vec<Eintrag>,
}

/// Hängt einen Eintrag an; Kommentare und Leerzeilen wachsen zu Blöcken zusammen.
fn haenge_an(liste: &mut Vec<Eintrag>, eintrag: Eintrag) {
    if matches!(
        eintrag.art,
        Eintragsart::Kommentar | Eintragsart::Leerzeilen
    ) && let Some(letzter) = liste.last_mut()
        && letzter.art == eintrag.art
    {
        letzter.zeilen.letzte = eintrag.zeilen.letzte;
        return;
    }
    liste.push(eintrag);
}

impl Quelltext {
    /// Die Gliederung der Datei, siehe [`crate::gliederung`]. Linear in der Länge des
    /// Texts.
    #[must_use]
    pub fn gliederung(&self) -> Vec<Eintrag> {
        let mut liste: Vec<Eintrag> = Vec::new();
        let mut offen: Option<Eintrag> = None;
        let mut zeile = 1;
        for stueck in self.stuecke() {
            let text = stueck.text();
            let zeilen = (text.matches('\n').count() + usize::from(!text.ends_with('\n'))).max(1);
            let spanne = Spanne {
                erste: zeile,
                letzte: zeile + zeilen - 1,
            };
            zeile += zeilen;
            let einfach = |art| Eintrag {
                art,
                name: None,
                zeilen: spanne,
                kinder: Vec::new(),
            };
            let eintrag = match stueck.art() {
                Stueckart::Kommentar => einfach(Eintragsart::Kommentar),
                Stueckart::Leerzeile => einfach(Eintragsart::Leerzeilen),
                Stueckart::Element(schluessel) => {
                    let kopf = text.lines().next().unwrap_or_default();
                    let (_, rest) = erstes_wort(ohne_kommentar(kopf).trim());
                    let name = kopfname_stueck(schluessel.art, rest);
                    let anfang = name.as_ptr().addr().saturating_sub(kopf.as_ptr().addr());
                    let benennung = (!name.is_empty()).then(|| Benennung {
                        text: name.to_owned(),
                        stelle: Stelle {
                            datei: Datei::HAUPT,
                            zeile: spanne.erste,
                            spalte: kopf.get(..anfang).map_or(0, |t| t.chars().count()) + 1,
                            laenge: name.chars().count(),
                        },
                    });
                    match (schluessel.art, benennung) {
                        (Elementart::Ende, _) => {
                            if let Some(mut baustein) = offen.take() {
                                baustein.zeilen.letzte = spanne.letzte;
                                liste.push(baustein);
                                continue;
                            }
                            einfach(Eintragsart::Unlesbar)
                        }
                        // Der Abschnitt `bild` trägt keinen Namen.
                        (Elementart::Bild, _) => einfach(Eintragsart::Element(Elementart::Bild)),
                        // Der Abschnitt `symbol` auch nicht.
                        (Elementart::Symbol, _) => {
                            einfach(Eintragsart::Element(Elementart::Symbol))
                        }
                        (Elementart::Unbekannt, _) | (_, None) => einfach(Eintragsart::Unlesbar),
                        (art, name) => Eintrag {
                            name,
                            ..einfach(Eintragsart::Element(art))
                        },
                    }
                }
            };
            if eintrag.art == Eintragsart::Element(Elementart::Baustein) {
                liste.extend(offen.replace(eintrag));
                continue;
            }
            match &mut offen {
                Some(baustein) => {
                    baustein.zeilen.letzte = eintrag.zeilen.letzte;
                    haenge_an(&mut baustein.kinder, eintrag);
                }
                None => haenge_an(&mut liste, eintrag),
            }
        }
        liste.extend(offen);
        liste
    }
}
