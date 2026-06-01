#![cfg(not(target_os = "windows"))]

use pcb_test_utils::sandbox::Sandbox;

#[test]
fn lint_matches_build_diagnostics_for_power_pin_warning() {
    let sandbox = Sandbox::new().write(
        "board.zen",
        r#"
symbol = Symbol(library = "power_pin.kicad_sym")

VDD = io(Net())

Component(
    name = "U1",
    footprint = "TEST:0402",
    symbol = symbol,
    pins = {
        "VCC": VDD,
    },
)
"#,
    ).write(
        "power_pin.kicad_sym",
        r#"(kicad_symbol_lib
  (version 20211014)
  (generator "test")
  (symbol "PowerPin"
    (property "Reference" "U")
    (symbol "PowerPin_0_1"
      (pin power_in line
        (at 0 0 0)
        (length 2.54)
        (name "VCC")
        (number "1")
      )
    )
  )
)"#,
    );

    let lint_output = sandbox.snapshot_run("pcbc", ["lint", "board.zen", "-S", "warnings"]);
    let build_output = sandbox.snapshot_run("pcbc", ["build", "board.zen", "-S", "warnings"]);

    assert!(
        lint_output.contains("electrical.plain_net_power_pin"),
        "lint should report power pin on plain net, got:\n{lint_output}"
    );
    assert!(
        build_output.contains("electrical.plain_net_power_pin"),
        "build should report power pin on plain net, got:\n{build_output}"
    );
}

#[test]
fn lint_json_output() {
    let output = Sandbox::new()
        .write(
            "board.zen",
            r#"
Resistor = Module("@stdlib/generics/Resistor.zen")
VCC = Power()
GND = Ground()
Resistor(name = "R1", value = "1k", package = "0402", P1 = VCC, P2 = GND)
"#,
        )
        .run_ok("pcbc", ["lint", "board.zen", "--format", "json"]);

    assert!(output.contains("\"files\""));
}
