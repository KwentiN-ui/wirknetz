//! Hilfen für den Code-Editor aus dem Verzeichnis des Kerns (M19): Vorschläge an der
//! Schreibmarke, Auskunft über einen Namen, Korrekturen zu den eigenen Fehlern, Formatieren.

use protokoll::{
    Ebenenwahl, EditorOrt, Editorargument, Editorersetzung, Editorform, Editorkorrektur,
    Editorsignatur, Editorvorschlaege, Editorvorschlag, FormelOrt, PruefAnfrage,
};
use wirknetz_kern::bild::Hinweisursache;
use wirknetz_kern::korrektur::{Ersetzungsart, Korrektur};
use wirknetz_kern::quelltext::{Elementart, Quelltext, Stueckart};
use wirknetz_kern::signatur::{Signaturhilfe, funktionstext};
use wirknetz_kern::textstelle::{Stelle, Textort};
use wirknetz_kern::verzeichnis::{Auskunft, Bedeutung, Verzeichnis};
use wirknetz_kern::vorschlag::Vorschlagsart;
use wirknetz_kern::{Fehlerart, Werkzeugart, lies_modell_alles_mit};

use crate::bestand::Bestand;
use crate::lesen::Ordnerquelle;

/// Die Schlüsselwörter des Textformats für die Hervorhebung im Editor, aus denselben
/// Listen, aus denen der Kern liest.
#[must_use]
pub fn editor_schluessel() -> protokoll::Editorschluessel {
    let w = wirknetz_kern::schluesselwoerter();
    let text = |v: Vec<&str>| v.into_iter().map(str::to_owned).collect();
    protokoll::Editorschluessel {
        zeilenanfang: text(w.zeilenanfang),
        ueberall: text(w.ueberall),
    }
}

/// So viele Korrekturen je Meldung höchstens.
const KORREKTUREN_JE_MELDUNG: usize = 4;

impl Bestand {
    /// Die Ersetzungen, die den Text des Editors formatieren (Regeln in
    /// [`wirknetz_kern::formatieren`]); leer, wenn er schon formatiert ist. Stücke mit eigenem
    /// Lesefehler bleiben, wie sie sind. `import` gilt wie beim Speichern ab dem Ordner der
    /// Datei.
    #[must_use]
    pub fn editor_formatieren(&self, anfrage: &PruefAnfrage) -> Vec<Editorersetzung> {
        let texte = self.texte();
        let wurzel = Ordnerquelle {
            ordner: "",
            texte: &texte,
        };
        Quelltext::lies_in(anfrage.datei.als_str(), &anfrage.text, &wurzel)
            .formatiert()
            .ersetzungen
            .into_iter()
            .map(|e| Editorersetzung {
                von_zeile: e.spanne.von.zeile,
                von_spalte: e.spanne.von.spalte,
                bis_zeile: e.spanne.bis.zeile,
                bis_spalte: e.spanne.bis.spalte,
                text: e.text,
            })
            .collect()
    }

    /// Was an der Schreibmarke stehen kann, mit Beschreibung und Einheit der Größen.
    #[must_use]
    pub fn editor_vorschlaege(&self, ort: &EditorOrt) -> Editorvorschlaege {
        let texte = self.texte();
        let wurzel = Ordnerquelle {
            ordner: "",
            texte: &texte,
        };
        let verzeichnis = Verzeichnis::neu(ort.datei.als_str(), &ort.text, &wurzel);
        let v = verzeichnis.vorschlaege(
            Textort {
                zeile: ort.zeile,
                spalte: ort.spalte,
            },
            &wurzel,
        );
        Editorvorschlaege {
            spalte: v.ersetzt.spalte,
            laenge: v.ersetzt.laenge,
            liste: v
                .liste
                .into_iter()
                .map(|x| {
                    let info = match (&x.beschreibung, &x.einheit, &x.baustein) {
                        _ if x.art == Vorschlagsart::Funktion => {
                            funktionstext(x.text.split('(').next().unwrap_or_default())
                                .unwrap_or_default()
                        }
                        _ if x.art == Vorschlagsart::Werkzeug => {
                            t!("Werkzeug im Modell", "tool in the model").to_owned()
                        }
                        // Ein Anschluss mit Art (`port n: Pin`): Beschreibung und Art.
                        (Some(b), _, Some(a))
                            if x.art == Vorschlagsart::Groesse && !b.is_empty() =>
                        {
                            t!(
                                format!("{b} (Anschluss {a})"),
                                format!("{b} (connector {a})")
                            )
                        }
                        (_, _, Some(a)) if x.art == Vorschlagsart::Groesse => {
                            t!(format!("Anschluss {a}"), format!("connector {a}"))
                        }
                        (_, _, Some(b)) => t!(format!("Baustein {b}"), format!("component {b}")),
                        (Some(b), Some(e), None) if !b.is_empty() => format!("{b} [{e}]"),
                        (_, Some(e), None) => format!("[{e}]"),
                        (Some(b), None, None) => b.clone(),
                        (None, None, None) => String::new(),
                    };
                    Editorvorschlag {
                        klammer: x.art == Vorschlagsart::Funktion && x.davor == 0,
                        davor: x.davor,
                        text: x.text,
                        art: vorschlagsart(x.art).to_owned(),
                        info,
                    }
                })
                .collect(),
            signatur: v.signatur.map(editorsignatur),
        }
    }

    /// Vorschläge in einem Formelfeld der Oberfläche: dieselben wie im Code-Editor an der
    /// Stelle der Datei, an der das Feld steht ([`FormelOrt`]). Die Spalte der Antwort zählt
    /// im Feld.
    #[must_use]
    pub fn formel_vorschlaege(&self, ort: &FormelOrt) -> Editorvorschlaege {
        let Some((text, zeile, kopf)) = self.formel_im_text(ort) else {
            return Editorvorschlaege::default();
        };
        // Der Kopf steht nur vor der ersten Zeile des Felds.
        let vorne = if ort.zeile <= 1 {
            kopf.chars().count()
        } else {
            0
        };
        let mut v = self.editor_vorschlaege(&EditorOrt {
            datei: ort.datei.clone(),
            text,
            zeile: zeile + ort.zeile.max(1) - 1,
            spalte: vorne + ort.spalte.max(1),
        });
        v.spalte = v.spalte.saturating_sub(vorne).max(1);
        v
    }

    /// Der Text der Datei mit dem Feld an seinem Platz, die Zeile des Felds (ab 1) und der
    /// Text vor dem Feld in dieser Zeile.
    fn formel_im_text(&self, ort: &FormelOrt) -> Option<(String, usize, String)> {
        let feld = ort.text.trim_end_matches(['\n', '\r']);
        // Zeilenenden des Felds wie die der Datei.
        let feld = feld.replace("\r\n", "\n");
        let feld = feld.as_str();
        let texte = self.texte();
        let text = texte.get(&ort.datei).copied()?;
        let wurzel = Ordnerquelle {
            ordner: "",
            texte: &texte,
        };
        let q = Quelltext::lies_in(ort.datei.als_str(), text, &wurzel);
        let ebene = match &ort.ebene {
            Ebenenwahl::Oberste => None,
            Ebenenwahl::Baustein(b) => Some(b.als_str()),
        };
        let stuecke = q.stuecke();
        let nl = q.zeilenende();
        let einzug = |t: &str| {
            t.get(..t.len() - t.trim_start_matches([' ', '\t']).len())
                .unwrap_or_default()
                .to_owned()
        };
        // Ein Baustein, den die Datei nicht enthält: keine Vorschläge (nicht die der obersten
        // Ebene).
        let kopf_baustein = match ebene {
            Some(b) => Some(q.finde(Elementart::Baustein, b, None)?),
            None => None,
        };
        // Das Feld hält eine Formel: Die Kopfzeile ist `block Name:`, auch wenn der Block
        // heute `steps`, `curve` oder `cases` ist.
        let block = ort.block.as_deref().and_then(|b| {
            let p = q.finde(Elementart::Block, b, ebene)?;
            let z = einzug(q.stueck(p)?.text());
            // Das Feld ist der ganze Block: Kopfzeile steht schon im Feld.
            let kopf = if ort.ganz {
                String::new()
            } else {
                format!("{z}block {}: ", b.trim())
            };
            Some((p.nummer(), kopf))
        });
        if ort.ganz && block.is_none() {
            return None;
        }
        // Ersetzt das Stück `von..bis` durch die Zeile des Felds.
        let (von, bis, kopf) = if let Some((i, kopf)) = block {
            (i, i + 1, kopf)
        } else {
            // Ein neuer Block am Ende der Ebene: vor dem `end` des Bausteins oder am Ende
            // der Datei. Ein Feld `Name: Formel` darf mit seinem Wort beginnen (`steps …`).
            let mit_wort = ort.block.is_none()
                && ["block", "steps", "curve", "cases"].iter().any(|w| {
                    feld.trim_start()
                        .strip_prefix(w)
                        .is_some_and(|r| r.starts_with([' ', '\t']))
                });
            let wort = if mit_wort { "" } else { "block " };
            let name = if ort.block.is_some() {
                "wn_formel: "
            } else {
                ""
            };
            let ende = kopf_baustein.and_then(|p| {
                stuecke.iter().enumerate().skip(p.nummer()).find(
                    |(_, s)| matches!(s.art(), Stueckart::Element(k) if k.art == Elementart::Ende),
                )
            });
            match ende {
                Some((i, s)) => {
                    let z = einzug(s.text());
                    (i, i, format!("{z}    {wort}{name}"))
                }
                None => (stuecke.len(), stuecke.len(), format!("{wort}{name}")),
            }
        };
        let mut neu = String::with_capacity(text.len() + feld.len() + kopf.len() + 2);
        for s in stuecke.iter().take(von) {
            neu.push_str(s.text());
        }
        if !neu.is_empty() && !neu.ends_with('\n') {
            neu.push_str(nl);
        }
        let zeile = neu.matches('\n').count() + 1;
        neu.push_str(&kopf);
        neu.push_str(&feld.replace('\n', nl));
        neu.push_str(nl);
        for s in stuecke.iter().skip(bis) {
            neu.push_str(s.text());
        }
        Some((neu, zeile, kopf))
    }

    /// Kurzer Text über den Namen an einem Ort (für das Kärtchen beim Überfahren); `None`,
    /// wenn dort nichts Benanntes steht.
    #[must_use]
    pub fn editor_auskunft(&self, ort: &EditorOrt) -> Option<String> {
        let texte = self.texte();
        let wurzel = Ordnerquelle {
            ordner: "",
            texte: &texte,
        };
        let verzeichnis = Verzeichnis::neu(ort.datei.als_str(), &ort.text, &wurzel);
        match verzeichnis.auskunft(Textort {
            zeile: ort.zeile,
            spalte: ort.spalte,
        }) {
            Auskunft::Nichts | Auskunft::Konstante { .. } => None,
            Auskunft::Schluesselwort { wort, .. } => Some(t!(
                format!("Schlüsselwort {wort}"),
                format!("keyword {wort}")
            )),
            Auskunft::Funktion { name, .. } => {
                let was = t!(format!("Funktion {name}"), format!("function {name}"));
                Some(match funktionstext(&name) {
                    Some(satz) => format!("{was}: {satz}"),
                    None => was,
                })
            }
            Auskunft::Name(n) => {
                let hier = n
                    .festlegung
                    .filter(|s| s.datei == wirknetz_kern::textstelle::Datei::HAUPT);
                let wo = hier
                    .map(|s| {
                        t!(
                            format!(" · festgelegt in Zeile {}", s.zeile),
                            format!(" · defined in line {}", s.zeile)
                        )
                    })
                    .unwrap_or_default();
                // Ein Block wird nicht benutzt, er legt fest: seine Formel sagt mehr.
                let formel = matches!(n.bedeutung, Bedeutung::Block { .. })
                    .then(|| hier.and_then(|s| blockformel(&ort.text, s.zeile)))
                    .flatten();
                let benutzt = match (&formel, n.verwendungen.len()) {
                    (Some(f), _) => format!(": {f}"),
                    (None, 0) => t!(" · nirgends benutzt", " · used nowhere").to_owned(),
                    (None, 1) => t!(" · 1× benutzt", " · used 1×").to_owned(),
                    (None, k) => t!(format!(" · {k}× benutzt"), format!(" · used {k}×")),
                };
                let was = bedeutung_text(&n.name, &n.bedeutung);
                if formel.is_some() {
                    Some(format!("{was}{benutzt}{wo}"))
                } else {
                    Some(format!("{was}{wo}{benutzt}"))
                }
            }
        }
    }

    /// Korrekturen zu den eigenen Fehlern des Texts und zu Hinweisen mit Vorschlag (Namen in
    /// gespeicherten Fragen): je Meldung, was sie behebt, als ganzer Text danach.
    #[must_use]
    pub fn editor_korrekturen(&self, anfrage: &PruefAnfrage) -> Vec<Editorkorrektur> {
        let texte = self.texte();
        let neben = Ordnerquelle {
            ordner: anfrage.datei.ordner(),
            texte: &texte,
        };
        let wurzel = Ordnerquelle {
            ordner: "",
            texte: &texte,
        };
        let gelesen = lies_modell_alles_mit(&anfrage.text, &neben);
        let eigene: Vec<_> = gelesen
            .fehler
            .iter()
            .filter(|f| {
                f.art == Fehlerart::Eigen
                    && f.stelle.datei == wirknetz_kern::textstelle::Datei::HAUPT
            })
            .collect();
        let hinweise: Vec<_> = gelesen
            .hinweise
            .iter()
            .filter(|h| hat_korrekturen(h))
            .collect();
        if eigene.is_empty() && hinweise.is_empty() {
            return Vec::new();
        }
        let verzeichnis = Verzeichnis::neu(anfrage.datei.als_str(), &anfrage.text, &wurzel);
        let mut liste = Vec::new();
        for h in hinweise {
            for k in verzeichnis
                .korrekturen_zu_hinweis(h, &wurzel)
                .into_iter()
                .take(KORREKTUREN_JE_MELDUNG)
            {
                let Some((titel, text)) = anwenden(&anfrage.text, &k, &neben) else {
                    continue;
                };
                liste.push(Editorkorrektur {
                    zeile: h.stelle.zeile,
                    spalte: h.stelle.spalte,
                    laenge: h.stelle.laenge,
                    titel,
                    text,
                });
            }
        }
        // Werte ohne Einheit: alle der Datei auf einmal, damit ein altes Modell mit einem
        // Griff stimmt.
        let ohne_einheit: Vec<(wirknetz_kern::textstelle::Stelle, &str)> = eigene
            .iter()
            .filter_map(|f| match &f.ursache {
                wirknetz_kern::LeseUrsache::EinheitenFehlen { ersatz, .. } => {
                    Some((f.stelle, ersatz.as_str()))
                }
                _ => None,
            })
            .collect();
        let alle_einheiten = (ohne_einheit.len() > 1)
            .then(|| einheiten_ergaenzt(&anfrage.text, &ohne_einheit))
            .flatten();
        for f in eigene {
            if let (Some(ergebnis), wirknetz_kern::LeseUrsache::EinheitenFehlen { .. }) =
                (&alle_einheiten, &f.ursache)
            {
                liste.push(Editorkorrektur {
                    zeile: f.stelle.zeile,
                    spalte: f.stelle.spalte,
                    laenge: f.stelle.laenge,
                    titel: t!(
                        format!(
                            "Einheiten in der ganzen Datei ergänzen ({} Stellen)",
                            ohne_einheit.len()
                        ),
                        format!(
                            "Add units in the whole file ({} places)",
                            ohne_einheit.len()
                        )
                    ),
                    text: ergebnis.clone(),
                });
            }
            for k in verzeichnis
                .korrekturen(f, &wurzel)
                .into_iter()
                .take(KORREKTUREN_JE_MELDUNG)
            {
                let Some((titel, text)) = anwenden(&anfrage.text, &k, &neben) else {
                    continue;
                };
                liste.push(Editorkorrektur {
                    zeile: f.stelle.zeile,
                    spalte: f.stelle.spalte,
                    laenge: f.stelle.laenge,
                    titel,
                    text,
                });
            }
        }
        liste
    }
}

/// Ob der Kern zu einem Hinweis Korrekturen geben kann: Namen in gespeicherten Fragen,
/// in der gelesenen Datei.
fn hat_korrekturen(h: &wirknetz_kern::bild::Hinweis) -> bool {
    matches!(
        h.ursache,
        Hinweisursache::Frage { .. } | Hinweisursache::PunktwertNichtPositiv { .. }
    ) && h.stelle.datei == wirknetz_kern::textstelle::Datei::HAUPT
}

/// Die Signaturhilfe des Kerns für den Editor.
fn editorsignatur(h: Signaturhilfe) -> Editorsignatur {
    Editorsignatur {
        formen: h
            .formen
            .into_iter()
            .map(|f| Editorform {
                beschreibung: f.beschreibung.to_owned(),
                argumente: f
                    .argumente
                    .into_iter()
                    .map(|a| Editorargument {
                        name: a.name.to_owned(),
                        art: a.art.name().to_owned(),
                        beschreibung: a.beschreibung.to_owned(),
                    })
                    .collect(),
            })
            .collect(),
        funktion: h.funktion,
        form: h.form,
        argument: h.argument,
    }
}

fn vorschlagsart(art: Vorschlagsart) -> &'static str {
    match art {
        Vorschlagsart::Zeilenanfang | Vorschlagsart::Wort => t!("Schlüsselwort", "keyword"),
        Vorschlagsart::Groesse => t!("Größe", "quantity"),
        Vorschlagsart::Auswahl => t!("Auswahl", "choice"),
        Vorschlagsart::Katalog => t!("Variantentabelle", "variant table"),
        Vorschlagsart::Teil => t!("Teil", "part"),
        Vorschlagsart::Block => t!("Block", "block"),
        Vorschlagsart::Baustein => t!("Baustein", "component"),
        Vorschlagsart::Wert => t!("Wert", "value"),
        Vorschlagsart::Funktion => t!("Funktion", "function"),
        Vorschlagsart::Konstante => t!("Konstante", "constant"),
        Vorschlagsart::Datei => t!("Datei", "file"),
        Vorschlagsart::Einheit => t!("Einheit", "unit"),
        Vorschlagsart::Datenreihe => t!("Datenreihe", "data series"),
        Vorschlagsart::Punkt => t!("Punkt", "point"),
        Vorschlagsart::Werkzeug => t!("Werkzeug", "tool"),
    }
}

/// Knopftext einer Ersetzung von `alt` durch `neu`.
#[expect(clippy::too_many_lines, reason = "ein Zweig je Ersetzungsart")]
fn ersetzungstitel(art: Ersetzungsart, alt: &str, neu: &str) -> String {
    match art {
        Ersetzungsart::AehnlicherName
        | Ersetzungsart::Zeilenanfang
        | Ersetzungsart::Datei
        | Ersetzungsart::Dezimalpunkt => t!(
            format!("„{alt}“ durch „{neu}“ ersetzen"),
            format!("Replace “{alt}” with “{neu}”")
        ),
        Ersetzungsart::EndeErgaenzen => t!("Zeile „end“ ergänzen", "Add line “end”").to_owned(),
        Ersetzungsart::Anfuehrungszeichen => t!(
            format!("„{alt}“ in Anführungszeichen setzen"),
            format!("Put “{alt}” in quotes")
        ),
        Ersetzungsart::Einheit => t!(
            format!("Einheit ergänzen: „{neu}“"),
            format!("Add unit: “{neu}”")
        ),
        Ersetzungsart::NeueAchsenzeile => t!(
            format!("Neue Achse in eigener Zeile: „{}“", neu.trim()),
            format!("New axis on its own line: “{}”", neu.trim())
        ),
        Ersetzungsart::Metadaten if neu.is_empty() => {
            t!("Anhang entfernen", "Remove attachment").to_owned()
        }
        Ersetzungsart::Metadaten if neu.starts_with('@') => t!(
            format!("Platz aufs Raster runden: „{neu}“"),
            format!("Round place to the grid: “{neu}”")
        ),
        Ersetzungsart::BereichEntfernen => t!(
            format!(
                "Bereich „{}“ entfernen: null und negative Werte erlauben",
                alt.trim()
            ),
            format!(
                "Remove range “{}”: allow zero and negative values",
                alt.trim()
            )
        ),
        Ersetzungsart::Schliessen | Ersetzungsart::Metadaten => t!(
            format!("Fehlendes „{neu}“ ergänzen"),
            format!("Add missing “{neu}”")
        ),
        Ersetzungsart::Doppelpunkt => t!("Doppelpunkt ergänzen", "Add colon").to_owned(),
        Ersetzungsart::ZuAbhaengigkeit => t!(
            "Zu „depends“ machen (Block ohne Gleichung)",
            "Turn into “depends” (block without equation)"
        )
        .to_owned(),
        Ersetzungsart::Sprachkennung => t!(
            format!("Sprache „{}“ setzen", neu.trim()),
            format!("Set language “{}”", neu.trim())
        ),
        Ersetzungsart::SpanneErgaenzen => t!(
            "Spanne „0..L“ ergänzen (L als Größe anlegen)",
            "Add span “0..L” (define L as a quantity)"
        )
        .to_owned(),
        Ersetzungsart::FlussNull => t!(
            "Fluss null setzen (nichts greift an)",
            "Set flow to zero (nothing acts there)"
        )
        .to_owned(),
        Ersetzungsart::Importnamen => t!(
            format!("„{}“ ergänzen", neu.trim()),
            format!("Add “{}”", neu.trim())
        ),
        Ersetzungsart::Entfernen => t!(
            format!("„{}“ entfernen", alt.trim()),
            format!("Remove “{}”", alt.trim())
        ),
        Ersetzungsart::Schreibweise => t!(
            format!("„{alt}“ als „{neu}“ schreiben"),
            format!("Write “{alt}” as “{neu}”")
        ),
        Ersetzungsart::Zusammensetzen => t!(
            format!("Als fertige Zeichen schreiben: „{neu}“"),
            format!("Use precomposed characters: “{neu}”")
        ),
        Ersetzungsart::SpalteInKopf => t!(
            "Größe im Kopf der Tabelle erklären, `quantity`-Zeile entfernen",
            "Declare the quantity in the table head, remove the `quantity` line"
        )
        .to_owned(),
        Ersetzungsart::GliedEntfernen => t!(
            format!("„{}“ entfernen", alt.trim().trim_matches(',').trim()),
            format!("Remove “{}”", alt.trim().trim_matches(',').trim())
        ),
        Ersetzungsart::ZeileWaehlen => t!(
            format!("Stattdessen die Zeile wählen: „{neu}“"),
            format!("Pick the row instead: “{neu}”")
        ),
        Ersetzungsart::SkizzeWaehlen => t!(
            format!("Die Skizze „{neu}“ nehmen"),
            format!("Use the sketch “{neu}”")
        ),
        Ersetzungsart::StreuungWeglassen => t!(
            format!("Ohne Streuung: „{neu}“"),
            format!("Without spread: “{neu}”")
        ),
        Ersetzungsart::StreuungOhneVorzeichen => t!(
            format!("Ohne Vorzeichen: „{neu}“"),
            format!("Without a sign: “{neu}”")
        ),
        Ersetzungsart::TabelleBinden => t!(
            format!("Die Tabelle binden: „{neu}“"),
            format!("Bind the table: “{neu}”")
        ),
        Ersetzungsart::GrenzenTauschen => t!(
            format!("Grenzen tauschen: „{neu}“"),
            format!("Swap the limits: “{neu}”")
        ),
    }
}

/// Die Änderungen einer [`Korrektur::Aendere`] auf `text`, alle oder keine.
fn aendere_an(
    text: &str,
    art: Ersetzungsart,
    aenderungen: &[wirknetz_kern::metadaten::Aenderung],
) -> Option<(String, String)> {
    use wirknetz_kern::metadaten::Aenderung;
    // Alle oder keine, von hinten nach vorn: so bleiben die vorderen Stellen gültig.
    let mut bereiche: Vec<(usize, usize, &str)> = Vec::new();
    for a in aenderungen {
        match a {
            Aenderung::Ersetze { stelle, text: neu } => {
                let (von, bis) = bytes(text, *stelle)?;
                bereiche.push((von, bis, neu));
            }
            Aenderung::ZeileEntfernen { zeile } => {
                let von = text
                    .split_inclusive('\n')
                    .take(zeile.checked_sub(1)?)
                    .map(str::len)
                    .sum::<usize>();
                let laenge = text.split_inclusive('\n').nth(zeile - 1)?.len();
                bereiche.push((von, von + laenge, ""));
            }
        }
    }
    bereiche.sort_unstable_by_key(|(von, ..)| *von);
    let mut ergebnis = text.to_owned();
    for (von, bis, neu) in bereiche.into_iter().rev() {
        ergebnis.replace_range(von..bis, neu);
    }
    let n = aenderungen
        .iter()
        .filter(|a| matches!(a, Aenderung::ZeileEntfernen { .. }))
        .count();
    let titel = match art {
        _ if n > 1 => t!(
            format!("Alle {n} Größen im Kopf ihrer Tabelle erklären (ganze Datei)"),
            format!("Declare all {n} quantities in their table heads (whole file)")
        ),
        _ => ersetzungstitel(art, "", ""),
    };
    Some((titel, ergebnis))
}

/// Titel und Text nach der Korrektur; `None`, wenn sie sich nicht anwenden lässt.
fn anwenden(
    text: &str,
    k: &Korrektur,
    quelle: &dyn wirknetz_kern::Quelle,
) -> Option<(String, String)> {
    match k {
        Korrektur::Ersetze {
            art: Ersetzungsart::Dezimalpunkt,
            stelle,
            ..
        } => {
            // Gleich alle Zahlen der Zeile: wer ein Komma schreibt, schreibt meist mehrere.
            let (anzahl, ergebnis) = dezimalpunkte(text, stelle.zeile)?;
            let titel = if anzahl == 1 {
                t!("Dezimalpunkt statt Komma", "Decimal point instead of comma").to_owned()
            } else {
                t!(
                    format!("Dezimalpunkt statt Komma ({anzahl}× in der Zeile)"),
                    format!("Decimal point instead of comma ({anzahl}× in the line)")
                )
            };
            Some((titel, ergebnis))
        }
        Korrektur::Ersetze {
            art,
            stelle,
            text: neu,
        } => {
            let (von, bis) = bytes(text, *stelle)?;
            let alt = text.get(von..bis)?;
            let titel = ersetzungstitel(*art, alt, neu);
            let mut ergebnis = String::with_capacity(text.len() + neu.len());
            ergebnis.push_str(text.get(..von)?);
            ergebnis.push_str(neu);
            ergebnis.push_str(text.get(bis..)?);
            Some((titel, ergebnis))
        }
        Korrektur::ErsetzeAlle {
            art,
            stellen,
            text: neu,
        } => {
            // Alle oder keine, von hinten nach vorn: so bleiben die vorderen Stellen gültig.
            let mut bereiche = stellen
                .iter()
                .map(|s| bytes(text, *s))
                .collect::<Option<Vec<_>>>()?;
            let (von, bis) = *bereiche.first()?;
            let alt = text.get(von..bis)?.to_owned();
            bereiche.sort_unstable();
            let mut ergebnis = text.to_owned();
            for (von, bis) in bereiche.into_iter().rev() {
                ergebnis.replace_range(von..bis, neu);
            }
            let n = stellen.len();
            let titel = match art {
                Ersetzungsart::Anfuehrungszeichen => {
                    t!(
                        format!("„{alt}“ in Anführungszeichen setzen ({n}× in der Datei)"),
                        format!("Put “{alt}” in quotes ({n}× in the file)")
                    )
                }
                _ => t!(
                    format!("„{alt}“ durch „{neu}“ ersetzen ({n}× in der Datei)"),
                    format!("Replace “{alt}” with “{neu}” ({n}× in the file)")
                ),
            };
            Some((titel, ergebnis))
        }
        Korrektur::ZeileEntfernen { zeile } => {
            let mut ergebnis = String::with_capacity(text.len());
            let mut alt = None;
            for (nr, z) in text.split_inclusive('\n').enumerate() {
                if nr + 1 == *zeile {
                    alt = Some(z.trim());
                } else {
                    ergebnis.push_str(z);
                }
            }
            let alt = alt?;
            Some((
                t!(
                    format!("Zeile {zeile} entfernen: „{alt}“"),
                    format!("Remove line {zeile}: “{alt}”")
                ),
                ergebnis,
            ))
        }
        Korrektur::Aendere { art, aenderungen } => aendere_an(text, *art, aenderungen),
        Korrektur::Anlegen { ort, text: zeile } => {
            let mut q = Quelltext::lies_mit(text, quelle);
            let einfuegeort = q.einfuegeort(ort)?;
            q.fuege_ein(einfuegeort, zeile).ok()?;
            let name = zeile
                .split_whitespace()
                .nth(1)
                .unwrap_or_default()
                .to_owned();
            Some((
                t!(
                    format!("Größe {name} anlegen"),
                    format!("Create quantity {name}")
                ),
                q.schreibe(),
            ))
        }
    }
}

/// Byte-Bereich einer Stelle (Zeile, Spalte und Länge in Zeichen) im Text.
fn bytes(text: &str, stelle: Stelle) -> Option<(usize, usize)> {
    let mut anfang = 0;
    for (nr, zeile) in text.split('\n').enumerate() {
        if nr + 1 == stelle.zeile {
            let zeile = zeile.strip_suffix('\r').unwrap_or(zeile);
            let zeichen: Vec<(usize, char)> = zeile.char_indices().collect();
            let bei = |spalte: usize| -> Option<usize> {
                let i = spalte.checked_sub(1)?;
                match zeichen.get(i) {
                    Some((b, _)) => Some(*b),
                    None if i == zeichen.len() => Some(zeile.len()),
                    None => None,
                }
            };
            let von = bei(stelle.spalte)?;
            let bis = bei(stelle.spalte + stelle.laenge)?;
            return Some((anfang + von, anfang + bis));
        }
        anfang += zeile.len() + 1;
    }
    None
}

/// Die Formel eines Blocks aus seiner Zeile (`zeile` ab 1): alles nach dem ersten
/// Doppelpunkt, gekürzt auf eine lesbare Länge; `None`, wenn dort keine steht.
fn blockformel(text: &str, zeile: usize) -> Option<String> {
    const HOECHSTENS: usize = 90;
    let z = text.lines().nth(zeile.checked_sub(1)?)?;
    let (_, rest) = z.split_once(':')?;
    let f = rest.split('#').next().unwrap_or("").trim();
    if f.is_empty() {
        return None;
    }
    if f.chars().count() > HOECHSTENS {
        let kurz: String = f.chars().take(HOECHSTENS).collect();
        Some(format!("{kurz}…"))
    } else {
        Some(f.to_owned())
    }
}

/// Der Text mit jedem Ersatz an seiner Stelle, von hinten nach vorn. `None`, wenn eine
/// Stelle nicht im Text liegt oder zwei sich überschneiden.
fn einheiten_ergaenzt(
    text: &str,
    ersaetze: &[(wirknetz_kern::textstelle::Stelle, &str)],
) -> Option<String> {
    let mut bereiche = ersaetze
        .iter()
        .map(|(s, neu)| Some((bytes(text, *s)?, *neu)))
        .collect::<Option<Vec<_>>>()?;
    bereiche.sort_unstable_by_key(|((von, _), _)| *von);
    if bereiche.windows(2).any(|w| match w {
        [((_, bis), _), ((von, _), _)] => von < bis,
        _ => false,
    }) {
        return None;
    }
    let mut ergebnis = text.to_owned();
    for ((von, bis), neu) in bereiche.into_iter().rev() {
        ergebnis.replace_range(von..bis, neu);
    }
    Some(ergebnis)
}

/// Ersetzt in Zeile `zeile` (ab 1) jedes Komma zwischen zwei Ziffern außerhalb von
/// Anführungszeichen durch einen Punkt. Anzahl und neuer Text; `None` ohne ein solches Komma.
fn dezimalpunkte(text: &str, zeile: usize) -> Option<(usize, String)> {
    let mut anzahl = 0;
    let mut ergebnis = String::with_capacity(text.len());
    for (nr, z) in text.split_inclusive('\n').enumerate() {
        if nr + 1 != zeile {
            ergebnis.push_str(z);
            continue;
        }
        let zeichen: Vec<char> = z.chars().collect();
        let mut in_text = false;
        for (i, c) in zeichen.iter().enumerate() {
            match c {
                '"' => in_text = !in_text,
                '#' if !in_text => {
                    ergebnis.extend(zeichen.iter().skip(i));
                    break;
                }
                ',' if !in_text
                    && i.checked_sub(1)
                        .and_then(|v| zeichen.get(v))
                        .is_some_and(char::is_ascii_digit)
                    && zeichen.get(i + 1).is_some_and(char::is_ascii_digit) =>
                {
                    anzahl += 1;
                    ergebnis.push('.');
                    continue;
                }
                _ => {}
            }
            ergebnis.push(*c);
        }
    }
    (anzahl > 0).then_some((anzahl, ergebnis))
}

#[cfg(test)]
mod zeilen_tests {
    use super::{blockformel, dezimalpunkte};

    #[test]
    fn alle_kommas_der_zeile_aber_nicht_im_text() {
        let t = "a\nquantity b [m] 0,04..0,2 \"Maß 1,5\" # 2,5\nc 1,2\n";
        assert_eq!(
            dezimalpunkte(t, 2),
            Some((
                2,
                "a\nquantity b [m] 0.04..0.2 \"Maß 1,5\" # 2,5\nc 1,2\n".to_owned()
            ))
        );
        assert_eq!(dezimalpunkte(t, 1), None);
    }

    #[test]
    fn formel_nach_dem_doppelpunkt() {
        let t = "block Teilkreis Rad:   d2 = m*z2  # Kommentar\nblock x\n";
        assert_eq!(blockformel(t, 1).as_deref(), Some("d2 = m*z2"));
        assert_eq!(blockformel(t, 2), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wirknetz_kern::textstelle::Datei;

    #[test]
    fn bytes_mit_umlaut_und_crlf() {
        let text = "a\r\nquantity x\r\n";
        let s = Stelle {
            datei: Datei::HAUPT,
            zeile: 2,
            spalte: 10,
            laenge: 1,
        };
        let (von, bis) = bytes(text, s).unwrap_or_default();
        assert_eq!(text.get(von..bis), Some("x"));
    }
}

/// Was ein Name im Text bedeutet, als kurzer Satzanfang.
fn bedeutung_text(name: &impl std::fmt::Display, bedeutung: &Bedeutung) -> String {
    let n = name;
    match bedeutung {
        Bedeutung::Groesse(Some(g)) => {
            let b = g.beschreibung().unwrap_or("");
            if b.is_empty() {
                t!(
                    format!("Größe {} [{}]", n, g.einheit()),
                    format!("quantity {} [{}]", n, g.einheit())
                )
            } else {
                t!(
                    format!("{b}: Größe {} [{}]", n, g.einheit()),
                    format!("{b}: quantity {} [{}]", n, g.einheit())
                )
            }
        }
        Bedeutung::Groesse(None) => {
            t!(format!("Größe {}", n), format!("quantity {}", n))
        }
        Bedeutung::Auswahl { werte } => {
            t!(
                format!("Variantentabelle {}: {}", n, werte.join(", ")),
                format!("variant table {}: {}", n, werte.join(", "))
            )
        }
        Bedeutung::Katalog { zeilen } => {
            t!(
                format!("Variantentabelle {} mit {} Zeilen", n, zeilen.len()),
                format!("variant table {} with {} rows", n, zeilen.len())
            )
        }
        Bedeutung::Wert { auswahl } => {
            t!(format!("Wert von {auswahl}"), format!("value of {auswahl}"))
        }
        Bedeutung::Block { nachweis: true } => {
            t!(format!("Nachweis {}", n), format!("check {}", n))
        }
        Bedeutung::Block { nachweis: false } => {
            t!(format!("Block {}", n), format!("block {}", n))
        }
        Bedeutung::Zeile { gruppe, nachweis } => match nachweis {
            true => t!(
                format!("Nachweis {n} in Block {gruppe}"),
                format!("check {n} in block {gruppe}")
            ),
            false => t!(
                format!("Zeile {n} in Block {gruppe}"),
                format!("line {n} in block {gruppe}")
            ),
        },
        Bedeutung::Teil { baustein } => {
            t!(
                format!("Teil {} aus Baustein {baustein}", n),
                format!("part {} from component {baustein}", n)
            )
        }
        Bedeutung::Baustein => t!(format!("Baustein {}", n), format!("component {}", n)),
        Bedeutung::Werkzeug(art) => match art {
            Werkzeugart::Skizze => t!(format!("Skizze {}", n), format!("sketch {}", n)),
        },
        Bedeutung::Punkt => {
            t!(format!("Punkt {}", n), format!("point {}", n))
        }
        Bedeutung::Frage => {
            t!(format!("Frage {}", n), format!("question {}", n))
        }
        Bedeutung::Datenreihe => t!(format!("Datenreihe {}", n), format!("data series {}", n)),
        Bedeutung::Datei => t!(format!("Datei {}", n), format!("file {}", n)),
    }
}
