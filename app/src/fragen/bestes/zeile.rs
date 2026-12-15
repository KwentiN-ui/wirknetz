//! Das Ergebnis der Suche nach dem Besten als Antwort der Variantentabelle: ohne diskrete
//! Achse hat sie genau eine Zeile, den Vorschlag. Damit gibt es nur eine Antworttabelle
//! (Achsen, optimierte Größen, Ziel, Nachweise mit Auslastung), ob die Frage Achsen hat oder
//! nicht.

use protokoll::{
    BestesAntwort, BestesErgebnis, Nachweiswert, Variantenantwort, Variantenergebnis,
    Variantennachweis, Variantenzeile,
};

/// Ob ein Nachweis mit diesem Wert hält.
fn haelt(w: Nachweiswert) -> bool {
    match w {
        Nachweiswert::Auslastung(x) => x <= 1.0,
        Nachweiswert::Abstand(x) => x >= 0.0,
        Nachweiswert::NichtBewertbar => false,
    }
}

/// Die Antwort der Suche als Variantenantwort mit einer Zeile ohne Achsenwerte; die
/// optimierten Größen stehen unter `frei`, das Ziel ist die einzige gesuchte Größe.
#[must_use]
pub fn als_varianten(a: &BestesAntwort) -> Variantenantwort {
    let v = a.ergebnis.vorschlag();
    let fall = |name: &str| {
        a.auslegungsfaelle
            .iter()
            .position(|f| f == name)
            .unwrap_or(0)
    };
    let bindend = match &a.ergebnis {
        BestesErgebnis::Gefunden { bindend, .. } => bindend.clone(),
        _ => Vec::new(),
    };
    let gefunden = matches!(a.ergebnis, BestesErgebnis::Gefunden { .. });
    let ergebnis = Variantenergebnis {
        frei: v.frei.iter().map(|f| f.nachher).collect(),
        werte: vec![v.ziel_nachher],
        nachweise: v
            .nachweise
            .iter()
            .map(|n| Variantennachweis {
                wert: n.wert,
                auslegungsfall: fall(&n.auslegungsfall),
                verletzung: None,
                haelt: haelt(n.wert),
                sicher: None,
            })
            .collect(),
        ziel: Some(v.ziel_nachher),
        zulaessig: v.zulaessig,
        groesste_verletzung: None,
        bindend,
    };
    Variantenantwort {
        rechenstand: a.rechenstand.clone(),
        achsen: Vec::new(),
        frei: v.frei.iter().map(|f| f.groesse.clone()).collect(),
        gesucht: vec![a.ziel.clone()],
        nachweise: v.nachweise.iter().map(|n| n.block.clone()).collect(),
        varianten: vec![Variantenzeile {
            nummer: 0,
            wahl: Vec::new(),
            ergebnis: Ok(ergebnis),
        }],
        kombinationen: 1,
        vollstaendig: true,
        abgebrochen: matches!(a.ergebnis, BestesErgebnis::Abgebrochen { .. }),
        beste: gefunden.then_some(0),
        kleinste_verletzung: (!gefunden && !v.zulaessig).then_some(0),
        beste_je_wert: Vec::new(),
        verzeichnis: a.verzeichnis.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protokoll::{
        Blockkennung, Freiwert, GroesseName, Guete, Rechenstand, Verzeichnis, Vorschlag,
        Vorschlagsnachweis, Zielrichtung,
    };

    #[test]
    fn ohne_achse_hat_die_antwort_eine_zeile() {
        let vorschlag = Vorschlag {
            frei: vec![Freiwert {
                groesse: GroesseName::neu("h"),
                vorher: Some(1.0),
                nachher: 0.8,
                am_rand: None,
            }],
            ziel_vorher: Some(3.0),
            ziel_nachher: 2.5,
            zulaessig: true,
            start_verletzt: Vec::new(),
            schritte: 1,
            loesungen: 1,
            guete: Guete::BestesVonStarts {
                starts: 1,
                gelaufen: 1,
                zulaessig: 1,
                verschiedene: 1,
            },
            weitere: Vec::new(),
            mehrdeutig: Vec::new(),
            start_ausserhalb: Vec::new(),
            nachweise: vec![Vorschlagsnachweis {
                block: Blockkennung::Modell(protokoll::BlockName::neu("Nachweis")),
                auslegungsfall: protokoll::ARBEITSPUNKT.to_owned(),
                wert: Nachweiswert::Auslastung(0.97),
            }],
        };
        let a = BestesAntwort {
            rechenstand: Rechenstand::ANFANG,
            ziel: GroesseName::neu("m"),
            richtung: Zielrichtung::Kleinstes,
            auslegungsfaelle: vec![protokoll::ARBEITSPUNKT.to_owned()],
            ergebnis: BestesErgebnis::Gefunden {
                vorschlag,
                bindend: Vec::new(),
            },
            verzeichnis: Verzeichnis::default(),
        };
        let t = als_varianten(&a);
        assert_eq!(t.varianten.len(), 1);
        assert!(t.achsen.is_empty());
        assert_eq!(t.beste, Some(0));
        let e = t.varianten[0].ergebnis.as_ref().expect("Ergebnis");
        assert_eq!(e.frei, vec![0.8]);
        assert_eq!(e.ziel, Some(2.5));
        assert!(e.zulaessig && e.nachweise[0].haelt);
    }
}
