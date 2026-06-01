use pcb_zen_core::{Diagnostic, Diagnostics};
use starlark::errors::EvalSeverity;

use crate::context::LintContext;
use crate::rule::LintRule;

/// Surfaces module `lint_rules` metadata and reminds authors to wire checks.
pub struct DeclarativeLintRules;

impl LintRule for DeclarativeLintRules {
    fn id(&self) -> &'static str {
        "module.lint_rules"
    }

    fn default_severity(&self) -> EvalSeverity {
        EvalSeverity::Advice
    }

    fn run(&self, ctx: &LintContext<'_>, out: &mut Diagnostics) {
        for (module_path, module) in ctx.eval_output.module_tree() {
            let Some(_rules) = module.properties().get("lint_rules") else {
                continue;
            };
            let path = ctx.source_path.to_string_lossy();
            out.diagnostics.push(Diagnostic::categorized(
                path.as_ref(),
                &format!(
                    "Module '{module_path}' declares lint_rules; register checks with builtin.add_lint_rule() or builtin.add_electrical_check()"
                ),
                self.id(),
                self.default_severity(),
            ));
        }
    }
}
