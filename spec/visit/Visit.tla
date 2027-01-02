------------------------------ MODULE Visit ---------------------------------
(* A named visit to the web client in runner/web/visit.js. A map outlives
   it. Two connected, already explored outdoor rooms stand for any two
   places and zero for no numbered room, including a bad Room.Info.
   A report stands for one fixed outfit, or its absence. Walking is one
   step to the other room (spec/walk.spock checks the route). An existing
   walk may continue while the map is hidden.

   The camera is runner/web/miniature.js, with a working canvas. A changed
   scene schedules one frame that reads the latest plan. When the visible
   canvas has a size and the browser processes animation frames, the
   pending draw eventually runs or loses its room. The scheduler need not
   give a hidden or destroyed canvas another frame. *)
EXTENDS Naturals
CONSTANT Fault
VARIABLES named, here, known, sky, outfit, walking, surface, expanded, frame
vars == <<named, here, known, sky, outfit, walking, surface, expanded, frame>>

Init ==
  /\ named = FALSE /\ here = 0 /\ known = FALSE /\ sky = FALSE /\ outfit = FALSE /\ walking = FALSE
  /\ surface = "map" /\ expanded = FALSE /\ frame = "clear"

TypeOK ==
  /\ named \in BOOLEAN /\ here \in 0..2 /\ known \in BOOLEAN
  /\ sky \in BOOLEAN /\ outfit \in BOOLEAN /\ walking \in BOOLEAN
  /\ surface \in {"hidden","map","room"} /\ expanded \in BOOLEAN
  /\ frame \in {"clear","pending","drawn"}

(* A fresh character or connection starts with a different map. A name
   repeated on the same connection also needs new live observations. *)
Reset(event) ==
  IF event = "death" /\ ~named THEN UNCHANGED vars ELSE
    /\ named' = (event \in {"fresh","refresh"})
    /\ here' = IF Fault = "death" /\ event = "death" THEN here ELSE 0
    /\ known' = (known /\ event # "fresh")
    /\ sky' = FALSE /\ outfit' = FALSE /\ walking' = FALSE
    /\ surface' = IF surface = "hidden" THEN "hidden" ELSE "map"
    /\ expanded' = FALSE /\ frame' = "clear"

(* Room and appearance reports can arrive in either order. The model
   observes whether a world update would cause a fresh draw. *)
Look(room) ==
  IF ~named THEN UNCHANGED vars ELSE
    /\ here' = room /\ known' = (known \/ room # 0)
    /\ sky' = (room # 0 \/ (Fault = "oldSky" /\ sky))
    /\ walking' = (walking /\ (room = here \/ Fault = "oldWalk"))
    /\ surface' = IF room = 0 /\ surface = "room" THEN "map" ELSE surface
    /\ frame' = IF room = 0 /\ Fault # "oldFrame" THEN "clear"
                ELSE IF surface = "room" /\ room # here THEN "pending" ELSE frame
    /\ UNCHANGED <<named, outfit, expanded>>

Appearance(has) ==
  IF ~named /\ Fault # "late" THEN UNCHANGED vars ELSE
    /\ outfit' = has
    /\ frame' = IF surface = "room" /\ outfit # has THEN "pending" ELSE frame
    /\ UNCHANGED <<named, here, known, sky, walking, surface, expanded>>

Walk ==
  /\ walking' = (walking \/ (surface = "map" /\ here # 0))
  /\ UNCHANGED <<named, here, known, sky, outfit, surface, expanded, frame>>

ToggleMap ==
  /\ surface' = IF surface = "hidden" THEN "map" ELSE "hidden"
  /\ frame' = "clear" /\ expanded' = FALSE
  /\ UNCHANGED <<named, here, known, sky, outfit, walking>>

ToggleRoom ==
  IF here = 0 \/ surface = "hidden" THEN UNCHANGED vars ELSE
    /\ surface' = IF surface = "map" THEN "room" ELSE "map"
    /\ frame' = IF surface = "map" THEN "pending" ELSE "clear"
    /\ UNCHANGED <<named, here, known, sky, outfit, walking, expanded>>

Expand ==
  /\ expanded' = IF known /\ surface # "hidden" THEN ~expanded ELSE expanded
  /\ UNCHANGED <<named, here, known, sky, outfit, walking, surface, frame>>

Turn ==
  /\ surface = "room" /\ frame' = "pending"
  /\ UNCHANGED <<named, here, known, sky, outfit, walking, surface, expanded>>

Paint ==
  /\ frame = "pending" /\ Fault # "stallFrameSettles"
  /\ frame' = "drawn"
  /\ UNCHANGED <<named, here, known, sky, outfit, walking, surface, expanded>>

Next ==
  \/ \E event \in {"fresh","refresh","death","leave"} : Reset(event)
  \/ \E room \in 0..2 : Look(room)
  \/ \E has \in BOOLEAN : Appearance(has)
  \/ Walk \/ ToggleMap \/ ToggleRoom \/ Expand \/ Turn \/ Paint

Spec == Init /\ [][Next]_vars /\ WF_vars(Paint)
PlacedIsLive == here # 0 => named /\ known
SkyFollowsRoom == sky = (here # 0)
OwnAppearance == outfit => named
WalkFromSight == walking => here # 0
CanExpand == expanded => known /\ surface # "hidden"
OnlyVisibleRoom == (frame # "clear") = (surface = "room") /\ (surface = "room" => here # 0)
FrameSettles == [](frame = "pending" => <>(frame # "pending"))
=============================================================================
