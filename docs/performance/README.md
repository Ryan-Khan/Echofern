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
