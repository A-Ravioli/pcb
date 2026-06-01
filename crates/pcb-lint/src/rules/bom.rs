use pcb_sch::{InstanceKind, PACKAGE_URI_PREFIX};
use pcb_zen_core::{attrs, Diagnostic, Diagnostics};
use starlark::errors::EvalSeverity;

use crate::context::LintContext;
use crate::rule::LintRule;

pub struct MissingPartRule;

impl LintRule for MissingPartRule {
    fn id(&self) -> &'static str {
        "bom.missing_part"
    }

    fn default_severity(&self) -> EvalSeverity {
        EvalSeverity::Warning
    }

    fn run(&self, ctx: &LintContext<'_>, out: &mut Diagnostics) {
        let Some(schematic) = ctx.schematic else {
            return;
        };

        for instance in schematic.instances.values() {
            if instance.kind != InstanceKind::Component
                || instance.dnp()
                || instance.skip_bom()
                || instance.part().is_some()
            {
                continue;
            }

            if instance.string_attr(&[attrs::BOM_MPN]).is_some() {
                continue;
            }

            let name = instance
                .reference_designator
                .as_deref()
                .unwrap_or(instance.type_ref.module_name.as_ref());
            let path = instance.type_ref.source_path.to_string_lossy();
            out.diagnostics.push(Diagnostic::categorized(
                path.as_ref(),
                &format!("Component '{name}' has no Part(mpn, manufacturer) specified"),
                self.id(),
                self.default_severity(),
            ));
        }
    }
}

pub struct NoDatasheetRule;

impl LintRule for NoDatasheetRule {
    fn id(&self) -> &'static str {
        "bom.no_datasheet"
    }

    fn default_severity(&self) -> EvalSeverity {
        EvalSeverity::Advice
    }

    fn run(&self, ctx: &LintContext<'_>, out: &mut Diagnostics) {
        let Some(schematic) = ctx.schematic else {
            return;
        };

        for instance in schematic.instances.values() {
            if instance.kind != InstanceKind::Component || instance.dnp() || instance.skip_bom() {
                continue;
            }
            if instance.part().is_none() {
                continue;
            }
            if instance
                .string_attr(&[attrs::DATASHEET, "datasheet"])
                .is_some_and(|d| !d.is_empty())
            {
                continue;
            }

            let name = instance
                .reference_designator
                .as_deref()
                .unwrap_or(instance.type_ref.module_name.as_ref());
            let path = instance.type_ref.source_path.to_string_lossy();
            out.diagnostics.push(Diagnostic::categorized(
                path.as_ref(),
                &format!("Part for '{name}' has no datasheet URL or path"),
                self.id(),
                self.default_severity(),
            ));
        }
    }
}

pub struct FootprintMismatchRule;

impl LintRule for FootprintMismatchRule {
    fn id(&self) -> &'static str {
        "bom.footprint_mismatch"
    }

    fn default_severity(&self) -> EvalSeverity {
        EvalSeverity::Error
    }

    fn run(&self, ctx: &LintContext<'_>, out: &mut Diagnostics) {
        let Some(schematic) = ctx.schematic else {
            return;
        };

        for instance in schematic.instances.values() {
            if instance.kind != InstanceKind::Component {
                continue;
            }
            let Some(part) = instance.part() else {
                continue;
            };
            let Some(footprint) = instance.string_attr(&[attrs::FOOTPRINT]) else {
                continue;
            };
            if footprint.starts_with(PACKAGE_URI_PREFIX) {
                continue;
            }

            let mpn = part.mpn.to_lowercase();
            let footprint_lower = footprint.to_lowercase();
            if mpn.is_empty() {
                continue;
            }

            let package_tokens = ["sot", "qfn", "soic", "0402", "0603", "0805", "qfp", "bga"];
            let mpn_implies = package_tokens
                .iter()
                .find(|token| mpn.contains(*token));
            let footprint_implies = package_tokens
                .iter()
                .find(|token| footprint_lower.contains(*token));

            if let (Some(mpn_pkg), Some(fp_pkg)) = (mpn_implies, footprint_implies) {
                if mpn_pkg != fp_pkg {
                    let name = instance
                        .reference_designator
                        .as_deref()
                        .unwrap_or(instance.type_ref.module_name.as_ref());
                    let path = instance.type_ref.source_path.to_string_lossy();
                    out.diagnostics.push(Diagnostic::categorized(
                        path.as_ref(),
                        &format!(
                            "Component '{name}' MPN '{mpn}' suggests package '{mpn_pkg}' but footprint is '{footprint}'"
                        ),
                        self.id(),
                        self.default_severity(),
                    ));
                }
            }
        }
    }
}
