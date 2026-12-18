//! Rechenkern von wirknetz.
//!
//! Ein [`Modell`] besteht aus [`Groesse`]n und ungerichteten [`Block`]en. Es entsteht
//! aus dem Textformat ([`lesen::lies_modell`]) oder über den [`ModellBauer`] und ist danach
//! immer gültig: alle Kennungen zeigen auf vorhandene Einträge, Namen sind eindeutig.
//!
//! Die Bibliothek liest und schreibt keine Dateien und gibt nichts auf die Konsole aus.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

/// Text in der Sprache der laufenden Anfrage ([`wirknetz_sprache::jetzt`]); beide Texte sind
/// Pflicht, fehlt eine Übersetzung, baut der Kern nicht.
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

/// `writeln!` mit je einem Formattext für Deutsch und Englisch und denselben Werten.
macro_rules! schreibe_zeile {
    ($f:expr, $de:literal, $en:literal $(, $wert:expr)* $(,)?) => {
        match wirknetz_sprache::jetzt() {
            wirknetz_sprache::Sprache::De => writeln!($f, $de $(, $wert)*),
            wirknetz_sprache::Sprache::En => writeln!($f, $en $(, $wert)*),
        }
    };
}

/// `format!` mit je einem Formattext für Deutsch und Englisch und denselben Werten.
macro_rules! formatiere {
    ($de:literal, $en:literal $(, $wert:expr)* $(,)?) => {
        match wirknetz_sprache::jetzt() {
            wirknetz_sprache::Sprache::De => format!($de $(, $wert)*),
            wirknetz_sprache::Sprache::En => format!($en $(, $wert)*),
        }
    };
}

mod abbruch;
pub mod abgleich;
pub mod anschlussart;
pub mod antwort;
pub mod ausdruck;
mod baustein;
pub mod bereichsfrage;
pub mod bestes;
pub mod bibliothek;
pub mod bild;
pub mod einheit;
pub mod entwurf;
pub mod fall;
pub mod feld;
pub mod formatieren;
pub mod frage;
pub mod gliederung;
pub mod gruppe;
pub mod id;
pub mod innen;
pub mod kasten;
pub mod kennlinie;
pub mod korrektur;
pub mod lesen;
pub mod mehrsprachig;
pub mod metadaten;
pub mod modell;
pub mod quelltext;
pub mod rechengang;
pub mod rechnen;
pub mod signatur;
pub mod struktur;
pub mod symbol;
pub mod tendenz;
pub mod textstelle;
pub mod umbenennen;
pub mod unschaerfe;
pub mod varianten;
pub mod verlauf;
pub mod verlaufsband;
pub mod verzeichnis;
pub mod vorschlag;
pub mod wahl;
pub mod werkzeug;
pub mod wertangabe;
pub mod zeilenname;
pub mod zusatz;

pub use abbruch::{Abbruchflag, Abgebrochen, mit_abbruch};
pub use abgleich::{
    ANTEIL_UNBESTIMMT, Abgleich, AbgleichFehler, Abgleichsfrage, Begrenzung, Festlegung,
    FreierWert, Freiheit, GRENZE_FEST, Halt, Rolle, SCHWELLE_UNBESTIMMT, Stand, Vergleich, Vorgabe,
    gleiche_ab,
};
pub use antwort::{
    AbstandErsterOrdnung, Abtasthinweis, Antwort, AntwortFehler, Beitrag, Bewertung, Einfluss,
    Ergebnis, FAKTOR_NAH_MAX, FAKTOR_NAH_MIN, Fallpruefung, Fallstand, Grenzabstand, Kennzeichnung,
    Nachweis, NachweisFehler, Reichweite, Richtung, SCHWELLE_EINFLUSS, Segmentstand, Spielraum,
    Stuetze, Stuetzen, Unschaerfe, Wahlpruefung, Wirkform, Wirkung, Zustand,
};
pub use ausdruck::{
    Ausdruck, Extrem, Feldknoten, FormelFehler, Funktion, Kennart, Ordnung, Schwelle, gefaltet,
    lies_zahl,
};
pub use baustein::BausteinFehler;
pub use bereichsfrage::{Bereichsantwort, Nachweisstellen, bereichsantwort};
pub use bestes::{
    Auslegungsfall, Bestes, BestesFehler, BestesFrage, Bindend, Eindeutigkeit, GRENZE_ERGEBNISSE,
    GRENZE_SCHRITTE, GRENZE_STARTS, Gefunden, Guete, Loesbarkeitsgrenze, Mehrergebnis, Mehrstand,
    Mehrstart, NichtErfuellbar, PUNKTE_JE_GROESSE, Randherkunft, Startart, Startausgang,
    Suchbereich, SuchbereichFehler, Suche, Suchort, Suchstand, Tal, Variiert, Verletzt, Ziel,
    Zielrichtung, Zielwert,
};
pub use bibliothek::{
    NutzeFehler, Quelle, STD, bibliothek_von, import_pfad, import_ziel, ist_bibliotheksname,
};
pub use bild::{Bildart, Bildelement, Hinweis, Hinweisursache};
pub use einheit::{Bruch, Dimension, Einheit, EinheitFehler, Umrechnung};
pub use fall::{
    Bedingung, Faelle, Fall, FallFehler, Fallvergleich, Fallwahl, Stufe, Stufengrenze,
    Stufenspalten, Stufentabelle, Vergleichsart,
};
pub use feld::{
    Blockart, DoppelteBedingungen, FeldFehler, Feldbedarf, Feldfreiheit, Feldrolle, Feldsystem,
    GeteilterLauf, Laeufe, Lauf, Laufart, Laufherkunft, Laufspanne, Netzausschnitt, Netzstufe,
    Netzsystem, Randstelle, Spaeter, Systemfehler, Teilnetz, Typ, Typfehler, Verlaufsgrund,
};
pub use frage::{
    Frageeintrag, Frageentwurf, Fragehindernis, Frageinhalt, FragenFehler, Fragestellung,
    Fragewort, GespeicherteFrage,
};
pub use id::{
    AuswahlId, BausteinId, Bausteinebene, BlockId, DatenreiheId, Ebene, GroesseId, GruppenId,
    LaufId, Modellebene, TeilId, TypVec, WerkzeugId, ZusatzId,
};
pub use innen::Innen;
pub use kasten::{
    Band, GRENZE_ECKENGROESSEN, GRENZE_KOMBINATIONEN, GRENZE_RECHNUNGEN, KastenFehler,
    Kastenergebnis, Kastenextrem, Kastengroesse, Kastenguete, Kastenstand, Kastenstelle,
    Kastensuche, Kastenziel, Zielband, Zielmass, extreme_im_kasten,
};
pub use kennlinie::{Kennlinie, KennlinieFehler, Segmentwahl};
pub use lesen::{
    Fehlerart, Gelesen, HOECHSTENS_FEHLER, LeseFehler, LeseUrsache, Schluesselwoerter,
    ZEILENANFAENGE, lies_modell, lies_modell_alles, lies_modell_alles_in, lies_modell_alles_mit,
    lies_modell_mit, schluesselwoerter,
};
pub use modell::zeit::{Anfangswert, Spannenfehler, Zeitspanne};
pub use modell::{
    Abtastung, Anhang, Aussennutzung, Aussennutzungen, Auswahl, Baustein, Beispielpunkt,
    Beispielwert, Bereich, Block, Datenreihe, Freigabe, Groesse, Herkunft, Inhalt, Katalog, Kette,
    Modell, ModellBauer, ModellFehler, Nutzer, Punkt, Rand, Skizzenplatz, Spalteninhalt,
    StaerkePort, Streuart, TOLERANZ_MENGE, TeilKnoten, Uebergabe, Uebergaben, Uebergeben, Wertart,
    Wertemenge, Wissensform, Zeilenwahl, Zelle, Zellenart, Zusammenfall, katalogspalte_name,
};
pub use rechengang::{
    Eingesetzt, GENAUIGKEIT_PROBE, GRENZE_EINGESETZT, Grund, Gueltigkeit, Naeherung, Rechengang,
    Schritt, Term, Weg,
};
pub use rechnen::{
    Abweichung, Auskunft, Belegung, Einflussgrund, Fallnennung, Feldkurve, GRENZE_NEBENLOESUNGEN,
    HOECHSTE_ANLAEUFE, KNAPPER_BUCKEL, Kennort, Knappesextrem, Loesung, Nachweisableitung,
    Nachweisanteile, Nebenloesung, Ort, RechenFehler, Start, StrahlGrund, Suchgrenze,
    TeilNebenloesungen, Unvollstaendig, Verlaufsableitung, Vorlage, Widerspruch,
    loesungen_im_thread,
};
pub use struktur::{
    Fehlend, Frage, GepruefteFrage, Punktrolle, Punktrollen, Struktur, StrukturFehler, Teil,
    UeberbestimmteStelle, Ueberschuss, Verlaufsfehler, Vorschlag,
};
pub use symbol::{
    Anschlussplatz, Feldmass, Feldpunkt, Feldwert, Symbol, SymbolFehler, Symbolform, Symboltext,
    Textstueck,
};
pub use tendenz::{Fruehantwort, Fruehergebnis, Nachweisteilung, OhneZahl, Teilung, Tendenz};
pub use unschaerfe::{
    Bandzustand, Schlauchpunkt, Schlauchsuche, Unschaerfeantwort, Unschaerfesuche, Unsichere,
    unschaerfe,
};
pub use varianten::{
    AchsenFehler, Achsenart, Achswert, DiskreteAchse, GRENZE_AUFZAEHLEN, GRENZE_VARIANTEN,
    Nachweisstand, TOLERANZ_ZULAESSIG, Variante, VariantenFehler, Variantenauftrag, Variantengrund,
    Variantenliste, Variantenschritt, Variantenstand, Variantensuche,
};
pub use verlauf::{
    ABWEICHUNG_KURZFORM, ABWEICHUNG_VORHERSAGE, AmRand, Ende, FAKTOR_OBEN_VORGABE,
    FAKTOR_UNTEN_VORGABE, Fallwechsel, GENAUIGKEIT_VERLAUF, KLEINSTER_SCHRITT, Kreuzung,
    NAEHE_RAND, Nachweiswert, PUNKTE_HOECHSTENS, PUNKTE_VORGABE, Punktwert, Spanne, Stelle,
    Tragweite, Tragweitengrenze, Uebergang, Verlauf, VerlaufFehler, Verlaufsfrage, Verlaufspunkt,
    Wahlpunkt, Wahlstand, Wahlverlauf, verlauf, verlauf_auf_ast, verlauf_schrittweise, wahlverlauf,
    wahlverlauf_mit,
};
pub use verlaufsband::{
    GRENZE_BANDECKEN, Nachweisband, Verlaufsbaender, Verlaufsband, Verlaufsbandfehler,
    verlaufsbaender, verlaufsband,
};
pub use wahl::{
    GRENZE_WAHLWIRKUNG, Nachbar, Nachbarn, Nachgerechnet, Schrittwirkung, Wahlwirkung, Wirkungen,
    Zeilenwirkung,
};
pub use werkzeug::abtasten::{Abtastart, Skizzenachse};
pub use werkzeug::{
    Innengleichung, Innengroesse, Kopfeinheit, Rahmenfehler, Senke, Werkzeug, WerkzeugFehler,
    Werkzeugart, Werkzeugblock, Werkzeugeintrag, Werkzeugfreiheit, Werkzeugkanten, Werkzeugkopf,
    Zeilenort,
};
pub use wertangabe::Wertfehler;
pub use zusatz::{Blockkennung, Blockname, ZusatzFehler, Zusatzblock, Zusatzinhalt};
