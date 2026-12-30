# Loom phone lab

In the same farm slot, use Loom's `rust` checkout after `~/farm/night/sdk.ready` appears. From Telegram run

```sh
cd packages/Loom/Devkit/android/lab
time bash build.sh
name="$FW_LANE-$(date -u +%H%M%S)-a1-old"
bash send.sh "$name" list chat push back modal menu tabs glass idle
```

Select any subset. Extra scenes include `swipe` and `folders`. The first build fills `$LANE_DIR/phone-lab`. Rebuild after editing. Use `LAB_VARIANT=label bash build.sh` to label a build. For pairs, keep one prefix with `a1-old`, `a2-new`, `a3-old`, `a4-new`. The script copies the APK to `$FW_HANDOVER/phone` and renames the request last. Use only the relay. The queue can take longer than the run.

For an optional Swift comparison after `~/farm/night/swift.ready` appears, continue in the same shell. The first Swift build fills another cache.

```sh
time LAB_SWIFT=1 bash build.sh
bash send.sh "${name%-a1-old}-a2-new" list chat push back modal menu tabs glass idle
```

Read all results for that prefix together once the relay finishes.

```sh
dir="$HOME/farm/night/results"
python3 -B read.py "$dir/${name%-a1-old}"*.json
cat "$dir/${name%-a1-old}"*.txt
```

Verify `variant`, `done` and the three runs per scene. Discard runs with errors. Main times are p50/p90/p99 in ms. Other columns show medians. A dash means unavailable. JSON has all percentiles, thermal headroom and age, CPU kHz and GPU sample count. Presented means handed to Android. Misses estimate unused display intervals during motion. Idle observes five seconds. Main includes surface waits and can overlap GPU time, which spans the timed passes. Pages and synthetic pictures are warm.

Compare wall time (`ms`) with frame-thread `cpu_ms` for blocking. `vsync_age` estimates elapsed time since refresh using recent Choreographer callbacks. The reader shows mid-run MHz. `cpu_khz` samples at the end. Exclusive stages cover surface acquisition, uploads, encoding, finishing the command buffer, queue submission, presentation and polling. Per frame, `submit` sums acquire, finish, queue and present. `prepare` includes staging, encode and poll. `render` covers the renderer. `main_less_acquire` removes the acquire interval.

Counts are per run. Placements count page callbacks, swiftCalls counts Swift frame and scroll callbacks, allocations count the Rust allocator. Points include the 24 pt drag. Compare list and glass at the same Hz and `scroll_mode`. When retention is unavailable, `swift-per-frame` applies the Android fling curve through Swift on every frame. Swift drives the base list or chat only in the optional build. Its time includes bridge work and excludes timed page steps and placement. Rust drives overlays and motion in both.

To add a scene, put a file in `pages/`, add its name to `SCENES` in `lab.rs`, select `document!("name")` in `draw` and set motion and duration in `draw` and `begin`. Run `bash headless.sh` for day and night checks, then build and send.
