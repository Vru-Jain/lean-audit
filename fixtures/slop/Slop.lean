/-! # Slop fixture: one planted defect per check. -/
namespace Slop

axiom extraAxiom : 1 = 1

def StandingHyp : Prop := ∀ n : Nat, n + 0 = n

/-- **Paper: Lemma lem:base.** "Every natural number equals itself." -/
theorem lem_base (n : Nat) : n = n := rfl

/-- **Paper: Lemma lem:bound.** "The bound holds with constant 16." -/
theorem lem_bound : 14 ≤ 14 := Nat.le_refl 14

/-- **Paper: Lemma lem:quote.** "This sentence is not in the paper at all." -/
theorem lem_quote (n : Nat) : n + 0 = n := Nat.add_zero n

/-- **Paper: Proposition prop:standing.** "Under the standing hypothesis, zero is neutral." -/
theorem prop_standing (h : StandingHyp) (n : Nat) : n + 0 = n := h n

theorem unusedHyp (n : Nat) (h : 5 < n) : n = n := rfl

theorem my_add_comm (a b : Nat) : a + b = b + a := Nat.add_comm a b

theorem usesAxiom : 1 = 1 := extraAxiom

theorem usesNative : 10 < 20 := by native_decide

theorem usesSorry : 2 + 2 = 4 := sorry

theorem etaProof : ∀ a b : Nat, a + b = b + a := Nat.add_comm

theorem deadLemma (n : Nat) : n * 1 = n := Nat.mul_one n

private theorem privateHelper (n : Nat) : n = n := rfl

def matchy : Nat → Nat
  | 0 => 1
  | n + 1 => n

/-- **Paper: Theorem thm:main.** "The main result holds." -/
theorem thm_main : (∀ n : Nat, n = n) ∧ 14 ≤ 14 ∧ (∀ n : Nat, n + 0 = n) ∧ 7 = 7 ∧
    (∀ a b : Nat, a + b = b + a) ∧ 1 = 1 ∧ 10 < 20 ∧ 2 + 2 = 4 ∧ (∀ a b : Nat, a + b = b + a) ∧
    matchy 0 = 1 :=
  ⟨fun n => (lem_base n).trans (privateHelper n), lem_bound, prop_standing (fun n => Nat.add_zero n),
    unusedHyp 7 (by decide), my_add_comm, usesAxiom, usesNative, usesSorry, etaProof, rfl⟩

end Slop
