//! Ändern des Projekts: jeder Befehl an `dienst`, Rückgängig und Wiederholen, die
//! Rückmeldung danach. Gemeinsam für alle Vorwahlen (Bauen zieht und legt an, Fragen
//! speichert Fragen und Punkte); der Zustand liegt im Fensterzustand
//! ([`Fensterzustand::aendern`]), damit Geschichte und Rückmeldung den Sprachwechsel
//! überstehen.
//!
//! Jede Geste wird ein typisierter [`Befehl`]; `dienst` führt ihn am Text aus und speichert
//! nur, wenn kein neuer Fehler entsteht. Die Oberfläche setzt keinen Modelltext zusammen.
//! Rückgängig setzt die geänderten Dateien auf ihren vorigen Text zurück, solange niemand
//! sie inzwischen anders geändert hat.

use dioxus::prelude::*;
use protokoll::{
    Aenderung, AuswahlName, BausteinName, Befehl, BefehlAnfrage, Befehlsergebnis, BlockName,
    Blockkennung, DateiPfad, Ebenenwahl, Elementwahl, Folgevorschlag, GroesseName, TeilName,
};

use crate::arbeit::im_hintergrund;
use crate::auswahl::{Auswahl, Gewaehlt};
use crate::fenster::Fensterzustand;

/// Wohin ein Befehl geht: Datei und Ebene darin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ziel {
    /// Die Datei, in der die Ebene steht.
    pub datei: DateiPfad,
    /// Die Ebene.
    pub ebene: Ebenenwahl,
}

/// Rückgängig und Wiederholen: je Schritt die Dateien vor und nach dem Befehl.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Geschichte {
    zurueck: Vec<Vec<Aenderung>>,
    vor: Vec<Vec<Aenderung>>,
}

/// Wie ein ausgeführter Befehl in die Geschichte eingeht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Richtung {
    /// Ein neuer Befehl: Wiederholen verfällt.
    Neu,
    /// Rückgängig gemacht: wiederholbar.
    Zurueck,
    /// Wiederholt: wieder rückgängig zu machen.
    Vor,
}

impl Geschichte {
    /// Ob es etwas rückgängig zu machen gibt.
    #[must_use]
    pub fn kann_zurueck(&self) -> bool {
        !self.zurueck.is_empty()
    }

    /// Ob es etwas zu wiederholen gibt.
    #[must_use]
    pub fn kann_vor(&self) -> bool {
        !self.vor.is_empty()
    }

    /// Nimmt den letzten Schritt zum Rückgängigmachen: der Befehl, der ihn zurücksetzt.
    pub fn nimm_zurueck(&mut self) -> Option<Befehl> {
        self.zurueck.pop().map(Befehl::Zuruecksetzen)
    }

    /// Nimmt den letzten rückgängig gemachten Schritt: der Befehl, der ihn wiederholt.
    pub fn nimm_vor(&mut self) -> Option<Befehl> {
        self.vor.pop().map(Befehl::Zuruecksetzen)
    }

    /// Ein Befehl ist gespeichert; `aenderungen` sind seine Dateien vorher und nachher.
    /// Rückgängig und Wiederholen speichern die Umkehrung als nächsten Schritt.
    pub fn gespeichert(&mut self, richtung: Richtung, aenderungen: Vec<Aenderung>) {
        match richtung {
            Richtung::Neu => {
                self.zurueck.push(aenderungen);
                self.vor.clear();
            }
            Richtung::Zurueck => self.vor.push(aenderungen),
            Richtung::Vor => self.zurueck.push(aenderungen),
        }
    }

    /// Ein Rückgängig- oder Wiederholen-Schritt kam nicht durch (abgelehnt, veraltet,
    /// gescheitert): Er kommt dorthin zurück, woher er genommen wurde.
    pub fn zuruecklegen(&mut self, richtung: Richtung, befehl: &Befehl) {
        let Befehl::Zuruecksetzen(schritt) = befehl else {
            return;
        };
        match richtung {
            Richtung::Neu => {}
            Richtung::Zurueck => self.zurueck.push(schritt.clone()),
            Richtung::Vor => self.vor.push(schritt.clone()),
        }
    }
}

/// Rückmeldung nach einem Befehl.
#[derive(Debug, Clone, PartialEq)]
pub struct Rueckmeldung {
    /// Der Satz.
    pub text: String,
    /// Abgelehnt oder gescheitert.
    pub fehler: bool,
    /// Befehle, die das Hindernis beheben oder sich danach anbieten, als Knöpfe.
    pub vorschlaege: Vec<Folgevorschlag>,
    /// Wohin die Vorschläge gehen.
    pub ziel: Option<Ziel>,
    /// Zählt die Rückmeldungen (eine neue ersetzt die alte).
    pub nr: u64,
}

/// Ein Befehl, der erst zeigt, was er täte (Zusammenfassen, Auflösen), bis Ja oder Nein.
#[derive(Debug, Clone, PartialEq)]
pub struct Vorschau {
    /// Wohin.
    pub ziel: Ziel,
    /// Der Befehl.
    pub befehl: Befehl,
    /// Was `dienst` dazu sagt.
    pub text: String,
    /// Der Name, den `dienst` für ein leeres Namensfeld gewählt hat.
    pub name: Option<String>,
    /// Die Rückmeldung nach dem Ausführen.
    pub erledigt: String,
}

/// Der Zustand des Änderns eines Fensters.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Aenderungsstand {
    /// Rückgängig und Wiederholen.
    pub geschichte: Geschichte,
    /// Die letzte Rückmeldung.
    pub meldung: Option<Rueckmeldung>,
    /// Ein Befehl läuft.
    pub laeuft: bool,
    /// Elemente, die eine Ablehnung nennt: das Bild hebt sie hervor.
    pub zeige: Vec<Gewaehlt>,
    /// Zählt Ablehnungen: Das Bild nimmt dann vorläufige Verschiebungen zurück.
    pub abgelehnt: u64,
    /// Ein Befehl wartet nach seiner Vorschau auf Ja oder Nein.
    pub vorschau: Option<Vorschau>,
}

impl Aenderungsstand {
    /// Setzt eine Rückmeldung.
    pub fn melde(&mut self, text: impl Into<String>, fehler: bool) {
        self.melde_mit(text, fehler, Vec::new(), None);
    }

    fn melde_mit(
        &mut self,
        text: impl Into<String>,
        fehler: bool,
        vorschlaege: Vec<Folgevorschlag>,
        ziel: Option<Ziel>,
    ) {
        let nr = self.meldung.as_ref().map_or(0, |m| m.nr.wrapping_add(1));
        self.meldung = Some(Rueckmeldung {
            text: text.into(),
            fehler,
            vorschlaege,
            ziel,
            nr,
        });
        if fehler {
            self.abgelehnt = self.abgelehnt.wrapping_add(1);
        }
    }
}

impl Gewaehlt {
    /// Als `art:name` für einen Befehl; `None` für einen Zusatzblock der Frage (nicht im
    /// Modelltext) und für eine Linie (sie hat keinen Namen, siehe
    /// [`crate::ebene::kante::loesen`]).
    #[must_use]
    pub fn als_wahl(&self) -> Option<Elementwahl> {
        Some(match self {
            Self::Groesse(g) => format!("groesse:{g}"),
            Self::Block(Blockkennung::Modell(b)) => format!("block:{b}"),
            Self::Block(Blockkennung::Zusatz(_)) | Self::Kante(_) => return None,
            Self::Auswahl(a) => format!("auswahl:{a}"),
            Self::Werkzeug(w) => format!("werkzeug:{w}"),
            Self::Teil(t) => format!("teil:{t}"),
            Self::Baustein(b) => format!("baustein:{b}"),
        })
    }

    /// Liest `art:name` aus einer Antwort von `dienst`; Unbekanntes ist keine Wahl.
    #[must_use]
    pub fn aus_wahl(wahl: &str) -> Option<Self> {
        let (art, name) = wahl.split_once(':')?;
        if name.is_empty() {
            return None;
        }
        Some(match art {
            "groesse" => Self::Groesse(GroesseName::neu(name)),
            "block" => Self::Block(Blockkennung::Modell(BlockName::neu(name))),
            "auswahl" => Self::Auswahl(AuswahlName::neu(name)),
            "werkzeug" => Self::Werkzeug(name.to_owned()),
            "teil" => Self::Teil(TeilName::neu(name)),
            "baustein" => Self::Baustein(BausteinName::neu(name)),
            _ => return None,
        })
    }
}

/// Führt `befehl` an `ziel` aus; `erledigt` ist die Rückmeldung bei Erfolg.
pub fn fuehre(fenster: Fensterzustand, ziel: Ziel, befehl: Befehl, erledigt: impl Into<String>) {
    if gesperrt(&fenster) {
        return;
    }
    sende(
        &fenster,
        ziel,
        befehl,
        Richtung::Neu,
        erledigt.into(),
        false,
    );
}

/// Wie [`fuehre`]; `danach` läuft nur, wenn der Befehl gespeichert wurde (etwa: die eben
/// gespeicherte Frage als gewählte merken).
pub fn fuehre_dann(
    fenster: Fensterzustand,
    ziel: Ziel,
    befehl: Befehl,
    erledigt: impl Into<String>,
    danach: impl FnOnce() + 'static,
) {
    if gesperrt(&fenster) {
        return;
    }
    sende_dann(
        &fenster,
        ziel,
        befehl,
        Richtung::Neu,
        erledigt.into(),
        false,
        Some(Box::new(danach)),
    );
}

/// Fragt `dienst`, was `befehl` täte, ohne zu speichern, und legt es als Vorschau ab (Ja
/// führt aus, Nein verwirft). Eine Ablehnung kommt als Rückmeldung.
pub fn pruefe(fenster: Fensterzustand, ziel: Ziel, befehl: Befehl, erledigt: impl Into<String>) {
    if gesperrt(&fenster) {
        return;
    }
    let Some(ordner) = ordner(&fenster) else {
        return;
    };
    let mut aendern = fenster.aendern;
    let stand = *fenster.stand.peek();
    let erledigt = erledigt.into();
    aendern.with_mut(|a| {
        a.meldung = None;
        a.laeuft = true;
    });
    let anfrage = BefehlAnfrage {
        datei: ziel.datei.clone(),
        ebene: ziel.ebene.clone(),
        stand,
        befehl: befehl.clone(),
        nur_vorschau: true,
    };
    // `spawn_forever`: Der Befehl läuft zu Ende, auch wenn das Bauteil, das ihn auslöste
    // (etwa ein Formular), dabei verschwindet.
    let _ = dioxus::dioxus_core::spawn_forever(async move {
        let antwort = im_hintergrund(move || ordner.befehl(&anfrage)).await;
        aendern.with_mut(|a| {
            a.laeuft = false;
            match antwort {
                Some(Ok(Befehlsergebnis::Vorschau { hinweis, name, .. })) => {
                    a.vorschau = Some(Vorschau {
                        ziel,
                        befehl,
                        text: hinweis,
                        name,
                        erledigt,
                    });
                }
                Some(Ok(Befehlsergebnis::Abgelehnt {
                    grund,
                    vorschlaege,
                    zeige,
                    ..
                })) => {
                    a.vorschau = None;
                    a.zeige = zeige.iter().filter_map(|w| Gewaehlt::aus_wahl(w)).collect();
                    a.melde_mit(grund, true, vorschlaege, Some(ziel));
                }
                Some(Ok(Befehlsergebnis::Unveraendert)) => a.meldung = None,
                Some(Ok(anders)) => a.melde(sonst_text(&anders), true),
                Some(Err(f)) => a.melde(f.to_string(), true),
                None => a.melde(ausgefallen(), true),
            }
        });
    });
}

/// Führt den Befehl der Vorschau aus, mit `befehl` statt des gezeigten, wenn gegeben (etwa
/// mit einem anderen Namen).
pub fn vorschau_ausfuehren(fenster: Fensterzustand, befehl: Option<Befehl>) {
    if gesperrt(&fenster) {
        return;
    }
    let mut aendern = fenster.aendern;
    let Some(v) = aendern.with_mut(|a| a.vorschau.take()) else {
        return;
    };
    sende(
        &fenster,
        v.ziel,
        befehl.unwrap_or(v.befehl),
        Richtung::Neu,
        v.erledigt,
        false,
    );
}

/// Macht den letzten Befehl rückgängig.
pub fn rueckgaengig(fenster: Fensterzustand) {
    // Vor dem Herausnehmen aus der Geschichte: Gesperrt bleibt der Schritt drin.
    if gesperrt(&fenster) {
        return;
    }
    let mut aendern = fenster.aendern;
    if let Some(befehl) = aendern.with_mut(|a| a.geschichte.nimm_zurueck()) {
        sende_zuruecksetzen(
            &fenster,
            befehl,
            Richtung::Zurueck,
            t!("Rückgängig gemacht", "Undone"),
        );
    }
}

/// Wiederholt den zuletzt rückgängig gemachten Befehl.
pub fn wiederholen(fenster: Fensterzustand) {
    if gesperrt(&fenster) {
        return;
    }
    let mut aendern = fenster.aendern;
    if let Some(befehl) = aendern.with_mut(|a| a.geschichte.nimm_vor()) {
        sende_zuruecksetzen(&fenster, befehl, Richtung::Vor, t!("Wiederholt", "Redone"));
    }
}

/// Solange die Codeansicht ungespeicherte Fehler hat, ändert kein Befehl die Dateien: Er
/// liefe auf dem gespeicherten Text und machte den Entwurf veraltet. Meldet das und gibt
/// `true`.
fn gesperrt(fenster: &Fensterzustand) -> bool {
    if !fenster.code.sperrt() {
        return false;
    }
    let mut aendern = fenster.aendern;
    aendern.with_mut(|a| {
        a.melde(
            t!(
                "Der Code hat ungespeicherte Fehler: erst dort beheben oder den Entwurf verwerfen, dann im Bild weiterbauen.",
                "The code has unsaved errors: fix them there or discard the draft first, then keep building in the picture."
            ),
            true,
        );
    });
    true
}

/// Wohin ein Schritt der Geschichte geht: an die erste seiner Dateien, oberste Ebene
/// (`dienst` setzt alle Dateien des Schritts in einem Zug zurück). `None` für einen anderen
/// Befehl oder einen leeren Schritt.
#[must_use]
pub fn ziel_des_schritts(befehl: &Befehl) -> Option<Ziel> {
    let Befehl::Zuruecksetzen(liste) = befehl else {
        return None;
    };
    liste.first().map(|a| Ziel {
        datei: a.datei.clone(),
        ebene: Ebenenwahl::Oberste,
    })
}

fn sende_zuruecksetzen(fenster: &Fensterzustand, befehl: Befehl, richtung: Richtung, text: &str) {
    let Some(ziel) = ziel_des_schritts(&befehl) else {
        return;
    };
    sende(fenster, ziel, befehl, richtung, text.to_owned(), false);
}

/// Der Ordner des offenen Projekts.
fn ordner(fenster: &Fensterzustand) -> Option<std::sync::Arc<dienst::Ordner>> {
    fenster
        .projekt
        .peek()
        .offen()
        .map(|o| std::sync::Arc::clone(&o.projekt.ordner))
}

fn ausgefallen() -> &'static str {
    t!(
        "Der Befehl ist abgebrochen; nichts gespeichert.",
        "The command broke off; nothing saved."
    )
}

/// Rückmeldung zu den Ergebnissen ohne eigene Behandlung.
fn sonst_text(e: &Befehlsergebnis) -> &'static str {
    match e {
        Befehlsergebnis::Unveraendert => t!("Nichts zu ändern.", "Nothing to change."),
        Befehlsergebnis::NurLesen => t!(
            "Das Projekt ist nur lesbar: nichts gespeichert.",
            "The project is read-only: nothing saved."
        ),
        Befehlsergebnis::Veraltet { .. } => t!(
            "Die Datei ändert sich gerade von außen; bitte gleich noch einmal.",
            "The file is being changed from outside; please try again in a moment."
        ),
        Befehlsergebnis::Gespeichert { .. }
        | Befehlsergebnis::Abgelehnt { .. }
        | Befehlsergebnis::Vorschau { .. } => "",
    }
}

fn sende(
    fenster: &Fensterzustand,
    ziel: Ziel,
    befehl: Befehl,
    richtung: Richtung,
    erledigt: String,
    nochmal: bool,
) {
    sende_dann(fenster, ziel, befehl, richtung, erledigt, nochmal, None);
}

/// Was nach einem gespeicherten Befehl noch laufen soll.
type Danach = Option<Box<dyn FnOnce()>>;

fn sende_dann(
    fenster: &Fensterzustand,
    ziel: Ziel,
    befehl: Befehl,
    richtung: Richtung,
    erledigt: String,
    nochmal: bool,
    danach: Danach,
) {
    let Some(ordner) = ordner(fenster) else {
        return;
    };
    let fenster = *fenster;
    let Fensterzustand {
        mut aendern,
        mut stand,
        mut auswahl,
        ..
    } = fenster;
    aendern.with_mut(|a| {
        // Eine alte Rückmeldung gilt nicht mehr, sobald etwas Neues versucht wird.
        a.meldung = None;
        a.zeige.clear();
        a.laeuft = true;
    });
    let anfrage = BefehlAnfrage {
        datei: ziel.datei.clone(),
        ebene: ziel.ebene.clone(),
        stand: *stand.peek(),
        befehl: befehl.clone(),
        nur_vorschau: false,
    };
    // `spawn_forever`: Der Befehl läuft zu Ende, auch wenn das Bauteil, das ihn auslöste
    // (etwa ein Formular), dabei verschwindet.
    let _ = dioxus::dioxus_core::spawn_forever(async move {
        let antwort = im_hintergrund(move || ordner.befehl(&anfrage)).await;
        aendern.with_mut(|a| a.laeuft = false);
        match antwort {
            Some(Ok(Befehlsergebnis::Gespeichert {
                stand: neu,
                aenderungen,
                waehle,
                nachsatz,
                ..
            })) => {
                let protokoll::Nachsatz { hinweis, angebote } = *nachsatz;
                stand.set(neu);
                if let Some(g) = waehle.as_deref().and_then(Gewaehlt::aus_wahl) {
                    auswahl.set(Auswahl::nur(g));
                }
                aendern.with_mut(|a| {
                    a.geschichte.gespeichert(richtung, aenderungen);
                    // Gelungenes sieht man im Bild; eine Rückmeldung nur, wenn `dienst` etwas
                    // dazu sagt oder einen nächsten Schritt anbietet.
                    if hinweis.is_empty() && angebote.is_empty() {
                        a.meldung = None;
                    } else {
                        let text = if hinweis.is_empty() {
                            erledigt
                        } else {
                            format!("{}. {hinweis}", erledigt.trim_end_matches('.'))
                        };
                        a.melde_mit(text, false, angebote, Some(ziel));
                    }
                });
                if let Some(d) = danach {
                    d();
                }
            }
            Some(Ok(Befehlsergebnis::Veraltet { stand: neu })) => {
                stand.set(neu);
                if nochmal {
                    aendern.with_mut(|a| {
                        a.geschichte.zuruecklegen(richtung, &befehl);
                        a.melde(sonst_text(&Befehlsergebnis::Veraltet { stand: neu }), true);
                    });
                } else {
                    // Einmal auf dem neuen Stand versuchen (etwa nach dem Speichern von außen).
                    sende_dann(&fenster, ziel, befehl, richtung, erledigt, true, danach);
                }
            }
            Some(Ok(Befehlsergebnis::Abgelehnt {
                grund,
                vorschlaege,
                zeige,
                ..
            })) => aendern.with_mut(|a| {
                a.geschichte.zuruecklegen(richtung, &befehl);
                a.zeige = zeige.iter().filter_map(|w| Gewaehlt::aus_wahl(w)).collect();
                a.melde_mit(grund, true, vorschlaege, Some(ziel));
            }),
            Some(Ok(anders)) => aendern.with_mut(|a| {
                a.geschichte.zuruecklegen(richtung, &befehl);
                if matches!(anders, Befehlsergebnis::Unveraendert) {
                    a.meldung = None;
                } else {
                    a.melde(sonst_text(&anders), true);
                }
            }),
            Some(Err(f)) => aendern.with_mut(|a| {
                a.geschichte.zuruecklegen(richtung, &befehl);
                a.melde(f.to_string(), true);
            }),
            None => aendern.with_mut(|a| {
                a.geschichte.zuruecklegen(richtung, &befehl);
                a.melde(ausgefallen(), true);
            }),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schritt(n: &str) -> Vec<Aenderung> {
        vec![Aenderung {
            datei: DateiPfad::neu("a.wn").unwrap(),
            vorher: format!("vor {n}"),
            nachher: format!("nach {n}"),
        }]
    }

    #[test]
    fn rueckgaengig_und_wiederholen() {
        let mut g = Geschichte::default();
        assert!(!g.kann_zurueck());
        g.gespeichert(Richtung::Neu, schritt("1"));
        g.gespeichert(Richtung::Neu, schritt("2"));
        // Rückgängig nimmt den letzten Schritt; seine Umkehrung wird wiederholbar.
        assert_eq!(g.nimm_zurueck(), Some(Befehl::Zuruecksetzen(schritt("2"))));
        g.gespeichert(Richtung::Zurueck, schritt("2r"));
        assert!(g.kann_vor());
        assert_eq!(g.nimm_vor(), Some(Befehl::Zuruecksetzen(schritt("2r"))));
        g.gespeichert(Richtung::Vor, schritt("2"));
        assert!(!g.kann_vor());
        // Ein neuer Befehl lässt Wiederholen verfallen.
        assert_eq!(g.nimm_zurueck(), Some(Befehl::Zuruecksetzen(schritt("2"))));
        g.gespeichert(Richtung::Zurueck, schritt("2r"));
        g.gespeichert(Richtung::Neu, schritt("3"));
        assert!(!g.kann_vor());
        assert_eq!(g.nimm_zurueck(), Some(Befehl::Zuruecksetzen(schritt("3"))));
        assert_eq!(g.nimm_zurueck(), Some(Befehl::Zuruecksetzen(schritt("1"))));
        assert_eq!(g.nimm_zurueck(), None);
    }

    #[test]
    fn abgelehntes_rueckgaengig_bleibt_in_der_geschichte() {
        let mut g = Geschichte::default();
        g.gespeichert(Richtung::Neu, schritt("1"));
        let befehl = g.nimm_zurueck().unwrap();
        g.zuruecklegen(Richtung::Zurueck, &befehl);
        assert!(g.kann_zurueck());
        assert!(!g.kann_vor());
        assert_eq!(g.nimm_zurueck(), Some(befehl));
    }

    #[test]
    fn wahl_hin_und_zurueck() {
        for w in [
            "groesse:F",
            "block:Hebel",
            "auswahl:Lager",
            "teil:s1",
            "werkzeug:Skizze",
            "baustein:Stufe",
        ] {
            let g = Gewaehlt::aus_wahl(w).unwrap();
            assert_eq!(g.als_wahl().as_deref(), Some(w));
        }
        assert_eq!(Gewaehlt::aus_wahl("punkt:P1"), None);
        assert_eq!(Gewaehlt::aus_wahl("groesse:"), None);
    }
}
