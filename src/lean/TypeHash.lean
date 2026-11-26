/-
Writes `name<TAB>hash` for every theorem in the environment of the given modules. The hash is the one
src/hashidx.rs computes from a lean4export file, node for node: FNV-1a over name strings, binder names and
binder info ignored, metadata skipped. Each theorem is hashed on its own, so memory stays at what importing
the modules takes; exporting all of Mathlib through lean4export does not fit in 16 GB.

Usage: typehash <out-file> <module>...
-/
import Lean
open Lean

def fnvOffset : UInt64 := 0xcbf29ce484222325
def fnvPrime : UInt64 := 0x100000001b3

@[inline] def step (h b : UInt64) : UInt64 := (h ^^^ (b &&& 0xff)) * fnvPrime

/-- The eight little-endian bytes of `x`. -/
def absorb (h x : UInt64) : UInt64 := Id.run do
  let mut h := h
  for i in [0:8] do
    h := step h (x >>> (8 * i).toUInt64)
  return h

def fnvStr (s : String) : UInt64 := s.toUTF8.data.foldl (fun h b => step h b.toUInt64) fnvOffset

def mix (tag : UInt64) (parts : Array UInt64) : UInt64 := parts.foldl absorb (absorb fnvOffset tag)

def nameHash : Name → UInt64
  | .anonymous => 0
  | .str p s => mix 1 #[nameHash p, fnvStr s]
  | .num p i => mix 1 #[nameHash p, fnvStr (toString i)]

def levelHash : Level → UInt64
  | .zero => 10
  | .succ l => mix 11 #[levelHash l]
  | .max a b => mix 12 #[levelHash a, levelHash b]
  | .imax a b => mix 13 #[levelHash a, levelHash b]
  | .param n => mix 14 #[nameHash n]
  | .mvar _ => 0

partial def exprHash (e : Expr) : StateM (Std.HashMap Expr UInt64) UInt64 := do
  if let some h := (← get)[e]? then return h
  let h ← match e with
    | .bvar i => pure (mix 21 #[i.toUInt64])
    | .sort l => pure (mix 22 #[levelHash l])
    | .const n us => pure (mix 23 (#[nameHash n] ++ (us.map levelHash).toArray))
    | .app f a => do pure (mix 24 #[← exprHash f, ← exprHash a])
    | .lam _ t b _ => do pure (mix 25 #[← exprHash t, ← exprHash b])
    | .forallE _ t b _ => do pure (mix 26 #[← exprHash t, ← exprHash b])
    | .letE _ t v b _ => do pure (mix 27 #[← exprHash t, ← exprHash v, ← exprHash b])
    | .proj s i x => do pure (mix 28 #[nameHash s, i.toUInt64, ← exprHash x])
    | .lit (.natVal n) => pure (mix 29 #[fnvStr (toString n)])
    | .lit (.strVal s) => pure (mix 30 #[fnvStr s])
    | .mdata _ x => exprHash x
    | .fvar _ | .mvar _ => pure 0
  modify (·.insert e h)
  return h

def main (args : List String) : IO UInt32 := do
  let out :: mods := args
    | IO.eprintln "usage: typehash <out-file> <module>..."; return 2
  initSearchPath (← findSysroot)
  let env ← importModules (mods.toArray.map fun m => { module := m.toName }) {}
  IO.FS.withFile out .write fun h => do
    for (n, c) in env.constants.toList do
      if let .thmInfo v := c then
        if !n.isInternal then
          h.putStrLn s!"{n.toString (escape := false)}\t{Id.run ((exprHash v.type).run' {})}"
  return 0
