#ifndef LOOM_GLASS_FIELDS_H
#define LOOM_GLASS_FIELDS_H

#include "loom_bridge.h"

typedef struct { double x, y, width, height; } LoomGlassFieldRect;
typedef struct { size_t width, height; } LoomGlassFieldSize;
typedef struct { float sigma, stride; } LoomGlassFieldBlur;
typedef struct { LoomGlassFieldRect rect; double clamp; } LoomGlassFieldLayout;
typedef struct { LoomGlassFieldRect rect; double width, height; } LoomGlassFieldMember;
typedef struct { size_t width, height, from, into; float parameters[4]; } LoomGlassFieldPart;
typedef struct { size_t width, height; double depth; } LoomGlassFieldUnion;
typedef struct {
    int64_t jump;
    float parameters[3];
    uint8_t kind, source, target;
} LoomGlassFieldStage;

typedef struct { bool enabled, recycle, hostChanged; } LoomGlassGroupUpdate;
LoomGlassGroupUpdate loom_glass_group_update(double existing, bool present, double spacing, bool factory, bool host);

typedef struct { bool candidate, ascend; } LoomGlassGroupAncestor;
typedef struct { bool covered, checkPaint, enter, checkClip; } LoomGlassGroupNeighbor;
LoomGlassGroupAncestor loom_glass_group_ancestor(size_t depth, double spacing, bool interactive);
LoomGlassGroupNeighbor loom_glass_group_neighbor(LoomGlassFieldRect own, LoomGlassFieldRect target, bool loom, bool member);

double loom_glass_margin(double side, bool dark);
LoomGlassFieldRect loom_glass_image_rect(LoomGlassFieldRect box, bool dark);
LoomGlassFieldRect loom_glass_group_image_rect(LoomGlassFieldRect box, double side, double spacing, bool dark);
LoomGlassFieldSize loom_glass_field_size(double width, double height, double scale);
uint32_t loom_glass_halves(const float *_Nonnull values, size_t count, uint8_t *_Nonnull bytes, size_t length);
bool loom_glass_fillable(const uint64_t *_Nonnull words, size_t count, double scale);
bool loom_glass_field_exact(const uint64_t *_Nonnull words, size_t count, int64_t width, int64_t height);
bool loom_glass_field_buildable(const uint64_t *_Nonnull words, size_t count, int64_t width, int64_t height, double scale);
bool loom_glass_segments_read(uint64_t id, float *_Nonnull values, size_t length);
LoomBridgeAnswer loom_glass_field_schedule(const uint64_t *_Nonnull words, size_t count, int64_t width, int64_t height,
                                          LoomGlassFieldStage *_Nonnull stages, size_t length);
LoomGlassFieldBlur loom_glass_field_blur(double blur, double scale);
LoomGlassFieldLayout loom_glass_field_layout(const LoomGlassFieldRect *_Nonnull boxes, size_t count,
                                            double spacing, bool dark, LoomGlassFieldRect *_Nonnull rects, size_t length);
LoomGlassFieldUnion loom_glass_field_union(const LoomGlassFieldMember *_Nonnull members, size_t count, LoomGlassFieldRect rect,
                                          double smoothness, double clamp, double scale, LoomGlassFieldPart *_Nonnull parts, size_t length);

#endif
