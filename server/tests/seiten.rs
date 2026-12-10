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
use dienst::{Bestand, KeineAblage, Ordner, Quelle};
use protokoll::ModellName;
use tower::ServiceExt;

/// Sperre zwischen dem Bau eines Routers und dem Rendern von Seiten. Der Bau erzeugt mit
/// `generate_route_list` die Routenliste, indem er die Anwendung einmal rendert. Rendert zur
/// selben Zeit ein anderer Test eine Seite, kann deren Rendern für immer warten (beobachtet
/// in etwa jedem vierten parallelen Lauf). Der Server baut seinen Router einmal vor dem
/// ersten Horchen und ist davon nicht betroffen; nur parallele Tests bauen Router, während
/// andere Seiten rendern.
static BAU: tokio::sync::RwLock<()> = tokio::sync::RwLock::const_new(());

async fn anwendung(bestand: Bestand) -> axum::Router {
    let _bauen = BAU.write().await;
    let optionen = server::einstellungen(SocketAddr::from(([127, 0, 0, 1], 3000)), "target/site");
    server::anwendung(
        Arc::new(Ordner::aus_bestand(bestand, Box::new(KeineAblage))),
        optionen,
    )
}

async fn hole(app: axum::Router, adresse: &str) -> (StatusCode, String) {
    hole_mit(app, Request::get(adresse)).await
}

async fn hole_mit(
    app: axum::Router,
    anfrage: axum::http::request::Builder,
) -> (StatusCode, String) {
    let _rendern = BAU.read().await;
    let antwort = app
        .oneshot(anfrage.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = antwort.status();
    let text = to_bytes(antwort.into_body(), usize::MAX).await.unwrap();
    (status, String::from_utf8(text.to_vec()).unwrap())
}

/// Sichtbarer Text der Seite: ohne Marken und Skripte, Leerraum zusammengefasst.
fn klar(html: &str) -> String {
    let mut text = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(i) = rest.find('<') {
        text.push_str(&rest[..i]);
        text.push(' ');
        rest = &rest[i..];
        let ende = if rest.starts_with("<script") {
            rest.find("</script>")
                .map_or(rest.len(), |e| e + "</script>".len())
        } else {
            rest.find('>').map_or(rest.len(), |e| e + 1)
        };
        rest = &rest[ende..];
    }
    text.push_str(rest);
    let text = text
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&amp;", "&");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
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
    let app = anwendung(modelle()).await;
    let (status, text) = hole(app.clone(), "/").await;
    assert_eq!(status, StatusCode::OK);
    assert!(text.contains("messgeraet") && text.contains("messgeraet_nachweise"));

    let (status, text) = hole(app.clone(), "/modell/messgeraet").await;
    assert_eq!(status, StatusCode::OK);
    // Die Fragen-Werkbank: Kopf mit den Ergebnissen, Frage links, Werkzeuge rechts, die
    // Ebene (seit PR 90 statt des Bilds der Frage) als Reiter der Mitte.
    for teil in [
        "class=\"ergebniskopf\"",
        "data-werkzeug=\"einfluss\"",
        "data-ansicht=\"ebene\"",
    ] {
        assert!(text.contains(teil), "{teil} fehlt");
    }

    let (status, text) = hole(app.clone(), "/modell/gibt_es_nicht").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(text.contains("gibt_es_nicht"), "Meldung zum Modell fehlt");

    let (status, _) = hole(app.clone(), "/modell/gibt_es_nicht/abgleich").await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Die vom Server gelieferte Seite enthält die Antwort bereits: eps = 1.005e-3.
    let (status, text) = hole(app, FRAGE_A).await;
    assert_eq!(status, StatusCode::OK);
    assert!(klar(&text).contains("eps 0,001005"), "Wert von eps fehlt");
    assert!(text.contains("Spannungsnachweis"));
}

/// Die Sprache kommt aus dem Cookie, sonst aus der Browsersprache, sonst Deutsch; sie gilt
/// für Seite, Zahlen und Meldungen des Dienstes.
#[tokio::test]
async fn seite_in_der_gewaehlten_sprache() {
    let app = anwendung(modelle()).await;
    let (_, text) = hole(app.clone(), FRAGE_A).await;
    assert!(text.contains("<html lang=\"de\""));
    assert!(klar(&text).contains("eps 0,001005"));

    let englisch = Request::get(FRAGE_A).header("accept-language", "en-US,en;q=0.9");
    let (status, text) = hole_mit(app.clone(), englisch).await;
    assert_eq!(status, StatusCode::OK);
    assert!(text.contains("<html lang=\"en\""));
    assert!(
        klar(&text).contains("eps 0.001005"),
        "Dezimalpunkt im Englischen"
    );

    let cookie = Request::get(FRAGE_A)
        .header("accept-language", "en")
        .header("cookie", "a=b; wirknetz_sprache=de");
    let (_, text) = hole_mit(app.clone(), cookie).await;
    assert!(
        text.contains("<html lang=\"de\""),
        "Cookie vor Browsersprache"
    );

    let fehlt = Request::get("/modell/gibt_es_nicht").header("cookie", "wirknetz_sprache=en");
    let (status, text) = hole_mit(app, fehlt).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(
        !klar(&text).contains("Modell"),
        "Meldung des Dienstes auf Englisch: {text}"
    );
}

/// Zweite Stufe des Getriebes aus Teilen: erste Stufe aus `AP2_Stufe1`, gesucht `s2.sigH1`.
const KETTE_S2: &str = "/modell/getriebe_kette?bekannt=s1.T:205.0593&bekannt=s1.n:25\
    &bekannt=s1.z1:21&bekannt=s1.z2:60&bekannt=s1.m:0.003&bekannt=s1.a:0.125&bekannt=s1.bw:0.035\
    &bekannt=s1.KHb:1.7&bekannt=s1.fK:290.58&bekannt=alpha:0.3490658503988659&bekannt=KA:1.1\
    &bekannt=ZE:0.1898&bekannt=sigHzul:1200&bekannt=x_max:1.5&bekannt=s2.T:585.9&bekannt=s2.z1:21\
    &bekannt=s2.z2:60&bekannt=s2.m:0.004&bekannt=s2.a:0.165&bekannt=s2.bw:0.045&bekannt=s2.KHb:1.7\
    &bekannt=s2.fK:290.58&gesucht=s2.sigH1&start=AP2_Stufe1";

#[tokio::test]
async fn teile_in_uebersicht_und_antwort() {
    let app = anwendung(modelle()).await;
    let (status, text) = hole(app.clone(), KETTE_S2).await;
    assert_eq!(status, StatusCode::OK);
    // Antwort im HTML, der Pfad abgesetzt vor dem Namen im Baustein.
    assert!(
        text.contains(r#"<span class="pfad">s2.</span>sigH1</span>"#)
            && klar(&text).contains("s2. sigH1 1305 MPa"),
        "Antwort zu s2.sigH1 fehlt"
    );
    // Beide Teile in der Übersicht.
    let uebersicht = text.split("teile-uebersicht").nth(1).unwrap();
    for teil in ["Größen von s1 suchen", "Größen von s2 suchen"] {
        assert!(uebersicht.contains(teil), "{teil} fehlt");
    }
    // Das Blockbild mit seinen Kästen ist seit PR 90 der Ebene gewichen, die der Browser
    // zeichnet; im HTML steht ihr Reiter.
    assert!(text.contains("data-ansicht=\"ebene\""));
}

/// Fall 2 mit Vorzeichen: `AP2_Stufe1` mit z2 = 70 und m = 0.00275, gesucht `xs` und `x2`.
const VORZEICHEN: &str = "/modell/getriebestufe_vorzeichen?bekannt=T:205.0593&bekannt=n:25\
    &bekannt=z1:21&bekannt=z2:70&bekannt=m:0.00275&bekannt=a:0.125&bekannt=bw:0.035\
    &bekannt=alpha:0.3490658503988659&bekannt=KA:1.1&bekannt=KHb:1.7&bekannt=fK:290.58\
    &bekannt=ZE:0.1898&bekannt=sigHzul:1200&bekannt=x_max:1.5&bekannt=x_min:-0.3\
    &gesucht=xs&gesucht=x2&nachweis=Unterschnitt%20Rad&start=AP2_Stufe1";

#[tokio::test]
async fn groessen_mit_vorzeichen() {
    let app = anwendung(modelle()).await;
    let (status, text) = hole(app.clone(), VORZEICHEN).await;
    assert_eq!(status, StatusCode::OK);
    // Negative Werte, ein Satz der Form „Einheiten je relativ“ über a.
    let sichtbar = klar(&text);
    for teil in ["xs -0,04528", "x2 -0,2567"] {
        assert!(sichtbar.contains(teil), "{teil} fehlt");
    }
    assert!(
        text.contains("1 % mehr Achsabstand (a) gibt Summe der Profilverschiebungen (xs) um "),
        "Satz fehlt"
    );
    assert!(!text.contains("noch nicht"), "Platzhalter in der Antwort");
    // Der gewählte Nachweis zeigt seinen Abstand und die Grenze je Eingang.
    let (status, text) = hole(app, &format!("{VORZEICHEN}&auswahl=n:Unterschnitt%20Rad")).await;
    assert_eq!(status, StatusCode::OK);
    for teil in ["Abstand 0.04325, erfüllt", "Grenze bei x_min = -0.2567"] {
        assert!(text.contains(teil), "{teil} fehlt");
    }
}

#[tokio::test]
async fn kette_mit_100_000_bloecken_bleibt_klein() {
    let mut kette = String::from("quantity x0 [1]\n");
    for i in 1..=33_334 {
        let p = i - 1;
        writeln!(
            kette,
            "quantity x{i} [1]\nquantity y{i} [1]\nquantity z{i} [1]"
        )
        .unwrap();
        writeln!(kette, "block R{i}a: y{i}*z{i} = 2*x{p}").unwrap();
        writeln!(kette, "block R{i}b: z{i} = y{i} + x{i}").unwrap();
        writeln!(kette, "block R{i}c: 2*x{i}*y{i} = z{i}").unwrap();
    }
    let app = anwendung(Bestand::aus_quellen([(
        ModellName::neu("kette"),
        Quelle::Text(kette),
    )]))
    .await;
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

/// Fall 1 aus M5 über die Adresse: Die Seite kommt mit Vorschlag, Freiheiten, Zeilen und
/// Bild schon vom Server.
const ABGLEICH: &str = "/modell/messgeraet_feld/abgleich?reihe=Feld_ab_zwei\
    &eingestellt=last&gemessen=U&fest=L:0.2&fest=c:0.01&fest=b:0.076&fest=h:0.0133\
    &fest=gE:9.81&frei=kd:1000&frei=E:3e9";

#[tokio::test]
async fn abgleichseite() {
    let app = anwendung(modelle()).await;
    let (status, text) = hole(app.clone(), "/modell/messgeraet_feld/abgleich").await;
    assert_eq!(status, StatusCode::OK);
    for teil in ["<h2>Eingabe</h2>", "Feld_gewichtet", "Noch kein Abgleich"] {
        assert!(text.contains(teil), "{teil} fehlt");
    }

    let (status, text) = hole(app, ABGLEICH).await;
    assert_eq!(status, StatusCode::OK);
    for teil in [
        "Vorschlag aus den Daten",
        "schwach, etwa",
        "Freiheiten",
        "Als Frage öffnen",
        "<polyline",
    ] {
        assert!(text.contains(teil), "{teil} fehlt");
    }
}

#[tokio::test]
async fn arbeitsseite_mit_verlauf() {
    let app = anwendung(modelle()).await;
    let (status, text) = hole(app.clone(), FRAGE_A).await;
    assert_eq!(status, StatusCode::OK);
    // Ohne Wahl ein Hinweis, wie man zu einem Verlauf kommt.
    assert!(
        text.contains("Für einen Verlauf eine bekannte Größe wählen"),
        "Hinweis auf den Verlauf fehlt"
    );
    assert!(!text.contains("verlauf-bild"), "Bild ohne Wahl");

    let (status, text) = hole(app, &format!("{FRAGE_A}&verlauf=eps:S")).await;
    assert_eq!(status, StatusCode::OK);
    for teil in [
        "Über S",
        "verlauf-bild",
        "class=\"kurzform\"",
        "class=\"tragweite\"",
        "class=\"uebergang\"",
        "Spannungsnachweis: Auslastung 1 bei Faktor",
        "verlauf-zahlen",
    ] {
        assert!(text.contains(teil), "{teil} fehlt");
    }
}

#[tokio::test]
async fn namen_mit_umlauten() {
    let app = anwendung(modelle()).await;
    let (status, _) = hole(app.clone(), "/modell/messger%C3%A4t_umlaute").await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = hole(app.clone(), "/modell/messger%C3%A4t_gibt_es_nicht").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let adresse = "/modell/messger%C3%A4t_umlaute?bekannt=S:50e3&bekannt=L:0.2&bekannt=c:0.01\
        &bekannt=b:0.076&bekannt=R%C3%BCckenh%C3%B6he:0.0133&bekannt=E:210e9\
        &bekannt=%CF%81:7850&bekannt=%CF%83_zul:250e6&bekannt=b_min:0.030&gesucht=%CE%B5\
        &nachweis=Spannungsnachweis&start=Bezug";
    let (status, text) = hole(app.clone(), adresse).await;
    assert_eq!(status, StatusCode::OK);
    assert!(klar(&text).contains("ε 0,001005"), "Antwort fehlt");
    let (status, text) = hole(
        app,
        &format!("{adresse}&verlauf=%CE%B5:R%C3%BCckenh%C3%B6he"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(text.contains("Über Rückenhöhe"), "Verlauf fehlt");
}

#[tokio::test]
async fn zusatzblock_in_der_adresse() {
    let app = anwendung(modelle()).await;
    let adresse = "/modell/messgeraet_nachweise?bekannt=S:50e3&bekannt=L:0.2&bekannt=c:0.01\
        &bekannt=b:0.076&bekannt=h:0.0133&bekannt=E:210e9&bekannt=rho:7850&gesucht=eps\
        &zusatz=Probe%3A%20eps*E%20%3C%3D%20200e6&nachweis=Probe&start=Bezug";
    let (status, text) = hole(app, adresse).await;
    assert_eq!(status, StatusCode::OK);
    assert!(klar(&text).contains("eps 0,001005"), "Antwort fehlt");
    assert!(
        text.contains("Probe: eps*E &lt;= 200e6"),
        "Zusatzblock fehlt"
    );
    assert!(text.contains(">Zusatz</span>"), "Etikett fehlt");
    assert!(text.contains("verletzt"), "Nachweis fehlt");
}

const GERADE: &str = "/modell/getriebestufe_gerade?bekannt=T:205.0593&bekannt=n:25&bekannt=z1:21\
    &bekannt=z2:60&bekannt=m:0.003&bekannt=a:0.125&bekannt=bw:0.035\
    &bekannt=alpha:0.3490658503988659&bekannt=KA:1.1&bekannt=KHb:1.7&bekannt=fK:290.58\
    &bekannt=ZE:0.1898&bekannt=sigHzul:1200&bekannt=x_max:1.5&gesucht=sigH1&start=AP2_Stufe1";

#[tokio::test]
async fn rechengang_aufgeklappt() {
    let app = anwendung(modelle()).await;
    let (status, text) = hole(app.clone(), GERADE).await;
    assert_eq!(status, StatusCode::OK);
    assert!(text.contains("Rechengang von sigH1"), "Rechengang fehlt");
    assert!(
        !text.contains("acos("),
        "Rechengang zugeklappt schon gerechnet"
    );

    let (status, text) = hole(app, &format!("{GERADE}&gang=sigH1")).await;
    assert_eq!(status, StatusCode::OK);
    for teil in [
        "atw = acos(m*(z1 + z2)*cos(alpha)/(2*a))",
        "zu groß",
        "sigH1 ≈ ",
        "class=\"berechnet\"",
        "gilt auf dem Ast dieses Arbeitspunkts",
    ] {
        assert!(text.contains(teil), "{teil} fehlt");
    }
}

const TABELLEN: &str = "/modell/getriebestufe_tabellen?bekannt=T:205.0593&bekannt=n:25\
    &bekannt=z1:21&bekannt=z2:60&bekannt=m:0.003&bekannt=a:0.125&bekannt=bw:0.035\
    &bekannt=alpha:0.3490658503988659&bekannt=KA:1.1&bekannt=KHb:1.7&bekannt=K:174\
    &bekannt=ZE:0.1898&gesucht=sigH1&start=AP2_Stufe1";

#[tokio::test]
async fn faelle_mit_aktivem_fall_und_grenzabstand() {
    let app = anwendung(modelle()).await;
    let (status, text) = hole(app, &format!("{TABELLEN}&fall=Linienlastfaktor")).await;
    assert_eq!(status, StatusCode::OK);
    for teil in [
        "<h3>Fälle</h3>",
        "upto 200",
        "fF = 1.67",
        "Wechsel zu „upto 100“ bei bw mal ",
        "„upto 200“ endet bei bw mal ",
        "linienlast &lt;= 200",
        "<table class=\"stufen\">",
    ] {
        assert!(text.contains(teil), "{teil} fehlt");
    }
}

const KRAN_FRUEH: &str = "/modell/kran_frueh?bekannt=Q:10000&bekannt=L:22&bekannt=HK:1\
    &bekannt=v_h:0.13&bekannt=H_max:2&bekannt=R_zul:80000&bekannt=h:1&bekannt=b:0.5\
    &bekannt=t_w:0.005757585914120929&bekannt=t_f:0.0058645107948606685&bekannt=a:2\
    &bekannt=sig_y:235000000&bekannt=n_R:1.0849336447381461&bekannt=D_R:0.4\
    &gesucht=eta_sig&gesucht=m_ges&start=Beispielkran";

#[tokio::test]
async fn fruehe_auslegung_mit_und_ohne_zahl() {
    let app = anwendung(modelle()).await;
    let (status, text) = hole(app, KRAN_FRUEH).await;
    assert_eq!(status, StatusCode::OK);
    assert!(klar(&text).contains("m_ges ≈ 4"), "m_ges fehlt");
    for teil in [
        "Näherung um den Punkt Beispielkran, über Stärke-Blöcke: ",
        "Katzmasse",
        "keine Zahl, weil: ",
        "gegenläufig",
        "Widerstandsmoment",
        "<h3>Was fehlt für Zahlen</h3>",
    ] {
        assert!(text.contains(teil), "{teil} fehlt");
    }
}

/// Kran mit Katalog (M14 Teil B): die Wahl aus dem Punkt steht in der Seite, die
/// aufgeklappte Nachbarwahl kommt mit den anderen Zeilen und ihren Kosten.
const KRAN_KATALOG: &str = "/modell/kran_katalog?bekannt=Q:10000&bekannt=L:22&bekannt=h:1\
    &bekannt=b:0.5&bekannt=t_w:0.005757585914120929&bekannt=t_f:0.0058645107948606685\
    &bekannt=R_zul:80000&bekannt=n_R:2&nachweis=Radlast%20zulaessig\
    &gesucht=eta_R&gesucht=K&start=Beispielkran";

#[tokio::test]
async fn katalog_mit_wahl_und_nachbarwahl() {
    let app = anwendung(modelle()).await;
    let (status, text) = hole(app.clone(), KRAN_KATALOG).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        klar(&text).contains("Diskrete Wahlen: Werkstoff: S235"),
        "Wahl fehlt"
    );
    assert!(
        text.contains("Was die Nachbarwahl ändert"),
        "Abschnitt fehlt"
    );
    assert!(
        !text.contains("Werkstoff: S355 übernehmen"),
        "zugeklappt schon gerechnet"
    );

    let (status, text) = hole(app, &format!("{KRAN_KATALOG}&nachbar=Werkstoff")).await;
    assert_eq!(status, StatusCode::OK);
    for teil in [
        "Werkstoff: S355 übernehmen",
        "Werkstoff: S460 übernehmen",
        "4085",
        "4778",
    ] {
        assert!(text.contains(teil), "{teil} fehlt");
    }
}

/// Kran mit der Suche nach dem leichtesten Entwurf (M15 Teil B): der Vorschlag mit der
/// Masse des Kerns steht über der Antwort, bindende Nachweise mit ihrem Preis.
const KRAN_BESTES: &str = "/modell/kran_zahlen?bekannt=Q:10000&bekannt=L:22&bekannt=HK:1\
    &bekannt=v_h:0.13&bekannt=R_zul:80000&bekannt=sig_y:235e6&bekannt=h:1.2&bekannt=b:0.5\
    &bekannt=a:2&bekannt=t_w:0.0075&bekannt=t_f:0.008&bekannt=n_R:2&gesucht=m_ges\
    &nachweis=Nachweis%20Spannung&nachweis=Nachweis%20Durchbiegung\
    &nachweis=Nachweis%20Beulen&nachweis=Nachweis%20Radlast&start=Beispielkran\
    &ziel=m_ges:kleinstes&variiert=h&variiert=b&variiert=t_w&variiert=t_f";

#[tokio::test]
async fn bestes_als_vorschlag() {
    let app = anwendung(modelle()).await;
    let (status, text) = hole(app.clone(), &format!("{KRAN_BESTES}&suche=1")).await;
    assert_eq!(status, StatusCode::OK);
    for teil in [
        "Vorschlag: m_ges (Gesamtmasse) 5990 kg → 4991 kg (−16,7 %)",
        "Bestes von 17 Starts, alle enden beim selben Ziel.",
        "<span class=\"beschreibung\">Trägerhöhe</span>",
        "<table class=\"frei\">",
        "bindet: 1 % mehr Grenze gibt ",
        "% weniger Gesamtmasse (m_ges)",
        "als Arbeitspunkt übernehmen",
    ] {
        assert!(text.contains(teil), "{teil} fehlt");
    }

    // Ohne `suche` bleibt die Vorgabe in der Frage, gerechnet wird nur die Antwort.
    let (status, text) = hole(app, KRAN_BESTES).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        klar(&text).contains("Gesamtmasse m_ges 5990 kg"),
        "Antwort fehlt"
    );
    assert!(!text.contains("Vorschlag: "), "ohne suche gerechnet");
}

#[tokio::test]
async fn hinweis_auf_den_letzten_guten_stand() {
    let klein = "quantity a [m]\nquantity b [m]\nblock B: b = 2*a\n";
    let ordner = Ordner::aus_bestand(
        Bestand::aus_quellen([(ModellName::neu("klein"), Quelle::Text(klein.to_owned()))]),
        Box::new(KeineAblage),
    );
    let adresse = "/modell/klein?bekannt=a:3&gesucht=b";
    let hinweis = "Die Datei hat Fehler; gerechnet ist der letzte Stand ohne Fehler";
    let app = {
        let _bauen = BAU.write().await;
        let optionen =
            server::einstellungen(SocketAddr::from(([127, 0, 0, 1], 3000)), "target/site");
        let ordner = Arc::new(ordner);
        // Ein Fehler von außen: gerechnet wird weiter auf dem letzten guten Stand.
        ordner
            .von_aussen(
                &protokoll::DateiPfad::neu("klein.wn").unwrap(),
                Some(Quelle::Text(klein.replace("2*a", "7*"))),
            )
            .unwrap();
        server::anwendung(ordner, optionen)
    };
    let (status, text) = hole(app, adresse).await;
    assert_eq!(status, StatusCode::OK);
    assert!(text.contains(hinweis), "Hinweis fehlt");
    assert!(text.contains("klein.wn, Zeile 3"), "Stelle fehlt");
    // Ohne Fehler kein Hinweis.
    let (_, text) = hole(anwendung(modelle()).await, FRAGE_A).await;
    assert!(!text.contains(hinweis));
}
