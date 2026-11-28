//! The claim map: every claim in a column by how far it sits below the main theorems, so a reader sees what rests
//! on what (after the PFR blueprint's dependency graph). With a paper the claims are its numbered statements;
//! without one, the documented theorems the route runs through. The page script draws a claim's edges on hover
//! from `MapData`.

use super::{card_id, View};
use crate::model::{FlagKind, Severity};
use maud::{html, Markup};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

const COL_W: f32 = 176.0;
const NODE_W: f32 = 152.0;
const NODE_H: f32 = 30.0;
/// Each node's hit area is this tall, a phone's touch target; rows are spaced so hit areas never overlap.
const HIT_H: f32 = 44.0;
const ROW_H: f32 = 46.0;
/// Room around the drawing, and above the first row for its hit area.
const PAD: f32 = 12.0;
/// Height of the column captions above the first row.
const CAPTION_H: f32 = 28.0;
/// Longer labels are cut from the front; the full name is in the node's title.
const LABEL_CHARS: usize = 22;

#[derive(Serialize, Default)]
pub struct MapData {
    /// Node key to its top-left corner.
    pub pos: BTreeMap<String, [f32; 2]>,
    /// Node key to the keys it uses.
    pub uses: BTreeMap<String, Vec<String>>,
}

struct Node {
    key: String,
    href: String,
    status: &'static str,
    box_shape: bool,
    order: usize,
}

pub struct ClaimMap {
    placed: Vec<(Node, usize, usize)>,
    off_route: Vec<Node>,
    absent: Vec<(String, String)>,
    pub data: MapData,
    width: f32,
    height: f32,
    cols: usize,
}

/// Worst severity among a claim's flags, as a map status: anything Critical or High is "bad", Medium "check".
fn status_of<'f>(flags: impl Iterator<Item = &'f crate::model::Flag>) -> &'static str {
    match flags.filter(|f| f.kind != FlagKind::NoLeanCounterpart).map(|f| f.severity).min() {
        Some(Severity::Critical | Severity::High) => "bad",
        Some(Severity::Medium) => "check",
        _ => "ok",
    }
}

/// The key when it fits; else its last name component, cut at the end if that is still too long.
fn label(key: &str) -> String {
    if key.chars().count() <= LABEL_CHARS {
        return key.to_string();
    }
    let last = key.rsplit('.').next().unwrap_or(key);
    match last.chars().count() {
        n if n <= LABEL_CHARS => last.to_string(),
        _ => format!("{}…", last.chars().take(LABEL_CHARS - 1).collect::<String>()),
    }
}

impl<'a> View<'a> {
    pub(super) fn claim_map(&self) -> ClaimMap {
        let a = self.a;
        let with_paper = a.paper.is_some();
        let order: HashMap<&str, usize> = a.statements.iter().enumerate().map(|(i, s)| (s.id.as_str(), i)).collect();
        let roots: BTreeSet<&str> = a.project.roots.iter().map(String::as_str).collect();
        let route_nodes: BTreeSet<&str> =
            a.route_edges.iter().flat_map(|(x, y)| [x.as_str(), y.as_str()]).chain(roots.iter().copied()).collect();
        // A declaration's claim: the statement it formalizes (as counterpart, part or proof step), else itself
        // when it is a main theorem, or, without a paper, any node of the route.
        // One declaration can formalize a statement printed twice (introduction and appendix): it stands for both.
        let mut stmt_of: HashMap<&str, Vec<&str>> = HashMap::new();
        for r in &a.alignment {
            for d in r.lean.iter().chain(&r.parts) {
                stmt_of.entry(d.as_str()).or_default().push(r.statement.as_str());
            }
        }
        let key_of = |d: &'a str| -> Vec<&'a str> {
            match stmt_of.get(d) {
                Some(v) if with_paper => v.clone(),
                _ if (with_paper && roots.contains(d)) || (!with_paper && route_nodes.contains(d)) => vec![d],
                _ => Vec::new(),
            }
        };

        // Claim to claim: from each declaration with a claim, through declarations with none, to the first ones that
        // have one (a tagged helper between two statements must not cut the chain).
        let mut succ: HashMap<&str, Vec<&str>> = HashMap::new();
        for (x, y) in &a.route_edges {
            succ.entry(x.as_str()).or_default().push(y.as_str());
        }
        let mut uses: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        let mut keys: BTreeSet<&str> = roots.iter().flat_map(|r| key_of(r)).collect();
        for &from in route_nodes.iter() {
            let kxs = key_of(from);
            if kxs.is_empty() {
                continue;
            }
            keys.extend(&kxs);
            let mut seen = BTreeSet::new();
            let mut stack: Vec<&str> = succ.get(from).cloned().unwrap_or_default();
            while let Some(n) = stack.pop() {
                if !seen.insert(n) {
                    continue;
                }
                let kys = key_of(n);
                if kys.is_empty() {
                    stack.extend(succ.get(n).into_iter().flatten().copied());
                    continue;
                }
                for &ky in &kys {
                    keys.insert(ky);
                    for &kx in kxs.iter().filter(|kx| **kx != ky) {
                        uses.entry(kx).or_default().insert(ky);
                    }
                }
            }
        }
        if with_paper {
            keys.extend(a.alignment.iter().map(|r| r.statement.as_str()));
        }

        let mut depth: HashMap<&str, usize> = HashMap::new();
        let mut queue: VecDeque<&str> = roots.iter().flat_map(|r| key_of(r)).collect();
        for k in &queue {
            depth.insert(k, 0);
        }
        while let Some(k) = queue.pop_front() {
            for &u in uses.get(k).into_iter().flatten() {
                if !depth.contains_key(u) {
                    depth.insert(u, depth[k] + 1);
                    queue.push_back(u);
                }
            }
        }

        let node = |k: &str| {
            let stmt = a.statements.iter().find(|s| s.id == k);
            let flags = match stmt {
                Some(_) => self.flags_by_stmt.get(k),
                None => self.flags_by_decl.get(k),
            };
            Node {
                key: k.to_string(),
                href: match stmt {
                    Some(s) => format!("#{}", card_id(&s.id)),
                    None => format!("#decl/{k}"),
                },
                status: status_of(flags.into_iter().flatten().copied()),
                box_shape: match stmt {
                    Some(s) => s.kind == "Definition",
                    None => self.rec.get(k).is_some_and(|d| d.kind == Some(crate::kernel::DeclKind::Definition)),
                },
                order: order.get(k).copied().unwrap_or(usize::MAX),
            }
        };
        let mut columns: BTreeMap<usize, Vec<Node>> = BTreeMap::new();
        let mut off_route = Vec::new();
        for &k in &keys {
            match depth.get(k) {
                Some(&d) => columns.entry(d).or_default().push(node(k)),
                None => off_route.push(node(k)),
            }
        }
        let mut placed = Vec::new();
        let mut data = MapData::default();
        let mut rows = 0;
        for (d, mut col) in columns {
            col.sort_by(|x, y| (x.order, &x.key).cmp(&(y.order, &y.key)));
            rows = rows.max(col.len());
            for (r, n) in col.into_iter().enumerate() {
                data.pos.insert(n.key.clone(), [PAD + d as f32 * COL_W, PAD + CAPTION_H + r as f32 * ROW_H]);
                placed.push((n, d, r));
            }
        }
        off_route.sort_by(|x, y| (x.order, &x.key).cmp(&(y.order, &y.key)));
        for (k, us) in uses {
            data.uses.insert(k.to_string(), us.into_iter().map(String::from).collect());
        }
        let cols = placed.iter().map(|(_, d, _)| d + 1).max().unwrap_or(1);
        let absent = a
            .statements
            .iter()
            .filter(|s| s.kind != "Display" && !keys.contains(s.id.as_str()))
            .map(|s| (s.id.clone(), format!("#{}", card_id(&s.id))))
            .collect();
        ClaimMap {
            placed,
            off_route,
            absent,
            data,
            width: 2.0 * PAD + (cols - 1) as f32 * COL_W + NODE_W,
            height: 2.0 * PAD + CAPTION_H + (rows.max(1) - 1) as f32 * ROW_H + NODE_H,
            cols,
        }
    }
}

fn pill(n: &Node) -> Markup {
    html! {
        a.pill href=(n.href) data-node=(n.key) data-status=(n.status) title=[(n.key.chars().count() > LABEL_CHARS).then_some(&n.key)] {
            (label(&n.key))
        }
    }
}

pub fn render(m: &ClaimMap) -> Markup {
    html! {
        div.mapframe {
            svg.claimmap viewBox=(format!("0 0 {} {}", m.width, m.height)) width=(m.width) height=(m.height)
                role="group" aria-label="Claims by what they rest on" {
                @for d in 0..m.cols {
                    text.colhead x=(PAD + d as f32 * COL_W + NODE_W / 2.0) y=(PAD + CAPTION_H / 2.0 - 4.0) {
                        @match d { 0 => "Main theorems", 1 => "Used directly", _ => (format!("{d} steps below")) }
                    }
                }
                g.edges {}
                @for (n, d, r) in &m.placed {
                    @let (x, y) = (PAD + *d as f32 * COL_W, PAD + CAPTION_H + *r as f32 * ROW_H);
                    a.node href=(n.href) data-node=(n.key) data-status=(n.status) {
                        @if n.key.chars().count() > LABEL_CHARS { title { (n.key) } }
                        rect.hit x=(x) y=(y - (HIT_H - NODE_H) / 2.0) width=(NODE_W) height=(HIT_H) {}
                        rect.shape x=(x) y=(y) width=(NODE_W) height=(NODE_H) rx=(if n.box_shape { 3.0 } else { NODE_H / 2.0 }) {}
                        text x=(x + NODE_W / 2.0) y=(y + NODE_H / 2.0) { (label(&n.key)) }
                    }
                }
            }
        }
        @if !m.off_route.is_empty() {
            div.maprow {
                h3 { "Not used by the main theorems" }
                p.pills { @for n in &m.off_route { (pill(n)) " " } }
            }
        }
        @if !m.absent.is_empty() {
            div.maprow.absent {
                h3 { "Not formalized" }
                p.pills { @for (id, href) in &m.absent { a.pill href=(href) data-status="absent" { (id) } " " } }
            }
        }
    }
}
