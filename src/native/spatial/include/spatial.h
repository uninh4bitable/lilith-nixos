/* C interface of native/spatial; src/ffi.rs and src/scene.rs are the other half. */
#ifndef SPATIAL_H
#define SPATIAL_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct Spatial Spatial;

/* A window: a handle that is never used again. The box is on the canvas of its output, free of the
 * camera. */
typedef struct {
	uint64_t window;
	uint32_t output;
	int32_t x, y, width, height;
} SpPlace;
typedef struct {
	uint32_t output;
	double x, y, zoom;
} SpView;
typedef struct {
	const SpPlace *places;
	size_t places_len;
	const SpView *views;
	size_t views_len;
	uint64_t focus;
} SpScene;
/* views: the cameras the gesture moved, or where it was made if !views_moved. focus 0: leave it. */
typedef struct {
	const SpPlace *places;
	size_t places_len;
	const SpView *views;
	size_t views_len;
	bool views_moved;
	uint64_t focus;
} SpPlan;

/* What sp_command leaves to do: nothing, put the windows as planned, do so as a new gesture, or
 * look at the only place of the plan. */
enum { SP_NOTHING, SP_RESTORE, SP_GESTURE, SP_LOOK };

/* A group of windows. A folded one shows a symbol where its leader is. */
typedef struct {
	uint32_t id, windows;
	bool folded;
	uint64_t leader;
	const char *name;
} SpGroup;

/* An end of a wormhole: the middle of its marker, on the canvas of an output. */
typedef struct {
	uint32_t output;
	int32_t x, y;
} SpEnd;

Spatial *sp_new(void);
uint64_t sp_window_new(Spatial *s); /* 0 when 65536 windows are open */
void sp_window_gone(Spatial *s, uint64_t window);
/* One gesture, from its first change until everything it moved is at rest. */
void sp_begin(Spatial *s, const SpScene *now);
bool sp_end(Spatial *s, const SpScene *now);
bool sp_active(const Spatial *s);
/* One request of the control socket. Plan and reply are valid until the next request. */
enum { SP_CHRONOS, SP_NEXUS, SP_WORMHOLE, SP_TETHER };
uint32_t sp_command(Spatial *s, uint32_t to, const char *line, const SpScene *now, SpPlan *plan,
		const char **reply, size_t *reply_len);
/* Differs after any change of a group. */
uint64_t sp_revision(const Spatial *s);
/* The group at an index, or of a window if that is not 0. The name lives until the next call. */
bool sp_group(Spatial *s, size_t index, uint64_t window, SpGroup *group);
/* The first call sets one end of a wormhole, the second the other. */
bool sp_wormhole_mark(Spatial *s, SpEnd end);
/* The ID of the wormhole at an index and its two ends, or 0. */
uint32_t sp_wormhole(const Spatial *s, size_t index, SpEnd *ends);
/* The ID of the tether at an index and its two windows, or 0; that between two windows, or 0; and
 * whether a chain of them leads from one window to the other. */
uint32_t sp_tether(const Spatial *s, size_t index, uint64_t ends[2]);
uint32_t sp_tethered(const Spatial *s, uint64_t a, uint64_t b);
bool sp_tied(const Spatial *s, uint64_t a, uint64_t b);
/* Where a window lands that another one hauls in: beside it, in the view, clear of what is taken.
 * Boxes are x, y, width, height. */
void sp_land(const double host[4], const double guest[4], const double view[4],
		const double (*taken)[4], size_t len, double to[2]);
/* What changed since the last call: lines of JSON for subscribers, or NULL. */
const char *sp_events(Spatial *s, size_t *len);
/* What to outline: the proposal if that was asked for. */
bool sp_preview(const Spatial *s, SpPlan *plan);

#endif
