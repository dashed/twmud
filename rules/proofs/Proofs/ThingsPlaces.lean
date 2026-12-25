import Proofs.Within
import Proofs.Handles
import Claims.Things
open Aeneas Aeneas.Std Result WP

/-! What always holds of `Things`, and what that says of the numbers and the places. -/

namespace rules.handles

variable {T : Type}

/-! ## The book: whoever finds nothing never finds anything again -/

theorem Book.none_stays (book : Book T) (s : Step T) (b : Nat) (old : b < book.next)
    (none_ : (book.life b).found = none) : ((book.step s).life b).found = none := by
  cases s with
  | insert thing =>
    simp only [Book.step]
    split
    · exact none_
    · dsimp only
      rw [if_neg (by omega)]
      exact none_
  | change birth thing =>
    simp only [Book.step]
    split
    · cases h : book.life b <;> simp_all [Life.found, Life.changed]
    · exact none_
  | remove birth =>
    simp only [Book.step]
    split
    · cases h : book.life b <;> simp_all [Life.found, Life.removed]
    · exact none_

theorem Book.none_stays_all (steps : List (Step T)) (book : Book T) (b : Nat) (old : b < book.next)
    (none_ : (book.life b).found = none) : ((steps.foldl Book.step book).life b).found = none := by
  induction steps generalizing book with
  | nil => exact none_
  | cons s rest ih =>
    exact ih _ (Nat.lt_of_lt_of_le old (book.next_grows s)) (Book.none_stays book s b old none_)

theorem Book.old {book : Book T} (sound : book.Sound) {b : Nat} (there : (book.life b).found ≠ none) :
    b < book.next := by
  rcases Nat.lt_or_ge b book.next with h | h
  · exact h
  · rw [sound b h] at there; exact absurd rfl there

/-- A step about a thing that is not there changes nothing. -/
theorem Book.not_there (book : Book T) (b : Birth) (none_ : (book.life b.val).found = none) :
    book.step (.remove b) = book ∧ ∀ value, book.step (.change b value) = book := by
  constructor
  · simp only [Book.step]
    congr 1
    funext x
    split
    · next y => subst y; cases h : book.life b.val <;> simp_all [Life.removed, Life.found]
    · rfl
  · intro value
    simp only [Book.step]
    congr 1
    funext x
    split
    · next y => subst y; cases h : book.life b.val <;> simp_all [Life.changed, Life.found]
    · rfl

/-- What `remove` leaves in the book, one after the other. -/
theorem Book.removed_all (gone : List Birth) (book : Book T) (b : Birth) :
    (((gone.map Step.remove).foldl Book.step book).life b.val).found =
      if b ∈ gone then none else (book.life b.val).found := by
  induction gone generalizing book with
  | nil => simp
  | cons g rest ih =>
    simp only [List.map_cons, List.foldl_cons, ih, List.mem_cons]
    by_cases r : b ∈ rest
    · simp [r]
    · simp only [r, or_false, ite_false, Book.step]
      by_cases x : b = g
      · subst x
        simp only [ite_true]
        cases book.life b.val <;> rfl
      · have : b.val ≠ g.val := fun h => x (UScalar.eq_of_val_eq h)
        simp [x, this]

/-- What a number finds. -/
def Book.finds (book : Book T) (b : Birth) : Option T := (book.life b.val).found

end rules.handles

namespace rules.within
open rules.handles (Birth)
open rules.table (has_iff_key fewer)

/-! ## Who is where -/

/-- As many things as before, however often they moved. -/
theorem Good.refit {w w' : Within} {most m : Nat} (good : Good w most) (good' : Good w' m)
    (same : ∀ b, w'.hold b ≠ none → w.hold b ≠ none) : Good w' most := by
  refine { good' with fits := Nat.le_trans (fewer good'.ordered fun k hk => ?_) good.fits }
  obtain ⟨b, rfl⟩ := good'.births k (has_iff_key.mpr hk)
  exact same b hk

theorem Good.nodup {w : Within} {most : Nat} (good : Good w most) (h : Holder) : (w.list h).Nodup := by
  unfold Within.list sit
  exact good.once.sublist (List.Sublist.map _ List.filter_sublist)

/-- Things that are somewhere, each named once, are not more than there are. -/
theorem Good.no_more {w : Within} {most : Nat} (good : Good w most) {some_ : List Birth}
    (once : some_.Nodup) (there : ∀ b ∈ some_, w.hold b ≠ none) : some_.length ≤ most := by
  have := (List.subperm_of_subset once fun b hb => (good.all b).mpr (there b hb)).length_le
  have := good.as_many
  have := good.fits
  simp only [List.length_map, alloc.vec.Vec.length] at *
  omega

theorem moved_list {w w' : Within} {b : Birth} {h : Holder} (moved : Moved w w' b h) (k : Holder) :
    w'.list k = if k = h then b :: (w.list k).filter (· ≠ b) else (w.list k).filter (· ≠ b) := by
  have := moved.sits k.num
  by_cases y : k = h
  · subst y; simpa [Within.list] using this
  · have : ¬ k.num = h.num := fun x => y (within.num_injective x)
    simp_all [Within.list]

theorem taken_list {w w' : Within} {b : Birth} (taken : Taken w w' b) (k : Holder) :
    w'.list k = (w.list k).filter (· ≠ b) := taken.sits k.num

end rules.within

namespace rules.things
open rules.handles rules.within
open rules.table (answer)

variable {T : Type} {ONES : U8}

/-! ## Who is with whom -/

variable {place : Birth → Option Holder}

theorem IsWith.leads {places : List Holder} {c x : Birth} {h : Holder} (leads : Leads place c x)
    (at_ : place x = some h) (one : h ∈ places) : IsWith place places (.Member c) := by
  induction leads with
  | here => exact .over at_ (.one one)
  | over next _ ih => exact .over next (ih at_)

/-- Whoever does not come over what has moved comes where they came before. -/
theorem leads_unmoved {place' : Birth → Option Holder} {moved : List Birth}
    (same : ∀ x, x ∉ moved → place' x = place x) {c x : Birth} (leads : Leads place' c x)
    (free : ∀ m, Leads place c m → m ∉ moved) : Leads place c x := by
  induction leads with
  | here => exact .here _
  | @over a b d at_ _ ih =>
    have at' : place a = some (.Member d) := by rw [← same a (free a (.here a))]; exact at_
    exact .over at' (ih fun m h => free m (.over at' h))

/-! ## What always holds -/

/-- The two tables, and the book of the first one. -/
structure Whole (s : Things T ONES) (book : Book T) (most : Nat) : Prop where
  keeps : Keeps s.things book most
  good : Good s.within most
  both : ∀ b : Birth, (book.life b.val).found = none ↔ s.within.hold b = none
  inside : ∀ b c : Birth, s.within.hold b = some (.Member c) → (book.life c.val).found ≠ none
  ones : ∀ h, TakesOne ONES h → (s.within.list h).length ≤ 1

variable {s : Things T ONES} {book : Book T} {most : Nat}

theorem Whole.more (whole : Whole s book most) : Whole s book (most + 1) :=
  { whole with
    keeps := { whole.keeps with fits := Nat.le_succ_of_le whole.keeps.fits }
    good := whole.good.more }

theorem says_so (keeps : Keeps s.things book most) (good : Good s.within most) :
    Says s (Book.finds book) s.within.hold s.within.list := by
  have told := good.says
  refine ⟨fun b => ?_, fun b => ?_, fun h => ?_⟩
  · unfold Things.get; exact handles.get_finds keeps b
  · unfold Things.place; exact told.holder b
  · unfold Things.members; exact told.members h

theorem Whole.says (whole : Whole s book most) : Says s (Book.finds book) s.within.hold s.within.list :=
  says_so whole.keeps whole.good

/-- There is one answer only. -/
theorem Whole.said (whole : Whole s book most) {found : Birth → Option T} {place : Birth → Option Holder}
    {members : Holder → List Birth} (told : Says s found place members) :
    found = Book.finds book ∧ place = s.within.hold ∧ members = s.within.list := by
  have own := whole.says
  refine ⟨funext fun b => ?_, funext fun b => ?_, funext fun h => ?_⟩
  · have := told.get b; rw [own.get b] at this; exact (Result.ok_injective this).symm
  · have := told.place b; rw [own.place b] at this; exact (Result.ok_injective this).symm
  · obtain ⟨l, h1, h2⟩ := told.members h
    obtain ⟨l', h1', h2'⟩ := own.members h
    rw [h1] at h1'
    rw [← h2, ← h2', Result.ok_injective h1']

theorem new_is_whole (T : Type) (ONES : U8) :
    Things.new T ONES ⦃ s => Whole s (Book.empty T handles.NEVER) 0 ⦄ := by
  unfold Things.new handles.Handles.new
  apply spec_bind (handles.limited_keeps_a_book T _)
  intro h keeps
  apply spec_bind within.new_is_good
  intro w good
  simp only [spec_ok]
  have nobody : ∀ b, w.hold b = none := by
    intro b
    by_contra x
    have := good.no_more (some_ := [b]) (by simp) (by simpa using x)
    simp at this
  rw [handles.never] at keeps
  refine ⟨keeps, good, fun b => ⟨fun _ => nobody b, fun _ => rfl⟩, ?_, ?_⟩
  · intro b c at_; rw [nobody b] at at_; cases at_
  · intro h _
    have := good.no_more (good.nodup h) (fun b hb => by rw [(good.on_list b h).mp hb]; simp)
    dsimp only
    omega

end rules.things
