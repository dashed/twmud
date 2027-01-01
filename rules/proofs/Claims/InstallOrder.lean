import Claims.Install
open Aeneas Aeneas.Std Result

/-! Order of the disk calls of translated `install`. This checks the stage guards of
`spec/install.spock` for the Rust build, separately from the whole-attempt durability projection
of `Claims.InstallModel`. The two use the same disk, including operations that succeed but report
failure. The recorder neither chooses the next call nor changes its result. -/

namespace rules.install.order

structure Names where
  live : Option Nat
  fresh : Option Nat

def names (m : Machine) : Names := ⟨m.live, m.tmp⟩

abbrev Answer := core.result.Result Unit Unit
abbrev Reply := core.result.Result Installed (Failed Unit)

structure Call where
  step : Step
  bytes : Option (Slice U8)
  chance : Option Chance
  answer : Answer
  after : Names

abbrev Logged := Machine × List Call

def record (before : Logged) (step : Step) (bytes : Option (Slice U8))
    (run : Result (Answer × Machine)) : Result (Answer × Logged) := do
  let (answer, m) ← run
  let call : Call := ⟨step, bytes, before.1.chances.head?, answer, names m⟩
  ok (answer, m, before.2 ++ [call])

def observed (where_ : Beside) : Disk Logged Unit where
  create s := record s .Create none ((disk where_).create s.1)
  write s bytes := record s .Write (some bytes) ((disk where_).write s.1 bytes)
  flush s := record s .Flush none ((disk where_).flush s.1)
  swap s := record s .Swap none ((disk where_).swap s.1)
  flush_folder s := record s .FlushFolder none ((disk where_).flush_folder s.1)

inductive Stage where
  | Rest | Found | Opened | Filled | Flushed | Swapped | Down

/-- At Rest the server is playing. Found is the launcher's copy of a whole temporary file.
After open or restore the same writer remains playing or restoring through the last call. -/
def start : Beside → Stage
  | .tmp => .Rest
  | .mended => .Found

def Ready (m : Machine) (save : Slice U8) : Beside → Prop
  | .tmp => True
  | .mended => m.live = none ∧ ∃ n f, m.tmp = some n ∧ m.files[n]? = some f ∧
      f.whole = true ∧ f.save = save.val

/-- A server's create includes clear exactly when there is a leftover. A launcher clears
only NAME.mended, which Spock hides. -/
def clear (where_ : Beside) (n : Names) : Names :=
  match where_ with
  | .tmp => { n with fresh := none }
  | .mended => n

/-- With NEW_FILE, both flushes, COPIES and FAILURES_COUNT enabled and EXPERIENCE disabled.
A failed or interrupted attempt at an operation must pass the very same guard. -/
def Enabled (where_ : Beside) (n : Names) : Stage → Step → Prop
  | .Rest, .Create => where_ = .tmp ∧ (clear where_ n).fresh = none
  | .Found, .Create => where_ = .mended ∧ n.live = none
  | .Opened, .Write | .Filled, .Flush | .Flushed, .Swap | .Swapped, .FlushFolder => True
  | _, _ => False

def advance : Step → Stage
  | .Create => .Opened
  | .Write => .Filled
  | .Flush => .Flushed
  | .Swap => .Swapped
  | .FlushFolder => .Rest

/-- Projected effects of open/restore, swap and swap_fails. The file being made has
zero-based index `new`. The launcher never overwrites its source NAME.tmp. -/
def changed (where_ : Beside) (new : Nat) (n : Names) (c : Call) : Names :=
  match c.chance, c.step with
  | some .partly, .Create => clear where_ n
  | some .well, .Create | some .done, .Create =>
    match where_ with
    | .tmp => { n with fresh := some new }
    | .mended => n
  | some .well, .Swap | some .done, .Swap =>
    match where_ with
    | .tmp => ⟨some new, none⟩
    | .mended => { n with live := some new }
  | _, _ => n

/-- A failed create can stutter, clear, or open then fail. Write and file flush use fail,
swap uses swap_fails (with either effect) and folder flush uses flush_folder_fails. All give
up to Rest or Found. Exhausting the schedule is a kill before the attempted operation, with
an internal error sentinel in place of a reply. Only flush_folder can finish successfully.
No call may follow any of these terminal events. -/
def Trace (where_ : Beside) (new : Nat) (save : Slice U8) (stage : Stage) (n : Names) :
    List Call → Reply → Stage → Prop
  | [], _, _ => False
  | c :: tail, reply, last =>
    Enabled where_ n stage c.step ∧
    c.bytes = (match c.step with | .Write => some save | _ => none) ∧
    c.after = changed where_ new n c ∧
    match c.chance with
    | some .well => c.answer = .Ok () ∧
      match c.step with
      | .FlushFolder => tail = [] ∧ reply = .Ok () ∧ last = .Rest
      | _ => Trace where_ new save (advance c.step) c.after tail reply last
    | other => c.answer = .Err () ∧ tail = [] ∧ reply = .Err ⟨c.step, ()⟩ ∧
      last = (match other with | none => .Down | _ => start where_)

/-- For every byte sequence and schedule, instrumenting the five methods must preserve
the exact machine and reply. Check the actual log from the first guard to the terminal stage. -/
def EachStepIsOneOfTheModel : Prop :=
  ∀ m save where_, Ready m save where_ →
    ∃ reply after log last,
      install (disk where_) m save = ok (reply, after) ∧
      install (observed where_) (m, []) save = ok (reply, after, log) ∧
      Trace where_ m.files.length save (start where_) (names m) log reply last

/-- Paired witness for the good and faulty installers. Both get six successes and the same
input. Only the unused schedule suffix and the actual sequence of calls may differ. -/
def first : Machine :=
  ⟨[], none, none, none, [none], [none], [.well, .well, .well, .well, .well, .well]⟩

def written (save : Slice U8) (left : List Chance) : Machine :=
  ⟨[⟨save.val, true, true, false⟩], some 0, none, none, [some 0], [none], left⟩

def Success (save : Slice U8) (left : List Chance) (steps : List Step) : Prop :=
  install (disk .tmp) first save = ok (.Ok (), written save left) ∧
  ∃ log, install (observed .tmp) (first, []) save = ok (.Ok (), written save left, log) ∧
    log.map Call.step = steps

def SuccessfulSave : Prop :=
  ∀ save, Success save [.well] [.Create, .Write, .Flush, .Swap, .FlushFolder]

end rules.install.order
