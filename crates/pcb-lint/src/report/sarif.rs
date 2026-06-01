use std::path::Path;

use pcb_zen_core::{Diagnostic, Diagnostics};
use serde_json::{json, Value};

pub fn write_sarif(
    output_path: &Path,
    diagnostics: &Diagnostics,
    tool_name: &str,
) -> anyhow::Result<()> {
    let mut results = Vec::new();
    for diag in &diagnostics.diagnostics {
        if diag.suppressed {
            continue;
        }
        results.push(diagnostic_to_sarif_result(diag));
    }

    let report = json!({
        "version": "2.1.0",
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "runs": [{
            "tool": {
                "driver": {
                    "name": tool_name,
                    "informationUri": "https://docs.pcb.new"
                }
            },
            "results": results
        }]
    });

    let json = serde_json::to_string_pretty(&report)?;
    if output_path == Path::new("-") {
        println!("{json}");
    } else {
        std::fs::write(output_path, json)?;
    }
    Ok(())
}

fn diagnostic_to_sarif_result(diag: &Diagnostic) -> Value {
    let rule_id = pcb_zen_core::diagnostics::diagnostic_kind(diag).unwrap_or_else(|| "pcb.lint".to_string());
    let level = match diag.severity {
        starlark::errors::EvalSeverity::Error => "error",
        starlark::errors::EvalSeverity::Warning => "warning",
        starlark::errors::EvalSeverity::Advice => "note",
        starlark::errors::EvalSeverity::Disabled => "none",
    };

    let mut result = json!({
        "ruleId": rule_id,
        "level": level,
        "message": {
            "text": diag.body
        }
    });

    if let Some(span) = &diag.span {
        result["locations"] = json!([{
            "physicalLocation": {
                "artifactLocation": {
                    "uri": diag.path
                },
                "region": {
                    "startLine": span.begin.line + 1,
                    "startColumn": span.begin.column + 1,
                    "endLine": span.end.line + 1,
                    "endColumn": span.end.column + 1
                }
            }
        }]);
    }

    result
}
