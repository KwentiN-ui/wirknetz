//! Abbruch einer laufenden Rechnung von außen.
//!
//! Wer eine lange Rechnung startet, führt sie in [`mit_abbruch`] aus und gibt dabei ein
//! Flag mit. Setzt jemand das Flag, hört die Rechnung an der nächsten Prüfstelle auf (jede
//! Lösung eines Orts, [`Ort::loese`](crate::Ort::loese)) und [`mit_abbruch`] gibt
//! [`Abgebrochen`] zurück. Der Abbruch geht als Ausnahme (`resume_unwind`, ohne Meldung)
//! durch die Rechnung: Ihr Zwischenstand verfällt, nichts davon wird weiterverwendet.
//! Fäden, die der Kern selbst startet, übernehmen das Flag ([`Flagge`]).

use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Das Flag, mit dem man eine Rechnung abbricht.
pub type Abbruchflag = Arc<AtomicBool>;

/// Die Rechnung wurde abgebrochen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Abgebrochen;

/// Ausnahme-Nutzlast des Abbruchs (nur dieser Typ löst [`mit_abbruch`] aus).
struct Signal;

thread_local! {
    static FLAG: Cell<Option<Abbruchflag>> = const { Cell::new(None) };
}

/// Führt `rechnung` aus; setzt jemand `flag`, bricht sie ab und das Ergebnis ist
/// `Err(Abgebrochen)`. Andere Ausnahmen gehen weiter.
///
/// # Errors
/// [`Abgebrochen`], wenn das Flag während der Rechnung gesetzt wurde.
pub fn mit_abbruch<T>(flag: &Abbruchflag, rechnung: impl FnOnce() -> T) -> Result<T, Abgebrochen> {
    let vorher = FLAG.with(|f| f.replace(Some(Arc::clone(flag))));
    let ergebnis = catch_unwind(AssertUnwindSafe(rechnung));
    FLAG.with(|f| f.set(vorher));
    match ergebnis {
        Ok(t) => Ok(t),
        Err(nutzlast) if nutzlast.is::<Signal>() => Err(Abgebrochen),
        Err(nutzlast) => resume_unwind(nutzlast),
    }
}

/// Prüfstelle: Ist das Flag der laufenden Rechnung gesetzt, geht der Abbruch los.
pub(crate) fn pruefe() {
    let gesetzt = FLAG.with(|f| {
        let flag = f.take();
        let gesetzt = flag
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Relaxed));
        f.set(flag);
        gesetzt
    });
    if gesetzt {
        resume_unwind(Box::new(Signal));
    }
}

/// Das Flag der laufenden Rechnung, zum Mitgeben an einen Faden des Kerns.
pub(crate) fn flagge() -> Option<Abbruchflag> {
    FLAG.with(|f| {
        let flag = f.take();
        f.set(flag.clone());
        flag
    })
}

/// Führt `rechnung` in einem Faden aus, der das Flag von [`flagge`] übernimmt. Ein Abbruch
/// geht als Ausnahme weiter an den, der den Faden einsammelt.
pub(crate) fn mit_flagge<T>(flagge: Option<&Abbruchflag>, rechnung: impl FnOnce() -> T) -> T {
    let vorher = FLAG.with(|f| f.replace(flagge.cloned()));
    let ergebnis = catch_unwind(AssertUnwindSafe(rechnung));
    FLAG.with(|f| f.set(vorher));
    match ergebnis {
        Ok(t) => t,
        Err(nutzlast) => resume_unwind(nutzlast),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gesetztes_flag_bricht_ab_und_sonst_nicht() {
        let flag = Arc::new(AtomicBool::new(false));
        assert_eq!(mit_abbruch(&flag, || 7), Ok(7));
        let mut schritte = 0;
        let r = mit_abbruch(&flag, || {
            for i in 0..10 {
                if i == 3 {
                    flag.store(true, Ordering::Relaxed);
                }
                pruefe();
                schritte += 1;
            }
        });
        assert_eq!(r, Err(Abgebrochen));
        assert_eq!(schritte, 3);
        // Außerhalb ist nichts gesetzt.
        pruefe();
    }
}
