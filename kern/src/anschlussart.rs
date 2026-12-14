//! Anschlussarten mit Fluss: `connector … end`, `flow` und Knoten.
//!
//! ```text
//! connector Flange
//!     quantity s [mm] -1000..1000 "Weg" en "position"
//!     flow     F [N]              "Kraft in den Baustein" en "force into the component"
//! end
//!
//! component Spring
//!     port a: Flange "linkes Ende"
//!     port b: Flange "rechtes Ende"
//!     …
//! end
//!
//! part f1: Spring
//! part f2: Spring (a = f1.b)
//! part f3: Spring (a = f1.b, b = f2.b)
//! ```
//!
//! - Eine **Anschlussart** ([`Anschlussart`]) steht auf oberster Ebene einer Datei und hat
//!   nur Zeilen `quantity` und `flow`. Sie ist importierbar wie ein Baustein. Eine Art ohne
//!   `flow` ist ein reines **Bündel**: Alle Glieder werden gleichgesetzt.
//! - `flow` ist immer mit Vorzeichen: Ohne Bereich bekommt er `..` (beide Seiten offen,
//!   Maßstab 1 in seiner Einheit); ein positiver Bereich ist ein Fehler.
//! - `port a: Flange` im Baustein legt ein [`Buendel`] an: je Glied eine Größe `a.s`,
//!   `a.F`, die ein Anschluss des Bausteins ist. Von außen heißen sie `f1.a.s`.
//! - `part f2: Spring (a = f1.b)` verbindet zwei Anschlüsse gleicher Art. Alle
//!   Anschlüsse, die so zusammenhängen, bilden einen **Knoten**: Die `quantity`-Glieder
//!   sind dieselbe Größe (wie bei jeder Übergabe), je `flow`-Glied entsteht ein innerer
//!   Block "Summe null". Ein Anschluss des umgebenden Bausteins im Knoten zählt mit
//!   umgekehrtem Vorzeichen: Sein Fluss wird nach außen durchgereicht.
//! - Ein Anschluss ohne Verbindung bekommt **keine** Gleichung: Sein Fluss ist eine
//!   gewöhnliche Größe der Frage. Auf der obersten Ebene sagt ein Bauhinweis, dass er offen
//!   ist ([`crate::bild::Hinweisursache::AnschlussOffen`]).

use std::fmt;
use std::sync::Arc;

use crate::id::{BlockId, Ebene, GroesseId, Kennung, TeilId};
use crate::modell::Groesse;
use crate::textstelle::Fundort;

/// Das Schlüsselwort einer Anschlussart.
pub const CONNECTOR: &str = "connector";

/// Das Schlüsselwort eines Flussglieds in einer Anschlussart.
pub const FLOW: &str = "flow";

/// Ein Glied einer Anschlussart.
#[derive(Debug, Clone, PartialEq)]
pub struct Glied {
    /// Die Größe, wie sie in der Art steht (Name ohne Anschluss davor).
    groesse: Groesse,
    /// `flow`: Im Knoten summiert sich das Glied zu null, statt gleichgesetzt zu werden.
    fluss: bool,
    /// Die geteilte Laufgröße, über der das Glied verläuft (`quantity s(Time)`); `None` für
    /// eine Zahl.
    lauf: Option<Arc<crate::feld::GeteilterLauf>>,
}

impl Glied {
    /// Legt ein Glied an.
    #[must_use]
    pub(crate) fn neu(
        groesse: Groesse,
        fluss: bool,
        lauf: Option<Arc<crate::feld::GeteilterLauf>>,
    ) -> Self {
        Self {
            groesse,
            fluss,
            lauf,
        }
    }

    /// Die geteilte Laufgröße, über der das Glied verläuft; `None` für eine Zahl.
    #[must_use]
    pub fn lauf(&self) -> Option<&Arc<crate::feld::GeteilterLauf>> {
        self.lauf.as_ref()
    }

    /// Die Größe, wie sie in der Art steht.
    #[must_use]
    pub fn groesse(&self) -> &Groesse {
        &self.groesse
    }

    /// Der Name des Glieds.
    #[must_use]
    pub fn name(&self) -> &str {
        self.groesse.name()
    }

    /// Ob das Glied ein Fluss ist (`flow`).
    #[must_use]
    pub fn ist_fluss(&self) -> bool {
        self.fluss
    }
}

/// Eine Anschlussart: `connector Name … end`.
#[derive(Debug, Clone, PartialEq)]
pub struct Anschlussart {
    name: Arc<str>,
    glieder: Vec<Glied>,
    fundort: Fundort,
}

impl Anschlussart {
    /// Legt eine gelesene Art an.
    pub(crate) fn neu(name: &str, glieder: Vec<Glied>, fundort: Fundort) -> Self {
        Self {
            name: Arc::from(name),
            glieder,
            fundort,
        }
    }

    /// Der Name der Art, gefaltet.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Die Glieder in der Reihenfolge des Texts.
    #[must_use]
    pub fn glieder(&self) -> &[Glied] {
        &self.glieder
    }

    /// Ob die Art ein Flussglied hat; ohne ist sie ein reines Bündel.
    #[must_use]
    pub fn hat_fluss(&self) -> bool {
        self.glieder.iter().any(Glied::ist_fluss)
    }

    /// Wo die Art steht.
    #[must_use]
    pub fn stelle(&self) -> &Fundort {
        &self.fundort
    }
}

/// Zwei Arten sind gleich, wenn sie dieselbe gelesene Art sind (nicht nur gleich heißen).
#[must_use]
pub fn gleiche_art(a: &Arc<Anschlussart>, b: &Arc<Anschlussart>) -> bool {
    Arc::ptr_eq(a, b)
}

/// Ein Anschluss mit Art auf einer Ebene: `port a: Flange` des Bausteins selbst oder eines
/// seiner Teile (`f1.b`, auch tiefer `g.f1.b`).
#[derive(Debug, Clone)]
pub struct Buendel<E: Ebene> {
    pub(crate) name: String,
    pub(crate) art: Arc<Anschlussart>,
    /// Je Glied der Art (in ihrer Reihenfolge) die Größe.
    pub(crate) glieder: Vec<GroesseId<E>>,
    /// Das Teil, dessen Anschluss es ist; `None` für einen Anschluss dieser Ebene selbst
    /// (nur in einem Baustein).
    pub(crate) teil: Option<TeilId<E>>,
    /// Ob der Anschluss auf der Ebene seines Teils mit einem anderen verbunden ist.
    pub(crate) verbunden: bool,
    /// Die Beschreibung aus der Zeile `port`.
    pub(crate) beschreibung: Option<crate::mehrsprachig::Beschreibung>,
    /// Der Anschluss dieser Ebene, den die Zeile des Teils ihm übergibt (`f1.b` bei
    /// `part f2: Spring (a = f1.b)`, `a` für einen eigenen Anschluss).
    pub(crate) an: Option<String>,
}

impl<E: Ebene> Buendel<E> {
    /// Der Pfadname: `a` im Baustein, `f1.b` für ein Teil.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Die Art.
    #[must_use]
    pub fn art(&self) -> &Arc<Anschlussart> {
        &self.art
    }

    /// Je Glied der Art die Größe, in der Reihenfolge der Art.
    #[must_use]
    pub fn glieder(&self) -> &[GroesseId<E>] {
        &self.glieder
    }

    /// Die Größen der Flussglieder.
    pub fn fluesse(&self) -> impl Iterator<Item = GroesseId<E>> + '_ {
        self.art
            .glieder
            .iter()
            .zip(&self.glieder)
            .filter(|(g, _)| g.fluss)
            .map(|(_, id)| *id)
    }

    /// Das Teil, dessen Anschluss es ist; `None` für einen Anschluss der Ebene selbst.
    #[must_use]
    pub fn teil(&self) -> Option<TeilId<E>> {
        self.teil
    }

    /// Ob der Anschluss mit einem anderen verbunden ist.
    #[must_use]
    pub fn ist_verbunden(&self) -> bool {
        self.verbunden
    }

    /// Ob der Anschluss offen ist: nicht verbunden, mit mindestens einem Fluss.
    #[must_use]
    pub fn ist_offen(&self) -> bool {
        !self.verbunden && self.art.hat_fluss()
    }

    /// Die Beschreibung aus der Zeile `port`, in der Sprache von [`wirknetz_sprache::jetzt`].
    #[must_use]
    pub fn beschreibung(&self) -> Option<&str> {
        self.beschreibung
            .as_ref()
            .map(crate::mehrsprachig::Beschreibung::jetzt)
    }

    /// Der Anschluss dieser Ebene, den die Zeile des Teils ihm übergibt (`f1.b` bei
    /// `part f2: Spring (a = f1.b)`); `None` ohne Übergabe.
    #[must_use]
    pub fn an(&self) -> Option<&str> {
        self.an.as_deref()
    }

    /// Dasselbe Bündel auf einer anderen Ebene; `None`, wenn eine Kennung fehlt.
    pub(crate) fn umbenannt<F: Ebene>(
        &self,
        name: String,
        groesse: &dyn Fn(GroesseId<E>) -> Option<GroesseId<F>>,
        teil: Option<TeilId<F>>,
    ) -> Option<Buendel<F>> {
        Some(Buendel {
            name,
            art: Arc::clone(&self.art),
            glieder: self
                .glieder
                .iter()
                .map(|g| groesse(*g))
                .collect::<Option<_>>()?,
            teil,
            verbunden: self.verbunden,
            beschreibung: self.beschreibung.clone(),
            an: self.an.clone(),
        })
    }
}

/// Ein Knoten, wie ihn ein innerer Block "Flusssumme null" trägt: der Name, unter dem er
/// erscheint (der erste verbundene Anschluss, `f1.b`), und alle Anschlüsse darin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Knoten {
    /// Der Name des Knotens: der erste Anschluss.
    pub name: String,
    /// Alle Anschlüsse im Knoten; die des umgebenden Bausteins mit `true` (ihr Fluss zählt
    /// mit umgekehrtem Vorzeichen).
    pub teilnehmer: Vec<(String, bool)>,
}

impl Knoten {
    /// Mit einer Vorsilbe vor allen Namen (beim Einsetzen eines Teils).
    pub(crate) fn mit_vorsilbe(&self, vorsilbe: &str) -> Self {
        let pfad = |n: &str| format!("{vorsilbe}.{n}");
        Self {
            name: pfad(&self.name),
            teilnehmer: self.teilnehmer.iter().map(|(n, u)| (pfad(n), *u)).collect(),
        }
    }
}

impl fmt::Display for Knoten {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        schreibe!(f, "Knoten {}", "node {}", self.name)
    }
}

/// Union-Find über die Bündel einer Ebene.
pub(crate) struct Vereinigung(Vec<usize>);

impl Vereinigung {
    pub(crate) fn neu(anzahl: usize) -> Self {
        Self((0..anzahl).collect())
    }

    pub(crate) fn wurzel(&mut self, mut i: usize) -> usize {
        while let Some(&e) = self.0.get(i) {
            if e == i {
                break;
            }
            // Pfad halbieren.
            let gross = self.0.get(e).copied().unwrap_or(e);
            if let Some(platz) = self.0.get_mut(i) {
                *platz = gross;
            }
            i = e;
        }
        i
    }

    pub(crate) fn vereinige(&mut self, a: usize, b: usize) {
        let (a, b) = (self.wurzel(a), self.wurzel(b));
        if a != b {
            // Die kleinere Nummer bleibt Wurzel: der früher angelegte Anschluss.
            let (klein, gross) = if a < b { (a, b) } else { (b, a) };
            if let Some(platz) = self.0.get_mut(gross) {
                *platz = klein;
            }
        }
    }
}

/// Die Kennungen auf einer anderen Ebene für die Knoten-Blöcke eines Modells.
pub(crate) fn knoten_auf<E: Ebene, F: Ebene>(
    knoten: &std::collections::HashMap<BlockId<E>, Knoten>,
) -> std::collections::HashMap<BlockId<F>, Knoten> {
    knoten
        .iter()
        .filter_map(|(b, k)| Some((BlockId::<F>::aus_nummer(b.nummer())?, k.clone())))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::Vereinigung;

    #[test]
    fn vereinigung_haelt_kleinste_wurzel() {
        let mut v = Vereinigung::neu(5);
        v.vereinige(3, 4);
        v.vereinige(1, 4);
        assert_eq!(v.wurzel(4), 1);
        assert_eq!(v.wurzel(3), 1);
        assert_eq!(v.wurzel(0), 0);
        v.vereinige(0, 3);
        assert_eq!(v.wurzel(1), 0);
    }
}
