/* A character of whom nothing is known: no file has this variable, and to Kani that means any value.
 * A proof about them holds whatever else they are, and if the function looks at something that the rule
 * in Rust is not told, there is none. */
#define ANYBODY(who) \
    extern struct char_data anybody_##who; \
    struct char_data *who = &anybody_##who
