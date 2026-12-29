#!/usr/bin/env bash
# Fails if the checked-out code is clearly slower than an older commit at the
# cases in crates/forge_reality_generator/examples/speed.rs. Both are built and
# timed here, on the same machine, in turns.
#
#   bash .github/speed.sh <older commit>
#
# A commit message containing [slower] in the range reports without failing.
set -euo pipefail

base=${1:?usage: speed.sh <older commit>}
root=$(git rev-parse --show-toplevel)
harness=crates/forge_reality_generator/examples/speed.rs
work=$(mktemp -d)
old=$work/old
trap 'git -C "$root" worktree remove --force "$old" 2>/dev/null || true; rm -rf "$work"' EXIT

build() { # <source tree> <target directory>
  (cd "$1" && CARGO_TARGET_DIR="$2" cargo build --release --locked \
    -p forge-reality-generator --example speed)
}
binary() { # <target directory>
  find "$1/release/examples" -maxdepth 1 -name speed -o -maxdepth 1 -name speed.exe
}

cd "$root"
git worktree add --detach --quiet "$old" "$base"
new_target=${CARGO_TARGET_DIR:-$root/target}
build "$root" "$new_target"

# Time the old code with today's cases, so both do the same work. If they use
# something the old code does not have, fall back to the old cases.
mkdir -p "$old/$(dirname "$harness")"
had_harness=false
if [ -f "$old/$harness" ]; then
  had_harness=true
  cp "$old/$harness" "$work/old-speed.rs"
fi
cp "$root/$harness" "$old/$harness"
if ! grep -q '^name = "speed"' "$old/crates/forge_reality_generator/Cargo.toml"; then
  printf '\n[[example]]\nname = "speed"\ntest = true\n' >>"$old/crates/forge_reality_generator/Cargo.toml"
fi
if ! build "$old" "$work/target"; then
  if ! $had_harness; then
    echo "::warning::Speed not compared: today's cases do not build against $base."
    exit 0
  fi
  cp "$work/old-speed.rs" "$old/$harness"
  if ! build "$old" "$work/target"; then
    echo "::warning::Speed not compared: $base does not build."
    exit 0
  fi
fi

old_binary=$(binary "$work/target")
new_binary=$(binary "$new_target")
for round in 1 2 3; do
  echo "Round $round, old:"
  "$old_binary" --out "$work/old.tsv"
  echo "Round $round, new:"
  "$new_binary" --out "$work/new.tsv"
done

status=0
"$new_binary" --compare "$work/old.tsv" "$work/new.tsv" | tee "$work/table.txt" || status=$?
if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then
  { echo '```'; cat "$work/table.txt"; echo '```'; } >>"$GITHUB_STEP_SUMMARY"
fi
if [ "$status" = 1 ] && git log --format=%B "$base..HEAD" | grep -qF '[slower]'; then
  echo "::warning::Slower than $base, which a commit message marks as intended."
  status=0
fi
exit "$status"
