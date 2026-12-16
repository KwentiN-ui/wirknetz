//! Zeigen, Ziehen und Zoomen im Ebenenbild und in der Skizze, als reine Rechnung in Rust.
//!
//! Zwei Räume mit eigenen Typen, damit sie sich nicht vermischen: der [`Schirmpunkt`] in
//! Pixeln relativ zur linken oberen Ecke der Zeichenfläche und der [`Lagepunkt`] in den
//! Koordinaten der Lage (wie `dienst` sie liefert). Die [`Kamera`] rechnet zwischen beiden.
//! Ein [`Ziehen`] unterscheidet Klick und Ziehen über eine Schwelle; [`treffer`] findet das
//! Element unter dem Zeiger, damit das Bild Ereignisse an EINER Fläche abnimmt (Kinder mit
//! `pointer-events: none`) und keine Browser-Messung braucht.
//!
//! Aus Dioxus-Ereignissen: [`schirmpunkt`] (Koordinaten relativ zum Element, an dem das
//! Ereignis hängt) und [`radschritte`].

use dioxus::html::geometry::WheelDelta;
use dioxus::html::point_interaction::InteractionElementOffset;
use protokoll::Kasten;

/// Ein Punkt auf der Zeichenfläche, in Pixeln ab ihrer linken oberen Ecke.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Schirmpunkt {
    /// Nach rechts.
    pub x: f64,
    /// Nach unten.
    pub y: f64,
}

/// Ein Punkt in der Lage (Koordinaten aus `dienst`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lagepunkt {
    /// Nach rechts.
    pub x: f64,
    /// Nach unten.
    pub y: f64,
}

/// Kleinster und größter Zoom.
pub const ZOOM_MIN: f64 = 0.05;
/// Größter Zoom.
pub const ZOOM_MAX: f64 = 8.0;
/// Ab so vielen Pixeln Weg ist ein Druck ein Ziehen statt eines Klicks.
pub const ZIEH_SCHWELLE: f64 = 4.0;

/// Wie weit eine Kamera zoomen darf (Pixel je Einheit der Lage).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zoombereich {
    /// Kleinster Zoom.
    pub min: f64,
    /// Größter Zoom.
    pub max: f64,
}

impl Zoombereich {
    /// Das Ebenenbild: Lage in Pixeln, [`ZOOM_MIN`]..=[`ZOOM_MAX`].
    pub const EBENE: Self = Self {
        min: ZOOM_MIN,
        max: ZOOM_MAX,
    };
    /// Eine Skizze: Lage in ihrer eigenen Einheit (mm, m …), daher fast frei.
    pub const SKIZZE: Self = Self {
        min: 1e-9,
        max: 1e12,
    };

    fn begrenzt(self, zoom: f64) -> f64 {
        if zoom.is_finite() && zoom > 0.0 {
            zoom.clamp(self.min, self.max)
        } else {
            1.0_f64.clamp(self.min, self.max)
        }
    }
}

/// Wie die Lage auf die Zeichenfläche fällt: `schirm = lage · zoom + versatz`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Kamera {
    /// Wo der Ursprung der Lage auf dem Schirm liegt.
    versatz: Schirmpunkt,
    /// Pixel je Einheit der Lage, im [`Zoombereich`].
    zoom: f64,
    /// Wie weit sie zoomen darf.
    bereich: Zoombereich,
    /// Wie viel stärker `y` als `x` gestreckt ist (1: gleicher Maßstab). Nur die Skizze mit
    /// zwei Achseneinheiten streckt `y` für sich.
    ystreck: f64,
}

impl Default for Kamera {
    fn default() -> Self {
        Self {
            versatz: Schirmpunkt { x: 0.0, y: 0.0 },
            zoom: 1.0,
            bereich: Zoombereich::EBENE,
            ystreck: 1.0,
        }
    }
}

impl Kamera {
    /// Die Kamera des Ebenenbilds mit `versatz` und `zoom` (im [`Zoombereich::EBENE`]).
    #[must_use]
    pub fn gesetzt(versatz: Schirmpunkt, zoom: f64) -> Self {
        Self {
            versatz,
            zoom: Zoombereich::EBENE.begrenzt(zoom),
            bereich: Zoombereich::EBENE,
            ystreck: 1.0,
        }
    }

    /// Der Zoom.
    #[must_use]
    pub const fn zoom(self) -> f64 {
        self.zoom
    }

    /// Die Streckung von `y` gegen `x` (1: gleicher Maßstab).
    #[must_use]
    pub const fn ystreck(self) -> f64 {
        self.ystreck
    }

    /// Der Versatz (für `transform` im SVG).
    #[must_use]
    pub const fn versatz(self) -> Schirmpunkt {
        self.versatz
    }

    /// Schirm → Lage.
    #[must_use]
    pub fn zur_lage(self, p: Schirmpunkt) -> Lagepunkt {
        Lagepunkt {
            x: (p.x - self.versatz.x) / self.zoom,
            y: (p.y - self.versatz.y) / (self.zoom * self.ystreck),
        }
    }

    /// Lage → Schirm.
    #[must_use]
    pub fn zum_schirm(self, p: Lagepunkt) -> Schirmpunkt {
        Schirmpunkt {
            x: p.x * self.zoom + self.versatz.x,
            y: p.y * self.zoom * self.ystreck + self.versatz.y,
        }
    }

    /// Um `dx`, `dy` Pixel geschwenkt.
    #[must_use]
    pub fn geschwenkt(self, dx: f64, dy: f64) -> Self {
        Self {
            versatz: Schirmpunkt {
                x: self.versatz.x + dx,
                y: self.versatz.y + dy,
            },
            ..self
        }
    }

    /// Um `faktor` gezoomt; der Punkt der Lage unter `stelle` bleibt unter `stelle`.
    #[must_use]
    pub fn gezoomt(self, stelle: Schirmpunkt, faktor: f64) -> Self {
        let fest = self.zur_lage(stelle);
        let zoom = self.bereich.begrenzt(self.zoom * faktor);
        Self {
            versatz: Schirmpunkt {
                x: stelle.x - fest.x * zoom,
                y: stelle.y - fest.y * zoom * self.ystreck,
            },
            zoom,
            ..self
        }
    }

    /// Nur `y` um `faktor` gestreckt (zwei Achseneinheiten); der Punkt der Lage unter
    /// `stelle` bleibt unter `stelle`.
    #[must_use]
    pub fn gestreckt(self, stelle: Schirmpunkt, faktor: f64) -> Self {
        let fest = self.zur_lage(stelle);
        let ystreck = (self.ystreck * faktor).clamp(1e-6, 1e6);
        Self {
            versatz: Schirmpunkt {
                x: self.versatz.x,
                y: stelle.y - fest.y * self.zoom * ystreck,
            },
            ystreck,
            ..self
        }
    }

    /// Wie [`Kamera::eingepasst_in`], aber jede Achse für sich: `x` bestimmt den Zoom, `y`
    /// die Streckung, sodass `kasten` in beide Richtungen die Fläche füllt (gezeichnete
    /// Kurven mit zwei Einheiten, deren Achsen nichts miteinander zu tun haben).
    #[must_use]
    pub fn eingepasst_je_achse(
        kasten: &Kasten,
        breite: f64,
        hoehe: f64,
        rand: f64,
        links: f64,
        bereich: Zoombereich,
    ) -> Self {
        // Links bleibt `links` mehr Platz (Maße an der y-Achse sind breit).
        let platz_x = (breite - 2.0 * rand - links).max(1.0);
        let platz_y = (hoehe - 2.0 * rand).max(1.0);
        let zoom = bereich.begrenzt(if kasten.breite > 0.0 {
            platz_x / kasten.breite
        } else {
            1.0
        });
        let ystreck = if kasten.hoehe > 0.0 {
            (platz_y / kasten.hoehe / zoom).clamp(1e-6, 1e6)
        } else {
            1.0
        };
        let zy = zoom * ystreck;
        Self {
            versatz: Schirmpunkt {
                x: rand + links + platz_x / 2.0 - (kasten.x + kasten.breite / 2.0) * zoom,
                y: hoehe / 2.0 - (kasten.y + kasten.hoehe / 2.0) * zy,
            },
            zoom,
            bereich,
            ystreck,
        }
    }

    /// Passt `kasten` (Lage) mit `rand` Pixeln Rand in eine Fläche von `breite` × `hoehe`
    /// Pixeln ein, mittig. Höchstens Zoom 1, damit Kleines nicht riesig wird.
    #[must_use]
    pub fn eingepasst(kasten: &Kasten, breite: f64, hoehe: f64, rand: f64) -> Self {
        Self::eingepasst_in(kasten, breite, hoehe, rand, Zoombereich::EBENE, 1.0)
    }

    /// Wie [`Kamera::eingepasst`], aber im Zoombereich `bereich` und höchstens mit Zoom
    /// `hoechstens` (die Skizze: so groß, wie es passt).
    #[must_use]
    pub fn eingepasst_in(
        kasten: &Kasten,
        breite: f64,
        hoehe: f64,
        rand: f64,
        bereich: Zoombereich,
        hoechstens: f64,
    ) -> Self {
        let platz_x = (breite - 2.0 * rand).max(1.0);
        let platz_y = (hoehe - 2.0 * rand).max(1.0);
        let zoom = if kasten.breite > 0.0 && kasten.hoehe > 0.0 {
            (platz_x / kasten.breite).min(platz_y / kasten.hoehe)
        } else if kasten.breite > 0.0 {
            platz_x / kasten.breite
        } else if kasten.hoehe > 0.0 {
            platz_y / kasten.hoehe
        } else {
            1.0
        };
        let zoom = bereich.begrenzt(zoom.min(hoechstens));
        Self {
            versatz: Schirmpunkt {
                x: breite / 2.0 - (kasten.x + kasten.breite / 2.0) * zoom,
                y: hoehe / 2.0 - (kasten.y + kasten.hoehe / 2.0) * zoom,
            },
            zoom,
            bereich,
            ystreck: 1.0,
        }
    }
}

impl Kamera {
    /// Mit `kasten` (Lage) in der Mitte einer Fläche von `breite` × `hoehe` Pixeln; der Zoom
    /// bleibt, ist aber mindestens `mindestens` (damit ein gesuchtes Element lesbar ist).
    #[must_use]
    pub fn mittig_auf(self, kasten: &Kasten, breite: f64, hoehe: f64, mindestens: f64) -> Self {
        let zoom = self.bereich.begrenzt(self.zoom.max(mindestens));
        let zy = zoom * self.ystreck;
        Self {
            versatz: Schirmpunkt {
                x: breite / 2.0 - (kasten.x + kasten.breite / 2.0) * zoom,
                y: hoehe / 2.0 - (kasten.y + kasten.hoehe / 2.0) * zy,
            },
            zoom,
            ..self
        }
    }
}

/// Zoomfaktor für `schritte` Raddrehung (positiv = vom Nutzer weg = hinein).
#[must_use]
pub fn radfaktor(schritte: f64) -> f64 {
    1.15_f64.powf(schritte)
}

/// Ein laufender Druck mit der Maus: vom Drücken bis zum Loslassen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ziehen {
    /// Wo gedrückt wurde.
    pub ab: Schirmpunkt,
    /// Wo der Zeiger jetzt ist.
    pub bis: Schirmpunkt,
    /// Ob die Schwelle schon einmal überschritten war (dann bleibt es ein Ziehen, auch
    /// wenn der Zeiger zurückkehrt).
    gezogen: bool,
}

impl Ziehen {
    /// Beginnt beim Drücken.
    #[must_use]
    pub const fn ab(p: Schirmpunkt) -> Self {
        Self {
            ab: p,
            bis: p,
            gezogen: false,
        }
    }

    /// Der Zeiger hat sich nach `p` bewegt.
    #[must_use]
    pub fn nach(self, p: Schirmpunkt) -> Self {
        let weit = (p.x - self.ab.x).hypot(p.y - self.ab.y) >= ZIEH_SCHWELLE;
        Self {
            bis: p,
            gezogen: self.gezogen || weit,
            ..self
        }
    }

    /// Ob es ein Ziehen ist (sonst beim Loslassen ein Klick).
    #[must_use]
    pub const fn ist_gezogen(self) -> bool {
        self.gezogen
    }

    /// Der Weg in der Lage (zum Verschieben von Elementen).
    #[must_use]
    pub fn weg_in_lage(self, kamera: Kamera) -> (f64, f64) {
        (
            (self.bis.x - self.ab.x) / kamera.zoom(),
            (self.bis.y - self.ab.y) / kamera.zoom(),
        )
    }

    /// Der aufgezogene Rahmen in der Lage, mit positiver Breite und Höhe.
    #[must_use]
    pub fn rahmen(self, kamera: Kamera) -> Kasten {
        let a = kamera.zur_lage(self.ab);
        let b = kamera.zur_lage(self.bis);
        Kasten {
            x: a.x.min(b.x),
            y: a.y.min(b.y),
            breite: (a.x - b.x).abs(),
            hoehe: (a.y - b.y).abs(),
        }
    }
}

/// Ob `p` in `k` liegt (Ränder eingeschlossen).
#[must_use]
pub fn liegt_in(p: Lagepunkt, k: &Kasten) -> bool {
    p.x >= k.x && p.x <= k.x + k.breite && p.y >= k.y && p.y <= k.y + k.hoehe
}

/// Ob `innen` ganz in `aussen` liegt (für die Rahmenauswahl).
#[must_use]
pub fn umfasst(aussen: &Kasten, innen: &Kasten) -> bool {
    innen.x >= aussen.x
        && innen.y >= aussen.y
        && innen.x + innen.breite <= aussen.x + aussen.breite
        && innen.y + innen.hoehe <= aussen.y + aussen.hoehe
}

/// Das oberste Element unter `p`: Die Elemente stehen in Zeichenreihenfolge, das letzte
/// liegt vorn und gewinnt.
pub fn treffer<'a, T>(
    elemente: impl DoubleEndedIterator<Item = (&'a T, &'a Kasten)>,
    p: Lagepunkt,
) -> Option<&'a T>
where
    T: 'a,
{
    elemente.rev().find(|(_, k)| liegt_in(p, k)).map(|(t, _)| t)
}

/// Der Punkt eines Maus- oder Zeigerereignisses relativ zum Element, an dem der Handler
/// hängt (die Zeichenfläche).
pub fn schirmpunkt(e: &impl InteractionElementOffset) -> Schirmpunkt {
    let p = e.element_coordinates();
    Schirmpunkt { x: p.x, y: p.y }
}

/// Raddrehung als Schritte (eine Rastung ≈ 1; positiv = hinein, wie das Rad nach vorn).
#[must_use]
pub fn radschritte(d: WheelDelta) -> f64 {
    let y = match d {
        WheelDelta::Pixels(v) => v.y / 100.0,
        WheelDelta::Lines(v) => v.y / 3.0,
        WheelDelta::Pages(v) => v.y * 4.0,
    };
    -y
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nah(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn schirm_und_lage_hin_und_zurueck() {
        let k = Kamera::default()
            .geschwenkt(30.0, -10.0)
            .gezoomt(Schirmpunkt { x: 100.0, y: 50.0 }, 2.5);
        let p = Lagepunkt { x: 12.5, y: -7.0 };
        let q = k.zur_lage(k.zum_schirm(p));
        assert!(nah(p.x, q.x) && nah(p.y, q.y));
    }

    #[test]
    fn zoomen_haelt_den_punkt_unter_dem_zeiger() {
        let k = Kamera::default().geschwenkt(40.0, 20.0);
        let stelle = Schirmpunkt { x: 200.0, y: 120.0 };
        let vorher = k.zur_lage(stelle);
        let z = k.gezoomt(stelle, radfaktor(3.0));
        let nachher = z.zur_lage(stelle);
        assert!(nah(vorher.x, nachher.x) && nah(vorher.y, nachher.y));
        assert!(z.zoom() > k.zoom());
        // Begrenzt, auch bei unsinnigen Faktoren.
        assert!(nah(k.gezoomt(stelle, 1e9).zoom(), ZOOM_MAX));
        assert!(nah(k.gezoomt(stelle, f64::NAN).zoom(), 1.0));
    }

    #[test]
    fn jede_achse_fuellt_die_flaeche_und_y_laesst_sich_strecken() {
        // Zwei Einheiten: x läuft 0 bis 4 (Sekunden), y 0 bis 6000 (Newton je Meter).
        let kasten = Kasten {
            x: 0.0,
            y: -6000.0,
            breite: 4.0,
            hoehe: 6000.0,
        };
        let k = Kamera::eingepasst_je_achse(&kasten, 1000.0, 600.0, 20.0, 0.0, Zoombereich::SKIZZE);
        let links = k.zum_schirm(Lagepunkt { x: 0.0, y: 0.0 });
        let rechts = k.zum_schirm(Lagepunkt { x: 4.0, y: -6000.0 });
        assert!(nah(links.x, 20.0) && nah(rechts.x, 980.0));
        assert!(nah(links.y, 580.0) && nah(rechts.y, 20.0));
        // Hin und zurück.
        let p = k.zur_lage(k.zum_schirm(Lagepunkt { x: 1.5, y: -2500.0 }));
        assert!(nah(p.x, 1.5) && nah(p.y, -2500.0));
        // Nur y strecken: Der Punkt unter dem Zeiger bleibt, x ändert sich nicht.
        let stelle = Schirmpunkt { x: 300.0, y: 200.0 };
        let fest = k.zur_lage(stelle);
        let g = k.gestreckt(stelle, 2.0);
        assert!(nah(g.ystreck(), 2.0 * k.ystreck()) && nah(g.zoom(), k.zoom()));
        let danach = g.zum_schirm(fest);
        assert!(nah(danach.x, stelle.x) && nah(danach.y, stelle.y));
        // Zoomen lässt das Seitenverhältnis stehen.
        let z = k.gezoomt(stelle, 1.5);
        assert!(nah(z.ystreck(), k.ystreck()));
        let danach = z.zum_schirm(fest);
        assert!(nah(danach.x, stelle.x) && nah(danach.y, stelle.y));
    }

    #[test]
    fn einpassen_mittig_und_hoechstens_eins() {
        let kasten = Kasten {
            x: 100.0,
            y: 100.0,
            breite: 2000.0,
            hoehe: 500.0,
        };
        let k = Kamera::eingepasst(&kasten, 1000.0, 600.0, 20.0);
        assert!(nah(k.zoom(), 960.0 / 2000.0));
        let mitte = k.zum_schirm(Lagepunkt {
            x: 1100.0,
            y: 350.0,
        });
        assert!(nah(mitte.x, 500.0) && nah(mitte.y, 300.0));
        let klein = Kasten {
            breite: 10.0,
            hoehe: 10.0,
            ..kasten
        };
        assert!(nah(
            Kamera::eingepasst(&klein, 1000.0, 600.0, 20.0).zoom(),
            1.0
        ));
    }

    #[test]
    fn klick_bleibt_klick_unter_der_schwelle() {
        let z = Ziehen::ab(Schirmpunkt { x: 10.0, y: 10.0 }).nach(Schirmpunkt { x: 12.0, y: 11.0 });
        assert!(!z.ist_gezogen());
        let z = z
            .nach(Schirmpunkt { x: 30.0, y: 10.0 })
            .nach(Schirmpunkt { x: 10.0, y: 10.0 });
        assert!(z.ist_gezogen(), "einmal gezogen bleibt gezogen");
    }

    #[test]
    fn rahmen_und_weg_in_lage() {
        let k = Kamera::default().gezoomt(Schirmpunkt { x: 0.0, y: 0.0 }, 2.0);
        let z =
            Ziehen::ab(Schirmpunkt { x: 100.0, y: 80.0 }).nach(Schirmpunkt { x: 20.0, y: 120.0 });
        let r = z.rahmen(k);
        assert!(nah(r.x, 10.0) && nah(r.y, 40.0) && nah(r.breite, 40.0) && nah(r.hoehe, 20.0));
        let (dx, dy) = z.weg_in_lage(k);
        assert!(nah(dx, -40.0) && nah(dy, 20.0));
    }

    #[test]
    fn vorn_liegendes_element_gewinnt() {
        let unten = Kasten {
            x: 0.0,
            y: 0.0,
            breite: 100.0,
            hoehe: 100.0,
        };
        let oben = Kasten {
            x: 50.0,
            y: 50.0,
            breite: 100.0,
            hoehe: 100.0,
        };
        let elemente = [("unten", unten), ("oben", oben)];
        let it = || elemente.iter().map(|(n, k)| (n, k));
        assert_eq!(treffer(it(), Lagepunkt { x: 60.0, y: 60.0 }), Some(&"oben"));
        assert_eq!(
            treffer(it(), Lagepunkt { x: 10.0, y: 10.0 }),
            Some(&"unten")
        );
        assert_eq!(treffer(it(), Lagepunkt { x: 500.0, y: 10.0 }), None);
        assert!(umfasst(
            &Kasten {
                x: -1.0,
                y: -1.0,
                breite: 200.0,
                hoehe: 200.0
            },
            &oben
        ));
        assert!(!umfasst(&unten, &oben));
    }
}
