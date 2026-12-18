# Using the app

After starting (see [README](../README.md#installing)), wirknetz opens the last opened project
folder or shows the start page: "Open project" and the recently opened folders. A project is a
folder of `.wn` files. The header bar at the top shows the project, the open file (a click or
**Ctrl+O** chooses another or creates a new one; right-click on a file or **F2** renames it, a
path with `/` moves it into a folder, every `import` line in the project follows, **Ctrl+Z**
undoes it) and the German/English switch. Every file opens in the **workbench**. It has two
modes, **Build** and **Questions**, and four panes: a column on the left, the model in the
middle, a tall column on the right and a wide row at the bottom. Every pane can be collapsed,
and the widths can be dragged.

What the view shows (mode, Ebene, question, chosen tab) is remembered by the window per file
for as long as it is open. The question itself survives a restart if you save it as a
`question` in the file.

**Ctrl+K** opens the search over all quantities, blocks, parts and files. The search is fuzzy
and forgives small typos. In a question it takes the hit directly as sought, known or check.

## Build

![Building in the picture](bilder/02_bauen_ebene.png)

On the left is the **outline** of the file: top level, parts, components, tools (such as
sketches) and saved questions. In the middle are four views of the same file:

- **Ebene** (level): the picture of the model. Quantities are round boxes, blocks are
  rectangular, checks are coloured, parts show the symbol of their component. You build with
  gestures:
  - A double click on the empty surface creates a quantity, `T` a part.
  - Dragging a point at the edge of a box onto another connects the two.
  - Dragging the place of a port on a part onto a quantity hands it over to the part.
    Red dashed places are errors: quantities without `port` that are used from outside
    anyway. "Make … quantities ports" in the properties of the part fixes that.
  - The app lays out the picture itself, except for nodes with `@ x, y` in the text: they
    stand exactly there (centre). Dragging with the left button draws a frame and selects what
    lies inside (with Shift it is added to the selection); dragging with the middle or right
    button pans the view, the wheel zooms. Several selected elements can be combined into one
    component.
  - `Del` removes, **Ctrl+Z** undoes every change.
  - A double click on a part opens its Ebene. The bar above the picture leads back.

![The text of the file](bilder/03_code.png)

- **Code**: the text of the file in an editor with suggestions while typing, underlines on
  errors with a suggested correction, and a **quick reference** of the format to insert from.
  It is saved after a pause in typing, as soon as the text has no error of its own.
- **Points**: a table with the quantities as rows and the points of the model as columns.
  Cells, rows and columns can be edited directly. The quantities of a variant table (its
  columns) do not appear here as rows: a point only chooses the row of the table, and the
  arrow ▸ on the table unfolds the values of that row per point (read-only; a click on it
  opens the table in Variants). Inputs that only some rows need (such as `d` for the circle)
  are grey in points whose row does not need them.
- **Variants**: the variant tables of the Ebene (materials, shapes, standard parts). A row is
  a variant, a cell is a number, a formula (`Rohr.area()`) or the row of another table. **+
  Variant table** creates one, **+ Column** adds a quantity or another table as a column (the
  cells of a table column are selection lists; an existing quantity moves into the head of the
  table with its unit, range and description, because the head explains the columns), **from
  clipboard …** pastes a block from Excel, with row names in the first column. A double click
  on the unit in a column head converts the column (the unit in the head is that of the
  quantity); rows are reordered by dragging the name. The column "needs" names, per row, the
  quantities that only this variant requires. In the picture of the Ebene every table appears
  as one node showing the row of the working point; a double click on it opens the tab.
  Several selected quantities become a new table through **Make parameter set** (context menu
  or properties): their values in the point form the first row, and the point chooses it.

The **Library** tab on the left shows all components to insert (drag them into the picture or
double-click): first the bundled **standard library** (`@std`), then each own library of the
project with a lock and its name, below them the files of the project. **Add library …**
chooses a folder with `.wn` files, suggests its name and enters it in `wirknetz.toml` (see
"Own libraries" in the text format). The `⋯` menu of an own library removes it from the
project (the files stay) or opens its folder as a project to edit it. Files of a library open
read-only; "Take as copy" brings a file into the project. Errors in `wirknetz.toml` and
libraries that are imported but not entered are listed in the tab below the groups; if a
folder of that name lies next to the project, a button enters it.

A **sketch** (section `sketch`) opens with a double click in its own tool: draw points, lines,
arcs and circles, set constraints, bind dimensions to quantities. Its results (area, second
moments of area …) are quantities like any other in the model.

**Places in the picture.** A node can be dragged with the left button (grid 10, the selected
ones together, an outline shows the target). On release its place is written as `@ x, y` in
its line (only this line changes); Ctrl+Z undoes it. Arrow keys move the selection by one grid
step. Dragging on empty ground draws a frame as before, the middle or right button pans the
view. In read-only files (`@std/…`) nothing can be dragged. A component dragged from the
library into the picture gets its place at the drop position. **Ctrl+R** (or the menu
"Rotate") rotates the selected nodes by 90° clockwise (`rotate`), "Mirror" writes `mirror`.
The right-click menu on a node also has "Pin place" and "Release place"; a pinned, selected
node shows a pin at its corner, and a click on it releases it. On empty ground there are "Pin
all" and "Auto-arrange". The button **Auto-arrange** (key `A`) hands places and rotations back
to the automatic layout: with a selection those of the selected nodes, without one those of
the whole Ebene; it is pale when nothing is pinned.
In the **code view**, place (`@ x, y`) and metadata (`{…}`) stand greyed at the end of the
line; "Collapse metadata" shows them as `@…` and `{…}` and remembers the choice for the
session. Inside `{…}`, completion after `{`, `;` and `:` offers the keys and values (`rotate`,
`mirror`, …).

**Several equations in one block.** A block with several lines (`block Balken:` with nothing
after the colon, the equations indented below) is one node in the picture with a line per
equation; it becomes as wide as its longest line (up to about 320 pixels). The triangle in the
head collapses the lines ("3 equations", with one "1 equation"). A click on a line selects it;
over a line a hint shows the full formula and the description of each quantity. With two or
more selected blocks, the right-click menu offers **Combine** (the name is then ready for
typing on the right), on the head **Split** (every line becomes a block again), on a line
**Extract line** and **Delete line**. **Del** deletes the selected line, on a selected head
the whole block. Everything is one step for Ctrl+Z and restores the text character for
character. In **Properties** is the list of lines (name, formula, messages per line, ▲ ▼ to
reorder, ✕ to remove) with **+ Line**; even a single-line block gets "+ Line" there. In the
question the inequalities of a group are listed under it in a collapsible form, a click on "✓
all" takes all as checks, and in the picture every line shows its utilisation. Ebene → Code
jumps to the chosen line, otherwise to the head; Code → Ebene selects the line under the
caret.

On the right, **Properties** shows the chosen element: name, unit, kind, range, formula.
Without a selection it shows a balance of the Ebene (how many quantities, equations and
checks, how many values must be given). At the bottom the **Messages** list errors and hints
from building, each with a jump to the place.

Everything the interface changes ends up as text in the `.wn` file. Conversely the workbench
takes up changes to the file from outside immediately.

## Questions

![A question with answer](bilder/01_frage_mit_bild.png)

A question says which quantities are **known** (with a value) and which are **sought**, and
which **checks** the answer should verify. You pose it:

- in the **Question** column on the left: search a quantity, choose a role, enter a value; for
  parts also for all quantities of a part at once,
- or by clicking a quantity in the picture below the answer,
- or through **Ctrl+K**,
- or from the suggestions, if the model ships saved questions.

Under every known value is a **slider**. With it you move the working point continuously and
see the answer follow immediately. "Save question" writes the question as a `question` section
into the file, "save as point" stores the state as a point.

If something is missing from the question or it is over-determined, wirknetz says what is
missing or surplus, and suggests which quantity you could still make known.

### The answer

At the top are the sought values and the **checks** with their utilisation, below them the
picture of the Ebene with the roles and values of the question. On the right under **Tools**
there are four tabs (five with a variant table):

| Tab | Content |
| --- | --- |
| **Influence** | Matrix of local exponents: by how many percent does each sought quantity change when an input rises by 1 %? This is the core of the intuition: what is large drives the result. |
| **Reach** | How far each input can move until a check tips over. |
| **Derivation** | How the number comes about, block by block with the values substituted and the power law at the working point. |
| **Computation** | What was computed: excerpt of the model, start values, chosen cases, hints. |
| **Variants** | Only with a variant table: pinned rows side by side and bars per axis (see below). |

**Best** is not a separate view but part of the question: a quantity gets the role
**optimise** in the list (with "search from … to …" in the row; empty means the range in the
model), at the top of the column is the **Goal** row (a sought quantity, smallest or largest;
also right-click on a sought quantity, "as goal"), and the **design cases** unfold below it.
"Find best" above the answer suggests a working point at which all checks hold in all cases.
The result is **one table**, even without a discrete axis: then with exactly one row, the
suggestion (columns: optimised quantities, goal, checks with utilisation). "Take as working
point" or a click on the row sets the values into the question; what limits the suggestion and
which method ran is shown below under "What it depends on". Above the answer the search bar
says what is missing ("Goal", "at least one optimised quantity", "search range for …"). The
explanatory text is a tooltip on the role.

![Best](bilder/05_bestes.png)

At the bottom the **Curve** shows all sought quantities over one input, with the limits of the
checks. The crosshair names the values, a click sets the input there. If the model has curves
over a position or over time (`domain`, `field`), the answer shows the sought ones as curves,
with a band when inputs are uncertain or lie over a range. A click on "+ …" above the picture
adds further curves to the question as sought.

![Curves over x](bilder/07_verlauf_ueber_x.png)

### Scatter and ranges

![Range and scatter](bilder/06_bereich_und_streuung.png)

If a quantity in the model is `uncertain`, the answer shows for every value how far it
scatters, and in "Influence" which input contributes how much to the scatter. A check is then
either safely fulfilled, fulfilled only at the nominal value, or not fulfilled at all.

A known quantity can get a **range** instead of a value (role "over range"). wirknetz then
looks for the worst place of every check in the whole range. "go there" sets the working point
to that place.

### Variant tables and integers

On the left under **Variants** every table has a card. With the role **known** you choose a
row and see its values (formula cells with their computed value); a table that is a column of
another is determined by the latter's row and read-only. A table that influences nothing
sought is collapsed.

The column quantities of the table have no rows of their own in the question: they stand in
the card, each column in a row with the mark **?** (sought: the answer names the value of the
row). A formula column additionally has the mark **B**: if its value is known, a field stands
in place of the value, and the question computes backwards to what the formula needs.
Quantities that only one row requires appear only with that row ("only for …"). **Vary row**
creates a copy of the row and opens its cells: the deviation has a name and stays comparable.
In the picture of the Ebene the table is one node; its columns have no nodes of their own, and
lines to a column quantity end at the table.

**Scatter and free cells.** If a cell scatters (`7850±3%`), the card shows "7850 kg/m³ ± 3 %"
and the tick **Include scatter**; without the tick the question computes at the nominal value
(`fixed`). The answer then shows the band ("scatters 45.69 kg to 48.51 kg"), in Influence the
scattering column quantity appears as a row "Material: density rho" with its share, and a
check that only holds at the nominal value carries a ≈. If the chosen row leaves a quantity
free (`-`, `400..900`), it appears like any quantity in the list (all roles) and the card
calls the cell "free (400..900)". In the **Points** tab such a column quantity stands directly
under its table: in points whose row sets it, the cell is hatched and read-only ("Material =
Steel sets rho"), in the others it is an input field. For a sketch place, the cell offers "＋
new sketch" and "⧉ copy of the chosen" next to the sketches.

The roles **range** and **optimise** make the table an axis of a **variant table** in the
answer; the ticks below restrict it to some rows. Quantities that take only whole values or
values of a series (`integer`, `from …`) have the same two roles, with "values from … to"
(empty: the range in the model). All axes of a question have the same role:

- **Range**: every combination is computed, the answer shows the result per row.
- **Optimise**: for each combination wirknetz looks for the best (goal, optimised quantities,
  design cases) and orders the list by the goal; without a goal the first row that fulfils all
  checks is sought (★).

![Variant table](bilder/08_variantentabelle.png)

The table stands at the top of the answer, grouped into feasible, infeasible (with the violated
check) and without solution. Rows without solution that lack the same quantity stand under a
sentence such as "Circle needs d (diameter)" with the button "make d known". A click on a
column head sorts, "Columns" hides columns, ⇤/⇥ marks values at the edge of the search range.
A click on a row makes it the working point: picture, values and tools then show this
variant. ○ pins a row at the top; the tools tab **Variants** compares the pinned ones side by
side ("+ Point" stores one as a point) and shows per axis in bars how good each value is at
best. "What it depends on" under the table names the tightest check and values that fail in
every combination.

From 20 combinations on, the table shows progress with "Cancel"; when cancelled, the list so
far remains. Above 20,000 combinations wirknetz does not compute and says which axis is best
restricted.

### Early design

If a model still consists of `depends`, `balance` and `scaling` instead of formulas, the answer
shows tendencies (rising or falling) instead of numbers and says what is still missing for
numbers.

## Fitting to measurement data

Data series (`data`) are read by the core, and the service can fit quantities to measurements.
The desktop app has no view for this yet; until then, fitting can be done in an external tool.
