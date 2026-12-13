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
}
