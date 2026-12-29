# Loom layout bench

36 dense messenger screens, each driven by a script for 240 frames at 120 Hz. Data is seeded and input is replayed, so two runs do the same work to within a few percent. The windows are as tall as a 5K display allows (1,360 points), the lists as long as a heavy account's, and the flings as hard as a trackpad gives.

```sh
swift run LoomLayoutBench                                              # all scenarios
swift run LoomLayoutBench --scenario chat-glass-chrome                 # one scenario
swift run LoomLayoutBench --list
```

A plain `swift run` is a Debug build, so the tool rebuilds itself in Release with `LOOM_BENCH=1` into `.build/bench` and measures that.

| Option | Meaning |
| --- | --- |
| `--scenario a,b` | Only these |
| `--json out.json` | Write the report |
| `--compare base.json` | Print the change against another report |
| `--check base.json` | Exit with an error when a result is over twice the base plus a margin |
| `--runs 5 --frames 240` | Measured runs and frames; one warm-up run comes first, and does the counting |
| `--snapshots folder` | Save a settled day and night picture every 60 frames, from two extra runs that are not measured |
| `--loop seconds` | Repeat without a report, for a profiler |
| `--unpaced` | Measured runs without waiting for 120 Hz: instructions only, a few seconds a scenario |
| `--work-only` | One quick unpaced pass, for counters; works in Debug |

## Compare a change

```sh
swift run LoomLayoutBench --scenario chat-fling-live --json /tmp/before.json --snapshots /tmp/before
# make the change
swift run LoomLayoutBench --scenario chat-fling-live --json /tmp/after.json --snapshots /tmp/after --compare /tmp/before.json
```

Take both reports on the same machine, one after the other. `Baselines/` holds one machine's numbers (named in the file, with its load): use them to see where time goes, not to judge a change made elsewhere. The same build can differ by half between runs: other processes take cores and the window server's time, and an idle Mac clocks its cores down. When wall time is noisy, trust `megaInstructions`, which repeats within a few percent.

## Rules for a pull request

- Attach the before and after JSON.
- Snapshots do not change: `--snapshots` before and after, and Loom's own. The pictures repeat pixel for pixel, except where something is still playing: a sticker, the voice blobs in `voice-playback` and `everything-window`, a spinner or a fading search row.
- Loom's tests are green: `swift test`.
- No unsafe code, as [docs/unsafe.md](../../docs/unsafe.md) says.
- Do not edit a scenario, its script or a baseline in the same pull request as an optimisation.

## What is measured

- **`frameMs`**: all the main thread's time for one frame: the script step, Loom's update, the Core Animation commit and whatever the run loop does before the next frame. Sleep is excluded; blocking inside a call is not. The budget is 8.33 ms.
- **`droppedFrames`**: whole budgets a frame overran by. Every scripted frame still runs, so a slow build does not get less work.
- **`updateMs`**, **`layoutMs`**, **`prepareMs`**, **`commitMs`**, **`runLoopMs`**: evaluating the document, laying it out, updating layers, committing explicit transactions, and the run loop, where Core Animation commits what is left. Prefetch work is counted in the first three and also in `runLoopMs`, so the columns do not add up to `frameMs`.
- Commits and heap growth are counted in the warm-up run only, so the probes that count them never touch a timed frame.
- **`commitsPerFrame`**, **`layers`**, **`effectLayers`**: transactions that reached the render server, layers in the window, and those with a mask, filter, blend, group opacity or a shadow without a path.
- **`heapBlocksPerFrame`**, **`heapKilobytesPerFrame`**: growth of live allocations during the update, not a count of calls to `malloc`.
- **`perRun`**: per run and frame, the whole process: mean and p95 frame time, instructions, cycles, energy in millijoules, GPU time of this process, peak and steady memory. The [arena](../../tools/arena/README.md) scores these.
- **`peakMegabytes`**: physical footprint. Every scenario has its own process.
- **`settled`**: the peak footprint and its growth over the 600 frames after the scripted ones, while the scene keeps animating. These passes come after the timed runs. `--unpaced` and `--work-only` leave them out.

Each frame index takes its median over the runs, and the percentiles are over those medians. That drops noise that hits one run and keeps a spike that comes back at the same frame.

Not measured: the window server's time to composite Core Animation layers, which belongs to another process. `effectLayers` is the hint; use Instruments' Animation Hitches for the rest.

## Regression test

`LoomLayoutBenchTests` runs in the normal `swift test`. It compiles every scenario and checks its counters (commits, layers, evaluations, measures, texts) against `Baselines/work.json` with a ceiling of twice the baseline plus a margin. Times are checked on request, because the test then builds the bench in Release and runs for several minutes:

```sh
LOOM_LAYOUT_TIMES=1 swift test --filter LoomLayoutBenchTests
```

Record the baselines again only when a scenario changes:

```sh
swift build --product LoomLayoutBench
$(swift build --show-bin-path)/LoomLayoutBench --work-only --runs 1 --frames 120 --json Benchmarks/LoomLayoutBench/Baselines/work.json
swift run LoomLayoutBench --json Benchmarks/LoomLayoutBench/Baselines/ca.json
```

## Profile a scenario

```sh
swift run LoomLayoutBench --scenario media-grid-zoom --loop 20 &
sample $(pgrep -f -- '--child.*media-grid-zoom') 10 -mayDie
```

## Add a scenario

Write `Scenes/Scenarios/<name>.loom` from the parts in `kit.loom`, add a `Scenario` with a seed and a script to one of the `*Scenarios.swift` files, and record the baselines. It must be something a messenger does, pushed to its limit, with no work that only exists to be slow.
