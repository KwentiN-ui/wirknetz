//! Prüfung der Dimensionen in Formeln und Umrechnung der Formeln in SI. Die Einheiten
//! selbst (lesen, Dimension, Umrechnung) liegen in der Kiste `wirknetz-einheit`, damit die
//! Oberfläche sie ohne den Rechenkern nutzen kann.

use std::fmt;

pub use wirknetz_einheit::{Bruch, Dimension, Einheit, EinheitFehler, Umrechnung, lies};

use crate::ausdruck::{Ausdruck, Feldknoten, Funktion, umgerechnet};
use crate::id::{Ebene, GroesseId};

const LAENGSTER_AUSSCHNITT: usize = 60;

/// Dimension eines Teilausdrucks beim Prüfen: fest oder frei. Frei ist die Zahl `0` und
/// eine schon in eine Einheit gesetzte Zahl: Sie passt zu jeder Dimension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dim {
    Fest(Dimension),
    Frei,
}

/// Was in einer Formel nicht zusammenpasst. Die Ausdrücke stehen als Text darin, wie im
/// Modell geschrieben und gekürzt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unstimmigkeit {
    /// Zwei Seiten, zwei Summanden oder die Arme von `min`/`max` haben verschiedene
    /// Dimensionen.
    Ungleich {
        /// Was verglichen wird: `Seiten` oder `Summanden`.
        was: Paarart,
        /// Linker Ausdruck.
        links: String,
        /// Seine Dimension.
        links_dim: Dimension,
        /// Rechter Ausdruck.
        rechts: String,
        /// Seine Dimension.
        rechts_dim: Dimension,
    },
    /// Eine Funktion wie `sin`, `exp`, `ln` bekommt ein Argument mit Dimension.
    Argument {
        /// Name der Funktion.
        funktion: &'static str,
        /// Das Argument.
        argument: String,
        /// Seine Dimension.
        dim: Dimension,
    },
    /// Ein Exponent hat eine Dimension.
    ExponentMitDimension {
        /// Der Exponent.
        exponent: String,
        /// Seine Dimension.
        dim: Dimension,
    },
    /// Eine Basis mit Dimension hat einen Exponenten, der keine feste Zahl ist, oder einen,
    /// der kein Bruch mit kleinem Nenner ist.
    ExponentNichtFest {
        /// Die Basis.
        basis: String,
        /// Ihre Dimension.
        dim: Dimension,
        /// Der Exponent.
        exponent: String,
    },
    /// Die Exponenten der Dimension laufen über.
    ZuGross,
}

/// Was in [`Unstimmigkeit::Ungleich`] verglichen wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paarart {
    /// Die beiden Seiten einer Gleichung, Ungleichung oder eines Vergleichs.
    Seiten,
    /// Zwei Summanden.
    Summanden,
    /// Die Arme von `min` oder `max`.
    Arme,
}

impl fmt::Display for Unstimmigkeit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ungleich {
                was,
                links,
                links_dim,
                rechts,
                rechts_dim,
            } => {
                let (wort, hinten) = match was {
                    Paarart::Seiten => (
                        t!("Die Seiten", "The sides"),
                        t!("auf der rechten Seite", "on the right side"),
                    ),
                    Paarart::Summanden => (
                        t!("Die Summanden", "The summands"),
                        t!("am rechten Summanden", "on the right summand"),
                    ),
                    Paarart::Arme => (
                        t!("Die Arme von min/max", "The arms of min/max"),
                        t!("am rechten Arm", "on the right arm"),
                    ),
                };
                schreibe!(
                    f,
                    "{wort} haben verschiedene Dimensionen: {links} hat {links_dim}, {rechts} hat {rechts_dim}",
                    "{wort} have different dimensions: {links} has {links_dim}, {rechts} has {rechts_dim}"
                )?;
                if let Some(fehlt) = links_dim.durch(rechts_dim) {
                    schreibe!(
                        f,
                        ". Ist es eine Näherungsformel, macht sie ein Beiwert mit Einheit {fehlt} {hinten} stimmig; eine Konstante schreibt sich mit Einheit, z. B. 9.81[m/s^2]",
                        ". If it is an approximation formula, a coefficient with unit {fehlt} {hinten} makes it consistent; a constant is written with a unit, e.g. 9.81[m/s^2]"
                    )?;
                }
                Ok(())
            }
            Self::Argument {
                funktion,
                argument,
                dim,
            } => schreibe!(
                f,
                "{funktion}({argument}): das Argument hat {dim}, braucht aber keine Dimension (Einheit 1, rad oder °)",
                "{funktion}({argument}): the argument has {dim} but needs no dimension (unit 1, rad or °)"
            ),
            Self::ExponentMitDimension { exponent, dim } => schreibe!(
                f,
                "der Exponent {exponent} hat {dim}, braucht aber keine Dimension",
                "the exponent {exponent} has {dim} but needs no dimension"
            ),
            Self::ExponentNichtFest {
                basis,
                dim,
                exponent,
            } => schreibe!(
                f,
                "{basis} hat {dim}; ihr Exponent {exponent} muss dann eine feste Zahl sein (z. B. 2, 0.5 oder 1/3)",
                "{basis} has {dim}; its exponent {exponent} must then be a fixed number (e.g. 2, 0.5 or 1/3)"
            ),
            Self::ZuGross => schreibe!(
                f,
                "die Dimension der Formel ist zu verwickelt",
                "the dimension of the formula is too convoluted"
            ),
        }
    }
}

/// Prüft Formeln gegen die Einheiten ihrer Größen.
pub(crate) struct Pruefer<'a, E: Ebene> {
    /// Einheit einer Größe; `None` für eine Größe ohne lesbare Einheit, deren Dimension
    /// dann nicht geprüft wird.
    pub(crate) einheit: &'a dyn Fn(GroesseId<E>) -> Option<Einheit>,
    /// Name einer Größe für Meldungen.
    pub(crate) name: &'a dyn Fn(GroesseId<E>) -> Option<&'a str>,
    /// Zu einem Verlauf oder einer Laufgröße die Größe der Laufgröße (`x`).
    pub(crate) lauf: &'a dyn Fn(GroesseId<E>) -> Option<GroesseId<E>>,
}

/// Steht da eine Größe allein?
fn allein_groesse<E: Ebene>(a: &Ausdruck<E>) -> Option<GroesseId<E>> {
    match a {
        Ausdruck::Groesse(g) => Some(*g),
        _ => None,
    }
}

/// Steht da eine Zahl allein (auch mit Minus)?
fn allein_zahl<E: Ebene>(a: &Ausdruck<E>) -> bool {
    match a {
        Ausdruck::Zahl(_) => true,
        Ausdruck::Neg(innen) => matches!(**innen, Ausdruck::Zahl(_)),
        _ => false,
    }
}

impl<E: Ebene> Pruefer<'_, E> {
    fn text(&self, a: &Ausdruck<E>) -> String {
        let name = |g| (self.name)(g);
        let voll = a.schreibe(&name).to_string();
        if voll.chars().count() <= LAENGSTER_AUSSCHNITT {
            voll
        } else {
            let mut kurz: String = voll.chars().take(LAENGSTER_AUSSCHNITT - 1).collect();
            kurz.push('…');
            kurz
        }
    }

    /// Prüft `links ~ rechts` (Gleichung, Ungleichung, Vergleich) und setzt eine Zahl, die
    /// allein einer Größe allein gegenübersteht, in deren Einheit.
    ///
    /// # Errors
    /// [`Unstimmigkeit`] mit dem ersten Teil, der nicht passt.
    pub(crate) fn beziehung(
        &self,
        links: &mut Ausdruck<E>,
        rechts: &mut Ausdruck<E>,
    ) -> Result<(), Unstimmigkeit> {
        let setze = |zahl: &mut Ausdruck<E>, g: GroesseId<E>| {
            if let Some(e) = (self.einheit)(g) {
                let alt = std::mem::replace(zahl, Ausdruck::Zahl(0.0));
                *zahl = umgerechnet(alt, e.faktor(), e.versatz());
            }
        };
        if let Some(g) = allein_groesse(links)
            && allein_zahl(rechts)
        {
            setze(rechts, g);
            return Ok(());
        }
        if let Some(g) = allein_groesse(rechts)
            && allein_zahl(links)
        {
            setze(links, g);
            return Ok(());
        }
        let l = self.dim(links)?;
        let r = self.dim(rechts)?;
        self.vereint(Paarart::Seiten, (links, l), (rechts, r))
            .map(|_| ())
    }

    fn vereint(
        &self,
        was: Paarart,
        (a, da): (&Ausdruck<E>, Dim),
        (b, db): (&Ausdruck<E>, Dim),
    ) -> Result<Dim, Unstimmigkeit> {
        match (da, db) {
            (Dim::Frei, d) | (d, Dim::Frei) => Ok(d),
            (Dim::Fest(x), Dim::Fest(y)) if x == y => Ok(da),
            (Dim::Fest(x), Dim::Fest(y)) => Err(Unstimmigkeit::Ungleich {
                was,
                links: self.text(a),
                links_dim: x,
                rechts: self.text(b),
                rechts_dim: y,
            }),
        }
    }

    /// Dimension eines Ausdrucks; `None`, wenn sie frei ist (die Zahl `0`).
    ///
    /// # Errors
    /// [`Unstimmigkeit`] mit dem ersten Teil, der nicht passt.
    pub(crate) fn dimension(&self, a: &Ausdruck<E>) -> Result<Option<Dimension>, Unstimmigkeit> {
        Ok(match self.dim(a)? {
            Dim::Fest(d) => Some(d),
            Dim::Frei => None,
        })
    }

    fn dim(&self, ausdruck: &Ausdruck<E>) -> Result<Dim, Unstimmigkeit> {
        let eins = Dim::Fest(Dimension::EINS);
        Ok(match ausdruck {
            Ausdruck::Zahl(x) if *x == 0.0 => Dim::Frei,
            Ausdruck::Zahl(_) | Ausdruck::Pi => eins,
            Ausdruck::ZahlMitEinheit { einheit, .. } => {
                lies(einheit).map_or(Dim::Frei, |e| Dim::Fest(e.dimension()))
            }
            Ausdruck::Groesse(g) => {
                (self.einheit)(*g).map_or(Dim::Frei, |e| Dim::Fest(e.dimension()))
            }
            Ausdruck::Umgerechnet { innen, .. } => match **innen {
                Ausdruck::Zahl(_) => Dim::Frei,
                _ => self.dim(innen)?,
            },
            Ausdruck::Neg(x) => self.dim(x)?,
            Ausdruck::Add(x, y) | Ausdruck::Sub(x, y) => {
                self.vereint(Paarart::Summanden, (x, self.dim(x)?), (y, self.dim(y)?))?
            }
            Ausdruck::Extrem(_, x, y) => {
                self.vereint(Paarart::Arme, (x, self.dim(x)?), (y, self.dim(y)?))?
            }
            Ausdruck::Zweig {
                links,
                rechts,
                dann,
                sonst,
            } => {
                self.vereint(
                    Paarart::Seiten,
                    (links, self.dim(links)?),
                    (rechts, self.dim(rechts)?),
                )?;
                self.vereint(
                    Paarart::Arme,
                    (dann, self.dim(dann)?),
                    (sonst, self.dim(sonst)?),
                )?
            }
            Ausdruck::Mul(x, y) => match (self.dim(x)?, self.dim(y)?) {
                (Dim::Frei, _) | (_, Dim::Frei) => Dim::Frei,
                (Dim::Fest(p), Dim::Fest(q)) => Dim::Fest(p.mal(&q).ok_or(Unstimmigkeit::ZuGross)?),
            },
            Ausdruck::Div(x, y) => match (self.dim(x)?, self.dim(y)?) {
                (Dim::Frei, _) => Dim::Frei,
                (d, Dim::Frei) => d,
                (Dim::Fest(p), Dim::Fest(q)) => {
                    Dim::Fest(p.durch(&q).ok_or(Unstimmigkeit::ZuGross)?)
                }
            },
            Ausdruck::Pot(x, y) => {
                if let Dim::Fest(d) = self.dim(y)?
                    && !d.ist_eins()
                {
                    return Err(Unstimmigkeit::ExponentMitDimension {
                        exponent: self.text(y),
                        dim: d,
                    });
                }
                match self.dim(x)? {
                    Dim::Frei => Dim::Frei,
                    Dim::Fest(d) if d.ist_eins() => eins,
                    Dim::Fest(d) => {
                        let fest = y.wert(&|_| None).and_then(Bruch::aus_zahl);
                        let Some(exponent) = fest else {
                            return Err(Unstimmigkeit::ExponentNichtFest {
                                basis: self.text(x),
                                dim: d,
                                exponent: self.text(y),
                            });
                        };
                        Dim::Fest(d.hoch(exponent).ok_or(Unstimmigkeit::ZuGross)?)
                    }
                }
            }
            Ausdruck::Feld(k) => self.feld_dim(k)?,
            Ausdruck::Fkt(f, x) => match (f, self.dim(x)?) {
                (_, Dim::Frei) => Dim::Frei,
                (Funktion::Abs, d) => d,
                (Funktion::Sqrt, Dim::Fest(d)) => Dim::Fest(
                    d.hoch(Bruch::neu(1, 2).ok_or(Unstimmigkeit::ZuGross)?)
                        .ok_or(Unstimmigkeit::ZuGross)?,
                ),
                (_, Dim::Fest(d)) if d.ist_eins() => eins,
                (funktion, Dim::Fest(d)) => {
                    return Err(Unstimmigkeit::Argument {
                        funktion: funktion.name(),
                        argument: self.text(x),
                        dim: d,
                    });
                }
            },
        })
    }
}

impl<E: Ebene> Pruefer<'_, E> {
    /// Dimension der Laufgröße eines Verlaufs; `Frei`, wenn keine bekannt ist.
    fn lauf_dim(&self, verlauf: &Ausdruck<E>) -> (Option<GroesseId<E>>, Dim) {
        let x = verlauf.groessen().into_iter().find_map(|g| (self.lauf)(g));
        let dim = x
            .and_then(|x| (self.einheit)(x))
            .map_or(Dim::Frei, |e| Dim::Fest(e.dimension()));
        (x, dim)
    }

    /// Prüft, dass eine Stelle oder Grenze die Dimension der Laufgröße hat.
    fn stelle(
        &self,
        x: Option<GroesseId<E>>,
        dim_x: Dim,
        stelle: &Ausdruck<E>,
    ) -> Result<(), Unstimmigkeit> {
        let Some(x) = x else {
            return Ok(());
        };
        let lauf = Ausdruck::Groesse(x);
        self.vereint(Paarart::Seiten, (&lauf, dim_x), (stelle, self.dim(stelle)?))
            .map(|_| ())
    }

    fn mal(a: Dim, b: Dim) -> Result<Dim, Unstimmigkeit> {
        Ok(match (a, b) {
            (Dim::Frei, _) | (_, Dim::Frei) => Dim::Frei,
            (Dim::Fest(p), Dim::Fest(q)) => Dim::Fest(p.mal(&q).ok_or(Unstimmigkeit::ZuGross)?),
        })
    }

    fn feld_dim(&self, k: &Feldknoten<E>) -> Result<Dim, Unstimmigkeit> {
        Ok(match k {
            Feldknoten::Ableitung { feld, ordnung, .. } => {
                let verlauf = Ausdruck::Groesse(*feld);
                let (_, dim_x) = self.lauf_dim(&verlauf);
                match (self.dim(&verlauf)?, dim_x) {
                    (Dim::Frei, _) | (_, Dim::Frei) => Dim::Frei,
                    (Dim::Fest(w), Dim::Fest(x)) => {
                        let n = Bruch::neu(i64::from(ordnung.get()), 1)
                            .ok_or(Unstimmigkeit::ZuGross)?;
                        let nenner = x.hoch(n).ok_or(Unstimmigkeit::ZuGross)?;
                        Dim::Fest(w.durch(&nenner).ok_or(Unstimmigkeit::ZuGross)?)
                    }
                }
            }
            Feldknoten::Stelle { verlauf, an } => {
                let (x, dim_x) = self.lauf_dim(verlauf);
                self.stelle(x, dim_x, an)?;
                self.dim(verlauf)?
            }
            Feldknoten::Kennwert { art, verlauf } => {
                let d = self.dim(verlauf)?;
                if art.ist_ort() {
                    self.lauf_dim(verlauf).1
                } else {
                    d
                }
            }
            Feldknoten::Integral { verlauf, grenzen } => {
                let (x, dim_x) = self.lauf_dim(verlauf);
                if let Some((a, b)) = grenzen {
                    self.stelle(x, dim_x, a)?;
                    self.stelle(x, dim_x, b)?;
                }
                Self::mal(self.dim(verlauf)?, dim_x)?
            }
            Feldknoten::Erste { links, rechts, .. } => {
                self.vereint(
                    Paarart::Seiten,
                    (links, self.dim(links)?),
                    (rechts, self.dim(rechts)?),
                )?;
                let beide = Ausdruck::Add(Box::new(links.clone()), Box::new(rechts.clone()));
                self.lauf_dim(&beide).1
            }
            Feldknoten::Sprung { feld, an } => {
                let verlauf = Ausdruck::Groesse(*feld);
                let (x, dim_x) = self.lauf_dim(&verlauf);
                self.stelle(x, dim_x, an)?;
                self.dim(&verlauf)?
            }
            // Wird vor der Prüfung in eine innere Größe abgesenkt.
            Feldknoten::Abtastung { .. } => Dim::Frei,
        })
    }
}

/// Setzt jede Größe in `a` in SI um: `einheit` gibt ihre Einheit. Schon umgerechnete
/// Größen bekommen die Umrechnung ihrer jetzigen Einheit (nach dem Gleichsetzen in einem
/// Teil die von außen); eine in eine Einheit gesetzte Zahl bleibt, wie sie ist.
pub(crate) fn in_si<E: Ebene>(
    a: &mut Ausdruck<E>,
    einheit: &dyn Fn(GroesseId<E>) -> Option<Einheit>,
    lauf: &dyn Fn(GroesseId<E>) -> Option<GroesseId<E>>,
) {
    // `der(w, n)` in SI: Faktor von `w` durch Faktor der Laufgröße hoch `n` (ohne Versatz,
    // eine Ableitung ist eine Differenz).
    let ableitung = match a {
        Ausdruck::Feld(k) => match &**k {
            Feldknoten::Ableitung {
                feld,
                ordnung,
                nach,
            } => Some((*feld, *ordnung, *nach)),
            _ => None,
        },
        Ausdruck::Umgerechnet { innen, .. } => match &**innen {
            Ausdruck::Feld(k) => match &**k {
                Feldknoten::Ableitung {
                    feld,
                    ordnung,
                    nach,
                } => Some((*feld, *ordnung, *nach)),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    };
    if let Some((feld, ordnung, nach)) = ableitung {
        let fw = einheit(feld).unwrap_or(Einheit::EINS).faktor();
        let fx = lauf(feld)
            .and_then(einheit)
            .unwrap_or(Einheit::EINS)
            .faktor();
        let knoten = Ausdruck::Feld(Box::new(Feldknoten::Ableitung {
            feld,
            ordnung,
            nach,
        }));
        *a = umgerechnet(knoten, fw / fx.powi(i32::from(ordnung.get())), 0.0);
        return;
    }
    let groesse = match a {
        Ausdruck::Groesse(g) => Some(*g),
        Ausdruck::Umgerechnet { innen, .. } => match **innen {
            Ausdruck::Groesse(g) => Some(g),
            _ => None,
        },
        _ => None,
    };
    if let Some(g) = groesse {
        let e = einheit(g).unwrap_or(Einheit::EINS);
        *a = umgerechnet(Ausdruck::Groesse(g), e.faktor(), e.versatz());
        return;
    }
    match a {
        Ausdruck::Zahl(_)
        | Ausdruck::ZahlMitEinheit { .. }
        | Ausdruck::Pi
        | Ausdruck::Groesse(_) => {}
        Ausdruck::Umgerechnet { innen: x, .. } | Ausdruck::Neg(x) | Ausdruck::Fkt(_, x) => {
            in_si(x, einheit, lauf);
        }
        Ausdruck::Feld(k) => {
            for t in k.teile_mut() {
                in_si(t, einheit, lauf);
            }
        }
        Ausdruck::Add(x, y)
        | Ausdruck::Sub(x, y)
        | Ausdruck::Mul(x, y)
        | Ausdruck::Div(x, y)
        | Ausdruck::Pot(x, y)
        | Ausdruck::Extrem(_, x, y) => {
            in_si(x, einheit, lauf);
            in_si(y, einheit, lauf);
        }
        Ausdruck::Zweig {
            links,
            rechts,
            dann,
            sonst,
        } => {
            for t in [links, rechts, dann, sonst] {
                in_si(t, einheit, lauf);
            }
        }
    }
}
