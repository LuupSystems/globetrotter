#!/usr/bin/env bash
# Regenerate the documentation site's runnable examples and capture globetrotter's colored output.
#
# Each capture is the real output of the working-tree `globetrotter` binary, written as the raw
# session to docs/assets/terminals/<name>.ansi: a `$ globetrotter …` line, then what it printed with
# its color escapes. A page shows it with {{< terminal "<name>" >}}, and illumine colors it on the
# built site. scripts/screenshots.sh renders the README's screenshot from the `checks` capture.
#
# The pages also show docs/examples/quickstart's generated files, which the `generate` capture
# writes. Captures and generated files are committed, so the site builds without running this; run
# it (`task docs:terminals`) after a change to globetrotter's output or to an example, and commit
# the result.
#
# Regenerating changes nothing until globetrotter's output does: durations are printed as 0ms, the
# lines that finish in any order are sorted, and absolute paths are made relative.
set -euo pipefail

# Output is captured through a pipe, not a terminal, so color is forced.
export CLICOLOR_FORCE=1 TERM=xterm-256color
unset NO_COLOR

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
examples="$repo/docs/examples"
out="$repo/docs/assets/terminals"
globetrotter="${GLOBETROTTER_BIN:-$repo/target/debug/globetrotter}"

if [[ -z "${GLOBETROTTER_BIN:-}" ]]; then
  cargo build -p globetrotter-cli --manifest-path "$repo/Cargo.toml"
fi
mkdir -p "$out"

# Write one session from the output on stdin. Usage: session <name> <command line>
session() {
  {
    printf '$ %s\n' "$2"
    cat
  } >"$out/$1.ansi"
  echo "wrote $out/$1.ansi"
}

# Run globetrotter in an example directory, merging what it prints on both streams, as a user sees
# it. Lint exits non-zero when it finds something, which is the point of the `checks` capture.
# clap wraps help to `COLUMNS` only when no stream is a terminal, so stdin is detached as well.
# Usage: run <example> <args...>
run() {
  local dir="$examples/$1"
  shift
  (cd "$dir" && COLUMNS=90 "$globetrotter" --color always "$@" 2>&1 </dev/null || true) |
    sed "s|$dir/||g"
}

# Generation writes its files concurrently, so the rows come in any order; they are sorted, and the
# duration under them is pinned.
# The committed files are removed first, since a file with the same contents is only reported as
# unchanged.
(cd "$examples/quickstart" && git ls-files -z generated | xargs -0 rm -f)
generated="$(run quickstart)"
{
  printf '%s\n' "$generated" | sed -n '/ wrote /p' | LC_ALL=C sort
  printf '%s\n' "$generated" | sed -n '/completed in /p' |
    sed -E 's/completed in [0-9.]+(ns|µs|ms|s)/completed in 0ms/'
} | session generate "globetrotter"

run quickstart lint |
  sed -E 's/ in [0-9.]+m?s$/ in 0ms/' |
  session lint "globetrotter lint"

# A catalog and a source file with a call that misses an argument.
run checks lint |
  sed -E 's/ in [0-9.]+m?s$/ in 0ms/' |
  session checks "globetrotter lint"

# The short help, which describes every option in a line or two.
run quickstart -h | session help "globetrotter -h"
run quickstart format -h | session format-help "globetrotter format -h"
run quickstart lint -h | session lint-help "globetrotter lint -h"
