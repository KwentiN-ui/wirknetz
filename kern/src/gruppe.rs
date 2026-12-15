//! Blöcke mit mehreren Zeilen (`block Name:` mit eingerückten Folgezeilen).
//!
//! Der Kern senkt jede Zeile zu einem gewöhnlichen Block ab, genannt `Gruppe: Zeile`. Die
//! Gruppe selbst rechnet nichts; sie merkt sich nur, welche Blöcke zusammengehören, damit
//! Bild, Fragen und Meldungen sie als Einheit zeigen können.

use crate::id::{BlockId, Ebene, Modellebene};

/// Eine Zeile einer Gruppe: der Block, zu dem sie abgesenkt ist, und ihr Name, wenn sie
/// einen trägt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gruppenzeile<E: Ebene = Modellebene> {
    /// Der Block der Zeile; sein Name ist `Gruppe: Zeilenname` oder `Gruppe: Inhalt`.
    pub block: BlockId<E>,
    /// Der Zeilenname, wie er im Text steht; `None` für eine Zeile ohne Namen.
    pub name: Option<String>,
}

/// Ein Block mit mehreren Zeilen im gelesenen Modell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gruppe<E: Ebene = Modellebene> {
    pub(crate) name: String,
    pub(crate) zeilen: Vec<Gruppenzeile<E>>,
}

impl<E: Ebene> Gruppe<E> {
    /// Der Name der Gruppe, im Namensraum der Blöcke eindeutig.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Die Zeilen in der Reihenfolge des Texts.
    #[must_use]
    pub fn zeilen(&self) -> &[Gruppenzeile<E>] {
        &self.zeilen
    }

    /// Die Blöcke der Zeilen in der Reihenfolge des Texts.
    pub fn bloecke(&self) -> impl Iterator<Item = BlockId<E>> + '_ {
        self.zeilen.iter().map(|z| z.block)
    }

    /// Dieselbe Gruppe auf einer anderen Ebene; nur beim Ablegen einer Vorlage.
    pub(crate) fn auf<F: Ebene>(self) -> Gruppe<F> {
        Gruppe {
            name: self.name,
            zeilen: self
                .zeilen
                .into_iter()
                .map(|z| Gruppenzeile {
                    block: z.block.auf(),
                    name: z.name,
                })
                .collect(),
        }
    }
}
