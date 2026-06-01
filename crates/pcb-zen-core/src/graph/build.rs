use std::collections::{HashMap, HashSet};

use starlark::values::ValueLike;

use crate::graph::{CircuitGraph, GraphError, PortPath};
use crate::lang::component::FrozenComponentValue;
use crate::lang::eval::EvalOutput;
use crate::lang::interface::FrozenInterfaceValue;
use crate::lang::module::{FrozenModuleValue, ModulePath};
use crate::FrozenNetValue;

fn is_descendant_path(parent_path: &ModulePath, child_path: &ModulePath) -> bool {
    if parent_path.is_root() {
        true
    } else {
        child_path.starts_with(parent_path)
    }
}

fn collect_components_under<'a>(
    tree: &'a std::collections::BTreeMap<ModulePath, FrozenModuleValue>,
    module_path: &ModulePath,
) -> HashMap<ModulePath, &'a FrozenComponentValue> {
    let mut result = HashMap::new();
    for (child_module_path, module) in tree.iter() {
        if !is_descendant_path(module_path, child_module_path) {
            continue;
        }
        for child in module.children() {
            if let Some(component) = child.downcast_ref::<FrozenComponentValue>() {
                let mut component_path = child_module_path.clone();
                component_path.push(component.name());
                result.insert(component_path, component);
            }
        }
    }
    result
}

/// Build a [`CircuitGraph`] for a module subtree from a frozen [`EvalOutput`].
pub fn circuit_graph_for_module(
    eval_output: &EvalOutput,
    module_path: &ModulePath,
) -> Result<CircuitGraph, GraphError> {
    let tree = eval_output.module_tree();
    let module = tree
        .get(module_path)
        .ok_or_else(|| GraphError::TooFewFactors(module_path.to_string()))?;

    let components = collect_components_under(&tree, module_path);
    let mut net_to_ports: HashMap<String, Vec<PortPath>> = HashMap::new();
    let mut component_pins: HashMap<ModulePath, Vec<String>> = HashMap::new();

    for (comp_path, component) in components.iter() {
        let mut pins = Vec::new();
        for (pin_name, net_val) in component.connections().iter() {
            if let Some(net) = net_val.downcast_ref::<crate::FrozenNetValue>() {
                let port_path = PortPath::new(comp_path.clone(), pin_name.clone());
                pins.push(pin_name.clone());
                net_to_ports
                    .entry(net.name().to_string())
                    .or_default()
                    .push(port_path);
            }
        }
        if !pins.is_empty() {
            component_pins.insert(comp_path.clone(), pins);
        }
    }

    let mut public_nets = HashSet::new();
    for param in module.signature().iter() {
        if param.is_config {
            continue;
        }
        if let Some(actual_value) = &param.actual_value {
            public_nets.extend(extract_nets_from_frozen(*actual_value));
        }
    }

    CircuitGraph::new(net_to_ports, component_pins, public_nets)
}

fn extract_nets_from_frozen(value: starlark::values::FrozenValue) -> HashSet<String> {
    let mut nets = HashSet::new();
    if let Some(net) = value.downcast_ref::<FrozenNetValue>() {
        nets.insert(net.name().to_string());
    } else if let Some(iface) = value.downcast_ref::<FrozenInterfaceValue>() {
        for (_field_name, field_value) in iface.fields().iter() {
            nets.extend(extract_nets_from_frozen(*field_value));
        }
    }
    nets
}
