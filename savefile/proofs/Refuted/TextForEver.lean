import Claims.Read
import Proofs.Tongues
open Aeneas Aeneas.Std Result WP

/-! The code that looks for the end of a text and stays where it is, at the first byte that is not 0. The
file has a header, 20 tongues, the rent and a name of one letter, and the name is never read. -/

namespace savefile.read

/-- A loop of which each round leads to another has no result. -/
private theorem for_ever {α β : Type} {body : α → Result (ControlFlow α β)} {Inv : α → Prop}
    (again : ∀ x, Inv x → ∃ y, body x = ok (.cont y) ∧ Inv y) :
    ∀ x, Inv x → dspec (loop body x) fun _ => False := by
  apply loop.fixpoint_induct (motive := fun f => ∀ x, Inv x → dspec (f x) fun _ => False)
  · apply Lean.Order.admissible_pi
    intro x
    apply Lean.Order.admissible_pi
    intro _
    exact dspec_func_admissible x _
  · intro f ih x hx
    obtain ⟨y, is, hy⟩ := again x hx
    simp only [is]
    simpa using ih y hy

private theorem first {α β : Type} {m : Result α} {k : α → Result β} (h : dspec m fun _ => False) :
    dspec (Std.bind m k) fun _ => False :=
  dspec_bind h fun _ h => h.elim

private theorem next {α β : Type} {m : Result α} {k : α → Result β} {post : α → Prop} (h : m ⦃ post ⦄)
    (h' : ∀ x, post x → dspec (k x) fun _ => False) : dspec (Std.bind m k) fun _ => False :=
  dspec_bind (spec_dspec _ _ _ h) h'

/-- A field that is read as it is meant, and what comes after it. -/
private theorem field {T : Type} {I : pass.Part T} {t : T} {bytes rest : List U8}
    (reads : ∀ s, Any s → Reads I s t bytes) (called : Str) (s : T) (r : Reader) (has : r.Has (bytes ++ rest)) :
    pass.then I reading (.Ok ()) called s r ⦃ x => x.1 = .Ok () ∧ x.2.1 = t ∧ x.2.2.file = r.file ∧
      x.2.2.Has rest ⦄ := by
  unfold pass.then
  simp only [Reader.Insts.SavefilePassPassDamageAt.next, bind_ok]
  have has : ({ r with «at» := { r.at with field := called } } : Reader).Has (bytes ++ rest) := has
  refine spec_mono (reads s trivial _ has.first) ?_
  rintro ⟨_, _, _⟩ ⟨h, h', after⟩
  exact ⟨h, h', after.1, has.next after⟩

private theorem u32 (t : U32) : ∃ b : List U8, b.length = 4 ∧ ∀ s, Any s → Reads U32.Insts.SavefilePassPart s t b :=
  ⟨_, by simp, (number_same (fun _ _ _ => rfl) U32.again t).2⟩
private theorem i32 (t : I32) : ∃ b : List U8, b.length = 4 ∧ ∀ s, Any s → Reads I32.Insts.SavefilePassPart s t b :=
  ⟨_, by simp, (number_same (fun _ _ _ => rfl) I32.again t).2⟩
private theorem u8 (t : U8) : ∃ b : List U8, b.length = 1 ∧ ∀ s, Any s → Reads U8.Insts.SavefilePassPart s t b :=
  ⟨_, by simp, (number_same (fun _ _ _ => rfl) U8.again t).2⟩
private theorem tongues (t : record.Tongues) :
    ∃ b : List U8, b.length = 25 ∧ ∀ s, Any s → Reads record.Tongues.Insts.SavefilePassPart s t b := by
  have both := number_same (I := I32.Insts.SavefilePassPart) (fun _ _ _ => rfl) I32.again 21#i32
  have : t.val.length = 20 := by have := t.property; simpa using this
  exact ⟨_, by simp [this], (Tongues.same t both.1 both.2).2⟩

/-- A name that has a letter. -/
private theorem a_name (r : Reader) (t : record.Names) {length : List U8}
    (reads : ∀ s, Any s → Reads U8.Insts.SavefilePassPart s 1#u8 length) (has : r.Has (length ++ [97#u8])) :
    dspec (record.Names.Insts.SavefilePassPart.pass reading t r) fun _ => False := by
  unfold record.Names.Insts.SavefilePassPart.pass pass.then
  simp only [Reader.Insts.SavefilePassPassDamageAt.next, bind_ok]
  refine first ?_
  have has : ({ r with «at» := { r.at with field := toStr "name" } } : Reader).Has (length ++ [97#u8]) := has
  simp only [text.Bounded4095.Insts.SavefilePassPart.pass, text.Bounded.as_bytes, pass.length_byte]
  work_out
  refine next (post := fun _ => True) (by split <;> simp) ?_
  intro before _
  refine next (reads before trivial _ has.first) ?_
  rintro ⟨result, one, r1⟩ ⟨h, h', after⟩
  dsimp only at h h' after
  subst h h'
  have has := has.next after
  work_out
  have : ¬ (1#u8 = pass.LENGTH_FOLLOWS) := by simp [pass.LENGTH_FOLLOWS]
  simp only [this, ite_false]
  refine next (post := fun n => n.val = 1) (by
    simp [core.convert.IntoFrom.into, core.convert.num.FromU16U8.from]
    try rfl) ?_
  intro n hn
  simp only [pass.bounded, Reader.Insts.SavefilePassPassDamageAt.here, text.Bounded.as_bytes]
  work_out
  refine next (alloc.slice.Slice.to_vec_spec _ _ (by intros; rfl)) ?_
  intro there _
  refine next (r1.run_spec n there) ?_
  obtain ⟨room, letter⟩ := has.is
  simp only [List.length_singleton] at room letter
  rintro ⟨result, r2, kept⟩ (⟨-, -, h, is⟩ | ⟨far, -⟩)
  · dsimp only at h is
    rw [hn, letter] at is
    subst h
    work_out
    refine first ?_
    unfold text.Bounded.cut
    refine first (for_ever (Inv := fun n => n = 0#usize) ?_ _ rfl)
    rintro _ rfl
    refine ⟨0#usize, ?_, rfl⟩
    have at' : (alloc.vec.Vec.deref kept).val = [97#u8] := by simp [is]
    have long : 0#usize < Slice.len (alloc.vec.Vec.deref kept) := by simp [is]
    obtain ⟨a, ha, isa⟩ := savefile.answer (Slice.index_usize_spec (alloc.vec.Vec.deref kept) 0#usize (by simp [is]))
    have : a = 97#u8 := by rw [isa]; simp [at']
    subst this
    obtain ⟨same, hs, is⟩ := savefile.answer (Usize.add_spec (x := 0#usize) (y := 0#usize) (by simp))
    have : same = 0#usize := UScalar.eq_of_val_eq (by simpa using is)
    subst this
    unfold text.fitting_loop.body
    simp only [long, ite_true, ha, bind_ok, hs]
    simp
  · omega

theorem a_text_that_goes_on_for_ever_is_noticed : ¬ AlwaysAnswers := by
  intro claim
  obtain ⟨a, la, magic⟩ := u32 MAGIC
  obtain ⟨b, lb, version⟩ := i32 VERSION
  obtain ⟨c, lc, character⟩ := i32 20#i32
  obtain ⟨d, ld, none⟩ := i32 0#i32
  obtain ⟨e, le, known⟩ := tongues (.from (List.replicate 20 0#u8) (by simp))
  obtain ⟨f, lf, one⟩ := u8 1#u8
  let file : Slice U8 := .from (a ++ (b ++ (c ++ (d ++ (d ++ (e ++ (d ++ (f ++ [97#u8])))))))) (by simp [*]; scalar_tac)
  have long : file.val.length = 51 := by simp [file, *]
  have begins (n : Usize) (field : Str) (offset : I32) (h : ¬ offset < 0#i32) :
      read.begins n field offset = ok (.Ok ()) := by simp [read.begins, h]
  suffices never : dspec (read.read file) fun _ => False by
    obtain ⟨answer, is⟩ := claim file
    rw [is] at never
    exact (dspec_ok _).mp never
  unfold read.read Reader.new note.At.start
  rw [longest]
  work_out
  have : ¬ Slice.len file > 16777216#usize := by scalar_tac
  simp only [this, ite_false]
  refine next (post := fun x => ∃ h : Header, x.1 = .Ok h ∧ h.character = 20#i32 ∧ x.2.file = file) ?_ ?_
  · unfold read.header Header.Insts.CoreDefaultDefault.default Header.Insts.SavefilePassPart.pass
    simp only [bind_assoc_eq, Std.bind_assoc]
    work_out
    refine spec_bind (field (rest := b ++ (c ++ (d ++ (d ++ (e ++ (d ++ (f ++ [97#u8]))))))) magic _ _ _
      ⟨[], [], by simp [file], rfl⟩) ?_
    rintro ⟨_, _, r1⟩ ⟨h, h', file1, has⟩
    dsimp only at h h' file1 has
    subst h h'
    work_out
    try simp only [bind_assoc_eq, Std.bind_assoc]
    refine spec_bind (field version _ _ _ has) ?_
    rintro ⟨_, _, r2⟩ ⟨h, h', file2, has⟩
    dsimp only at h h' file2 has
    subst h h'
    work_out
    try simp only [bind_assoc_eq, Std.bind_assoc]
    refine spec_bind (field character _ _ _ has) ?_
    rintro ⟨_, _, r3⟩ ⟨h, h', file3, has⟩
    dsimp only at h h' file3 has
    subst h h'
    work_out
    try simp only [bind_assoc_eq, Std.bind_assoc]
    refine spec_bind (field none _ _ _ has) ?_
    rintro ⟨_, _, r4⟩ ⟨h, h', file4, has⟩
    dsimp only at h h' file4 has
    subst h h'
    work_out
    try simp only [bind_assoc_eq, Std.bind_assoc]
    unfold PartHeader.pass.rest
    simp only [bind_assoc_eq, Std.bind_assoc]
    refine spec_bind (field none _ _ _ has) ?_
    rintro ⟨_, _, r5⟩ ⟨h, h', file5, -⟩
    dsimp only at h h' file5
    subst h h'
    work_out
    try simp only [bind_assoc_eq, Std.bind_assoc]
    simp [begins, file5, file4, file3, file2, file1]
  rintro ⟨result, r⟩ ⟨h, is', at', is⟩
  dsimp only at is' at' is
  subst is'
  work_out
  obtain ⟨save, new⟩ : ∃ s, Save.Insts.CoreDefaultDefault.default = ok s := by
    simp only [Save.Insts.CoreDefaultDefault.default, items.Items.Insts.CoreDefaultDefault.default,
      record.Aliases.Insts.CoreDefaultDefault.default, record.Character.Insts.CoreDefaultDefault.default,
      record.Tongues.Insts.CoreDefaultDefault.default, record.Names.Insts.CoreDefaultDefault.default,
      text.Private.Insts.CoreDefaultDefault.default, record.Times.Insts.CoreDefaultDefault.default,
      record.Body.Insts.CoreDefaultDefault.default, record.Levels.Insts.CoreDefaultDefault.default,
      record.Abilities.Insts.CoreDefaultDefault.default, record.Points.Insts.CoreDefaultDefault.default,
      record.Skills.Insts.CoreDefaultDefault.default, record.Conditions.Insts.CoreDefaultDefault.default,
      record.Effects.Insts.CoreDefaultDefault.default, record.Poofs.Insts.CoreDefaultDefault.default,
      record.Guild.Insts.CoreDefaultDefault.default, record.Youth.Insts.CoreDefaultDefault.default,
      record.GuildPapers.Insts.CoreDefaultDefault.default, record.God.Insts.CoreDefaultDefault.default,
      record.Kills.Insts.CoreDefaultDefault.default, text.Bounded.Insts.CoreDefaultDefault.default,
      core.option.Option.Insts.CoreDefaultDefault.default, alloc.vec.Vec.Insts.CoreDefaultDefault.default,
      core.default.DefaultArray.default]
    work_out
    exact ⟨_, rfl⟩
  rw [new]
  work_out
  refine first ?_
  unfold read.parts
  rw [at']
  refine first ?_
  unfold Reader.section note.At.start
  work_out
  refine first ?_
  have start : IScalar.hcast .Usize 20#i32 = 20#usize := by
    apply UScalar.eq_of_val_eq
    rcases System.Platform.numBits_eq with h | h <;> simp [h]
  rw [start]
  unfold record.Character.Insts.SavefilePassPart.pass
  refine next (field (rest := d ++ (f ++ [97#u8])) known _ _ _
    ⟨a ++ b ++ c ++ d ++ d, [], by simp [is, file], by simp [*]⟩) ?_
  rintro ⟨_, _, r1⟩ ⟨h, h', -, has⟩
  dsimp only at h h' has
  subst h h'
  refine next (field none _ _ _ has) ?_
  rintro ⟨_, _, r2⟩ ⟨h, h', -, has⟩
  dsimp only at h h' has
  subst h h'
  refine first ?_
  unfold pass.then
  simp only [Reader.Insts.SavefilePassPassDamageAt.next, bind_ok]
  exact a_name _ _ one has

end savefile.read
