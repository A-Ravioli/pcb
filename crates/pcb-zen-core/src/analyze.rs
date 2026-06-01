//! Post-evaluation analysis: electrical checks, schematic conversion, and ERC.

use pcb_sch::Schematic;
use starlark::environment::Module;
use starlark::eval::Evaluator;

use crate::lang::electrical_check::{
    execute_electrical_check, FrozenElectricalCheck,
};
use crate::lang::module::FrozenModuleValue;
use crate::{Diagnostics, EvalOutput};
use crate::{run_schematic_erc, WithDiagnostics};

/// Options controlling which analyze stages run.
#[derive(Debug, Clone, Copy, Default)]
pub struct AnalyzeOptions {
    /// Run `add_electrical_check` callbacks registered on modules.
    pub run_electrical_checks: bool,
    /// Convert eval output to a schematic (BOM, footprint, net diagnostics).
    pub run_schematic: bool,
    /// Run schematic ERC passes (requires schematic conversion).
    pub run_erc: bool,
}

impl AnalyzeOptions {
    pub fn full() -> Self {
        Self {
            run_electrical_checks: true,
            run_schematic: true,
            run_erc: true,
        }
    }
}

/// Result of analyzing an evaluated design.
#[derive(Debug)]
pub struct AnalyzeResult {
    pub schematic: Option<Schematic>,
    pub diagnostics: Diagnostics,
}

/// Run post-eval analysis stages on a successful [`EvalOutput`].
pub fn analyze_design(eval_output: &EvalOutput, opts: &AnalyzeOptions) -> AnalyzeResult {
    let mut diagnostics = Diagnostics::default();

    if opts.run_electrical_checks {
        for (check, defining_module) in eval_output.collect_electrical_checks() {
            diagnostics
                .diagnostics
                .push(run_frozen_electrical_check(&check, &defining_module));
        }
    }

    let schematic = if opts.run_schematic {
        let schematic_result = eval_output.to_schematic_with_diagnostics();
        diagnostics
            .diagnostics
            .extend(schematic_result.diagnostics.diagnostics);
        if opts.run_erc {
            if let Some(ref schematic) = schematic_result.output {
                let erc_diagnostics = run_schematic_erc(eval_output, schematic);
                for diag in erc_diagnostics.diagnostics {
                    diagnostics.push_unique(diag);
                }
            }
        }
        schematic_result.output
    } else {
        None
    };

    AnalyzeResult {
        schematic,
        diagnostics,
    }
}

/// Merge eval diagnostics with analyze-stage diagnostics.
pub fn merge_eval_and_analyze(
    eval: WithDiagnostics<EvalOutput>,
    opts: &AnalyzeOptions,
) -> WithDiagnostics<AnalyzeResult> {
    let mut diagnostics = eval.diagnostics;
    let output = eval.output.map(|eval_output| {
        let analyzed = analyze_design(&eval_output, opts);
        let AnalyzeResult {
            schematic,
            diagnostics: mut analyze_diags,
        } = analyzed;
        diagnostics.diagnostics.append(&mut analyze_diags.diagnostics);
        AnalyzeResult {
            schematic,
            diagnostics: Diagnostics::default(),
        }
    });
    WithDiagnostics {
        output,
        diagnostics,
    }
}

fn run_frozen_electrical_check(
    check: &FrozenElectricalCheck,
    defining_module: &FrozenModuleValue,
) -> crate::Diagnostic {
    Module::with_temp_heap(|module| {
        let mut eval = Evaluator::new(&module);
        let module_value = module.heap().alloc_simple(defining_module.clone());
        execute_electrical_check(&mut eval, check, module_value)
    })
}
