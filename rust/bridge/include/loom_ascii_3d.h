#ifndef LOOM_ASCII_3D_H
#define LOOM_ASCII_3D_H

#include "loom_bridge.h"

#define LOOM_ASCII_DRAW 0u
#define LOOM_ASCII_CELLS 1u
#define LOOM_ASCII_EDGES 2u
#define LOOM_ASCII_REFINE 3u
#define LOOM_ASCII_COMPOSE 4u
#define LOOM_ASCII_UNIFORMS 5u

#define LOOM_TILT_PASSES 6
typedef struct { float params[8]; size_t width, height, top, bottom; } LoomTiltPass;
size_t loom_tilt_passes(float center, float band, float blur, float scale, size_t width, size_t height,
                        LoomTiltPass *_Nonnull output, size_t length);

typedef struct { float l, a, b; } LoomAsciiLab;
LoomAsciiLab loom_ascii_3d_lab(float r, float g, float b, bool linear);
bool loom_ascii_3d_normalize(float *_Nonnull values, size_t length);
LoomBridgeAnswer loom_ascii_3d_new(void);
size_t loom_ascii_3d_bytes(uint64_t id);
uint8_t loom_ascii_3d_byte(float value);
uint8_t loom_ascii_3d_display(float linear);
#define LOOM_GLYPH_ALPHA_BYTES 3411
uint32_t loom_glyph_levels(const uint8_t *_Nonnull alpha, size_t count,
                           uint8_t *_Nonnull output, size_t length);
typedef struct {
    size_t x, y, width, height;
    float scale_x, scale_y, left, top;
} LoomAsciiViewport;
typedef struct {
    size_t cell_width, cell_height, cols, rows, width, height, cellBytes, sceneBytes;
    LoomAsciiViewport gridPixels;
} LoomAsciiGrid;
LoomAsciiGrid loom_ascii_3d_grid(size_t width, size_t height, float scale, float cell_x, float cell_y,
                                 size_t budget, size_t shadow, size_t frames);
size_t loom_ascii_3d_detail_count(size_t level, const void *_Nonnull parents, size_t bytes);
uint32_t loom_ascii_3d_bounds(const void *_Nonnull input, size_t count, void *_Nonnull output, size_t length);
typedef struct { size_t count, cells, level, slot_x, slot_y, cols, rows, x, y, width, height; } LoomAsciiRegion;
LoomAsciiRegion loom_ascii_3d_region(intptr_t level, size_t cw, size_t ch, size_t cols, size_t rows, size_t w, size_t h,
                                     const void *_Nonnull rects, size_t floats, void *_Nonnull output, size_t capacity);
uint32_t loom_ascii_3d_sample(const uint8_t *_Nonnull pixels, size_t size, size_t width, size_t height,
                              float u, float v, float *_Nonnull output, size_t length);
uint32_t loom_ascii_3d_render(uint64_t id, const uint32_t *_Nonnull settings, size_t count,
                              const float *_Nonnull depth, size_t depths,
                              const uint8_t *_Nonnull pixels, size_t size,
                              const void *_Nonnull info, size_t info_bytes,
                              const uint8_t *_Nonnull alpha, size_t alpha_bytes,
                              const uint8_t *_Nonnull small, size_t small_bytes,
                              const void *_Nonnull parents, size_t parent_bytes,
                              const void *_Nonnull children, size_t child_bytes,
                              void *_Nonnull output, size_t length);

#endif
