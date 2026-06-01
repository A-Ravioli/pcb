use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use pcb_zen_core::circuit_graph_for_module;
use pcb_zen_core::{Diagnostics, EvalOutput};
use pcb_sch::Schematic;
use crate::context::LintContext;
use crate::profile::{LintProfile, LintStage};
use crate::rule::LintRule;
use crate::rules;

pub struct LintRegistry {
    rules: Vec<Box<dyn LintRule>>,
}

impl LintRegistry {
    pub fn new(rules: Vec<Box<dyn LintRule>>) -> Self {
        Self { rules }
    }

    pub fn with_defaults() -> Self {
        Self::new(default_rules())
    }

    pub fn run(&self, ctx: &LintContext<'_>, out: &mut Diagnostics) {
        for rule in &self.rules {
            if !rule_applies_to_stage(rule.id(), ctx.profile.stage) {
                continue;
            }
            rule.run(ctx, out);
        }
    }
}

fn rule_applies_to_stage(rule_id: &str, stage: LintStage) -> bool {
    match stage {
        LintStage::Schematic => !rule_id.starts_with("layout.") && !rule_id.starts_with("mfg."),
        LintStage::Layout => rule_id.starts_with("layout.") || rule_id.starts_with("mfg."),
    }
}

pub fn default_rules() -> Vec<Box<dyn LintRule>> {
    vec![
        Box::new(rules::bom::MissingPartRule),
        Box::new(rules::bom::NoDatasheetRule),
        Box::new(rules::bom::FootprintMismatchRule),
        Box::new(rules::topology::I2cMissingPullupsRule),
        Box::new(rules::topology::DecouplingMissingBulkRule),
        Box::new(rules::topology::UsbMissingSeriesResistorsRule),
        Box::new(rules::contracts::DeclarativeLintRules),
        Box::new(crate::layout::MissingLayoutRule),
        Box::new(crate::layout::UnroutedNetRule),
        Box::new(crate::layout::ManufacturerTraceWidthRule),
    ]
}

pub fn run_lint_rules(
    source_path: &Path,
    workspace_root: &Path,
    eval_output: &EvalOutput,
    schematic: Option<&Schematic>,
    profile: &LintProfile,
) -> Diagnostics {
    let mut graphs = HashMap::new();
    if let Ok(graph) = circuit_graph_for_module(eval_output, &pcb_zen_core::ModulePath::root()) {
        graphs.insert(String::new(), Arc::new(graph));
    }

    let ctx = LintContext {
        source_path,
        eval_output,
        schematic,
        graphs,
        profile,
        workspace_root,
    };

    let registry = LintRegistry::with_defaults();
    let mut diagnostics = Diagnostics::default();
    registry.run(&ctx, &mut diagnostics);
    diagnostics
}

pub fn apply_profile_severity(diagnostics: &mut Diagnostics, profile: &LintProfile) {
    for diag in &mut diagnostics.diagnostics {
        if let Some(kind) = pcb_zen_core::diagnostics::diagnostic_kind(diag) {
            let default = diag.severity;
            diag.severity = profile.severity_for(&kind, default);
        }
    }
}
