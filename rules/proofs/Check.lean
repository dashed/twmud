import Lean
open Lean

/-! Says of each theorem that it is there, that it proves a claim of `Claims/` and what it rests on:

    lean --run Check.lean (proved|refuted) MODULE,.. rules::table::get_gives_what_is_there ..

It prints a line for each, as conformance/evidence.tsv has them, and fails if anything is not as it
should be. It looks into the files that Lean wrote, and not at what Lean said while it wrote them. -/

/-- All that a proof may rest on. Whatever else there is, such as `sorryAx` or the axioms of
`native_decide`, is refused. -/
def allowed : List Name := [``propext, ``Classical.choice, ``Quot.sound]

/-- What a statement says behind "for all types", and of how many types. Anything else that stands in
front is a condition, and what holds under a condition may never hold. -/
partial def behindTypes (types : Nat) : Expr → Except String (Nat × Expr)
  | .forallE _ (.sort (.succ _)) body _ => behindTypes (types + 1) body
  | .forallE .. => throw "there is a condition in front of it"
  | .mdata _ e => behindTypes types e
  | e => pure (types, e)

/-- Whether this is the claim of a file in `Claims/`, and not something that only looks like one. -/
def isClaim (env : Environment) (e : Expr) : Bool :=
  match e.getAppFn.constName?.bind env.getModuleIdxFor? with
  | some module => env.header.moduleNames[module.toNat]!.getRoot == `Claims
  | none => false

/-- Everything that a constant is made of. -/
def parts : ConstantInfo → List Expr × List Name
  | .axiomInfo c => ([c.type], [])
  | .defnInfo c => ([c.type, c.value], [])
  | .thmInfo c => ([c.type, c.value], [])
  | .opaqueInfo c => ([c.type, c.value], [])
  | .quotInfo c => ([c.type], [])
  | .inductInfo c => ([c.type], c.ctors)
  | .ctorInfo c => ([c.type], [c.induct])
  | .recInfo c => ([c.type], c.all)

/-- Walks through all that these constants use, down to the last definition of Lean's own library, and
refuses an axiom that is not allowed. `known` are those that were walked before, and are in order.
`collectAxioms`, and so `#print axioms`, takes the word of the file that an imported theorem is in. -/
partial def walk (env : Environment) (known : NameSet) : List Name → Except String NameSet
  | [] => pure known
  | name :: todo =>
    if known.contains name then walk env known todo
    else match env.find? name with
      | none => throw s!"it uses {name}, which is not there"
      | some info => do
        if info matches .axiomInfo _ then
          unless allowed.contains name do throw s!"it rests on {name}"
        let (exprs, names) := parts info
        let todo := exprs.foldl (fun todo e => e.getUsedConstants.toList ++ todo) (names ++ todo)
        walk env (known.insert name) todo

/-- What the theorem says of a claim. That a claim holds has to be said as `Claims/` has it: of every
type, and not of some. That it does not hold is shown by one case. -/
def check (env : Environment) (refuted : Bool) (known : NameSet) (name : Name) :
    Except String NameSet := do
  let some (.thmInfo theorem_) := env.find? name | throw "there is no such theorem"
  let (types, says) ← behindTypes 0 theorem_.type
  if refuted then
    let some claim := says.not? | throw "it does not say that something is false"
    unless isClaim env claim do throw "what it says is not a claim of Claims/"
    unless types == 0 do throw "it does not say of which type"
  else
    unless isClaim env says do throw "what it says is not a claim of Claims/"
    let of := says.getAppArgs
    unless of.size == types && (List.range types).all (of.contains <| .bvar ·) do
      throw "it is only about a special case"
  walk env known [name]

def main (args : List String) : IO UInt32 := do
  let outcome :: modules :: names := args | throw (.userError "outcome, modules and names")
  let refuted ← match outcome with
    | "proved" => pure false
    | "refuted" => pure true
    | _ => throw (.userError s!"{outcome} is neither proved nor refuted")
  if names.isEmpty then throw (.userError "no theorem is asked for")
  initSearchPath (← findSysroot)
  let modules := (modules.splitOn ",").map fun m => { module := m.toName : Import }
  let env ← importModules modules.toArray {} (trustLevel := 0)
  let mut bad := false
  let mut known : NameSet := {}
  for name in names do
    match check env refuted known (name.replace "::" ".").toName with
    | .ok walked => known := walked; IO.println s!"lean\t{name}\t{outcome}"
    | .error why => IO.eprintln s!"{name}: {why}"; bad := true
  return if bad then 1 else 0
