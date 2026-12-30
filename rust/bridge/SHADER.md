# Shader programs

LoomCore gives a document program to loom_shader_program, which rejects nonfinite literals. A document shader also gives its name, and a name that can't be a shader function is refused before the program is read. An error message is a bytes answer. Success keeps a checked Program. Swift owns the handle in LoomBridgeObject and shares it between copies. The syntax tree stays in Rust.

The bridge compares exact words for up to eight recent records of at most 4,096 words each. The index uses weak references. A program or any of its workers keeps the checked code alive. Larger programs reuse their own handle without a second copy of the input.

A program builds its CPU instructions once, on the first request for a worker. Workers share immutable instructions and have separate registers. A worker of a material has four lanes, one for each point of a run. All other workers have eight. A busy worker or layer refuses re-entry. A Swift machine that samples textures owns a numeric slot until it is released. The first 64 live samplers have individual slots in a fixed table. Further samplers use a dictionary. The synchronous callback returns a color by value. No registry lock is held across execution, visits or sampling.

## Program data

Swift extracts version 1 and the kind from the Loom record. It resolves text numbers with Swift's numeric conversions. Remaining fields occupy at most 2,097,152 native u64 words. The first word is the kind index in LoomShaderKind.allCases, followed by g, gv and f. The value tags are

| Word | Value |
| --- | --- |
| 0 through 0xffffffff | unsigned immediate integer |
| 0x100000000 + n | list of n values, with n at most 1,048,576 |
| 0x200000000 | signed integer bits in the next word |
| 0x200000001 | binary64 bits in the next word |
| 0x200000002 or 0x200000003 | false or true |
| 0x200000004 | null or unsupported value |
| 0x200000005 | function followed by p, l, r and b |

The Metal answer is UTF-8 bytes, capped at 16 MiB. The portable language lexer limits source to 256 KiB.

## Drawing

Lengths count elements. Machine info is four u64 words holding binary64 cost bits, the input mask, the register byte count and binary64 bits of the work estimate of the program. The slot buffer has 117 groups of four floats. Groups 0 through 7 hold arguments. Each input has four groups in LoomShaderInput order, one per component with four lanes. The last input is a 3 by 3 matrix and uses five more groups. A bit for each argument followed by each input marks changes. A run takes a four-bit mask of the active points and writes four groups in channel order.

The texture callback gets an image index, UV, an optional level and a four-float result. A record draw takes time followed by up to eight RGBA arguments, then a separate array of 20-float instances in LoomShaderInstanceSpec order. It draws over an empty picture and answers premultiplied BGRA bytes. A covering picture keeps each color at or under its alpha. The border checks its length, alignment and overlap with both inputs before borrowing it.

A sprite call takes a list of jobs, each a fragment machine, a placement machine and a sprite count, with eight RGBA arguments for each job. It puts all their sprites into one layer and blends that layer over or under the bytes of the picture, in RGBA or BGRA order. A placement samples no textures and the fragment of a sprite reads empty images.

A side is at most 16,384 pixels. A dense layer and actual sparse tile storage are limited to 16,777,216 pixels. Sparse preflight accounts for edge tiles and tiles already owned. The scheduler retains the 512-instance, one-eighth-area test, and a list that fails it is drawn in a dense layer. Drawing allows overlapping sprites to cover up to 512 times the destination area. Coverage::add checks this and the remaining work before Placement::draw. A refused draw leaves the picture unchanged by its layer, so it cannot populate the picture cache.

Packed records count scanned boxes separately from shading. Like InstanceRaster.pixels, each record charges the smaller of the clipped box and w × h + w + h + 1, where w and h are the scaled side lengths before rotation. Draws reject nonfinite costs. The upper bound remains 600 million work units, including both passes over sprite placements.

## Filter chains

loom_shader_chain_plan answers the draws of a chain of passes, and writes the 140-float uniforms of its blur draws one after another into a second array, which needs no more than two for each pass without a shader.
