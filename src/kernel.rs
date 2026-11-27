//! Reads a lean4export NDJSON file through nanoda_lib and copies what the audit needs into owned
//! records, so nothing outside this module depends on nanoda's types or lifetimes.

use anyhow::{anyhow, Result};
use nanoda_lib::env::{Declar, EnvLimit};
use nanoda_lib::expr::Expr;
use nanoda_lib::level::Level;
use nanoda_lib::name::Name;
use nanoda_lib::tc::TypeChecker;
use nanoda_lib::util::{Config, ExprPtr, NamePtr, TcCtx};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeclKind {
    Axiom,
    Quot,
    Theorem,
    Definition,
    Opaque,
    Inductive,
    Constructor,
    Recursor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Use {
    Used,
    Unused,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Binder {
    pub name: String,
    pub used: Use,
    pub is_prop: Option<bool>,
    /// Head constant of the binder's type, e.g. `Slop.StandingHyp` for `(h : StandingHyp)`.
    pub type_head: Option<String>,
}

impl Binder {
    /// Unused, and the author meant it to be used: not an instance argument nobody named (hygienic name), not
    /// marked unused on purpose with a leading underscore.
    pub fn unused_by_mistake(&self) -> bool {
        self.used == Use::Unused && !self.name.starts_with('_') && !self.name.contains("._hyg")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KDecl {
    pub name: String,
    pub kind: DeclKind,
    pub uparams: usize,
    pub type_consts: BTreeSet<String>,
    pub value_consts: BTreeSet<String>,
    pub type_nat_lits: BTreeSet<u64>,
    pub value_size: u64,
    /// The type ends, after its Pi binders, in `Prop`: a proposition or a predicate.
    pub returns_prop: bool,
    /// Leading binders of a theorem's type, matched against its proof's leading lambdas.
    pub binders: Vec<Binder>,
}

pub fn load_export(path: &Path) -> Result<Vec<KDecl>> {
    let cfg: Config = serde_json::from_value(serde_json::json!({
        "export_file_path": path,
        "unsafe_permit_all_axioms": true,
        "unpermitted_axiom_hard_error": false,
        "nat_extension": true,
        "string_extension": true,
        "print_axioms": false
    }))?;
    let (ef, _skipped) = cfg.to_export_file().map_err(|e| anyhow!("reading {}: {e}", path.display()))?;
    let declars: Vec<Declar> = ef.declars.values().cloned().collect();
    Ok(ef.with_ctx(|ctx| {
        let mut names = NameCache::default();
        let mut out: Vec<KDecl> = declars.iter().map(|d| summarize(ctx, &mut names, d)).collect();
        for (d, k) in declars.iter().zip(out.iter_mut()) {
            if k.binders.iter().any(|b| b.used == Use::Unused) {
                mark_props(ctx, &ef, d, &mut k.binders);
            }
        }
        out
    }))
}

#[derive(Default)]
struct NameCache<'t>(HashMap<NamePtr<'t>, String>);

impl<'t> NameCache<'t> {
    fn get<'p>(&mut self, ctx: &TcCtx<'t, 'p>, n: NamePtr<'t>) -> String {
        if let Some(s) = self.0.get(&n) {
            return s.clone();
        }
        let mut parts = Vec::new();
        let mut cur = n;
        loop {
            match ctx.read_name(cur) {
                Name::Anon => break,
                Name::Str(pre, s, _) => {
                    parts.push(ctx.read_string(s).to_string());
                    cur = pre;
                }
                Name::Num(pre, k, _) => {
                    parts.push(k.to_string());
                    cur = pre;
                }
            }
        }
        parts.reverse();
        let s = parts.join(".");
        self.0.insert(n, s.clone());
        s
    }
}

fn kind_of(d: &Declar) -> DeclKind {
    match d {
        Declar::Axiom { .. } => DeclKind::Axiom,
        Declar::Quot { .. } => DeclKind::Quot,
        Declar::Theorem { .. } => DeclKind::Theorem,
        Declar::Definition { .. } => DeclKind::Definition,
        Declar::Opaque { .. } => DeclKind::Opaque,
        Declar::Inductive(_) => DeclKind::Inductive,
        Declar::Constructor(_) => DeclKind::Constructor,
        Declar::Recursor(_) => DeclKind::Recursor,
    }
}

fn value_of<'p>(d: &Declar<'p>) -> Option<ExprPtr<'p>> {
    match d {
        Declar::Theorem { val, .. } | Declar::Definition { val, .. } | Declar::Opaque { val, .. } => Some(*val),
        _ => None,
    }
}

fn summarize<'t, 'p: 't>(ctx: &mut TcCtx<'t, 'p>, names: &mut NameCache<'t>, d: &Declar<'p>) -> KDecl {
    let info = d.info();
    let mut type_consts = BTreeSet::new();
    let mut type_nat_lits = BTreeSet::new();
    walk(ctx, info.ty, |e| match e {
        Expr::Const { name, .. } => drop(type_consts.insert(names.get(ctx, *name))),
        Expr::Proj { ty_name, .. } => drop(type_consts.insert(names.get(ctx, *ty_name))),
        Expr::NatLit { ptr, .. } => {
            if let Some(n) = ctx.read_bignum(*ptr).and_then(|b| u64::try_from(b).ok()) {
                type_nat_lits.insert(n);
            }
        }
        _ => {}
    });
    let mut value_consts = BTreeSet::new();
    let value_size = value_of(d).map_or(0, |v| {
        walk(ctx, v, |e| match e {
            Expr::Const { name, .. } => drop(value_consts.insert(names.get(ctx, *name))),
            Expr::Proj { ty_name, .. } => drop(value_consts.insert(names.get(ctx, *ty_name))),
            _ => {}
        })
    });
    let binders = match d {
        Declar::Theorem { val, .. } => binder_uses(ctx, names, info.ty, *val),
        _ => Vec::new(),
    };
    KDecl {
        name: names.get(ctx, info.name),
        kind: kind_of(d),
        uparams: ctx.read_levels(info.uparams).len(),
        type_consts,
        value_consts,
        type_nat_lits,
        value_size,
        returns_prop: returns_prop(ctx, info.ty),
        binders,
    }
}

fn returns_prop<'t, 'p: 't>(ctx: &TcCtx<'t, 'p>, ty: ExprPtr<'t>) -> bool {
    let mut t = ty;
    loop {
        match ctx.read_expr(t) {
            Expr::Pi { body, .. } => t = body,
            Expr::Sort { level, .. } => return matches!(ctx.read_level(level), Level::Zero),
            _ => return false,
        }
    }
}

/// Visits every distinct node of the DAG under `root` once; returns the number of distinct nodes.
fn walk<'t, 'p: 't>(ctx: &TcCtx<'t, 'p>, root: ExprPtr<'t>, mut f: impl FnMut(&Expr<'t>)) -> u64 {
    let mut seen = HashSet::new();
    let mut stack = vec![root];
    while let Some(p) = stack.pop() {
        if !seen.insert(p) {
            continue;
        }
        let e = ctx.read_expr(p);
        f(&e);
        stack.extend(children(&e));
    }
    seen.len() as u64
}

fn children<'t>(e: &Expr<'t>) -> Vec<ExprPtr<'t>> {
    match *e {
        Expr::App { fun, arg, .. } => vec![fun, arg],
        Expr::Pi { binder_type, body, .. } | Expr::Lambda { binder_type, body, .. } => vec![binder_type, body],
        Expr::Let { binder_type, val, body, .. } => vec![binder_type, val, body],
        Expr::Proj { structure, .. } => vec![structure],
        _ => Vec::new(),
    }
}

fn loose_bvars(e: &Expr) -> u16 {
    match *e {
        Expr::Var { dbj_idx, .. } => dbj_idx + 1,
        Expr::App { num_loose_bvars, .. }
        | Expr::Pi { num_loose_bvars, .. }
        | Expr::Lambda { num_loose_bvars, .. }
        | Expr::Let { num_loose_bvars, .. }
        | Expr::Proj { num_loose_bvars, .. } => num_loose_bvars,
        _ => 0,
    }
}

/// Whether de Bruijn variable `idx` (relative to `root`) occurs in `root`.
fn has_var<'t, 'p: 't>(ctx: &TcCtx<'t, 'p>, root: ExprPtr<'t>, idx: u16) -> bool {
    let mut seen = HashSet::new();
    let mut stack = vec![(root, idx)];
    while let Some((p, i)) = stack.pop() {
        if !seen.insert((p, i)) {
            continue;
        }
        let e = ctx.read_expr(p);
        if loose_bvars(&e) <= i {
            continue;
        }
        match e {
            Expr::Var { dbj_idx, .. } => {
                if dbj_idx == i {
                    return true;
                }
            }
            Expr::App { fun, arg, .. } => stack.extend([(fun, i), (arg, i)]),
            Expr::Pi { binder_type, body, .. } | Expr::Lambda { binder_type, body, .. } => {
                stack.extend([(binder_type, i), (body, i + 1)])
            }
            Expr::Let { binder_type, val, body, .. } => stack.extend([(binder_type, i), (val, i), (body, i + 1)]),
            Expr::Proj { structure, .. } => stack.push((structure, i)),
            _ => {}
        }
    }
    false
}

/// Walks the type's leading Pi binders in step with the proof's leading lambdas. When the proof runs out of
/// lambdas first (an eta-reduced proof, say), the remaining binders are `Unknown`.
fn binder_uses<'t, 'p: 't>(
    ctx: &TcCtx<'t, 'p>,
    names: &mut NameCache<'t>,
    ty: ExprPtr<'t>,
    val: ExprPtr<'t>,
) -> Vec<Binder> {
    let mut out = Vec::new();
    let mut t = ty;
    let mut v = Some(val);
    while let Expr::Pi { binder_name, binder_type, body, .. } = ctx.read_expr(t) {
        let used = match v.map(|v| ctx.read_expr(v)) {
            Some(Expr::Lambda { body: vb, .. }) => {
                v = Some(vb);
                if has_var(ctx, vb, 0) {
                    Use::Used
                } else {
                    Use::Unused
                }
            }
            _ => {
                v = None;
                Use::Unknown
            }
        };
        let type_head = match ctx.read_expr(ctx.unfold_apps_fun(binder_type)) {
            Expr::Const { name, .. } => Some(names.get(ctx, name)),
            _ => None,
        };
        out.push(Binder { name: names.get(ctx, binder_name), used, is_prop: None, type_head });
        t = body;
    }
    out
}

/// Fills `is_prop` for unused binders by inferring the sort of each binder type under its telescope with
/// nanoda's type checker. A failure leaves `None`.
fn mark_props<'t, 'p: 't>(
    ctx: &mut TcCtx<'t, 'p>,
    ef: &'t nanoda_lib::util::ExportFile<'p>,
    d: &Declar<'p>,
    binders: &mut [Binder],
) {
    let info = *d.info();
    let mut types = Vec::with_capacity(binders.len());
    let mut t: ExprPtr<'t> = info.ty;
    for _ in 0..binders.len() {
        match ctx.read_expr(t) {
            Expr::Pi { binder_name, binder_style, binder_type, body, .. } => {
                types.push(binder_type);
                let local = ctx.mk_unique(binder_name, binder_style, binder_type);
                t = ctx.inst(body, &[local]);
            }
            _ => break,
        }
    }
    let env = ef.new_env(EnvLimit::ByName(info.name));
    let mut tc = TypeChecker::new(ctx, &env, Some(info));
    for (b, ty) in binders.iter_mut().zip(types) {
        if b.used == Use::Unused {
            b.is_prop = catch_unwind(AssertUnwindSafe(|| tc.is_prop(ty).0)).ok();
        }
    }
}

/// Re-checks every declaration of the export with nanoda's kernel. nanoda reports errors by panicking.
pub fn recheck_export(path: &Path) -> Result<()> {
    let cfg: Config = serde_json::from_value(serde_json::json!({
        "export_file_path": path,
        "permitted_axioms": ["propext", "Classical.choice", "Quot.sound", "Lean.trustCompiler"],
        "unpermitted_axiom_hard_error": false,
        "nat_extension": true,
        "string_extension": true,
        "print_axioms": false
    }))?;
    let (ef, _skipped) = cfg.to_export_file().map_err(|e| anyhow!("reading {}: {e}", path.display()))?;
    catch_unwind(AssertUnwindSafe(|| ef.check_all_declars()))
        .map_err(|_| anyhow!("nanoda rejected a declaration in {}", path.display()))
}
