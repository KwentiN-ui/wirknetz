//! Rechnen, ohne die Ansicht zu blockieren.
//!
//! Jeder Aufruf von `dienst` läuft auf einem eigenen Arbeitsfaden ([`im_hintergrund`]); die
//! Ansicht wartet darauf als Future. Veraltete Antworten werden verworfen: Jede Anfrageart
//! hat eine [`Folge`], jede Anfrage zieht eine [`Marke`], und eine Antwort zählt nur, wenn
//! ihre Marke noch die neueste ihrer Folge ist ([`use_abfrage`] macht das für Ansichten).

use std::cell::Cell;
use std::rc::Rc;

use dioxus::prelude::*;

/// Führt `arbeit` auf einem Arbeitsfaden aus. `None`, wenn der Faden nicht startet oder
/// abbricht (dann steht die Meldung auf der Fehlerausgabe).
pub async fn im_hintergrund<T: Send + 'static>(
    arbeit: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (senden, empfangen) = tokio::sync::oneshot::channel();
    let gestartet = std::thread::Builder::new()
        .name("wirknetz-arbeit".to_owned())
        .spawn(move || {
            // Ist die Ansicht nicht mehr interessiert, verfällt das Ergebnis.
            let _ = senden.send(arbeit());
        });
    if let Err(fehler) = gestartet {
        eprintln!("Arbeitsfaden startet nicht: {fehler}");
        return None;
    }
    empfangen.await.ok()
}

/// Ein frisches Abbruchflag.
fn neues_flag() -> dienst::Abbruchflag {
    std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false))
}

/// Wie [`im_hintergrund`], aber setzt jemand `flag`, hört die Rechnung an der nächsten
/// Prüfstelle des Kerns auf (nach einer Lösung) und das Ergebnis ist `Err(Verworfen::Abbruch)`.
async fn im_hintergrund_abbrechbar<T: Send + 'static>(
    flag: dienst::Abbruchflag,
    arbeit: impl FnOnce() -> T + Send + 'static,
) -> Result<T, Verworfen> {
    match im_hintergrund(move || dienst::mit_abbruch(&flag, arbeit)).await {
        Some(Ok(t)) => Ok(t),
        Some(Err(dienst::Abgebrochen)) => Err(Verworfen::Abbruch),
        None => Err(Verworfen::Ausgefallen),
    }
}

/// Warum eine Rechnung kein Ergebnis hat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verworfen {
    /// Eine neuere Anfrage hat sie überholt und sie aufhören lassen.
    Abbruch,
    /// Der Arbeitsfaden ist ausgefallen.
    Ausgefallen,
}

/// Wie viele Rechnungen gerade auf Arbeitsfäden laufen (Wahrheit; das Signal spiegelt es).
static LAUFENDE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Wie viele Rechnungen gerade laufen, für die Anzeige in der Kopfleiste ([`Rechenanzeige`]).
pub static BESCHAEFTIGT: GlobalSignal<usize> = Signal::global(|| 0);

/// Meldet eine laufende Rechnung, solange der Wächter lebt. Fällt er weg (auch wenn die
/// Ansicht die Rechnung fallen lässt), ist sie abgemeldet.
struct Beschaeftigt;

impl Beschaeftigt {
    fn neu() -> Self {
        let n = LAUFENDE.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        Self::spiegeln(n);
        Self
    }

    fn spiegeln(n: usize) {
        // Außerhalb der Laufzeit (Abbau) bleibt die Anzeige stehen; die nächste Meldung stellt sie.
        let mut signal = BESCHAEFTIGT.resolve();
        if let Ok(mut b) = signal.try_write() {
            *b = n;
        }
    }
}

impl Drop for Beschaeftigt {
    fn drop(&mut self) {
        let n = LAUFENDE.fetch_sub(1, std::sync::atomic::Ordering::Relaxed) - 1;
        Self::spiegeln(n);
    }
}

/// Wie viel Arbeitsspeicher die Ablage höchstens belegt (geschätzt), in Megabyte; Standard
/// 500, mit `WIRKNETZ_ABLAGE_MB` änderbar (0 schaltet sie aus).
const ABLAGE_MB: usize = 500;

fn ablage_grenze() -> usize {
    static GRENZE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *GRENZE.get_or_init(|| {
        std::env::var("WIRKNETZ_ABLAGE_MB")
            .ok()
            .and_then(|s| s.trim().parse::<usize>().ok())
            .unwrap_or(ABLAGE_MB)
            .saturating_mul(1024 * 1024)
    })
}

/// Ein gemerktes Ergebnis.
struct Eintrag {
    /// Rechenart (die Rechenfunktion).
    art: usize,
    /// Wann zuletzt benutzt (größer = jünger).
    zuletzt: u64,
    /// Geschätzte Größe in Bytes.
    bytes: usize,
    /// `(K, T)`.
    daten: Box<dyn std::any::Any>,
}

#[derive(Default)]
struct Speicher {
    eintraege: Vec<Eintrag>,
    tick: u64,
    summe: usize,
}

thread_local! {
    /// Fertige Ergebnisse aller Rechenarten, begrenzt nach geschätzter Größe: Ist die Grenze
    /// überschritten, fliegt das am längsten unbenutzte raus. Hin- und herspringen zwischen
    /// Ständen rechnet so nicht jedes Mal neu.
    static ABLAGE: std::cell::RefCell<Speicher> = std::cell::RefCell::new(Speicher::default());
}

/// Zählt Bytes, schreibt nichts.
struct Zaehler(usize);

impl std::io::Write for Zaehler {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0 += b.len();
        Ok(b.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Grobe Größe eines Ergebnisses im Speicher: die Länge seiner JSON-Darstellung (eher zu
/// groß als zu klein) plus ein Aufschlag für den Schlüssel.
fn schaetze<T: serde::Serialize>(t: &T) -> usize {
    let mut z = Zaehler(0);
    let _ = serde_json::to_writer(&mut z, t);
    z.0 + 1024
}

/// Das gemerkte Ergebnis für `k`, das dabei als jüngst benutzt gilt.
fn nachschlagen<K: PartialEq + 'static, T: Clone + 'static>(
    arbeit: fn(K) -> T,
    k: &K,
) -> Option<T> {
    ABLAGE.with(|a| {
        let mut a = a.try_borrow_mut().ok()?;
        let art = arbeit as usize;
        let tick = a.tick + 1;
        let e = a.eintraege.iter_mut().find(|e| {
            e.art == art
                && e.daten
                    .downcast_ref::<(K, T)>()
                    .is_some_and(|(k2, _)| k2 == k)
        })?;
        e.zuletzt = tick;
        let t = e.daten.downcast_ref::<(K, T)>()?.1.clone();
        a.tick = tick;
        Some(t)
    })
}

/// Merkt das Ergebnis für `k`; die am längsten unbenutzten fliegen raus, bis es in die
/// Speichergrenze passt.
fn ablegen<K: PartialEq + 'static, T: 'static>(arbeit: fn(K) -> T, k: K, t: T, bytes: usize) {
    let grenze = ablage_grenze();
    if bytes > grenze {
        return;
    }
    ABLAGE.with(|a| {
        let Ok(mut a) = a.try_borrow_mut() else {
            return;
        };
        let a = &mut *a;
        let art = arbeit as usize;
        a.eintraege.retain(|e| {
            let gleich = e.art == art
                && e.daten
                    .downcast_ref::<(K, T)>()
                    .is_some_and(|(k2, _)| *k2 == k);
            if gleich {
                a.summe -= e.bytes;
            }
            !gleich
        });
        while a.summe + bytes > grenze {
            let Some((i, _)) = a
                .eintraege
                .iter()
                .enumerate()
                .min_by_key(|(_, e)| e.zuletzt)
            else {
                break;
            };
            a.summe -= a.eintraege.remove(i).bytes;
        }
        a.tick += 1;
        a.summe += bytes;
        a.eintraege.push(Eintrag {
            art,
            zuletzt: a.tick,
            bytes,
            daten: Box::new((k, t)),
        });
    });
}

/// Die Anzeige „rechnet“ in der Kopfleiste: ein laufender Streifen, der erst nach einer
/// Weile erscheint (kurze Rechnungen flackern nicht).
#[component]
pub fn Rechenanzeige() -> Element {
    if BESCHAEFTIGT() == 0 {
        return rsx! {};
    }
    rsx! {
        div {
            class: "rechenanzeige",
            title: t!("Das Modell wird gerechnet …", "The model is being solved …"),
            span { class: "rechenstreifen" }
            span { class: "rechentext", {t!("rechnet …", "solving …")} }
        }
    }
}

/// Die Folge der Anfragen einer Art: zählt, welche die neueste ist.
#[derive(Debug, Clone, Default)]
pub struct Folge(Rc<Cell<u64>>);

/// Die Nummer einer Anfrage in ihrer [`Folge`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Marke(u64);

impl Folge {
    /// Eine neue Anfrage: Alle älteren gelten ab jetzt als veraltet.
    #[must_use]
    pub fn neu(&self) -> Marke {
        let n = self.0.get().wrapping_add(1);
        self.0.set(n);
        Marke(n)
    }

    /// Ob `marke` noch die neueste Anfrage ist.
    #[must_use]
    pub fn ist_neueste(&self, marke: Marke) -> bool {
        self.0.get() == marke.0
    }
}

/// Stand einer Abfrage für die Ansicht.
#[derive(Debug, Clone, PartialEq)]
pub enum Abfrage<T> {
    /// Noch keine Antwort (die erste läuft).
    Laeuft,
    /// Die Antwort auf die neueste Anfrage; während eine neuere läuft, bleibt die letzte
    /// stehen (kein Flackern).
    Da(T),
    /// Der Arbeitsfaden ist ausgefallen.
    Ausgefallen,
}

/// Fragt `arbeit(schluessel)` auf einem Arbeitsfaden ab, neu bei jedem neuen Schlüssel (der
/// Schlüssel liest Signale, etwa Datei und Stand des Ordners). Antworten auf ältere
/// Schlüssel werden verworfen.
pub fn use_abfrage<K, T>(
    schluessel: impl FnMut() -> K + 'static,
    arbeit: fn(K) -> T,
) -> Signal<Abfrage<T>>
where
    K: PartialEq + Clone + Send + 'static,
    T: Send + 'static,
{
    let schluessel = use_memo(schluessel);
    let mut ergebnis = use_signal(|| Abfrage::Laeuft);
    let folge = use_hook(Folge::default);
    // Das Flag der laufenden Rechnung: Ein neuer Schlüssel oder das Ende des Bauteils
    // lässt sie aufhören.
    let flag = use_hook(|| Rc::new(std::cell::Cell::new(Some(neues_flag()))));
    {
        let flag = Rc::clone(&flag);
        use_drop(move || {
            let altes = flag.take();
            if let Some(f) = &altes {
                f.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            flag.set(altes);
        });
    }
    use_effect(move || {
        let k = schluessel();
        let marke = folge.neu();
        let folge = folge.clone();
        let mein_flag = neues_flag();
        if let Some(altes) = flag.replace(Some(std::sync::Arc::clone(&mein_flag))) {
            altes.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        spawn(async move {
            let wachter = Beschaeftigt::neu();
            let antwort = im_hintergrund_abbrechbar(mein_flag, move || arbeit(k)).await;
            drop(wachter);
            if folge.ist_neueste(marke) {
                match antwort {
                    Ok(t) => ergebnis.set(Abfrage::Da(t)),
                    Err(Verworfen::Ausgefallen) => ergebnis.set(Abfrage::Ausgefallen),
                    Err(Verworfen::Abbruch) => {}
                }
            }
        });
    });
    ergebnis
}

/// Warteschlange einer Rechnung: höchstens eine läuft, und von den Anfragen, die währenddessen
/// kommen, wartet nur die neueste (zusammenfassen statt stapeln). So erzeugt ein Schieberegler
/// nie mehr als zwei Rechnungen auf einmal, egal wie schnell er gezogen wird.
pub struct Schlange<K> {
    laeuft: Cell<bool>,
    wartet: Cell<Option<K>>,
}

impl<K> Default for Schlange<K> {
    fn default() -> Self {
        Self {
            laeuft: Cell::new(false),
            wartet: Cell::new(None),
        }
    }
}

impl<K> Schlange<K> {
    /// Eine neue Anfrage. `Some`, wenn sie gleich laufen soll; sonst wartet sie und
    /// ersetzt eine ältere wartende.
    pub fn anfrage(&self, k: K) -> Option<K> {
        if self.laeuft.get() {
            self.wartet.set(Some(k));
            None
        } else {
            self.laeuft.set(true);
            Some(k)
        }
    }

    /// Die laufende Rechnung ist fertig: die wartende, die jetzt laufen soll, falls eine da
    /// ist; sonst ruht die Schlange.
    pub fn fertig(&self) -> Option<K> {
        let naechste = self.wartet.take();
        if naechste.is_none() {
            self.laeuft.set(false);
        }
        naechste
    }

    /// Ob gerade gerechnet wird.
    pub fn laeuft(&self) -> bool {
        self.laeuft.get()
    }
}

/// Eine Rechnung für die Ansicht: ihr Ergebnis und ob gerade eine neuere läuft.
pub struct Rechnung<T: 'static> {
    /// Ergebnis der zuletzt fertigen Rechnung.
    pub ergebnis: Signal<Abfrage<T>>,
    /// `true`, solange eine Rechnung läuft oder wartet.
    pub rechnet: Signal<bool>,
}

impl<T> Clone for Rechnung<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Rechnung<T> {}

impl<T> Rechnung<T> {
    /// Ohne Ergebnis, nichts läuft. Kein Hook: Die Signale gehören dem Aufrufer (etwa dem
    /// Fenster, damit die Antwort einen Neuaufbau der Ansicht überlebt).
    #[must_use]
    pub fn neu() -> Self {
        Self {
            ergebnis: Signal::new(Abfrage::Laeuft),
            rechnet: Signal::new(false),
        }
    }
}

/// Wie [`use_abfrage`], aber für teure Rechnungen, die schnell hintereinander angefragt
/// werden (Tippen, Ziehen), und mit dem Ergebnis in `ziel` (Signale, die länger leben
/// dürfen als das Bauteil): Je Rechnung läuft höchstens ein Arbeitsfaden, dazu wartet die
/// neueste Anfrage ([`Schlange`]). Die letzten Ergebnisse bleiben gemerkt (LRU nach
/// Speicher, [`ABLAGE_MB`]): Kehrt der Schlüssel wieder, kommt die Antwort sofort. Jedes fertige Ergebnis wird gezeigt (beim Ziehen läuft
/// die Antwort mit); das letzte gehört zur neuesten Anfrage.
pub fn use_rechnung_in<K, T>(
    schluessel: impl FnMut() -> K + 'static,
    arbeit: fn(K) -> T,
    ziel: Rechnung<T>,
) where
    K: PartialEq + Clone + Send + 'static,
    T: Clone + serde::Serialize + Send + 'static,
{
    use_rechnung_in_wenn(schluessel, arbeit, ziel, |_, _| true);
}

/// Wie [`use_rechnung_in`] für Ergebnisse, die sich nicht serialisieren lassen (also nicht
/// abgelegt werden): Die Rechnung kommt immer frisch.
pub fn use_rechnung_in_frisch<K, T>(
    schluessel: impl FnMut() -> K + 'static,
    arbeit: fn(K) -> T,
    ziel: Rechnung<T>,
) where
    K: PartialEq + Clone + Send + 'static,
    T: Clone + Send + 'static,
{
    rechnung_kern(schluessel, arbeit, ziel, |_, _| true, None, None);
}

/// Wie [`use_rechnung_in_wenn`], aber `abbrechen` läuft, sobald eine neue Anfrage hinter einer
/// laufenden wartet: Die laufende Rechnung soll aufhören (ihr Griff, etwa [`Zwischen`]), statt
/// die neue warten zu lassen. Ihr Teilergebnis zeigt die Ansicht, in die Ablage kommt es
/// nicht (`vollstaendig`).
pub fn use_rechnung_in_abbrechbar<K, T>(
    schluessel: impl FnMut() -> K + 'static,
    arbeit: fn(K) -> T,
    ziel: Rechnung<T>,
    vollstaendig: fn(&K, &T) -> bool,
    abbrechen: impl Fn(&K) + 'static,
) where
    K: PartialEq + Clone + Send + 'static,
    T: Clone + serde::Serialize + Send + 'static,
{
    rechnung_kern(
        schluessel,
        arbeit,
        ziel,
        vollstaendig,
        Some(schaetze::<T>),
        Some(Box::new(abbrechen)),
    );
}

/// Wie [`use_rechnung_in`], aber `vollstaendig(schluessel, ergebnis)` entscheidet, ob ein
/// Ergebnis in die Ablage darf: Abgebrochene Teilergebnisse gehören nicht hinein, sonst käme
/// bei gleichem Schlüssel wieder das Bruchstück statt einer neuen Rechnung.
pub fn use_rechnung_in_wenn<K, T>(
    schluessel: impl FnMut() -> K + 'static,
    arbeit: fn(K) -> T,
    ziel: Rechnung<T>,
    vollstaendig: fn(&K, &T) -> bool,
) where
    K: PartialEq + Clone + Send + 'static,
    T: Clone + serde::Serialize + Send + 'static,
{
    rechnung_kern(
        schluessel,
        arbeit,
        ziel,
        vollstaendig,
        Some(schaetze::<T>),
        None,
    );
}

/// Ab wann eine laufende Rechnung, die eine neuere Anfrage überholt, abgebrochen wird:
/// Kürzere laufen zu Ende, damit Ziehen und Tippen jeden Zwischenstand zeigen.
const ABBRUCH_NACH: std::time::Duration = std::time::Duration::from_millis(300);

/// Was bei einer wartenden Anfrage die laufende Rechnung abbricht.
type Abbruchhaken<K> = Box<dyn Fn(&K)>;

fn rechnung_kern<K, T>(
    schluessel: impl FnMut() -> K + 'static,
    arbeit: fn(K) -> T,
    ziel: Rechnung<T>,
    vollstaendig: fn(&K, &T) -> bool,
    groesse: Option<fn(&T) -> usize>,
    abbrechen: Option<Abbruchhaken<K>>,
) where
    K: PartialEq + Clone + Send + 'static,
    T: Clone + Send + 'static,
{
    let schluessel = use_memo(schluessel);
    let abbrechen = use_hook(|| Rc::new(abbrechen));
    let Rechnung {
        mut ergebnis,
        mut rechnet,
    } = ziel;
    let schlange = use_hook(|| Rc::new(Schlange::<K>::default()));
    // Das Flag der laufenden Rechnung: Eine neue Anfrage hinter ihr, oder das Ende des
    // Bauteils, lässt sie aufhören, statt sie zu Ende rechnen zu lassen.
    let flag = use_hook(neues_flag);
    let seit = use_hook(|| Rc::new(Cell::new(None::<std::time::Instant>)));
    {
        let flag = std::sync::Arc::clone(&flag);
        use_drop(move || {
            flag.store(true, std::sync::atomic::Ordering::Relaxed);
            rechnet.set(false);
        });
    }
    use_effect(move || {
        let k = schluessel();
        let Some(k) = schlange.anfrage(k.clone()) else {
            // Eine Rechnung läuft. Ist sie überholt und schon länger unterwegs, soll sie
            // aufhören, damit die neue nicht wartet; kurze laufen zu Ende, so zeigt die
            // Ansicht beim Ziehen weiter jeden Zwischenstand.
            if seit.get().is_some_and(|t| t.elapsed() > ABBRUCH_NACH) {
                flag.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            if let Some(abbrechen) = &*abbrechen {
                abbrechen(&k);
            }
            return;
        };
        rechnet.set(true);
        let schlange = Rc::clone(&schlange);
        let flag = std::sync::Arc::clone(&flag);
        let seit = Rc::clone(&seit);
        spawn(async move {
            let mut k = k;
            loop {
                seit.set(Some(std::time::Instant::now()));
                // Jede Rechnung beginnt ohne Abbruch; die, die hier wartete, ist die neueste.
                flag.store(false, std::sync::atomic::Ordering::Relaxed);
                let antwort = if let Some(t) = groesse.and_then(|_| nachschlagen(arbeit, &k)) {
                    Ok(t)
                } else {
                    let wachter = Beschaeftigt::neu();
                    let k2 = k.clone();
                    let neu =
                        im_hintergrund_abbrechbar(std::sync::Arc::clone(&flag), move || arbeit(k2))
                            .await;
                    drop(wachter);
                    if let (Ok(t), Some(groesse)) = (&neu, groesse)
                        && vollstaendig(&k, t)
                    {
                        ablegen(arbeit, k, t.clone(), groesse(t));
                    }
                    neu
                };
                match antwort {
                    Ok(t) => ergebnis.set(Abfrage::Da(t)),
                    Err(Verworfen::Ausgefallen) => ergebnis.set(Abfrage::Ausgefallen),
                    // Überholt: Die neuere Anfrage rechnet gleich, das alte Ergebnis bleibt.
                    Err(Verworfen::Abbruch) => {}
                }
                seit.set(None);
                match schlange.fertig() {
                    Some(naechste) => k = naechste,
                    None => break,
                }
            }
            rechnet.set(false);
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nur_die_neueste_marke_zaehlt() {
        let f = Folge::default();
        let a = f.neu();
        assert!(f.ist_neueste(a));
        let b = f.neu();
        assert!(!f.ist_neueste(a));
        assert!(f.ist_neueste(b));
    }

    #[test]
    fn ablage_wirft_das_aelteste_raus() {
        fn rechne(k: u32) -> String {
            k.to_string()
        }
        ablegen(rechne, 0, rechne(0), 10);
        ablegen(rechne, 1, rechne(1), 10);
        assert_eq!(nachschlagen(rechne, &0).as_deref(), Some("0"));
        // Das älteste (1) wegnehmen, wie es bei Speichermangel geschähe.
        ABLAGE.with(|a| {
            let mut a = a.try_borrow_mut().unwrap();
            let Some((i, _)) = a
                .eintraege
                .iter()
                .enumerate()
                .min_by_key(|(_, e)| e.zuletzt)
            else {
                return;
            };
            let weg = a.eintraege.remove(i);
            a.summe -= weg.bytes;
        });
        assert_eq!(nachschlagen(rechne, &1), None);
        assert_eq!(nachschlagen(rechne, &0).as_deref(), Some("0"));
    }

    #[test]
    fn schlange_fasst_zusammen() {
        let s = Schlange::default();
        assert_eq!(s.anfrage(1), Some(1));
        assert!(s.laeuft());
        // Während 1 läuft, kommen 2, 3, 4: nur 4 wartet.
        assert_eq!(s.anfrage(2), None);
        assert_eq!(s.anfrage(3), None);
        assert_eq!(s.anfrage(4), None);
        assert_eq!(s.fertig(), Some(4));
        assert!(s.laeuft());
        assert_eq!(s.fertig(), None);
        assert!(!s.laeuft());
        assert_eq!(s.anfrage(5), Some(5));
    }
}

/// Fortschritt und Abbruch einer langen Rechnung, geteilt zwischen Ansicht und
/// Arbeitsfaden. Gehört als Teil des Schlüssels in [`use_rechnung_in`]; zwei Griffe sind
/// gleich, wenn sie dieselbe Rechnung meinen (dann rechnet ein neuer Schlüssel nicht neu,
/// nur weil der Griff dabei ist).
#[derive(Clone)]
pub struct Fortschritt(std::sync::Arc<FortschrittInnen>);

struct FortschrittInnen {
    abbrechen: std::sync::atomic::AtomicBool,
    stand: tokio::sync::watch::Sender<(usize, usize)>,
}

impl Default for Fortschritt {
    fn default() -> Self {
        Self(std::sync::Arc::new(FortschrittInnen {
            abbrechen: std::sync::atomic::AtomicBool::new(false),
            stand: tokio::sync::watch::Sender::new((0, 0)),
        }))
    }
}

impl PartialEq for Fortschritt {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for Fortschritt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Fortschritt").field(&self.stand()).finish()
    }
}

impl Fortschritt {
    /// Zu Beginn einer Rechnung: kein Abbruch, nichts fertig.
    pub fn beginne(&self) {
        self.0
            .abbrechen
            .store(false, std::sync::atomic::Ordering::Relaxed);
        self.0.stand.send_replace((0, 0));
    }

    /// Meldet `fertig` von `alle` (Arbeitsfaden); `false` heißt: abbrechen.
    #[must_use]
    pub fn weiter(&self, fertig: usize, alle: usize) -> bool {
        self.0.stand.send_replace((fertig, alle));
        !self.abgebrochen()
    }

    /// Bittet die laufende Rechnung, aufzuhören (Ansicht).
    pub fn brich_ab(&self) {
        self.0
            .abbrechen
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// Ob um Abbruch gebeten ist.
    #[must_use]
    pub fn abgebrochen(&self) -> bool {
        self.0.abbrechen.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Der letzte gemeldete Stand: fertig, alle.
    #[must_use]
    pub fn stand(&self) -> (usize, usize) {
        *self.0.stand.borrow()
    }

    /// Wartet auf die nächste Meldung (für die Ansicht).
    #[must_use]
    pub fn empfaenger(&self) -> tokio::sync::watch::Receiver<(usize, usize)> {
        self.0.stand.subscribe()
    }
}

/// Zwischenstände und Abbruch einer langen Rechnung, die schon unterwegs etwas zu zeigen hat
/// (ein Plot, der sich aufbaut): Der Arbeitsfaden meldet jeden Stand ([`Zwischen::melde`]),
/// die Ansicht liest ihn über [`Zwischen::empfaenger`]. Gleich sind zwei Griffe, wenn sie
/// dieselbe Rechnung meinen.
pub struct Zwischen<T>(std::sync::Arc<ZwischenInnen<T>>);

struct ZwischenInnen<T> {
    abbrechen: std::sync::atomic::AtomicBool,
    stand: tokio::sync::watch::Sender<Option<T>>,
}

impl<T> Clone for Zwischen<T> {
    fn clone(&self) -> Self {
        Self(std::sync::Arc::clone(&self.0))
    }
}

impl<T> Default for Zwischen<T> {
    fn default() -> Self {
        Self(std::sync::Arc::new(ZwischenInnen {
            abbrechen: std::sync::atomic::AtomicBool::new(false),
            stand: tokio::sync::watch::Sender::new(None),
        }))
    }
}

impl<T> PartialEq for Zwischen<T> {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}

impl<T> std::fmt::Debug for Zwischen<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Zwischen")
    }
}

impl<T> Zwischen<T> {
    /// Zu Beginn einer Rechnung: kein Abbruch, kein Stand.
    pub fn beginne(&self) {
        self.0
            .abbrechen
            .store(false, std::sync::atomic::Ordering::Relaxed);
        self.0.stand.send_replace(None);
    }

    /// Meldet den Stand (Arbeitsfaden); `false` heißt: abbrechen.
    #[must_use]
    pub fn melde(&self, stand: T) -> bool {
        self.0.stand.send_replace(Some(stand));
        !self.abgebrochen()
    }

    /// Bittet die laufende Rechnung, aufzuhören.
    pub fn brich_ab(&self) {
        self.0
            .abbrechen
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// Ob um Abbruch gebeten ist.
    #[must_use]
    pub fn abgebrochen(&self) -> bool {
        self.0.abbrechen.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Wartet auf den nächsten Stand (für die Ansicht).
    #[must_use]
    pub fn empfaenger(&self) -> tokio::sync::watch::Receiver<Option<T>> {
        self.0.stand.subscribe()
    }
}

#[cfg(test)]
mod zwischen_tests {
    use super::Zwischen;

    #[test]
    fn meldet_und_bricht_ab() {
        let z = Zwischen::<u32>::default();
        let g = z.clone();
        assert_eq!(z, g);
        assert_ne!(z, Zwischen::default());
        assert!(g.melde(3));
        assert_eq!(*z.empfaenger().borrow(), Some(3));
        z.brich_ab();
        assert!(!g.melde(4));
        z.beginne();
        assert!(g.melde(5));
        assert_eq!(*g.empfaenger().borrow(), Some(5));
    }
}

#[cfg(test)]
mod fortschritt_tests {
    use super::Fortschritt;

    #[test]
    fn meldet_und_bricht_ab() {
        let f = Fortschritt::default();
        let g = f.clone();
        assert_eq!(f, g);
        assert_ne!(f, Fortschritt::default());
        assert!(g.weiter(3, 10));
        assert_eq!(f.stand(), (3, 10));
        f.brich_ab();
        assert!(!g.weiter(4, 10));
        f.beginne();
        assert!(g.weiter(0, 10));
    }
}
