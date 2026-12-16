# wirknetz

**wirknetz** is a tool for designing technical systems in mechanical engineering. It aims to
give you a feel for how cause and effect connect in a branching model: which quantity drives
the result, which check is becoming critical, what happens if I change this here? The physics
is complicated enough, so the tool should never get in the way.

![A question asked of a two-stage gear train model: on the left the question with sliders, in the middle result, checks and the picture of the model with values, on the right the influence of every input on the quantity sought](doku/bilder/01_frage_mit_bild.png)

> [!NOTE]
> The documentation in `doku/` is currently written in German. The app itself and the error
> messages of the core are bilingual (German/English), and the text format uses English
> keywords only.

## The idea

A **model** consists of **quantities** (force, diameter, stress, ...) and **blocks** that
describe how these quantities relate. Blocks are **undirected**: `sig = F/A` does not say
which side is input and which is output.

That is decided by a **question**. It states which quantities are known and which are sought.
The same equation therefore serves to check a design (stress from force and area), to size it
(area from force and allowable stress) and to work backwards in operation (force from measured
strain). wirknetz picks out the part of the model the answer depends on and computes only that,
so even a very large model stays fast.

Units are part of the model: values carry units (`F = 20e3[N]`), dimensions are checked, and
mismatches are reported instead of silently computed.

The **answer** is more than numbers. It also shows:

- **Influence**: how strongly each sought quantity reacts to each input, as a local exponent
  (1 % more input gives so many % more or less result),
- **Checks**: the utilisation of every inequality, and which one governs,
- **Derivation**: how the number comes about, block by block with the values substituted,
- **Curves**: how a quantity changes over another, with the limits of the checks,
- **Best**: a suggestion from optimisation for a goal under all checks,
- **Scatter**: how far the result varies when inputs are uncertain, and where within a range of
  a quantity a check becomes tightest.

Further building blocks of the format:

- **Components** (reusable, nestable, with ports and symbols, similar to Modelica) that are
  placed as parts into other models, plus your own libraries of them.
- **Fields over space and time**: ordinary differential equations as initial value problems
  over time (`der(x) = ...`) and boundary value problems over a coordinate (for example a
  beam: deflection, slope, moment, shear), with adaptive meshes, integrals, and influence and
  scatter bands around the curves.
- **Sketches and tools**: 2D sketches with constraints (points, lines, arcs, dimensions) whose
  results (area, moments of inertia, centroid, ...) feed into formulas. Tools share one
  extensible frame.
- **Variant tables**, catalogues and curves for discrete choices (materials, standard parts,
  bearings), also as axes of a question.
- **Multi-line blocks** that group related equations, boundary conditions and checks under one
  name.
- **Early design without formulas**: with "depends on" and "grows with", wirknetz already shows
  tendencies before any formula exists.

> [!NOTE]
> wirknetz is a prototype under active development. Text format and user interface are still
> changing. The example models are toy models used to try out the method. They are not
> calculations according to any standard.

## A model in text

A model is a text file `.wn`. Keywords are English; names and descriptions are free:

```text
# Tension rod: choose the diameter so that the stress holds.
quantity F        [N]                 "Load"
quantity d        [m]    0.001..0.1   "Diameter"
quantity A        [m^2]               "Cross-section area"
quantity sig      [Pa]                "Stress"
quantity sig_zul  [Pa]                "Allowable stress"

block Area:         A = pi*d^2/4
block Stress:       sig = F/A
block Check stress: sig <= sig_zul

point Example: F = 1000[N], d = 10[mm], sig_zul = 200[MPa]

question Design "Diameter for the load at a chosen stress"
    known     F = 1000[N], sig = 150[MPa], sig_zul = 200[MPa]
    fixed     F
    uncertain sig_zul = 180..220[MPa]
    find      d
    checks    Check stress
    start     Example
end
```

More in [doku/textformat.md](doku/textformat.md). The app writes the same format: what is built
in the picture afterwards stands as readable text in the file, and a file changed in an editor
appears in the picture immediately.

## Screenshots

| | |
| --- | --- |
| ![Building in the picture: parts with ports and quantities of a gear train](doku/bilder/02_bauen_ebene.png) | ![The text of the file in the editor](doku/bilder/03_code.png) |
| **Building in the picture**: quantities, blocks and parts with ports | **Code**: the same state as text, with suggestions and a quick reference |
| ![Points as a table](doku/bilder/04_punkte.png) | ![Optimisation suggestion](doku/bilder/05_bestes.png) |
| **Points and catalogues** edited as tables | **Best**: a suggestion under all checks |
| ![A question over a range with scatter](doku/bilder/06_bereich_und_streuung.png) | ![Curves over the position along a beam with a band](doku/bilder/07_verlauf_ueber_x.png) |
| **Range and scatter**: the worst place of a check | **Curves over x**: deflection of a beam with the band of the uncertain inputs |
| ![A variant table](doku/bilder/08_variantentabelle.png) | |
| **Variant tables**: discrete choices as rows | |

## Installing

wirknetz is a desktop app for Windows and Linux. Each version is available under
[Releases](https://github.com/KwentiN-ui/wirknetz/releases):

- **Windows**: install `Wirknetz_<version>_x64.msi`. The installer is not signed; Windows warns
  on first start (SmartScreen: "More info" -> "Run anyway"). Afterwards a double click on a
  `.wn` file opens wirknetz.
- **Linux**: make `wirknetz_<version>_x86_64.AppImage` executable (`chmod +x`) and run it. With
  AppImageLauncher it also opens `.wn` files.
- **Portable**: unpack `wirknetz-<version>-windows-x86_64.zip` or `...-linux-x86_64.tar.gz`; it
  contains the program `wirknetz`, the example models in `modelle/`, LICENSE and README. On
  Linux the program needs WebKitGTK 4.1 and GTK 3 (on Debian/Ubuntu
  `sudo apt install libwebkit2gtk-4.1-0 libgtk-3-0`); the AppImage bundles them.

**From source** with [`rustup`](https://rustup.rs) (Cargo fetches the toolchain from
`rust-toolchain.toml` on first use). On Linux first run
`sudo apt install libwebkit2gtk-4.1-dev libxdo-dev libgtk-3-dev`; on Windows nothing is needed
(WebView2 ships with Windows 10 and 11):

```sh
cargo run -p app --release -- modelle
```

## Projects

A project is a **folder of `.wn` files** (also in subfolders, libraries of components
included). wirknetz opens it, reads all files and writes every change back immediately as
text. If a file changes from outside, for example through `git pull` or another editor, the app
picks up the new state. Projects are therefore easy to version, diff and merge with **git**:
there is no database and there are no binary files.

```text
wirknetz                    # last opened folder, otherwise the start page
wirknetz path/to/project    # open this folder
wirknetz path/model.wn      # open the folder of the file, with the file in front
```

The start page lists recently opened folders. Language (German/English), that list, and the
size and position of the window are stored in `einstellungen.txt` in the configuration
directory (`~/.config/wirknetz/`, on Windows `%APPDATA%\wirknetz\`).

How to work with the app is described in [doku/bedienung.md](doku/bedienung.md) (German).

A bundled standard library (`bibliothek/`: translation, heat conduction, DC circuits, time)
provides ready-made components, and `modelle/` contains example models.

## Architecture

wirknetz is a Rust workspace; the desktop app is the only user interface (built with
[Dioxus](https://dioxuslabs.com), calling the core directly, no server and no network).

| Crate | Purpose |
| --- | --- |
| `kern` | Computation core: formulas, model, text format, structure analysis, solving, answer, optimisation. No I/O. |
| `einheit` | Reading units, dimensions, conversion. Independent of the core. |
| `sprache` | Texts for humans in German and English (`t!(de, en)`). |
| `protokoll` | Data types between app and service, independent of the core. |
| `dienst` | Holds the files of a project, translates protocol into core calls and back, computes the layout of the picture. |
| `platte` | The project folder on disk: read, write via a temporary file, watch. |
| `app` | The desktop app (Dioxus), program `wirknetz`. Calls `dienst` directly. |

More in `doku/` (German):

- [doku/textformat.md](doku/textformat.md): the text format `.wn`
- [doku/bedienung.md](doku/bedienung.md): the app
- [doku/entwickeln.md](doku/entwickeln.md): rules in the code, tests, CI, installer and release

## Contributing and releases

Before every push, `cargo build`, `cargo clippy --all-targets` and `cargo fmt --all --check`
must pass for the whole workspace (see [doku/entwickeln.md](doku/entwickeln.md)). CI uses path
filters to run only what a change affects. Releases are triggered manually through the
**Release** GitHub Actions workflow (version bump patch/minor/major, Linux and Windows builds,
MSI and AppImage installers, tag and GitHub release).

## License

wirknetz is licensed under the [GNU Affero General Public License, version 3](LICENSE)
(`AGPL-3.0-only`). Anyone who distributes a modified version or offers it to others for use
over a network must make the source code of that version available to them under the same
license.
