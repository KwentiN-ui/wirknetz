//! Befehle aus dem Bild einer Ebene (GUI Scheibe 2): Größen und Blöcke anlegen, verbinden,
//! heben, ändern, umbenennen, entfernen.
//!
//! Jeder Befehl ist eine Änderung von einem Stand zum nächsten. Die App setzt keinen
//! Modelltext zusammen: Er schickt einen typisierten Befehl, der Dienst lässt ihn den Kern
//! am Quelltext ausführen und speichert nur, wenn die Datei danach keinen eigenen Fehler
//! hat. Der Text bleibt die einzige Wahrheit. Wo die Elemente im Bild liegen, steht nicht
//! im Text: Der Dienst ordnet jede Ebene allein aus den Beziehungen an.

use serde::{Deserialize, Serialize};

use crate::{DateiPfad, Ebenenwahl, Meldung, Neugelesen, Ordnerstand};

/// Ein Element einer Ebene in der Schreibweise der Adresse: `groesse:d1`, `block:Umfangskraft`,
/// `auswahl:Werkstoff`, `teil:s1`.
pub type Elementwahl = String;

/// Für welche Knoten ein Befehl zu Plätzen gilt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Platzauswahl {
    /// Diese Elemente.
    Elemente(Vec<Elementwahl>),
    /// Alle Knoten der gezeigten Ebene.
    GanzeEbene,
}

/// Was eine neue oder geänderte Größe angibt. Leere Felder bleiben weg.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Groessenangaben {
    /// Formelzeichen.
    pub name: String,
    /// Einheit; leer heißt `1`.
    pub einheit: String,
    /// Bereich als Text (`0.02..0.1`), leer ohne.
    pub bereich: String,
    /// Beschreibung.
    pub beschreibung: String,
    /// Anschluss (nur im Baustein).
    #[serde(default)]
    pub anschluss: bool,
    /// Laufgröße mit Grenzen, Verlauf über einer Laufgröße oder (Vorgabe) eine Zahl.
    /// Eine Laufgröße schreibt keinen Bereich.
    #[serde(default)]
    pub lauf: crate::Laufrolle,
    /// Neue Wertemenge (stetig, ganzzahlig, aus einer Liste); `None` behält die alte.
    #[serde(default)]
    pub menge: Option<crate::Wertemenge>,
}

/// Die nächste Stufe eines Blocks auf der Leiter der Wissensformen, oder eine Formel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Blockstufe {
    /// Abhängigkeit zwischen diesen Größen.
    Abhaengigkeit(Vec<String>),
    /// Waage: Größen, die mitlaufen, und Größen, die gegenläufig laufen.
    Waage {
        /// Linke Seite.
        links: Vec<String>,
        /// Rechte Seite.
        rechts: Vec<String>,
    },
    /// Stärke: Exponent je Größe.
    Staerke(Vec<(String, f64)>),
    /// Eine Formel, ein Nachweis oder ein anderer Inhalt als Text, wie der Nutzer ihn schreibt.
    Text(String),
}

/// Ein Befehl an eine Ebene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Befehl {
    /// Eine Größe anlegen. Ist der Name vergeben, nimmt der Dienst den nächsten
    /// freien (`x2`, …).
    GroesseAnlegen {
        /// Angaben.
        angaben: Groessenangaben,
    },
    /// Einen Block als Abhängigkeit zwischen Größen anlegen (ein gezogener Block). Ohne
    /// Größen ein leerer Block (`depends` ohne Liste), der in den Eigenschaften Größen,
    /// Formel und Namen bekommt.
    BlockAnlegen {
        /// Wunschname; leer: „Zusammenhang“.
        name: String,
        /// Die beteiligten Größen; leer: ein leerer Block.
        groessen: Vec<String>,
    },
    /// Einen Nachweis `links <= rechts` anlegen.
    NachweisAnlegen {
        /// Wunschname.
        name: String,
        /// Linke Seite.
        links: String,
        /// Rechte Seite.
        rechts: String,
    },
    /// Einen Block mit einer Formel anlegen (`v = der(x)`), etwa zwischen Verläufen, die
    /// keine Abhängigkeit kennen. Ohne Namen nennt der Dienst den Block nach der
    /// Beschreibung der ersten Größe der Formel.
    FormelblockAnlegen {
        /// Wunschname; leer: aus der Formel.
        name: String,
        /// Die Formel, wie der Nutzer sie schreibt.
        formel: String,
    },
    /// Eine Randbedingung eines Verlaufs anlegen. Mit `neu` legt der Dienst die Größe der
    /// rechten Seite an und schreibt die Bedingung als Kurzform ihrer Zeile:
    /// `quantity x0 [m] = x(0)` (Wunschname in `neu`; ist er vergeben, der nächste freie;
    /// `rechts` bleibt dann unbenutzt). Ohne `neu` den Block `feld(stelle) = rechts`, mit
    /// einer Ableitung `der(feld, ordnung)(stelle) = rechts`. Gewählt bleibt danach der
    /// Verlauf (`groesse:feld`).
    RandbedingungAnlegen {
        /// Der Verlauf.
        feld: String,
        /// Ordnung der Ableitung, 0 für den Wert selbst.
        ordnung: u8,
        /// Die Stelle als Formel in der Einheit der Laufgröße, etwa `0`, `L` oder `L/2`.
        stelle: String,
        /// Die rechte Seite als Formel, etwa `v0` oder `0[m]`.
        rechts: String,
        /// Eine neue Größe für die rechte Seite.
        neu: Option<Groessenangaben>,
    },
    /// Eine Größe an einen Block hängen (Abhängigkeit, Waage auf der linken Seite, Stärke
    /// mit Exponent 1) oder sie lösen.
    Verbinden {
        /// Der Block.
        block: String,
        /// Die Größe.
        groesse: String,
        /// Lösen statt verbinden.
        loesen: bool,
    },
    /// Den Inhalt eines Blocks ersetzen: heben auf der Leiter oder Formel schreiben.
    Inhalt {
        /// Der Block.
        block: String,
        /// Der neue Inhalt.
        stufe: Blockstufe,
    },
    /// Den ganzen Text eines Blocks ersetzen, Kopf und Zeilen, wie in der Datei: etwa eine
    /// Stufentabelle (`steps`), eine Kennlinie (`curve`) oder Fälle (`cases`) schreiben.
    /// Die Einrückung der Ebene setzt der Dienst davor. Gewählt ist danach der Block mit
    /// dem Namen aus dem neuen Kopf.
    Blocktext {
        /// Der Block.
        block: String,
        /// Der neue Text, erste Zeile ohne Einrückung.
        text: String,
    },
    /// Eine Zeile in einen Block einfügen: in einen Block mit mehreren Zeilen vor die Zeile
    /// Nr. `an` (ab 0; die Zahl der Zeilen hängt an), in einen einzeiligen Block nach seiner
    /// Zeile (er wird dabei zum Block mit mehreren Zeilen). Gewählt ist danach der Block.
    ZeileEinfuegen {
        /// Der Block (Name der Gruppe, bei einem einzeiligen Block sein Name).
        block: String,
        /// Vor welche Zeile (ab 0).
        an: usize,
        /// Zeilenname, wenn die Zeile einen trägt.
        name: Option<String>,
        /// Inhalt der Zeile wie hinter `block X:`.
        inhalt: String,
    },
    /// Name und Inhalt der Zeile Nr. `nummer` (ab 0) eines Blocks mit mehreren Zeilen setzen;
    /// nur diese Zeile der Datei ändert sich.
    ZeileAendern {
        /// Der Block (Name der Gruppe).
        block: String,
        /// Nummer der Zeile (ab 0).
        nummer: usize,
        /// Zeilenname, wenn die Zeile einen trägt.
        name: Option<String>,
        /// Neuer Inhalt.
        inhalt: String,
    },
    /// Die Zeile Nr. `nummer` (ab 0) aus einem Block mit mehreren Zeilen löschen; die letzte
    /// Zeile bleibt (dafür gibt es das Entfernen des Blocks).
    ZeileEntfernen {
        /// Der Block (Name der Gruppe).
        block: String,
        /// Nummer der Zeile (ab 0).
        nummer: usize,
    },
    /// Die Zeile Nr. `von` so verschieben, dass sie danach Nr. `nach` ist (beide ab 0).
    ZeileVerschieben {
        /// Der Block (Name der Gruppe).
        block: String,
        /// Bisherige Nummer.
        von: usize,
        /// Neue Nummer.
        nach: usize,
    },
    /// Mehrere Blöcke (einzeilige oder solche mit mehreren Zeilen) zu einem Block `name` mit
    /// mehreren Zeilen zusammenfassen; er steht an der Stelle des ersten. Gewählt ist danach
    /// der neue Block.
    BloeckeZusammenfassen {
        /// Die Blöcke (Namen; bei einer Gruppe ihr Name).
        bloecke: Vec<String>,
        /// Name des neuen Blocks.
        name: String,
    },
    /// Einen Block mit mehreren Zeilen in einzelne Blöcke aufteilen, einen je Zeile.
    GruppeAufteilen {
        /// Der Block (Name der Gruppe).
        block: String,
    },
    /// Die Zeile Nr. `nummer` (ab 0) aus dem Block lösen: sie wird ein eigener einzeiliger
    /// Block hinter ihm. Gewählt ist danach der neue Block.
    ZeileHerausloesen {
        /// Der Block (Name der Gruppe).
        block: String,
        /// Nummer der Zeile (ab 0).
        nummer: usize,
    },
    /// Den ganzen Text einer Auswahl oder eines Katalogs ersetzen, Kopf und Zeilen, wie in
    /// der Datei (`choice …` oder `catalog …`). Die Einrückung der Ebene setzt der Dienst
    /// davor. Gewählt ist danach die Auswahl mit dem Namen aus dem neuen Kopf.
    Auswahltext {
        /// Die Auswahl oder der Katalog.
        auswahl: String,
        /// Der neue Text, erste Zeile ohne Einrückung.
        text: String,
    },
    /// Die Angaben einer Größe ändern (nicht den Namen).
    GroesseAendern {
        /// Name der Größe.
        name: String,
        /// Neue Angaben; ihr Name wird nicht benutzt.
        angaben: Groessenangaben,
    },
    /// Die Formel der Kurzform `quantity A [m^2] = Formel` setzen, ersetzen oder (leer)
    /// wegnehmen.
    Groessenformel {
        /// Name der Größe.
        name: String,
        /// Die Formel (rechte Seite), wie der Nutzer sie schreibt; leer: keine.
        formel: String,
    },
    /// Die Formel einer Größe in einen gleichnamigen Block `block A: A = Formel`
    /// umwandeln. Gewählt ist danach der Block.
    FormelAlsBlock {
        /// Name der Größe.
        groesse: String,
    },
    /// Einen Block `block A: A = Formel` in die Formel der Größe `A` umwandeln. Gewählt ist
    /// danach die Größe.
    BlockAlsFormel {
        /// Name des Blocks.
        block: String,
    },
    /// Ein Element umbenennen, mit allen Verweisen in allen Dateien des Ordners.
    Umbenennen {
        /// Das Element.
        element: Elementwahl,
        /// Der neue Name.
        neu: String,
    },
    /// Den Namen an einer Stelle des Texts der Datei umbenennen (F2 im Code), mit allen
    /// Verweisen in allen Dateien des Ordners. Was dort steht (Größe, Block, Teil, Punkt,
    /// Wert eines Katalogs …), sagt das Verzeichnis des Kerns.
    UmbenennenAn {
        /// Zeile, ab 1.
        zeile: usize,
        /// Spalte, ab 1, in Zeichen.
        spalte: usize,
        /// Der neue Name.
        neu: String,
    },
    /// Elemente entfernen.
    Entfernen(Vec<Elementwahl>),
    /// Die Mitte von Knoten im Bild setzen (`@ x, y` an ihrer Zeile): je Element der neue
    /// Platz. Der Dienst rundet aufs 10er-Raster; mehrere Elemente sind ein Zug (gemeinsames
    /// Ziehen).
    PlatzSetzen(Vec<(Elementwahl, i32, i32)>),
    /// Knoten um 90° im Uhrzeigersinn weiterdrehen, jeden um seine eigene Drehung (auch
    /// eine, die die Anordnung gewählt hat); schreibt `rotate`.
    Drehen(Vec<Elementwahl>),
    /// Knoten spiegeln (links und rechts tauschen), jeden für sich; schreibt `mirror`.
    Spiegeln(Vec<Elementwahl>),
    /// Plätze und Drehungen an die Automatik zurückgeben: entfernt `@`, `rotate` und
    /// `mirror`, andere Metadaten bleiben.
    PlatzFreigeben(Platzauswahl),
    /// Die Plätze, die die Automatik gerade gewählt hat (aufs 10er-Raster gerundet), und
    /// ihre Drehungen in den Text schreiben; Knoten mit Platz bleiben, wie sie sind.
    PlatzFesthalten(Platzauswahl),
    /// Ein Befehl an ein Werkzeug (Skizze …) der Datei; Rückgängig wie bei jedem Befehl.
    Werkzeug {
        /// Der Name des Werkzeugs.
        werkzeug: String,
        /// Der Befehl.
        befehl: crate::Werkzeugbefehl,
    },
    /// Ein neues, leeres Werkzeug am Ende der Datei anlegen. Ist der Name vergeben, nimmt
    /// der Dienst den nächsten freien.
    WerkzeugAnlegen {
        /// Welches Werkzeug.
        art: crate::Werkzeugart,
        /// Wunschname.
        name: String,
    },
    /// Ein Werkzeug (eine Skizze) kopieren: die Kopie steht direkt hinter dem Original unter
    /// dem nächsten freien Namen (`Profil2`); der Name kommt in der Antwort als
    /// `werkzeug:<Name>` zurück (`waehle`), wie bei [`Befehl::WerkzeugAnlegen`].
    WerkzeugKopieren {
        /// Das Werkzeug, das kopiert wird.
        werkzeug: String,
    },
    /// Größen eines Bausteins zu Anschlüssen machen (`port` statt `quantity`) oder
    /// zurück. Nur in der Ebene eines Bausteins.
    Anschluss {
        /// Namen der Größen.
        groessen: Vec<String>,
        /// Anschluss (sonst: wieder eine gewöhnliche Größe).
        an: bool,
    },
    /// Einen Anschluss mit Art (`port name: Flange`) in den Baustein der Ebene setzen. Nur
    /// in der Ebene eines Bausteins.
    AnschlussAnlegen {
        /// Die Anschlussart.
        art: String,
        /// Wunschname; leer: der erste freie aus `a`, `b`, `c`, …
        name: String,
        /// Die Datei der Art, wenn es nicht die Datei der Ebene ist: Der Name kommt in die
        /// `import`-Zeile, wenn nötig.
        #[serde(default)]
        datei: Option<DateiPfad>,
    },
    /// Ein Teil eines Bausteins einsetzen, mit Ort.
    TeilAnlegen {
        /// Der Baustein.
        baustein: String,
        /// Wunschname; leer: aus dem Namen des Bausteins. Ist er vergeben, nimmt der Dienst
        /// den nächsten freien.
        name: String,
        /// Jeden Anschluss des Bausteins gleich übergeben, für den die Ebene eine Größe
        /// gleichen Namens hat.
        gleichnamige: bool,
        /// Die Datei des Bausteins, wenn es nicht die Datei der Ebene ist
        /// ([`crate::Bausteinwahl::aus`]): Der Name kommt in die `import`-Zeile, wenn nötig.
        #[serde(default)]
        datei: Option<DateiPfad>,
        /// Hat der Baustein einen Beispielpunkt (`point` im `component`), kommen dessen Werte
        /// mit dem Namen des Teils davor in diesen Punkt (angelegt, wenn es ihn nicht gibt);
        /// nur für Größen, die nicht schon übergeben sind, und nur auf der obersten Ebene.
        /// Leer: der erste Punkt der Datei, ohne Punkt ein neuer `Beispiel`. `None`: keine
        /// Beispielwerte.
        #[serde(default)]
        beispiel_in: Option<String>,
        /// Die Mitte des Teils im Bild (`@ x, y`, vom Dienst aufs 10er-Raster gerundet), etwa
        /// die Ablagestelle beim Ziehen aus der Bibliothek. `None`: automatisch angeordnet.
        #[serde(default)]
        platz: Option<(i32, i32)>,
    },
    /// Eine Größe eines Teils mit einer Größe der Ebene gleichsetzen (Übergabe); was dort
    /// übergeben war, wird ersetzt.
    Uebergabe {
        /// Das Teil.
        teil: String,
        /// Die Größe in seinem Baustein.
        innen: String,
        /// Die Größe der Ebene (oder ein Pfad in ein anderes Teil).
        aussen: String,
    },
    /// Zwei Plätze zweier Teile verbinden: beide hängen danach an derselben Größe der
    /// Ebene, die der Befehl anlegt, wenn keine da ist (mit Ort).
    TeileVerbinden {
        /// Teil und Größe im Baustein des ersten.
        a: (String, String),
        /// Teil und Größe im Baustein des zweiten.
        b: (String, String),
    },
    /// Einen Platz eines Teils nach außen führen: eine neue Größe der Ebene mit Einheit,
    /// Art und Beschreibung der Größe im Baustein anlegen (Name wie innen, sonst der nächste
    /// freie) und sie übergeben.
    UebergabeNeu {
        /// Das Teil.
        teil: String,
        /// Die Größe in seinem Baustein.
        innen: String,
    },
    /// Die Übergabe einer Größe eines Teils entfernen.
    Trennen {
        /// Das Teil.
        teil: String,
        /// Die Größe in seinem Baustein.
        innen: String,
    },
    /// Die gewählten Elemente der Ebene (`art:name`: Größen, Blöcke, Teile, Auswahlen,
    /// Kataloge) zu einem neuen Baustein machen; an ihre Stelle tritt ein Teil. Leere
    /// Namen lässt der Kern wählen.
    Zusammenfassen {
        /// Die Elemente.
        elemente: Vec<Elementwahl>,
        /// Name des Bausteins; leer: frei gewählt (`Gruppe`, …).
        baustein: String,
        /// Name des Teils; leer: wie der Baustein, klein begonnen.
        teil: String,
    },
    /// Ein Teil auflösen: sein Inhalt kommt auf die Ebene, das Teil fällt weg.
    Aufloesen {
        /// Das Teil.
        teil: String,
    },
    /// Das Symbol des Bausteins der Ebene setzen (der ganze Abschnitt `symbol` in einem
    /// Stand; leer entfernt ihn). Nur in der Ebene eines Bausteins.
    Symbol(crate::Symbolbild),
    /// Einen Katalog oder eine Auswahl bearbeiten (Scheibe 5, Teil B): eine Zelle, eine
    /// Zeile, eine Spalte oder ein neuer Katalog.
    Katalog(crate::Katalogaenderung),
    /// Werte und Wahlen eines Punkts setzen oder entfernen (eine Zelle des Gitters, ein
    /// Zug). Nur auf der obersten Ebene.
    PunktWerte {
        /// Der Punkt.
        punkt: String,
        /// Die Änderungen, alle oder keine.
        aenderungen: Vec<crate::Punktsetzung>,
    },
    /// Einen Punkt anlegen (Spalte im Gitter, „als Punkt speichern“). Ist der Name
    /// vergeben, nimmt der Dienst ohne `ersetzen` den nächsten freien; mit `ersetzen`
    /// bekommt der bestehende Punkt genau diese Werte und Wahlen (an seinem Platz).
    PunktAnlegen {
        /// Wunschname; leer: „Punkt“.
        name: String,
        /// Werte: Name oder Pfad der Größe und Wert als Text.
        werte: Vec<(String, String)>,
        /// Wahlen: Auswahl und Zeile.
        wahlen: Vec<(String, String)>,
        /// Einen gleichnamigen Punkt überschreiben.
        ersetzen: bool,
    },
    /// Eine Frage als Abschnitt `question` speichern (Scheibe 4, Teil C). Ohne `ersetzen`
    /// lehnt der Dienst einen vergebenen Namen ab; mit `ersetzen` tritt die Frage an die
    /// Stelle der gleichnamigen. Nur auf der obersten Ebene.
    FrageSpeichern {
        /// Name, ein Wort.
        name: String,
        /// Beschreibung; leer: keine.
        beschreibung: String,
        /// Die Paare der Adresse, die die Frage stellen (Frage und Vorgabe der Suche).
        abfrage: Vec<(String, String)>,
        /// Eine gleichnamige Frage überschreiben.
        ersetzen: bool,
    },
    /// Aus den gespeicherten Fragen nehmen, was es im Modell nicht (mehr) gibt (Größen,
    /// Nachweise, Startpunkt, Auswahlen, Zeilen), etwa nach einer Änderung in der
    /// Codeansicht. Nichts zu nehmen: unverändert.
    FragenAufraeumen,
    /// Eine Stelle der Datei ersetzen, wenn dort noch `alt` steht (ein Vorschlag des
    /// Kerns, etwa zu einer gespeicherten Frage).
    Ersetzen {
        /// Zeile, ab 1.
        zeile: usize,
        /// Spalte in Zeichen, ab 1.
        spalte: usize,
        /// Länge in Zeichen.
        laenge: usize,
        /// Was dort stehen muss.
        alt: String,
        /// Was hin soll.
        neu: String,
    },
    /// Mehrere Befehle nacheinander als ein Stand und ein Schritt für Rückgängig.
    Mehrere(Vec<Befehl>),
    /// Dateien zurücksetzen (Rückgängig): Jede muss noch ihren Text `nachher` haben und
    /// bekommt `vorher` zurück, alle in einem Zug. Für Wiederholen vertauscht die App
    /// beide.
    Zuruecksetzen(Vec<Aenderung>),
}

/// Ein Befehl an die Ebene einer Datei.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BefehlAnfrage {
    /// Die Datei, in der die Ebene steht ([`crate::Ebenenkopf::datei`]).
    pub datei: DateiPfad,
    /// Die Ebene.
    pub ebene: Ebenenwahl,
    /// Der Stand, auf dem das Bild gezeichnet war.
    pub stand: Ordnerstand,
    /// Der Befehl.
    pub befehl: Befehl,
    /// Nur prüfen und sagen, was geschähe ([`Befehlsergebnis::Vorschau`]); nichts
    /// speichern.
    #[serde(default)]
    pub nur_vorschau: bool,
}

/// Eine Datei vor und nach einem Befehl, für Rückgängig.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Aenderung {
    /// Die Datei.
    pub datei: DateiPfad,
    /// Text davor.
    pub vorher: String,
    /// Text danach.
    pub nachher: String,
}

/// Antwort auf einen Befehl.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Befehlsergebnis {
    /// Ausgeführt und gespeichert.
    Gespeichert {
        /// Der neue Stand.
        stand: Ordnerstand,
        /// Die neu gelesenen Dateien.
        neu_gelesen: Vec<Neugelesen>,
        /// Die geänderten Dateien.
        aenderungen: Vec<Aenderung>,
        /// Das Element, das jetzt gewählt sein soll (das neue oder umbenannte), `art:name`.
        waehle: Option<Elementwahl>,
        /// Was der Befehl dazu sagt und anbietet.
        #[serde(default)]
        nachsatz: Box<Nachsatz>,
    },
    /// Nichts zu tun (der Text bliebe gleich).
    Unveraendert,
    /// Nicht ausgeführt: Seit dem Stand hat sich der Ordner geändert.
    Veraltet {
        /// Der aktuelle Stand.
        stand: Ordnerstand,
    },
    /// Nicht ausgeführt: Der Befehl geht nicht oder ergäbe einen Fehler.
    Abgelehnt {
        /// Warum, als Satz.
        grund: String,
        /// Die Fehler, die er erzeugt hätte.
        meldungen: Vec<Meldung>,
        /// Befehle, die das Hindernis beheben (etwa „mit diesen Blöcken entfernen“).
        #[serde(default)]
        vorschlaege: Vec<Folgevorschlag>,
        /// Elemente, die das Hindernis sind (etwa die Blöcke, die eine Größe benutzen).
        #[serde(default)]
        zeige: Vec<Elementwahl>,
    },
    /// Nicht ausgeführt: Der Dienst läuft nur lesend.
    NurLesen,
    /// Antwort auf [`BefehlAnfrage::nur_vorschau`]: Der Befehl ginge, ohne Fehler; nichts
    /// ist gespeichert.
    Vorschau {
        /// Was geschähe, als Sätze.
        hinweis: String,
        /// Die Dateien, die sich änderten.
        dateien: Vec<DateiPfad>,
        /// Der Name, den der Dienst für ein leeres Namensfeld gewählt hat (Zusammenfassen:
        /// der des Bausteins), zum Vorbelegen des Felds.
        #[serde(default)]
        name: Option<String>,
    },
}

/// Was ein gespeicherter Befehl dazu sagt und anbietet.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Nachsatz {
    /// Ein Satz zum Ergebnis, wenn der Befehl mehr getan hat als gewünscht (etwa eine
    /// Übergabe ersetzt); leer sonst.
    pub hinweis: String,
    /// Befehle, die sich danach anbieten (etwa: die Größe entfernen, die niemand mehr
    /// benutzt).
    pub angebote: Vec<Folgevorschlag>,
}

/// Ein Befehl, den die Oberfläche nach einer Ablehnung als Knopf anbietet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Folgevorschlag {
    /// Aufschrift des Knopfs.
    pub text: String,
    /// Was der Knopf ausführt.
    pub befehl: Befehl,
}

/// Exponent als kurze Zahl (`-0.75`, `2`).
fn exponent(e: f64) -> String {
    let t = format!("{e}");
    t.strip_suffix(".0")
        .map_or_else(|| t.clone(), str::to_owned)
}

/// Gleich bis auf Groß- und Kleinschreibung und Leerraum am Rand.
fn gleich(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

fn namen(s: &str) -> Vec<String> {
    s.split(',')
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty())
        .collect()
}

impl Blockstufe {
    /// Liest den Inhalt eines Blocks unterhalb des Verlaufs (`depends a, b`,
    /// `balance a | b, c`, `scaling a * b^-0.75`); `None` für jeden anderen Inhalt.
    #[must_use]
    pub fn aus_text(text: &str) -> Option<Self> {
        let text = text.trim();
        let (wort, inhalt) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
        match wort {
            "depends" => Some(Self::Abhaengigkeit(namen(inhalt))),
            "balance" => {
                let (l, r) = inhalt.split_once('|').unwrap_or((inhalt, ""));
                Some(Self::Waage {
                    links: namen(l),
                    rechts: namen(r),
                })
            }
            "scaling" => Some(Self::Staerke(
                inhalt
                    .split('*')
                    .filter_map(|t| {
                        let t = t.trim();
                        if t.is_empty() {
                            return None;
                        }
                        Some(match t.split_once('^') {
                            Some((n, e)) => (
                                n.trim().to_owned(),
                                e.trim()
                                    .trim_matches(['(', ')'])
                                    .parse::<f64>()
                                    .unwrap_or(1.0),
                            ),
                            None => (t.to_owned(), 1.0),
                        })
                    })
                    .collect(),
            )),
            _ => None,
        }
    }

    /// Der Inhalt als Text hinter dem Doppelpunkt des Blocks.
    #[must_use]
    pub fn text(&self) -> String {
        let liste = |v: &[String]| {
            v.iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(", ")
        };
        match self {
            Self::Abhaengigkeit(g) => format!("depends {}", liste(g)),
            Self::Waage { links, rechts } => {
                format!("balance {} | {}", liste(links), liste(rechts))
            }
            Self::Staerke(g) => {
                let terme: Vec<String> = g
                    .iter()
                    .map(|(name, e)| {
                        if (*e - 1.0).abs() > f64::EPSILON {
                            format!("{}^{}", name.trim(), exponent(*e))
                        } else {
                            name.trim().to_owned()
                        }
                    })
                    .collect();
                format!("scaling {}", terme.join(" * "))
            }
            Self::Text(s) => s.trim().to_owned(),
        }
    }

    /// Die Größen der Stufe in ihrer Reihenfolge (bei einem Text keine).
    #[must_use]
    pub fn groessen(&self) -> Vec<String> {
        match self {
            Self::Abhaengigkeit(g) => g.clone(),
            Self::Waage { links, rechts } => links.iter().chain(rechts).cloned().collect(),
            Self::Staerke(g) => g.iter().map(|(n, _)| n.clone()).collect(),
            Self::Text(_) => Vec::new(),
        }
    }

    /// Dieselbe Stufe mit der Größe dazu (Waage: links, Stärke: Exponent 1) oder ohne sie;
    /// `None`, wenn sich nichts ändert oder die Stufe ein Text ist.
    #[must_use]
    pub fn verbunden(self, groesse: &str, loesen: bool) -> Option<Self> {
        let drin = |v: &[String]| v.iter().any(|n| gleich(n, groesse));
        match self {
            Self::Abhaengigkeit(mut v) => {
                if loesen {
                    let vorher = v.len();
                    v.retain(|n| !gleich(n, groesse));
                    (v.len() != vorher).then_some(Self::Abhaengigkeit(v))
                } else if drin(&v) {
                    None
                } else {
                    v.push(groesse.to_owned());
                    Some(Self::Abhaengigkeit(v))
                }
            }
            Self::Waage {
                mut links,
                mut rechts,
            } => {
                if loesen {
                    let vorher = links.len() + rechts.len();
                    links.retain(|n| !gleich(n, groesse));
                    rechts.retain(|n| !gleich(n, groesse));
                    (links.len() + rechts.len() != vorher).then_some(Self::Waage { links, rechts })
                } else if drin(&links) || drin(&rechts) {
                    None
                } else {
                    links.push(groesse.to_owned());
                    Some(Self::Waage { links, rechts })
                }
            }
            Self::Staerke(mut v) => {
                if loesen {
                    let vorher = v.len();
                    v.retain(|(n, _)| !gleich(n, groesse));
                    (v.len() != vorher).then_some(Self::Staerke(v))
                } else if v.iter().any(|(n, _)| gleich(n, groesse)) {
                    None
                } else {
                    v.push((groesse.to_owned(), 1.0));
                    Some(Self::Staerke(v))
                }
            }
            Self::Text(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Blockstufe;

    #[test]
    fn leiter_hin_und_zurueck() {
        let s =
            Blockstufe::aus_text("balance I | h, t_w").unwrap_or(Blockstufe::Text(String::new()));
        assert_eq!(s.text(), "balance I | h, t_w");
        let s = Blockstufe::aus_text("scaling m_K^1 * Q^-0.75")
            .unwrap_or(Blockstufe::Text(String::new()));
        assert_eq!(s.text(), "scaling m_K * Q^-0.75");
        let s = s
            .verbunden("v", false)
            .unwrap_or(Blockstufe::Text(String::new()));
        assert_eq!(s.text(), "scaling m_K * Q^-0.75 * v");
        let a = Blockstufe::aus_text("depends a, b").unwrap_or(Blockstufe::Text(String::new()));
        assert!(a.clone().verbunden("A", false).is_none());
        assert_eq!(
            a.verbunden("a", true).map(|s| s.text()).as_deref(),
            Some("depends b")
        );
        assert!(Blockstufe::aus_text("F = m*a").is_none());
    }
}
