namespace Plain

/-- Twice a number. -/
def double (n : Nat) : Nat := n + n

/-- Doubling adds the number to itself. -/
theorem double_eq (n : Nat) : double n = n + n := rfl

/-- Doubling is monotone. -/
theorem double_le {a b : Nat} (h : a ≤ b) : double a ≤ double b := Nat.add_le_add h h

theorem step (n : Nat) : n ≤ n + 1 := Nat.le_succ n

private theorem unusedHelper (n : Nat) : n = n := rfl

private theorem aux : 1 = 1 := rfl

end Plain
