/* C interface of native/limb; src/ffi.rs, src/limb.rs and src/mesh.rs are the other half.
 *
 * Canvas units and seconds, but for the mesh, which is in pixels of the output. Boxes are x, y, width,
 * height. No GL. */
#ifndef LIMB_H
#define LIMB_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct Limb Limb;

/* What is around it in a frame: the windows it hangs on (the second is not looked at while it
 * reaches), how far inside of their edge their flesh begins, what it reaches for, how far apart its
 * ends may be before it pulls, the pointer and its speed if it is `here`, and how far the view was
 * moved. `calm`: it moves, but nothing excites it. `sink`: both windows went into something at `goal`,
 * and a limb that lost them follows. */
typedef struct {
	double windows[2][4], inset[2], goal[2], limit, hand[2], speed[2], drift[2];
	bool here, calm, sink;
} LbAround;

/* A corner of the strip: src/mesh.rs says what is what. */
typedef struct {
	float at[2], way[2], along, side, over, wide, strain;
	uint8_t own, kind, part, finger;
} LbVertex;
typedef struct { double zoom, shift[2], dot; } LbView;
enum { LB_VERTICES = 426, LB_BOXES = 8, LB_BODY = 0, LB_GRIP = 1 };

/* It breaks out of the edge of a window and reaches for something. */
Limb *lb_new(uint32_t seed, const double window[4], double inset, const double toward[2]);
void lb_free(Limb *limb);
/* It has got to a window. */
void lb_bind(Limb *limb, const double window[4]);
/* One end (0 or 1) lets go: it draws back into the other, or shrivels if that is gone too. */
void lb_release(Limb *limb, uint32_t end);
bool lb_over(Limb *limb); /* then free it */
/* Something runs through it, from one end to the other. */
void lb_lump(Limb *limb, uint32_t from, double size);
/* A frame. False when it has come to rest: nothing of it changes until something around it does. */
bool lb_step(Limb *limb, double seconds, const LbAround *around);
/* At once to where it comes to rest. */
void lb_settle(Limb *limb, const LbAround *around);
/* At rest its skin goes on creeping, as far as somebody draws it anyway. */
void lb_creep(Limb *limb, double seconds);
double lb_distance(Limb *limb, double x, double y);
/* No limb needed: where two windows hold one, and how far that is. */
double lb_between(double windows[2][4], const double inset[2], double ends[2][2]);
/* Its triangle strip, at most LB_VERTICES, and the boxes that it is in (left, top, right, bottom;
 * left > right: none): the body in pieces, and last the two grips. Returns how many corners. */
size_t lb_mesh(Limb *limb, const LbView *view, uint32_t own, LbVertex *out, int32_t boxes[LB_BOXES][4]);

#endif
