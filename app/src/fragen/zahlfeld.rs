//! Zahlfeld der Fragen: zeigt außerhalb der Bearbeitung den Wert in handlicher Einheit
//! (50 kN statt 50000 N), beim Bearbeiten den genauen Text. Baut auf [`crate::feld::Eingabefeld`]
//! auf, damit schnelles Tippen keine Zeichen verliert.
//!
//! Die Regel, wann der Text von außen ins Feld kommt, ist [`soll_nachziehen`] (rein, getestet):
//! Ohne Fokus immer, mit Fokus nur gleich nach dem Fokussieren und nach `change` (Umrechnen in die
//! Einheit der Größe). Während des Tippens nie, sonst könnte ein verspäteter Stand der Daten
//! getippte Zeichen überschreiben.

use dioxus::prelude::*;

use crate::feld::Eingabefeld;

/// Soll der Text aus den Daten jetzt ins Feld? `fokus`: das Feld wird bearbeitet;
/// `einmal`: es wurde gerade fokussiert oder bestätigt; `festhalten`: die Eltern wollen den
/// getippten Text behalten (etwa weil er abgelehnt wurde und der Fehler daneben steht).
#[must_use]
pub fn soll_nachziehen(fokus: bool, einmal: bool, festhalten: bool) -> bool {
    !festhalten && (!fokus || einmal)
}

/// Zahlfeld mit Text aus den Daten. `oneingabe` bekommt jeden getippten Stand (Rechnen beim
/// Tippen), `onchange` den Text beim Verlassen oder mit Eingabe.
#[component]
pub fn Zahlfeld(
    /// Der genaue Text aus den Daten (beim Bearbeiten gezeigt).
    roh: String,
    /// Der Text außerhalb der Bearbeitung; `None` = wie `roh`.
    handlich: Option<String>,
    #[props(default, into)] class: String,
    #[props(default, into)] platzhalter: String,
    #[props(default, into)] titel: String,
    #[props(default)] groesse: Option<u32>,
    /// Getippten Text behalten, auch wenn sich die Daten ändern oder das Feld verlassen wird.
    #[props(default)]
    festhalten: bool,
    oneingabe: Option<EventHandler<String>>,
    onchange: EventHandler<String>,
) -> Element {
    let mut fokus = use_signal(|| false);
    let mut einmal = use_hook(|| CopyValue::new(false));
    let gezeigt = if fokus() {
        roh.clone()
    } else {
        handlich.unwrap_or_else(|| roh.clone())
    };
    // Beim Tippen keine Attribute ändern: Jede Änderung zeichnet das Element neu (siehe
    // `crate::feld`), und der Titel folgt sonst dem getippten Text.
    let titel = if fokus() { String::new() } else { titel };
    let mut wert = use_signal(|| gezeigt.clone());
    use_effect(use_reactive!(|gezeigt, festhalten| {
        let jetzt = einmal.replace(false);
        if soll_nachziehen(*fokus.peek(), jetzt, festhalten) && *wert.peek() != gezeigt {
            wert.set(gezeigt);
        }
    }));
    rsx! {
        span { class: "zahlfeld",
            onfocusin: move |_| {
                einmal.set(true);
                fokus.set(true);
            },
            onfocusout: move |_| fokus.set(false),
            Eingabefeld { wert, class, platzhalter, titel, groesse,
                oneingabe: move |t: String| {
                    einmal.set(false);
                    if let Some(h) = oneingabe {
                        h.call(t);
                    }
                },
                onchange: move |()| {
                    einmal.set(true);
                    onchange.call(wert.peek().clone());
                },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::soll_nachziehen;

    #[test]
    fn beim_tippen_bleibt_der_getippte_text() {
        assert!(!soll_nachziehen(true, false, false));
    }

    #[test]
    fn ohne_fokus_nach_fokus_und_nach_change_kommen_die_daten() {
        assert!(soll_nachziehen(false, false, false));
        assert!(soll_nachziehen(true, true, false));
    }

    #[test]
    fn festgehaltener_text_bleibt() {
        assert!(!soll_nachziehen(false, false, true));
        assert!(!soll_nachziehen(true, true, true));
    }
}
