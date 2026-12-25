------------------------------ MODULE Midnight ------------------------------
(* In which order things happen as an hour of the game begins, and what the *)
(* game's clock shows to each of them. It matters at midnight: the programs *)
(* of monsters that wait for midnight wait for hour 24, and that hour is    *)
(* there only from the stroke until the date moves on.                      *)
(*                                                                          *)
(* Source: weather_and_time, another_hour and weather_change in             *)
(* src/weather.c, with the patches of compat/ applied; a bare number is a   *)
(* line of it. game/src/calendar/hour.rs is the same in Rust. What the date *)
(* is after any number of hours is in spec/calendar.spock.                  *)
(*                                                                          *)
(* The configs:                                                             *)
(*   Midnight.cfg    the patched server; every rule holds                   *)
(*   Chart.cfg       the same with two programs, small enough to draw       *)
(*   Recording.cfg   the real lengths, for checking recordings              *)
(*   Broken*.cfg     one deliberate mistake for each rule                   *)
(*                                                                          *)
(* Writers of each variable:                                                *)
(*   striking           Strike, Over                                        *)
(*   hour               Strike (161), MoveDate (552)                        *)
(*   day, month         MoveDate (553 to 563)                               *)
(*   stroke, last       Strike; what the rules need to remember             *)
(*   moved              Strike, MoveDate                                    *)
(*   given, told, sky   the step that does it; Strike clears them           *)
(*                                                                          *)
(* Left out: what the programs do, among them a monster that takes another  *)
(* one out of the game before its turn; the year and the moon, which move   *)
(* with the date; and `mode` 0 of another_hour, which nobody uses.          *)
EXTENDS Naturals

CONSTANTS
  Hours, Days, Months,  \* 24 in a day, 30 in a month, 12 in a year
  Programs,             \* the calls of mprog_weather_trigger and _trigger2
  None,

  \* What the server is built with. The comment gives the right value.
  DateMovesFirst,       \* FALSE: the hour is put into 0..23 before the
                        \*        programs of monsters run
  MonthToldTooSoon,     \* FALSE: the month is told before the year is
                        \*        turned, as in the original (560 there)
  WeatherFirst,         \* FALSE: the weather changes before the date moves
  MidnightMissed        \* FALSE: the date does not move at 24, but an hour later

VARIABLES
  striking,   \* an hour has struck, and not all that follows is done
  hour, day, month,     \* what the game's clock shows (time_info)
  stroke,     \* the hour that struck last, 1 to 24
  last,       \* the day and the month on which it struck
  moved,      \* the date has moved on since
  given,      \* the hour and the day that each program was given, or None
  told,       \* the month that players outdoors were told of, or None
  sky         \* the month by which the weather changed, or None

vars == <<striking, hour, day, month, stroke, last, moved, given, told, sky>>

TypeOK ==
  /\ striking \in BOOLEAN
  /\ hour \in 0..Hours
  /\ day \in 0..Days - 1
  /\ month \in 0..Months - 1
  /\ stroke \in 0..Hours
  /\ last \in [day: 0..Days - 1, month: 0..Months - 1]
  /\ moved \in BOOLEAN
  /\ given \in [Programs -> [hour: 0..Hours, day: 0..Days - 1] \cup {None}]
  /\ told \in 0..Months \cup {None}
  /\ sky \in 0..Months - 1 \cup {None}

\* A server starts at any hour (reset_time in db.c).
Init ==
  /\ striking = FALSE
  /\ hour \in 0..Hours - 1
  /\ day \in 0..Days - 1
  /\ month \in 0..Months - 1
  /\ stroke = hour
  /\ last = [day |-> day, month |-> month]
  /\ moved = TRUE
  /\ given = [p \in Programs |-> None]
  /\ told = None
  /\ sky = None

AllHaveRun == \A p \in Programs : given[p] # None
MonthBegins == moved /\ month # last.month

------------------------------------------------------------------------------
\* 161
Strike ==
  /\ ~striking
  /\ striking' = TRUE
  /\ hour' = hour + 1
  /\ stroke' = hour + 1
  /\ last' = [day |-> day, month |-> month]
  /\ moved' = FALSE
  /\ given' = [p \in Programs |-> None]
  /\ told' = None
  /\ sky' = None
  /\ UNCHANGED <<day, month>>

\* 164 to 542: what belongs to this hour. It comes before all the others. At 3
\* and at 20 plants grow: game/src/plants.rs.
HourHappens ==
  /\ striking
  /\ ~moved
  /\ \A p \in Programs : given[p] = None
  /\ UNCHANGED vars

\* 545 to 548. The clock's hour is what it is given.
RunProgram(p) ==
  /\ striking
  /\ given[p] = None
  /\ moved = DateMovesFirst
  /\ given' = [given EXCEPT ![p] = [hour |-> hour, day |-> day]]
  /\ UNCHANGED <<striking, hour, day, month, stroke, last, moved, told, sky>>

\* 550 to 563, without the announcement. Before 24, the date stays.
MoveDate ==
  /\ striking
  /\ ~moved
  /\ AllHaveRun \/ DateMovesFirst
  /\ moved' = TRUE
  /\ LET midnight == hour = Hours /\ ~MidnightMissed
         newMonth == midnight /\ day = Days - 1
     IN /\ hour' = IF midnight THEN 0 ELSE hour
        /\ day' = IF newMonth THEN 0 ELSE IF midnight THEN day + 1 ELSE day
        /\ month' = IF newMonth THEN (month + 1) % Months ELSE month
  /\ UNCHANGED <<striking, stroke, last, given, told, sky>>

\* 566
TellMonth ==
  /\ striking
  /\ MonthBegins
  /\ AllHaveRun
  /\ told = None
  /\ told' = IF MonthToldTooSoon THEN last.month + 1 ELSE month
  /\ UNCHANGED <<striking, hour, day, month, stroke, last, moved, given, sky>>

\* 42 and 571 to 651. It rains in some months and snows in others.
ChangeWeather ==
  /\ striking
  /\ sky = None
  /\ \/ moved /\ AllHaveRun /\ (MonthBegins => told # None)
     \/ WeatherFirst /\ ~moved
  /\ sky' = month
  /\ UNCHANGED <<striking, hour, day, month, stroke, last, moved, given, told>>

\* The game loop goes on, with give_regens (main.c:511).
Over ==
  /\ striking
  /\ moved
  /\ AllHaveRun
  /\ MonthBegins => told # None
  /\ sky # None
  /\ striking' = FALSE
  /\ UNCHANGED <<hour, day, month, stroke, last, moved, given, told, sky>>

Next ==
  \/ Strike
  \/ HourHappens
  \/ \E p \in Programs : RunProgram(p)
  \/ MoveDate
  \/ TellMonth
  \/ ChangeWeather
  \/ Over

Spec == Init /\ [][Next]_vars

------------------------------------------------------------------------------
\* The rules

\* A program is given the hour that struck, on the day that it ends. So who
\* waits for midnight is called, with 24, and nobody is ever called with 0.
ProgramsGetTheStroke ==
  \A p \in Programs :
    given[p] # None => given[p] = [hour |-> stroke, day |-> last.day]

\* Whatever players do comes between two hours, and there is no hour 24.
PlayersNeverSee24 == ~striking => hour < Hours

\* Players outdoors are told of the month that begins, and of no other.
TheMonthThatBeginsIsTold ==
  /\ told # None => told = month
  /\ ~striking /\ MonthBegins => told # None

\* The month that decides between rain and snow is the one on the calendar.
TheWeatherKnowsTheMonth == sky # None => sky = month

=============================================================================
