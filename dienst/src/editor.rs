//! Hilfen für den Code-Editor aus dem Verzeichnis des Kerns (M19): Vorschläge an der
//! Schreibmarke, Auskunft über einen Namen, Korrekturen zu den eigenen Fehlern, Formatieren.

use protokoll::{
    Ebenenwahl, EditorOrt, Editorersetzung, Editorkorrektur, Editorvorschlaege, Editorvorschlag,
    FormelOrt, PruefAnfrage,
};
use wirknetz_kern::bild::Hinweisursache;
use wirknetz_kern::korrektur::{Ersetzungsart, Korrektur};
use wirknetz_kern::quelltext::{Elementart, Quelltext, Stueckart};
use wirknetz_kern::textstelle::{Stelle, Textort};
use wirknetz_kern::verzeichnis::{Auskunft, Bedeutung, Verzeichnis};
use wirknetz_kern::vorschlag::Vorschlagsart;
use wirknetz_kern::{Art, Fehlerart, Werkzeugart, lies_modell_alles_mit};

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
    /// Lesefehler bleiben, wie sie sind. `use` gilt wie beim Speichern ab dem Ordner der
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
                            funktionstext(&x.text).unwrap_or_default().to_owned()
                        }
                        _ if x.art == Vorschlagsart::Werkzeug => {
                            t!("Werkzeug im Modell", "tool in the model").to_owned()
                        }
                        (_, _, Some(b)) => t!(format!("Baustein {b}"), format!("component {b}")),
                        (Some(b), Some(e), None) if !b.is_empty() => format!("{b} [{e}]"),
                        (_, Some(e), None) => format!("[{e}]"),
                        (Some(b), None, None) => b.clone(),
                        (None, None, None) => String::new(),
                    };
                    Editorvorschlag {
                        text: x.text,
                        art: vorschlagsart(x.art).to_owned(),
                        info,
                    }
                })
                .collect(),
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
        let vorne = kopf.chars().count();
        let mut v = self.editor_vorschlaege(&EditorOrt {
            datei: ort.datei.clone(),
            text,
            zeile,
            spalte: vorne + ort.spalte.max(1),
        });
        v.spalte = v.spalte.saturating_sub(vorne).max(1);
        v
    }

    /// Der Text der Datei mit dem Feld an seinem Platz, die Zeile des Felds (ab 1) und der
    /// Text vor dem Feld in dieser Zeile.
    fn formel_im_text(&self, ort: &FormelOrt) -> Option<(String, usize, String)> {
        // Nur die Zeile der Schreibmarke; ein Zeilenende im Feld zählt nicht.
        let feld = ort.text.lines().next().unwrap_or_default();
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
            Some((p.nummer(), format!("{z}block {}: ", b.trim())))
        });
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
        neu.push_str(feld);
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
/// doppelte und verwaiste Einträge in `layout` und `symbol`, in der gelesenen Datei.
fn hat_korrekturen(h: &wirknetz_kern::bild::Hinweis) -> bool {
    matches!(
        h.ursache,
        Hinweisursache::Frage { .. }
            | Hinweisursache::BildDoppelt { .. }
            | Hinweisursache::BildOhneElement { .. }
            | Hinweisursache::SymbolDoppelt { .. }
            | Hinweisursache::SymbolOhneAnschluss { .. }
            | Hinweisursache::PunktwertNichtPositiv { .. }
    ) && h.stelle.datei == wirknetz_kern::textstelle::Datei::HAUPT
}

fn vorschlagsart(art: Vorschlagsart) -> &'static str {
    match art {
        Vorschlagsart::Zeilenanfang | Vorschlagsart::Wort => t!("Schlüsselwort", "keyword"),
        Vorschlagsart::Groesse => t!("Größe", "quantity"),
        Vorschlagsart::Auswahl => t!("Auswahl", "choice"),
        Vorschlagsart::Katalog => t!("Katalog", "catalog"),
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

/// Ein Satz zu einer Funktion des Textformats (Kärtchen beim Überfahren, Liste der
/// Vorschläge); `None` für einen unbekannten Namen.
#[expect(clippy::too_many_lines, reason = "ein Satz je Funktion")]
fn funktionstext(name: &str) -> Option<&'static str> {
    Some(match name {
        "sin" | "cos" | "tan" => t!(
            "Winkelfunktion, Winkel im Bogenmaß",
            "trigonometric function, angle in radians"
        ),
        "asin" | "acos" | "atan" => t!(
            "Umkehrung der Winkelfunktion, Ergebnis im Bogenmaß",
            "inverse trigonometric function, result in radians"
        ),
        "exp" => t!(
            "e hoch x; x dimensionslos",
            "e to the power of x; x dimensionless"
        ),
        "ln" => t!(
            "natürlicher Logarithmus; x dimensionslos",
            "natural logarithm; x dimensionless"
        ),
        "sqrt" => t!("Quadratwurzel", "square root"),
        "abs" => t!("Betrag", "absolute value"),
        "max" => t!(
            "max(a, b): der größere Wert; max(w): größter Wert eines Verlaufs",
            "max(a, b): the larger value; max(w): largest value of a curve"
        ),
        "min" => t!(
            "min(a, b): der kleinere Wert; min(w): kleinster Wert eines Verlaufs",
            "min(a, b): the smaller value; min(w): smallest value of a curve"
        ),
        "argmax" => t!(
            "argmax(w): Stelle, an der der Verlauf am größten ist",
            "argmax(w): position where the curve is largest"
        ),
        "argmin" => t!(
            "argmin(w): Stelle, an der der Verlauf am kleinsten ist",
            "argmin(w): position where the curve is smallest"
        ),
        "der" => t!(
            "der(w), der(w, 2): Ableitung nach der Laufgröße; der(w)(L) an einer Stelle",
            "der(w), der(w, 2): derivative with respect to the domain; der(w)(L) at one point"
        ),
        "integral" => t!(
            "integral(q) über die ganze Laufgröße, integral(q, a, b) von a bis b, integral(q, 0, x) als laufendes Integral",
            "integral(q) over the whole domain, integral(q, a, b) from a to b, integral(q, 0, x) as a running integral"
        ),
        "first" => t!(
            "first(w > 0[m]): erste Stelle, an der die Bedingung gilt",
            "first(w > 0[m]): first position where the condition holds"
        ),
        "jump" => t!(
            "jump(V, a): Sprung des Verlaufs an der Stelle a (Einzellast)",
            "jump(V, a): step of the curve at position a (point load)"
        ),
        "area" => t!(
            "area(S): Fläche der geschlossenen Konturen der Skizze S",
            "area(S): area of the closed contours of sketch S"
        ),
        "perimeter" => t!(
            "perimeter(S): Umfang der Konturen der Skizze S",
            "perimeter(S): perimeter of the contours of sketch S"
        ),
        "centroid_x" => t!(
            "centroid_x(S): Schwerpunkt der Fläche in x (nach rechts); centroid_x(S, P): vom Punkt P der Skizze aus",
            "centroid_x(S): centroid of the area in x (to the right); centroid_x(S, P): measured from point P of the sketch"
        ),
        "centroid_y" => t!(
            "centroid_y(S): Schwerpunkt der Fläche in y (nach oben); centroid_y(S, P): vom Punkt P der Skizze aus",
            "centroid_y(S): centroid of the area in y (upwards); centroid_y(S, P): measured from point P of the sketch"
        ),
        "inertia_x" => t!(
            "inertia_x(S): Flächenmoment 2. Grades um die x-Achse durch den Schwerpunkt; inertia_x(S, P): durch den Punkt P der Skizze",
            "inertia_x(S): second moment of area about the x axis through the centroid; inertia_x(S, P): through point P of the sketch"
        ),
        "inertia_y" => t!(
            "inertia_y(S): Flächenmoment 2. Grades um die y-Achse durch den Schwerpunkt; inertia_y(S, P): durch den Punkt P der Skizze",
            "inertia_y(S): second moment of area about the y axis through the centroid; inertia_y(S, P): through point P of the sketch"
        ),
        "inertia_xy" => t!(
            "inertia_xy(S): Deviationsmoment im Schwerpunkt; inertia_xy(S, P): im Punkt P der Skizze",
            "inertia_xy(S): product of inertia at the centroid; inertia_xy(S, P): at point P of the sketch"
        ),
        "inertia_1" => t!(
            "inertia_1(S): größtes Hauptträgheitsmoment; inertia_1(S, P): um den Punkt P der Skizze",
            "inertia_1(S): largest principal moment of area; inertia_1(S, P): about point P of the sketch"
        ),
        "inertia_2" => t!(
            "inertia_2(S): kleinstes Hauptträgheitsmoment; inertia_2(S, P): um den Punkt P der Skizze",
            "inertia_2(S): smallest principal moment of area; inertia_2(S, P): about point P of the sketch"
        ),
        "section_modulus_x" => t!(
            "section_modulus_x(S): Widerstandsmoment um x, zur äußersten Faser",
            "section_modulus_x(S): section modulus about x, to the outermost fibre"
        ),
        "section_modulus_y" => t!(
            "section_modulus_y(S): Widerstandsmoment um y, zur äußersten Faser",
            "section_modulus_y(S): section modulus about y, to the outermost fibre"
        ),
        "distance" => t!(
            "distance(S.A, S.B): Abstand zweier Punkte der Skizze S",
            "distance(S.A, S.B): distance between two points of sketch S"
        ),
        _ => return None,
    })
}

/// Knopftext einer Ersetzung von `alt` durch `neu`.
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
        Ersetzungsart::OffenerBereich => t!(
            format!(
                "Bereich „{}“ ergänzen: null und negative Werte erlauben",
                neu.trim()
            ),
            format!("Add range “{}”: allow zero and negative values", neu.trim())
        ),
        Ersetzungsart::Schliessen => t!(
            format!("Fehlendes „{neu}“ ergänzen"),
            format!("Add missing “{neu}”")
        ),
        Ersetzungsart::Doppelpunkt => t!("Doppelpunkt ergänzen", "Add colon").to_owned(),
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
        Ersetzungsart::GrenzenTauschen => t!(
            format!("Grenzen tauschen: „{neu}“"),
            format!("Swap the limits: “{neu}”")
        ),
    }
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
        let t = "a\nquantity b [m] design 0,04..0,2 \"Maß 1,5\" # 2,5\nc 1,2\n";
        assert_eq!(
            dezimalpunkte(t, 2),
            Some((
                2,
                "a\nquantity b [m] design 0.04..0.2 \"Maß 1,5\" # 2,5\nc 1,2\n".to_owned()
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
            let art = match g.art() {
                Some(Art::Waehlbar) => t!(", Entwurfsgröße (design)", ", design variable"),
                Some(Art::Abzudecken) => t!(", Anforderung (demand)", ", requirement (demand)"),
                Some(Art::Unsicher) => t!(", unsicher (uncertain)", ", uncertain"),
                None => "",
            };
            let b = g.beschreibung().unwrap_or("");
            if b.is_empty() {
                t!(
                    format!("Größe {} [{}]{art}", n, g.einheit()),
                    format!("quantity {} [{}]{art}", n, g.einheit())
                )
            } else {
                t!(
                    format!("{b}: Größe {} [{}]{art}", n, g.einheit()),
                    format!("{b}: quantity {} [{}]{art}", n, g.einheit())
                )
            }
        }
        Bedeutung::Groesse(None) => {
            t!(format!("Größe {}", n), format!("quantity {}", n))
        }
        Bedeutung::Auswahl { werte } => {
            t!(
                format!("Auswahl {}: {}", n, werte.join(", ")),
                format!("choice {}: {}", n, werte.join(", "))
            )
        }
        Bedeutung::Katalog { zeilen } => {
            t!(
                format!("Katalog {} mit {} Zeilen", n, zeilen.len()),
                format!("catalog {} with {} rows", n, zeilen.len())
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
