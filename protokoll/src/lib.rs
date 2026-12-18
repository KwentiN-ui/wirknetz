//! Datentypen zwischen der App und dem Dienst.
//!
//! Das Protokoll kennt den Rechenkern nicht. Kennungen sind die Namen aus dem Modell,
//! jeweils als eigener Typ ([`GroesseName`], [`BlockName`], ...). Der Dienst prüft jede
//! Kennung gegen das Modell, bevor er damit rechnet.
//!
//! Richtung Dienst gehen Zahlen als Text, so wie eingegeben; der Dienst liest sie mit der
//! Zahlenregel des Kerns. Richtung App gehen Zahlen als `f64`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

/// Text in der Sprache der laufenden Anfrage ([`wirknetz_sprache::jetzt`]); beide Texte sind
/// Pflicht.
macro_rules! t {
    ($de:expr, $en:expr $(,)?) => {
        wirknetz_sprache::de_en!(wirknetz_sprache::jetzt(); $de, $en)
    };
}

/// `write!` mit je einem Formattext für Deutsch und Englisch und denselben Werten.
macro_rules! schreibe {
    ($f:expr, $de:literal, $en:literal $(, $wert:expr)* $(,)?) => {
        match wirknetz_sprache::jetzt() {
            wirknetz_sprache::Sprache::De => write!($f, $de $(, $wert)*),
            wirknetz_sprache::Sprache::En => write!($f, $en $(, $wert)*),
        }
    };
}

mod abgleich;
mod antwort;
mod befehl;
mod bestes;
mod bild;
mod datei;
mod diskret;
mod ebene;
mod editor;
mod fall;
mod fehler;
mod frage;
mod frueh;
mod gespeichert;
mod gitter;
mod herkunft;
mod kasten;
mod kennung;
pub mod kurzreferenz;
mod lauf;
mod projekt;
mod rechengang;
mod tabellen;
mod teilform;
mod varianten;
mod verlauf;
mod weitere;
mod werkzeug;

pub use abgleich::{
    AbgleichAnfrage, AbgleichAntwort, Begrenzung, Datenreihe, Festlegung, FreiesErgebnis, Freiheit,
    Halt, Kurve, Kurvenpunkt, Rand, SpaltenRolle, Stand, Vergleich, Zelle,
};
pub use antwort::{
    Abstand, AbstandErsterOrdnung, Abtasthinweis, Anfangswertinfo, Antwort, Ausschnitt, Beitrag,
    Bereich, Bewertung, BlockForm, BlockInfo, Blockzeile, Einfluss, Ergebnis, GRUPPE_KOPF,
    GRUPPE_ZEILE, Gliedvon, Grenzen, GroesseInfo, LadeFehler, Laufrolle, Liste, ModellEintrag,
    ModellZustand, Nachweis, NachweisStand, NichtAuswertbar, PunktInfo, PunktWert, Reichweite,
    Richtung, Spaltenauskunft, Spielraum, Startauskunft, Stuetze, Stuetzen, Ueberbestimmt,
    Ueberzaehlig, Verzeichnis, Wertart, Widerspruchsstand, Wirkform, Wirkung, Zeilengroesse,
    Zeitangaben, Zustand,
};
pub use befehl::{
    Aenderung, Befehl, BefehlAnfrage, Befehlsergebnis, Blockstufe, Elementwahl, Folgevorschlag,
    Groessenangaben, Nachsatz, Platzauswahl,
};
pub use bestes::{
    ARBEITSPUNKT, AUSLEGUNGSFALL_SCHLUESSEL, Auslegungsfall, BestesAnfrage, BestesAntwort,
    BestesErgebnis, BestesFehler, Bindend, Freiwert, Guete, Loesbarkeitsgrenze, Optimiert,
    Randherkunft, Suchrand, Suchvorgabe, VARIIERT_SCHLUESSEL, Verletzt, Vorschlag,
    Vorschlagsnachweis, ZIEL_SCHLUESSEL, Zielrichtung,
};
pub use bild::{
    BildAnfrage, BildRolle, Blockbild, KATALOG_ZEILEN_BILD, Kante, Kasten, Knoten, KnotenArt,
    KnotenNr, Lage, Rahmen,
};
pub use datei::{
    Angelegt, AnlegeAnfrage, AnlegeFehler, Bauhinweis, Bauhinweisart, DateiEintrag, DateiFehler,
    DateiPfad, DateiText, Dateiart, Dateiliste, ENDUNG, Gesetzt, KopieAnfrage, Kopiert, Meldung,
    MeldungsAnfrage, Meldungsart, Modellgueltigkeit, Modellmeldungen, Neugelesen, Ordnerstand,
    PfadFehler, PruefAnfrage, Pruefung, Rechenstand, SetzAnfrage, TextAnfrage, Textstelle,
    Umbenannt, UmbenennAnfrage,
};
pub use diskret::{
    AuswahlInfo, Katalogtabelle, Katalogzeile, Nachbarn, Nachbarnachweis, Nachbarwahl,
    Nachbarzeile, Nachgerechnet, Wahl, Wahlpruefung, Weiterart, Weitere, Wertemenge,
    WirkungAnfrage, WirkungAntwort, Wirkungsquelle,
};
pub use ebene::{
    Abzweig, Abzweigart, Anschlussartbild, Artglied, BausteinEintrag, Bausteinwahl, Bauzustand,
    Bilanz, Dateiuebersicht, Drehung, EbenenAnfrage, EbenenFehler, Ebenenbild, Ebenenelement,
    Ebeneninhalt, Ebenenknoten, Ebenenkopf, Ebenenlage, Ebenenwahl, Einsatz, Elementwert,
    FUNDE_HOECHSTENS, FindAnfrage, Findvorschlag, Fund, GRENZE_EBENE, INNENRAND, Platzlage,
    SYMBOL_KASTEN, Stummel, Symbolbild, Symbolform, Symboltextstueck, TABELLENZEILE,
    TEIL_ANSCHLUSS, TEIL_KOPF, TeilEintrag, Teilanschluss, Teilnachweise, UebersichtAnfrage,
    VORSCHLAEGE_HOECHSTENS, Verbindung, Verbindungsart, Verwendung, Verwendungswerte, Wegpunkt,
    WerkzeugInfo, Werkzeuganteil, ZEICHENBREITE, Zeilen, anschlussplaetze, anschlussplatz,
    anschlussreihen, breite_fuer, platzenden, spaltenzeile_dy, symbolpunkt, zeichen_in,
};
pub use editor::{
    EditorOrt, Editorargument, Editorersetzung, Editorform, Editorkorrektur, Editorschluessel,
    Editorsignatur, Editorvorschlaege, Editorvorschlag, FormelOrt,
};
pub use fall::{
    Bedingung, Belegt, Blockinhalt, FallInfo, Fallpruefung, Fallstand, Fallvergleich, Fallwahl,
    KennlinieInfo, SKIZZE_PUNKTE, Segmentstand, Segmentwahl, Stuetzpunkt, StuetzpunktAnfrage,
    StufenInfo, Stufenzeile, Vergleichsart,
};
pub use fehler::{Betroffen, Fehlt, FrageFehler, Kennung};
pub use frage::{
    ACHSENZEILE, BEREICH_SCHLUESSEL, BEREICHSGROESSE, BEREICHSTABELLE, Bereichsangabe, Eintrag,
    Frage, Frageachse, KONSTANT, Rolle, SPANNE, STREUT, SUCHGROESSE, SUCHTABELLE, SuchAnfrage,
    dezimalpunkt, zusatz_aus_wertfeld, zusatz_ist_mehrzeilig, zusatz_ist_ungleichung, zusatz_name,
};
pub use frueh::{
    Fruehergebnis, Kennzeichnung, NichtBewertet, OhneZahl, Tendenz, Tendenzzeile, Wissensform,
};
pub use gespeichert::{Fragehindernis, Fragekorrektur, FragenAnfrage, GespeicherteFrage};
pub use gitter::{
    Einstieg, Einstiegsluecke, Fragevorschlag, GITTER_ALLE_BIS, GitterAnfrage, Gitterart,
    Gitterkatalog, Gitterpunkt, Gitterzeile, Gitterzelle, Katalogaenderung, Katalogzeilenort,
    Punktgitter, Punktsetzung,
};
pub use herkunft::{Gleichsetzung, Herkunft, PFAD_TRENNER, TeilInfo, pfad_aus};
pub use kasten::{
    Bandzustand, BereichAnfrage, Bereichsantwort, Kastenbaender, Kastenextrem, Kastenguete,
    Kastenstelle, SchlauchAnfrage, Schlauchantwort, UnschaerfeAnfrage, Unschaerfeantwort, Zielband,
    Zielmass,
};
pub use kennung::{
    AuswahlName, BausteinName, BlockName, Blockkennung, FallName, GroesseName, ModellName,
    PunktName, ReiheName, TeilName, TeilPfad, ZeilenName,
};
pub use lauf::{
    BandAnfrage, Bandantwort, Bandgroesse, Bandherkunft, Bandkurve, Bandnachweis, GeisterAnfrage,
    Geisterantwort, Geisterbild, Geisterkurve, Geisternachweis, Laufband, Laufbedingung,
    Laufbewertung, Laufbild, Laufkurve, Laufmarke, Laufnachweis, Laufskizze, Laufweg, Markenart,
};
pub use projekt::{
    Bibliotheksname, PROJEKTDATEI, Projektbibliothek, Projektdatei, Projektmeldung, STD_NAME,
};
pub use rechengang::{
    Eingesetzt, Formel, FormelStueck, Grund, Gueltigkeit, Naeherung, Paar, RechengangAnfrage,
    RechengangAntwort, Schritt, Term,
};
pub use tabellen::{
    Spaltenart, Spaltenwahl, Tabellenreihe, Variantenanfrage, Variantenliste, Variantenspalte,
    Variantentabelle, Variantenzelle,
};
pub use teilform::{Teilauswahl, Teilfeld, Teilform, TeilformAnfrage, Teilnachweis};
pub use varianten::{
    Achsenangabe, Achsenwert, VariantenAnfrage, Variantenachse, Variantenantwort,
    Variantenergebnis, Variantennachweis, Variantenumfang, Variantenzeile,
};
pub use verlauf::{
    AmRand, FAKTOREN_SCHLUESSEL, Fallwechsel, Kreuzung, Nachweiswert, NebenastAnfrage, Spanne,
    Stelle, Tragweite, Tragweitengrenze, Uebergang, VERLAUF_PUNKTE, VerlaufAnfrage, VerlaufAntwort,
    VerlaufEnde, VerlaufWahl, Verlaufspunkt, WERTE_SCHLUESSEL, Wahlpunkt, Wahlstand,
    WahlverlaufAnfrage, WahlverlaufAntwort,
};
pub use weitere::{
    Einheitswert, Erreichbarkeit, Groessenwert, Nebenloesung, TeilNebenloesungen, Vollstaendigkeit,
    WeitereLoesungenAnfrage, WeitereLoesungenAntwort,
};
pub use werkzeug::{
    Bestimmtheit, Masswert, Skizzenabtastung, Skizzenachse, Skizzenanmerkung, Skizzenbedingung,
    Skizzenbefehl, Skizzenbezug, Skizzenbild, Skizzenelement, Skizzenform, Skizzenkontur,
    Skizzenpunkt, Skizzenweg, WerkzeugAnfrage, WerkzeugEintrag, Werkzeugart, Werkzeugbefehl,
    Werkzeugbindung, Werkzeugeigen, Werkzeugergebnis, Werkzeuggriff, Werkzeuginhalt, Werkzeugkopf,
    Werkzeuglage, Werkzeugmeldung, Werkzeugstand, Wertquelle, ZiehAnfrage, ZiehAntwort,
};

/// Höchstzahl der Einträge einer Liste. Keine Liste, deren Länge mit dem Modell wächst,
/// geht unbegrenzt an die App.
pub const HOECHSTENS: usize = 50;

/// Höchstzahl der Knoten eines Blockbilds. Größere Ausschnitte kommen ohne Bild.
pub const GRENZE_BILD: usize = 300;
