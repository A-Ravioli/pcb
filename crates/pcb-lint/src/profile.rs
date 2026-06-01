use std::collections::HashMap;
use std::path::Path;

use globset::{Glob, GlobMatcher};
use serde::Deserialize;
use starlark::errors::EvalSeverity;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LintStage {
    #[default]
    Schematic,
    Layout,
}

#[derive(Debug, Clone)]
pub struct SeverityOverride {
    matchers: Vec<GlobMatcher>,
    severity: EvalSeverity,
}

impl SeverityOverride {
    pub fn matches(&self, kind: &str) -> bool {
        self.matchers.iter().any(|matcher| matcher.is_match(kind))
    }
}

#[derive(Debug, Clone, Default)]
pub struct LintProfile {
    pub name: String,
    pub stage: LintStage,
    pub severity_overrides: Vec<SeverityOverride>,
    pub allowed_rails: Vec<String>,
    pub include_testbench: bool,
}

impl LintProfile {
    pub fn default_profile() -> Self {
        Self {
            name: "default".to_string(),
            ..Self::default()
        }
    }

    pub fn strict() -> Self {
        let mut profile = Self::default_profile();
        profile.name = "strict".to_string();
        profile.severity_overrides.push(SeverityOverride {
            matchers: vec![Glob::new("electrical.*")
                .expect("valid glob")
                .compile_matcher()],
            severity: EvalSeverity::Error,
        });
        profile.severity_overrides.push(SeverityOverride {
            matchers: vec![Glob::new("topology.*")
                .expect("valid glob")
                .compile_matcher()],
            severity: EvalSeverity::Warning,
        });
        profile
    }

    pub fn severity_for(&self, rule_id: &str, default: EvalSeverity) -> EvalSeverity {
        for override_ in &self.severity_overrides {
            if override_.matches(rule_id) {
                return override_.severity;
            }
        }
        default
    }

    pub fn load_workspace(workspace_root: &Path) -> Self {
        let path = workspace_root.join("pcb-lint.toml");
        if !path.exists() {
            return Self::default_profile();
        }
        match std::fs::read_to_string(&path) {
            Ok(contents) => LintProfileFile::parse(&contents)
                .map(|file| file.into_profile())
                .unwrap_or_else(|_| Self::default_profile()),
            Err(_) => Self::default_profile(),
        }
    }
}

#[derive(Debug, Deserialize, Default)]
struct LintProfileFile {
    profile: Option<ProfileSection>,
    severity: Option<HashMap<String, String>>,
}

#[derive(Debug, Deserialize, Default)]
struct ProfileSection {
    extends: Option<String>,
}

impl LintProfileFile {
    fn parse(contents: &str) -> anyhow::Result<Self> {
        Ok(toml::from_str(contents)?)
    }

    fn into_profile(self) -> LintProfile {
        let base = match self.profile.as_ref().and_then(|p| p.extends.as_deref()) {
            Some("strict") => LintProfile::strict(),
            Some("production") => LintProfile::strict(),
            _ => LintProfile::default_profile(),
        };

        let mut profile = base;
        if let Some(severity) = self.severity {
            for (pattern, level) in severity {
                if let Some(severity) = parse_severity(&level) {
                    if let Ok(glob) = Glob::new(&pattern) {
                        profile.severity_overrides.push(SeverityOverride {
                            matchers: vec![glob.compile_matcher()],
                            severity,
                        });
                    }
                }
            }
        }
        profile
    }
}

fn parse_severity(level: &str) -> Option<EvalSeverity> {
    match level {
        "error" => Some(EvalSeverity::Error),
        "warning" => Some(EvalSeverity::Warning),
        "advice" => Some(EvalSeverity::Advice),
        _ => None,
    }
}
