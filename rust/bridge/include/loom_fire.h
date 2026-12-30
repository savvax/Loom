#ifndef LOOM_FIRE_H
#define LOOM_FIRE_H
#include <stddef.h>
#include "loom_bridge.h"

typedef struct { double width, height, deadline, timeout, line, disc, wall, time, density; uint64_t seed; bool paused, sparks, events; } LoomFireLook;
typedef struct { double red, green, blue, alpha; } LoomFireColor;
typedef struct { double x, y, size, radius, from, to, stroke; LoomFireColor color; } LoomFireMark;
typedef struct { LoomBridgeAnswer timer; size_t marks; double wait, due; bool half, timeout; } LoomFireDrawing;

LoomFireDrawing loom_fire_draw(uint64_t timer, LoomFireLook look, const LoomFireColor *_Nonnull colors, size_t count, LoomFireMark *_Nonnull marks, size_t capacity);

#endif
