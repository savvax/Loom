# Loom phone lab

Run inside your farm slot after `~/farm/night/sdk.ready` exists. From Telegram, enter Loom with `cd packages/Loom`. Use a checkout of `rust` containing the lab. The first build fills a private Cargo cache under `$LANE_DIR/phone-lab`. Keep the same slot and output for both builds.

```sh
cd Devkit/android/lab
time bash build.sh
name="$FW_LANE-$(date -u +%H%M%S)-a1-old"
bash send.sh "$name" list chat push back modal menu tabs glass idle
```

Choose only the scenes you need. The relay reads `$FW_HANDOVER/phone`. The script copies the signed arm64 APK first and renames the request last. For paired trials use the same prefix with `a1-old`, `a2-new`, `a3-old`, `a4-new`. Rebuild after editing. No adb. Allow a few minutes.

```sh
dir="$HOME/farm/night/results"
test -e "$FW_HANDOVER/phone/$name.json" && dir="$FW_HANDOVER/phone"
python3 -B read.py "$dir/$name.json"
cat "$dir/$name.txt"
```

Each entry in `scenes` has three runs. Check `done` and `error` first. Timings are milliseconds, p50/p90/p99 for main and medians for stages in the table. JSON includes all stage percentiles, thermal headroom and its age, CPU frequencies in kHz, and GPU sample count. A dash means unavailable. Counts are per run. Placements count page callbacks. Points include the 24 pt launch drag. Ignore a trial with an error. Presented means handed to Android. Misses estimate unused display intervals during motion. Idle observes five seconds without driving a frame. Compare `list` with `glass` at the same Hz. Swift is zero in the Rust build. Pages and synthetic pictures are warm before motion. GPU times span the first to last timed pass. Main includes surface waits. The two clocks overlap.

To add a scene, add a file under `pages/`, add its name to `SCENES` in `lab.rs`, select `document!("name")` in `draw` and set its motion and duration in `draw` and `begin`. Run `bash headless.sh` for day and night checks, then build and send as above.
