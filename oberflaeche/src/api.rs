//! Server-Funktionen. Im Browser sind sie Netzaufrufe, auf dem Server rufen sie nur
//! `dienst` auf. Rechnen läuft auf einem Faden für blockierende Arbeit, nicht auf dem
//! Laufzeit-Faden.

use protokoll::{
    AbgleichAnfrage, AuswahlInfo, BlockInfo, Datenreihe, Frage, GroesseInfo, Liste, ModellName,
    PunktInfo, StartVorschlag, TeilInfo,
};
use serde::{Deserialize, Serialize};

/// Was die Arbeitsseite beim Öffnen braucht: Angaben zu den Größen und Nachweisen aus der
/// Adresse und die Punkte des Modells.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Startdaten {
    /// Größen der Frage in der Adresse.
    pub groessen: Vec<GroesseInfo>,
    /// Nachweise der Frage in der Adresse.
    pub nachweise: Vec<BlockInfo>,
    /// Punkte des Modells.
    pub punkte: Liste<PunktInfo>,
    /// Baum der Teile des Modells.
    pub teile: Vec<TeilInfo>,
    /// Auswahlen und Kataloge des Modells.
    pub auswahlen: Vec<AuswahlInfo>,
}

/// Was die Abgleichseite beim Öffnen braucht.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Abgleichstand {
    /// Datenreihen des Modells mit ihren ersten Zeilen.
    pub reihen: Liste<Datenreihe>,
    /// Feste Größen der Anfrage in der Adresse.
    pub fest: Vec<GroesseInfo>,
    /// Freie Größen der Anfrage in der Adresse.
    pub frei: Vec<GroesseInfo>,
    /// Punkte des Modells.
    pub punkte: Liste<PunktInfo>,
    /// Größen der Art "unsicher" mit Startwert.
    pub vorschlaege: Liste<StartVorschlag>,
}

pub use endpunkte::*;

/// Die Server-Funktionen. Das Makro `server` erzeugt je Funktion eine Struktur für die
/// Argumente, deren Felder keine Doku tragen können.
#[expect(
    missing_docs,
    reason = "Felder der vom Makro server erzeugten Argument-Strukturen"
)]
mod endpunkte {
    #[cfg(feature = "ssr")]
    use leptos::prelude::use_context;
    use leptos::prelude::{ServerFnError, server};
    use leptos::server_fn::codec::Json;
    use protokoll::{
        AbgleichAnfrage, AbgleichAntwort, Antwort, BestesAnfrage, BestesAntwort, BestesFehler,
        BlockInfo, Frage, FrageFehler, GeisterAnfrage, Geisterantwort, GroesseInfo, Liste,
        ModellEintrag, RechengangAnfrage, RechengangAntwort, Stuetzpunkt, StuetzpunktAnfrage,
        SuchAnfrage, VerlaufAnfrage, VerlaufAntwort, WahlverlaufAnfrage, WahlverlaufAntwort,
        WirkungAnfrage, WirkungAntwort,
    };
    use protokoll::{
        Angelegt, AnlegeAnfrage, AnlegeFehler, DateiFehler, DateiText, Dateiliste, Gesetzt,
        MeldungsAnfrage, Modellmeldungen, Ordnerstand, PruefAnfrage, Pruefung, SetzAnfrage,
        TextAnfrage,
    };
    use protokoll::{BefehlAnfrage, Befehlsergebnis};
    #[cfg(feature = "ssr")]
    use protokoll::{BlockName, GroesseName};

    use super::{Abgleichstand, Startdaten};

    /// Der Ordner aus dem Kontext des Servers.
    #[cfg(feature = "ssr")]
    fn ordner() -> Result<std::sync::Arc<dienst::Ordner>, ServerFnError> {
        use_context().ok_or_else(|| ServerFnError::new("Ordner fehlt im Kontext"))
    }

    /// Ändert den Ordner auf einem Faden für blockierende Arbeit (Neulesen kann bei großen
    /// Modellen dauern).
    #[cfg(feature = "ssr")]
    async fn im_ordner<T: Send + 'static>(
        arbeit: impl FnOnce(&dienst::Ordner) -> T + Send + 'static,
    ) -> Result<T, ServerFnError> {
        let ordner = ordner()?;
        let sprache = crate::sprache::aktuell();
        tokio::task::spawn_blocking(move || wirknetz_sprache::mit(sprache, || arbeit(&ordner)))
            .await
            .map_err(|f| ServerFnError::new(f.to_string()))
    }

    #[cfg(feature = "ssr")]
    async fn im_dienst<T: Send + 'static>(
        arbeit: impl FnOnce(&dienst::Bestand) -> T + Send + 'static,
    ) -> Result<T, ServerFnError> {
        // Die Anfrage rechnet auf dem Stand, auf dem sie beginnt.
        let bestand = ordner()?.bestand();
        let sprache = crate::sprache::aktuell();
        tokio::task::spawn_blocking(move || wirknetz_sprache::mit(sprache, || arbeit(&bestand)))
            .await
            .map_err(|f| ServerFnError::new(f.to_string()))
    }

    /// Der aktuelle Stand des Modellordners; die Oberfläche fragt ihn alle paar Sekunden
    /// und bei Fokus ab.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung.
    #[server(input = Json)]
    pub async fn stand_holen() -> Result<Ordnerstand, ServerFnError> {
        im_ordner(dienst::Ordner::stand).await
    }

    /// Alle Dateien des Modellordners mit Art und Fehlerzahl.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung.
    #[server(input = Json)]
    pub async fn dateien_holen() -> Result<Dateiliste, ServerFnError> {
        im_dienst(dienst::Bestand::dateiliste).await
    }

    /// Text einer Datei mit Stand und Meldungen.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Anfrage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn text_holen(
        anfrage: TextAnfrage,
    ) -> Result<Result<DateiText, DateiFehler>, ServerFnError> {
        im_dienst(move |b| b.text(&anfrage)).await
    }

    /// Bild einer Ebene (M18 A5): Elemente, Verbindungen und Lage einer Ebene, mit Frage
    /// dazu die Werte je Verwendung.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Anfrage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn ebene_holen(
        anfrage: protokoll::EbenenAnfrage,
    ) -> Result<Result<protokoll::Ebenenbild, protokoll::EbenenFehler>, ServerFnError> {
        im_dienst(move |b| b.ebene(&anfrage)).await
    }

    /// Das Gitter der Punkte einer Datei.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Anfrage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn punktgitter_holen(
        anfrage: protokoll::GitterAnfrage,
    ) -> Result<Result<protokoll::Punktgitter, protokoll::EbenenFehler>, ServerFnError> {
        im_dienst(move |b| b.punktgitter(&anfrage)).await
    }

    /// Ein Teil als Formular: Eingaben mit den Werten eines Punkts, Ergebnisse und Nachweise
    /// daraus (Teile als Bündel).
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Anfrage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn teilform_holen(
        anfrage: protokoll::TeilformAnfrage,
    ) -> Result<Result<protokoll::Teilform, protokoll::EbenenFehler>, ServerFnError> {
        im_dienst(move |b| b.teilform(&anfrage)).await
    }

    /// Die gespeicherten Fragen einer Datei (Scheibe 4, Teil C).
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Anfrage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn fragen_holen(
        anfrage: protokoll::FragenAnfrage,
    ) -> Result<Result<Vec<protokoll::GespeicherteFrage>, protokoll::EbenenFehler>, ServerFnError>
    {
        im_dienst(move |b| b.gespeicherte_fragen(&anfrage)).await
    }

    /// Vorschläge für eine leere Frage an eine Datei (Scheibe 5, H6).
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Anfrage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn einstieg_holen(
        anfrage: protokoll::FragenAnfrage,
    ) -> Result<Result<protokoll::Einstieg, protokoll::EbenenFehler>, ServerFnError> {
        im_dienst(move |b| b.einstieg(&anfrage)).await
    }

    /// Finder (Strg+K): Elemente aller Ebenen, Bausteine und Dateien zu einem Suchtext.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Anfrage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn finden(
        anfrage: protokoll::FindAnfrage,
    ) -> Result<Result<Vec<protokoll::Fund>, protokoll::EbenenFehler>, ServerFnError> {
        im_dienst(move |b| b.finde(&anfrage)).await
    }

    /// Vorschläge des leeren Finders aus dem Zustand der Frage.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Anfrage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn finder_vorschlaege(
        datei: protokoll::DateiPfad,
        frage: protokoll::Frage,
    ) -> Result<Result<Vec<protokoll::Findvorschlag>, protokoll::EbenenFehler>, ServerFnError> {
        im_dienst(move |b| b.vorschlage(&datei, &frage)).await
    }

    /// Übersicht einer Datei für den Baum und die Hinweise im Code.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Anfrage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn uebersicht_holen(
        anfrage: protokoll::UebersichtAnfrage,
    ) -> Result<Result<protokoll::Dateiuebersicht, protokoll::EbenenFehler>, ServerFnError> {
        im_dienst(move |b| b.uebersicht(&anfrage)).await
    }

    /// Öffnet ein Werkzeug (Skizze …): Inhalt, Ergebnisse, Meldungen. `None`, wenn die
    /// Datei kein gutes Modell oder kein solches Werkzeug hat.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Datei stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn werkzeug_oeffnen(
        anfrage: protokoll::WerkzeugAnfrage,
    ) -> Result<Result<Option<protokoll::Werkzeugstand>, DateiFehler>, ServerFnError> {
        im_dienst(move |b| b.werkzeug(&anfrage)).await
    }

    /// Zieht am Griff eines Werkzeugs und löst live, ohne zu speichern.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Datei stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn werkzeug_ziehen(
        anfrage: protokoll::ZiehAnfrage,
    ) -> Result<Result<protokoll::ZiehAntwort, DateiFehler>, ServerFnError> {
        im_dienst(move |b| b.ziehe_werkzeug(&anfrage)).await
    }

    /// Vorschläge an der Schreibmarke des Editors. Der Editor ruft das direkt (fester
    /// Endpunkt `/api/editor_vorschlaege`, JSON hin und zurück).
    ///
    /// # Errors
    /// Nur Fehler der Übertragung.
    #[server(input = Json, output = Json, endpoint = "editor_vorschlaege")]
    pub async fn editor_vorschlaege(
        anfrage: protokoll::EditorOrt,
    ) -> Result<protokoll::Editorvorschlaege, ServerFnError> {
        im_dienst(move |b| b.editor_vorschlaege(&anfrage)).await
    }

    /// Vorschläge in einem Formelfeld der Oberfläche (`/api/formel_vorschlaege`): dieselben
    /// wie im Editor an der Stelle der Datei, an der das Feld steht.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung.
    #[server(input = Json, output = Json, endpoint = "formel_vorschlaege")]
    pub async fn formel_vorschlaege(
        anfrage: protokoll::FormelOrt,
    ) -> Result<protokoll::Editorvorschlaege, ServerFnError> {
        im_dienst(move |b| b.formel_vorschlaege(&anfrage)).await
    }

    /// Auskunft über den Namen an einem Ort des Editors (`/api/editor_auskunft`).
    ///
    /// # Errors
    /// Nur Fehler der Übertragung.
    #[server(input = Json, output = Json, endpoint = "editor_auskunft")]
    pub async fn editor_auskunft(
        anfrage: protokoll::EditorOrt,
    ) -> Result<Option<String>, ServerFnError> {
        im_dienst(move |b| b.editor_auskunft(&anfrage)).await
    }

    /// Korrekturen zu den eigenen Fehlern eines Texts (`/api/editor_korrekturen`).
    ///
    /// # Errors
    /// Nur Fehler der Übertragung.
    #[server(input = Json, output = Json, endpoint = "editor_korrekturen")]
    pub async fn editor_korrekturen(
        anfrage: PruefAnfrage,
    ) -> Result<Vec<protokoll::Editorkorrektur>, ServerFnError> {
        im_dienst(move |b| b.editor_korrekturen(&anfrage)).await
    }

    /// Die Schlüsselwörter für die Hervorhebung im Editor (`/api/editor_schluessel`).
    ///
    /// # Errors
    /// Nur Fehler der Übertragung.
    #[server(input = Json, output = Json, endpoint = "editor_schluessel")]
    pub async fn editor_schluessel() -> Result<protokoll::Editorschluessel, ServerFnError> {
        im_dienst(|_| dienst::editor_schluessel()).await
    }

    /// Ersetzungen, die den Text des Editors formatieren (`/api/editor_formatieren`).
    ///
    /// # Errors
    /// Nur Fehler der Übertragung.
    #[server(input = Json, output = Json, endpoint = "editor_formatieren")]
    pub async fn editor_formatieren(
        anfrage: PruefAnfrage,
    ) -> Result<Vec<protokoll::Editorersetzung>, ServerFnError> {
        im_dienst(move |b| b.editor_formatieren(&anfrage)).await
    }

    /// Text prüfen, ohne zu speichern.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung.
    #[server(input = Json)]
    pub async fn text_pruefen(anfrage: PruefAnfrage) -> Result<Pruefung, ServerFnError> {
        im_dienst(move |b| b.pruefe(&anfrage)).await
    }

    /// Text setzen: gespeichert, wenn der Stand aktuell ist und der Text keinen eigenen
    /// Fehler hat.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Anfrage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn text_setzen(
        anfrage: SetzAnfrage,
    ) -> Result<Result<Gesetzt, DateiFehler>, ServerFnError> {
        im_ordner(move |o| o.setze(&anfrage)).await
    }

    /// Ein Befehl aus dem Bild einer Ebene (Scheibe 2): Lage, Anlegen, Verbinden, Heben,
    /// Ändern, Umbenennen, Entfernen, Rückgängig. Gespeichert wird nur ohne neuen Fehler.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Anfrage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn bild_befehl(
        anfrage: BefehlAnfrage,
    ) -> Result<Result<Befehlsergebnis, DateiFehler>, ServerFnError> {
        im_ordner(move |o| o.befehl(&anfrage)).await
    }

    /// Eine leere Datei anlegen.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Anfrage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn datei_anlegen(
        anfrage: AnlegeAnfrage,
    ) -> Result<Result<Angelegt, AnlegeFehler>, ServerFnError> {
        im_ordner(move |o| o.lege_an(&anfrage)).await
    }

    /// Alle Meldungen eines Modells, auch die der genutzten Dateien.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Anfrage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn meldungen_holen(
        anfrage: MeldungsAnfrage,
    ) -> Result<Result<Modellmeldungen, DateiFehler>, ServerFnError> {
        im_dienst(move |b| b.meldungen(&anfrage)).await
    }

    /// Anfrage 1: Modellliste.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung.
    #[server(input = Json)]
    pub async fn modellliste() -> Result<Liste<ModellEintrag>, ServerFnError> {
        im_dienst(dienst::Bestand::modellliste).await
    }

    /// Anfrage 2: Größen suchen.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Anfrage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn groessen_suchen(
        anfrage: SuchAnfrage,
    ) -> Result<Result<Liste<GroesseInfo>, FrageFehler>, ServerFnError> {
        im_dienst(move |b| b.suche_groessen(&anfrage)).await
    }

    /// Ungleichungs-Blöcke suchen, die als Nachweis gewählt werden können.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Anfrage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn nachweise_suchen(
        anfrage: SuchAnfrage,
    ) -> Result<Result<Liste<BlockInfo>, FrageFehler>, ServerFnError> {
        im_dienst(move |b| b.suche_nachweise(&anfrage)).await
    }

    /// Die Punkte eines Modells mit ihren Werten und Rollen.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Anfrage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn punkte_holen(
        modell: protokoll::ModellName,
    ) -> Result<Result<Liste<protokoll::PunktInfo>, FrageFehler>, ServerFnError> {
        im_dienst(move |b| b.punkte(&modell)).await
    }

    /// Anfrage 3 und die Angaben zu den Kennungen der Adresse.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Anfrage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn arbeitsstand(
        frage: Frage,
    ) -> Result<Result<Startdaten, FrageFehler>, ServerFnError> {
        im_dienst(move |b| {
            let namen: Vec<GroesseName> =
                frage.groessen.iter().map(|e| e.groesse.clone()).collect();
            // Nachweise auf Zusatzblöcke beschreibt die Frage selbst.
            let zusatz: Vec<&str> = frage
                .zusatz
                .iter()
                .filter_map(|z| protokoll::zusatz_name(z))
                .collect();
            let nachweise: Vec<BlockName> = frage
                .nachweise
                .iter()
                .filter(|n| !zusatz.contains(&n.als_str()))
                .cloned()
                .collect();
            // Ein unbekannter Name (alte Adresse, Tippfehler) fällt nur selbst weg; die
            // Antwort nennt ihn, die übrige Frage bleibt in der Tabelle stehen.
            let mut groessen = Vec::new();
            for n in &namen {
                match b.beschreibe_groessen_der_frage(
                    &frage.modell,
                    std::slice::from_ref(n),
                    &frage.zusatzgroessen,
                ) {
                    Ok(g) => groessen.extend(g),
                    Err(protokoll::FrageFehler::UnbekannteKennung(_)) => {}
                    Err(f) => return Err(f),
                }
            }
            let nachweise: Vec<BlockName> = nachweise
                .into_iter()
                .filter(|n| {
                    b.beschreibe_bloecke(&frage.modell, std::slice::from_ref(n))
                        .is_ok()
                })
                .collect();
            Ok(Startdaten {
                groessen,
                nachweise: b.beschreibe_bloecke(&frage.modell, &nachweise)?,
                punkte: b.punkte(&frage.modell)?,
                teile: b.teile(&frage.modell)?,
                auswahlen: b.auswahlen(&frage.modell)?,
            })
        })
        .await
    }

    /// Anfrage 4: Frage stellen.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Frage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn frage_stellen(
        frage: Frage,
    ) -> Result<Result<Antwort, FrageFehler>, ServerFnError> {
        im_dienst(move |b| b.frage(&frage)).await
    }

    /// Nachweise des Modells, die sich mit der Frage zusätzlich auswerten lassen.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Frage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn passende_nachweise(
        frage: Frage,
    ) -> Result<Result<Vec<BlockInfo>, FrageFehler>, ServerFnError> {
        im_dienst(move |b| b.passende_nachweise(&frage)).await
    }

    /// Geisterkurven (Scheibe 7 Teil B): Änderung der Verläufe für +10 % einer bekannten
    /// Größe.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Frage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn geister_holen(
        anfrage: GeisterAnfrage,
    ) -> Result<Result<Geisterantwort, FrageFehler>, ServerFnError> {
        im_dienst(move |b| b.geister(&anfrage)).await
    }

    /// Band um die Verläufe (Scheibe 7 Teil B): über die unsicheren Größen und die Bereiche
    /// der Frage.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Frage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn band_holen(
        anfrage: protokoll::BandAnfrage,
    ) -> Result<Result<protokoll::Bandantwort, FrageFehler>, ServerFnError> {
        im_dienst(move |b| b.band(&anfrage)).await
    }

    /// Verlauf einer Frage über einer bekannten Größe.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler des Verlaufs stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn verlauf_rechnen(
        anfrage: VerlaufAnfrage,
    ) -> Result<Result<VerlaufAntwort, FrageFehler>, ServerFnError> {
        im_dienst(move |b| b.verlauf(&anfrage)).await
    }

    /// Was die Nachbarwahl ändert: Schritt- oder Wahlwirkung, auf eigenen Abruf.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Anfrage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn wirkung_rechnen(
        anfrage: WirkungAnfrage,
    ) -> Result<Result<WirkungAntwort, FrageFehler>, ServerFnError> {
        im_dienst(move |b| b.wirkung(&anfrage)).await
    }

    /// Sucht vom Arbeitspunkt aus lokal das Beste, höchstens [`dienst::FRIST`] lang.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Suche stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn bestes_suchen(
        anfrage: BestesAnfrage,
    ) -> Result<Result<BestesAntwort, BestesFehler>, ServerFnError> {
        im_dienst(move |b| b.bestes(&anfrage)).await
    }

    /// Verlauf einer Frage über eine Auswahl.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler des Verlaufs stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn wahlverlauf_rechnen(
        anfrage: WahlverlaufAnfrage,
    ) -> Result<Result<WahlverlaufAntwort, FrageFehler>, ServerFnError> {
        im_dienst(move |b| b.wahlverlauf(&anfrage)).await
    }

    /// Unschärfe der Antwort (Scheibe 6, Teil B): Bänder über den unsicheren Größen.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Frage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn unschaerfe_rechnen(
        anfrage: protokoll::UnschaerfeAnfrage,
    ) -> Result<Result<protokoll::Unschaerfeantwort, FrageFehler>, ServerFnError> {
        im_dienst(move |b| b.unschaerfe(&anfrage)).await
    }

    /// Antwort über die Bereiche einer Frage (Scheibe 6, Teil C).
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Frage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn bereich_rechnen(
        anfrage: protokoll::BereichAnfrage,
    ) -> Result<Result<protokoll::Bereichsantwort, FrageFehler>, ServerFnError> {
        im_dienst(move |b| b.bereich(&anfrage)).await
    }

    /// Schlauch um einen Verlauf (Scheibe 6, Teil B).
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Frage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn schlauch_rechnen(
        anfrage: protokoll::SchlauchAnfrage,
    ) -> Result<Result<protokoll::Schlauchantwort, FrageFehler>, ServerFnError> {
        im_dienst(move |b| b.schlauch(&anfrage)).await
    }

    /// Rechengang einer gesuchten Größe.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler des Rechengangs stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn rechengang_rechnen(
        anfrage: RechengangAnfrage,
    ) -> Result<Result<RechengangAntwort, FrageFehler>, ServerFnError> {
        im_dienst(move |b| b.rechengang(&anfrage)).await
    }

    /// Stützpunkte einer Kennlinie ab einer Nummer.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Anfrage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn stuetzpunkte_holen(
        anfrage: StuetzpunktAnfrage,
    ) -> Result<Result<Liste<Stuetzpunkt>, FrageFehler>, ServerFnError> {
        im_dienst(move |b| b.stuetzpunkte(&anfrage)).await
    }

    /// Datenreihen, Punkte und Vorschläge für die Abgleichseite, dazu die Angaben zu den
    /// Größen der Adresse.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Anfrage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn abgleich_vorbereiten(
        anfrage: AbgleichAnfrage,
    ) -> Result<Result<Abgleichstand, FrageFehler>, ServerFnError> {
        im_dienst(move |b| {
            let namen = |liste: &[(GroesseName, String)]| -> Vec<GroesseName> {
                liste.iter().map(|(g, _)| g.clone()).collect()
            };
            Ok(Abgleichstand {
                reihen: b.datenreihen(&anfrage.modell)?,
                fest: b.beschreibe_groessen(&anfrage.modell, &namen(&anfrage.fest))?,
                frei: b.beschreibe_groessen(&anfrage.modell, &namen(&anfrage.frei))?,
                punkte: b.punkte(&anfrage.modell)?,
                vorschlaege: b.startvorschlaege(&anfrage.modell)?,
            })
        })
        .await
    }

    /// Abgleich rechnen.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler des Abgleichs stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn abgleich_rechnen(
        anfrage: AbgleichAnfrage,
    ) -> Result<Result<AbgleichAntwort, FrageFehler>, ServerFnError> {
        im_dienst(move |b| b.gleiche_ab(&anfrage)).await
    }
}

/// Die Adresse der Arbeitsseite für eine Frage.
#[must_use]
pub fn adresse(frage: &Frage) -> String {
    let abfrage: leptos_router::params::ParamsMap = frage.als_abfrage().into_iter().collect();
    format!(
        "{}{}",
        crate::werkbank::modell_pfad(&frage.modell),
        abfrage.to_query_string()
    )
}

/// Liest die Frage aus Modellname und Abfrageteil.
#[must_use]
pub fn frage_aus(modell: &ModellName, abfrage: &leptos_router::params::ParamsMap) -> Frage {
    Frage::aus_abfrage(
        modell.clone(),
        abfrage.into_iter().map(|(k, v)| (k.as_ref(), v)),
    )
}

/// Die Adresse der Abgleichseite für eine Anfrage.
#[must_use]
pub fn abgleich_adresse(anfrage: &AbgleichAnfrage) -> String {
    let paare: leptos_router::params::ParamsMap = anfrage.als_abfrage().into_iter().collect();
    format!(
        "{}/abgleich{}",
        crate::werkbank::modell_pfad(&anfrage.modell),
        paare.to_query_string()
    )
}

/// Liest die Abgleich-Anfrage aus Modellname und Abfrageteil.
#[must_use]
pub fn abgleich_aus(
    modell: &ModellName,
    abfrage: &leptos_router::params::ParamsMap,
) -> AbgleichAnfrage {
    AbgleichAnfrage::aus_abfrage(
        modell.clone(),
        abfrage.into_iter().map(|(k, v)| (k.as_ref(), v)),
    )
}
