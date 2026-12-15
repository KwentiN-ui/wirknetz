//! Die Codeansicht als Bauteil: Kopf (Datei, Speicherzustand, Formatieren, Kurzreferenz),
//! Hinweise (leer, Entwurf, veraltet) und der Editor. Laden, Speichern nach der
//! Tipp-Pause, Nachziehen bei Änderungen auf der Platte; die Entscheidungen stehen als
//! reine Funktionen in [`super::sitzung`].

use std::sync::Arc;

use dienst::Ordner;
use dioxus::prelude::*;
use protokoll::{
    BausteinName, Befehl, DateiPfad, DateiText, Ebenenwahl, Gesetzt, PruefAnfrage, SetzAnfrage,
    TextAnfrage, UebersichtAnfrage,
};

use super::Codestand;
use super::ablage;
use super::bruecke::{Editor, Editorbefehl, Editorereignis};
use super::kurzreferenz::Kurzreferenz;
use super::sitzung::{
    Entwurf, Entwurfsfund, NachNeuemStand, Sitzung, editormeldungen, entwurf_beim_laden,
    nach_neuem_stand, woerter, zeile_der_ebene,
};
use crate::aendern::{Ziel, fuehre};
use crate::arbeit::im_hintergrund;
use crate::fenster::Fensterzustand;
use crate::projekt::{Offen, Projekt};

/// Die Codeansicht der offenen Datei.
#[component]
pub fn Codeansicht() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let offen = fenster.projekt.read().offen().cloned();
    let Some(Offen {
        projekt,
        datei: Some(datei),
    }) = offen
    else {
        return rsx! {
            p { class: "leer", {t!("Oben eine Datei wählen.", "Choose a file at the top.")} }
        };
    };
    // Je Datei ein eigener Editor (eigenes Rückgängig); `key` wirkt nur in einer Liste.
    rsx! {
        for (p , d) in std::iter::once((projekt, datei)) {
            Codedatei { key: "{d}", projekt: p, datei: d }
        }
    }
}

/// Was die Arbeitsschritte der Codeansicht brauchen.
#[derive(Clone)]
struct Lage {
    fenster: Fensterzustand,
    projekt: Arc<Projekt>,
    datei: DateiPfad,
    /// Lesefehler der Datei (gehört zur Ansicht).
    ladefehler: Signal<Option<String>>,
}

impl Lage {
    fn code(&self) -> Codestand {
        self.fenster.code
    }

    fn ordner(&self) -> Arc<Ordner> {
        Arc::clone(&self.projekt.ordner)
    }

    fn sende(&self, befehl: Editorbefehl) {
        let mut befehle = self.code().befehle;
        befehle.write().push(befehl);
    }

    /// Die Sitzung gehört zu dieser Datei.
    fn eigene(&self) -> Option<Sitzung> {
        self.code()
            .sitzung
            .peek()
            .as_ref()
            .filter(|s| s.datei == self.datei)
            .cloned()
    }
}

/// Der Editor einer Datei mit Kopf und Hinweisen.
#[component]
fn Codedatei(projekt: Arc<Projekt>, datei: DateiPfad) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let code = fenster.code;
    let ladefehler = use_signal(|| None::<String>);
    let mut bereit = use_signal(|| false);
    let lage = Lage {
        fenster,
        projekt: Arc::clone(&projekt),
        datei: datei.clone(),
        ladefehler,
    };
    // Beim Anlegen: Befehle an einen früheren Editor verfallen; ein anderes Projekt
    // beginnt ohne Sitzung.
    use_hook({
        let projekt = Arc::clone(&projekt);
        move || {
            let Codestand {
                mut befehle,
                projekt: mut von,
                mut sitzung,
                mut fund,
                ..
            } = code;
            befehle.write().clear();
            if !std::sync::Weak::ptr_eq(&von.peek(), &Arc::downgrade(&projekt)) {
                von.set(Arc::downgrade(&projekt));
                sitzung.set(None);
                fund.set(None);
            }
        }
    });
    // Neuer Stand des Ordners (Platte, Bild, andere Fenster): nachziehen.
    {
        let lage = lage.clone();
        use_effect(move || {
            let neu = (fenster.stand)();
            if *bereit.peek() {
                neuer_stand(&lage, neu);
            }
        });
    }
    // Ein Sprung (von einer Meldung oder beim Öffnen), sobald der Text der Datei steht.
    {
        let datei = datei.clone();
        use_effect(move || {
            let Codestand {
                mut sprung,
                sitzung,
                mut befehle,
                ..
            } = code;
            let Some(zeile) = sprung() else {
                return;
            };
            let geladen = sitzung.read().as_ref().is_some_and(|s| s.datei == datei);
            if bereit() && geladen {
                sprung.set(None);
                befehle.write().push(Editorbefehl::Springe(zeile));
            }
        });
    }
    let bei_ereignis = {
        let lage = lage.clone();
        move |e: Editorereignis| match e {
            Editorereignis::Bereit => {
                bereit.set(true);
                beginne(&lage);
            }
            Editorereignis::Pause(text) => setze(&lage, text),
            Editorereignis::Marke(zeile) => {
                let mut marke = code.marke;
                marke.set(Some(zeile));
            }
            Editorereignis::Umbenennen {
                zeile,
                spalte,
                alt,
                neu,
            } => umbenennen(&lage, zeile, spalte, &alt, neu),
            Editorereignis::Fehlt => {
                let mut f = lage.ladefehler;
                f.set(Some(
                    t!(
                        "Der Editor ließ sich nicht anlegen.",
                        "The editor could not be created."
                    )
                    .to_owned(),
                ));
            }
        }
    };
    let referenz = (code.referenz)();
    rsx! {
        div { class: "code",
            Codekopf { lage: lage.clone() }
            div { class: "code-rumpf",
                Editor {
                    datei: datei.clone(),
                    befehle: code.befehle,
                    onereignis: bei_ereignis,
                }
                if referenz {
                    Kurzreferenz { einfuegen: move |text: String| {
                        let mut befehle = code.befehle;
                        befehle.write().push(Editorbefehl::Einfuegen(text));
                    } }
                }
            }
        }
    }
}

impl PartialEq for Lage {
    fn eq(&self, anderes: &Self) -> bool {
        Arc::ptr_eq(&self.projekt, &anderes.projekt) && self.datei == anderes.datei
    }
}

/// Kopfzeile: Datei, Speicherzustand, Knöpfe, Hinweise.
#[component]
fn Codekopf(lage: Lage) -> Element {
    let code = lage.code();
    let sitzung = code.sitzung.read();
    let eigene = sitzung.as_ref().filter(|s| s.datei == lage.datei);
    let (zustand, klasse) = match eigene {
        None => (t!("lade …", "loading …").to_owned(), "speicher"),
        Some(s) if s.zustand.gut() => (s.zustand.text(), "speicher gut"),
        Some(s) => (s.zustand.text(), "speicher schlecht"),
    };
    let veraltet = eigene.is_some_and(|s| s.zustand == super::sitzung::Speicherzustand::Veraltet);
    let leer = eigene.is_some_and(|s| s.getippt.trim().is_empty());
    let fund = (code.fund)();
    let von_frueher = matches!(fund, Some(Entwurfsfund::VonFrueher(_)));
    let mut referenz = code.referenz;
    let mut metadaten_zu = code.metadaten_zu;
    let l0 = lage.clone();
    let (l1, l2, l3, l4, l5) = (
        lage.clone(),
        lage.clone(),
        lage.clone(),
        lage.clone(),
        lage.clone(),
    );
    rsx! {
        div { class: "code-kopf",
            span { class: "code-datei", "{lage.datei}" }
            span { class: "{klasse}", "{zustand}" }
            button {
                r#type: "button",
                class: "klein format-knopf",
                title: t!(
                    "Text formatieren: Einrückung, Spalten, Leerraum (auch Umschalt+Alt+F, Strg+S und beim Verlassen des Editors)",
                    "Format text: indentation, columns, whitespace (also Shift+Alt+F, Ctrl+S and when leaving the editor)"
                ),
                onclick: move |_| l1.sende(Editorbefehl::Formatieren),
                {t!("Formatieren", "Format")}
            }
            button {
                r#type: "button",
                class: if metadaten_zu() { "klein aktiv" } else { "klein" },
                title: t!(
                    "Platz (@ x, y) und Metadaten ({…}) am Zeilenende einklappen",
                    "Fold position (@ x, y) and metadata ({…}) at the end of lines"
                ),
                onclick: {
                    let l = l0;
                    move |_| {
                        let neu = !metadaten_zu();
                        metadaten_zu.set(neu);
                        l.sende(Editorbefehl::Metadaten(neu));
                    }
                },
                {t!("Metadaten einklappen", "Fold metadata")}
            }
            button {
                r#type: "button",
                class: if referenz() { "klein aktiv" } else { "klein" },
                title: t!(
                    "Kurzreferenz des Textformats ein- oder ausblenden",
                    "Show or hide the quick reference of the text format"
                ),
                onclick: move |_| referenz.set(!referenz()),
                {t!("Kurzreferenz", "Quick reference")}
            }
        }
        if leer {
            div { class: "code-hinweis", role: "status",
                {t!(
                    "Die Datei ist leer. Ein Modell besteht aus Größen, Blöcken (Gleichungen, Nachweisen) und Punkten; die Kurzreferenz zeigt alle Zeilen. ",
                    "The file is empty. A model consists of quantities, blocks (equations, checks) and points; the quick reference shows all lines. "
                )}
                button {
                    r#type: "button",
                    class: "klein primaer",
                    onclick: move |_| {
                        let text = protokoll::kurzreferenz::GERUEST
                            .in_sprache(crate::sprache::aktuell())
                            .to_owned();
                        wiederherstellen(&l2, text);
                    },
                    {t!("Gerüst eines Modells einfügen", "Insert a model skeleton")}
                }
            }
        }
        match fund {
            Some(Entwurfsfund::Wiederhergestellt) => rsx! {
                div { class: "code-hinweis", role: "status",
                    {t!("Ungespeicherter Entwurf von vorhin wiederhergestellt. ", "Unsaved draft from earlier restored. ")}
                    button {
                        r#type: "button",
                        class: "klein",
                        onclick: move |_| {
                            let mut f = code.fund;
                            f.set(None);
                        },
                        {t!("behalten", "keep")}
                    }
                    button {
                        r#type: "button",
                        class: "klein",
                        onclick: move |_| verwerfen(&l3),
                        {t!("verwerfen, gespeicherten Text zeigen", "discard, show saved text")}
                    }
                }
            },
            Some(Entwurfsfund::Angeboten(text) | Entwurfsfund::VonFrueher(text)) => rsx! {
                div { class: "code-hinweis", role: "status",
                    if von_frueher {
                        {t!(
                            "Es gibt einen ungespeicherten Entwurf aus einer früheren Sitzung. ",
                            "There is an unsaved draft from an earlier session. "
                        )}
                    } else {
                        {t!(
                            "Es gibt einen ungespeicherten Entwurf von vorhin; die Datei wurde seitdem geändert. ",
                            "There is an unsaved draft from earlier; the file has changed since. "
                        )}
                    }
                    button {
                        r#type: "button",
                        class: "klein",
                        onclick: move |_| {
                            let mut f = code.fund;
                            f.set(None);
                            wiederherstellen(&l3, text.clone());
                        },
                        {t!("Entwurf öffnen", "Open draft")}
                    }
                    button {
                        r#type: "button",
                        class: "klein",
                        onclick: move |_| verwerfen(&l4),
                        {t!("verwerfen", "discard")}
                    }
                }
            },
            None => rsx! {},
        }
        if veraltet {
            div { class: "veraltet-hinweis", role: "status",
                {t!(
                    "Die Datei wurde geändert, seit dieser Text geladen wurde. ",
                    "The file has changed since this text was loaded. "
                )}
                button {
                    r#type: "button",
                    class: "klein",
                    onclick: {
                        let l = l5.clone();
                        move |_| lade(&l, false)
                    },
                    {t!("neu laden", "reload")}
                }
                button {
                    r#type: "button",
                    class: "klein",
                    onclick: move |_| behalten(&l5),
                    {t!("meinen Text behalten und erneut prüfen", "keep my text and check again")}
                }
            }
        }
        if let Some(f) = (lage.ladefehler)() {
            p { class: "meldung fehler", "{f}" }
        }
    }
}

/// Der Editor steht: Text der Sitzung zeigen, wenn sie zu dieser Datei gehört (Wechsel
/// von Ansicht oder Sprache), sonst die Datei laden.
fn beginne(lage: &Lage) {
    lage.sende(Editorbefehl::Metadaten(*lage.code().metadaten_zu.peek()));
    let Some(s) = lage.eigene() else {
        lade(lage, false);
        return;
    };
    lage.sende(Editorbefehl::Text {
        text: s.getippt.clone(),
        behalten: false,
    });
    lage.sende(Editorbefehl::Meldungen(editormeldungen(
        &s.getippt,
        &lage.datei,
        &s.meldungen,
    )));
    lage.sende(Editorbefehl::Woerter(s.woerter));
    neuer_stand(lage, *lage.fenster.stand.peek());
}

/// Die innerste offene Ebene (ihr Baustein), um beim Öffnen dorthin zu springen.
fn offene_ebene(fenster: &Fensterzustand) -> Option<BausteinName> {
    fenster
        .ebene
        .peek()
        .ort
        .glieder()
        .last()
        .map(|g| g.baustein.clone())
}

/// Lädt die Datei. `behalten`: derselbe Editor, Schreibmarke bleiben (neuer Stand von
/// außen); sonst ein frischer Text mit Sprung zur offenen Ebene und Prüfung auf Entwürfe.
fn lade(lage: &Lage, behalten: bool) {
    let lage = lage.clone();
    let ordner = lage.ordner();
    let ebene = offene_ebene(&lage.fenster);
    let wurzel = lage.projekt.wurzel.clone();
    spawn(async move {
        let d = lage.datei.clone();
        let geholt = im_hintergrund(move || {
            let b = ordner.bestand();
            let u = b
                .uebersicht(&UebersichtAnfrage {
                    datei: d.clone(),
                    unter: None,
                })
                .ok();
            // Ein Entwurf von einem früheren Lauf der App (nur beim frischen Laden).
            let abgelegt = (!behalten).then(|| ablage::hole(&wurzel, &d)).flatten();
            (u, b.text(&TextAnfrage { datei: d }), abgelegt)
        })
        .await;
        let mut ladefehler = lage.ladefehler;
        let (u, t, abgelegt) = match geholt {
            Some((u, Ok(t), a)) => (u, t, a),
            Some((_, Err(f), _)) => {
                ladefehler.set(Some(f.to_string()));
                return;
            }
            None => {
                ladefehler.set(Some(
                    t!("Laden abgebrochen.", "Loading aborted.").to_owned(),
                ));
                return;
            }
        };
        let DateiText {
            datei,
            stand,
            text,
            meldungen,
        } = t;
        if datei != lage.datei {
            return;
        }
        ladefehler.set(None);
        let w = u.as_ref().map(woerter).unwrap_or_default();
        let gleich = lage.eigene().is_some_and(|s| s.getippt == text);
        if !(behalten && gleich) {
            lage.sende(Editorbefehl::Text {
                text: text.clone(),
                behalten,
            });
        }
        lage.sende(Editorbefehl::Meldungen(editormeldungen(
            &text, &datei, &meldungen,
        )));
        lage.sende(Editorbefehl::Woerter(w.clone()));
        let mut code = lage.code();
        code.sitzung.set(Some(Sitzung::geladen(
            datei.clone(),
            stand,
            text.clone(),
            meldungen,
            w,
        )));
        if behalten {
            return;
        }
        if text.trim().is_empty() {
            code.referenz.set(true);
        }
        // Zur offenen Ebene, wenn nicht schon ein Sprung wartet.
        if code.sprung.peek().is_none()
            && let Some(z) = u
                .as_ref()
                .zip(ebene.as_ref())
                .and_then(|(u, e)| zeile_der_ebene(u, e))
        {
            lage.sende(Editorbefehl::Springe(z));
        }
        entwurf_pruefen(&lage, &text, abgelegt);
    });
}

/// Ein Entwurf von vorhin für diese Datei: wiederherstellen, anbieten oder vergessen.
/// Einer aus diesem Lauf (im Fenster) kommt auf unverändertem Stand still zurück; einer
/// von einem früheren Lauf (`abgelegt`, von der Platte) wird nur angeboten.
fn entwurf_pruefen(lage: &Lage, text: &str, abgelegt: Option<Entwurf>) {
    let mut code = lage.code();
    let entwurf = code
        .entwuerfe
        .write()
        .von(&lage.projekt)
        .get(&lage.datei)
        .cloned();
    let Some(e) = entwurf else {
        let angeboten = abgelegt.filter(|a| {
            let gilt = entwurf_beim_laden(a, text).is_some();
            if !gilt {
                ablage::vergiss(&lage.projekt.wurzel, &lage.datei);
            }
            gilt
        });
        code.fund
            .set(angeboten.map(|a| Entwurfsfund::VonFrueher(a.text)));
        return;
    };
    match entwurf_beim_laden(&e, text) {
        None => {
            code.entwuerfe
                .write()
                .von(&lage.projekt)
                .remove(&lage.datei);
            ablage::vergiss(&lage.projekt.wurzel, &lage.datei);
            code.fund.set(None);
        }
        Some(true) => {
            wiederherstellen(lage, e.text);
            code.fund.set(Some(Entwurfsfund::Wiederhergestellt));
        }
        Some(false) => code.fund.set(Some(Entwurfsfund::Angeboten(e.text))),
    }
}

/// Setzt `text` in den Editor (Schreibmarke bleibt) und speichert ihn.
fn wiederherstellen(lage: &Lage, text: String) {
    lage.sende(Editorbefehl::Text {
        text: text.clone(),
        behalten: true,
    });
    setze(lage, text);
}

/// Verwirft den Entwurf und lädt den gespeicherten Text.
fn verwerfen(lage: &Lage) {
    let mut code = lage.code();
    code.entwuerfe
        .write()
        .von(&lage.projekt)
        .remove(&lage.datei);
    ablage::vergiss(&lage.projekt.wurzel, &lage.datei);
    code.fund.set(None);
    lade(lage, false);
}

/// Die Tipp-Pause: `text` merken und speichern (nur ohne eigenen Fehler; sonst bleibt er
/// als Entwurf mit seinen Meldungen).
fn setze(lage: &Lage, text: String) {
    let mut code = lage.code();
    let Some(s) = lage.eigene() else {
        return;
    };
    code.sitzung.with_mut(|s| {
        if let Some(s) = s {
            text.clone_into(&mut s.getippt);
        }
    });
    {
        let mut entwuerfe = code.entwuerfe.write();
        let je = entwuerfe.von(&lage.projekt);
        if s.gespeichert == text {
            je.remove(&lage.datei);
            ablage::vergiss(&lage.projekt.wurzel, &lage.datei);
        } else {
            let e = Entwurf {
                basis: s.gespeichert,
                text: text.clone(),
            };
            ablage::merke(&lage.projekt.wurzel, &lage.datei, &e);
            je.insert(lage.datei.clone(), e);
        }
    }
    speichere(
        &lage.fenster,
        Arc::clone(&lage.projekt),
        lage.datei.clone(),
        text,
    );
}

/// Speichert nacheinander: Läuft schon ein Speichern, wartet nur der neueste Text.
/// Läuft mit `spawn_forever`, damit ein Speichern zu Ende kommt, auch wenn die Ansicht
/// inzwischen verschwindet.
fn speichere(fenster: &Fensterzustand, projekt: Arc<Projekt>, datei: DateiPfad, text: String) {
    let fenster = *fenster;
    let mut speichern = fenster.code.speichern;
    let laeuft = speichern.peek().laeuft;
    if laeuft {
        speichern.write().wartet = Some((projekt, datei, text));
        return;
    }
    speichern.write().laeuft = true;
    let _ = dioxus::dioxus_core::spawn_forever(async move {
        let (mut projekt, mut datei, mut text) = (projekt, datei, text);
        loop {
            speichere_einmal(&fenster, &projekt, &datei, &text).await;
            let naechstes = speichern.write().wartet.take();
            match naechstes {
                Some((p, d, t)) => (projekt, datei, text) = (p, d, t),
                None => break,
            }
        }
        speichern.write().laeuft = false;
    });
}

/// Ein Speichern: auf dem Stand der Sitzung, Antwort in die Sitzung, Meldungen in den
/// Editor; gespeichert hebt den Stand des Fensters (alle Ansichten fragen neu).
async fn speichere_einmal(
    fenster: &Fensterzustand,
    projekt: &Arc<Projekt>,
    datei: &DateiPfad,
    text: &str,
) {
    let mut code = fenster.code;
    let Some(stand) = code
        .sitzung
        .peek()
        .as_ref()
        .filter(|s| &s.datei == datei)
        .map(|s| s.stand)
    else {
        return;
    };
    let ordner = Arc::clone(&projekt.ordner);
    let anfrage = SetzAnfrage {
        datei: datei.clone(),
        stand,
        text: text.to_owned(),
    };
    let o = Arc::clone(&ordner);
    let antwort = im_hintergrund(move || {
        let a = o.setze(&anfrage);
        // Bei veraltetem Stand die Meldungen des Texts trotzdem zeigen.
        let pruefung = matches!(a, Ok(Gesetzt::Veraltet { .. })).then(|| {
            o.bestand().pruefe(&PruefAnfrage {
                datei: anfrage.datei.clone(),
                text: anfrage.text.clone(),
            })
        });
        (a, pruefung)
    })
    .await;
    let (antwort, pruefung) = match antwort {
        Some((a, p)) => (a.map_err(|f| f.to_string()), p),
        None => (
            Err(t!("Speichern abgebrochen", "saving aborted").to_owned()),
            None,
        ),
    };
    let mut gespeichert = false;
    let mut meldungen = None;
    code.sitzung.with_mut(|s| {
        if let Some(s) = s.as_mut().filter(|s| &s.datei == datei) {
            gespeichert = s.gesetzt(text, antwort);
            if let Some(p) = pruefung {
                s.meldungen = p.meldungen;
            }
            if s.getippt == text {
                meldungen = Some(editormeldungen(text, datei, &s.meldungen));
            }
        }
    });
    if gespeichert {
        let mut entwuerfe = code.entwuerfe.write();
        let je = entwuerfe.von(projekt);
        if je.get(datei).is_some_and(|e| e.text == text) {
            je.remove(datei);
            ablage::vergiss(&projekt.wurzel, datei);
        }
        drop(entwuerfe);
        let mut stand = fenster.stand;
        stand.set(ordner.stand());
    }
    if let Some(m) = meldungen {
        code.befehle.write().push(Editorbefehl::Meldungen(m));
    }
}

/// Ein neuer Stand des Ordners: ohne getippten Text neu laden, mit getipptem Text
/// nachsehen, ob sich die Datei selbst geändert hat.
fn neuer_stand(lage: &Lage, neu: protokoll::Ordnerstand) {
    let Some(s) = lage.eigene() else {
        return;
    };
    match nach_neuem_stand(&s, &lage.datei, neu) {
        NachNeuemStand::Nichts => {}
        NachNeuemStand::Neuladen => lade(lage, true),
        NachNeuemStand::Nachsehen => {
            let lage = lage.clone();
            let ordner = lage.ordner();
            let d = lage.datei.clone();
            spawn(async move {
                let Some(Ok(t)) =
                    im_hintergrund(move || ordner.bestand().text(&TextAnfrage { datei: d })).await
                else {
                    return;
                };
                let mut code = lage.code();
                code.sitzung.with_mut(|s| {
                    if let Some(s) = s.as_mut().filter(|s| s.datei == t.datei) {
                        if s.gespeichert == t.text {
                            s.stand = t.stand;
                        } else {
                            s.zustand = super::sitzung::Speicherzustand::Veraltet;
                        }
                    }
                });
            });
        }
    }
}

/// „Meinen Text behalten“: den Stand der Platte übernehmen und den getippten Text darauf
/// erneut speichern.
fn behalten(lage: &Lage) {
    let lage = lage.clone();
    let ordner = lage.ordner();
    let d = lage.datei.clone();
    spawn(async move {
        let Some(Ok(t)) =
            im_hintergrund(move || ordner.bestand().text(&TextAnfrage { datei: d })).await
        else {
            return;
        };
        let mut code = lage.code();
        let mut getippt = None;
        code.sitzung.with_mut(|s| {
            if let Some(s) = s.as_mut().filter(|s| s.datei == t.datei) {
                s.stand = t.stand;
                s.gespeichert = t.text;
                getippt = Some(s.getippt.clone());
            }
        });
        if let Some(text) = getippt {
            setze(&lage, text);
        }
    });
}

/// F2 im Editor: umbenennen im ganzen Ordner, als Befehl mit Rückgängig. Geht nur auf
/// gespeichertem Text (der Ort muss zum Text der Platte passen).
fn umbenennen(lage: &Lage, zeile: usize, spalte: usize, alt: &str, neu: String) {
    let mut aendern = lage.fenster.aendern;
    let bereit = lage
        .eigene()
        .is_some_and(|s| s.zustand.gut() && !s.ungespeichert());
    if !bereit {
        aendern.with_mut(|a| {
            a.melde(
                t!(
                    "Umbenennen geht erst, wenn der Text gespeichert ist: erst die Fehler im Code beheben.",
                    "Renaming works only once the text is saved: fix the errors in the code first."
                ),
                true,
            );
        });
        return;
    }
    let erledigt = t!(
        format!("„{alt}“ heißt jetzt „{neu}“, überall im Ordner (Strg+Z im Bild holt es zurück)."),
        format!(
            "“{alt}” is now “{neu}”, everywhere in the folder (Ctrl+Z in the picture brings it back)."
        )
    );
    fuehre(
        lage.fenster,
        Ziel {
            datei: lage.datei.clone(),
            ebene: Ebenenwahl::Oberste,
        },
        Befehl::UmbenennenAn { zeile, spalte, neu },
        erledigt,
    );
}
