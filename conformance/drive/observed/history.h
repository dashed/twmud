/* Inputs for the C++ game in one compared history. The driver itself calls
 * the ordinary library functions. Only the game is compiled with this header
 * included before its own source. */
#ifndef TWMUD_HISTORY_H
#define TWMUD_HISTORY_H

#include <netdb.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <time.h>
#include <unistd.h>

#ifdef __cplusplus
/* structs.h brings in the C++ stream types via guilds.h. Declare them
 * before the call macros so read, write and close keep their names in
 * every translation unit, and cstdio cannot undo the rename hook. */
#include <cstdio>
#include <cstdlib>
#include <ctime>
#include <fstream>
#include <iostream>

extern "C" {
#endif
int my_select(int, fd_set *, fd_set *, fd_set *, struct timeval *);
int my_gettimeofday(struct timeval *, void *);
time_t my_time(time_t *);
int watching_entries_only(void);
void reset_draws(unsigned);
long draw_for(const char *);
int my_accept(int, struct sockaddr *, socklen_t *);
struct hostent *my_gethostbyaddr(const void *, socklen_t, int);
int my_close(int);
ssize_t my_read(int, void *, size_t);
ssize_t my_write(int, const void *, size_t);
int my_rename(const char *, const char *);
const int *observed_state(void);
#ifdef __cplusplus
}

void observing_line(const char *);
void observed_entry(struct char_data *, const struct command_info *);

#define select(...) my_select(__VA_ARGS__)
#define gettimeofday(...) my_gettimeofday(__VA_ARGS__)
#define time(...) my_time(__VA_ARGS__)
/* A command watch has no history to supply the game's draws or seed. */
#define srand(...) (watching_entries_only() ? (srand)(__VA_ARGS__) : reset_draws(__VA_ARGS__))
#define srandom(...) (watching_entries_only() ? (srandom)(__VA_ARGS__) : reset_draws(__VA_ARGS__))
#define random() (watching_entries_only() ? (random)() : draw_for(__func__))
/* Only the card game calls rand. The C++ library also declares it. */
#ifdef HISTORY_RAND
#define rand() (watching_entries_only() ? (rand)() : (int)draw_for(__func__))
#endif
#define accept(...) my_accept(__VA_ARGS__)
#define gethostbyaddr(...) my_gethostbyaddr(__VA_ARGS__)
#define close(...) my_close(__VA_ARGS__)
/* A hero also has a method called read. Only comm.c receives a player's input. */
#ifdef HISTORY_READ
#define read(...) my_read(__VA_ARGS__)
#endif
/* install_save also calls a two-argument function pointer named write. */
#ifdef HISTORY_WRITE
#define write(...) my_write(__VA_ARGS__)
#endif
#define rename(...) my_rename(__VA_ARGS__)
#endif
#endif
