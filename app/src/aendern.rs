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

/// Rückgängig und Wiederholen: je Schritt die Dateien vor und nach dem Befehl, oder eine
/// umbenannte Datei.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Geschichte {
    zurueck: Vec<Schritt>,
    vor: Vec<Schritt>,
}

/// Ein Schritt der Geschichte, so wie er getan wurde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Schritt {
    /// Ein Befehl: die Dateien vorher und nachher.
    Texte(Vec<Aenderung>),
    /// Eine Datei wurde von `von` in `nach` umbenannt (mit ihren `import`-Zeilen);
    /// zurück heißt: wieder in `von` umbenennen.
    Umbenannt {
        /// Der alte Pfad.
        von: DateiPfad,
        /// Der neue Pfad.
        nach: DateiPfad,
    },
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

impl Schritt {
    /// Der Befehl, der einen Textschritt zurücksetzt; `None` für ein Umbenennen.
    #[must_use]
    pub fn befehl(self) -> Option<Befehl> {
        match self {
            Self::Texte(v) => Some(Befehl::Zuruecksetzen(v)),
            Self::Umbenannt { .. } => None,
        }
    }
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

    /// Nimmt den letzten Schritt zum Rückgängigmachen.
    pub fn nimm_zurueck(&mut self) -> Option<Schritt> {
        self.zurueck.pop()
    }

    /// Nimmt den letzten rückgängig gemachten Schritt.
    pub fn nimm_vor(&mut self) -> Option<Schritt> {
        self.vor.pop()
    }

    /// Ein Befehl ist gespeichert; `aenderungen` sind seine Dateien vorher und nachher.
    /// Rückgängig und Wiederholen speichern die Umkehrung als nächsten Schritt.
    pub fn gespeichert(&mut self, richtung: Richtung, aenderungen: Vec<Aenderung>) {
        self.lege_ab(richtung, Schritt::Texte(aenderungen));
    }

    /// Eine Datei wurde von `von` in `nach` umbenannt (auch beim Rückgängigmachen eines
    /// Umbenennens). Die Schritte, die Texte unter `von` setzen, gelten jetzt `nach`.
    pub fn umbenannt(&mut self, richtung: Richtung, von: DateiPfad, nach: DateiPfad) {
        for schritt in self.zurueck.iter_mut().chain(self.vor.iter_mut()) {
            if let Schritt::Texte(aenderungen) = schritt {
                for a in aenderungen.iter_mut().filter(|a| a.datei == von) {
                    a.datei = nach.clone();
                }
            }
        }
        self.lege_ab(richtung, Schritt::Umbenannt { von, nach });
    }

    fn lege_ab(&mut self, richtung: Richtung, schritt: Schritt) {
        match richtung {
            Richtung::Neu => {
                self.zurueck.push(schritt);
                self.vor.clear();
            }
            Richtung::Zurueck => self.vor.push(schritt),
            Richtung::Vor => self.zurueck.push(schritt),
        }
    }

    /// Ein Rückgängig- oder Wiederholen-Schritt kam nicht durch (abgelehnt, veraltet,
    /// gescheitert): Er kommt dorthin zurück, woher er genommen wurde.
    pub fn zuruecklegen(&mut self, richtung: Richtung, befehl: &Befehl) {
        let Befehl::Zuruecksetzen(schritt) = befehl else {
            return;
        };
        self.lege_zurueck(richtung, Schritt::Texte(schritt.clone()));
    }

    /// Wie [`Self::zuruecklegen`], für jeden Schritt.
    pub fn lege_zurueck(&mut self, richtung: Richtung, schritt: Schritt) {
        match richtung {
            Richtung::Neu => {}
            Richtung::Zurueck => self.zurueck.push(schritt),
            Richtung::Vor => self.vor.push(schritt),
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
        Some(Box::new(move |_| danach())),
    );
}

/// Wie [`fuehre_dann`]; `danach` bekommt dazu, was der Dienst als gewählt meldet (`art:name`),
/// etwa den Namen des eben angelegten Punkts (`punkt:Name`).
pub fn fuehre_dann_mit_wahl(
    fenster: Fensterzustand,
    ziel: Ziel,
    befehl: Befehl,
    erledigt: impl Into<String>,
    danach: impl FnOnce(Option<String>) + 'static,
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
        // Hängt nichts daran (keine Sätze zur Vorschau), gibt es nichts zu bestätigen:
        // Außer beim Zusammenfassen (Namensfeld) geht der Befehl gleich durch; Strg+Z
        // holt ihn zurück.
        let sofort = matches!(&antwort, Some(Ok(Befehlsergebnis::Vorschau { hinweis, .. })) if hinweis.trim().is_empty())
            && !matches!(befehl, Befehl::Zusammenfassen { .. });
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
        if sofort {
            vorschau_ausfuehren(fenster, None);
        }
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

/// Wie [`vorschau_ausfuehren`], aber die Karte bleibt stehen, bis der Befehl gespeichert ist:
/// bei einer Ablehnung bleibt sie mit der Eingabe (etwa dem Namen) offen, die Meldung steht
/// in ihr.
pub fn vorschau_bestaetigen(fenster: Fensterzustand, befehl: Option<Befehl>) {
    if gesperrt(&fenster) {
        return;
    }
    let mut aendern = fenster.aendern;
    let Some(v) = aendern.peek().vorschau.clone() else {
        return;
    };
    if aendern.peek().laeuft {
        return;
    }
    sende_dann(
        &fenster,
        v.ziel,
        befehl.unwrap_or(v.befehl),
        Richtung::Neu,
        v.erledigt,
        false,
        Some(Box::new(move |_| aendern.with_mut(|a| a.vorschau = None))),
    );
}

/// Macht den letzten Befehl rückgängig.
pub fn rueckgaengig(fenster: Fensterzustand) {
    // Vor dem Herausnehmen aus der Geschichte: Gesperrt bleibt der Schritt drin.
    if gesperrt(&fenster) {
        return;
    }
    let mut aendern = fenster.aendern;
    match aendern.with_mut(|a| a.geschichte.nimm_zurueck()) {
        Some(Schritt::Texte(v)) => sende_zuruecksetzen(
            &fenster,
            Befehl::Zuruecksetzen(v),
            Richtung::Zurueck,
            t!("Rückgängig gemacht", "Undone"),
        ),
        Some(Schritt::Umbenannt { von, nach }) => {
            benenne(&fenster, nach, von.to_string(), Richtung::Zurueck, None);
        }
        None => {}
    }
}

/// Wiederholt den zuletzt rückgängig gemachten Befehl.
pub fn wiederholen(fenster: Fensterzustand) {
    if gesperrt(&fenster) {
        return;
    }
    let mut aendern = fenster.aendern;
    match aendern.with_mut(|a| a.geschichte.nimm_vor()) {
        Some(Schritt::Texte(v)) => sende_zuruecksetzen(
            &fenster,
            Befehl::Zuruecksetzen(v),
            Richtung::Vor,
            t!("Wiederholt", "Redone"),
        ),
        // Gespeichert ist das Zurück-Umbenennen: wiederholen heißt, es umzukehren.
        Some(Schritt::Umbenannt { von, nach }) => {
            benenne(&fenster, nach, von.to_string(), Richtung::Vor, None);
        }
        None => {}
    }
}

/// Was nach dem Umbenennen gemeldet wird: `None` gelungen, sonst der Grund.
pub type NachUmbenennen = Option<Box<dyn FnOnce(Option<String>)>>;

/// Benennt die Datei `von` in `nach` um oder verschiebt sie (ein Pfad mit `/`); `dienst`
/// stellt dabei jede `import`-Zeile des Projekts um. Ein Schritt für Rückgängig. Die offene
/// Datei bleibt offen (unter dem neuen Namen), ihre Fragen ziehen mit. `fertig` hört das
/// Ergebnis (für das Namensfeld der Dateiliste); ohne geht ein Fehler in die Rückmeldung.
pub fn datei_umbenennen(
    fenster: Fensterzustand,
    von: DateiPfad,
    nach: String,
    fertig: NachUmbenennen,
) {
    benenne(&fenster, von, nach, Richtung::Neu, fertig);
}

fn benenne(
    fenster: &Fensterzustand,
    von: DateiPfad,
    nach: String,
    richtung: Richtung,
    fertig: NachUmbenennen,
) {
    let fenster = *fenster;
    let mut aendern = fenster.aendern;
    let schritt = Schritt::Umbenannt {
        von: DateiPfad::neu(&nach).unwrap_or_else(|_| von.clone()),
        nach: von.clone(),
    };
    let scheitert = move |grund: String, fertig: NachUmbenennen| {
        aendern.with_mut(|a| {
            a.geschichte.lege_zurueck(richtung, schritt);
            if fertig.is_none() {
                a.melde(grund.clone(), true);
            }
        });
        if let Some(f) = fertig {
            f(Some(grund));
        }
    };
    let entwurf_offen = fenster
        .code
        .sitzung
        .peek()
        .as_ref()
        .is_some_and(|s| s.datei == von && s.ungespeichert());
    if fenster.code.sperrt() || entwurf_offen {
        scheitert(
            t!(
                "Der Code dieser Datei ist nicht gespeichert: erst speichern oder verwerfen, dann umbenennen.",
                "The code of this file is not saved: save or discard it first, then rename."
            )
            .to_owned(),
            fertig,
        );
        return;
    }
    let Some(ordner) = ordner(&fenster) else {
        return;
    };
    let mut stand = fenster.stand;
    let anfrage = protokoll::UmbenennAnfrage {
        datei: von,
        nach,
        stand: *stand.peek(),
    };
    aendern.with_mut(|a| {
        a.meldung = None;
        a.laeuft = true;
    });
    let _ = dioxus::dioxus_core::spawn_forever(async move {
        let antwort = im_hintergrund(move || ordner.benenne_um(&anfrage)).await;
        aendern.with_mut(|a| a.laeuft = false);
        match antwort {
            Some(Ok(u)) => {
                stand.set(u.stand);
                if u.von == u.pfad {
                    // Nichts zu tun; die Geschichte bekommt keinen Schritt.
                    if let Some(f) = fertig {
                        f(None);
                    }
                    return;
                }
                aendern.with_mut(|a| {
                    a.geschichte
                        .umbenannt(richtung, u.von.clone(), u.pfad.clone());
                    let n = u.umgestellt.len();
                    let text = match n {
                        0 => t!(
                            format!("{} heißt jetzt {}", u.von, u.pfad),
                            format!("{} is now {}", u.von, u.pfad)
                        ),
                        _ => t!(
                            format!(
                                "{} heißt jetzt {}; import-Zeilen in {n} Datei(en) umgestellt",
                                u.von, u.pfad
                            ),
                            format!(
                                "{} is now {}; import lines updated in {n} file(s)",
                                u.von, u.pfad
                            )
                        ),
                    };
                    a.melde(text, false);
                });
                nach_umbenennen(&fenster, &u.von, &u.pfad);
                if let Some(f) = fertig {
                    f(None);
                }
            }
            Some(Err(protokoll::AnlegeFehler::Veraltet { stand: neu })) => {
                stand.set(neu);
                scheitert(
                    protokoll::AnlegeFehler::Veraltet { stand: neu }.to_string(),
                    fertig,
                );
            }
            Some(Err(f)) => scheitert(f.to_string(), fertig),
            None => scheitert(ausgefallen().to_owned(), fertig),
        }
    });
}

/// Was im Fenster an der umbenannten Datei hängt, zieht mit: die offene Datei, ihre Fragen
/// und die letzte gute Antwort.
fn nach_umbenennen(fenster: &Fensterzustand, von: &DateiPfad, nach: &DateiPfad) {
    let mut fragen = fenster.fragen.fragen;
    fragen.with_mut(|f| f.benenne_um(von, nach));
    let mut gute = fenster.fragen.gute;
    if gute.peek().as_ref().is_some_and(|(d, _)| d == von) {
        gute.set(None);
    }
    let offen = fenster.projekt.peek().offen().and_then(|o| o.datei.clone());
    if offen.as_ref() == Some(von) {
        crate::projekt::waehle_datei(*fenster, nach.clone());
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
type Danach = Option<Box<dyn FnOnce(Option<String>)>>;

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
                let gewaehlt_text = waehle.clone();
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
                    d(gewaehlt_text);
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
        assert_eq!(g.nimm_zurueck(), Some(Schritt::Texte(schritt("2"))));
        g.gespeichert(Richtung::Zurueck, schritt("2r"));
        assert!(g.kann_vor());
        assert_eq!(g.nimm_vor(), Some(Schritt::Texte(schritt("2r"))));
        g.gespeichert(Richtung::Vor, schritt("2"));
        assert!(!g.kann_vor());
        // Ein neuer Befehl lässt Wiederholen verfallen.
        assert_eq!(g.nimm_zurueck(), Some(Schritt::Texte(schritt("2"))));
        g.gespeichert(Richtung::Zurueck, schritt("2r"));
        g.gespeichert(Richtung::Neu, schritt("3"));
        assert!(!g.kann_vor());
        assert_eq!(g.nimm_zurueck(), Some(Schritt::Texte(schritt("3"))));
        assert_eq!(g.nimm_zurueck(), Some(Schritt::Texte(schritt("1"))));
        assert_eq!(g.nimm_zurueck(), None);
    }

    #[test]
    fn abgelehntes_rueckgaengig_bleibt_in_der_geschichte() {
        let mut g = Geschichte::default();
        g.gespeichert(Richtung::Neu, schritt("1"));
        let Some(Schritt::Texte(v)) = g.nimm_zurueck() else {
            panic!("Textschritt erwartet");
        };
        let befehl = Befehl::Zuruecksetzen(v.clone());
        g.zuruecklegen(Richtung::Zurueck, &befehl);
        assert!(g.kann_zurueck());
        assert!(!g.kann_vor());
        assert_eq!(g.nimm_zurueck(), Some(Schritt::Texte(v)));
    }

    #[test]
    fn umbenennen_ist_ein_schritt_und_nimmt_die_texte_mit() {
        let a = DateiPfad::neu("a.wn").unwrap();
        let b = DateiPfad::neu("teile/b.wn").unwrap();
        let mut g = Geschichte::default();
        g.gespeichert(Richtung::Neu, schritt("1"));
        g.umbenannt(Richtung::Neu, a.clone(), b.clone());
        assert_eq!(
            g.nimm_zurueck(),
            Some(Schritt::Umbenannt {
                von: a.clone(),
                nach: b.clone()
            })
        );
        // Der ältere Textschritt gilt jetzt der Datei unter ihrem neuen Namen.
        let Some(Schritt::Texte(v)) = g.nimm_zurueck() else {
            panic!("Textschritt erwartet");
        };
        assert_eq!(v[0].datei, b);
        // Zurück-Umbenennen landet unter Wiederholen und stellt die Pfade zurück.
        g.gespeichert(Richtung::Neu, schritt("2"));
        g.umbenannt(Richtung::Zurueck, b.clone(), a.clone());
        assert!(g.kann_vor());
        assert_eq!(g.nimm_vor(), Some(Schritt::Umbenannt { von: b, nach: a }));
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
