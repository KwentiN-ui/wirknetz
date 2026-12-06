//! Seiten werden auf einem eigenen Faden gezeichnet.
//!
//! Leptos zeichnet die Teile einer Seite (Suspense) als nebenläufige Aufgaben. Auf der
//! mehrfädigen Laufzeit liefen sie gleichzeitig auf verschiedenen Fäden; ein Memo, das der
//! eine Faden gerade neu rechnet, während der andere es liest, bricht dann ab („already
//! disposed“), etwa 1 von 200 Seitenaufrufen. Ein abgebrochener Teil ließ die Antwort ohne
//! Ende hängen.
//!
//! Darum zeichnet ein Faden mit einer einfädigen Laufzeit alle Seiten: Ihre Aufgaben wechseln
//! sich ab, statt gleichzeitig zu laufen. Die Seite wird dort ganz gesammelt und erst dann
//! verschickt; was nicht in [`ZEITLIMIT`] fertig wird oder abbricht, wird zu einer kurzen
//! Fehlerseite statt zu einer ewig ladenden. Server-Funktionen und Dateien laufen weiter auf
//! der mehrfädigen Laufzeit.

use std::time::Duration;

use axum::body::Body;
use axum::extract::Request;
use axum::http::{Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use tokio::sync::{mpsc, oneshot};

/// Längste Zeit, die das Zeichnen einer Seite dauern darf.
pub const ZEITLIMIT: Duration = Duration::from_mins(1);

/// Ein Auftrag an den Seitenfaden.
type Auftrag = (Request, Next, oneshot::Sender<Response>);

/// Zugang zum Seitenfaden.
#[derive(Clone)]
pub struct Seitenfaden {
    auftraege: mpsc::UnboundedSender<Auftrag>,
}

impl Seitenfaden {
    /// Startet den Faden.
    ///
    /// # Errors
    /// Wenn sich kein Faden oder keine Laufzeit anlegen lässt.
    pub fn starte() -> std::io::Result<Self> {
        let laufzeit = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let (auftraege, mut eingang) = mpsc::unbounded_channel::<Auftrag>();
        std::thread::Builder::new()
            .name("seiten".to_owned())
            .spawn(move || {
                laufzeit.block_on(async move {
                    while let Some((anfrage, weiter, zurueck)) = eingang.recv().await {
                        tokio::spawn(async move {
                            let _ = zurueck.send(zeichne(anfrage, weiter).await);
                        });
                    }
                });
            })?;
        Ok(Self { auftraege })
    }

    /// Middleware: Seiten (GET außer Server-Funktionen und Dateien) gehen an den Faden,
    /// alles andere läuft wie bisher.
    pub async fn leite(self, anfrage: Request, weiter: Next) -> Response {
        if !ist_seite(&anfrage) {
            return weiter.run(anfrage).await;
        }
        let (zurueck, antwort) = oneshot::channel();
        if let Err(mpsc::error::SendError((anfrage, weiter, _))) =
            self.auftraege.send((anfrage, weiter, zurueck))
        {
            // Der Faden ist weg: dann eben hier zeichnen.
            return weiter.run(anfrage).await;
        }
        // Bricht das Zeichnen ab, fällt der Rückkanal weg.
        antwort.await.unwrap_or_else(|_| fehlerseite())
    }
}

fn ist_seite(anfrage: &Request) -> bool {
    let pfad = anfrage.uri().path();
    anfrage.method() == Method::GET
        && !pfad.starts_with("/api/")
        && !pfad.starts_with("/pkg/")
        && pfad != "/editor.js"
}

/// Zeichnet die Seite und sammelt sie ganz, mit Zeitlimit.
async fn zeichne(anfrage: Request, weiter: Next) -> Response {
    let gesammelt = tokio::time::timeout(ZEITLIMIT, async move {
        let (teile, koerper) = weiter.run(anfrage).await.into_parts();
        axum::body::to_bytes(koerper, usize::MAX)
            .await
            .map(|bytes| Response::from_parts(teile, Body::from(bytes)))
    })
    .await;
    match gesammelt {
        Ok(Ok(antwort)) => antwort,
        Ok(Err(_)) | Err(_) => fehlerseite(),
    }
}

fn fehlerseite() -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        "<!DOCTYPE html><html lang=\"de\"><meta charset=\"utf-8\"><title>wirknetz</title>\
         <p>Die Seite konnte nicht gezeichnet werden. Bitte neu laden.</p></html>",
    )
        .into_response()
}
