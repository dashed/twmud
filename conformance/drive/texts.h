/* The texts of a scene.
 *
 * The server keeps equal texts once, up to 16,000 uses. Each further use gets a copy, which it puts behind
 * all others, and whoever asks by the address whether two names are the same finds two. A driver gives
 * nothing back, so all scenes would count as one: each would take longer than the last, and in the end
 * somebody would rob a stranger in the corpse of their own. */

#ifndef TEXTS_H
#define TEXTS_H

#include <string.h>

#include "sstring.h"

/* As in sstring.c, which has it for itself. */
extern sstring_t *ss_hash_table[8197];

/* For a new scene. The texts that there are stay as they are, but no other one is shared with them. */
static void forget_texts(void) { memset(ss_hash_table, 0, sizeof ss_hash_table); }

#endif
