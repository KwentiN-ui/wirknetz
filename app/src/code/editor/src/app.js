// Einstieg der Desktop-App (app/src/code/): legt nur `window.wnCodeansicht` an. Die Brücke
// in app/src/code/bruecke.js ruft es mit dem Gastelement und einer `frage`, die über den
// Kanal von Dioxus Rust fragt. Kein fetch, kein Server.
import { erzeuge } from "./codeansicht.js";

window.wnCodeansicht = erzeuge;
