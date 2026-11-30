//! Streams a lean4export NDJSON file and records a structural hash of every theorem's type, keeping one
//! `u64` per name, level and expression. Used for the project and for all of Mathlib, so both sides hash
//! the same way: from name strings, never from file-local indices.

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::borrow::Cow;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::Path;

/// Version of the hash scheme, shared with `src/lean/TypeHash.lean`. Bump it whenever either changes how a type is
/// hashed: it is part of the cached Mathlib index's file name, so an index from another scheme is never reused.
pub const INDEX_VERSION: u32 = 1;

// shortcut: level params hash by name, so duplicates differing only in universe names are missed; upgrade by
// normalizing params by position per declaration if the vp-vnp run shows such misses.

pub fn index_theorem_types(path: &Path) -> Result<HashMap<String, u64>> {
    let reader = BufReader::new(File::open(path).with_context(|| format!("opening {}", path.display()))?);
    let mut t = Tables::default();
    let mut out = HashMap::new();
    for (n, line) in reader.lines().enumerate() {
        let line = line?;
        let l: Line = serde_json::from_str(&line).with_context(|| format!("{}:{}", path.display(), n + 1))?;
        if let Some(i) = l.in_ {
            let (pre, part) = match (&l.str_, &l.num) {
                (Some(s), _) => (s.pre, s.str_.to_string()),
                (_, Some(k)) => (k.pre, k.i.to_string()),
                _ => bail!("{}:{}: name without str or num", path.display(), n + 1),
            };
            let h = mix(1, &[t.name_hash(pre), fnv(part.as_bytes())]);
            t.set_name(i, h, pre, part);
        } else if let Some(i) = l.il {
            let h = if let Some(a) = l.succ {
                mix(11, &[t.level(a)])
            } else if let Some([a, b]) = l.max {
                mix(12, &[t.level(a), t.level(b)])
            } else if let Some([a, b]) = l.imax {
                mix(13, &[t.level(a), t.level(b)])
            } else if let Some(p) = l.param {
                mix(14, &[t.name_hash(p)])
            } else {
                bail!("{}:{}: unknown level", path.display(), n + 1)
            };
            set(&mut t.levels, i, h);
        } else if let Some(i) = l.ie {
            let h = t.expr_hash(&l).with_context(|| format!("{}:{}", path.display(), n + 1))?;
            set(&mut t.exprs, i, h);
        } else if let Some(thm) = l.thm {
            out.insert(t.name_string(thm.name), t.expr(thm.type_));
        }
    }
    Ok(out)
}

pub fn write_index(map: &HashMap<String, u64>, path: &Path) -> Result<()> {
    let mut w = BufWriter::new(File::create(path).with_context(|| format!("creating {}", path.display()))?);
    let mut rows: Vec<_> = map.iter().collect();
    rows.sort();
    for (name, h) in rows {
        writeln!(w, "{name}\t{h}")?;
    }
    w.flush()?;
    Ok(())
}

pub fn read_index(path: &Path) -> Result<HashMap<String, u64>> {
    let reader = BufReader::new(File::open(path).with_context(|| format!("opening {}", path.display()))?);
    let mut out = HashMap::new();
    for line in reader.lines() {
        let line = line?;
        let (name, h) = line.split_once('\t').with_context(|| format!("bad index line in {}", path.display()))?;
        out.insert(name.to_string(), h.parse()?);
    }
    Ok(out)
}

#[derive(Default)]
struct Tables {
    name_hashes: Vec<u64>,
    name_parts: Vec<(u32, String)>,
    levels: Vec<u64>,
    exprs: Vec<u64>,
}

fn set(v: &mut Vec<u64>, i: u32, h: u64) {
    let i = i as usize;
    if v.len() <= i {
        v.resize(i + 1, 0);
    }
    v[i] = h;
}

impl Tables {
    fn set_name(&mut self, i: u32, h: u64, pre: u32, part: String) {
        set(&mut self.name_hashes, i, h);
        let i = i as usize;
        if self.name_parts.len() <= i {
            self.name_parts.resize(i + 1, (0, String::new()));
        }
        self.name_parts[i] = (pre, part);
    }

    /// Index 0 is the anonymous name.
    fn name_hash(&self, i: u32) -> u64 {
        if i == 0 {
            0
        } else {
            self.name_hashes[i as usize]
        }
    }

    fn name_string(&self, mut i: u32) -> String {
        let mut parts = Vec::new();
        while i != 0 {
            let (pre, part) = &self.name_parts[i as usize];
            parts.push(part.as_str());
            i = *pre;
        }
        parts.reverse();
        parts.join(".")
    }

    /// Index 0 is level zero.
    fn level(&self, i: u32) -> u64 {
        if i == 0 {
            10
        } else {
            self.levels[i as usize]
        }
    }

    fn expr(&self, i: u32) -> u64 {
        self.exprs[i as usize]
    }

    fn expr_hash(&self, l: &Line) -> Result<u64> {
        Ok(if let Some(k) = l.bvar {
            mix(21, &[k])
        } else if let Some(s) = l.sort {
            mix(22, &[self.level(s)])
        } else if let Some(c) = &l.const_ {
            let mut parts = vec![self.name_hash(c.name)];
            parts.extend(c.us.iter().map(|&u| self.level(u)));
            mix(23, &parts)
        } else if let Some(a) = &l.app {
            mix(24, &[self.expr(a.fn_), self.expr(a.arg)])
        } else if let Some(b) = &l.lam {
            mix(25, &[self.expr(b.type_), self.expr(b.body)])
        } else if let Some(b) = &l.forall_e {
            mix(26, &[self.expr(b.type_), self.expr(b.body)])
        } else if let Some(b) = &l.let_e {
            mix(27, &[self.expr(b.type_), self.expr(b.value), self.expr(b.body)])
        } else if let Some(p) = &l.proj {
            mix(28, &[self.name_hash(p.type_name), p.idx, self.expr(p.struct_)])
        } else if let Some(v) = &l.nat_val {
            mix(29, &[fnv(v.as_bytes())])
        } else if let Some(v) = &l.str_val {
            mix(30, &[fnv(v.as_bytes())])
        } else if let Some(m) = &l.mdata {
            self.expr(m.expr)
        } else {
            bail!("unknown expression")
        })
    }
}

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(FNV_OFFSET, |h, &b| (h ^ b as u64).wrapping_mul(FNV_PRIME))
}

/// Order-sensitive combination of a node tag and its children's hashes; stable across runs and platforms.
fn mix(tag: u64, parts: &[u64]) -> u64 {
    let mut h = fnv(&tag.to_le_bytes());
    for p in parts {
        for b in p.to_le_bytes() {
            h = (h ^ b as u64).wrapping_mul(FNV_PRIME);
        }
    }
    h
}

#[derive(Deserialize)]
struct Line<'a> {
    #[serde(rename = "in")]
    in_: Option<u32>,
    il: Option<u32>,
    ie: Option<u32>,
    #[serde(rename = "str", borrow)]
    str_: Option<StrName<'a>>,
    num: Option<NumName>,
    succ: Option<u32>,
    max: Option<[u32; 2]>,
    imax: Option<[u32; 2]>,
    param: Option<u32>,
    bvar: Option<u64>,
    sort: Option<u32>,
    #[serde(rename = "const")]
    const_: Option<ConstE>,
    app: Option<AppE>,
    lam: Option<BinderE>,
    #[serde(rename = "forallE")]
    forall_e: Option<BinderE>,
    #[serde(rename = "letE")]
    let_e: Option<LetE>,
    proj: Option<ProjE>,
    #[serde(rename = "natVal", borrow)]
    nat_val: Option<Cow<'a, str>>,
    #[serde(rename = "strVal", borrow)]
    str_val: Option<Cow<'a, str>>,
    mdata: Option<MdataE>,
    thm: Option<ThmD>,
}

#[derive(Deserialize)]
struct StrName<'a> {
    pre: u32,
    #[serde(rename = "str", borrow)]
    str_: Cow<'a, str>,
}

#[derive(Deserialize)]
struct NumName {
    pre: u32,
    i: u64,
}

#[derive(Deserialize)]
struct ConstE {
    name: u32,
    us: Vec<u32>,
}

#[derive(Deserialize)]
struct AppE {
    #[serde(rename = "fn")]
    fn_: u32,
    arg: u32,
}

#[derive(Deserialize)]
struct BinderE {
    #[serde(rename = "type")]
    type_: u32,
    body: u32,
}

#[derive(Deserialize)]
struct LetE {
    #[serde(rename = "type")]
    type_: u32,
    value: u32,
    body: u32,
}

#[derive(Deserialize)]
struct ProjE {
    #[serde(rename = "typeName")]
    type_name: u32,
    idx: u64,
    #[serde(rename = "struct")]
    struct_: u32,
}

#[derive(Deserialize)]
struct MdataE {
    expr: u32,
}

#[derive(Deserialize)]
struct ThmD {
    name: u32,
    #[serde(rename = "type")]
    type_: u32,
}
