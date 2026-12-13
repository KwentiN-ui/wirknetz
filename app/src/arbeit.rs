//! Rechnen, ohne die Ansicht zu blockieren.
//!
//! Jeder Aufruf von `dienst` läuft auf einem eigenen Arbeitsfaden ([`im_hintergrund`]); die
//! Ansicht wartet darauf als Future. Veraltete Antworten werden verworfen: Jede Anfrageart
//! hat eine [`Folge`], jede Anfrage zieht eine [`Marke`], und eine Antwort zählt nur, wenn
//! ihre Marke noch die neueste ihrer Folge ist ([`use_abfrage`] macht das für Ansichten).

use std::cell::Cell;
use std::rc::Rc;

use dioxus::prelude::*;

/// Führt `arbeit` auf einem Arbeitsfaden aus. `None`, wenn der Faden nicht startet oder
/// abbricht (dann steht die Meldung auf der Fehlerausgabe).
pub async fn im_hintergrund<T: Send + 'static>(
    arbeit: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (senden, empfangen) = tokio::sync::oneshot::channel();
    let gestartet = std::thread::Builder::new()
        .name("wirknetz-arbeit".to_owned())
        .spawn(move || {
            // Ist die Ansicht nicht mehr interessiert, verfällt das Ergebnis.
            let _ = senden.send(arbeit());
        });
    if let Err(fehler) = gestartet {
        eprintln!("Arbeitsfaden startet nicht: {fehler}");
        return None;
    }
    empfangen.await.ok()
}

/// Die Folge der Anfragen einer Art: zählt, welche die neueste ist.
#[derive(Debug, Clone, Default)]
pub struct Folge(Rc<Cell<u64>>);

/// Die Nummer einer Anfrage in ihrer [`Folge`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Marke(u64);

impl Folge {
    /// Eine neue Anfrage: Alle älteren gelten ab jetzt als veraltet.
    #[must_use]
    pub fn neu(&self) -> Marke {
        let n = self.0.get().wrapping_add(1);
        self.0.set(n);
        Marke(n)
    }

    /// Ob `marke` noch die neueste Anfrage ist.
    #[must_use]
    pub fn ist_neueste(&self, marke: Marke) -> bool {
        self.0.get() == marke.0
    }
}

/// Stand einer Abfrage für die Ansicht.
#[derive(Debug, Clone, PartialEq)]
pub enum Abfrage<T> {
    /// Noch keine Antwort (die erste läuft).
    Laeuft,
    /// Die Antwort auf die neueste Anfrage; während eine neuere läuft, bleibt die letzte
    /// stehen (kein Flackern).
    Da(T),
    /// Der Arbeitsfaden ist ausgefallen.
    Ausgefallen,
}

/// Fragt `arbeit(schluessel)` auf einem Arbeitsfaden ab, neu bei jedem neuen Schlüssel (der
/// Schlüssel liest Signale, etwa Datei und Stand des Ordners). Antworten auf ältere
/// Schlüssel werden verworfen.
pub fn use_abfrage<K, T>(
    schluessel: impl FnMut() -> K + 'static,
    arbeit: fn(K) -> T,
) -> Signal<Abfrage<T>>
where
    K: PartialEq + Clone + Send + 'static,
    T: Send + 'static,
{
    let schluessel = use_memo(schluessel);
    let mut ergebnis = use_signal(|| Abfrage::Laeuft);
    let folge = use_hook(Folge::default);
    use_effect(move || {
        let k = schluessel();
        let marke = folge.neu();
        let folge = folge.clone();
        spawn(async move {
            let antwort = im_hintergrund(move || arbeit(k)).await;
            if folge.ist_neueste(marke) {
                ergebnis.set(antwort.map_or(Abfrage::Ausgefallen, Abfrage::Da));
            }
        });
    });
    ergebnis
}

/// Warteschlange einer Rechnung: höchstens eine läuft, und von den Anfragen, die währenddessen
/// kommen, wartet nur die neueste (zusammenfassen statt stapeln). So erzeugt ein Schieberegler
/// nie mehr als zwei Rechnungen auf einmal, egal wie schnell er gezogen wird.
pub struct Schlange<K> {
    laeuft: Cell<bool>,
    wartet: Cell<Option<K>>,
}

impl<K> Default for Schlange<K> {
    fn default() -> Self {
        Self {
            laeuft: Cell::new(false),
            wartet: Cell::new(None),
        }
    }
}

impl<K> Schlange<K> {
    /// Eine neue Anfrage. `Some`, wenn sie gleich laufen soll; sonst wartet sie und
    /// ersetzt eine ältere wartende.
    pub fn anfrage(&self, k: K) -> Option<K> {
        if self.laeuft.get() {
            self.wartet.set(Some(k));
            None
        } else {
            self.laeuft.set(true);
            Some(k)
        }
    }

    /// Die laufende Rechnung ist fertig: die wartende, die jetzt laufen soll, falls eine da
    /// ist; sonst ruht die Schlange.
    pub fn fertig(&self) -> Option<K> {
        let naechste = self.wartet.take();
        if naechste.is_none() {
            self.laeuft.set(false);
        }
        naechste
    }

    /// Ob gerade gerechnet wird.
    pub fn laeuft(&self) -> bool {
        self.laeuft.get()
    }
}

/// Eine Rechnung für die Ansicht: ihr Ergebnis und ob gerade eine neuere läuft.
pub struct Rechnung<T: 'static> {
    /// Ergebnis der zuletzt fertigen Rechnung.
    pub ergebnis: Signal<Abfrage<T>>,
    /// `true`, solange eine Rechnung läuft oder wartet.
    pub rechnet: Signal<bool>,
}

impl<T> Clone for Rechnung<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Rechnung<T> {}

impl<T> Rechnung<T> {
    /// Ohne Ergebnis, nichts läuft. Kein Hook: Die Signale gehören dem Aufrufer (etwa dem
    /// Fenster, damit die Antwort einen Neuaufbau der Ansicht überlebt).
    #[must_use]
    pub fn neu() -> Self {
        Self {
            ergebnis: Signal::new(Abfrage::Laeuft),
            rechnet: Signal::new(false),
        }
    }
}

/// Wie [`use_abfrage`], aber für teure Rechnungen, die schnell hintereinander angefragt
/// werden (Tippen, Ziehen), und mit dem Ergebnis in `ziel` (Signale, die länger leben
/// dürfen als das Bauteil): Je Rechnung läuft höchstens ein Arbeitsfaden, dazu wartet die
/// neueste Anfrage ([`Schlange`]). Jedes fertige Ergebnis wird gezeigt (beim Ziehen läuft
/// die Antwort mit); das letzte gehört zur neuesten Anfrage.
pub fn use_rechnung_in<K, T>(
    schluessel: impl FnMut() -> K + 'static,
    arbeit: fn(K) -> T,
    ziel: Rechnung<T>,
) where
    K: PartialEq + Clone + Send + 'static,
    T: Send + 'static,
{
    let schluessel = use_memo(schluessel);
    let Rechnung {
        mut ergebnis,
        mut rechnet,
    } = ziel;
    let schlange = use_hook(|| Rc::new(Schlange::<K>::default()));
    // Verschwindet das Bauteil mitten in einer Rechnung, bricht sie mit ihm ab.
    use_drop(move || rechnet.set(false));
    use_effect(move || {
        let k = schluessel();
        let Some(k) = schlange.anfrage(k) else {
            return;
        };
        rechnet.set(true);
        let schlange = Rc::clone(&schlange);
        spawn(async move {
            let mut k = k;
            loop {
                let antwort = im_hintergrund(move || arbeit(k)).await;
                ergebnis.set(antwort.map_or(Abfrage::Ausgefallen, Abfrage::Da));
                match schlange.fertig() {
                    Some(naechste) => k = naechste,
                    None => break,
                }
            }
            rechnet.set(false);
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nur_die_neueste_marke_zaehlt() {
        let f = Folge::default();
        let a = f.neu();
        assert!(f.ist_neueste(a));
        let b = f.neu();
        assert!(!f.ist_neueste(a));
        assert!(f.ist_neueste(b));
    }

    #[test]
    fn schlange_fasst_zusammen() {
        let s = Schlange::default();
        assert_eq!(s.anfrage(1), Some(1));
        assert!(s.laeuft());
        // Während 1 läuft, kommen 2, 3, 4: nur 4 wartet.
        assert_eq!(s.anfrage(2), None);
        assert_eq!(s.anfrage(3), None);
        assert_eq!(s.anfrage(4), None);
        assert_eq!(s.fertig(), Some(4));
        assert!(s.laeuft());
        assert_eq!(s.fertig(), None);
        assert!(!s.laeuft());
        assert_eq!(s.anfrage(5), Some(5));
    }
}
