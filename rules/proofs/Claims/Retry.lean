import Rules.Funs
open Aeneas Aeneas.Std Result

namespace rules.install.collection

/-- All returning operations on any disk. Finishing immediately returns the
same owner and disk. Otherwise the one retry starts with the disk left by the
failure, its cause and the original publication status. A successful retry
preserves the first cause. A failed retry preserves both, in order, and the
last disk state. The file operations are parameters, including their effects
on an error. This claim makes no progress or durability assumption. -/
def EachAttemptKeepsItsCause : Prop :=
  ∀ (T E A : Type) (ops : Transfer T E A) disk installed,
    (∀ owner done,
      finish ops disk installed = ok (.Ok owner, done) →
      settle ops disk installed = ok (.Ok (owner, none), done)) ∧
    (∀ first later,
      finish ops disk installed = ok (.Err first, later) →
      (∀ owner done,
        retry ops later installed first = ok (.Ok owner, done) →
        settle ops disk installed = ok (.Ok (owner, some first), done)) ∧
      (∀ again done,
        retry ops later installed first = ok (.Err again, done) →
        settle ops disk installed = ok (.Err ⟨first, again⟩, done) ∧
        Failures.into_causes ⟨first, again⟩ = ok (first, again)))

end rules.install.collection
