#ifndef LOOM_PIXELS_H
#define LOOM_PIXELS_H

#include "loom_bridge.h"

uint32_t loom_pixels_draw(const double *_Nonnull program, size_t count, const uint8_t *_Nonnull images, size_t image_length,
                          const float *_Nonnull mask, size_t mask_count, uint8_t *_Nonnull pixels, size_t length);
uint32_t loom_pixels_coverage(const double *_Nonnull program, size_t count, const float *_Nonnull mask, size_t mask_count,
                              float *_Nonnull values, size_t length);
uint32_t loom_pixels_bounds(const double *_Nonnull path, size_t count, double *_Nonnull bounds, size_t length);

typedef struct {
    float radius, radius_y, within[4];
    double width, height, scale;
    bool has_rect, extends_edges, linear_light;
} LoomPixelBlur;

uint32_t loom_pixels_box_blur(uint8_t *_Nonnull pixels, size_t length, size_t width, size_t height, size_t stride,
                              size_t kernel, size_t passes);
uint32_t loom_pixels_blur(float *_Nonnull pixels, size_t length, size_t width, size_t height, LoomPixelBlur look);
size_t loom_pixels_kernel(float sigma, bool paired, float *_Nonnull weights, size_t length);
uint32_t loom_pixels_floats(const uint8_t *_Nonnull bytes, size_t count, size_t width, size_t height, size_t stride,
                           float *_Nonnull pixels, size_t length);
uint32_t loom_pixels_bytes(const float *_Nonnull pixels, size_t count, uint8_t *_Nonnull bytes, size_t length);

#endif
