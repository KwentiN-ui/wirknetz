//! Was die Vorwahl Fragen von `dienst` braucht, als Arbeiten für einen Arbeitsfaden
//! (`fn` ohne Fangvariablen, siehe `arbeit::use_abfrage`).

use protokoll::{
    Antwort, BlockInfo, BlockName, DateiPfad, EbenenFehler, Einstieg, Frage, FrageFehler,
    FragenAnfrage, GespeicherteFrage, GroesseInfo, GroesseName, Liste, ModellName, Ordnerstand,
    PunktInfo, SuchAnfrage,
};

use crate::projekt::OrdnerZeiger;

/// Die Gestalt einer Frage ohne Werte: wovon die Angaben zu ihren Größen abhängen.
#[derive(Debug, Clone, PartialEq)]
pub struct Gestalt {
    /// Das Modell.
    pub modell: ModellName,
    /// Die Größen der Frage.
    pub groessen: Vec<GroesseName>,
    /// Die Nachweise der Frage.
    pub nachweise: Vec<BlockName>,
    /// Zusatzblöcke (Text); Nachweise auf Zusatzblöcke beschreibt die Frage selbst.
    pub zusatz: Vec<String>,
}

impl Gestalt {
    /// Die Gestalt einer Frage.
    #[must_use]
    pub fn von(frage: &Frage) -> Self {
        Self {
            modell: frage.modell.clone(),
            groessen: frage.groessen.iter().map(|e| e.groesse.clone()).collect(),
            nachweise: frage.nachweise.clone(),
            zusatz: frage.zusatz.clone(),
        }
    }
}

/// Angaben, mit denen die Spalte Frage ihre Tabelle zeichnet.
#[derive(Debug, Clone, PartialEq)]
pub struct Angaben {
    /// Angaben zu den Größen der Frage; eine unbekannte Größe fehlt (die Antwort nennt sie).
    pub groessen: Vec<GroesseInfo>,
    /// Angaben zu den Nachweisen der Frage, soweit sie im Modell stehen.
    pub nachweise: Vec<BlockInfo>,
    /// Die Punkte des Modells.
    pub punkte: Liste<PunktInfo>,
    /// Die Auswahlen und Kataloge des Modells (diskrete Wahlen der Frage).
    pub auswahlen: Vec<protokoll::AuswahlInfo>,
    /// Die Pfade aller Teile des Modells (Gruppen der Größen je Teil).
    pub teile: super::gruppen::Teile,
    /// Die geteilte Laufgröße ohne Spanne (`Time`), wenn das Modell eine hat: Zeile
    /// „Zeit“, Größen nur mit Zeitspanne, Anfangswerte.
    pub zeit: Option<protokoll::Zeitangaben>,
}

impl Angaben {
    /// Die Angaben zu einer Größe.
    #[must_use]
    pub fn groesse(&self, g: &GroesseName) -> Option<&GroesseInfo> {
        self.groessen.iter().find(|i| &i.name == g)
    }
}

/// Schlüssel der Angaben.
pub type AngabenSchluessel = (OrdnerZeiger, Gestalt, Ordnerstand);

/// Die Angaben zur Gestalt einer Frage.
///
/// # Errors
/// Das Modell ist nicht geladen.
pub fn angaben((ordner, g, _): AngabenSchluessel) -> Result<Angaben, FrageFehler> {
    let b = ordner.0.bestand();
    let mut groessen = Vec::new();
    for n in &g.groessen {
        match b.beschreibe_groessen(&g.modell, std::slice::from_ref(n)) {
            Ok(i) => groessen.extend(i),
            // Ein unbekannter Name (Tippfehler in einer gespeicherten Frage) fällt nur selbst
            // weg; die Antwort nennt ihn.
            Err(FrageFehler::UnbekannteKennung(_)) => {}
            Err(f) => return Err(f),
        }
    }
    let zusatz: Vec<&str> = g
        .zusatz
        .iter()
        .filter_map(|z| protokoll::zusatz_name(z))
        .collect();
    let nachweise = g
        .nachweise
        .iter()
        .filter(|n| !zusatz.contains(&n.als_str()))
        .filter_map(|n| {
            b.beschreibe_bloecke(&g.modell, std::slice::from_ref(n))
                .ok()
                .and_then(|v| v.into_iter().next())
        })
        .collect();
    Ok(Angaben {
        groessen,
        nachweise,
        punkte: b.punkte(&g.modell)?,
        auswahlen: b.auswahlen(&g.modell).unwrap_or_default(),
        teile: super::gruppen::Teile::neu(alle_teile(&b.teile(&g.modell).unwrap_or_default())),
        zeit: b.zeitangaben(&g.modell).unwrap_or_default(),
    })
}

/// Die Pfade aller Teile im Baum, auch der inneren.
fn alle_teile(baum: &[protokoll::TeilInfo]) -> Vec<String> {
    let mut aus = Vec::new();
    for t in baum {
        aus.push(t.pfad.als_str().to_owned());
        aus.extend(alle_teile(&t.kinder));
    }
    aus
}

/// Schlüssel der Antwort.
pub type AntwortSchluessel = (OrdnerZeiger, Frage, Ordnerstand);

/// Die Antwort auf eine Frage; `None`, wenn sie nichts sucht.
#[must_use]
pub fn antwort((ordner, frage, _): AntwortSchluessel) -> Option<Result<Antwort, FrageFehler>> {
    frage
        .sucht_etwas()
        .then(|| ordner.0.bestand().frage(&frage))
}

/// Schlüssel der Rechnungen, die nach der Antwort nachgeladen werden (Unschärfe, Bereich):
/// die Frage der letzten gültigen Antwort.
pub type NachSchluessel = Option<(OrdnerZeiger, Frage, Ordnerstand)>;

/// Die Unschärfe einer Antwort (unsichere bekannte Größen durchlaufen ihren Bereich).
#[must_use]
pub fn unschaerfe(k: NachSchluessel) -> Option<Result<protokoll::Unschaerfeantwort, String>> {
    let (ordner, frage, _) = k?;
    Some(
        ordner
            .0
            .bestand()
            .unschaerfe(&protokoll::UnschaerfeAnfrage { frage })
            .map_err(|f| f.to_string()),
    )
}

/// Die Antwort über die Bereiche der Frage.
#[must_use]
pub fn bereich(k: NachSchluessel) -> Option<Result<protokoll::Bereichsantwort, String>> {
    let (ordner, frage, _) = k?;
    Some(
        ordner
            .0
            .bestand()
            .bereich(&protokoll::BereichAnfrage { frage })
            .map_err(|f| f.to_string()),
    )
}

/// Schlüssel eines Verlaufs: die Frage mit der Wahl des Verlaufs und der Griff, über den der Verlauf sich Stück für Stück aufbaut (und abbrechen lässt).
pub type VerlaufSchluessel = Option<(
    OrdnerZeiger,
    protokoll::VerlaufAnfrage,
    Ordnerstand,
    crate::arbeit::Zwischen<protokoll::VerlaufAntwort>,
)>;

/// Der Verlauf einer Frage über einer bekannten Größe, schrittweise: Jeder Stand geht an den
/// Griff, damit die Ansicht ihn schon zeigt. Nach einem Abbruch ist das Ergebnis der letzte
/// Stand.
#[must_use]
pub fn verlauf(k: VerlaufSchluessel) -> Option<Result<protokoll::VerlaufAntwort, FrageFehler>> {
    let (ordner, anfrage, _, zwischen) = k?;
    zwischen.beginne();
    Some(
        ordner
            .0
            .bestand()
            .verlauf_schrittweise(&anfrage, &mut |v| zwischen.melde(v.clone())),
    )
}

/// Schlüssel der Verläufe auf den Ästen anderer Lösungen: je Ast sein Name und die Anfrage.
pub type Aeste = Option<(
    OrdnerZeiger,
    Vec<(String, protokoll::NebenastAnfrage)>,
    Ordnerstand,
)>;

/// Die Verläufe auf den Ästen anderer Lösungen. Ein Ast, dessen Ort die Nebenlösung nicht
/// trifft (anderer Wert, nur mit Anlauf), fehlt: Er wird nicht gezeigt, statt auf einen
/// anderen Ast zu springen.
#[must_use]
pub fn verlauf_aeste(k: Aeste) -> Option<Vec<(String, protokoll::VerlaufAntwort)>> {
    let (ordner, aeste, _) = k?;
    Some(
        aeste
            .into_iter()
            .filter_map(|(n, a)| Some((n, ordner.0.bestand().verlauf_auf_ast(&a).ok()?)))
            .collect(),
    )
}

/// Schlüssel des Streubereichs um einen Verlauf.
pub type SchlauchSchluessel = Option<(OrdnerZeiger, protokoll::SchlauchAnfrage, Ordnerstand)>;

/// Der Streubereich (Schlauch) um die Kurven eines Verlaufs.
#[must_use]
pub fn schlauch(k: SchlauchSchluessel) -> Option<Result<protokoll::Schlauchantwort, String>> {
    let (ordner, anfrage, _) = k?;
    Some(
        ordner
            .0
            .bestand()
            .schlauch(&anfrage)
            .map_err(|f| f.to_string()),
    )
}

/// Schlüssel der Geisterkurven: die Frage mit der überfahrenen bekannten Größe.
pub type GeisterSchluessel = Option<(OrdnerZeiger, protokoll::GeisterAnfrage, Ordnerstand)>;

/// Die Verläufe über x mit der bekannten Größe ±10 %.
#[must_use]
pub fn geister(k: GeisterSchluessel) -> Option<Result<protokoll::Geisterantwort, String>> {
    let (ordner, anfrage, _) = k?;
    Some(
        ordner
            .0
            .bestand()
            .geister(&anfrage)
            .map_err(|f| f.to_string()),
    )
}

/// Das Band um die Verläufe über x, mit der Frage, für die es gilt.
#[must_use]
pub fn band(k: NachSchluessel) -> Option<Result<(Frage, protokoll::Bandantwort), String>> {
    let (ordner, frage, _) = k?;
    let b = ordner
        .0
        .bestand()
        .band(&protokoll::BandAnfrage {
            frage: frage.clone(),
        })
        .map_err(|f| f.to_string());
    Some(b.map(|b| (frage, b)))
}

/// Stationäre Werte je Verlauf mit der Frage, für die sie gerechnet sind.
pub type Stationaer = (Frage, Vec<(GroesseName, f64)>);

/// Die stationären Werte der gesuchten Verläufe über der Zeit (blasse Linie je Verlauf),
/// mit der Frage, für die sie gerechnet sind.
#[must_use]
pub fn stationaer(k: NachSchluessel) -> Option<Result<Stationaer, String>> {
    let (ordner, frage, _) = k?;
    let w = ordner
        .0
        .bestand()
        .stationaere_werte(&frage)
        .map_err(|f| f.to_string());
    Some(w.map(|w| (frage, w)))
}

/// Schlüssel der Nachbarwahl: die Frage mit der Größe oder Auswahl.
pub type WirkungSchluessel = Option<(OrdnerZeiger, protokoll::WirkungAnfrage, Ordnerstand)>;

/// Was die Nachbarwahl einer Größe mit Wertemenge oder einer Auswahl ändert.
#[must_use]
pub fn wirkung(k: WirkungSchluessel) -> Option<Result<protokoll::WirkungAntwort, String>> {
    let (ordner, anfrage, _) = k?;
    Some(
        ordner
            .0
            .bestand()
            .wirkung(&anfrage)
            .map_err(|f| f.to_string()),
    )
}

/// Schlüssel des Verlaufs über eine Auswahl: dazu der Griff für Fortschritt und Abbruch
/// und eine Nummer, die nach einem Abbruch neu rechnen lässt.
pub type WahlverlaufSchluessel = Option<(
    OrdnerZeiger,
    protokoll::WahlverlaufAnfrage,
    Ordnerstand,
    crate::arbeit::Fortschritt,
    u32,
)>;

/// Warum ein Verlauf über eine Auswahl nichts zeigt.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub enum Wahlfehler {
    /// Auf Bitten der Ansicht abgebrochen.
    Abgebrochen,
    /// Die Frage oder Auswahl trägt nicht (Text des Dienstes).
    Fehler(String),
}

/// Der Verlauf über die Zeilen einer Auswahl, mit Fortschritt je Zeile.
#[must_use]
pub fn wahlverlauf(
    k: WahlverlaufSchluessel,
) -> Option<Result<protokoll::WahlverlaufAntwort, Wahlfehler>> {
    let (ordner, anfrage, _, fortschritt, _) = k?;
    fortschritt.beginne();
    let antwort = ordner
        .0
        .bestand()
        .wahlverlauf_mit(&anfrage, &mut |fertig, alle| {
            fortschritt.weiter(fertig, alle)
        });
    if fortschritt.abgebrochen() {
        return Some(Err(Wahlfehler::Abgebrochen));
    }
    Some(antwort.map_err(|f| Wahlfehler::Fehler(f.to_string())))
}

/// Schlüssel einer Suche nach Größen oder Nachweisen.
pub type SuchSchluessel = (OrdnerZeiger, SuchAnfrage, Ordnerstand);

/// Größen zu einem Suchtext.
///
/// # Errors
/// Unbekanntes Modell.
pub fn suche_groessen(
    (ordner, anfrage, _): SuchSchluessel,
) -> Result<Liste<GroesseInfo>, FrageFehler> {
    ordner.0.bestand().suche_groessen(&anfrage)
}

/// Nachweise (Ungleichungen) zu einem Suchtext.
///
/// # Errors
/// Unbekanntes Modell.
pub fn suche_nachweise(
    (ordner, anfrage, _): SuchSchluessel,
) -> Result<Liste<BlockInfo>, FrageFehler> {
    ordner.0.bestand().suche_nachweise(&anfrage)
}

/// Schlüssel der passenden Nachweise: Ordner, Frage, Stand. Die ganze Frage, Werte
/// eingeschlossen: Ein leerer Wert ohne Bereich macht sie unlesbar.
pub type PassendSchluessel = (OrdnerZeiger, Frage, Ordnerstand);

/// Nachweise, die sich mit der Frage zusätzlich auswerten lassen (nur die Struktur wird
/// geprüft, nichts gerechnet).
///
/// # Errors
/// Die Frage ist (noch) nicht bestimmt oder das Modell unbekannt.
pub fn passende_nachweise(
    (ordner, frage, _): PassendSchluessel,
) -> Result<Vec<BlockInfo>, FrageFehler> {
    ordner.0.bestand().passende_nachweise(&frage)
}

/// Schlüssel der Suche nach dem Besten.
pub type BestesSchluessel = (OrdnerZeiger, protokoll::BestesAnfrage, Ordnerstand);

/// Die Suche nach dem Besten, mit der Anfrage, auf die sie antwortet.
pub fn bestes(
    (ordner, anfrage, _): BestesSchluessel,
) -> (
    protokoll::BestesAnfrage,
    Result<protokoll::BestesAntwort, protokoll::BestesFehler>,
) {
    let e = ordner.0.bestand().bestes(&anfrage);
    (anfrage, e)
}

/// Schlüssel der Stützpunkte einer Kennlinie.
pub type StuetzSchluessel = (OrdnerZeiger, protokoll::StuetzpunktAnfrage, Ordnerstand);

/// Die Stützpunkte einer Kennlinie (höchstens [`protokoll::HOECHSTENS`]).
///
/// # Errors
/// Unbekanntes Modell oder der Block ist keine Kennlinie.
pub fn stuetzpunkte(
    (ordner, anfrage, _): StuetzSchluessel,
) -> Result<Liste<protokoll::Stuetzpunkt>, FrageFehler> {
    ordner.0.bestand().stuetzpunkte(&anfrage)
}

/// Eine Suchanfrage.
#[must_use]
pub fn suchanfrage(frage: &Frage, text: &str) -> SuchAnfrage {
    SuchAnfrage {
        modell: frage.modell.clone(),
        text: text.trim().to_owned(),
        ohne: frage.groessen.iter().map(|e| e.groesse.clone()).collect(),
        ohne_bloecke: frage.nachweise.clone(),
    }
}

/// Schlüssel der Abfragen je Datei.
pub type DateiSchluessel = (OrdnerZeiger, DateiPfad, Ordnerstand);

/// Die gespeicherten Fragen einer Datei.
///
/// # Errors
/// Die Datei gibt es nicht (mehr) oder sie ist nicht lesbar.
pub fn gespeicherte(
    (ordner, datei, _): DateiSchluessel,
) -> Result<Vec<GespeicherteFrage>, EbenenFehler> {
    ordner
        .0
        .bestand()
        .gespeicherte_fragen(&FragenAnfrage { datei })
}

/// Vorschläge für eine leere Frage.
///
/// # Errors
/// Die Datei gibt es nicht (mehr) oder sie ist nicht lesbar.
pub fn einstieg((ordner, datei, _): DateiSchluessel) -> Result<Einstieg, EbenenFehler> {
    ordner.0.bestand().einstieg(&FragenAnfrage { datei })
}
