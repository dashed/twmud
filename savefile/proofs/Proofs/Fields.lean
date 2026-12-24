import Proofs.Way
open Aeneas Aeneas.Std Result WP

/-! What is said of a part of a save, and that it holds of something if it holds of each of its fields. -/

namespace savefile

/-- What is always so. -/
abbrev Any {T : Type} : T → Prop := fun _ => True

/-- Whatever the file has, it is read or refused, what was read is `Valid` if what was there before
is, and the reader comes nearer to the end. -/
def Safe {T : Type} (I : pass.Part T) (Valid : T → Prop) : Prop := ∀ t r, Valid t → r.Fine →
  I.pass reading t r ⦃ x => r.To x.2.2 ∧ (x.1 = .Ok () → Valid x.2.1 ∧ x.2.2.left < r.left) ⦄

/-- It is written as these bytes, unless the file gets too long, and stays as it is. -/
def Writes {T : Type} (I : pass.Part T) (t : T) (bytes : List U8) : Prop :=
  ∀ w : write.Writer, w.file.val.length ≤ 16777216 → I.pass writing t w ⦃ x => x.1 = .Ok () →
    x.2.1 = t ∧ x.2.2.file.val = w.file.val ++ bytes ∧ x.2.2.file.val.length ≤ 16777216 ⦄

/-- These bytes are read as `t`, when `s` is there before, and there is nothing to say of them. -/
def Reads {T : Type} (I : pass.Part T) (s t : T) (bytes : List U8) : Prop :=
  ∀ r : read.Reader, r.Has bytes →
    I.pass reading s r ⦃ x => x.1 = .Ok () ∧ x.2.1 = t ∧ r.After bytes.length x.2.2 ⦄

/-- What is written of `t` is read again, and makes `set s` of any `s` that is `From`. -/
def Same {T : Type} (I : pass.Part T) (t : T) (set : T → T) (From : T → Prop) : Prop :=
  ∃ bytes, Writes I t bytes ∧ ∀ s, From s → Reads I s (set s) bytes

/-- Both of it. `set t` puts what `t` has in the place of what is there: all of it, unless this is only
a part of the fields. -/
structure Good {T : Type} (I : pass.Part T) (Valid From : T → Prop) (set : T → T → T := fun t _ => t) :
    Prop where
  safe : Safe I Valid
  same : ∀ t, Valid t → Same I t (set t) From

/-! ## One field after others -/

theorem then_safe {T : Type} {I : pass.Part T} {Valid : T → Prop} (h : Safe I Valid)
    (before : core.result.Result Unit note.Damage) (called : Str) (t : T) (r : read.Reader)
    (valid : Valid t) (fine : r.Fine) :
    pass.then I reading before called t r ⦃ x => r.To x.2.2 ∧
      (x.1 = .Ok () → before = .Ok () ∧ Valid x.2.1 ∧ x.2.2.left < r.left) ⦄ := by
  unfold pass.then
  cases before with
  | Err e => simp [read.Reader.To.refl]
  | Ok u =>
    simp only [read.Reader.Insts.SavefilePassPassDamageAt.next, bind_ok]
    exact spec_mono (h t { r with «at» := { r.at with field := called } } valid fine)
      fun x hx => ⟨hx.1, fun is => ⟨by simp, hx.2 is⟩⟩

theorem then_writes {T : Type} {I : pass.Part T} {t : T} {bytes : List U8} (h : Writes I t bytes)
    (before : core.result.Result Unit write.TooLong) (called : Str) (w : write.Writer)
    (short : before = .Ok () → w.file.val.length ≤ 16777216) :
    pass.then I writing before called t w ⦃ x => x.1 = .Ok () → before = .Ok () ∧
      x.2.1 = t ∧ x.2.2.file.val = w.file.val ++ bytes ∧ x.2.2.file.val.length ≤ 16777216 ⦄ := by
  unfold pass.then
  cases before with
  | Err e => simp
  | Ok u =>
    simp only [write.Writer.Insts.SavefilePassPassTooLongTuple.next, bind_ok]
    exact spec_mono (h w (short rfl)) fun x hx is => ⟨by simp, hx is⟩

theorem then_reads {T : Type} {I : pass.Part T} {s t : T} {bytes : List U8} (h : Reads I s t bytes)
    (called : Str) (r : read.Reader) (has : r.Has bytes) :
    pass.then I reading (.Ok ()) called s r ⦃ x => x.1 = .Ok () ∧ x.2.1 = t ∧
      r.After bytes.length x.2.2 ⦄ := by
  unfold pass.then
  simp only [read.Reader.Insts.SavefilePassPassDamageAt.next, bind_ok]
  exact spec_mono (h { r with «at» := { r.at with field := called } } has) fun x hx => hx

/-! ## One to four fields, and four before more of them, as `fields!` in pass.rs puts them -/

theorem Safe.one {S A : Type} {F : pass.Part S} {IA : pass.Part A}
    {a : S → A} {put : S → A → S} {n1 : Str}
    {V : S → Prop} {VA : A → Prop}
    (is : ∀ {P Stop Mark : Type} (I : pass.Pass P Stop Mark) s p, F.pass I s p = do
      let (r1, x1, p1) ← pass.then IA I (.Ok ()) n1 (a s) p
      ok (r1, (put s x1), p1))
    (aSafe : Safe IA VA)
    (has : ∀ s, V s → VA (a s))
    (puts : ∀ s x1, V s → VA x1 → V (put s x1)) :
    Safe F V := by
  intro s r valid fine
  rw [is]
  obtain ha := has s valid
  refine spec_bind (then_safe aSafe (.Ok ()) n1 (a s) r ha fine) ?_
  rintro ⟨r1, x1, p1⟩ ⟨to1, ok1⟩
  dsimp only at to1 ok1 ⊢
  have all : r1 = .Ok () → V (put s x1) ∧ p1.left < r.left := fun h1 => by
    obtain ⟨-, v1, less1⟩ := ok1 h1
    exact ⟨puts s x1 valid v1, by exact less1⟩
  exact (spec_ok _).mpr ⟨to1, all⟩

theorem Same.one {S A : Type} {F : pass.Part S} {IA : pass.Part A}
    {a : S → A} {put : S → A → S} {n1 : Str} {t : S}
    {From : S → Prop} {FromA : A → Prop}
    (is : ∀ {P Stop Mark : Type} (I : pass.Pass P Stop Mark) s p, F.pass I s p = do
      let (r1, x1, p1) ← pass.then IA I (.Ok ()) n1 (a s) p
      ok (r1, (put s x1), p1))
    (aSame : Same IA (a t) (fun _ => a t) FromA)
    (has : ∀ s, From s → FromA (a s))
    (puts : put t (a t) = t) :
    Same F t (fun s => put s (a t)) From := by
  obtain ⟨b1, w1, g1⟩ := aSame
  refine ⟨b1, ?_, ?_⟩
  · intro w0 short
    rw [is]
    refine spec_bind (then_writes w1 (.Ok ()) n1 w0 (fun _ => short)) ?_
    rintro ⟨r1, x1, p1⟩ ok1
    dsimp only at ok1 ⊢
    have all1 : r1 = .Ok () → (x1 = a t) ∧
        p1.file.val = w0.file.val ++ b1 ∧ p1.file.val.length ≤ 16777216 := fun h => by
      obtain ⟨-, is1, file, short⟩ := ok1 h
      exact ⟨is1, file, short⟩
    refine (spec_ok _).mpr fun h => ?_
    obtain ⟨rfl, file, short⟩ := all1 h
    exact ⟨puts, file, short⟩
  · intro s from' r0 there
    rw [is]
    obtain ha := has s from'
    have has1 := there
    refine spec_bind (then_reads (g1 _ ha) n1 r0 has1) ?_
    rintro ⟨r1, x1, p1⟩ ⟨rfl, rfl, after1⟩
    dsimp only at after1 ⊢
    exact (spec_ok _).mpr ⟨rfl, rfl, after1⟩

theorem Safe.two {S A B : Type} {F : pass.Part S} {IA : pass.Part A} {IB : pass.Part B}
    {a : S → A} {b : S → B} {put : S → A → B → S} {n1 n2 : Str}
    {V : S → Prop} {VA : A → Prop} {VB : B → Prop}
    (is : ∀ {P Stop Mark : Type} (I : pass.Pass P Stop Mark) s p, F.pass I s p = do
      let (r1, x1, p1) ← pass.then IA I (.Ok ()) n1 (a s) p
      let (r2, x2, p2) ← pass.then IB I r1 n2 (b s) p1
      ok (r2, (put s x1 x2), p2))
    (aSafe : Safe IA VA) (bSafe : Safe IB VB)
    (has : ∀ s, V s → VA (a s) ∧ VB (b s))
    (puts : ∀ s x1 x2, V s → VA x1 → VB x2 → V (put s x1 x2)) :
    Safe F V := by
  intro s r valid fine
  rw [is]
  obtain ⟨ha, hb⟩ := has s valid
  refine spec_bind (then_safe aSafe (.Ok ()) n1 (a s) r ha fine) ?_
  rintro ⟨r1, x1, p1⟩ ⟨to1, ok1⟩
  dsimp only at to1 ok1 ⊢
  refine spec_bind (then_safe bSafe r1 n2 (b s) p1 hb (to1.fine fine)) ?_
  rintro ⟨r2, x2, p2⟩ ⟨near, ok2⟩
  dsimp only at near ok2 ⊢
  have to2 := to1.trans near
  have all : r2 = .Ok () → V (put s x1 x2) ∧ p2.left < r.left := fun h2 => by
    obtain ⟨h1, v2, less2⟩ := ok2 h2
    obtain ⟨-, v1, less1⟩ := ok1 h1
    exact ⟨puts s x1 x2 valid v1 v2, by omega⟩
  exact (spec_ok _).mpr ⟨to2, all⟩

theorem Same.two {S A B : Type} {F : pass.Part S} {IA : pass.Part A} {IB : pass.Part B}
    {a : S → A} {b : S → B} {put : S → A → B → S} {n1 n2 : Str} {t : S}
    {From : S → Prop} {FromA : A → Prop} {FromB : B → Prop}
    (is : ∀ {P Stop Mark : Type} (I : pass.Pass P Stop Mark) s p, F.pass I s p = do
      let (r1, x1, p1) ← pass.then IA I (.Ok ()) n1 (a s) p
      let (r2, x2, p2) ← pass.then IB I r1 n2 (b s) p1
      ok (r2, (put s x1 x2), p2))
    (aSame : Same IA (a t) (fun _ => a t) FromA) (bSame : Same IB (b t) (fun _ => b t) FromB)
    (has : ∀ s, From s → FromA (a s) ∧ FromB (b s))
    (puts : put t (a t) (b t) = t) :
    Same F t (fun s => put s (a t) (b t)) From := by
  obtain ⟨b1, w1, g1⟩ := aSame
  obtain ⟨b2, w2, g2⟩ := bSame
  refine ⟨(b1 ++ b2), ?_, ?_⟩
  · intro w0 short
    rw [is]
    refine spec_bind (then_writes w1 (.Ok ()) n1 w0 (fun _ => short)) ?_
    rintro ⟨r1, x1, p1⟩ ok1
    dsimp only at ok1 ⊢
    have all1 : r1 = .Ok () → (x1 = a t) ∧
        p1.file.val = w0.file.val ++ b1 ∧ p1.file.val.length ≤ 16777216 := fun h => by
      obtain ⟨-, is1, file, short⟩ := ok1 h
      exact ⟨is1, file, short⟩
    refine spec_bind (then_writes w2 r1 n2 p1 (fun h => (all1 h).2.2)) ?_
    rintro ⟨r2, x2, p2⟩ ok2
    dsimp only at ok2 ⊢
    have all2 : r2 = .Ok () → (x1 = a t ∧ x2 = b t) ∧
        p2.file.val = w0.file.val ++ (b1 ++ b2) ∧ p2.file.val.length ≤ 16777216 := fun h => by
      obtain ⟨before, is2, file, short⟩ := ok2 h
      obtain ⟨its, file', -⟩ := all1 before
      exact ⟨⟨its, is2⟩, by rw [file, file']; simp, short⟩
    refine (spec_ok _).mpr fun h => ?_
    obtain ⟨⟨rfl, rfl⟩, file, short⟩ := all2 h
    exact ⟨puts, file, short⟩
  · intro s from' r0 there
    rw [is]
    obtain ⟨ha, hb⟩ := has s from'
    have has2 := there
    have has1 := has2.first
    refine spec_bind (then_reads (g1 _ ha) n1 r0 has1) ?_
    rintro ⟨r1, x1, p1⟩ ⟨rfl, rfl, after1⟩
    dsimp only at after1 ⊢
    refine spec_bind (then_reads (g2 _ hb) n2 p1 (has2.next after1)) ?_
    rintro ⟨r2, x2, p2⟩ ⟨rfl, rfl, after⟩
    dsimp only at after ⊢
    have after2 := after1.trans after
    rw [← List.length_append] at after2
    exact (spec_ok _).mpr ⟨rfl, rfl, after2⟩

theorem Safe.three {S A B C : Type} {F : pass.Part S} {IA : pass.Part A} {IB : pass.Part B} {IC : pass.Part C}
    {a : S → A} {b : S → B} {c : S → C} {put : S → A → B → C → S} {n1 n2 n3 : Str}
    {V : S → Prop} {VA : A → Prop} {VB : B → Prop} {VC : C → Prop}
    (is : ∀ {P Stop Mark : Type} (I : pass.Pass P Stop Mark) s p, F.pass I s p = do
      let (r1, x1, p1) ← pass.then IA I (.Ok ()) n1 (a s) p
      let (r2, x2, p2) ← pass.then IB I r1 n2 (b s) p1
      let (r3, x3, p3) ← pass.then IC I r2 n3 (c s) p2
      ok (r3, (put s x1 x2 x3), p3))
    (aSafe : Safe IA VA) (bSafe : Safe IB VB) (cSafe : Safe IC VC)
    (has : ∀ s, V s → VA (a s) ∧ VB (b s) ∧ VC (c s))
    (puts : ∀ s x1 x2 x3, V s → VA x1 → VB x2 → VC x3 → V (put s x1 x2 x3)) :
    Safe F V := by
  intro s r valid fine
  rw [is]
  obtain ⟨ha, hb, hc⟩ := has s valid
  refine spec_bind (then_safe aSafe (.Ok ()) n1 (a s) r ha fine) ?_
  rintro ⟨r1, x1, p1⟩ ⟨to1, ok1⟩
  dsimp only at to1 ok1 ⊢
  refine spec_bind (then_safe bSafe r1 n2 (b s) p1 hb (to1.fine fine)) ?_
  rintro ⟨r2, x2, p2⟩ ⟨near, ok2⟩
  dsimp only at near ok2 ⊢
  have to2 := to1.trans near
  refine spec_bind (then_safe cSafe r2 n3 (c s) p2 hc (to2.fine fine)) ?_
  rintro ⟨r3, x3, p3⟩ ⟨near, ok3⟩
  dsimp only at near ok3 ⊢
  have to3 := to2.trans near
  have all : r3 = .Ok () → V (put s x1 x2 x3) ∧ p3.left < r.left := fun h3 => by
    obtain ⟨h2, v3, less3⟩ := ok3 h3
    obtain ⟨h1, v2, less2⟩ := ok2 h2
    obtain ⟨-, v1, less1⟩ := ok1 h1
    exact ⟨puts s x1 x2 x3 valid v1 v2 v3, by omega⟩
  exact (spec_ok _).mpr ⟨to3, all⟩

theorem Same.three {S A B C : Type} {F : pass.Part S} {IA : pass.Part A} {IB : pass.Part B} {IC : pass.Part C}
    {a : S → A} {b : S → B} {c : S → C} {put : S → A → B → C → S} {n1 n2 n3 : Str} {t : S}
    {From : S → Prop} {FromA : A → Prop} {FromB : B → Prop} {FromC : C → Prop}
    (is : ∀ {P Stop Mark : Type} (I : pass.Pass P Stop Mark) s p, F.pass I s p = do
      let (r1, x1, p1) ← pass.then IA I (.Ok ()) n1 (a s) p
      let (r2, x2, p2) ← pass.then IB I r1 n2 (b s) p1
      let (r3, x3, p3) ← pass.then IC I r2 n3 (c s) p2
      ok (r3, (put s x1 x2 x3), p3))
    (aSame : Same IA (a t) (fun _ => a t) FromA) (bSame : Same IB (b t) (fun _ => b t) FromB) (cSame : Same IC (c t) (fun _ => c t) FromC)
    (has : ∀ s, From s → FromA (a s) ∧ FromB (b s) ∧ FromC (c s))
    (puts : put t (a t) (b t) (c t) = t) :
    Same F t (fun s => put s (a t) (b t) (c t)) From := by
  obtain ⟨b1, w1, g1⟩ := aSame
  obtain ⟨b2, w2, g2⟩ := bSame
  obtain ⟨b3, w3, g3⟩ := cSame
  refine ⟨((b1 ++ b2) ++ b3), ?_, ?_⟩
  · intro w0 short
    rw [is]
    refine spec_bind (then_writes w1 (.Ok ()) n1 w0 (fun _ => short)) ?_
    rintro ⟨r1, x1, p1⟩ ok1
    dsimp only at ok1 ⊢
    have all1 : r1 = .Ok () → (x1 = a t) ∧
        p1.file.val = w0.file.val ++ b1 ∧ p1.file.val.length ≤ 16777216 := fun h => by
      obtain ⟨-, is1, file, short⟩ := ok1 h
      exact ⟨is1, file, short⟩
    refine spec_bind (then_writes w2 r1 n2 p1 (fun h => (all1 h).2.2)) ?_
    rintro ⟨r2, x2, p2⟩ ok2
    dsimp only at ok2 ⊢
    have all2 : r2 = .Ok () → (x1 = a t ∧ x2 = b t) ∧
        p2.file.val = w0.file.val ++ (b1 ++ b2) ∧ p2.file.val.length ≤ 16777216 := fun h => by
      obtain ⟨before, is2, file, short⟩ := ok2 h
      obtain ⟨its, file', -⟩ := all1 before
      exact ⟨⟨its, is2⟩, by rw [file, file']; simp, short⟩
    refine spec_bind (then_writes w3 r2 n3 p2 (fun h => (all2 h).2.2)) ?_
    rintro ⟨r3, x3, p3⟩ ok3
    dsimp only at ok3 ⊢
    have all3 : r3 = .Ok () → (x1 = a t ∧ x2 = b t ∧ x3 = c t) ∧
        p3.file.val = w0.file.val ++ ((b1 ++ b2) ++ b3) ∧ p3.file.val.length ≤ 16777216 := fun h => by
      obtain ⟨before, is3, file, short⟩ := ok3 h
      obtain ⟨its, file', -⟩ := all2 before
      exact ⟨⟨its.1, its.2, is3⟩, by rw [file, file']; simp, short⟩
    refine (spec_ok _).mpr fun h => ?_
    obtain ⟨⟨rfl, rfl, rfl⟩, file, short⟩ := all3 h
    exact ⟨puts, file, short⟩
  · intro s from' r0 there
    rw [is]
    obtain ⟨ha, hb, hc⟩ := has s from'
    have has3 := there
    have has2 := has3.first
    have has1 := has2.first
    refine spec_bind (then_reads (g1 _ ha) n1 r0 has1) ?_
    rintro ⟨r1, x1, p1⟩ ⟨rfl, rfl, after1⟩
    dsimp only at after1 ⊢
    refine spec_bind (then_reads (g2 _ hb) n2 p1 (has2.next after1)) ?_
    rintro ⟨r2, x2, p2⟩ ⟨rfl, rfl, after⟩
    dsimp only at after ⊢
    have after2 := after1.trans after
    rw [← List.length_append] at after2
    refine spec_bind (then_reads (g3 _ hc) n3 p2 (has3.next after2)) ?_
    rintro ⟨r3, x3, p3⟩ ⟨rfl, rfl, after⟩
    dsimp only at after ⊢
    have after3 := after2.trans after
    rw [← List.length_append] at after3
    exact (spec_ok _).mpr ⟨rfl, rfl, after3⟩

theorem Safe.four {S A B C D : Type} {F : pass.Part S} {IA : pass.Part A} {IB : pass.Part B} {IC : pass.Part C} {ID : pass.Part D}
    {a : S → A} {b : S → B} {c : S → C} {d : S → D} {put : S → A → B → C → D → S} {n1 n2 n3 n4 : Str}
    {V : S → Prop} {VA : A → Prop} {VB : B → Prop} {VC : C → Prop} {VD : D → Prop}
    (is : ∀ {P Stop Mark : Type} (I : pass.Pass P Stop Mark) s p, F.pass I s p = do
      let (r1, x1, p1) ← pass.then IA I (.Ok ()) n1 (a s) p
      let (r2, x2, p2) ← pass.then IB I r1 n2 (b s) p1
      let (r3, x3, p3) ← pass.then IC I r2 n3 (c s) p2
      let (r4, x4, p4) ← pass.then ID I r3 n4 (d s) p3
      ok (r4, (put s x1 x2 x3 x4), p4))
    (aSafe : Safe IA VA) (bSafe : Safe IB VB) (cSafe : Safe IC VC) (dSafe : Safe ID VD)
    (has : ∀ s, V s → VA (a s) ∧ VB (b s) ∧ VC (c s) ∧ VD (d s))
    (puts : ∀ s x1 x2 x3 x4, V s → VA x1 → VB x2 → VC x3 → VD x4 → V (put s x1 x2 x3 x4)) :
    Safe F V := by
  intro s r valid fine
  rw [is]
  obtain ⟨ha, hb, hc, hd⟩ := has s valid
  refine spec_bind (then_safe aSafe (.Ok ()) n1 (a s) r ha fine) ?_
  rintro ⟨r1, x1, p1⟩ ⟨to1, ok1⟩
  dsimp only at to1 ok1 ⊢
  refine spec_bind (then_safe bSafe r1 n2 (b s) p1 hb (to1.fine fine)) ?_
  rintro ⟨r2, x2, p2⟩ ⟨near, ok2⟩
  dsimp only at near ok2 ⊢
  have to2 := to1.trans near
  refine spec_bind (then_safe cSafe r2 n3 (c s) p2 hc (to2.fine fine)) ?_
  rintro ⟨r3, x3, p3⟩ ⟨near, ok3⟩
  dsimp only at near ok3 ⊢
  have to3 := to2.trans near
  refine spec_bind (then_safe dSafe r3 n4 (d s) p3 hd (to3.fine fine)) ?_
  rintro ⟨r4, x4, p4⟩ ⟨near, ok4⟩
  dsimp only at near ok4 ⊢
  have to4 := to3.trans near
  have all : r4 = .Ok () → V (put s x1 x2 x3 x4) ∧ p4.left < r.left := fun h4 => by
    obtain ⟨h3, v4, less4⟩ := ok4 h4
    obtain ⟨h2, v3, less3⟩ := ok3 h3
    obtain ⟨h1, v2, less2⟩ := ok2 h2
    obtain ⟨-, v1, less1⟩ := ok1 h1
    exact ⟨puts s x1 x2 x3 x4 valid v1 v2 v3 v4, by omega⟩
  exact (spec_ok _).mpr ⟨to4, all⟩

theorem Same.four {S A B C D : Type} {F : pass.Part S} {IA : pass.Part A} {IB : pass.Part B} {IC : pass.Part C} {ID : pass.Part D}
    {a : S → A} {b : S → B} {c : S → C} {d : S → D} {put : S → A → B → C → D → S} {n1 n2 n3 n4 : Str} {t : S}
    {From : S → Prop} {FromA : A → Prop} {FromB : B → Prop} {FromC : C → Prop} {FromD : D → Prop}
    (is : ∀ {P Stop Mark : Type} (I : pass.Pass P Stop Mark) s p, F.pass I s p = do
      let (r1, x1, p1) ← pass.then IA I (.Ok ()) n1 (a s) p
      let (r2, x2, p2) ← pass.then IB I r1 n2 (b s) p1
      let (r3, x3, p3) ← pass.then IC I r2 n3 (c s) p2
      let (r4, x4, p4) ← pass.then ID I r3 n4 (d s) p3
      ok (r4, (put s x1 x2 x3 x4), p4))
    (aSame : Same IA (a t) (fun _ => a t) FromA) (bSame : Same IB (b t) (fun _ => b t) FromB) (cSame : Same IC (c t) (fun _ => c t) FromC) (dSame : Same ID (d t) (fun _ => d t) FromD)
    (has : ∀ s, From s → FromA (a s) ∧ FromB (b s) ∧ FromC (c s) ∧ FromD (d s))
    (puts : put t (a t) (b t) (c t) (d t) = t) :
    Same F t (fun s => put s (a t) (b t) (c t) (d t)) From := by
  obtain ⟨b1, w1, g1⟩ := aSame
  obtain ⟨b2, w2, g2⟩ := bSame
  obtain ⟨b3, w3, g3⟩ := cSame
  obtain ⟨b4, w4, g4⟩ := dSame
  refine ⟨(((b1 ++ b2) ++ b3) ++ b4), ?_, ?_⟩
  · intro w0 short
    rw [is]
    refine spec_bind (then_writes w1 (.Ok ()) n1 w0 (fun _ => short)) ?_
    rintro ⟨r1, x1, p1⟩ ok1
    dsimp only at ok1 ⊢
    have all1 : r1 = .Ok () → (x1 = a t) ∧
        p1.file.val = w0.file.val ++ b1 ∧ p1.file.val.length ≤ 16777216 := fun h => by
      obtain ⟨-, is1, file, short⟩ := ok1 h
      exact ⟨is1, file, short⟩
    refine spec_bind (then_writes w2 r1 n2 p1 (fun h => (all1 h).2.2)) ?_
    rintro ⟨r2, x2, p2⟩ ok2
    dsimp only at ok2 ⊢
    have all2 : r2 = .Ok () → (x1 = a t ∧ x2 = b t) ∧
        p2.file.val = w0.file.val ++ (b1 ++ b2) ∧ p2.file.val.length ≤ 16777216 := fun h => by
      obtain ⟨before, is2, file, short⟩ := ok2 h
      obtain ⟨its, file', -⟩ := all1 before
      exact ⟨⟨its, is2⟩, by rw [file, file']; simp, short⟩
    refine spec_bind (then_writes w3 r2 n3 p2 (fun h => (all2 h).2.2)) ?_
    rintro ⟨r3, x3, p3⟩ ok3
    dsimp only at ok3 ⊢
    have all3 : r3 = .Ok () → (x1 = a t ∧ x2 = b t ∧ x3 = c t) ∧
        p3.file.val = w0.file.val ++ ((b1 ++ b2) ++ b3) ∧ p3.file.val.length ≤ 16777216 := fun h => by
      obtain ⟨before, is3, file, short⟩ := ok3 h
      obtain ⟨its, file', -⟩ := all2 before
      exact ⟨⟨its.1, its.2, is3⟩, by rw [file, file']; simp, short⟩
    refine spec_bind (then_writes w4 r3 n4 p3 (fun h => (all3 h).2.2)) ?_
    rintro ⟨r4, x4, p4⟩ ok4
    dsimp only at ok4 ⊢
    have all4 : r4 = .Ok () → (x1 = a t ∧ x2 = b t ∧ x3 = c t ∧ x4 = d t) ∧
        p4.file.val = w0.file.val ++ (((b1 ++ b2) ++ b3) ++ b4) ∧ p4.file.val.length ≤ 16777216 := fun h => by
      obtain ⟨before, is4, file, short⟩ := ok4 h
      obtain ⟨its, file', -⟩ := all3 before
      exact ⟨⟨its.1, its.2.1, its.2.2, is4⟩, by rw [file, file']; simp, short⟩
    refine (spec_ok _).mpr fun h => ?_
    obtain ⟨⟨rfl, rfl, rfl, rfl⟩, file, short⟩ := all4 h
    exact ⟨puts, file, short⟩
  · intro s from' r0 there
    rw [is]
    obtain ⟨ha, hb, hc, hd⟩ := has s from'
    have has4 := there
    have has3 := has4.first
    have has2 := has3.first
    have has1 := has2.first
    refine spec_bind (then_reads (g1 _ ha) n1 r0 has1) ?_
    rintro ⟨r1, x1, p1⟩ ⟨rfl, rfl, after1⟩
    dsimp only at after1 ⊢
    refine spec_bind (then_reads (g2 _ hb) n2 p1 (has2.next after1)) ?_
    rintro ⟨r2, x2, p2⟩ ⟨rfl, rfl, after⟩
    dsimp only at after ⊢
    have after2 := after1.trans after
    rw [← List.length_append] at after2
    refine spec_bind (then_reads (g3 _ hc) n3 p2 (has3.next after2)) ?_
    rintro ⟨r3, x3, p3⟩ ⟨rfl, rfl, after⟩
    dsimp only at after ⊢
    have after3 := after2.trans after
    rw [← List.length_append] at after3
    refine spec_bind (then_reads (g4 _ hd) n4 p3 (has4.next after3)) ?_
    rintro ⟨r4, x4, p4⟩ ⟨rfl, rfl, after⟩
    dsimp only at after ⊢
    have after4 := after3.trans after
    rw [← List.length_append] at after4
    exact (spec_ok _).mpr ⟨rfl, rfl, after4⟩

theorem Safe.more {S A B C D : Type} {F : pass.Part S} {More : pass.Part S} {IA : pass.Part A} {IB : pass.Part B} {IC : pass.Part C} {ID : pass.Part D}
    {a : S → A} {b : S → B} {c : S → C} {d : S → D} {put : S → A → B → C → D → S} {n1 n2 n3 n4 : Str}
    {V : S → Prop} {VA : A → Prop} {VB : B → Prop} {VC : C → Prop} {VD : D → Prop}
    (is : ∀ {P Stop Mark : Type} (I : pass.Pass P Stop Mark) s p, F.pass I s p = do
      let (r1, x1, p1) ← pass.then IA I (.Ok ()) n1 (a s) p
      let (r2, x2, p2) ← pass.then IB I r1 n2 (b s) p1
      let (r3, x3, p3) ← pass.then IC I r2 n3 (c s) p2
      let (r4, x4, p4) ← pass.then ID I r3 n4 (d s) p3
      match r4 with
      | .Ok _ => More.pass I (put s x1 x2 x3 x4) p4
      | .Err _ => ok (r4, (put s x1 x2 x3 x4), p4))
    (aSafe : Safe IA VA) (bSafe : Safe IB VB) (cSafe : Safe IC VC) (dSafe : Safe ID VD) (rest : Safe More V)
    (has : ∀ s, V s → VA (a s) ∧ VB (b s) ∧ VC (c s) ∧ VD (d s))
    (puts : ∀ s x1 x2 x3 x4, V s → VA x1 → VB x2 → VC x3 → VD x4 → V (put s x1 x2 x3 x4)) :
    Safe F V := by
  intro s r valid fine
  rw [is]
  obtain ⟨ha, hb, hc, hd⟩ := has s valid
  refine spec_bind (then_safe aSafe (.Ok ()) n1 (a s) r ha fine) ?_
  rintro ⟨r1, x1, p1⟩ ⟨to1, ok1⟩
  dsimp only at to1 ok1 ⊢
  refine spec_bind (then_safe bSafe r1 n2 (b s) p1 hb (to1.fine fine)) ?_
  rintro ⟨r2, x2, p2⟩ ⟨near, ok2⟩
  dsimp only at near ok2 ⊢
  have to2 := to1.trans near
  refine spec_bind (then_safe cSafe r2 n3 (c s) p2 hc (to2.fine fine)) ?_
  rintro ⟨r3, x3, p3⟩ ⟨near, ok3⟩
  dsimp only at near ok3 ⊢
  have to3 := to2.trans near
  refine spec_bind (then_safe dSafe r3 n4 (d s) p3 hd (to3.fine fine)) ?_
  rintro ⟨r4, x4, p4⟩ ⟨near, ok4⟩
  dsimp only at near ok4 ⊢
  have to4 := to3.trans near
  have all : r4 = .Ok () → V (put s x1 x2 x3 x4) ∧ p4.left < r.left := fun h4 => by
    obtain ⟨h3, v4, less4⟩ := ok4 h4
    obtain ⟨h2, v3, less3⟩ := ok3 h3
    obtain ⟨h1, v2, less2⟩ := ok2 h2
    obtain ⟨-, v1, less1⟩ := ok1 h1
    exact ⟨puts s x1 x2 x3 x4 valid v1 v2 v3 v4, by omega⟩
  cases r4 with
  | Err e => exact (spec_ok _).mpr ⟨to4, by simp⟩
  | Ok u =>
    obtain ⟨v, less⟩ := all rfl
    refine spec_mono (rest _ _ v (to4.fine fine)) ?_
    rintro x ⟨to', ok'⟩
    exact ⟨to4.trans to', fun h => ⟨(ok' h).1, Nat.lt_trans (ok' h).2 less⟩⟩

theorem Same.more {S A B C D : Type} {F : pass.Part S} {More : pass.Part S} {IA : pass.Part A} {IB : pass.Part B} {IC : pass.Part C} {ID : pass.Part D}
    {a : S → A} {b : S → B} {c : S → C} {d : S → D} {put : S → A → B → C → D → S} {n1 n2 n3 n4 : Str} {t : S}
    {From : S → Prop} {FromA : A → Prop} {FromB : B → Prop} {FromC : C → Prop} {FromD : D → Prop} {FromMore : S → Prop} {set : S → S}
    (is : ∀ {P Stop Mark : Type} (I : pass.Pass P Stop Mark) s p, F.pass I s p = do
      let (r1, x1, p1) ← pass.then IA I (.Ok ()) n1 (a s) p
      let (r2, x2, p2) ← pass.then IB I r1 n2 (b s) p1
      let (r3, x3, p3) ← pass.then IC I r2 n3 (c s) p2
      let (r4, x4, p4) ← pass.then ID I r3 n4 (d s) p3
      match r4 with
      | .Ok _ => More.pass I (put s x1 x2 x3 x4) p4
      | .Err _ => ok (r4, (put s x1 x2 x3 x4), p4))
    (aSame : Same IA (a t) (fun _ => a t) FromA) (bSame : Same IB (b t) (fun _ => b t) FromB) (cSame : Same IC (c t) (fun _ => c t) FromC) (dSame : Same ID (d t) (fun _ => d t) FromD) (rest : Same More t set FromMore)
    (has : ∀ s, From s → FromA (a s) ∧ FromB (b s) ∧ FromC (c s) ∧ FromD (d s) ∧ FromMore (put s (a t) (b t) (c t) (d t)))
    (puts : put t (a t) (b t) (c t) (d t) = t) :
    Same F t (fun s => set (put s (a t) (b t) (c t) (d t))) From := by
  obtain ⟨b1, w1, g1⟩ := aSame
  obtain ⟨b2, w2, g2⟩ := bSame
  obtain ⟨b3, w3, g3⟩ := cSame
  obtain ⟨b4, w4, g4⟩ := dSame
  obtain ⟨more, w, g⟩ := rest
  refine ⟨((((b1 ++ b2) ++ b3) ++ b4) ++ more), ?_, ?_⟩
  · intro w0 short
    rw [is]
    refine spec_bind (then_writes w1 (.Ok ()) n1 w0 (fun _ => short)) ?_
    rintro ⟨r1, x1, p1⟩ ok1
    dsimp only at ok1 ⊢
    have all1 : r1 = .Ok () → (x1 = a t) ∧
        p1.file.val = w0.file.val ++ b1 ∧ p1.file.val.length ≤ 16777216 := fun h => by
      obtain ⟨-, is1, file, short⟩ := ok1 h
      exact ⟨is1, file, short⟩
    refine spec_bind (then_writes w2 r1 n2 p1 (fun h => (all1 h).2.2)) ?_
    rintro ⟨r2, x2, p2⟩ ok2
    dsimp only at ok2 ⊢
    have all2 : r2 = .Ok () → (x1 = a t ∧ x2 = b t) ∧
        p2.file.val = w0.file.val ++ (b1 ++ b2) ∧ p2.file.val.length ≤ 16777216 := fun h => by
      obtain ⟨before, is2, file, short⟩ := ok2 h
      obtain ⟨its, file', -⟩ := all1 before
      exact ⟨⟨its, is2⟩, by rw [file, file']; simp, short⟩
    refine spec_bind (then_writes w3 r2 n3 p2 (fun h => (all2 h).2.2)) ?_
    rintro ⟨r3, x3, p3⟩ ok3
    dsimp only at ok3 ⊢
    have all3 : r3 = .Ok () → (x1 = a t ∧ x2 = b t ∧ x3 = c t) ∧
        p3.file.val = w0.file.val ++ ((b1 ++ b2) ++ b3) ∧ p3.file.val.length ≤ 16777216 := fun h => by
      obtain ⟨before, is3, file, short⟩ := ok3 h
      obtain ⟨its, file', -⟩ := all2 before
      exact ⟨⟨its.1, its.2, is3⟩, by rw [file, file']; simp, short⟩
    refine spec_bind (then_writes w4 r3 n4 p3 (fun h => (all3 h).2.2)) ?_
    rintro ⟨r4, x4, p4⟩ ok4
    dsimp only at ok4 ⊢
    have all4 : r4 = .Ok () → (x1 = a t ∧ x2 = b t ∧ x3 = c t ∧ x4 = d t) ∧
        p4.file.val = w0.file.val ++ (((b1 ++ b2) ++ b3) ++ b4) ∧ p4.file.val.length ≤ 16777216 := fun h => by
      obtain ⟨before, is4, file, short⟩ := ok4 h
      obtain ⟨its, file', -⟩ := all3 before
      exact ⟨⟨its.1, its.2.1, its.2.2, is4⟩, by rw [file, file']; simp, short⟩
    cases r4 with
    | Err e => simp
    | Ok u =>
      obtain ⟨⟨rfl, rfl, rfl, rfl⟩, file, short⟩ := all4 rfl
      change More.pass writing (put t (a t) (b t) (c t) (d t)) p4 ⦃ _ ⦄
      rw [puts]
      refine spec_mono (w p4 short) ?_
      rintro x ok' h
      obtain ⟨its, file', short'⟩ := ok' h
      exact ⟨its, by rw [file', file]; simp, short'⟩
  · intro s from' r0 there
    rw [is]
    obtain ⟨ha, hb, hc, hd, hmore⟩ := has s from'
    have has4 := there.first
    have has3 := has4.first
    have has2 := has3.first
    have has1 := has2.first
    refine spec_bind (then_reads (g1 _ ha) n1 r0 has1) ?_
    rintro ⟨r1, x1, p1⟩ ⟨rfl, rfl, after1⟩
    dsimp only at after1 ⊢
    refine spec_bind (then_reads (g2 _ hb) n2 p1 (has2.next after1)) ?_
    rintro ⟨r2, x2, p2⟩ ⟨rfl, rfl, after⟩
    dsimp only at after ⊢
    have after2 := after1.trans after
    rw [← List.length_append] at after2
    refine spec_bind (then_reads (g3 _ hc) n3 p2 (has3.next after2)) ?_
    rintro ⟨r3, x3, p3⟩ ⟨rfl, rfl, after⟩
    dsimp only at after ⊢
    have after3 := after2.trans after
    rw [← List.length_append] at after3
    refine spec_bind (then_reads (g4 _ hd) n4 p3 (has4.next after3)) ?_
    rintro ⟨r4, x4, p4⟩ ⟨rfl, rfl, after⟩
    dsimp only at after ⊢
    have after4 := after3.trans after
    rw [← List.length_append] at after4
    refine spec_mono (g _ hmore p4 (there.next after4)) ?_
    rintro x ⟨ok', its, after⟩
    refine ⟨ok', its, ?_⟩
    rw [List.length_append]
    exact after4.trans after

/-! ## Both together: what a record needs is that each field is `Good` -/

/-- What is `Valid` in a record is so in each field, and the other way round. -/
macro "each_field" : tactic => `(tactic| (intros; first | assumption | rfl | simp_all [Any]))

/-- What is put can be said in another way. -/
theorem Good.as {T : Type} {I : pass.Part T} {Valid From : T → Prop} {set set' : T → T → T}
    (h : Good I Valid From set) (is : ∀ t s, set t s = set' t s) : Good I Valid From set' := by
  obtain rfl : set = set' := by funext t s; exact is t s
  exact h

/-- Of a record all fields are put. -/
theorem Good.whole {T : Type} {I : pass.Part T} {Valid From : T → Prop} {set : T → T → T}
    (h : Good I Valid From set) (all : ∀ t s, set t s = t := by each_field) : Good I Valid From := by
  obtain rfl : set = fun t _ => t := by funext t s; exact all t s
  exact h

theorem Good.one {S A : Type} {F : pass.Part S} {IA : pass.Part A}
    {a : S → A} {put : S → A → S} {n1 : Str}
    {V From : S → Prop} {VA FromA : A → Prop}
    (is : ∀ {P Stop Mark : Type} (I : pass.Pass P Stop Mark) s p, F.pass I s p = do
      let (r1, x1, p1) ← pass.then IA I (.Ok ()) n1 (a s) p
      ok (r1, (put s x1), p1))
    (aGood : Good IA VA FromA)
    (has : ∀ s, V s → VA (a s) := by each_field)
    (puts : ∀ s x1, V s → VA x1 → V (put s x1) := by each_field)
    (starts : ∀ s, From s → FromA (a s) := by each_field)
    (again : ∀ t, put t (a t) = t := by each_field) :
    Good F V From (fun (t s : S) => put s (a t)) :=
  ⟨.one is aGood.safe has puts, fun t v =>
    .one is (aGood.same _ (has t v)) starts (again t)⟩

theorem Good.two {S A B : Type} {F : pass.Part S} {IA : pass.Part A} {IB : pass.Part B}
    {a : S → A} {b : S → B} {put : S → A → B → S} {n1 n2 : Str}
    {V From : S → Prop} {VA FromA : A → Prop} {VB FromB : B → Prop}
    (is : ∀ {P Stop Mark : Type} (I : pass.Pass P Stop Mark) s p, F.pass I s p = do
      let (r1, x1, p1) ← pass.then IA I (.Ok ()) n1 (a s) p
      let (r2, x2, p2) ← pass.then IB I r1 n2 (b s) p1
      ok (r2, (put s x1 x2), p2))
    (aGood : Good IA VA FromA) (bGood : Good IB VB FromB)
    (has : ∀ s, V s → VA (a s) ∧ VB (b s) := by each_field)
    (puts : ∀ s x1 x2, V s → VA x1 → VB x2 → V (put s x1 x2) := by each_field)
    (starts : ∀ s, From s → FromA (a s) ∧ FromB (b s) := by each_field)
    (again : ∀ t, put t (a t) (b t) = t := by each_field) :
    Good F V From (fun (t s : S) => put s (a t) (b t)) :=
  ⟨.two is aGood.safe bGood.safe has puts, fun t v =>
    .two is (aGood.same _ (has t v).1) (bGood.same _ (has t v).2) starts (again t)⟩

theorem Good.three {S A B C : Type} {F : pass.Part S} {IA : pass.Part A} {IB : pass.Part B} {IC : pass.Part C}
    {a : S → A} {b : S → B} {c : S → C} {put : S → A → B → C → S} {n1 n2 n3 : Str}
    {V From : S → Prop} {VA FromA : A → Prop} {VB FromB : B → Prop} {VC FromC : C → Prop}
    (is : ∀ {P Stop Mark : Type} (I : pass.Pass P Stop Mark) s p, F.pass I s p = do
      let (r1, x1, p1) ← pass.then IA I (.Ok ()) n1 (a s) p
      let (r2, x2, p2) ← pass.then IB I r1 n2 (b s) p1
      let (r3, x3, p3) ← pass.then IC I r2 n3 (c s) p2
      ok (r3, (put s x1 x2 x3), p3))
    (aGood : Good IA VA FromA) (bGood : Good IB VB FromB) (cGood : Good IC VC FromC)
    (has : ∀ s, V s → VA (a s) ∧ VB (b s) ∧ VC (c s) := by each_field)
    (puts : ∀ s x1 x2 x3, V s → VA x1 → VB x2 → VC x3 → V (put s x1 x2 x3) := by each_field)
    (starts : ∀ s, From s → FromA (a s) ∧ FromB (b s) ∧ FromC (c s) := by each_field)
    (again : ∀ t, put t (a t) (b t) (c t) = t := by each_field) :
    Good F V From (fun (t s : S) => put s (a t) (b t) (c t)) :=
  ⟨.three is aGood.safe bGood.safe cGood.safe has puts, fun t v =>
    .three is (aGood.same _ (has t v).1) (bGood.same _ (has t v).2.1) (cGood.same _ (has t v).2.2) starts (again t)⟩

theorem Good.four {S A B C D : Type} {F : pass.Part S} {IA : pass.Part A} {IB : pass.Part B} {IC : pass.Part C} {ID : pass.Part D}
    {a : S → A} {b : S → B} {c : S → C} {d : S → D} {put : S → A → B → C → D → S} {n1 n2 n3 n4 : Str}
    {V From : S → Prop} {VA FromA : A → Prop} {VB FromB : B → Prop} {VC FromC : C → Prop} {VD FromD : D → Prop}
    (is : ∀ {P Stop Mark : Type} (I : pass.Pass P Stop Mark) s p, F.pass I s p = do
      let (r1, x1, p1) ← pass.then IA I (.Ok ()) n1 (a s) p
      let (r2, x2, p2) ← pass.then IB I r1 n2 (b s) p1
      let (r3, x3, p3) ← pass.then IC I r2 n3 (c s) p2
      let (r4, x4, p4) ← pass.then ID I r3 n4 (d s) p3
      ok (r4, (put s x1 x2 x3 x4), p4))
    (aGood : Good IA VA FromA) (bGood : Good IB VB FromB) (cGood : Good IC VC FromC) (dGood : Good ID VD FromD)
    (has : ∀ s, V s → VA (a s) ∧ VB (b s) ∧ VC (c s) ∧ VD (d s) := by each_field)
    (puts : ∀ s x1 x2 x3 x4, V s → VA x1 → VB x2 → VC x3 → VD x4 → V (put s x1 x2 x3 x4) := by each_field)
    (starts : ∀ s, From s → FromA (a s) ∧ FromB (b s) ∧ FromC (c s) ∧ FromD (d s) := by each_field)
    (again : ∀ t, put t (a t) (b t) (c t) (d t) = t := by each_field) :
    Good F V From (fun (t s : S) => put s (a t) (b t) (c t) (d t)) :=
  ⟨.four is aGood.safe bGood.safe cGood.safe dGood.safe has puts, fun t v =>
    .four is (aGood.same _ (has t v).1) (bGood.same _ (has t v).2.1) (cGood.same _ (has t v).2.2.1) (dGood.same _ (has t v).2.2.2) starts (again t)⟩

theorem Good.more {S A B C D : Type} {F More : pass.Part S} {IA : pass.Part A} {IB : pass.Part B} {IC : pass.Part C} {ID : pass.Part D}
    {a : S → A} {b : S → B} {c : S → C} {d : S → D} {put : S → A → B → C → D → S} {n1 n2 n3 n4 : Str}
    {V From FromMore : S → Prop} {VA FromA : A → Prop} {VB FromB : B → Prop} {VC FromC : C → Prop} {VD FromD : D → Prop} {set : S → S → S}
    (is : ∀ {P Stop Mark : Type} (I : pass.Pass P Stop Mark) s p, F.pass I s p = do
      let (r1, x1, p1) ← pass.then IA I (.Ok ()) n1 (a s) p
      let (r2, x2, p2) ← pass.then IB I r1 n2 (b s) p1
      let (r3, x3, p3) ← pass.then IC I r2 n3 (c s) p2
      let (r4, x4, p4) ← pass.then ID I r3 n4 (d s) p3
      match r4 with
      | .Ok _ => More.pass I (put s x1 x2 x3 x4) p4
      | .Err _ => ok (r4, (put s x1 x2 x3 x4), p4))
    (aGood : Good IA VA FromA) (bGood : Good IB VB FromB) (cGood : Good IC VC FromC) (dGood : Good ID VD FromD) (rest : Good More V FromMore set)
    (has : ∀ s, V s → VA (a s) ∧ VB (b s) ∧ VC (c s) ∧ VD (d s) := by each_field)
    (puts : ∀ s x1 x2 x3 x4, V s → VA x1 → VB x2 → VC x3 → VD x4 → V (put s x1 x2 x3 x4) := by each_field)
    (starts : ∀ t s : S, From s → FromA (a s) ∧ FromB (b s) ∧ FromC (c s) ∧ FromD (d s) ∧ FromMore (put s (a t) (b t) (c t) (d t)) := by each_field)
    (again : ∀ t, put t (a t) (b t) (c t) (d t) = t := by each_field) :
    Good F V From (fun (t s : S) => set t (put s (a t) (b t) (c t) (d t))) :=
  ⟨.more is aGood.safe bGood.safe cGood.safe dGood.safe rest.safe has puts, fun t v =>
    .more is (aGood.same _ (has t v).1) (bGood.same _ (has t v).2.1) (cGood.same _ (has t v).2.2.1) (dGood.same _ (has t v).2.2.2) (rest.same t v) (starts t) (again t)⟩

end savefile
