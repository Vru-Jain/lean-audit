import Plain.Basic

namespace Plain

/-- The main result: doubling a successor never shrinks it. -/
theorem main (n : Nat) : double n ≤ double (n + 1) := double_le (step n)

/-- A second result nothing else uses. -/
theorem side (n : Nat) : double n = 2 * n := by unfold double; omega

end Plain
