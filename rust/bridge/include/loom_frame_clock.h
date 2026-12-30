#ifndef LOOM_FRAME_CLOCK_H
#define LOOM_FRAME_CLOCK_H

#include "loom_scroll.h"
#include "loom_swipe_scene.h"
#include "loom_vectors.h"

typedef struct {
    size_t id;
    double interval;
    bool fast;
    double timestamp;
    bool started;
    double paused;
    bool removed;
} LoomClockSubscriber;
typedef struct { double dt; bool due; } LoomClockStep;
LoomClockSubscriber loom_clock_subscriber(size_t id, double fps, bool fast, bool started, double time);
LoomClockSubscriber loom_clock_reset(LoomClockSubscriber state, bool started, double time);
LoomClockSubscriber loom_clock_pause(LoomClockSubscriber state, double seconds);
double loom_clock_next(LoomClockSubscriber state, double now);
LoomClockStep loom_clock_notify(LoomClockSubscriber *_Nonnull state, double now);

typedef struct {
    int64_t divisor, transitions;
    uint8_t reason;
    double recovery_delay, level, trend, peak;
    uint64_t late, missed, overrun, overdue, hot;
    int64_t observed, projected_run;
    double last, changed_at;
    uint8_t stepped_up;
    double warm_since, recovery_since;
    int64_t recovery_count, recovery_warm, probe;
} LoomPacer;

LoomPacer loom_pacer_new(void);
void loom_pacer_resume(LoomPacer *_Nonnull state, double now);
bool loom_pacer_step(LoomPacer *_Nonnull state, double timestamp, double period, double end, double work, double native_period);

typedef struct { float minimum, maximum, preferred; bool valid; } LoomRateChoice;
LoomRateChoice loom_clock_rate(bool fast, bool paced, float rate, float limit, float screen, bool low_power);
typedef struct { LoomRateChoice choice; double timer; int64_t divisor; float nativeRate; bool pace; } LoomClockSchedule;
LoomClockSchedule loom_clock_schedule(float screen, float cap, float threshold, bool automatic, double rate, bool capped, int64_t divisor, bool fast, const double *_Nonnull intervals, size_t count, bool low_power, bool scroll);
double loom_clock_clamp_period(double delta);
double loom_clock_requested_fps(double rate, bool untrusted);
int64_t loom_clock_bench_rate(int64_t requested);

typedef struct { double duration, delay, stiffness, damping; } LoomSpringResponse;
LoomSpringResponse loom_clock_spring(double response, double bounce, double delay);
double loom_clock_settling(double mass, double stiffness, double damping);
double loom_clock_settling_duration(double mass, double stiffness, double damping);
double loom_clock_bezier(double a, double b, double c, double d, double progress);
double loom_clock_residual(double mass, double stiffness, double damping, double velocity, double time);
double loom_clock_spring_progress(double mass, double stiffness, double damping, double span, double duration, double time);
typedef struct { double x, y, width, height; bool starts, moves, changesHeight, changesWidth; } LoomResidualShift;
LoomResidualShift loom_residual_motion(double fx, double fy, double tx, double ty, double ow, double oh, double nw, double nh);
LoomResidualShift loom_residual_fold(LoomResidualShift motion, uint8_t side, double first, double second, double left);
double loom_residual_elapsed(double begin, double now);
bool loom_residual_disturbs(const uint8_t *path, size_t length);
double loom_clock_preset(uint8_t preset, double duration, double time);

typedef struct { intptr_t width, height; } LoomModalPixels;
LoomControlRect loom_modal_screen_rect(LoomControlRect rect, bool known, double height);
LoomModalPixels loom_modal_pixels(double width, double height, double scale);
bool loom_modal_blank(const uint8_t *_Nonnull pixels, size_t count, intptr_t width, intptr_t height, intptr_t stride, uint8_t threshold);

typedef struct { bool visualEffect, contentBelow, redirectsMouse, releasesPointerLock, stripBorder, blocksScroll, acceptsChrome, acceptsContent, repositions; } LoomModalPresentation;
typedef struct { bool installWindowCloseObserver, tryWindowEscapeHandler, monitorKeys, monitorPresses; } LoomModalEvents;
typedef struct { bool presented, blocksInput, canClose, tryMorph; } LoomModalVisibility;
typedef struct { bool selectRegion, restoreContainer, holdView, holdRegion; } LoomModalSource;
LoomModalPresentation loom_modal_presentation(bool effect, bool below, bool redirects, bool passive, bool full, bool sheet);
LoomModalEvents loom_modal_events(bool bound, bool overlay, bool window, bool passive, bool redirects);
LoomModalVisibility loom_modal_visibility(bool attached, bool closing, bool passive, bool common);
LoomModalSource loom_modal_source(bool started, bool view, bool region);
bool loom_modal_delays_close(double duration);

typedef struct { double omega, damping; } LoomModalSpring;
typedef struct { double from, to; LoomModalSpring spring; double tolerance, initial_velocity; } LoomModalChannel;
typedef struct {
    LoomModalChannel tracks[4];
    LoomControlRect target;
    double duration, width, height, fraction;
} LoomModalMotion;
typedef struct { LoomControlRect rect; double fraction; } LoomModalSample;
typedef struct { double duration; size_t count; } LoomModalPlayback;
LoomModalMotion loom_modal_motion(LoomControlRect control, LoomControlRect modal, bool opening, LoomControlRect start);
LoomModalSample loom_modal_sample(LoomModalMotion motion, double fraction);

typedef struct { double width, height; } LoomModalSize;
typedef struct { double x, y; } LoomModalPoint;
typedef struct {
    double radius, controlRadius, border, alpha, shadow;
    uint8_t corners;
    bool hasControl;
} LoomModalStyle;
typedef struct {
    double fraction;
    LoomControlRect box;
    double radius, corners[4], shadowOpacity, borderWidth, backgroundOpacity, dimOpacity;
    LoomModalSize control;
    double controlOpacity;
    LoomModalPoint position;
    LoomModalSize content;
    double contentScale, contentOpacity;
    LoomModalPoint offset;
    bool landed, valid;
} LoomModalFrame;
typedef struct { bool restore, show, remove, outdated; } LoomModalEnding;
typedef struct {
    bool isOpening, removesBubble, finished, started;
    LoomModalMotion motion;
    uint64_t generation;
} LoomModalRun;
LoomModalRun loom_modal_run(bool opening, bool lands);
LoomModalMotion loom_modal_retarget(LoomModalRun run, LoomControlRect modal, double now, double begin, double scale);
LoomModalPlayback loom_modal_run_play(LoomModalRun *_Nonnull run, LoomModalMotion motion, double scale);
LoomModalEnding loom_modal_run_finish(LoomModalRun *_Nonnull run, uint64_t generation, bool cancel);
typedef struct { LoomModalFrame frame; LoomModalEnding finish; bool completed; } LoomModalTick;

LoomModalFrame loom_modal_frame(LoomModalStyle style, LoomControlRect control, LoomControlRect modal, LoomModalSize content, LoomModalPoint anchor, LoomControlRect landing, LoomControlRect viewport, bool live, LoomModalPoint center, double fraction, LoomModalSample sample);
LoomControlRect loom_modal_displayed(LoomControlRect bounds, LoomModalSize layer, LoomModalPoint anchor, double a, double b, double c, double d, double tx, double ty);
LoomModalSize loom_modal_content(LoomModalSize size);
LoomBridgeAnswer loom_modal_player(LoomModalStyle style, LoomControlRect control, LoomControlRect modal, bool opening, LoomControlRect start, bool starting, LoomModalSize size, LoomControlRect viewport, bool live, bool reduced);
LoomModalFrame loom_modal_redirect(uint64_t id, LoomControlRect modal, LoomModalSize size, double now, double shadow);
LoomModalTick loom_modal_advance(uint64_t id, double now, bool running, double shadow);
LoomModalEnding loom_modal_cancel(uint64_t id);


#define LOOM_ROLL_DIGIT_LIMIT 32
typedef struct { intptr_t start, end; } LoomRollRange;
typedef struct { size_t byte, unit; intptr_t value, steps; } LoomRollDigit;
typedef struct { size_t first, last; } LoomRollSpan;
typedef struct { double offset, scale; float opacity; } LoomRollPose;
typedef struct { double y, height, baseline; } LoomRollWindow;
typedef struct { double x, width, anchor_x, anchor_y; } LoomRollColumn;
LoomRollWindow loom_roll_window(double height, double origin);
LoomRollColumn loom_roll_column(LoomRollWindow window, double pen, double start, double end, double cap, double *_Nonnull advances, size_t count);
size_t loom_roll_digits(const char *_Nonnull text, size_t length, const LoomRollRange *_Nullable ranges, size_t byte_count, size_t unit_count, intptr_t turns, LoomRollDigit *_Nonnull result, size_t capacity);
LoomRollSpan loom_roll_visible(size_t steps, double progress);
size_t loom_roll_samples(double duration);
void loom_roll_progress(double a, double b, double c, double d, double *_Nonnull values, size_t count);
LoomRollPose loom_roll_pose(double distance, double height);
bool loom_roll_frames(size_t step, size_t steps, double height, const double *_Nonnull progress, size_t count, LoomRollPose *_Nonnull output);

size_t loom_follow_turn(const double *_Nonnull stops, size_t count, const double *_Nullable times, size_t keys, double rest, const double (*_Nullable curves)[4], size_t segments, double *_Nullable angles, double *_Nullable moments, size_t length);

typedef struct { double radius, length; } LoomTextPathMeasure;
typedef struct { double point[2], angle; } LoomTextPathPoint;
LoomTextPathMeasure loom_text_path_measure(LoomVectorRect rect, double radius);
LoomTextPathPoint loom_text_path_place(LoomVectorRect rect, double radius, double distance, double inset);
size_t loom_text_path_frames(LoomVectorTextPath input, bool animated);

#endif
