use anyhow::Result;
use clap::{Args, Parser, Subcommand};
use lean_audit::cli::{analyze, summary, write_whole, AnalyzeArgs};
use lean_audit::model::Audit;
use lean_audit::prepare::prepare;
use lean_audit::project::load_project;
use lean_audit::report::render;
use std::path::PathBuf;

#[derive(Parser)]
#[command(version, about = "Audit a compiled Lean development against its paper, without an LLM")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Args)]
struct PaperArgs {
    /// The paper as PDF.
    #[arg(long, conflicts_with = "paper_text")]
    paper: Option<PathBuf>,
    /// The paper as text, pages separated by form feeds.
    #[arg(long)]
    paper_text: Option<PathBuf>,
    /// Score the audit against an answer key (TOML).
    #[arg(long)]
    answer_key: Option<PathBuf>,
    /// Re-check every exported declaration with nanoda's kernel.
    #[arg(long)]
    recheck: bool,
}

#[derive(Subcommand)]
enum Cmd {
    /// Build the project and write its kernel export (needs elan).
    Prepare {
        dir: PathBuf,
        /// A main theorem to audit (repeatable). Default: the Comparator file's, else every public theorem no other
        /// declaration of the project uses.
        #[arg(long = "theorem", value_name = "NAME")]
        theorems: Vec<String>,
        /// Also hash every Mathlib theorem's type for duplicate detection (cached per Mathlib revision).
        #[arg(long)]
        mathlib_index: bool,
        /// Cap Lean's threads and Lake's parallel modules (each Lean process importing Mathlib needs several GB).
        #[arg(long)]
        lean_threads: Option<usize>,
    },
    /// Analyze a prepared project and write .lake/lean-audit/audit.json.
    Analyze {
        dir: PathBuf,
        /// A main theorem to audit (repeatable). Default: the Comparator file's, else every public theorem no other
        /// declaration of the project uses.
        #[arg(long = "theorem", value_name = "NAME")]
        theorems: Vec<String>,
        #[command(flatten)]
        paper: PaperArgs,
        /// Use this export instead of the one prepare wrote.
        #[arg(long)]
        export: Option<PathBuf>,
        /// Theorem type index of the library (written by prepare --mathlib-index).
        #[arg(long)]
        library_index: Option<PathBuf>,
    },
    /// Render an audit.json as one self-contained HTML file.
    Report {
        audit: PathBuf,
        #[arg(short, long)]
        out: PathBuf,
    },
    /// prepare, analyze, then write .lake/lean-audit/report.html.
    Run {
        dir: PathBuf,
        /// A main theorem to audit (repeatable). Default: the Comparator file's, else every public theorem no other
        /// declaration of the project uses.
        #[arg(long = "theorem", value_name = "NAME")]
        theorems: Vec<String>,
        #[command(flatten)]
        paper: PaperArgs,
        /// Also hash every Mathlib theorem's type for duplicate detection (cached per Mathlib revision).
        #[arg(long)]
        mathlib_index: bool,
        /// Cap Lean's threads and Lake's parallel modules (each Lean process importing Mathlib needs several GB).
        #[arg(long)]
        lean_threads: Option<usize>,
    },
}

fn main() -> Result<()> {
    match Cli::parse().cmd {
        Cmd::Prepare { dir, theorems, mathlib_index, lean_threads } => {
            let out = prepare(&load_project(&dir, &theorems)?, mathlib_index, lean_threads)?;
            println!("export: {}", out.project_export.display());
            if let Some(i) = out.library_index {
                println!("library index: {}", i.display());
            }
        }
        Cmd::Analyze { dir, theorems, paper, export, library_index } => {
            let a = analyze(&AnalyzeArgs {
                dir,
                theorems,
                export,
                paper_pdf: paper.paper,
                paper_text: paper.paper_text,
                library_index,
                answer_key: paper.answer_key,
                recheck: paper.recheck,
            })?;
            print!("{}", summary(&a));
        }
        Cmd::Report { audit, out } => {
            let a: Audit = serde_json::from_str(&std::fs::read_to_string(&audit)?)?;
            write_whole(&out, &render(&a))?;
            println!("report: {}", out.display());
        }
        Cmd::Run { dir, theorems, paper, mathlib_index, lean_threads } => {
            let out = prepare(&load_project(&dir, &theorems)?, mathlib_index, lean_threads)?;
            let a = analyze(&AnalyzeArgs {
                dir,
                theorems,
                export: Some(out.project_export),
                paper_pdf: paper.paper,
                paper_text: paper.paper_text,
                library_index: out.library_index,
                answer_key: paper.answer_key,
                recheck: paper.recheck,
            })?;
            print!("{}", summary(&a));
            let html = a.project.dir.join(".lake/lean-audit/report.html");
            write_whole(&html, &render(&a))?;
            println!("report: {}", html.display());
        }
    }
    Ok(())
}
