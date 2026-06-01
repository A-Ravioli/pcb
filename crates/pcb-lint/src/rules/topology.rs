use pcb_zen_core::graph::{FactorId, FactorType};
use pcb_zen_core::{Diagnostic, Diagnostics};
use starlark::errors::EvalSeverity;

use crate::context::LintContext;
use crate::rule::LintRule;

fn net_name_matches_i2c(name: &str) -> bool {
    let upper = name.to_uppercase();
    (upper.contains("SDA") || upper.contains("SCL"))
        && (upper.contains("I2C") || upper.contains("I²C") || upper.contains("SENSOR"))
}

fn net_name_matches_usb_dp_dm(name: &str) -> bool {
    let upper = name.to_uppercase();
    upper.contains("USB")
        && (upper.contains("DP")
            || upper.contains("DM")
            || upper.contains("D+")
            || upper.contains("D-"))
}

fn is_power_net_name(name: &str) -> bool {
    let upper = name.to_uppercase();
    upper.contains("VCC")
        || upper.contains("VDD")
        || upper.contains("PWR")
        || upper.contains("POWER")
}

fn is_ground_net_name(name: &str) -> bool {
    name.to_uppercase().contains("GND")
}

fn is_resistor_component(path: &str) -> bool {
    let upper = path.to_uppercase();
    upper.contains('R') && !upper.contains("REG")
}

fn is_capacitor_component(path: &str) -> bool {
    path.to_uppercase().contains('C')
}

fn neighbor_power_net(
    graph: &pcb_zen_core::graph::CircuitGraph,
    port: pcb_zen_core::graph::PortId,
    skip: FactorId,
) -> bool {
    for factor in graph.port_factors(port) {
        if factor == skip {
            continue;
        }
        if let FactorType::Net(name) = graph.factor_type(factor) {
            if is_power_net_name(name) {
                return true;
            }
        }
    }
    false
}

fn neighbor_resistor(
    graph: &pcb_zen_core::graph::CircuitGraph,
    port: pcb_zen_core::graph::PortId,
    skip: FactorId,
) -> Option<FactorId> {
    for factor in graph.port_factors(port) {
        if factor == skip {
            continue;
        }
        if let FactorType::Component(path) = graph.factor_type(factor) {
            if is_resistor_component(path) {
                return Some(factor);
            }
        }
    }
    None
}

pub struct I2cMissingPullupsRule;

impl LintRule for I2cMissingPullupsRule {
    fn id(&self) -> &'static str {
        "topology.i2c_missing_pullups"
    }

    fn default_severity(&self) -> EvalSeverity {
        EvalSeverity::Error
    }

    fn run(&self, ctx: &LintContext<'_>, out: &mut Diagnostics) {
        let Some(graph) = ctx.graph() else {
            return;
        };

        for fid in 0..graph.factor_count() {
            let factor = FactorId(fid as u32);
            let FactorType::Net(net_name) = graph.factor_type(factor) else {
                continue;
            };
            if !net_name_matches_i2c(net_name) {
                continue;
            }

            if i2c_bus_has_pullup(graph, factor) {
                continue;
            }

            out.diagnostics.push(Diagnostic::categorized(
                ctx.source_path.to_string_lossy().as_ref(),
                &format!(
                    "I2C net '{net_name}' has no pullup path to a Power net within the module graph"
                ),
                self.id(),
                self.default_severity(),
            ));
        }
    }
}

fn i2c_bus_has_pullup(graph: &pcb_zen_core::graph::CircuitGraph, net_factor: FactorId) -> bool {
    for &port in graph.factor_ports(net_factor) {
        if neighbor_power_net(graph, port, net_factor) {
            return true;
        }
        if let Some(resistor_factor) = neighbor_resistor(graph, port, net_factor) {
            for &res_port in graph.factor_ports(resistor_factor) {
                if res_port == port {
                    continue;
                }
                if neighbor_power_net(graph, res_port, net_factor) {
                    return true;
                }
            }
        }
    }
    false
}

pub struct DecouplingMissingBulkRule;

impl LintRule for DecouplingMissingBulkRule {
    fn id(&self) -> &'static str {
        "topology.decoupling.missing_bulk"
    }

    fn default_severity(&self) -> EvalSeverity {
        EvalSeverity::Warning
    }

    fn run(&self, ctx: &LintContext<'_>, out: &mut Diagnostics) {
        let Some(graph) = ctx.graph() else {
            return;
        };

        for fid in 0..graph.factor_count() {
            let factor = FactorId(fid as u32);
            let FactorType::Net(net_name) = graph.factor_type(factor) else {
                continue;
            };
            let upper = net_name.to_uppercase();
            if !(upper.contains("VIN") || upper.contains("VCC") || upper.contains("VDD")) {
                continue;
            }

            if has_capacitor_to_ground(graph, factor, 4) {
                continue;
            }

            out.diagnostics.push(Diagnostic::categorized(
                ctx.source_path.to_string_lossy().as_ref(),
                &format!(
                    "Power input net '{net_name}' has no capacitor path to ground within depth 4"
                ),
                self.id(),
                self.default_severity(),
            ));
        }
    }
}

fn has_capacitor_to_ground(
    graph: &pcb_zen_core::graph::CircuitGraph,
    start_factor: FactorId,
    max_depth: usize,
) -> bool {
    use std::collections::{HashSet, VecDeque};

    for &start_port in graph.factor_ports(start_factor) {
        let mut visited = HashSet::new();
        let mut queue = VecDeque::new();
        queue.push_back((start_port, 0usize));
        while let Some((port, depth)) = queue.pop_front() {
            if depth > max_depth || !visited.insert(port) {
                continue;
            }
            let mut found = false;
            graph.for_each_neighbor(port, |neighbor| {
                if found {
                    return;
                }
                for factor in graph.port_factors(neighbor) {
                    if factor == start_factor {
                        continue;
                    }
                    match graph.factor_type(factor) {
                        FactorType::Net(name) if is_ground_net_name(name) => {
                            found = true;
                            return;
                        }
                        FactorType::Component(path) if is_capacitor_component(path) => {
                            queue.push_back((neighbor, depth + 1));
                        }
                        _ => {
                            queue.push_back((neighbor, depth + 1));
                        }
                    }
                }
            });
            if found {
                return true;
            }
        }
    }
    false
}

pub struct UsbMissingSeriesResistorsRule;

impl LintRule for UsbMissingSeriesResistorsRule {
    fn id(&self) -> &'static str {
        "topology.usb_missing_series_resistors"
    }

    fn default_severity(&self) -> EvalSeverity {
        EvalSeverity::Error
    }

    fn run(&self, ctx: &LintContext<'_>, out: &mut Diagnostics) {
        let Some(graph) = ctx.graph() else {
            return;
        };

        for fid in 0..graph.factor_count() {
            let factor = FactorId(fid as u32);
            let FactorType::Net(net_name) = graph.factor_type(factor) else {
                continue;
            };
            if !net_name_matches_usb_dp_dm(net_name) {
                continue;
            }

            if usb_has_series_resistor(graph, factor) {
                continue;
            }

            out.diagnostics.push(Diagnostic::categorized(
                ctx.source_path.to_string_lossy().as_ref(),
                &format!(
                    "USB data net '{net_name}' has no series resistor on the path (expected ~22Ω)"
                ),
                self.id(),
                self.default_severity(),
            ));
        }
    }
}

fn usb_has_series_resistor(
    graph: &pcb_zen_core::graph::CircuitGraph,
    net_factor: FactorId,
) -> bool {
    for &port in graph.factor_ports(net_factor) {
        if neighbor_resistor(graph, port, net_factor).is_some() {
            return true;
        }
    }
    false
}
