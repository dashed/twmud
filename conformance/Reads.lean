import Lean
open Lean Parser Elab

/-! Whether Lean can read a file at all, which takes seconds, while to build it takes minutes:

    lean --run Reads.lean FILE.lean ..

What goes wrong is a name that Lean, Mathlib or Aeneas keeps for itself. Which these are, only the
libraries know that the file imports, so this has no list of them: it reads the file as they do, and
says what they would say. What the file means is not looked at. -/

/-- What changes how the lines after it are read. Nothing else is done. -/
def counts : List Name :=
  [``Command.open, ``Command.namespace, ``Command.end, ``Command.section, ``Command.set_option]

/-- Reads one command after the other. -/
partial def read (input : InputContext) (from_ : ModuleParserState) (state : Command.State) :
    IO Command.State := do
  let scope := state.scopes.head!
  let (command, next, messages) := parseCommand input
    { env := state.env, options := scope.opts,
      currNamespace := scope.currNamespace, openDecls := scope.openDecls } from_ state.messages
  let state := { state with messages }
  if isTerminalCommand command then return state
  unless counts.contains command.getKind do return ← read input next state
  let context : Command.Context :=
    { fileName := input.fileName, fileMap := input.fileMap, snap? := none, cancelTk? := none }
  match ← (((Command.elabCommand command).run context).run state).toBaseIO with
  -- A namespace of a file that is not built yet is not known here, and that is no fault of this one.
  | .ok (_, state) => read input next { state with messages }
  | .error e => throw <| IO.userError (← e.toMessageData.toString)

unsafe def main (files : List String) : IO UInt32 := do
  initSearchPath (← findSysroot)
  enableInitializersExecution
  let env ← importModules #[{ module := `Aeneas }] {} (loadExts := true)
  let mut bad := files.isEmpty
  for file in files do
    let input := mkInputContext (← IO.FS.readFile file) file
    let (_, begin, messages) ← parseHeader input
    let state ← read input begin (Command.mkState env messages {})
    for message in state.messages.toList do
      if message.severity == .error then
        IO.eprint (← message.toString)
        bad := true
  return if bad then 1 else 0
