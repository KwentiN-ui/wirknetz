#!/usr/bin/env python3
"""Stellt .wn-Dateien von den alten deutschen Schlüsselwörtern auf die englischen um.

Aufruf: python3 werkzeuge/auf_englisch.py DATEI_ODER_ORDNER ...
Ordner werden nach *.wn durchsucht. Jede Datei wird an Ort und Stelle umgeschrieben.

Ersetzt wird ein Wort nur dort, wo es Schlüsselwort ist: als erstes Wort einer Zeile und
die Wörter, die nie Namen sein dürfen (`aus`, `ist`, `waehlbar` ...). Beschreibungen in
Anführungszeichen, Kommentare, Einheiten und Pfade (`s1.name`) bleiben, wie sie sind;
nur der Platzhalter `{baustein}` im Text eines Symbols wird `{component}`. Die Ausrichtung
der Spalten bleibt stehen; „Formatieren“ im Editor richtet sie neu aus.
"""

import os
import sys

KARTE = {
    "groesse": "quantity", "größe": "quantity", "anschluss": "port", "auswahl": "choice",
    "katalog": "catalog", "faelle": "cases", "fälle": "cases", "stufen": "steps",
    "kennlinie": "curve", "teil": "part", "punkt": "point", "daten": "data",
    "unschaerfe": "uncertainty", "unschärfe": "uncertainty", "zeile": "row", "nutze": "import",
    "baustein": "component", "frage": "question", "bild": "layout", "ende": "end",
    "waehlbar": "design", "wählbar": "design", "abzudecken": "demand", "unsicher": "uncertain",
    "ganz": "integer", "aus": "from", "ueber": "over", "über": "over", "je": "per",
    "ist": "is", "und": "and", "oder": "or", "wenn": "if", "sonst": "else", "bis": "upto",
    "abhaengig": "depends", "abhängig": "depends", "waage": "balance", "staerke": "scaling",
    "stärke": "scaling", "kleinstes": "min", "groesstes": "max", "größtes": "max",
    "rechteck": "rect", "linie": "line", "vieleck": "polygon", "gefuellt": "filled",
    "gefüllt": "filled", "bekannt": "known", "gesucht": "find", "bereich": "range",
    "nachweise": "checks", "wahl": "pick", "ziel": "goal", "optimiere": "optimize",
    "lastfall": "designcase",
}

ZEILENANFAENGE = {"quantity", "port", "choice", "catalog", "block", "cases", "steps", "curve",
                  "part", "point", "data", "uncertainty", "row", "import", "component",
                  "question", "layout", "symbol", "end"}
FALLWOERTER = {"if", "per", "upto", "else"}
UEBERALL = {"over", "per", "is", "and", "or", "from", "integer", "design", "demand",
            "uncertain", "depends", "balance", "scaling", "min", "max", "filled"} | FALLWOERTER
FRAGEWOERTER = {"known", "range", "find", "checks", "start", "pick", "quantity", "block",
                "cases", "steps", "curve", "goal", "optimize", "designcase"}
FORMEN = {"rect", "ellipse", "line", "polygon", "text", "port"}


def wortzeichen(z):
    return z.isalnum() or z == "_"


class Uebersetzer:
    """Übersetzt Zeile für Zeile; merkt sich, in welchem Abschnitt es steht."""

    def __init__(self):
        self.abschnitt = None  # None, "question", "symbol", "layout"

    def erlaubt(self, neu, erstes):
        if neu in UEBERALL:
            return True
        if not erstes:
            return False
        if self.abschnitt == "question":
            return neu in FRAGEWOERTER or neu == "end"
        if self.abschnitt == "symbol":
            return neu in FORMEN or neu == "end"
        return neu in ZEILENANFAENGE

    def zeile(self, zeichen):
        """`zeichen`: Liste von (Zeichen, ist_anfuehrungszeichen) einer Zeile.
        Gibt eine Liste von (von, bis, neu) mit Indizes in `zeichen`."""
        ersetzungen = []
        in_text = in_einheit = False
        i = 0
        erstes = True
        n = len(zeichen)
        while i < n:
            z, quote = zeichen[i]
            if in_text:
                if quote:
                    in_text = False
                i += 1
                continue
            if in_einheit:
                if z == "]":
                    in_einheit = False
                i += 1
                continue
            if quote:
                in_text = True
                erstes = False
                i += 1
                continue
            if z == "[":
                in_einheit = True
                i += 1
                continue
            if z == "#":
                break
            if wortzeichen(z):
                j = i
                while j < n and wortzeichen(zeichen[j][0]) and not zeichen[j][1]:
                    j += 1
                wort = "".join(c for c, _ in zeichen[i:j])
                vor = zeichen[i - 1][0] if i > 0 else " "
                nach = zeichen[j][0] if j < n else " "
                neu = KARTE.get(wort)
                if neu and vor != "." and nach != "." and self.erlaubt(neu, erstes):
                    ersetzungen.append((i, j, neu))
                if erstes:
                    kopf = neu or wort
                    if self.abschnitt is None and kopf in ("question", "symbol", "layout"):
                        self.abschnitt = kopf
                    elif self.abschnitt is not None and kopf == "end":
                        self.abschnitt = None
                erstes = False
                i = j
                continue
            if not z.isspace():
                erstes = False
            i += 1
        return ersetzungen


def text_auf_englisch(text):
    u = Uebersetzer()
    aus = []
    for zeile in text.splitlines(keepends=True):
        zeichen = [(z, z == '"') for z in zeile]
        im_symbol = u.abschnitt == "symbol"
        neu = zeile
        for von, bis, wort in reversed(u.zeile(zeichen)):
            neu = neu[:von] + wort + neu[bis:]
        if im_symbol:
            # Platzhalter im Text eines Symbols.
            neu = neu.replace("{baustein}", "{component}")
        aus.append(neu)
    return "".join(aus)


def main(pfade):
    dateien = []
    for p in pfade:
        if os.path.isdir(p):
            for wurzel, _, namen in os.walk(p):
                dateien += [os.path.join(wurzel, n) for n in namen if n.endswith(".wn")]
        else:
            dateien.append(p)
    for d in sorted(dateien):
        with open(d, encoding="utf-8", newline="") as f:
            alt = f.read()
        neu = text_auf_englisch(alt)
        if neu != alt:
            with open(d, "w", encoding="utf-8", newline="") as f:
                f.write(neu)
            print("umgestellt:", d)


if __name__ == "__main__":
    main(sys.argv[1:])
