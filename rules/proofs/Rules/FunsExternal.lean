/- What the code uses of Rust's own library and Aeneas does not know: written by hand, and trusted.
A function that is not here stops the build. -/
module
public import Aeneas
public import Rules.Types
@[expose] public section
open Aeneas Aeneas.Std Result

/-- `Vec::remove`: takes out what is at the index, and the rest moves up. It panics when nothing is
there. -/
@[rust_fun "alloc::vec::{alloc::vec::Vec<@T>}::remove"]
def alloc.vec.Vec.remove {T : Type _} (_A : Type _) (v : alloc.vec.Vec T) (i : Std.Usize) :
    Result (T × alloc.vec.Vec T) :=
  match v.val[i.val]? with
  | none => fail .panic
  | some x => ok (x, .from (v.val.eraseIdx i.val)
      (Nat.le_trans (List.length_eraseIdx_le _ _) v.property))

/-! No proof is about these: text for a report, and the hash of a number. -/

@[rust_fun "core::fmt::{core::fmt::Formatter<'a>}::debug_c_like_enum_write_str"]
axiom core.fmt.Formatter.debug_c_like_enum_write_str :
  core.fmt.Formatter → Str → Std.Usize →
    Result ((core.result.Result Unit core.fmt.Error) × core.fmt.Formatter)

@[rust_fun "core::fmt::{core::fmt::Debug<(@U, @T)>}::fmt"]
axiom Pair.Insts.CoreFmtDebug.fmt {U : Type _} {T : Type _} (DebugInst : core.fmt.Debug U)
  (DebugInst1 : core.fmt.Debug T) :
  (U × T) → core.fmt.Formatter →
    Result ((core.result.Result Unit core.fmt.Error) × core.fmt.Formatter)

@[rust_fun "core::option::{core::fmt::Debug<core::option::Option<@T>>}::fmt"]
axiom core.option.Option.Insts.CoreFmtDebug.fmt {T : Type _} (fmtDebugInst : core.fmt.Debug T) :
  Option T → core.fmt.Formatter →
    Result ((core.result.Result Unit core.fmt.Error) × core.fmt.Formatter)

@[rust_fun "core::hash::impls::{core::hash::Hash<u64>}::hash"]
axiom U64.Insts.CoreHashHash.hash {H : Type _} (HasherInst : core.hash.Hasher H) :
  Std.U64 → H → Result H
