use pcb_zen_core::Diagnostics;
use starlark::errors::EvalSeverity;

use crate::context::LintContext;

pub trait LintRule: Send + Sync {
    fn id(&self) -> &'static str;
    fn default_severity(&self) -> EvalSeverity;
    fn run(&self, ctx: &LintContext<'_>, out: &mut Diagnostics);
}
