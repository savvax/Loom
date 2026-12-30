#ifndef LOOM_SHADER_H
#define LOOM_SHADER_H

#include "loom_bridge.h"

typedef struct { size_t columns, rows; double block; } LoomShaderGrid;
LoomShaderGrid loom_shader_scatter(double width, double height, double block, float requested, bool trusted);

typedef struct { float r, g, b, a; } LoomShaderColor;
typedef LoomShaderColor (*LoomShaderSample)(uint64_t, uint32_t, float, float, bool, float);

typedef struct {
    double x, y, width, height, advance, ascent, descent;
    size_t has_ink;
} LoomGlyphMeasure;
typedef struct {
    size_t source, x, y;
    double rect[4];
    float uv[4], size[2], offset[2];
} LoomGlyphCell;
typedef struct {
    size_t count, columns, cell_width, cell_height, width, height;
    double scale;
} LoomGlyphGrid;
LoomGlyphGrid loom_shader_glyph_plan(const LoomGlyphMeasure *_Nonnull input, size_t count, bool outlines,
                                    double scale, LoomGlyphCell *_Nonnull output, size_t capacity);

typedef struct { float scale[2], radius[2], within[4]; uint32_t flags; } LoomShaderChainPass;
typedef struct {
    double scale, content_scale;
    size_t width, height, index, kind;
    float sigma, within[4];
    uint32_t flags;
} LoomShaderChainDraw;
#define LOOM_SHADER_CHAIN_SHADER 1u
#define LOOM_SHADER_CHAIN_EXTENDS 2u
#define LOOM_SHADER_CHAIN_LINEAR 4u
#define LOOM_SHADER_CHAIN_WITHIN 8u
#define LOOM_SHADER_CHAIN_INTO_TARGET 16u
#define LOOM_SHADER_CHAIN_VERTICAL 32u
#define LOOM_SHADER_CHAIN_COPY 1u
#define LOOM_SHADER_CHAIN_BLUR 2u
#define LOOM_SHADER_CHAIN_UNIFORM 140u
size_t loom_shader_chain_plan(const LoomShaderChainPass *_Nonnull input, size_t count, size_t width, size_t height,
                              double size_width, double size_height, double scale,
                              LoomShaderChainDraw *_Nonnull output, size_t capacity,
                              float *_Nonnull uniforms, size_t floats);

LoomBridgeAnswer loom_shader_program(const uint64_t *_Nonnull words, size_t count,
                                     const uint8_t *_Nullable name, size_t length);
LoomBridgeAnswer loom_shader_source(uint64_t build, const uint8_t *_Nonnull input, size_t count);
LoomBridgeAnswer loom_shader_diagnostic(uint64_t file_length, const uint8_t *_Nonnull input, size_t count);
LoomBridgeAnswer loom_shader_metal(uint64_t program, const uint8_t *_Nonnull name, size_t count);
LoomBridgeAnswer loom_shader_words(uint64_t program);
LoomBridgeAnswer loom_shader_machine(uint64_t program);
uint32_t loom_shader_info(uint64_t machine, uint64_t *_Nonnull output, size_t length);
uint32_t loom_shader_run(uint64_t machine, uint64_t changes, const void *_Nonnull slots, size_t count,
                         uint32_t lanes, void *_Nonnull output, size_t length, LoomShaderSample _Nullable sample, uint64_t context);

typedef struct { uint64_t fragment, placer; size_t count; } LoomShaderSprites;
uint32_t loom_shader_sprites(const LoomShaderSprites *_Nonnull jobs, size_t count, const void *_Nonnull args, size_t length,
                             size_t width, size_t height, float x, float y, float time, bool front, bool bgra,
                             uint8_t *_Nonnull pixels, size_t bytes);

typedef struct { size_t count; double boxes, covered; } LoomShaderWork;
LoomShaderWork loom_shader_workload(const float *_Nonnull packed, size_t length, size_t width, size_t height, float x, float y);
uint32_t loom_shader_records(uint64_t machine, float x, float y, size_t width,
                             const void *_Nonnull params, size_t count, const void *_Nonnull packed, size_t length,
                             const uint8_t *_Nonnull texture, size_t bytes, size_t columns, bool linear, bool allow_nonfinite_args,
                             bool covers, uint8_t *_Nonnull picture, size_t capacity,
                             LoomShaderSample _Nullable sample, uint64_t context);

#endif
