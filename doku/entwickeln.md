# Development

## Principles

- **The view never waits.** The app calls `dienst` directly, always on a worker thread;
  nothing is ever computed on the UI thread.
- **Blitz-ready.** No `web-sys`, no JavaScript except in `app/src/code/` (code view) and
  `app/src/ebene/kamera.js` (zooming and panning in the webview, because every event routed
  through Rust costs two frames of lag; the Rust handlers remain as a fallback). Inputs go
  through `app::feld`, drawing and dragging are done in Rust, CSS is kept plain. This way the
  app can later switch to Dioxus Native.
- **The view never shows everything.** No list whose length grows with the model is drawn in
  full. Lists come from the service in limited form and state their total count. Models with
  thousands of quantities must stay fluid.
- **No panics outside of tests.** `unwrap`, `expect`, `panic!`, indexing with `[]`, `todo!`,
  `unimplemented!` and `unreachable!` are forbidden by Clippy, and so is `unsafe`.
  Exceptions exist only one at a time with `#[expect(…, reason = "…")]`. The lints are in the
  workspace `Cargo.toml`; `clippy::pedantic` is on.
- **Pinned versions.** The toolchain is in `rust-toolchain.toml`, dependencies are pinned with
  `=`, so that the same lints apply locally and in CI.
- **Identifiers are German**, like the former text format keywords (the format itself now uses
  English keywords).
- **Every text for humans exists in German and English** (crate `sprache`). Core, protocol and
  service write messages with `t!(de, en)` and `schreibe!(f, de, en, …)` (the core also has
  `formatiere!` and `schreibe_zeile!`); the language comes from `wirknetz_sprache::jetzt()`,
  which the app sets (or `mit` for one section). If a translation is missing, the code does
  not build. What the service keeps (the messages of a file) it holds as `Beide<T>`, in both
  languages. Code never reads the wording of a message to decide something, only its kind.

## Before every push

```sh
cargo build
cargo clippy --all-targets
cargo fmt --all --check
```

Building the whole workspace on Linux needs the webview libraries:

```sh
sudo apt install libwebkit2gtk-4.1-dev libxdo-dev libgtk-3-dev
```

On Windows nothing is needed (WebView2 ships with Windows 10 and 11).

## Building and starting the desktop app

The user interface is a desktop app in Dioxus (crate `app`, program `wirknetz`). It computes
by itself, without a network. Build and start, the same on Linux and Windows:

```sh
cargo run -p app --release                 # empty window, choose a folder
cargo run -p app --release -- modelle      # with this folder as the project
cargo run -p app --release -- modelle/kran_zahlen.wn   # folder of the file, file open
```

On Linux the app runs natively under Wayland (WebKit draws on the GPU). If the window stays
blank with an old driver, `WIRKNETZ_X11=1 cargo run -p app --release` starts it like Dioxus's
default, through XWayland and without DMA-BUF. Without a Wayland session GTK takes X11 by
itself. With the NVIDIA driver the app restarts itself once with
`WEBKIT_DISABLE_DMABUF_RENDERER=1`, because WebKit gets no GBM buffers there
(`WIRKNETZ_DMABUF=1` turns this off).

Without an argument the app opens the last opened folder, otherwise the start page. Language,
recently opened folders, and the size and position of the window (`app/src/fensterlage.rs`)
are stored in `einstellungen.txt` in the configuration directory (`~/.config/wirknetz/`, on
Windows `%APPDATA%\wirknetz\`).

Structure of the app: the state of a window (`Fensterzustand` in `app/src/fenster.rs`: project
with open file, state of the folder, mode, panes) lives at the top of the window; views fetch
it from the context. `dienst` is called directly, always on a worker thread through
`use_abfrage` (`app/src/arbeit.rs`): the key of a query contains the state of the folder, and
answers to older keys are discarded. Write view logic as pure functions so that it can be
tested without a window.

The installers (Windows MSI, Linux AppImage) are built by the workflow **Installer** (Actions
→ Installer → Run workflow, on any branch; the files are afterwards attached to the run as
artifacts). Locally this works with the Dioxus CLI in the version from
`.github/workflows/installer.yml`:

```sh
cargo binstall dioxus-cli@0.7.10           # or: cargo install dioxus-cli@0.7.10 --locked
cd app
dx bundle --platform desktop --package-types appimage --release   # Linux
dx bundle --platform desktop --package-types msi --release        # Windows
```

The CLI must have the same version as Dioxus in `Cargo.toml`. The files end up in
`target/bundle/`. Name, icon (`app/symbole/`, source `wirknetz.svg`) and the association of
the extension `.wn` are in `app/Dioxus.toml` and `app/bundle/`. The installers are not signed:
Windows warns on first start (SmartScreen, "More info" → "Run anyway"). The AppImage only
associates `.wn` once it is integrated into the system (for example with AppImageLauncher).

## Release

Actions → **Release** → Run workflow, level patch, minor or major. The workflow raises the
version of the workspace, builds a portable archive per system (`wirknetz` + `modelle/` +
LICENSE + README) and the installers, and only when everything is built does it commit the
version to main, set the tag `vX.Y.Z` and create the GitHub release with all four files. If a
build fails, main stays untouched. With the box **Probelauf** (dry run) ticked, or on a branch
other than main, it only builds (files as artifacts of the run) and publishes nothing. The
old Leptos interface with its server is kept for reference in commit `8a521c3`.

## Tests

```sh
cargo test -p wirknetz-kern                      # computation core
cargo test -p protokoll -p dienst                # contracts between core and service
cargo test -p app -p wirknetz-platte             # app rules, app/service contracts, disk
app/pruefung/rauchtest.sh [image.png]            # app with a window under Xvfb (Linux only)
app/pruefung/ebenenmessung.sh <file.wn>          # measure zoom/pan in the Ebene picture (Xvfb)
```

Testing is targeted: the contracts between the crates and important behaviour, no trivia. For
the app, in three layers:

1. Pure rules as unit tests next to the code (hits, shapes, history, question state …); what
   needs signals is checked by a `VirtualDom` without a window (`fenster.rs`: switching file
   and project, lock on errors in the code).
2. `app/tests/vertraege.rs`: for each workflow the same `dienst` calls as the views make
   (open, large model, command with undo through files, question, Best, sketch).
3. A smoke test with a window (`app/examples/rauchprobe.rs`): starts the app, opens a model,
   waits for the Ebene and an answer, and exits.

The workflows in `.github/workflows/` have path filters: `ci.yml` (core), `dienst.yml`
(protocol, service, time limits in the release profile), `app.yml` (app and disk; Windows only
when app or build change). A change only to the app never starts the tests of the core; a
change to the core also checks the contracts of service and app.

## Adding a new tool

A tool is a block that the user interface edits with its own tool (the sketch `sketch` is the
first). In text it is a section `<word> Name [unit] "…" … end`. The frame is in
`kern/src/werkzeug.rs`. The core lowers every tool: its inner unknowns become quantities
`Name.…`, its constraints and results become blocks. Structure, solver, influence and
derivation therefore need no special case.

1. A module `kern/src/werkzeug/<name>.rs` with a type implementing `Werkzeug`: `WORT`,
   `ZEILENWOERTER`, `ERGEBNISSE` (functions `f(Name)`, each is the inner quantity `Name.f`),
   `EINHEIT` (what stands in square brackets in the head), `lies` (only the lines inside),
   `innengroessen` (with a start value from the drawn position), `gleichungen` (through
   `Senke`: `innen`, `formel` for references to model quantities, `gleichung`), `ast_treu`
   and `formelstuecke` (which pieces of a line are formulas over model quantities).
2. A branch in `Werkzeugart` and `Werkzeugblock` and in their `match`es; the compiler shows
   every place. Errors of the tool as an own `enum` with a branch in `WerkzeugFehler`.
3. Nothing else: reader, outline, formatter, directory, suggestions and renaming read the
   words and formula pieces through the frame. The test tool `probe`
   (`kern/src/werkzeug/probe.rs`, tests only) shows the smallest complete case.

## Adding a tool to the user interface

Once the steps above are done, a tool exists in the core. In protocol, service and user
interface it is added through a shared frame. The messages are the same for all tools:

- **Open**: `WerkzeugAnfrage` → `Werkzeugstand`.
- **Command**: `Befehl::Werkzeug` with `Werkzeugbefehl` (insert lines, remove lines, set value).
- **Drag**: `ZiehAnfrage` → `ZiehAntwort`.

What differs per tool is held in an `enum` per kind in the shared envelope
(`protokoll/src/werkzeug.rs`). The compiler shows every place:

1. **Protocol**: a branch in `Werkzeugart`. Plus one each in `Werkzeuginhalt` (what the
   workspace shows), in `Werkzeugeigen` (own commands, if the three general ones do not
   suffice), in `Werkzeuggriff` (what can be dragged) and in `Werkzeuglage` (the position
   while dragging).
2. **Service** (`dienst/src/werkzeug.rs`): a branch each in `art`, `inhalt` (from the
   `Werkzeugblock` of the core), `fuehre_aus` for the own commands, `mitzuentfernen` and
   `ziehe_werkzeug`. Head, lines, results with values, messages on lines, bindings, degrees of
   freedom and solving near the drawing are shared. So is the value source (the drawing or a
   saved question).
3. **App** (`app/src/werkzeuge/`): a branch in `eintrag(art)` (name, icon, surface, bar, keys)
   and in `Sicht` (what the tool keeps in the window), plus a module with the workspace
   (model: `app/src/werkzeuge/skizze/`). The compiler shows the rest.

The frame (`app/src/werkzeuge/mod.rs`) brings along for all tools: a head with name,
determinacy and value source (drawing, question, point), undo and redo through the text, the
tool list, results and bindings (description before the symbol), the dialog "set or bind
dimension" (`binden.rs`) and the messages of the core on the lines. Every gesture is a
`Werkzeugbefehl` through `aendern::fuehre`.

## Code view (CodeMirror)

The editor of the code view is JavaScript and lives bundled as `app/src/code/codemirror.js` in
the repo, so building needs no Node. How to rebundle it after a change is described in
[`app/src/code/editor/README.md`](../app/src/code/editor/README.md).
