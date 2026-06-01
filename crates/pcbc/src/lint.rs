use anyhow::{Context, Result};
use clap::{Args, ValueEnum};
use log::debug;
use pcb_ui::prelude::*;
use pcb_zen_core::resolution::ResolutionResult;
use pcb_zen_core::{
    analyze_design, AnalyzeOptions, DefaultFileProvider, Diagnostics, EvalContext,
    EvalContextConfig, FileProvider,
};
use serde_json::Value as JsonValue;
use starlark::collections::SmallMap;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tracing::{info_span, instrument};

use crate::config_input::{CONFIG_ARG_HELP, parse_config_overrides};
use crate::file_walker;

struct LintEvalState {
    session: pcb_zen_core::lang::eval::EvalSession,
    file_provider: Arc<DefaultFileProvider>,
    resolution: Arc<ResolutionResult>,
}

struct LintResult {
    diagnostics: Diagnostics,
}

struct LintRunOptions {
    stage: LintStageArg,
    profile: pcb_lint::LintProfile,
    include_testbench: bool,
}

impl LintEvalState {
    fn new(mut resolution: ResolutionResult) -> Self {
        let file_provider = Arc::new(DefaultFileProvider::new());
        resolution.canonicalize_keys(file_provider.as_ref());
        Self {
            session: pcb_zen_core::lang::eval::EvalSession::default(),
            file_provider,
            resolution: Arc::new(resolution),
        }
    }

    fn eval(
        &self,
        zen_path: &Path,
        inputs: SmallMap<String, JsonValue>,
    ) -> pcb_zen_core::WithDiagnostics<pcb_zen_core::EvalOutput> {
        self.session.prepare_for_root_eval();
        let source_path = self
            .file_provider
            .canonicalize(zen_path)
            .expect("failed to canonicalise input path");

        let mut ctx = EvalContext::from_session_and_config(
            self.session.clone(),
            EvalContextConfig::new(self.file_provider.clone(), self.resolution.clone()),
        )
        .set_source_path(source_path);

        ctx.set_json_inputs(inputs);
        ctx.eval()
    }

    #[instrument(name = "lint_file", skip_all, fields(file = %zen_path.file_name().unwrap().to_string_lossy()))]
    fn lint_file(
        &self,
        zen_path: &Path,
        inputs: SmallMap<String, JsonValue>,
        passes: Vec<Box<dyn pcb_zen_core::DiagnosticsPass>>,
        run_options: &LintRunOptions,
        deny_warnings: bool,
        has_errors: &mut bool,
        has_warnings: &mut bool,
    ) -> LintResult {
        let file_name = zen_path.file_name().unwrap().to_string_lossy();

        debug!("Linting Zener file: {}", zen_path.display());
        let spinner = Spinner::builder(format!("{file_name}: Linting")).start();

        let eval_result = self.eval(zen_path, inputs);
        let mut diagnostics = eval_result.diagnostics;

        if let Some(eval_output) = eval_result.output {
            let _span = info_span!("analyze_design").entered();
            let analyzed = analyze_design(&eval_output, &AnalyzeOptions::full());
            diagnostics
                .diagnostics
                .extend(analyzed.diagnostics.diagnostics);

            let workspace_root = self.resolution.workspace_info.root.as_path();
            let lint_diags = pcb_lint::run_lint_rules(
                zen_path,
                workspace_root,
                &eval_output,
                analyzed.schematic.as_ref(),
                &run_options.profile,
            );
            diagnostics.diagnostics.extend(lint_diags.diagnostics);
            pcb_lint::apply_profile_severity(&mut diagnostics, &run_options.profile);

            if run_options.include_testbench {
                diagnostics
                    .diagnostics
                    .extend(crate::test::testbench_diagnostics(&eval_output));
            }
        }

        spinner.finish();

        {
            let _span = info_span!("diagnostics_passes").entered();
            diagnostics.apply_passes(&passes);
        }

        let has_unsuppressed_warnings = diagnostics.diagnostics.iter().any(|d| {
            !d.suppressed && matches!(d.severity, starlark::errors::EvalSeverity::Warning)
        });
        let has_unsuppressed_errors = diagnostics
            .diagnostics
            .iter()
            .any(|d| !d.suppressed && matches!(d.severity, starlark::errors::EvalSeverity::Error));
        let should_fail = has_unsuppressed_errors || (deny_warnings && has_unsuppressed_warnings);

        if has_unsuppressed_warnings {
            *has_warnings = true;
        }

        if should_fail {
            *has_errors = true;
            eprintln!(
                "{} {}: Lint failed",
                pcb_ui::icons::error(),
                file_name.with_style(Style::Red).bold()
            );
        }

        LintResult { diagnostics }
    }
}

#[derive(ValueEnum, Clone, Debug, Default)]
pub enum LintOutputFormat {
    #[default]
    Pretty,
    Json,
    Sarif,
}

#[derive(ValueEnum, Clone, Debug, Default)]
pub enum LintStageArg {
    #[default]
    Schematic,
    Layout,
}

pub fn create_lint_passes(
    suppress: &[String],
    promote: &[String],
    format: LintOutputFormat,
) -> Vec<Box<dyn pcb_zen_core::DiagnosticsPass>> {
    let mut passes: Vec<Box<dyn pcb_zen_core::DiagnosticsPass>> = vec![
        Box::new(pcb_zen_core::FilterHiddenPass),
        Box::new(pcb_zen_core::SuppressPass::new(suppress.to_vec())),
        Box::new(pcb_zen_core::CommentSuppressPass::new()),
    ];

    if !promote.is_empty() {
        passes.push(Box::new(pcb_zen_core::PromotePass::new(promote.to_vec())));
    }

    passes.push(Box::new(pcb_zen_core::AggregatePass));
    passes.push(Box::new(pcb_zen_core::SortPass));

    if matches!(format, LintOutputFormat::Pretty) {
        passes.push(Box::new(pcb_zen::diagnostics::RenderPass));
    }

    passes
}

#[derive(Args, Debug, Default, Clone)]
#[command(about = "Lint Zener designs without writing build artifacts")]
pub struct LintArgs {
    /// .zen file or directory to lint. Defaults to current directory.
    #[arg(value_name = "PATH", value_hint = clap::ValueHint::AnyPath)]
    pub path: Option<PathBuf>,

    #[arg(long = "config", value_name = "KEY=VALUE", help = CONFIG_ARG_HELP)]
    pub config: Vec<String>,

    /// Output format for diagnostics
    #[arg(short = 'f', long = "format", value_enum, default_value_t = LintOutputFormat::Pretty)]
    pub format: LintOutputFormat,

    /// Write lint diagnostics as JSON to PATH, or '-' for stdout
    #[arg(long = "output", value_name = "PATH", value_hint = clap::ValueHint::AnyPath)]
    pub output: Option<PathBuf>,

    /// Disable network access (offline mode) - only use vendored dependencies
    #[arg(long = "offline")]
    pub offline: bool,

    /// Set lint level to deny (treat as error). Use 'warnings' for all warnings
    #[arg(short = 'D', long = "deny", value_name = "LINT")]
    pub deny: Vec<String>,

    /// Suppress diagnostics by kind or severity
    #[arg(short = 'S', long = "suppress", value_name = "KIND")]
    pub suppress: Vec<String>,

    /// Promote diagnostics from advice to warning (e.g. -W style)
    #[arg(short = 'W', long = "warn", value_name = "KIND")]
    pub warn: Vec<String>,

    /// Require that pcb.toml is up-to-date and verify pcb.sum if it exists
    #[arg(long)]
    pub locked: bool,

    /// Lint stage: schematic (default) or layout/manufacturing checks
    #[arg(long, value_enum, default_value_t = LintStageArg::Schematic)]
    pub stage: LintStageArg,

    /// Lint profile name (built-in: default, strict) or pcb-lint.toml in workspace root
    #[arg(long, default_value = "default")]
    pub profile: String,

    /// Also run deferred TestBench checks as lint diagnostics
    #[arg(long = "include-testbench")]
    pub include_testbench: bool,
}

fn workspace_relative_path(path: &Path, workspace_root: &Path) -> String {
    path.strip_prefix(workspace_root)
        .unwrap_or(path)
        .display()
        .to_string()
}

fn diagnostics_report_for_file(
    source_file: String,
    diagnostics: &Diagnostics,
) -> Vec<pcb_zen_core::DiagnosticReport> {
    pcb_zen_core::DiagnosticsReport::from_diagnostics(diagnostics, &source_file)
        .files
        .remove(&source_file)
        .unwrap_or_default()
}

fn write_diagnostics_report(
    output_path: &Path,
    report: &BTreeMap<String, Vec<pcb_zen_core::DiagnosticReport>>,
) -> Result<()> {
    let json = serde_json::to_string_pretty(report).context("Failed to serialize diagnostics")?;

    if output_path == Path::new("-") {
        println!("{json}");
        return Ok(());
    }

    std::fs::write(output_path, json)
        .with_context(|| format!("Failed to write diagnostics to {}", output_path.display()))
}

pub fn execute(args: LintArgs) -> Result<()> {
    let mut has_errors = false;

    if !args.config.is_empty() {
        let Some(path) = args.path.as_deref() else {
            anyhow::bail!("--config requires a single .zen file target");
        };

        if path.is_dir() {
            anyhow::bail!("--config requires a single .zen file target");
        }

        file_walker::require_zen_file(path)?;
    }

    let config_inputs = parse_config_overrides(&args.config)?;
    let resolution = crate::resolve::resolve(args.path.as_deref(), args.offline, args.locked)?;
    let workspace_root = resolution.workspace_info.root.clone();

    let zen_files =
        file_walker::collect_workspace_zen_files(args.path.as_deref(), &resolution.workspace_info)?;

    let eval_state = LintEvalState::new(resolution);
    let deny_warnings = args.deny.contains(&"warnings".to_string());
    let mut has_warnings = false;
    let mut diagnostics_report = BTreeMap::new();

    let mut profile = pcb_lint::LintProfile::load_workspace(&workspace_root);
    if args.profile == "strict" {
        profile = pcb_lint::LintProfile::strict();
    }
    profile.stage = match args.stage {
        LintStageArg::Schematic => pcb_lint::LintStage::Schematic,
        LintStageArg::Layout => pcb_lint::LintStage::Layout,
    };
    profile.include_testbench = args.include_testbench;
    let run_options = LintRunOptions {
        stage: args.stage.clone(),
        profile,
        include_testbench: args.include_testbench,
    };

    let mut all_diagnostics = Diagnostics::default();

    for zen_path in &zen_files {
        let passes = create_lint_passes(&args.suppress, &args.warn, args.format.clone());
        let lint_result = eval_state.lint_file(
            zen_path,
            config_inputs.clone(),
            passes,
            &run_options,
            deny_warnings,
            &mut has_errors,
            &mut has_warnings,
        );

        if args.output.is_some() || matches!(args.format, LintOutputFormat::Json) {
            let source_file = workspace_relative_path(zen_path, &workspace_root);
            diagnostics_report.insert(
                source_file.clone(),
                diagnostics_report_for_file(source_file, &lint_result.diagnostics),
            );
        }

        all_diagnostics
            .diagnostics
            .extend(lint_result.diagnostics.diagnostics);
    }

    let output_path = args.output.as_deref().or_else(|| {
        if matches!(args.format, LintOutputFormat::Json) {
            Some(Path::new("-"))
        } else {
            None
        }
    });

    if let Some(output_path) = output_path {
        write_diagnostics_report(output_path, &diagnostics_report)?;
    }

    if matches!(args.format, LintOutputFormat::Sarif) {
        let sarif_path = args
            .output
            .as_deref()
            .unwrap_or(Path::new("pcb-lint.sarif"));
        pcb_lint::write_sarif(sarif_path, &all_diagnostics, "pcb-lint")?;
    }

    if has_errors {
        anyhow::bail!("Lint failed with errors");
    }

    if !has_errors && !has_warnings {
        eprintln!(
            "{} Lint passed ({} file(s))",
            pcb_ui::icons::success(),
            zen_files.len()
        );
    }

    Ok(())
}
