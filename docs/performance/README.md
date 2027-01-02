# Echofern performance check

[Fast Anything 4.5.1](https://github.com/EL4CTEO/fast-anything/tree/78a3bd887d84216e315d2191fe327cfd92e28d18) measured the Rust YouTube matcher on a synthetic offline workload. The first profile counted 484,000 calls to `tokens` and attributed about 40% of the time to it. The optimized matcher borrows words from lowercase strings, avoids rebuilding a search query during ranking, and rejects unrelated titles before parsing artist names.

| Single-core paired check | Original | Optimized |
|---|---:|---:|
| 20,000 entries | 89.33 ms | 51.36 ms |

Fast Anything reported 1.739× throughput, or 42.5% less elapsed time, with equal output. Its first unpinned check also passed at 1.40× with substantial noise. The more stable run used a single CPU for both versions and requested 25 rounds. The raw final result is in `check.json`, and the original profile is in `explain.json`.

The harness uses the production matcher with simplified, playable track metadata. It generates multilingual titles and 12 candidates per eligible entry. It compares the number of matches, total query bytes and a rolling checksum of chosen track identifiers. A separate differential run verified every query string and winning track ID against the original across all 20,000 inputs, including 16,000 matched songs. Individual tests also cover artist verification, unavailable songs, Unicode boundaries and version selection. These timings exclude Spotify, YouTube, graphics and audio. They do not predict end-to-end network latency.

Echofern also shares lookups for identical titles and channels within one refresh, keeps the 280 ms minimum between request starts, and retries misses on the next refresh. A separate regression test verifies results across two playlists. No real account is needed.

## Reproduce

Run the following in Bash from the extracted source root with Rust, Git and Fast Anything installed. Both copies use the same harness. You can pin the commands to an available CPU using taskset.

```bash
root=$PWD
folder=$(mktemp -d)
cp docs/performance/matcher/main.rs "$folder/main.rs"
cp docs/performance/baseline.rs "$folder/matching.rs"
cd "$folder"
git init -q
git add main.rs matching.rs
git -c user.name=Benchmark -c user.email=bench@localhost commit -qm baseline
fast find --json --build '["rustc","--edition=2021","-O","main.rs","-o","matcher"]' -- ./matcher
fast explain 1 --json
cp "$root/crates/mystify/src/youtube/matching.rs" matching.rs
fast check --json --runs 25
```

## Library sync in 0.11.3

The desktop regression test feeds 1,001 distinct song entries into the matcher twice in one batch. It then reverses the list, adds a duplicate and checks the order of the result. All songs have a known match in the fixture.

| Offline check | First pass | Refresh with cached data |
| --- | ---: | ---: |
| Video category batches planned | 21 | 0 |
| Simulated Spotify searches | 1,001 | 0 |

Run `cargo test --locked -p mystify --bin echofern large_library_has_no_cutoff_and_reuses_all_warm_matches`. The app still reads playlist pages to detect changes. Tracks without a confident match can require new searches, and category data expires after seven days.

### Android matching

The [Java probe](SyncProbe.java) compares scanning the entire song pool with building and querying the token index. On the Linux build machine with JDK 21, matching 1,001 entries against 1,001 candidates took a median of **68.03 ms** for the full scan and **1.83 ms** with indexing over seven alternating trials after warm-up. Each result is checked against the expected candidate. The fixture deliberately has distinctive title tokens. Repeated common words can produce larger candidate sets. These measurements cover CPU work on the host JVM and exclude phone rendering, storage, sign-in and network time.

Run from the repository root with Android SDK 35 installed.

```sh
out=$(mktemp -d)
sdk="$ANDROID_HOME/platforms/android-35/android.jar"
javac -cp "$sdk" -d "$out" android/src/io/github/ryankhan/echofern/YtSync.java docs/performance/SyncProbe.java
java -Xmx512m -cp "$out:$sdk" io.github.ryankhan.echofern.SyncProbe
```
