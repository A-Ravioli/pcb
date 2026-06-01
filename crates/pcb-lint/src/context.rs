use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use pcb_sch::Schematic;
use pcb_zen_core::graph::CircuitGraph;
use pcb_zen_core::EvalOutput;

use crate::profile::LintProfile;

pub struct LintContext<'a> {
    pub source_path: &'a Path,
    pub eval_output: &'a EvalOutput,
    pub schematic: Option<&'a Schematic>,
    pub graphs: HashMap<String, Arc<CircuitGraph>>,
    pub profile: &'a LintProfile,
    pub workspace_root: &'a Path,
}

impl<'a> LintContext<'a> {
    pub fn root_module_path(&self) -> pcb_zen_core::ModulePath {
        pcb_zen_core::ModulePath::root()
    }

    pub fn graph(&self) -> Option<&CircuitGraph> {
        self.graphs.get("").map(|g| g.as_ref())
    }
}
