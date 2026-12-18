# The text format `.wn`

A wirknetz model is a text file with the extension `.wn` in UTF-8. Every line begins with a
keyword. `#` starts a comment up to the end of the line, blank lines are allowed. The order of
the lines is largely free: a quantity may also stand after the block that uses it.

The keywords are English (`quantity`, `block`, `component`, `question` …) so that the format is
readable outside the German-speaking world. Names, descriptions and comments are free; names
may contain umlauts and Greek letters (`σ_zul`, `µ`). Older files with German keywords
(`groesse`, `baustein`, `frage` …) are converted by
`python3 werkzeuge/auf_englisch.py <file or folder>`; the table at the end of this page shows
the mapping.

The user interface reads and writes exactly this format. When it changes something, it changes
only the affected lines. Comments, order and alignment of the remaining text stay. A file may
contain errors while it is being edited: every error names line and column, and the rest of the
model stays computable.

Next to the code, the interface has a **quick reference** from which every example can be
inserted at the caret.

## Quantities

```text
quantity <name> [<unit>] <from>..<to> <integer | from …> = <formula> "<description>"
```

Only name and unit are required. The unit stands in square brackets, `[1]` means
dimensionless. Everything else is optional and comes in this order.

```text
quantity F    [N]                      "Load"
quantity d    [m]   0.001..0.1         "Diameter"
quantity z    [1]   12..80 integer     "Number of teeth"
quantity m    [mm]  from 1, 1.5, 2, 3  "Module (standard series)"
quantity mu   [1]   0.1..0.2           "Friction coefficient"
quantity sig  [Pa]                     "Stress"
```

The network is undirected: a quantity does not say whether it is given, chosen, sought or
uncertain. Only the question says that (`known`, `fixed`, `find`, `optimize`, `range`,
`uncertain`). The range of a quantity limits which values it may take (slider, search, sign).

`integer` allows only whole numbers, `from` only the values of a list.

### Descriptions in several languages

Wherever a description `"…"` stands (`quantity`, `port`, `domain`, `flow`, tool sections,
`question`), a dictionary may stand instead of the single text: a language tag before each text.

```text
quantity c [N/mm] de "Federsteifigkeit" en "spring stiffness"
```

`de` and `en` are known. A single text without a tag applies to all languages. An unknown or
duplicate tag, and a text without a tag next to texts with tags, are errors; the correction
inserts a tag. The app shows the text in the language of the interface (fallback: the first
language). If you change a description in the app, only the entry of that language changes.

The description of a component is the `#` lines directly above `component`. Lines `# de: …` and
`# en: …` are the versions per language, lines without a tag apply to all:

```text
# Cylindrical helical compression spring, DIN EN 13906-1, static.
# de: Druckfeder aus Runddraht
# en: compression spring of round wire
component CompressionSpring
```

Unlike with `"…"`, mixing is intended here: a comment can have a shared part (standard,
source, symbols) that need not be translated. The app first shows the lines without a tag and
below them the lines of the interface language; in the example in English "Cylindrical helical
compression spring, DIN EN 13906-1, static." and "compression spring of round wire".

### Range and sign

Without a range, a quantity is **positive**: the core computes it in `ln x`, its influences are
exponents (power law). Zero and negative values are then impossible, also as a start value. A
range with a lower bound of zero or below makes the quantity one **with sign**; it may become
zero and negative, and its influences are slopes.

One side of the range may be missing:

```text
quantity v0 [m/s] 0..     "Initial velocity, from zero, open upwards"
quantity dv [m/s] ..50    "Increment, up to 50, open downwards (always with sign)"
quantity d  [mm]  2..     "Diameter, from 2 mm, positive"
quantity F  [N]   ..      "Force, both sides open: with sign, scale 1 N"
```

What an open side means:

- **Scale**: the core computes a quantity with sign relative to the width of its range. With an
  open side, the magnitude of the existing bound applies, at least 1 in the unit of the
  quantity (`0..` gives 1, `..50` gives 50).
- **Start without a value**: such a scale away from the bound in the open direction (`0..`
  starts at 1, `..50` at 0, `2..` at 4).
- **Slider**: it adjusts around the value and stops at the existing bound; with an open side it
  reaches ±10 % of the value (at least ±10 % of the scale).
- **Search for the best**: it needs both bounds. If one is missing in the model, the question
  names a search range: `optimize v0 0..30[m/s]`. The existing bound of the model still
  applies.
- **`range`** needs a span with both ends: without a span in the question, `range` only works
  over a closed range. `uncertain` always names its own span.

If a point contains the value zero (or a negative one) for a quantity without a range, the
editor shows a hint and offers to add `0..` behind its unit.

### Units

The SI units with prefixes (`mm`, `kN`, `MPa`, `GPa`) are known, plus `min`, `h`, `bar`, `l`,
`°`, `%`, `°C` and compounds of them: `N*m`, `N/mm^2`, `1/min`, `kg/m^3`, `MPa^0.5`,
`m^(1/3)`. A numeric factor is allowed (`[1000*MPa^0.5]`). `°C` stands alone only and means
the absolute temperature; temperature differences and compound units use `K`.

A value that the text gives to a quantity (`point`, `known`, `designcase`, `range`,
`optimize`) carries its unit in square brackets directly behind the number: `S = 20e3[N]`. Any
unit of the same dimension is allowed, conversion is automatic: `S = 20[kN]` is the same. A
span carries the unit once at the end, valid for both ends: `range Q = 1000..5000[kg/h]`. Only
values of dimensionless quantities (`[1]`, `[%]`, `[°]`) may stand without a unit; they then
count in the unit of the quantity. A missing unit is a read error; the editor offers to add
the unit of the quantity, for one line or for the whole file at once.

Values in tables (variant table, steps, cases, curve, measurement data) and the range in the
`quantity` line stand without a unit in the unit of the quantity given in the head there or in
the same line. Computation is done in SI internally. A part may bind a quantity in `[mm]` to
one in `[m]`; only the dimension must be equal. In the interface you may add a unit when
typing: `3 mm` in the field of a quantity in `[m]` becomes `0.003`. What the interface writes
into the text (save point, grid, save question) carries the unit of the quantity.

Every formula is checked for its **dimension**. If it does not fit, the block is an error; the
message names both sides with their dimension. Numbers in formulas are dimensionless, with
three exceptions:

- `0` fits every dimension (`x >= 0`).
- A number facing a single quantity counts in its unit (`d <= 0.05` with `d [m]`).
- A number may carry its unit in square brackets: `9.81[m/s^2]`, `7850[kg/m^3]`,
  `210e9[Pa]`.

For approximation and numerical-value equations whose units do not work out, a coefficient
with a suitable unit or a dimensionless helper quantity helps: `quantity d_rel [1]` with
`block Reference: d_rel = d/1[mm]`.

### Quantity with formula

Often a quantity has exactly one formula that determines it. There is a shorthand: the formula
with `=` behind unit, range and value set, before the description.

```text
quantity A   [mm^2] = pi*d^2/4  "Cross-section"
quantity sig [MPa]  = F/A       "Stress"
```

This is exactly the same as the quantity without a formula and a block of the same name,
`block A: A = pi*d^2/4`. The block is undirected like any other: a question may know `A` and
seek `d`. Derivation and messages name it with the name of the quantity; in the Ebene the
formula stands in the node of the quantity instead of in a block of its own.

The shorthand is deliberately simple: only one equation with the quantity alone on the left.
For a check (`<=`), cases, steps, a curve or a formula that connects several quantities, a
block is used. A second block of the same name does not exist next to it. The editor converts
between the two notations by click (properties of the quantity or of the block).

## Blocks

A block is an undirected relation between quantities. Which quantity follows from which is
decided only by the question.

```text
block Area:         A = pi*d^2/4
block Stress:       sig = F/A
block Check stress: sig <= sig_zul
```

Formulas know `+ - * / ^`, parentheses, `sqrt`, `sin`, `cos`, `tan`, `exp`, `ln`, `abs`, `min`,
`max` and `pi`; for curves also `der`, `integral` and more (see
[Fields over space and time](#fields-over-space-and-time)). An **inequality** (`<=` or `>=`) is
a **check**: the answer shows its utilisation, and optimisation keeps it.

### Several equations in one block

If nothing stands behind the colon of `block Name:`, the more deeply indented lines below
belong to the block. It groups related things under one name, such as the equations of a beam,
its boundary conditions or its checks.

```text
block Beam:
    Deflection: der(w) = phi        # line with a name
    Curvature:  der(phi) = M/(E*I)
    der(M) = V                      # line without a name
    der(V) = -q

block Checks:
    Deflection: f <= L/300
    Stress:     abs(M)/W <= sig_zul
```

- A line is anything that may stand on one line behind `block Name:`: equation, inequality,
  `depends`, `balance`, `scaling`. The name in front (`Curvature:`) is optional. Blank lines and
  comment lines in between are allowed. `cases`, `steps`, `curve`, `quantity` and all other
  elements do not stand in a block.
- **The block computes nothing of its own.** It is equivalent to its lines as individual
  blocks: the core calls them `Beam: Deflection`, `Beam: der(M) = V` and solves each on its
  own. The block need be neither square nor solvable by itself. Messages and the derivation
  name the line with this name and point to it.
- The name of the block shares the namespace of blocks; two lines of a block are never named
  alike (even without a name, the text of the line counts as the name).
- `block Name: depends` without a list remains the empty single-line block. `block Name:` with
  no lines at all is an error; the editor offers to turn it into `depends`.
- In a question, `checks Checks` means all inequalities of the block, `checks Checks: Stress` a
  single one. A question may write its additional blocks multi-line in the same way.
- In the picture the block lies as **one** element; the wires are those of its lines.

**Block or component?** A block has no quantities of its own, is not reusable, has no ports and
no Ebene of its own in the picture. If the group needs helper quantities of its own or is to
occur several times, it is a [component](#components-and-parts); otherwise a block.

### Early design, without a formula

As long as there is no formula yet, three forms say *that* and *how* quantities are related.
The answer then shows tendencies instead of numbers and names what is still missing for
numbers.

```text
block Hunch:  depends a, b, c     # only: is related
block Moment: balance M | F, L    # left and right of | in the same direction, within one side opposed
block Mass:   scaling m * Q^0.75  # power law around the reference point of the question
```

## Fields over space and time

A **domain** is the position or the time over which quantities vary. Its bounds are numbers
with a unit or formulas of ordinary quantities; a bound such as `L` may be sought. A model may
have several domains.

```text
domain x [m] 0..L "Position along the beam"

quantity w(x) [m]   "Deflection"
quantity M(x) [N*m] "Bending moment"
```

A **field** `quantity w(x)` is a quantity at every point of `x`, also in components. In
formulas the following stand:

| Notation               | Meaning                                                      | Kind   |
|------------------------|--------------------------------------------------------------|--------|
| `der(w)`, `der(w, 2)`  | first, second derivative with respect to the domain (unit `m/m`, `m/m^2`) | field |
| `der(w, x)`, `der(w, x, 2)` | the same, naming the domain (must be that of `w`)       | field  |
| `x`                    | the domain itself, e.g. in `q0*x/L`                          | field  |
| `w(L)`, `der(w)(0)`    | value at one place                                           | number |
| `max(w)`, `min(w)`     | largest, smallest value (with one argument)                  | number |
| `argmax(w)`, `argmin(w)` | place of the largest, smallest value                       | number |
| `integral(q)`          | integral over the whole domain (unit times `m`)              | number |
| `integral(q, a, b)`    | integral from `a` to `b`                                     | number |
| `integral(q, 0, x)`    | running integral                                             | field  |
| `first(w > 2[mm])`     | first place at which the condition holds                     | number |
| `jump(V, a)`           | jump of the field `V` at place `a`                           | number |

Today a field runs over **one** domain. The notation for several is already fixed:
`quantity T(X, Time) [K]` with `der(T, X, 2)` and `der(T, Time)`; the core reads it and reports
"not yet".

What a block is follows from its formula:

- An equation with a field (`der(M) = V`) holds at **every place**. A case block over `x` and
  a curve over `x` (`curve q over x`) likewise.
- An equation of numbers only (`w(0) = 0`, `jump(V, a) = -F`, `f = max(abs(w))`) is an ordinary
  equation: a boundary or transition condition, or a characteristic value.
- An inequality with a field (`abs(M)/W <= sig_zul`) is a check at every place.

A field that one formula gives (`s = 0.5[m]*sin(2*phi)`, `cases` with a formula in each case,
`top(S, x)`, `ray(S, P, phi)`) needs no condition for its derivative: `der(s)` and `der(s, 2)`
are the formula differentiated with respect to the domain, case by case (other fields in the
formula by the chain rule). At the boundary of two cases the derivative may jump (a kink);
if the field itself jumps there (a step in a contour under `top`), the answer says so in words,
because there is no derivative at that place. A field that a differential equation or a port
gives keeps the rule below, and so does a formula that contains such a field or a characteristic
value (`s = ray(...) - min(ray(...))`): there `der` needs conditions as before. Measure
against a dimensioned quantity instead (`s = ray(...) - r_g`). A second derivative of `ray`
is expensive to solve (seconds per solution); see
[`modelle/kurvenscheibe.wn`](../modelle/kurvenscheibe.wn) for a cam with lift, velocity and
acceleration over the angle.

Every derivative needs a condition: `der(w)`, `der(phi)`, `der(M)` and `der(V)` of the beam
need four, every `jump` one more. If one is missing, the core says in words how many it needs,
which are given, and at which fields it is missing. A field cannot stand under `known`, a
domain not under `find`; a field may stand under `find`. An example is
[`modelle/balken.wn`](../modelle/balken.wn).

The core solves fields by Gauss collocation and adapts the mesh itself until every field is
accurate to about 1e-8 relative; if the maximum number of intervals does not suffice, it states
the accuracy reached. The places of `max`, `min`, `argmax`, `argmin` and `first` become mesh
points, as do case changes (`if x < a`) and support points of a curve over `x`; characteristic
values are as accurate there as the values at the mesh points. Sought bounds such as `L` and
sought places may move in the process. The answer shows every sought field as a curve; a check
over a field names the most unfavourable place. A case comparison over `x` must have `x` alone
on one side (`x < a`, not `2*x < a`). A characteristic value may also stand in a block for all
places (`der(w) = phi*max(V)/V0`) and in another characteristic value (`max(w - w(0[m]))`); a
running integral `integral(q, 0[m], x)` is a field. The core turns these into inner quantities
with their own condition (`max(V) = max(V)`, or a field `I` with `der(I) = q` and
`I(0[m]) = 0`) that do not appear in the picture. A case block of boundary or transition
conditions whose case depends only on choices (`if Support is Cantilever: M(L) = 0`) applies as
soon as the question fixes the table (`known Support = Cantilever` or a point); this is how a
variant table chooses the support of a beam. Not yet solved (the core says so in words): cases
over a field and derivatives above the order of the equations. `argmax`, `argmin` and `first`
may also be a condition (`t_95 = first(omega >= 0.95*omega_0)` with known `t_95` and sought
`J`); a place of `jump` or `w(a)` with sought `a` in the same part is not yet possible.

Influences, exponents, balance and distances to limits also exist for questions with fields.
For this the core differentiates the whole discrete system (the mesh moves with bounds such as
`L` and places such as `a`), so the numbers match the displayed values exactly. `max` and
`min` act through the value at their place, `argmax`, `argmin` and `first` through the moving
of the place. If a `max` has a second, almost equally high hump, the answer marks that: the
influence then holds only in the direction of today's hump. If the system is singular at the
solution, the influence is missing, and the answer says why.

With this, `goal`/`optimize`, `range` and `uncertain` also work with fields: characteristic
values may be the goal, and a check "for all x" counts with its most unfavourable place
(questions `Leichtester` and `Baureihe` in `modelle/balken.wn`). For the interface, on request
there is the band of a whole field over a box: at equally spaced fractions of the range, the
smallest and largest value over the corners.

### Shared domains: one time for all components

A `domain` line **without a span at top level** is a shared domain. The file offers it like a
component; whoever imports it means the same one:

```text
# @std/time.wn
domain Time [s] de "Zeit" en "time"

# a library
import "@std/time.wn": Time
component Storage
    quantity u(Time) [V] .. "Voltage"
    ...
end
```

Components name it directly (`quantity u(Time)`), without passing it through at the part. It
is the same through its origin (file and name), not through the name at the place of use:
`import "@std/time.wn": Time as t` gives the same time under the name `t`. A model has each
shared domain once; parts whose components name it share it. If a part sets it equal to
something (`part m: Storage (Time = tau)`), that is an error.

| Line | Where | Meaning |
|---|---|---|
| `domain x [m] 0..L` | in a component | own, one per part |
| `domain t [s] 0..t_end` | top level | domain of this model with a fixed span; components do not see it |
| `domain Time [s]` | top level | shared, importable; the span is given by the question |
| `domain x [m]` | in a component | error; the correction adds ` 0..L` |

A field over an own domain leaves its part only as a number (`w(L)`, `max(abs(M))`); as a port
(`port`) it is an error.

**Span in the question.** The span of a shared domain is given by the question with `span`:

```text
question Step
    span  Time = 0[s]..2[s]       # numbers with unit or formulas, also over sought quantities
    known m1.m = 2[kg], ...
    find  s_max
end
```

The core then computes over `Time.start .. Time.end`, two quantities that the question
assigns (a number becomes known, a formula such as `0[s]..t_end` an additional block
`Time.end = t_end`). Initial values stand at `Time = 0`; a span that does not contain 0 is
reported by the core like any place outside.

A span question needs only the values of the fields on its way. Fields that no field block and
no formula part such as `max(a - b)` connects form separate **subnetworks**; in a subnetwork a
field needs only the fields it depends on. Two example networks in one file (a voltage divider
and an RC element) are separate subnetworks: the question about the capacitor voltage knows
only source, resistor and capacitor of the RC element. If an RC and an RL element hang on the
same source, the voltage at the capacitor still does not need the coil; only the current from
the source needs both.

**Without `span` the question is stationary:**

| In the text | stationary |
|---|---|
| field `v(Time)` | simple quantity `v` |
| `der(v)`, `der(v, 2)` | 0 |
| block for all places | ordinary block |
| block with a place or characteristic value (`s(0) = s_0`, `max(s)`) | rests |
| block that names `Time` itself (`F0*sin(w*Time)`) | rests |

What only resting blocks determine (`s_0`, `s_max`) exists only with a time span; the answer
says so instead of making a suggestion for known quantities. A model without a shared domain
notices none of this. A field that an equation fixes for all places from ordinary quantities
(`a.s = s0` at the fixed point) is fixed over time: its derivatives are 0, so a fixed point on
a damper does not become a state without an initial value.

## Tables, curves and cases

```text
steps Factor: f over q      # staircase: the value holds up to the limit
  upto 100: 3.2
  upto 200: 1.7
  else:     0.7

curve Spring: F over s      # support points, linear in between
  0:    0
  0.01: 120
  0.02: 300

cases Stop:                 # one equation of its own per condition
  if x < 1: y = 0
  else:     y = 10
```

## Variant tables

A **variant table** (`variants`) has named rows and optionally columns. Its value is one of its
row names. Every column is a quantity; the chosen row sets it to the value of its cell. This
way a parameter set (material, standard part) stands in one row.

**The head explains the columns.** Every entry in the head is the `quantity` line of that
quantity without the word: name, unit in `[ ]`, optionally range and description. There is no
separate `quantity` line for a column quantity (a read error with a click that moves it into
the head). The head may wrap after a comma.

```text
# Parameter set: the unit in the head is that of the quantity and applies to every bare number.
variants Material: E [GPa] 0.. "Young's modulus", Re [MPa] 0.. "Yield strength",
                   rho [kg/m^3] 0.., price [1] 0..
    S235:    210, 235, 7850, 1.0
    S355:    210, 355, 7850, 1.15
    AlMgSi1:  70, 240, 2700, 3.4

# Names only, without columns.
variants Lubrication
    Grease
    Oil

variants Thread: d [mm], A_s [mm^2]
    "M10":     10, 58
    "M10x1,5": 10, 61.2
```

- The unit in the head is the unit of the quantity; a bare number of the column stands in it.
  A cell may carry its unit itself (`0.21[GPa]`); it must have the dimension of the quantity.
- A cell may be an expression without names (`2*105`, `pi/4`, `210e3/1.1`): it is computed, in
  the text it stays as written. An expression that gives no number (`1/0`) is a read error at
  the cell.
- An entry without `[unit]` in the head names a table (see below) or a component member
  (`m.E`, explained by the component); a quantity stands without a unit in the head only if it
  has no `quantity` line and is therefore unknown: reading reports that.
- Every row has one cell per column. Row names are unique, at least one row.
- A quantity is a column of at most one table.
- A row name that is not an identifier (`6204`, `M10x1,5`, `IPE 200`) stands in quotation marks.

A question chooses a row with `known Material = S355`, a point with `Material = S355`.

**Sketch as a column.** `sketch Name "description"` in the head declares a sketch place; the
cell of every row names a sketch of the Ebene. The place may stand in formulas wherever a
sketch name may stand, and means the sketch of the chosen row:

```text
quantity A [mm^2] 0.. = area(Profile)       "Area"
quantity I [mm^4] 0.. = inertia_x(Profile)  "Second moment of area"

variants Shape: sketch Profile "Sketch of the beam", k "Coefficient"
    Rectangle: Rectangle, 1.5
    Tube:      Tube,      1.2
    Circle:    Circle,    1.0
```

- Computation works as with a formula column: one case per row with the sketch of that row;
  the question needs only the dimensions of the chosen sketch (`known Shape = Circle` needs
  only `d`). Under `range Shape` the table computes over all sketches. `A` and `I` are then
  like formula columns of the table (see below).
- Read errors with a correction: a cell names no sketch (the correction offers the sketches of
  the file), the place is named like a quantity or sketch, and a sketch of the column lacks the
  point that the formula names via the place (such as the reference point in
  `inertia_x(Profile, P)`); the message names the sketch.
- Sketch and place can be renamed; cells and formulas follow.
- Method form: every function that takes a sketch also reads as a method of the sketch,
  `Profile.inertia_x(P)` for `inertia_x(Profile, P)`, `Profile.area()` for `area(Profile)`,
  `Wave.top(z)` for `top(Wave, z)`. Autofill offers the sketch, then its points (`Profile.P.x`,
  `.y`) and its methods after the dot.

**Scattering cells.** A number in a number column may scatter: `210±5` (deviation in the unit of
the cell, otherwise of the head), `210±2%` or, as typed, `210+-5`. The deviation applies upwards
and downwards and is not negative. If the question chooses this row, the quantity scatters as
under `uncertain` (band, share, checks "safe" or "only at the value"); under `range` this holds
per row, and the list names per check whether it holds over the band. A quantity under
`uncertain` in the question takes precedence. `fixed Material` (the name of the table)
switches off the scatter of the table: the question computes with the nominal values. `±` behind
a formula and a scattering cell in a column with formulas are errors with a correction.
Scattering, set and free cells may mix in one column (`640±40`, `240`, `100..300`, `-`): every
row counts on its own; only a formula or row cell in the same column forbids `±`.

**Free cells.** A cell may leave the quantity in its row free: `-` (free, as the head explains
it), bounds `12..40`, `12..`, `..40` or a series `from (1, 1.5, 2)`; the numbers in the unit of
the cell, otherwise of the head. In this row the quantity is an ordinary quantity (known,
sought, with a value in the point); in the other rows the cell sets it, and a value for it is
doubly determined. A range or series in the head (`m [mm] from (1, 1.5, 2)`,
`z [1] integer 1..100`) applies to all rows; a comma in a list stands in parentheses there;
`integer` may stand in the head without a range if every row sets the quantity or bounds it on
both sides (the range of the quantity is then that of all rows). What a cell may be is named by
the message about a cell that is none of these.

In the question, for the row that `known Table = Row` chooses and that leaves the quantity free:
`known z = 20` (within the bounds of the cell, otherwise "outside"), `range z = 15..20`,
`optimize z` (searches only within the bounds of the cell, narrowed by a search range of the
question) and `find z`. If the cell of the chosen row holds a series `from (1, 1.5, 2)`,
`range m` (also `range m = 1.5..2`) and `optimize m` is a discrete axis over the values of the
series; the row must stand earlier in the question for that (`known Gearset = small`). If the
chosen row sets the quantity, a value for it is doubly determined. A point may name `z = 20` if
its row leaves `z` free, within the bounds of the cell.

**Column quantities belong to the table.** Only the row is chosen from outside; the values of
the columns follow from it and cannot be set individually:

- A point that names a column quantity (`point P: E = 200`) is a read error; the correction
  strikes the member. A point value that was already there when a quantity was moved into a
  head is removed in the process.
- In a question, `range`, `optimize` and `uncertain` of a column quantity are not allowed.
  `known E = 210` is not either for a number column: the message names the row that fits, and
  the correction sets `known Material = S235`. A column with formula cells may be `known`; the
  chosen row is then solved backwards.
- If the quantity of a formula column is known and the cell of the chosen row is a number (or
  an expression without quantities), the question is over-determined: with a fixed row the
  check reports a surplus block, under `range`/`optimize` over the table the row stands in the
  list with the reason "over-determined". If the column has no formula cell (only numbers,
  scatter, free cells), the statement (`known z`, `optimize z`) applies only to the rows that
  leave the quantity free; rows that set it with a number stay in the list and compute with
  their value. This way a catalogue with partly free, partly set cells can be compared as a
  whole.
- In the picture of the Ebene there is no node per column quantity: the table is one node,
  lines to its column quantities end at it (only the table has a place `@ x, y`).
- `find` and `goal` on a column quantity and their checks remain allowed.
- **A field as a column:** the head explains it like the `quantity` line
  (`variants Load: q(x) [N/m] "Line load"`); a separate `quantity q(x)` line next to it is
  `GroesseImKopf`. A cell is a value (constant field) or a formula over the domain
  (`10e3[N/m]*x/1[m]`). `±`, `-`, `a..b` and `from (…)` are a read error there
  (`ZelleBeiVerlauf`). Boundary conditions stand outside the table. `range`, influence and
  derivation compute per chosen row as with formula columns.
- A part does not bind a column quantity of its component individually (`part s1: Rod (E = Ea)`
  is a read error); the table is to be bound (`Material = Material`). If there is a table of the
  same name outside, the correction offers exactly that.
- The information about a quantity (`GroesseInfo.spalte`) names its table and whether the
  column contains formulas.

A cell may also be a **formula** over quantities of the model, with functions of sketches and
fields. Then the equation `column = cell` of the chosen row applies. If the question fixes the
row (`known` or point), only its cell belongs to the question, and so does everything only it
needs. This way a table switches between sketches, for example, and the question needs only the
dimensions of the chosen one:

```text
variants Shape: A [mm^2] 0.., I [mm^4] 0..
    Rectangle: area(Rectangle), inertia_x(Rectangle)
    Tube:      area(Tube),      inertia_x(Tube)
    Circle:    area(Circle),    inertia_x(Circle)
```

- A column may mix numbers and formulas. A bare number counts in the unit of the quantity
  even then; a formula carries its units itself and is checked for units like any equation.
- Influence, derivation and the comparison with other rows go through the cell of the chosen
  row.

Without a fixed choice every row may apply, and the question needs everything the cells name.
The comparison with other rows checks the question anew per row and says what a row lacks. An
example is [`modelle/kragarm_formen.wn`](../modelle/kragarm_formen.wn).

A column may also be **another table**. Its cells then name rows of that table, and the row of
the outer table fixes the rows of the inner ones. This turns individual tables into one
consistent design that sets several properties at once:

```text
variants Design: Shape, Material, t [mm] 0..
    light: Tube,  S355, 2
    heavy: Plate, S235, 10
```

- Only the outer table is chosen (`known Design = light`, in a point `Design = light`). To choose
  a table that is a column of another is an error that points to the outer one.
- A table is a column of at most one other, and tables must not be columns of each other in a
  cycle. Chains over several levels are allowed. Likewise a quantity is a column of at most one
  table.
- The comparison with other rows switches the outer table; the inner ones switch with it.
- The table in the column stands in the same file or component.

A case block can likewise distinguish by the row of a table (`if Shape is Tube: …`); for one
quantity per row the column is shorter.

Until December 2026 tables without columns were called `choice Name: a, b` and with columns
`catalog`, the choice in the question `pick`. These words are no longer read; the editor offers
the conversion as a correction.

## Points

A point is a named working point: start values for computation and reference for questions.

```text
point Example: F = 1000[N], d = 10[mm], Material = S235
```

A `point` in a component is an **example point**: it names only quantities and variant tables of
the component (also paths into its parts, `w.d = 20[mm]`) and is not a point of the model. When
the app inserts a part of the component, it takes over its values with the name of the part in
front (`f1.c = 12[N/mm]`) into the current point; values that the point already has stay.
Fields and domains never stand in a point, only their bounds and start values as ordinary
quantities.

## Components and parts

A **component** is a reusable subnetwork with its own quantities and blocks. `port` instead of
`quantity` makes a quantity a port, to which the model connects something from outside. A
**part** inserts a component. In the parentheses it says which quantity inside equals which
quantity outside. The quantities of a part are then called `part.name`, such as `s1.T_ab`.

From outside every quantity of a part is reachable, also deep (`g.i.x`, `point P: s1.u = 3`):
the parentheses of a part, formulas and points may name them. A port is merely highlighted: it
is a place at the edge of the part in the picture, carries a connector kind, and stands in the
completion before the other quantities.

```text
component Stage
    port     T_in  [N*m]          "Torque at the pinion"
    port     T_out [N*m]          "Torque at the wheel"
    quantity u     [1]            "Ratio"
    block Torque: T_out = u*T_in
end

quantity T_motor  [N*m]          "Motor torque"
quantity T_wheel  [N*m]          "Torque at the wheel"

part s1: Stage (T_in = T_motor)
part s2: Stage (T_in = s1.T_out, T_out = T_wheel)
```

Components from other files of the model folder are fetched by `import`, with their names or
with `*` for all own components of the file:

```text
import "bibliothek/stufe.wn": Stage, Gearbox
import "lager.wn": *
```

The other file may be a whole model, with its own quantities, blocks, points and questions.
From it only the named components count, and those that these need as parts; the rest of the
file is not read, nor are its errors. The path is relative to the importing file. A file sees
its own components and those it imports itself: what an imported file in turn imports must be
fetched again by name if you want to use it as a part yourself. By name this also works via a
file that in turn imports the component; `*` fetches only the own ones. Files that import each
other in a cycle are an error.

`Name as Other` fetches a component under another name. In the importing file it is called only
that; its own component `Name` remains next to it:

```text
import "@std/mechanik/translation.wn": Spring as StdSpring, Fixed
```

A path beginning with `@name/` means a library; `@std/` is the bundled standard library
(read-only, version = version of the app). Such a path is not relative to the file, `@name/`
stands only at the beginning, and `..` does not lead out of the library. Files of a library
import each other relatively (`import "../werkstoffe/stahl.wn"`). The standard library lies in
the repo under `bibliothek/` and is embedded in the app at build time; a folder `@std` in the
project folder does not count. In the app a file under `@std/` opens read-only; "Take as copy"
places it (with what it imports relatively) under `bibliothek/` in the project folder and
switches the `import` lines of the project to the copy. Every file of the standard library must
hold the contract in `kern/tests/bibliothek_vertrag.rs`: readable without errors and hints,
every saved question computes, components and their quantities with unit and description in
`de` and `en`, a symbol names all ports. If a file needs a component, which the file being read
fetches under an alias, itself under its own name (as part of another of its components), and
the file being read has an own component of that name, that is the error "component stands in
two files".

### Own libraries

A project binds own libraries through the file `wirknetz.toml` at the root of the project
folder; it is optional. There are no global search paths: which libraries a project uses is
stated in the project itself.

```toml
# Libraries of this project. Files address them as @name/….
[libraries]
hydraulik = { path = "../hydraulik" }
werkstatt = { path = "C:/Users/quentin/wirknetz/werkstatt" }
```

A library is a folder of `.wn` files (also in subfolders, without hidden ones). Files of the
project write `import "@hydraulik/ventile.wn": Throttle`. The name is an identifier of letters,
digits and `_`; `std` is reserved. `path` is relative to the folder of `wirknetz.toml` or
absolute, `/` and `\` both separate. Only `path` is known; `git` and `rev` are intended for
later and until then a message. An error in the file (syntax, name, missing folder, unknown key)
is a message with line and column and prevents nothing: the valid entries apply.

Files of an own library are read-only in the project like `@std/`; to change them, open the
library as a project of its own or "Take as copy". If a file of the library changes on disk,
the app reads anew. If the folder of a library lies inside the project folder, its files count
only under `@name/…`. A library may import `@std/` and itself relatively; another named library
only if the project names it as well. If an `import` line names a library that the project does
not know, the message says how to enter it, and the correction offers the same file in a known
library.

### Connector kinds with flow

A physical port is often several quantities (displacement and force, voltage and current, seven
material properties). A **connector kind** bundles them; it stands at the top level of a file
and can be imported like a component:

```text
connector Flange
    quantity s [mm] -1000..1000 "Displacement"
    flow     F [N]              "Force into the component"
end

component Spring
    port a: Flange "left end"
    port b: Flange "right end"
    quantity c [N/mm] "Spring stiffness"
    block Balance: a.F + b.F = 0
    block Hooke:   b.F = c*(b.s - a.s)
end

part f1: Spring
part f2: Spring (a = f1.b)
part f3: Spring (a = f1.b, b = f2.b)    # f3 in parallel to f2
```

- In a kind only `quantity` and `flow` stand. `flow` always has a sign: without a range `..`
  applies, a positive range is an error. A kind without `flow` is a pure bundle (such as a
  material): one line in the picture, all members set equal.
- `port a: Flange` creates the members `a.s` and `a.F` in the component. From outside they are
  called `f1.a.s`; they count as part of the port and may stand in blocks and hand-overs. A
  variant table may have them as columns (`variants Grade: m.E, m.Re`).
- `(a = f1.b)` connects two ports of the same kind, otherwise it is an error that names both
  kinds. Binding individual members still works (`a.s = x`). A port of the surrounding
  component may be bound inside (`part inner: Spring (a = a)`).
- All ports connected in this way form a **node**: the `quantity` members are the same
  quantity, for each `flow` member "sum zero" holds. A port of the surrounding component counts
  with the opposite sign, its flow is passed on outwards. The core creates the sums as inner
  blocks; in the picture they do not appear individually.
- A port without a connection gets **no** equation: its flow is an ordinary quantity of the
  question (`known f2.b.F = 100[N]` is then the load). The build hints call it "open" and offer
  to set the flow to zero; this writes an ordinary block behind the line of the part:
  `block f2_b_free: f2.b.F = 0`.
- Members may run over a **shared domain** (`quantity s(Time) [mm]`, `flow F(Time) [N]`, see
  "Shared domains"). Then `a.s` and `a.F` are fields over the same time in every part, and the
  node sums hold for all places. In blocks the paths stand like any field: `m*der(a.s, 2) = a.F`,
  `a.s(0) = s_0`, `der(a.s)(0) = v_0`, outside `max(k.b.s)`. A member over an own domain is not
  possible.

### Symbol of a component

How a part looks in the picture is stated as metadata in the component: the shapes as a list
`symbol: [ … ]` in a block `{ … }` before `end`, the position of a port as `pin: x, y` on its
`port` line. A section `symbol … end` no longer exists. The coordinates are integers from −100
to 100, `y` points downwards. `{name}` inserts the name of the part, `{component}` that of the
component, `{x}` the value of the quantity `x`.

```text
component Pipe
    port Q   [m^3/s]  "Flow"           {pin: -60, 0}
    port dp  [Pa]     "Pressure drop"  {pin: 60, 0}
    {
        symbol: [
            rect(-60, -10, 60, 10)
            text(0, -30, 14, "{name}")
        ]
    }
end
```

Shapes are `rect(x0, y0, x1, y1)`, `ellipse(x, y, rx, ry)`, `line(x, y, …)`,
`polygon(x, y, …)` and `text(x, y, height, "text")`; `rect`, `ellipse` and `polygon` optionally
with `filled` as the last argument. A list with more than one shape stands set apart, one shape
per line. A `pin` on a line other than a `port` line of a component gives a hint.

## Place and metadata

At the end of the head line of an element that is a node in the picture (`quantity`, `port`,
`block`, `part`, `domain`, `variants`, `cases`, `steps`, `curve` and tools such as `sketch`),
the place, the metadata and a comment stand in this order, each optional:

```text
<element> <description>  @ x, y  {key: value; key: value}  # comment
```

```text
quantity F   [N]                 "Load"          @ 40, 480
quantity A   [mm^2] = pi*d^2/4   "Cross-section" @ 200, 400
block Stress: sig = F/A                          @ 200, 480
block Check: sig <= sig_zul                                        # no place: automatic
part s1: Stage (T_in = T_motor)                  @ 400, 300 {rotate: 90}
```

**`@ x, y`** is the centre of the node in the picture of its Ebene: two integers on the grid of
10 (also negative), `y` downwards. Whitespace around `@` and after the comma is free. Without
`@` the app lays out the node itself.

**`{…}`** carries further properties as `key: value`, short in the line separated by `;`, long
set apart with one pair per line (the block may span several lines):

```text
part R1: Resistor (p = U1.p, n = C1.a)  @ 300, 120 {
    rotate: 90
    mirror: yes
    label: below        # example for later
}
```

A value is one of three:

- numbers, words and texts in `"…"`, separated by commas (`pin: -100, 0`, `label: below`);
- a block `{ … }` of pairs;
- a list `[ … ]` of objects `name(arguments)`, optionally with a block behind
  (`rect(-50, -15, 50, 15)`, `text(0, -35, 16, "{name}") {color: red}`). Inline a comma
  separates the entries, set apart the end of the line.

Every key stands once in a block. `@`, `{` and `[` inside `"…"` do not count; the attachment
begins at the first `@` or `{` outside quotation marks and so disturbs neither formula nor
description.

Known are `rotate` (clockwise rotation: 0, 90, 180, 270) and `mirror` (`yes` or `no`, left and
right swapped before the rotation). Another key stays and only gives a hint. A broken value of
a known key, a duplicate key, an `@` without two integers, a place outside the grid and an
unclosed bracket each give a hint at that place with a correction (remove, round to the grid,
close the bracket); the element still applies. An attachment on a line that is not a node
(`point`, `import`, lines in `question`) is an error; the correction removes it. A bracket that
stays open before a blank line or the end of the file ends there.

`component`, `connector` and the file carry their metadata as a block of their own in their
interior, a line beginning with `{` (at most one):

```text
component Resistor
    quantity R [Ohm] 0.. "Resistance"

    {
        symbol: [rect(-50, -15, 50, 15)]
    }
end
```

**The formatter** (on save) keeps attachments readable: within a group of lines standing one
under another, the attachments begin in a common column, two spaces behind the longest line
(lines that would exceed 100 characters as a result stay out of the column). An attachment up to
40 characters stays in the line, a longer one is set apart: one pair per line, indented, `}`
alone. The order is `rotate`, `mirror`, `pin`, then the rest. Defaults (`rotate: 0`,
`mirror: no`) and an empty block disappear. The block of `component`, `connector` or the file
moves to the end before `end` (the file: to the end), with a blank line before it. An
attachment that the formatter cannot rewrite losslessly (duplicate key, open bracket, broken
place) stays character for character.

**Changing by command** (`Quelltext`): `setze_bildplatz` and `entferne_bildplatz` change
exactly the line of the element, `setze_bildplaetze` several in one go or not at all,
`setze_schluessel` and `entferne_schluessel` one key, `entferne_bildplaetze` all places,
rotations and mirrorings of an Ebene. An unreadable attachment is not touched
(`Aenderungsfehler::AnhangUnlesbar`). Renaming and removing an element take the attachment
along; names inside the attachment are not renamed. `Metadaten::anhangsstellen` names line,
column and last line of every attachment for greying and folding. Completion offers the keys
after `{` and the values after `rotate:` or `mirror:`.

**Metadata never change a computation.** The core reads them, passes them on
(`Gelesen::metadaten`) and checks only their form.

## Layout in the picture

Without `@` the app lays out the picture itself from the relations of the elements: the same
text gives the same picture. There is no section for an own layout; an old `layout` section is
a read error and is removed by hand. A node with `@` stands at that place (see "Place and
metadata").

How pinned and automatic nodes coexist (`dienst/src/anordnung/fest.rs`):

1. The ordering runs over **all** nodes as without `@`; pinned ones keep their place in the
   column in the process. A node that receives its automatic place as `@` moves nothing; if
   you drag one away, every other stays.
2. `rotate` and `mirror` apply to every node (the app reports them at the node). For a part
   with a symbol, the layout in the circuit diagram chooses itself only for parts without an
   entry; the places of the symbol lie after the rotation.
3. A node with `@` sits with its centre exactly there, also with negative numbers.
4. An automatic node that would now lie under another moves to the next free grid place.
5. A line whose end has moved against the free layout is routed freely at right angles on the
   grid (10 units) (`dienst/src/anordnung/frei.rs`): not through boxes, few bends, shared
   trunks per net with junctions. If the search finds no way within its frame, the line runs
   with one bend in the middle.
6. For quantity and block, the sides where the lines attach move with `rotate` and `mirror`
   (text stays upright).

The app writes these entries through commands (`dienst/src/befehl/platz.rs`), each with an undo
in the text: `PlatzSetzen` (rounds to the grid of 10, several elements in one go),
`Drehen`/`Spiegeln` (starting from the position shown in the picture), `PlatzFreigeben` (takes
back `@`, `rotate`, `mirror`) and `PlatzFesthalten` (writes the places currently shown) for a
selection or the whole Ebene. `TeilAnlegen` optionally takes a place along.

A tool such as a sketch is one node in the picture, connected with the quantities that its
constraints name and the blocks that use its results (`area(Profile)`) or coordinates
(`Profile.C.y`). Its inner quantities and blocks do not appear individually.

## Saved questions

A model brings its questions along. Every line in the section `question … end` begins with a
question word. All words may stand several times, the order is free.

```text
question Design "Size the beam for a given rope force"
    known  S = 50e3[N], L = 0.2[m], c = 0.01[m], Material = S235
    find   b, h
    checks Stress_check, Minimum_width
    start  Reference
end
```

| Word | Meaning |
| --- | --- |
| `known` | quantities with a value that stand fixed, and chosen rows of variant tables (`Material = S235`) |
| `fixed` | known quantities that stay fixed in this question: no slider, not in the influence: `fixed g, rho` |
| `uncertain` | known quantity that scatters within a span (material property, friction coefficient); the answer shows the band: `uncertain E = 200e9..215e9[Pa], mu = 0.1..0.2` |
| `find` | quantities the answer is to deliver |
| `range` | known quantity that runs through a span instead of a value: `range Q = 1000..5000[kg/h]`; or discrete axes whose combinations are all computed (see below) |
| `checks` | inequalities (or whole multi-line blocks) whose utilisation the answer shows |
| `start` | point with start values |
| `block`, `cases`, `steps`, `curve` | additional blocks that apply only in this question; quantities are created by the model |
| `goal` | for the search for the best: `goal m min` or `goal P max` |
| `optimize` | quantities the search may change, optionally with a search range: `optimize b 0.03..0.1[m], h`; plus discrete axes that the search enumerates (see below) |
| `designcase` | further design case with deviating values: `designcase heavy: S = 80e3[N]` |

An error in a question never makes the model unreadable. Only the question drops out.

### Discrete axes: variant tables and integers

Under `range` and `optimize`, variant tables and quantities with a value set
(`integer`, `from …`) may also stand. Each is a discrete axis:

```text
range    Shape, Material = S235, S355      # all rows; only these rows
range    n_R = 2..6                        # the integers of the span
optimize Material, Gearset = "DRS 250", "DRS 315", n_R = 2..8, h 0.8..1.5[m]
```

- A table without `=` runs over all rows in table order, with `= row, row` over those. Members
  behind a subset without `=` and without `..` are further rows; an axis after a subset
  therefore begins with `=` or on a new line. If the name of a table or quantity stands there
  (`range Material = S235, S355, Shape`), the hint says so, and a click puts `Shape` on a line
  of its own, `range Shape`.
- A quantity with a value set runs over its values in the span, without a span over all.
- Only free tables are axes. A table that is a column of another follows from its row; under
  `range` or `optimize` the hint names the outer table.
- An axis stands under at most one of the words `known`, `range`, `optimize`.
- `range` computes every combination; the last axis runs fastest. At most 20,000 combinations.
  A continuous quantity under `range` together with discrete axes is not yet supported.
- `optimize` enumerates up to 2,000 combinations and in each searches for the best over the
  continuous optimised quantities, all design cases as usual. The answer is a ranking: the
  feasible by the goal, then the infeasible by their largest violation, then those without a
  solution with the reason; on a tie, the table order. Without `goal` (allowed only with
  discrete axes) the first combination whose checks all hold applies: "the next larger bearing
  that holds".
- If something is missing for a combination (a row needs a quantity the question does not
  know), it stands in the answer with that reason; the others compute.

## Tools and sketches

Some blocks are edited by the interface in a tool of their own instead of as a formula. In the
text each is a section of the same form: `<word> Name [unit] "description" … end`. For all of
them: numbers that merely give the drawn position are not constraints. References to
quantities of the model are formulas with unit checking. Results stand as a function `f(Name)`
in formulas, inner quantities as `Name.part.quantity`. A tool may stand in a component.

The first tool is the plane sketch:

```text
sketch Profile [mm] "Angle"
    point A 0, 0
    point B 60, 0
    point M 30, 20
    point R 40, 20
    line A B
    arc M R B
    construction circle M R
end
```

| Line | Meaning |
| --- | --- |
| `point P x, y` | point with its drawn position (`x` to the right, `y` upwards); the coordinates are called `Profile.P.x`, `Profile.P.y` |
| `line P Q` | segment |
| `arc M P Q` | circular arc about `M` from `P` to `Q` counter-clockwise |
| `circle M P` | circle about `M` through `P` |
| `construction …` | auxiliary element, does not count towards the area |

Constraints fix the sketch. To the right of `=` stands a formula over quantities of the model
or a number with a unit (`distance A B = b`, `radius M R = 5[mm]`). A reference to an element
is its points: two for a line (`A B`) or a circle (`M R`), three for an arc (`M P Q`). Several
references are separated by a comma.

| Line | Meaning |
| --- | --- |
| `fix P = x, y` | point fixed |
| `coincident P Q` | points coincide |
| `on P, A B` / `on P, M R` | point on the line / on the circle |
| `horizontal A B`, `vertical A B` | horizontal / vertical |
| `parallel A B, C D`, `perpendicular A B, C D` | parallel / perpendicular |
| `tangent A B, M R` / `tangent M R, N S` | line touches circle / circles touch each other (externally or internally as drawn) |
| `equal A B, C D` / `equal M R, N S` | equal length / equal radius |
| `symmetric P Q, A B` | `P` and `Q` mirror images about the line `A B` |
| `midpoint P, A B` | `P` lies at the middle of the segment `A B` |
| `distance P Q = e` | distance of two points |
| `distance P, A B = e` | distance point to line (on the side as drawn) |
| `distance A B, C D = e` | `C D` parallel to `A B` at distance `e` |
| `distance_x P Q = e`, `distance_y P Q = e` | `Q.x - P.x = e` / `Q.y - P.y = e` |
| `angle A B, C D = a` | angle from `A B` to `C D` counter-clockwise |
| `radius M R = r`, `diameter M R = d` | radius / diameter of a circle or arc |

What the constraints leave free of the position of the whole sketch stays as drawn: without
`fix` the first point is fixed, without a constraint on direction (`horizontal`, `vertical`,
`distance_x`, `distance_y` or two `fix`) the direction of the first segment. Likewise the angle
of an edge point stays as drawn if it only carries its circle (`circle M R` with at most
`radius`, `diameter`, `equal` or `tangent` over the circle). The solver starts at the drawn
position and stays on the branch closest to it; if it finds no solution, the message names the
constraints that remain violated. If constraints are missing, a hint names the points that are
still free; a constraint that already follows from earlier ones or contradicts them gets a
hint at its line.

What closed contours enclose is area; a contour inside another is a hole (even/odd).
Auxiliary elements (`construction`) do not count. An open chain is a hint and does not count
towards the area, as when drawing; without a closed contour the sketch has no results, and
`area(Profile)` is then an error at the formula. A point with more than two edges and crossing
contours are errors. The section values are exact (boundary integrals over segments and arcs)
and stand as functions in formulas, in the unit of the sketch to the matching power:

| Function | Meaning |
| --- | --- |
| `area(S)`, `perimeter(S)` | area, perimeter of all contours |
| `centroid_x(S)`, `centroid_y(S)` | centroid |
| `inertia_x(S)`, `inertia_y(S)`, `inertia_xy(S)` | second moments of area about the centroid (`inertia_x` = ∫y² dA) |
| `inertia_1(S)`, `inertia_2(S)` | principal moments of inertia |
| `section_modulus_x(S)`, `section_modulus_y(S)` | section moduli to the outermost fibre |
| `distance(S.A, S.B)` | distance of two points |

Centroid and second moments of area take a point of the sketch as a second argument and then
apply about it instead of about the centroid: `inertia_x(S, A)` is the second moment of area
about the horizontal axis through `A` (Steiner), `centroid_x(S, A)` the distance of the
centroid from `A` in x, `inertia_1(S, A)`, `inertia_2(S, A)` the principal moments about `A`.
The point may also be written `S.A`. Section moduli, area and perimeter take no point.

Point coordinates are called `S.A.x`, `S.A.y`. The direction of the question is free: given
`inertia_x`, for instance, the wall thickness can be sought (`modelle/rechteckrohr.wn`).

### Two units: drawn graphs

`sketch Load [m, N/m] "line load"` gives each axis its own unit: the first for `x`, the second for
`y`; each may be of any dimension (`[s, m/s]` for a travel profile over time). With one unit
both axes keep the length unit as before. Point coordinates `S.P.x`, `S.P.y` carry the unit of
their axis, `fix P = 2[m], 3[N/m]` and `distance_x`/`distance_y` take values of that axis.

What mixes both axes cannot be added up in two units and is a read error in words, with a
correction where one exists: `distance` (use `distance_x` / `distance_y`), `angle`, `radius`,
`diameter`, `tangent`, `perpendicular` (use `horizontal` / `vertical`), arcs and circles, and
`equal` or `symmetric` on lines that are not parallel to an axis (`equal` only for pieces of the
same axis). `fix`, `coincident`, `on`, `midpoint`, `horizontal`, `vertical`, `distance_x`,
`distance_y` and `parallel` work. Of the section values only `area(S)` (unit product: area under
a load curve is the total load), `centroid_x(S)` and `centroid_y(S)` exist; `perimeter` and the
second moments are errors at the formula, and so are `revolve_*` and `ray`. A sketch with only
an open chain has them too, with one unit as well: the area lies between the chain and the `x` axis, positive above it
(independent of the direction in which the chain is drawn).

`top(S, x)` and `bottom(S, x)` give the unit of `y`, and the place counts in the unit of `x`
(a place with another dimension gets a message with the right unit); `cut_x(S, y)` is the other
way round; `min_x`/`max_x` have the unit of `x`, `min_y`/`max_y` that of `y`.
`area(S) = integral(top(S, x))` for a drawn graph. Without a closed contour the area between an open chain and the `x` axis is also available in a sketch with one unit.

### Sampling a sketch

A sketch can also be sampled at one place or measured as a whole, with the same notation as
`w(x)` and `w(L)`: the result follows from the place. Axes as in the sketch (`x` to the right,
`y` upwards); the place is counted in the unit of the sketch and converts like every length.

| Function | Meaning | Unit |
| --- | --- | --- |
| `top(S, x)`, `bottom(S, x)` | uppermost / lowest edge of the area at the place `x` | length |
| `cut_y(S, x)` | length of the vertical cut through the area at `x` (holes do not count) | length |
| `cut_x(S, y)` | the same horizontally at `y` | length |
| `min_x(S)`, `max_x(S)`, `min_y(S)`, `max_y(S)` | extent of the contours | length |
| `revolve_area(S, x)` | area of the body of revolution about the `x` axis, cut at `x` | length² |
| `revolve_inertia(S, x)`, `revolve_polar(S, x)` | axial / polar second moment of that cut | length⁴ |
| `revolve_volume(S)` | volume of the whole body of revolution | length³ |
| `ray(S, P, phi)` | distance from the sketch point `P` to the outermost contour at the angle `phi` | length |
| `length(S.Weg)` | length of the path `Weg` of the sketch | length |
| `x_at(S.Weg, s)`, `y_at(S.Weg, s)` | position at the arc length `s` | length |
| `angle_at(S.Weg, s)` | direction of the tangent at `s` (counter-clockwise from the `x` axis, continued, never folded to ±π) | 1 |
| `curvature_at(S.Weg, s)` | curvature at `s`: 0 on lines, ±1/r on arcs, left positive | 1/length |

- **Reference point.** A sketch point as last argument counts the place from that point:
  `top(S, z, A)` reads at `S.A.x + z`. Without a point the place counts from the origin of the
  sketch.
- **Axis of revolution** is the `x` axis of the sketch. As in CAD only the half contour above
  the axis is drawn; a bore is a contour that does not touch the axis. A contour that crosses
  the axis is an error at the formula; whoever draws the whole longitudinal section takes
  `cut_y`.
- **Open chains as drawn graphs.** `top(S, x)` and `bottom(S, x)` also sample open chains of
  lines and arcs (no `construction`): the uppermost / lowest edge of all elements at the place,
  so a chain drawn from left to right is a function graph (load trapezoid, height profile,
  characteristic curve). A sketch with only one open chain gives the same value for both. Its
  ends and corners divide the axis like contour corners; vertical pieces are jumps (same rule
  as a shoulder). `cut_*` and `revolve_*` stay with the area. `min_x`/`max_x`/`min_y`/`max_y`
  measure the open chains when the sketch has no closed contour. An open chain that a formula
  samples with `top`/`bottom` no longer gets the "contour open" hint.
- **Outside** the extent `cut_*` and `revolve_*` are zero; `top` and `bottom` have no value
  there (the solver says no case applies), and likewise where a gap lies between two contours.
- **At a shoulder** (vertical edge) the value jumps: as a number at exactly that place the
  value to the right of it holds, at the right end the value to the left.
- The corners of the contours (and the vertices of arcs) divide the axis into pieces with one
  formula each. The corners move with the dimensions; the order of the drawing stays valid. Two
  corners that swap places are not handled: the drawn order holds.
- Sought dimensions of the sketch are ordinary quantities: `range`, `optimize`, `uncertain`
  and influences work without a special path.
- **A domain as the place gives a field.** With a domain quantity as place (`top(S, z)`,
  `revolve_inertia(S, z)`) the result is a field over that domain, piecewise by the corners of
  the contour (the corners are mesh points; arcs with a vertical tangent get denser points
  towards that end). It is used like any field: `der(phi) = -M/(E*I)` with
  `block I = revolve_inertia(Welle, z)`. The short form `quantity d(z) = 2*top(Welle, z)`
  works too.
- **Sketch place.** With a sketch place (`sketch Profil` in a variant table) as the first
  argument, the function is read per row like `area(Profil)`, with a number or a domain
  quantity as the place (`I(z) = revolve_inertia(Profil, z)` is a field per row). A question
  that fixes the row (`known Form = Kreis`) needs only the dimensions of that row's sketch;
  `range Form` solves every row.
- **Points on the same station.** Two corners that lie on the same station in the drawing
  (the two ends of a shoulder) count as one section boundary. If a dimension pulls them apart
  after solving, the answer carries a hint naming both points: the section between them is
  missing. Pin them with `vertical B C` (`horizontal B C` for `cut_x`) and the hint is gone.
- **Polar: `ray(S, P, phi)`.** The distance from `P` to the contour in the direction `phi`
  (counter-clockwise from the `x` axis of the sketch, in `[rad]` or `[deg]`; a unit that is
  not an angle gets its own message). The ray hits the outermost contour: the value is the
  largest distance at which it leaves the material; holes and inner contours do not count.
  `P` (also `S.P`) must lie in the area or in a hole that the contour encloses; if the ray
  hits nothing the core says so in words. With a number `phi` counts modulo 2π. The directions
  of the corners seen from `P` (and the tangents to circles and arcs) divide the full angle into
  sections with one formula each (line: intersection of ray and line; circle: quadratic
  equation, branch as drawn); they move with the dimensions like the corners above.
  `phi` is a number or a domain alone (`domain phi [rad] 0..2*pi`), then the result is a field
  over it, e.g. the lift of a cam follower from the drawn contour; the domain must lie within
  `-2*pi..6*pi`. Its derivative (`der(s)`, `der(s, 2)`) works like for any field given by a
  formula, e.g. for the velocity and acceleration of the follower over the angle.
- **Along a path: `path Weg A B C D`.** A named path through the points in this order; between
  two neighbours there must be exactly one element (line or arc, also `construction`), which
  the path runs through in the direction of the points (an arc against its drawn direction
  has negative curvature). If a pair has several elements the core says so and names them;
  `B (M) C` then picks the arc around `M`. The path is a name of the sketch: `S.Weg` is the
  first argument of `length`, `x_at`, `y_at`, `angle_at` and `curvature_at`. The place `s`
  counts the arc length from the first point in the unit of the sketch; a number gives a
  number, a domain alone gives a field over it (a place outside `0..length(S.Weg)` is an error
  in words). The path points are the section boundaries and mesh points of the field. The
  angle starts with the drawn direction of the first piece and is continued steadily
  (corners add the angle between the two directions), so `integral(cos(angle_at(S.Weg, s)))`
  over the whole length is the difference of the `x` positions of the ends. Sketches with two
  units have no paths of this kind (arcs and lengths mix the axes).
  In the app the tool ↝ (G) of the sketcher draws a path by clicking existing points one after
  another (double-click or Esc finishes); the path is shown with an arrow, its name and marks of
  the arc length, can be selected, renamed (formulas that name it need adjusting by hand) and
  deleted. "Take a profile from the sketch" has the direction *along a path* (height, position,
  direction, curvature over the arc length), and in a profile over the arc length the strip shows
  the undistorted sketch with a mark on the path at the crosshair. A chain of lines and arcs that
  a path runs from end to end gets no "contour open" hint. Example:
  [`modelle/rohrleitung.wn`](../modelle/rohrleitung.wn), the pressure along a pipe with a height
  profile (friction and `-rho*g*der(h)` with `h = y_at(Leitung.Weg, s)`).
- **Order of the corners.** The sections of a sketch hold only while its corners stay in the
  drawn order along the run axis. If a dimension moves one corner past the next, the
  calculation fails with a message naming both points (`range` and `optimize` treat it like
  any failed calculation).
- A complete example is [`modelle/welle.wn`](../modelle/welle.wn): stepped shaft on two
  bearings with a point load; the deflection, the bearing slope, a sought shoulder radius and
  a `range` over a length of the sketch.
- A second example, [`modelle/wellennachweis.wn`](../modelle/wellennachweis.wn): shaft proof at a
  shoulder (DIN 743 fatigue and yield safety); the diameters before and after the shoulder come
  from the sketch with `top(Welle, l1 - 1[mm])`.

## Measurement data

For fitting to measurements, a data series takes columns and rows. A cell may carry its own
uncertainty.

```text
data Test: F, s
uncertainty Test: 5, -
row Test: 100, 0.002
row Test: 200, 0.0041±0.0002
```

## Examples

The folder [`modelle/`](../modelle) contains example models, sorted from simple to demanding
(see [`modelle/README.md`](../modelle/README.md)). Smaller models for individual forms are in
[`pruefung/modelle/`](../pruefung/modelle).

The complete and binding description is in the comments of the core, above all in
`kern/src/lesen.rs` (quantities, blocks, tables, components), `kern/src/frage.rs` (questions)
and `kern/src/symbol.rs` (symbols).

## German keywords (until December 2026)

Until December 2026 the keywords were German. They are no longer read;
`werkzeuge/auf_englisch.py` converts old files according to this table and leaves names,
descriptions, comments and text in quotation marks unchanged.

| German | English | German | English |
| --- | --- | --- | --- |
| `groesse` | `quantity` | `frage` | `question` |
| `anschluss` | `port` | `bekannt` | `known` |
| `auswahl` | `variants` | `gesucht` | `find` |
| `katalog` | `variants` | `bereich` | `range` |
| `faelle` | `cases` | `nachweise` | `checks` |
| `wenn` / `sonst` | `if` / `else` | `wahl` | `known` |
| `stufen` | `steps` | `ziel` | `goal` |
| `bis` / `je` | `upto` / `per` | `kleinstes` / `groesstes` | `min` / `max` |
| `kennlinie` | `curve` | `optimiere` | `optimize` |
| `ueber` | `over` | `lastfall` | `designcase` |
| `baustein` | `component` | `bild` | (dropped) |
| `teil` | `part` | `rechteck` | `rect` |
| `nutze` | `import` | `linie` | `line` |
| `ende` | `end` | `vieleck` | `polygon` |
| `punkt` | `point` | `gefuellt` | `filled` |
| `daten` | `data` | `{baustein}` | `{component}` |
| `unschaerfe` | `uncertainty` | `abhaengig` | `depends` |
| `zeile` | `row` | `waage` | `balance` |
| `staerke` | `scaling` | `ist` / `und` / `oder` | `is` / `and` / `or` |
| `ganz` | `integer` | `aus` | `from` |

`block`, `symbol`, `start`, `ellipse` and `text` stay as they are.
