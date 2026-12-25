/* C interface of native/black-hole; src/ffi.rs is the other half.
 *
 * Everything is in pixels of the output as it is seen, and in seconds. A function marked GL needs
 * wlroots' GLES2 context, and leaves its framebuffer bound as it was. */
#ifndef BLACK_HOLE_H
#define BLACK_HOLE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "real_wall.h"

typedef struct BlackHole BlackHole;

/* Where the output is in a buffer: the image of its corner, and of a step to the right and down. */
typedef struct { int32_t width, height, origin[2], right[2], down[2]; } BhPlace;

/* What an eye gets to know: where it has to point, how far the hole is born and thrown (0 to 1), how hard
 * it works, above 0 to swallow and below it to give back, how far it is on its way back into the eye, and how
 * far it is the pupil itself (0 to 1). */
typedef struct { double x, y, away, pull, back, own; } BhFelt;

enum { BH_UNKNOWN, BH_FALLING, BH_LANDED, BH_EATEN }; /* bh_state */

/* GL. A hole for windows in this box (x, y, width, height), across the output from the pointer (NULL: from the
 * middle of the windows), which comes out of the pupil of an iris (x, y, radius; NULL: out of nothing) and goes back
 * into it. Without windows it is for the cards: then the pupil itself is the hole. NULL if the GPU cannot draw it. */
BlackHole *bh_new(double width, double height, const double windows[4], const double pointer[2], const double iris[3]);
/* GL. What it was drawn with stays for the next one, until it is forgotten: GL again, but if the renderer is `lost`. */
void bh_free(BlackHole *hole);
void bh_forget(bool lost);
/* The windows that stand on the output, in its pixels: the hole bends them as they are. */
void bh_standing(BlackHole *hole, const double (*windows)[4], size_t many);
/* The iris is there now. */
void bh_home(BlackHole *hole, const double iris[3]);

/* A window under a key of the caller's, which falls in, or comes out after `wait` seconds. */
void bh_add(BlackHole *hole, uint64_t key, const double window[4], bool out, double wait);
/* GL. Its picture, from a framebuffer; again whenever it has changed. */
void bh_picture(BlackHole *hole, uint64_t key, uint32_t framebuffer, int32_t width, int32_t height);
/* The window is there now. */
void bh_follow(BlackHole *hole, uint64_t key, const double window[4]);
/* The other way, from wherever it is. False if there is no such window. */
bool bh_turn(BlackHole *hole, uint64_t key, bool out);
uint32_t bh_state(BlackHole *hole, uint64_t key);
void bh_drop(BlackHole *hole, uint64_t key); /* GL */

/* False once the eye has it back: then free it. */
bool bh_step(BlackHole *hole, double seconds);
void bh_felt(BlackHole *hole, BhFelt *felt);
/* Where the hole itself is, and the radius of its shadow. */
void bh_where(BlackHole *hole, double where[3]);
/* The box around all of it: left, top, right, bottom. */
void bh_reach(BlackHole *hole, int32_t reach[4]);
/* GL. Over whatever has been drawn into the framebuffer that is bound, all of which has to be of this
 * frame within the reach. `ink`: that of the eye. `clip`: x, y, width, height. */
void bh_paint(BlackHole *hole, const BhPlace *place, const RwInk *ink, const int32_t clip[4]);

/* Stored windows that circle the hole, to pick one. GL: a picture as above, and a text of one byte a
 * pixel. The first one opens the circle, and it is open until it is closed. */
void bh_card(BlackHole *hole, uint64_t key, uint32_t framebuffer, int32_t width, int32_t height,
		const uint8_t *text, int32_t text_width, int32_t text_height);
void bh_cards_close(BlackHole *hole);
uint64_t bh_card_at(BlackHole *hole, double x, double y); /* 0 for none */
void bh_card_choose(BlackHole *hole, uint64_t key);       /* 0 for none */
uint64_t bh_card_next(BlackHole *hole, int32_t step);     /* and chooses it */
uint64_t bh_card_chosen(BlackHole *hole);

/* No hole needed. How far to shift these windows (x, y, width, height) all together, for them to be in
 * the view and beside what is there, or covered as little as can be. */
void bh_settle(const double view[4], const double (*block)[4], size_t blocks,
		const double (*taken)[4], size_t takens, double shift[2]);

#endif
