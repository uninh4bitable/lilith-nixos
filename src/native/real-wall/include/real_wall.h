/* C interface of native/real-wall; src/ffi.rs is the other half. */
#ifndef REAL_WALL_H
#define REAL_WALL_H

#include <pixman.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct RealWall RealWall;
typedef struct { uint32_t ground, shade, light, pale, blood; } RwInk; /* 0xRRGGBB */

/* Where the wall is in a buffer: the image of its corner, and of a step to the right and down. */
typedef struct { int32_t width, height, origin[2], right[2], down[2]; } RwPlace;

typedef enum { RW_RING, RW_PLANET, RW_EYE } RwObject;
enum { RW_MOVING = 1, RW_OBJECT = 2, RW_SKY = 4 };        /* rw_step */
enum { RW_NOTHING = 0, RW_CHANGES = 1, RW_EVERYTHING = 2 }; /* rw_behind */

/* The colours of the wall under a palette of 0xRRGGBBAA roles. `wall` is the theme's own ground for
 * the inverted colours; 0 for none. */
RwInk rw_ink(uint32_t text, uint32_t accent, uint32_t muted, uint32_t ground,
		uint32_t wall, bool inverted);
RealWall *rw_new(RwObject object, uint32_t width, uint32_t height);
void rw_free(RealWall *wall);
void rw_configure(RealWall *wall, RwObject object, bool free_spin, RwInk ink);
/* The box on the output in which the object moves. */
pixman_box32_t rw_area(const RealWall *wall);
/* The canvas content moved by this many output pixels. */
void rw_push(RealWall *wall, double dx, double dy);
/* The pointer is at this pixel of the output, or outside it. Only the eye minds; the first time it
 * is looking there already. */
void rw_look(RealWall *wall, double x, double y);
/* Where the iris of the eye is and its radius, in pixels of the output. False for the other objects. */
bool rw_iris(const RealWall *wall, double iris[3]);
/* The eye has a black hole (black_hole.h, bh_felt): it brings it forth, throws it, commands it and takes it back,
 * or its pupil is the hole. With `away` 0 it has swallowed it. */
void rw_feel(RealWall *wall, double x, double y, double away, double pull, double back, double own);
/* The lids of the eye twitch, as deep as this, 0 to 1. */
void rw_wink(RealWall *wall, double deep);
/* The object eases to the scale of this canvas zoom, or takes it at once. */
void rw_zoom(RealWall *wall, double zoom, bool at_once);
/* Stop in place; the next step continues without a jump. */
void rw_halt(RealWall *wall);
bool rw_moving(const RealWall *wall);
/* Milliseconds until the next step while nothing moves that every refresh should show, 0 for
 * never. */
uint32_t rw_pace(const RealWall *wall);
uint32_t rw_step(RealWall *wall, uint64_t now_ns, uint64_t period_ns);

/* Painting. Every buffer of the output is brought up to date from whatever it last showed, so
 * `buffer` is a name for it. */
uint32_t rw_behind(const RealWall *wall, const void *buffer); /* RW_NOTHING... */
/* Inside the render pass of wlroots' GLES2 renderer, in output pixels. `fresh` is the part of
 * `visible` to repaint in any case. A buffer that lacks changes gets them all over `visible`. */
void rw_paint(RealWall *wall, const void *buffer, const pixman_box32_t *visible, size_t visible_len,
		const pixman_box32_t *fresh, size_t fresh_len, const RwPlace *place);
/* The renderer was replaced. */
void rw_lost(void);

#endif
