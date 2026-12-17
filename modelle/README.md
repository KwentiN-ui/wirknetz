# Example models

Open this folder as a project (`wirknetz modelle`). The models are sorted from simple to demanding;
the comment at the top of each file says what it shows and what to try. Their texts are in German.

| Model | Shows |
| --- | --- |
| `leistungsanpassung.wn` | The smallest model: one formula, one check, a range over the load (maximum inside the range) |
| `bewegung.wn` | A curve over time: velocity and position from a constant acceleration (`der`, boundary values) |
| `vollbruecke.wn` | Parts from the standard library (`@std`) connected by ports: a bridge circuit |
| `messgeraet.wn`, `messgeraet_nachweise.wn` | A rope-force meter: undirected blocks, any quantity can be sought; the second adds checks and several questions |
| `fahrprofil.wn` | A drawn velocity profile (sketch) whose area is the distance |
| `trapezlast.wn` | A drawn load on a statically indeterminate beam |
| `balken.wn` | A beam solved over its length: deflection curve, lightest cross-section, series |
| `rechteckrohr.wn` | A profile drawn as a sketch; its section values feed the beam formulas |
| `kragarm_formen.wn` | Several sketches as variants, compared with a variant table |
| `kran_katalog.wn` | Discrete choices: material catalog, wheel count, cost |
| `rohrleitung.wn` | Pressure along a pipe path with a height profile |
| `kurvenscheibe.wn` | A cam contour as a sketch: lift, velocity, acceleration |
| `welle.wn`, `wellennachweis.wn` | A stepped shaft from a sketch: deflection, then the proof at a shoulder |
| `getriebestufe_gerade.wn`, `getriebe_kette.wn` | A spur gear stage with profile shift, and a chain of two stages as a component |

Smaller models for individual language forms live in `pruefung/modelle/`.
