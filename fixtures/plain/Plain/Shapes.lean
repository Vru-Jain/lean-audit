import Plain.Basic

namespace Plain

/-- Absolute value of an integer, written `|a|` as Mathlib writes it. -/
macro:max atomic("|" noWs) a:term noWs "|" : term => `(Int.natAbs $a)

/-- The conclusion's line starts with a bar. -/
theorem natAbs_two (a : Int) (h : a = 2) :
    |a| ≤ 2 := by subst h; decide

/-- A point. -/
structure Pt where
  x : Nat
  y : Nat

/-- A weight, used only inside a constructor's type. -/
def Weight : Type := Nat

inductive Box where
  | mk (w : Weight) : Box

/-- Boxes exist. -/
theorem box_exists : Nonempty Box := ⟨Box.mk (0 : Nat)⟩

opaque secret : Nat

def fastId (n : Nat) : Nat := n

@[implemented_by fastId]
def slowId (n : Nat) : Nat := n

def slowId2 (n : Nat) : Nat := n

attribute [implemented_by fastId] slowId2

@[extern "lean_audit_ext"]
def extFn (n : Nat) : Nat := n

private theorem aux : 2 = 2 := rfl

/-- Uses an opaque constant, both swapped definitions, the external one and a field. -/
theorem uses_all : secret = secret ∧ slowId 1 = 1 ∧ slowId2 1 = 1 ∧ extFn 1 = 1 ∧ Pt.x ⟨1, 2⟩ = 1 ∧ 2 = 2 :=
  ⟨rfl, rfl, rfl, rfl, rfl, aux⟩

end Plain
