import Lean
open Lean

/-! Says of each theorem that it is there, that it proves the claim of `Claims/` that is meant, and what
it rests on:

    lean --run Check.lean MODULE,.. NAME<tab>OUTCOME ..

with name and outcome as conformance/evidence.tsv has them. A theorem that is `proved` has the name of
its claim: `rules::table::new_is_empty` proves `rules.table.NewIsEmpty`. For one that shows a claim to be
false of wrong code, the outcome says of which theorem that is the claim:
`refuted(rules::table::new_is_empty)`.

It prints a line for each, and fails if anything is not as it should be. It looks into the files that
Lean wrote, and not at what Lean said while it wrote them. -/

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

/-- A name as conformance/evidence.tsv has it. -/
def nameOf (listed : String) : Name := (listed.replace "::" ".").toName

/-- What a theorem with this name claims. -/
def claimOf : Name → Name
  | .str space name => .str space <| String.join <| (name.splitOn "_").map String.capitalize
  | name => name

/-- Refuses what is not the claim that is `meant`, from a file in `Claims/`. -/
def isClaim (env : Environment) (meant : Name) (e : Expr) : Except String Unit := do
  let some found := e.getAppFn.constName? | throw "what it says is not a claim of Claims/"
  let some module := env.getModuleIdxFor? found | throw "what it says is not a claim of Claims/"
  unless env.header.moduleNames[module.toNat]!.getRoot == `Claims do
    throw "what it says is not a claim of Claims/"
  unless found == meant do throw s!"it is about {found}, and not about {meant}"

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
def check (env : Environment) (known : NameSet) (name : Name) (outcome : String) :
    Except String NameSet := do
  let some (.thmInfo theorem_) := env.find? name | throw "there is no such theorem"
  let (types, says) ← behindTypes 0 theorem_.type
  if outcome.startsWith "refuted(" && outcome.endsWith ")" then
    let some claim := says.not? | throw "it does not say that something is false"
    let of := ((outcome.splitOn "(")[1]!.splitOn ")")[0]!
    isClaim env (claimOf (nameOf of)) claim
    unless types == 0 do throw "it does not say of which type"
  else
    unless outcome == "proved" do throw s!"{outcome} is neither proved nor refuted(..)"
    isClaim env (claimOf name) says
    let of := says.getAppArgs
    unless of.size == types && (List.range types).all (of.contains <| .bvar ·) do
      throw "it is only about a special case"
  walk env known [name]

def main (args : List String) : IO UInt32 := do
  let modules :: lines := args | throw (.userError "modules and lines")
  if lines.isEmpty then throw (.userError "no theorem is asked for")
  initSearchPath (← findSysroot)
  let modules := (modules.splitOn ",").map fun m => { module := m.toName : Import }
  let env ← importModules modules.toArray {} (trustLevel := 0)
  let mut bad := false
  let mut known : NameSet := {}
  for line in lines do
    let [name, outcome] := line.splitOn "\t" | throw (.userError s!"{line}: no name and outcome")
    match check env known (nameOf name) outcome with
    | .ok walked => known := walked; IO.println s!"lean\t{line}"
    | .error why => IO.eprintln s!"{name}: {why}"; bad := true
  return if bad then 1 else 0
