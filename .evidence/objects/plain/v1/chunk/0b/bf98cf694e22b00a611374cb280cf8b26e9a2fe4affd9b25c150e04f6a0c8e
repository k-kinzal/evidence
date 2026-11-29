//! Render a client graph report for the command line.

use std::io::Write as _;

use anyhow::Result;
use evidence_client::GraphReport;
use serde_json::{Value, json};

use crate::output::Out;
use crate::warn_line;

pub(crate) fn render(report: &GraphReport, out: Out) -> Result<()> {
    for warning in &report.warnings {
        warn_line!("warning: {warning}");
    }
    if out.json {
        return out.emit("graph", &report);
    }
    let GraphReport {
        nodes,
        edges,
        result: table,
        ..
    } = report;
    let mut stdout = std::io::stdout().lock();
    if table.is_none() || !nodes.is_empty() {
        writeln!(stdout, "digraph evidence {{")?;
        for node in nodes {
            writeln!(
                stdout,
                "  {} [label={}];",
                json!(node.id),
                json!(format!("{}: {}", node.labels[0], node.id))
            )?;
        }
        for edge in edges {
            writeln!(
                stdout,
                "  {} -> {} [label={}];",
                json!(edge.endpoints[0]),
                json!(edge.endpoints[1]),
                json!(edge.labels[0])
            )?;
        }
        writeln!(stdout, "}}")?;
    } else if let Some(table) = table {
        writeln!(stdout, "{}", table.columns.join("\t"))?;
        for row in &table.rows {
            let cells: Vec<_> = row.iter().map(Value::to_string).collect();
            writeln!(stdout, "{}", cells.join("\t"))?;
        }
    }
    Ok(())
}
