#ifndef LOOM_SAMPLING_H
#define LOOM_SAMPLING_H
#include "loom_scroll.h"
#include "loom_vectors.h"

typedef struct { double start, duration, offset, cycle, total; } LoomSamplingClock;
typedef struct {
    double progress, shown, from, span, duration, a, b, c, d;
    uint64_t mode;
} LoomSamplingWarp;
typedef struct { size_t from, to; double fraction, value; } LoomSamplingPart;

LoomSamplingClock loom_sampling_clock(double start, double duration, double offset, float repeats, bool reverse, double phase);
double loom_sampling_elapsed(LoomSamplingClock clock, double now);
double loom_sampling_progress(LoomSamplingClock clock, double now);
double loom_sampling_wait(LoomSamplingClock clock, double progress, double now);
LoomSamplingWarp loom_sampling_warp(double from, double to, double length, double a, double b, double c, double d,
                                  bool named, double since, double duration, double now);
uint8_t loom_sampling_keys(double *_Nonnull keys, size_t count, bool supplied, const float *_Nonnull curves, size_t length);
double loom_sampling_linear(const double *_Nonnull values, size_t count, double progress);
LoomSamplingPart loom_sampling_part(const double *_Nonnull keys, size_t count, bool ordered, const float *_Nonnull curves, size_t length,
                                   const double *_Nonnull values, size_t size, double progress, const LoomSamplingWarp *_Nullable warp);
double loom_sampling_rest(const double *_Nonnull keys, size_t count, const double *_Nonnull values, size_t size, double progress);
size_t loom_sampling_discrete(size_t count, double progress);
LoomControlRect loom_sampling_rect(double x, double y, double w, double h, double u, double v, double width, double height, double progress);

typedef struct { double from, to, begin, duration; } LoomInfiniteSweep;
typedef struct { double turning, cycling; LoomInfiniteSweep sweep; } LoomInfiniteState;
typedef struct { double start, end, turn, wait; } LoomInfiniteArc;
typedef struct { double radius, width; } LoomInfiniteSize;
LoomInfiniteSize loom_infinite_size(double width, double line, double inset);
LoomInfiniteState loom_infinite_move(LoomInfiniteState state, double time, double target, bool moving);
LoomInfiniteState loom_infinite_land(LoomInfiniteState state);
LoomInfiniteArc loom_infinite_arc(LoomInfiniteState state, double time);
uint8_t loom_sampling_property(const char *_Nonnull name, size_t length, intptr_t samples, intptr_t matrices);
void loom_sampling_played(uint8_t property, double *_Nonnull values, size_t count, double limit);
#endif
