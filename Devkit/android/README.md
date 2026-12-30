# Loom on Android

See the [phone lab](lab/PHONE_LAB.md) for running the Rust page on a phone.

## The Telegram app on a phone

```sh
python3 Devkit/android/measure.py
```

`measure.py` measures the installed Telegram app (`org.telegram.loom.preview`) on a phone that is connected by USB. It runs on Windows, macOS and Linux and needs only Python 3.9 and `adb` (from `ANDROID_HOME` or `PATH`), no root. Build the app with `CONFIGURATION=release` and `-DSAMPLE_ACCOUNT`; a debug build is refused. Don't touch the phone while it runs, about eight minutes a round.

It does three rounds and prints one table: the rounds, their median and their spread (highest minus lowest). A round has three parts: the chat list, the long chat with the open chat at rest and the background, and the cold start. The first two make the made-up account anew, with 200 chats and a chat of 1000 messages; other accounts in the app stay as they are. The script refuses a locked or power-saving phone and touches the screen only while the app is in front, and puts back the two settings it changes (`stay_on_while_plugged_in` and `debug.telegram.arguments`).

A warm phone lowers its clocks long before the battery is warm, and then the same drag took nearly twice the processor time a frame on a Galaxy S24 Ultra. So every part starts from a stopped app after at least a minute of rest, and before, between and after its steps the script reads the clock limit of every cluster (`scaling_max_freq` against `cpuinfo_max_freq`), the thermal status, the skin and the battery. With a lowered limit, a status above 0 or a battery above 41 °C the part is thrown away and repeated after a longer rest. What was read stands above the table. A phone that doesn't let the limits be read gets "clock limits not measured".

| Number | Where it comes from |
| --- | --- |
| first frame, chat list shown | from the `START` line of the system's log to the first frame that SurfaceFlinger shows, and to the first frame after the app logged its chats |
| time between frames, missed refreshes | `dumpsys SurfaceFlinger --latency` for the surface of the app, from the last frame before the finger leaves the screen until the list stands still, at most 1.5 s, three equal swipes; the drag itself isn't in it |
| main thread at work, waiting for the GPU | `atrace` in the same time: the sections `Loom frame` and `Loom draw` against the times the scheduler let the thread run |
| GPU at work for a frame | `dumpsys gpu --gpuwork` around every swipe, divided by the frames |
| processor | `/proc/<pid>/stat` over 10 s |
| memory | `dumpsys meminfo` |

In the first two parts the app takes itself for online (`TG_OFFLINE_SEED_ONLINE=1`), so nothing on the screen moves by itself. The cold start is without a connection. There the "Connecting" ring turns over the chat list and the app draws all the time, which is why the chat list at rest stands in the table twice.

SurfaceFlinger keeps only the last 127 frames, about a second at 120 Hz. So the script reads them right after the swipe and then every 0.4 s, and joins the readings. If a reading has no frame in common with the ones before, or the first reading after a start is already full, frames were lost: the part is thrown away and repeated.

Nothing is repeated silently: the last row of every part says how many tries it took, how many were thrown away and why. After six tries the part stands in the table as "not counted", and the script goes on with the next one. A phone that doesn't get cool within half an hour ends the script without a table.

A glide is over for the script when nothing new was shown for more than 100 ms and the main thread mostly slept in that time. How long it lasted stands in the table. If the list stands still in less than half a second after a swipe, the part is thrown away and repeated. The app opens the keyboard with a chat, and it stays open while the chat is measured: when it was put away before every swipe, one of three swipes didn't move the chat. A number the phone or the app doesn't give is printed as "not measured".

The app gets `--sample`, `TG_OFFLINE_SEED_CHATS=200` and `TG_OFFLINE_SEED_ONLINE=1` through `debug.telegram.arguments`. An app that doesn't pass the `TG_` words on to its environment has only a short chat list; the script notices that and stops.

## Why a frame was drawn

While the system traces the app, every frame that stages or paints a page has a section in the trace that names what asked for it and counts what was laid out, recorded and painted. It stands inside the `Loom frame` that it belongs to, so the time of the frame is there too. A frame that is staged without waiting for the screen, like the first one of a window, stands outside of a `Loom frame`, and a `Loom frame` without a section had nothing to draw. [The desktop README](../desktop/README.md) explains the words. It works in the full app, while the [phone lab](lab/PHONE_LAB.md) times scenes of its own. It needs no other build and no setting of the app:

```sh
adb shell atrace -t 5 -b 65536 -a org.telegram.loom.preview gfx > trace.txt
```

## Toolchain

Atlas uses Homebrew `openjdk@21`, Android platform and build tools 35, Rust 1.100.0 with `aarch64-linux-android` and `cargo-ndk` 4.1.2. The [first official Android SDK shipped with Swift 6.3](https://www.swift.org/blog/swift-6.3-released/). Use the [Swift.org 6.4.4 toolchain](https://download.swift.org/swift-6.4.4-release/xcode/swift-6.4.4-RELEASE/swift-6.4.4-RELEASE-osx.pkg) under `~/Library/Developer/Toolchains`. The Apple Swift compiler in Xcode rejects the SDK's Foundation module. The [matching SDK](https://www.swift.org/documentation/articles/swift-sdk-for-android-getting-started.html) was installed with

```sh
swift sdk install https://download.swift.org/swift-6.4.4-release/android-sdk/swift-6.4.4-RELEASE/swift-6.4.4-RELEASE_android.artifactbundle.tar.gz --checksum 02cbb6152920de71709c135d21e4b6797ee136825f834ed68396246f4a20f770
```

Google archives under `https://dl.google.com/android/repository/` were verified against [repository metadata](https://dl.google.com/android/repository/repository2-3.xml) and the [Google APIs image index](https://dl.google.com/android/repository/sys-img/google_apis/sys-img2-3.xml). CMake was already installed and matched the extracted archive.

| Archive | Google SHA-1 |
| --- | --- |
| commandlinetools-mac_arm64-17093898_latest.zip | 5b48dd166df0f8c1fd468a2420f1b763df069a9c |
| platform-tools_r37.0.3-darwin.zip | d48920e2650321710b4d15d3acd9e277d59cd55b |
| emulator-darwin_aarch64-16970787.zip | 3ec739595d44092e835f006d806dd380bc8d6dd7 |
| sys-img/google_apis/arm64-v8a-35_r09.zip | 16f5bceca236b2737008977c4aaf826e46a8de7d |
| android-ndk-r30-darwin.zip | c060be96767eefbb8e0a27796d6f43115fc1a0c4 |
| cmake-3.31.6-darwin.zip | 78c3bf819d7bf6144783aeef06c5f9cbd3f8f5a9 |
