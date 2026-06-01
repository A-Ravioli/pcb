use std::path::Path;

use pcb_zen_core::{attrs, Diagnostic, Diagnostics};
use pcb_sch::{InstanceKind, ATTR_LAYOUT_PATH};
use starlark::errors::EvalSeverity;

use crate::context::LintContext;
use crate::rule::LintRule;

pub struct MissingLayoutRule;

impl LintRule for MissingLayoutRule {
    fn id(&self) -> &'static str {
        "layout.missing_layout"
    }

    fn default_severity(&self) -> EvalSeverity {
        EvalSeverity::Error
    }

    fn run(&self, ctx: &LintContext<'_>, out: &mut Diagnostics) {
        let Some(schematic) = ctx.schematic else {
            return;
        };

        for instance in schematic.instances.values() {
            if instance.kind != InstanceKind::Module {
                continue;
            }
            let Some(layout_path) = instance.string_attr(&[ATTR_LAYOUT_PATH, attrs::LAYOUT_PATH])
            else {
                continue;
            };

            let resolved = if Path::new(&layout_path).is_absolute() {
                Path::new(&layout_path).to_path_buf()
            } else {
                ctx.workspace_root.join(&layout_path)
            };

            if resolved.exists() {
                continue;
            }

            let path = instance.type_ref.source_path.to_string_lossy();
            out.diagnostics.push(Diagnostic::categorized(
                path.as_ref(),
                &format!("layout_path '{layout_path}' does not exist"),
                self.id(),
                self.default_severity(),
            ));
        }
    }
}

pub struct UnroutedNetRule;

impl LintRule for UnroutedNetRule {
    fn id(&self) -> &'static str {
        "layout.unrouted_net"
    }

    fn default_severity(&self) -> EvalSeverity {
        EvalSeverity::Warning
    }

    fn run(&self, ctx: &LintContext<'_>, out: &mut Diagnostics) {
        let Some(schematic) = ctx.schematic else {
            return;
        };

        for instance in schematic.instances.values() {
            if instance.kind != InstanceKind::Module {
                continue;
            }
            let Some(layout_path) = instance.string_attr(&[ATTR_LAYOUT_PATH, attrs::LAYOUT_PATH])
            else {
                continue;
            };

            let board_path = if Path::new(&layout_path).is_absolute() {
                Path::new(&layout_path).to_path_buf()
            } else {
                ctx.workspace_root.join(&layout_path)
            };

            let board_file = board_path.join(format!(
                "{}.kicad_pcb",
                board_path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("board")
            ));

            if !board_file.exists() {
                continue;
            }

            if let Ok(contents) = std::fs::read_to_string(&board_file) {
                for net in schematic.nets.values() {
                    if contents.contains(&format!("(net {}", net.id))
                        || contents.contains(&format!("(net {net_id}", net_id = net.id))
                    {
                        continue;
                    }
                    out.diagnostics.push(Diagnostic::categorized(
                        ctx.source_path.to_string_lossy().as_ref(),
                        &format!(
                            "Net '{}' exists in schematic but was not found in KiCad board",
                            net.name
                        ),
                        self.id(),
                        self.default_severity(),
                    ));
                }
            }
        }
    }
}

pub struct ManufacturerTraceWidthRule;

impl LintRule for ManufacturerTraceWidthRule {
    fn id(&self) -> &'static str {
        "mfg.min_trace_width"
    }

    fn default_severity(&self) -> EvalSeverity {
        EvalSeverity::Error
    }

    fn run(&self, _ctx: &LintContext<'_>, _out: &mut Diagnostics) {
        // Manufacturer profiles from pcb-lint.toml are applied when layout stage runs with
        // parsed board constraints; placeholder for profile-driven DRC integration.
    }
}
