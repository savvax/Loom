#ifndef LOOM_TAB_LENS_H
#define LOOM_TAB_LENS_H
#include "loom_scroll.h"

typedef struct {
    double origin, period, window, offset;
    bool present, live;
} LoomTabClock;

typedef struct {
    double receipt, timer;
    bool replaying, has_timer;
} LoomTabStart;

typedef struct {
    double time;
    bool started, pending;
} LoomTabQueue;

typedef struct {
    LoomControlRect plain, shown, goal;
    double progress, optics;
    bool settled;
} LoomTabSample;

LoomBridgeAnswer loom_tab_motion_new(bool follows_tabs);
LoomBridgeAnswer loom_tab_motion_copy(uint64_t id);
void loom_tab_motion_follows(uint64_t id, bool tabs);
void loom_tab_motion_place(uint64_t id, LoomControlRect frame, double progress);
void loom_tab_motion_move(uint64_t id, LoomControlRect frame, double progress, double receipt);
void loom_tab_motion_remove(uint64_t id);
bool loom_tab_motion_until(uint64_t id, double time);
bool loom_tab_motion_settled(uint64_t id, double time);
LoomTabQueue loom_tab_motion_start(uint64_t id, LoomTabStart start, LoomTabClock clock, const double *_Nullable known, size_t count);

#define LOOM_TAB_FRAME 0u
#define LOOM_TAB_PROGRESS 1u
#define LOOM_TAB_OPTICS 2u
#define LOOM_TAB_FLEX 3u
#define LOOM_TAB_STILL 4u
#define LOOM_TAB_SHEET 5u
#define LOOM_TAB_DESKTOP 6u

LoomTabSample loom_tab_motion_sample(uint64_t id, uint32_t mode, double time, LoomControlRect frame, LoomTabClock clock,
                                     const double *_Nullable known, size_t count, const double *_Nullable links, size_t length);
void loom_tab_motion_centers(uint64_t id, double center, double start, double progress, double time, double period, bool has_period);
#endif
