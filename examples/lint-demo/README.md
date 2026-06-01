# PCB lint demo

A tiny board with **intentional** schematic mistakes so you can show off `pcb lint` in talks, demos, or screen recordings.

## Prerequisites

- **Rust 1.92+** (see `rust-toolchain.toml` at the repo root). With [rustup](https://rustup.rs/):

  ```bash
  cd /path/to/pcb   # repo root — required so the toolchain file applies
  rustup toolchain install
  cargo build -p pcbc
  ```

  If `cargo build` reports `rustc 1.91.0 is not supported`, your shell is using an older toolchain; run `rustup default 1.92` or open a new terminal from the repo root.

## Quick start

```bash
cd examples/lint-demo
chmod +x demo.sh
./demo.sh
```

The script checks your Rust version, builds `pcbc` if needed, then runs lint in several modes.

Or manually from the **repo root**:

```bash
cargo run -p pcbc -- lint examples/lint-demo/LintDemoBoard.zen
```

## What you should see

| Issue in `LintDemoBoard.zen` | Typical diagnostic kind |
|------------------------------|-------------------------|
| `U_plain`: power pin on `io(Net())` | `electrical.plain_net_power_pin` |
| `U_short`: power_in on `Ground()` | `electrical.power_short` |
| `R_bom`: resistor in BOM, no `Part(...)` | `bom.unspecified` |
| `SENSOR_I2C_SDA` / `SCL` with no pullups | `topology.i2c_missing_pullups` |
| `USB_DP` with no series resistor | `topology.usb_missing_series_resistors` |
| `VIN` with no cap path to GND | `topology.decoupling.missing_bulk` |
| `demo_contract` lint rule | Electrical check failed (warning) |

`pcb lint` runs the same analyze pipeline as `pcb build` (eval → schematic → ERC → `pcb-lint` rules) but **does not** write layout artifacts.

## Show-off commands

```bash
# Default terminal report (Ariadne)
pcb lint LintDemoBoard.zen

# Stricter CI gate
pcb lint LintDemoBoard.zen --profile strict --deny warnings

# GitHub / GitLab code scanning
pcb lint LintDemoBoard.zen --format sarif --output lint-demo.sarif

# Compare with build (diagnostics should align)
pcb build LintDemoBoard.zen -S warnings
```

## Files

- `LintDemoBoard.zen` — demo design with annotated sections
- `power_pin.kicad_sym` — minimal symbol for power-pin ERC
- `pcb.toml` — workspace manifest for offline resolution
- `demo.sh` — runs lint in several modes back-to-back

## Clean run

To prove the tooling passes on a good design, use any valid board (for example `examples/blinky.zen`):

```bash
pcb lint ../blinky.zen
```
