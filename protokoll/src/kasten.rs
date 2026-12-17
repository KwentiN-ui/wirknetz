//! Bänder über einem Kasten bekannter Größen (Kern M26): Unschärfe der Antwort (Scheibe 6,
//! Teil B) und Frage über einen Bereich (Teil C). Ein Kasten ist je Größe eine Spanne
//! von..bis; der Kern sucht je gesuchter Größe und Nachweis den kleinsten und größten Wert
//! darüber und nennt, wo er liegt und wie sicher er gefunden ist.

use serde::{Deserialize, Serialize};

use crate::{Blockkennung, GroesseName, Rechenstand, Verzeichnis};

/// Eine Stelle im Kasten.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Kastenstelle {
    /// Der Wert jeder Größe des Kastens. Eine Größe, die auf das Ziel nicht wirkt, steht
    /// mit ihrem Wert am Arbeitspunkt.
    pub werte: Vec<(GroesseName, f64)>,
    /// Die Größen, die auf das Ziel wirken: nur sie gehören in einen Satz wie "kippt, wenn
    /// Reibwert bei 0,2 liegt".
    pub wirkende: Vec<GroesseName>,
    /// Katalogspalten, deren Wert an der Stelle vom Wert der gewählten Zeile abweicht: Die
    /// Stelle lässt sich nicht als gewöhnliche Frage stellen (kein Sprung dorthin).
    #[serde(default)]
    pub katalogwerte: Vec<GroesseName>,
}

impl Kastenstelle {
    /// Ob die Stelle als gewöhnliche Frage gestellt werden kann: keine wirkende Größe ist
    /// ein abweichender Katalogwert.
    #[must_use]
    pub fn anspringbar(&self) -> bool {
        !self.wirkende.iter().any(|g| self.katalogwerte.contains(g))
    }
}

/// Wie ein Ende des Bands gefunden ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kastenguete {
    /// Alle Ecken gerechnet, das Ende liegt an einer davon: sicher.
    AlleEcken,
    /// Aus der Suche im Inneren: Ein Wert weiter draußen ist nicht ausgeschlossen.
    Gesucht {
        /// Rasterpunkte der Suche.
        starts: usize,
    },
}

/// Ein Ende des Bands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Kastenextrem {
    /// Wert des Ziels.
    pub wert: f64,
    /// Wo er liegt.
    pub stelle: Kastenstelle,
    /// Wie er gefunden ist.
    pub guete: Kastenguete,
}

/// Was die Werte eines Bands bedeuten.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Zielmass {
    /// Wert der gesuchten Größe.
    Wert,
    /// Auslastung `links / rechts`: größer ist schlechter, über 1 verletzt.
    Auslastung,
    /// Abstand `rechts - links`: kleiner ist schlechter, unter 0 verletzt.
    Abstand,
}

/// Das Band eines Ziels (gesuchte Größe oder Nachweis).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Zielband {
    /// Was die Werte bedeuten.
    pub mass: Zielmass,
    /// Wert am Arbeitspunkt; `None`, wenn dort nicht rechenbar.
    pub am_wert: Option<f64>,
    /// Kleinster Wert; `None`, wenn an keiner Stelle rechenbar.
    pub kleinster: Option<Kastenextrem>,
    /// Größter Wert.
    pub groesster: Option<Kastenextrem>,
}

impl Zielband {
    /// Das schlechteste Ende eines Nachweises (größte Auslastung, kleinster Abstand).
    #[must_use]
    pub fn schlechtestes(&self) -> Option<&Kastenextrem> {
        match self.mass {
            Zielmass::Auslastung => self.groesster.as_ref(),
            Zielmass::Abstand => self.kleinster.as_ref(),
            Zielmass::Wert => None,
        }
    }

    /// Das beste Ende eines Nachweises.
    #[must_use]
    pub fn bestes(&self) -> Option<&Kastenextrem> {
        match self.mass {
            Zielmass::Auslastung => self.kleinster.as_ref(),
            Zielmass::Abstand => self.groesster.as_ref(),
            Zielmass::Wert => None,
        }
    }

    /// Ob beide Enden an allen Ecken gefunden sind.
    #[must_use]
    pub fn sicher(&self) -> bool {
        [&self.kleinster, &self.groesster].iter().all(|e| {
            e.as_ref()
                .is_some_and(|e| e.guete == Kastenguete::AlleEcken)
        })
    }
}

/// Die Bänder aller Ziele über einem Kasten.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Kastenbaender {
    /// Die Größen des Kastens mit ihren Spannen von..bis.
    pub kasten: Vec<(GroesseName, f64, f64)>,
    /// Je gesuchter Größe ihr Band.
    pub gesucht: Vec<(GroesseName, Zielband)>,
    /// Je Nachweis sein Band.
    pub nachweise: Vec<(Blockkennung, Zielband)>,
    /// Erste Stelle, an der die Frage nicht rechenbar war, mit dem Grund in Worten.
    pub nicht_rechenbar: Option<(Kastenstelle, String)>,
    /// Erste Stelle, deren Lösung nur mit weiterem Anlauf zustande kam (womöglich ein anderer
    /// Lösungsast), und wie viele es waren. Sie zählen nicht ins Band.
    pub anderer_ast: Option<(Kastenstelle, u32)>,
    /// Die Obergrenze der Rechnungen hat die Suche beendet: das bisher Beste.
    pub abgebrochen: bool,
    /// So oft wurde gerechnet.
    pub rechnungen: u64,
}

impl Kastenbaender {
    /// Das Band einer gesuchten Größe.
    #[must_use]
    pub fn gesucht(&self, g: &GroesseName) -> Option<&Zielband> {
        self.gesucht.iter().find(|(n, _)| n == g).map(|(_, b)| b)
    }

    /// Das Band eines Nachweises, nach Namen.
    #[must_use]
    pub fn nachweis(&self, name: &crate::BlockName) -> Option<&Zielband> {
        self.nachweise
            .iter()
            .find(|(k, _)| k.name() == name)
            .map(|(_, b)| b)
    }
}

/// Ob ein Nachweis über dem Band der unsicheren Größen hält.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Bandzustand {
    /// Er hält am Wert und überall im Band.
    HaeltImBand,
    /// Er hält am Wert, kippt aber im Band; an `kippt` ist er verletzt.
    HaeltNurAmWert {
        /// Die schlechteste Stelle.
        kippt: Kastenstelle,
    },
    /// Er hält schon am Wert nicht.
    HaeltNicht,
}

/// Anfrage nach der Unschärfe einer Antwort.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnschaerfeAnfrage {
    /// Die Frage.
    pub frage: crate::Frage,
}

/// Die Unschärfe einer Antwort: wie weit sie sich bewegt, wenn die unsicheren bekannten
/// Größen ihren Bereich durchlaufen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Unschaerfeantwort {
    /// Stand, auf dem gerechnet ist.
    pub rechenstand: Rechenstand,
    /// Die Bänder über dem ganzen Kasten.
    pub gesamt: Kastenbaender,
    /// Je Nachweis, ob er im Band hält.
    pub zustaende: Vec<(Blockkennung, Bandzustand)>,
    /// Je unsicherer Größe die Bänder, wenn nur sie läuft (ihr Anteil); leer bei nur einer.
    pub einzeln: Vec<(GroesseName, Kastenbaender)>,
    /// Streuende Größen ohne Wert in der Frage (weder bekannt noch Katalogspalte): Sie
    /// tragen nichts bei.
    pub ohne_wert: Vec<GroesseName>,
    /// Größen, deren Wert außerhalb ihrer Spanne liegt: Die Spanne ist um ihn erweitert.
    pub ausserhalb: Vec<GroesseName>,
    /// Angaben zu den genannten Größen und Blöcken.
    pub verzeichnis: Verzeichnis,
}

impl Unschaerfeantwort {
    /// Ob ein Nachweis im Band hält, nach Namen.
    #[must_use]
    pub fn zustand(&self, name: &crate::BlockName) -> Option<&Bandzustand> {
        self.zustaende
            .iter()
            .find(|(k, _)| k.name() == name)
            .map(|(_, z)| z)
    }

    /// `true`, wenn es nichts zu zeigen gibt: keine streuende Größe mit Wert und keine
    /// ohne.
    #[must_use]
    pub fn leer(&self) -> bool {
        self.gesamt.kasten.is_empty() && self.ohne_wert.is_empty()
    }
}

/// Anfrage nach dem Schlauch um einen Verlauf: das Band der Unschärfe an einigen Stellen
/// der Größe, über der der Verlauf läuft.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SchlauchAnfrage {
    /// Die Frage.
    pub frage: crate::Frage,
    /// Die bekannte Größe der x-Achse.
    pub ueber: GroesseName,
    /// Die Stellen (Werte von `ueber`).
    pub stellen: Vec<f64>,
}

/// Der Schlauch: je Stelle die Bänder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Schlauchantwort {
    /// Die Größe der x-Achse.
    pub ueber: GroesseName,
    /// Je Stelle ihr Wert und die Bänder dort.
    pub punkte: Vec<(f64, Kastenbaender)>,
}

/// Anfrage nach der Antwort über die Bereiche einer Frage ([`crate::Frage::bereiche`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BereichAnfrage {
    /// Die Frage mit ihren Bereichen.
    pub frage: crate::Frage,
}

/// Die Antwort über die Bereiche: je gesuchter Größe ihr kleinster und größter Wert, je
/// Nachweis seine schlechteste und beste Stelle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bereichsantwort {
    /// Stand, auf dem gerechnet ist.
    pub rechenstand: Rechenstand,
    /// Die Bänder über dem Kasten der Bereiche.
    pub baender: Kastenbaender,
    /// Angaben zu den genannten Größen und Blöcken.
    pub verzeichnis: Verzeichnis,
}

impl Bereichsantwort {
    /// Ob ein Nachweis überall im Bereich hält: sein schlechtestes Ende ist nicht verletzt.
    /// `None` ohne Band.
    #[must_use]
    pub fn haelt(&self, name: &crate::BlockName) -> Option<bool> {
        let b = self.baender.nachweis(name)?;
        let s = b.schlechtestes()?.wert;
        Some(match b.mass {
            Zielmass::Auslastung => s <= 1.0,
            Zielmass::Abstand => s >= 0.0,
            Zielmass::Wert => true,
        })
    }
}
