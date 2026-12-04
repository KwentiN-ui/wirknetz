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
        BildAnfrage, BlockInfo, Blockbild, Frage,
        FrageFehler, GroesseInfo, Liste, ModellEintrag, RechengangAnfrage, RechengangAntwort,
        Stuetzpunkt, StuetzpunktAnfrage, SuchAnfrage, VerlaufAnfrage, VerlaufAntwort,
        WahlverlaufAnfrage, WahlverlaufAntwort, WirkungAnfrage, WirkungAntwort,
    };
    #[cfg(feature = "ssr")]
    use protokoll::{BlockName, GroesseName};

    use super::{Abgleichstand, Startdaten};

    #[cfg(feature = "ssr")]
    async fn im_dienst<T: Send + 'static>(
        arbeit: impl FnOnce(&dienst::Bestand) -> T + Send + 'static,
    ) -> Result<T, ServerFnError> {
        let bestand: std::sync::Arc<dienst::Bestand> =
            use_context().ok_or_else(|| ServerFnError::new("Bestand fehlt im Kontext"))?;
        tokio::task::spawn_blocking(move || arbeit(&bestand))
            .await
            .map_err(|f| ServerFnError::new(f.to_string()))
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
            Ok(Startdaten {
                groessen: b.beschreibe_groessen_der_frage(
                    &frage.modell,
                    &namen,
                    &frage.zusatzgroessen,
                )?,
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

    /// Blockbild des Ausschnitts einer Frage mit den aufgeklappten Teilen.
    ///
    /// # Errors
    /// Nur Fehler der Übertragung; Fehler der Frage stehen im inneren `Result`.
    #[server(input = Json)]
    pub async fn bild_zeichnen(
        anfrage: BildAnfrage,
    ) -> Result<Result<Blockbild, FrageFehler>, ServerFnError> {
        im_dienst(move |b| b.blockbild(&anfrage)).await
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
    format!("/modell/{}{}", frage.modell, abfrage.to_query_string())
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
        "/modell/{}/abgleich{}",
        anfrage.modell,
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
