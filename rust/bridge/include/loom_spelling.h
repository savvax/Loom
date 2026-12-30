#ifndef LOOM_SPELLING_H
#define LOOM_SPELLING_H

#include "loom_bridge.h"

LoomBridgeAnswer loom_spelling_open(const uint8_t *_Nonnull affixes, size_t affixes_length, const uint8_t *_Nonnull words, size_t words_length);
LoomBridgeAnswer loom_spelling_misspellings(const uint64_t *_Nonnull dictionaries, const uint8_t *_Nonnull scripts, size_t dictionary_count, uint32_t served,
                                            const uint16_t *_Nonnull text, size_t text_length, size_t start, size_t end, size_t most, size_t caret, uint64_t longest_ns,
                                            const uint16_t *_Nonnull ignored, size_t ignored_length, const uint16_t *_Nonnull learned, size_t learned_length,
                                            const uint16_t *_Nonnull refused, size_t refused_length);
LoomBridgeAnswer loom_spelling_suggestions(uint64_t dictionary, const uint16_t *_Nonnull word, size_t length, size_t limit);
LoomBridgeAnswer loom_spelling_choice(const uint16_t *_Nonnull word, size_t word_length, const uint16_t *_Nonnull candidates, size_t candidates_length);

#endif
