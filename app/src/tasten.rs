//! Alle Tastenkürzel des Fensters an einem Ort: eine Tabelle Taste → [`Kuerzel`] als reine
//! Funktion. Das Wurzel-Element des Fensters fängt die Tasten (es ist fokussierbar, ein
//! Klick irgendwo gibt ihm den Fokus) und führt das Kürzel aus.
//!
//! Eingabefelder halten ihre Tasten selbst: Sie rufen [`im_feld`] in ihrem `onkeydown`,
//! damit Entf, Strg+Z oder Buchstaben dort tippen statt im Bild zu wirken.

use dioxus::prelude::*;

use crate::fenster::Vorwahl;

/// Was eine Taste auslöst.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kuerzel {
    /// Dateiliste in der Kopfleiste auf- oder zuklappen (Strg+O).
    DateiWaehlen,
    /// Den Finder öffnen (Strg+K).
    Finden,
    /// Letzten Befehl rückgängig machen (Strg+Z).
    Rueckgaengig,
    /// Wiederholen (Strg+Y, Strg+Umschalt+Z).
    Wiederholen,
    /// Offenes schließen, Auswahl aufheben (Esc).
    Abbrechen,
    /// Gewähltes entfernen (Entf, Rücktaste), nur in Bauen.
    Loeschen,
    /// Neue Größe (N), nur in Bauen.
    NeueGroesse,
    /// Neues Teil eines Bausteins (T), nur in Bauen.
    NeuesTeil,
    /// Block aus den gewählten Größen (B), nur in Bauen.
    NeuerBlock,
    /// Gewähltes zu einem Baustein machen (Strg+G), nur in Bauen.
    ZuBaustein,
    /// Gewählte Knoten um 90° drehen (Strg+R), nur in Bauen.
    Drehen,
    /// Plätze an die Automatik zurückgeben (A), nur in Bauen.
    Ausrichten,
    /// Gewählte Knoten um Rasterschritte schieben (Pfeiltasten): nach rechts, nach unten.
    Schieben(i8, i8),
    /// Eine Taste des offenen Werkzeugs (Skizze …): dessen eigene Tabelle
    /// (`werkzeuge::taste_fuer`) geht in Bauen vor den Tasten des Ebenenbilds.
    Werkzeug(crate::werkzeuge::Taste),
}

/// Die Tabelle: welches Kürzel eine Taste mit diesen Umschaltern in dieser Vorwahl
/// auslöst.
#[must_use]
pub fn kuerzel(
    taste: &Key,
    strg: bool,
    umschalt: bool,
    alt: bool,
    vorwahl: Vorwahl,
    werkzeug: Option<protokoll::Werkzeugart>,
) -> Option<Kuerzel> {
    if alt {
        return None;
    }
    let bauen = vorwahl == Vorwahl::Bauen;
    if bauen
        && !strg
        && let Some(art) = werkzeug
    {
        return crate::werkzeuge::taste_fuer(art, taste, umschalt).map(Kuerzel::Werkzeug);
    }
    let zeichen = match taste {
        Key::Character(c) => Some(c.to_lowercase()),
        _ => None,
    };
    let k = match (zeichen.as_deref(), taste, strg) {
        (Some("o"), _, true) if !umschalt => Kuerzel::DateiWaehlen,
        (Some("k"), _, true) if !umschalt => Kuerzel::Finden,
        (Some("z"), _, true) if umschalt => Kuerzel::Wiederholen,
        (Some("z"), _, true) => Kuerzel::Rueckgaengig,
        (Some("y"), _, true) if !umschalt => Kuerzel::Wiederholen,
        (Some("g"), _, true) if bauen && !umschalt => Kuerzel::ZuBaustein,
        (Some("r"), _, true) if bauen && !umschalt => Kuerzel::Drehen,
        (Some("a"), _, false) if bauen && !umschalt => Kuerzel::Ausrichten,
        (_, Key::ArrowLeft, false) if bauen => Kuerzel::Schieben(-1, 0),
        (_, Key::ArrowRight, false) if bauen => Kuerzel::Schieben(1, 0),
        (_, Key::ArrowUp, false) if bauen => Kuerzel::Schieben(0, -1),
        (_, Key::ArrowDown, false) if bauen => Kuerzel::Schieben(0, 1),
        (Some("n"), _, false) if bauen && !umschalt => Kuerzel::NeueGroesse,
        (Some("t"), _, false) if bauen && !umschalt => Kuerzel::NeuesTeil,
        (Some("b"), _, false) if bauen && !umschalt => Kuerzel::NeuerBlock,
        (_, Key::Escape, _) => Kuerzel::Abbrechen,
        (_, Key::Delete | Key::Backspace, false) if bauen => Kuerzel::Loeschen,
        _ => return None,
    };
    Some(k)
}

/// Das Wurzel-Element des Fensters (Kontext), das die Tasten fängt.
#[derive(Clone, Copy)]
pub struct Wurzel(pub Signal<Option<std::rc::Rc<MountedData>>>);

/// Gibt der Wurzel den Fokus zurück, etwa wenn ein Formular mit dem Fokus verschwindet
/// (sonst landeten die Tasten beim Dokument, nicht bei der Wurzel).
pub fn fokus_zurueck() {
    let Some(w) = try_consume_context::<Wurzel>() else {
        return;
    };
    if let Some(daten) = w.0.peek().clone() {
        let _ = dioxus::dioxus_core::spawn_forever(async move {
            let _ = daten.set_focus(true).await;
        });
    }
}

/// Für das `onkeydown` eines Eingabefelds: Die Taste bleibt im Feld (außer Esc, das auch
/// schließen soll, was offen ist).
pub fn im_feld(e: &KeyboardEvent) {
    if e.key() != Key::Escape {
        e.stop_propagation();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn z(c: &str) -> Key {
        Key::Character(c.to_owned())
    }

    #[test]
    fn tabelle() {
        let b = Vorwahl::Bauen;
        let f = Vorwahl::Fragen;
        assert_eq!(
            kuerzel(&z("o"), true, false, false, f, None),
            Some(Kuerzel::DateiWaehlen)
        );
        assert_eq!(
            kuerzel(&z("O"), true, false, false, b, None),
            Some(Kuerzel::DateiWaehlen)
        );
        assert_eq!(
            kuerzel(&z("k"), true, false, false, f, None),
            Some(Kuerzel::Finden)
        );
        assert_eq!(kuerzel(&z("k"), false, false, false, b, None), None);
        assert_eq!(
            kuerzel(&z("z"), true, false, false, f, None),
            Some(Kuerzel::Rueckgaengig)
        );
        assert_eq!(
            kuerzel(&z("Z"), true, true, false, b, None),
            Some(Kuerzel::Wiederholen)
        );
        assert_eq!(
            kuerzel(&z("y"), true, false, false, b, None),
            Some(Kuerzel::Wiederholen)
        );
        assert_eq!(
            kuerzel(&z("n"), false, false, false, b, None),
            Some(Kuerzel::NeueGroesse)
        );
        assert_eq!(
            kuerzel(&z("t"), false, false, false, b, None),
            Some(Kuerzel::NeuesTeil)
        );
        assert_eq!(
            kuerzel(&z("b"), false, false, false, b, None),
            Some(Kuerzel::NeuerBlock)
        );
        assert_eq!(
            kuerzel(&z("g"), true, false, false, b, None),
            Some(Kuerzel::ZuBaustein)
        );
        assert_eq!(
            kuerzel(&z("r"), true, false, false, b, None),
            Some(Kuerzel::Drehen)
        );
        assert_eq!(
            kuerzel(&z("a"), false, false, false, b, None),
            Some(Kuerzel::Ausrichten)
        );
        assert_eq!(
            kuerzel(&Key::ArrowLeft, false, false, false, b, None),
            Some(Kuerzel::Schieben(-1, 0))
        );
        assert_eq!(kuerzel(&z("a"), false, false, false, f, None), None);
        assert_eq!(
            kuerzel(&Key::Delete, false, false, false, b, None),
            Some(Kuerzel::Loeschen)
        );
        assert_eq!(
            kuerzel(&Key::Escape, false, false, false, f, None),
            Some(Kuerzel::Abbrechen)
        );
        // Bauen-Kürzel gelten in Fragen nicht, Alt nie.
        assert_eq!(kuerzel(&z("n"), false, false, false, f, None), None);
        assert_eq!(kuerzel(&Key::Delete, false, false, false, f, None), None);
        assert_eq!(kuerzel(&z("z"), true, false, true, b, None), None);
        assert_eq!(kuerzel(&z("x"), false, false, false, b, None), None);
        // Ist ein Werkzeug offen, gehen seine Tasten vor (N: rechtwinklig statt neue Größe);
        // Strg+Z bleibt Rückgängig.
        let skizze = Some(protokoll::Werkzeugart::Skizze);
        assert!(matches!(
            kuerzel(&z("n"), false, false, false, b, skizze),
            Some(Kuerzel::Werkzeug(_))
        ));
        assert_eq!(
            kuerzel(&z("z"), true, false, false, b, skizze),
            Some(Kuerzel::Rueckgaengig)
        );
    }
}
