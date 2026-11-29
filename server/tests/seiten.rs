//! Seiten über den axum-Router, ohne Browser und ohne Netz.
#![expect(
    clippy::unwrap_used,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::fmt::Write as _;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use dienst::{Bestand, Quelle};
use protokoll::ModellName;
use tower::ServiceExt;

fn anwendung(bestand: Bestand) -> axum::Router {
    let optionen = server::einstellungen(SocketAddr::from(([127, 0, 0, 1], 3000)), "target/site");
    server::anwendung(Arc::new(bestand), optionen)
}

async fn hole(app: axum::Router, adresse: &str) -> (StatusCode, String) {
    let antwort = app
        .oneshot(Request::get(adresse).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = antwort.status();
    let text = to_bytes(antwort.into_body(), usize::MAX).await.unwrap();
    (status, String::from_utf8(text.to_vec()).unwrap())
}

fn modelle() -> Bestand {
    let verzeichnis = Path::new(env!("CARGO_MANIFEST_DIR")).join("../modelle");
    server::lade_modelle(&verzeichnis).unwrap()
}

/// Frage A aus M3 als Adresse.
const FRAGE_A: &str = "/modell/messgeraet_nachweise?bekannt=S:50e3&bekannt=L:0.2&bekannt=c:0.01\
    &bekannt=b:0.076&bekannt=h:0.0133&bekannt=E:210e9&bekannt=rho:7850\
    &bekannt=sig_zul:250e6&bekannt=b_min:0.030&gesucht=eps&gesucht=N\
    &nachweis=Spannungsnachweis&start=Bezug";

#[tokio::test]
async fn modellliste_und_arbeitsseite() {
    let app = anwendung(modelle());
    let (status, text) = hole(app.clone(), "/").await;
    assert_eq!(status, StatusCode::OK);
    assert!(text.contains("messgeraet") && text.contains("messgeraet_nachweise"));

    let (status, text) = hole(app.clone(), "/modell/messgeraet").await;
    assert_eq!(status, StatusCode::OK);
    for ueberschrift in ["<h2>Frage</h2>", "<h2>Antwort</h2>", "<h2>Blockbild</h2>"] {
        assert!(text.contains(ueberschrift), "{ueberschrift} fehlt");
    }

    let (status, text) = hole(app.clone(), "/modell/gibt_es_nicht").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(text.contains("gibt_es_nicht"), "Meldung zum Modell fehlt");

    // Die vom Server gelieferte Seite enthält die Antwort bereits: eps = 1.005e-3.
    let (status, text) = hole(app, FRAGE_A).await;
    assert_eq!(status, StatusCode::OK);
    assert!(text.contains("eps = 0.001005"), "Wert von eps fehlt");
    assert!(text.contains("Spannungsnachweis"));
}

#[tokio::test]
async fn kette_mit_100_000_bloecken_bleibt_klein() {
    let mut kette = String::from("groesse x0 [1]\n");
    for i in 1..=33_334 {
        let p = i - 1;
        writeln!(
            kette,
            "groesse x{i} [1]\ngroesse y{i} [1]\ngroesse z{i} [1]"
        )
        .unwrap();
        writeln!(kette, "block R{i}a: y{i}*z{i} = 2*x{p}").unwrap();
        writeln!(kette, "block R{i}b: z{i} = y{i} + x{i}").unwrap();
        writeln!(kette, "block R{i}c: 2*x{i}*y{i} = z{i}").unwrap();
    }
    let app = anwendung(Bestand::aus_quellen([(
        ModellName::neu("kette"),
        Quelle::Text(kette),
    )]));
    for adresse in [
        "/modell/kette",
        "/modell/kette?bekannt=x100:1&gesucht=x166",
        "/modell/kette?bekannt=x0:1&gesucht=x33334",
    ] {
        let t = Instant::now();
        let (status, text) = hole(app.clone(), adresse).await;
        assert_eq!(status, StatusCode::OK);
        assert!(text.len() < 200_000, "{adresse}: {} Bytes", text.len());
        println!(
            "{adresse}: {} Bytes HTML in {:.2?}",
            text.len(),
            t.elapsed()
        );
    }
}
