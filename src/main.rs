use anyhow::Result;
use clap::{Args, Parser, Subcommand};
use lean_audit::cli::{analyze, summary, AnalyzeArgs};
use lean_audit::prepare::prepare;
use lean_audit::project::load_project;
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
        /// Also export and index all of Mathlib for duplicate detection (cached per Mathlib revision).
        #[arg(long)]
        mathlib_index: bool,
        /// Cap Lean's threads and Lake's parallel modules (each Lean process importing Mathlib needs several GB).
        #[arg(long)]
        lean_threads: Option<usize>,
    },
    /// Analyze a prepared project and write .lake/lean-audit/audit.json.
    Analyze {
        dir: PathBuf,
        #[command(flatten)]
        paper: PaperArgs,
        /// Use this export instead of the one prepare wrote.
        #[arg(long)]
        export: Option<PathBuf>,
        /// Theorem type index of the library (written by prepare --mathlib-index).
        #[arg(long)]
        library_index: Option<PathBuf>,
    },
    /// prepare, then analyze.
    Run {
        dir: PathBuf,
        #[command(flatten)]
        paper: PaperArgs,
        #[arg(long)]
        mathlib_index: bool,
        #[arg(long)]
        lean_threads: Option<usize>,
    },
}

fn main() -> Result<()> {
    match Cli::parse().cmd {
        Cmd::Prepare { dir, mathlib_index, lean_threads } => {
            let out = prepare(&load_project(&dir)?, mathlib_index, lean_threads)?;
            println!("export: {}", out.project_export.display());
            if let Some(i) = out.library_index {
                println!("library index: {}", i.display());
            }
        }
        Cmd::Analyze { dir, paper, export, library_index } => {
            let a = analyze(&AnalyzeArgs {
                dir,
                export,
                paper_pdf: paper.paper,
                paper_text: paper.paper_text,
                library_index,
                answer_key: paper.answer_key,
                recheck: paper.recheck,
            })?;
            print!("{}", summary(&a));
        }
        Cmd::Run { dir, paper, mathlib_index, lean_threads } => {
            let out = prepare(&load_project(&dir)?, mathlib_index, lean_threads)?;
            let a = analyze(&AnalyzeArgs {
                dir,
                export: Some(out.project_export),
                paper_pdf: paper.paper,
                paper_text: paper.paper_text,
                library_index: out.library_index,
                answer_key: paper.answer_key,
                recheck: paper.recheck,
            })?;
            print!("{}", summary(&a));
        }
    }
    Ok(())
}
