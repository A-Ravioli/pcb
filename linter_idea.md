For **this repo**, I’d build the linter as a **semantic PCB linter for Zener**, not a normal text linter. Tiny caveat: `diodeinc/pcb` is PCB/schematic tooling, not RTL/physical silicon-chip design. So this linter would catch **chip-in-board integration errors**: wrong power rails, floating pins, bad decoupling topology, USB/I2C/SPI mistakes, unsafe net types, missing pullups, incorrect footprints, BOM/package mismatches, etc. For actual IC design you’d still need Verilator/Yosys, LVS/DRC, timing, PDK signoff, and the other silicon dragons.

The nice part: the repo already has most of the machinery you’d want. Zener is a Starlark-based DSL for PCB schematics with primitives for components, symbols, nets, interfaces, and modules. ([Diode Computers][1]) The CLI already has `build`, `test`, `fmt`, `lsp`, `simulate`, BOM, layout, etc. wired as subcommands.  The build path already evaluates `.zen`, collects electrical checks, converts to a schematic, runs schematic ERC, applies diagnostic passes, and supports diagnostic export/suppression/promotion.  

## What the linter would be

Think of it as:

```bash
pcb lint boards/MainBoard.zen \
  --profile default \
  --format pretty,json,sarif \
  --deny electrical,power,topology \
  --warn style,bom,layout \
  --locked \
  --offline
```

Internally:

```text
.zen source
   ↓
Zener/Starlark evaluation
   ↓
EvalOutput + module tree
   ↓
Schematic/netlist + circuit graph
   ↓
Rule engine
   ↓
Diagnostics: file, span, severity, kind, message, fix suggestion
   ↓
CLI, CI, VSCode/LSP, GitHub annotations
```

The repo already models diagnostics with severity, source spans, related locations, suppression, and categorized diagnostic kinds.  It also already supports hierarchical suppression and promotion of diagnostics, e.g. suppressing `electrical.*` or promoting `style.*` to warnings.   That is exactly the skeleton you need.

## The rule categories I’d add

### 1. Basic compile/type/schema rules

These are already partly handled by `pcb build`.

Examples:

```text
error[component.missing_pin]
U1 pin VDD is required by symbol but not connected.

error[module.required_io]
Module UsbSink requires VBUS, CC1, CC2, GND.

warning[style.redundant_net_name]
VCC = Power("VCC") can be Power().
```

Zener already has typed `io()` and `config()` inputs, automatic coercion for physical values like voltages/resistances, and check hooks. ([Diode Computers][1]) So you lean into that rather than inventing a second type system.

### 2. Electrical rules, ERC++

The repo currently has a schematic ERC pass, but it only appears to run a `PinNoConnectPass` today.  I’d expand this into a suite:

```text
error[electrical.power_short]
VCC_3V3 and GND appear on the same connected component path.

error[electrical.voltage_mismatch]
Net VCC_5V feeds U3.VDD, but U3.VDD expects 1.8V–3.6V.

warning[electrical.plain_net_power_pin]
U1.VDD is a power_in pin connected to plain Net instead of Power/Ground.

warning[electrical.no_connect_explicit]
U1.NC is marked no_connect but was explicitly connected.
```

The docs already say KiCad metadata enables warnings for explicit no-connects and for `power_in`/`power_out` pins connected to plain `Net` instead of `Power`/`Ground`. ([Diode Computers][1]) So this linter should formalize those checks as named rules.

### 3. Graph/topology rules

This is where the linter becomes powerful. Zener has TestBench and graph analysis: tests can inspect `module.nets`, `module.components`, access child modules/components by indexing, and run `graph.paths(start, end)` to validate connectivity/topology. ([Diode Computers][2]) The Rust graph implementation models nets and components as factors connected through ports, then can find simple paths.  

Rules here look like:

```text
error[topology.usb_missing_series_resistors]
USB D+/D− path from MCU to connector must include 22Ω series resistors.

error[topology.i2c_missing_pullups]
I2C bus SDA/SCL must each have pullup to compatible Power net.

warning[topology.decoupling.missing_bulk]
U1.VIN must have a 10uF capacitor path to GND within max_depth=3.

warning[topology.feedback_divider.bad_shape]
Buck regulator FB pin should be connected through resistor divider from VOUT to GND.
```

This mirrors the testing docs’ examples: validating VIN decoupling with `10uF` and `100nF`, checking feedback divider paths, and using matchers like `is_resistor`, `is_capacitor`, `has_package`, etc. ([Diode Computers][2])

### 4. Datasheet-driven module contracts

Each reusable component/module should ship with rules. For example, a `TPS82140.zen` component package could include:

```python
rules = [
  require_pin_voltage("VIN", "3V-17V"),
  require_decoupling("VIN", caps=["10uF", "100nF"], to="GND"),
  require_feedback_divider("VOUT", "FB", "GND"),
  forbid_floating("EN"),
]
```

That turns datasheet footnotes into executable lint. The repo already has `TestBench` for module validation and deferred check execution in `pcb test`. ([Diode Computers][2]) The CLI test implementation evaluates the `.zen`, collects `TestBench` entries, executes deferred checks, and can output table/TAP/JSON.  

The linter should basically make common TestBench checks **automatic**.

### 5. Layout/manufacturing lint

This comes after `pcb layout` or KiCad file generation.

Rules:

```text
error[layout.missing_layout]
Board declares layout_path but layout directory/file is missing.

warning[layout.unrouted_net]
Net USB_DP exists in schematic but has no routed track in KiCad board.

warning[layout.no_netclass]
High-speed net USB_DP has no controlled-impedance netclass.

error[mfg.board_rule]
Trace width 0.10mm violates selected manufacturer profile jlcpcb_4layer.
```

This would be separate from schematic lint because it needs `.kicad_pcb`, board stackup, netclasses, constraints, and maybe manufacturer profiles.

### 6. BOM/sourcing/package lint

Rules:

```text
warning[bom.missing_part]
U3 has no Part(mpn, manufacturer).

warning[bom.generic_unqualified]
R7 uses generic resistor but no voltage/power/package constraints.

error[bom.footprint_mismatch]
Selected MPN package does not match footprint SOT-23-5.

warning[bom.no_datasheet]
Part has no datasheet URL/path.
```

Zener’s `Part` model already captures `mpn`, `manufacturer`, qualifications, and datasheet fields. ([Diode Computers][1])

## Implementation shape

I’d implement it as a new Rust crate plus CLI subcommand:

```text
crates/
  pcb-lint/
    src/
      lib.rs
      rules/
        electrical.rs
        topology.rs
        datasheet.rs
        bom.rs
        layout.rs
        style.rs
      profile.rs
      report.rs
  pcbc/src/lint.rs
```

Then wire it into `pcbc` like the existing `Build`, `Test`, `Fmt`, `Lsp`, etc. subcommands. 

Core Rust trait:

```rust
pub trait LintRule {
    fn id(&self) -> &'static str;
    fn default_severity(&self) -> Severity;
    fn run(&self, ctx: &LintContext, out: &mut Vec<Diagnostic>);
}

pub struct LintContext<'a> {
    pub source_path: &'a Path,
    pub eval_output: &'a EvalOutput,
    pub schematic: Option<&'a pcb_sch::Schematic>,
    pub graph: Option<&'a CircuitGraph>,
    pub profile: &'a LintProfile,
}
```

Then:

```rust
pub fn lint_file(path: &Path, args: LintArgs) -> Diagnostics {
    let eval = eval_zener(path);
    let schematic = eval.to_schematic_with_diagnostics();
    let graph = build_graph_if_possible(&eval);

    let ctx = LintContext { ... };

    for rule in active_rules(profile) {
        rule.run(&ctx, &mut diagnostics);
    }

    diagnostics.apply_passes(&[
        FilterHiddenPass,
        SuppressPass,
        CommentSuppressPass,
        PromotePass,
        AggregatePass,
        RenderPass,
    ]);
}
```

You’d reuse the existing diagnostic pipeline rather than building a parallel one. The current build command already supports `--diagnostics`, `--deny`, `--suppress`, `--warn`, `--locked`, and `--offline`, which are exactly the controls a linter should expose.  

## Rule config

A `pcb-lint.toml` could look like:

```toml
[profile]
extends = "default"

[severity]
"electrical.*" = "error"
"topology.decoupling.*" = "warning"
"style.*" = "advice"
"bom.no_datasheet" = "warning"

[power]
allowed_rails = ["GND", "VCC_3V3", "VCC_5V", "VBUS"]

[interfaces.i2c]
require_pullups = true
max_bus_voltage = "3.6V"

[interfaces.usb2]
require_series_resistors = true
controlled_impedance = "90ohm"

[manufacturer.jlcpcb_4layer]
min_trace_width = "0.127mm"
min_clearance = "0.127mm"
min_via_drill = "0.2mm"
```

This gives you “lint profiles”:

```text
default
strict
prototype
production
high_speed
automotive
battery_powered
```

## Example output

```text
✗ boards/MainBoard.zen:42:12 error[topology.i2c_missing_pullups]
I2C bus SENSOR_I2C has SDA/SCL connected to U2 and U5, but no pullup path to a Power net.

  Found:
    U2.SDA -> SENSOR_I2C_SDA -> U5.SDA
    U2.SCL -> SENSOR_I2C_SCL -> U5.SCL

  Expected:
    SDA -> resistor(1k–10k) -> Power(1.8V–3.6V)
    SCL -> resistor(1k–10k) -> Power(1.8V–3.6V)

  Fix:
    Add pullups or instantiate @stdlib/modules/I2cPullups.zen.
```

For CI:

```bash
pcb lint . --format sarif --output pcb-lint.sarif --deny warnings --locked --offline
```

For editor/LSP:

```text
inline squiggles:
- red for errors
- yellow for warnings
- blue/gray for advice
- quick-fix snippets for common fixes
```

The best mental model: **Zener modules become typed APIs, nets become typed values, and lint rules become unit tests over the circuit graph.** That turns board design from “look at the spaghetti and pray” into something much closer to software CI, with copper instead of curly braces.

[1]: https://docs.pcb.new/pages/spec "Zener Language - Diode Computers, Inc."
[2]: https://docs.pcb.new/pages/testing "Testing - Diode Computers, Inc."
