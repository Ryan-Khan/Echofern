#!/usr/bin/env bash
# Build a release from a clean checkout. Only --publish creates a GitHub release.
set -euo pipefail
cd "$(dirname "$0")/../.."
[[ $(uname -sm) == "Linux x86_64" ]]
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
[[ "$(head -1 RELEASE_NOTES.md)" == "# Echofern $version" ]]
[[ -z "$(git status --porcelain)" ]] || { echo 'Commit your changes first.' >&2; exit 1; }
out="$PWD/dist/$version"
mkdir -p "$out"
cargo test --locked --workspace --features lab -- --test-threads=2
cargo build --locked --release -p mystify --bin echofern
bash packaging/linux/package.sh "$out"
install -m755 "${CARGO_TARGET_DIR:-target}/release/echofern" "$out/Echofern-$version-linux-x86_64"
git archive --format=tar.gz --prefix=Echofern/ -o "$out/Echofern-source.tar.gz" HEAD
git archive --format=zip -o "$out/Echofern-icons.zip" HEAD:assets/icons
assets=("Echofern-$version-linux-x86_64" "echofern_${version}_amd64.deb" echofern-linux-x86_64.tar.gz Echofern-icons.zip Echofern-source.tar.gz)
(cd "$out"; sha256sum "${assets[@]}" > SHA256SUMS; sha256sum -c SHA256SUMS)
if [[ ${1:-} == --publish ]]; then
    repo=Ryan-Khan/Echofern
    head=$(git rev-parse HEAD)
    [[ "$(gh api "repos/$repo/commits/main" --jq .sha)" == "$head" ]] || { echo 'Push the tested commit to main first.' >&2; exit 1; }
    (cd "$out"; gh release create "v$version" --repo "$repo" --target "$head" --title "Echofern $version for Linux" --notes-file ../../RELEASE_NOTES.md "${assets[@]}" SHA256SUMS)
fi
