#!/usr/bin/env bash
# Usage: report-failure.sh <title> <log-file>
#
# Posts the errors in a failed build's log as a workflow error annotation. The full log is in the
# job's output; the annotation is also visible through the checks API, which is handy when only the
# API can be reached. Prints nothing and exits 0 if the log is missing.
set -u

title=${1:-build failed}
log=${2:-}
[ -n "$log" ] && [ -f "$log" ] || exit 0

# Annotation messages must escape '%' and line breaks.
escape() {
  sed -e 's/%/%25/g' -e 's/\r/%0D/g' | awk '{ print; print "%0A" }' | tr -d '\n'
}

# Cargo colours its lines unless CARGO_TERM_COLOR says otherwise, and the escapes break both the
# patterns below and the annotation; drop them first.
strip_ansi() {
  sed -e 's/\x1b\[[0-9;]*[a-zA-Z]//g'
}

# Each error with the location line under it (`  --> file:line`), so one round trip names every
# error and where it is. Lines that are not an error or a location are dropped.
errors=$(strip_ansi < "$log" | awk '
  /(^|: )error(\[|:)/ { print; want = 1; next }
  want && /--> / { print; want = 0; next }
  { want = 0 }
' "$log" | head -n 60 | escape | head -c 6000)
if [ -n "$errors" ]; then
  message=$errors
elif grep -qE "^test .* FAILED|panicked at" <(strip_ansi < "$log"); then
  # A failed test: its name, then the panic's own words (the assertion's left/right, the message).
  message=$(strip_ansi < "$log" | grep -E "^test .* FAILED|^---- |panicked at|assertion|^  left|^ right|^test result" | head -n 30 | escape | head -c 3500)
else
  # No `error` line: a link failure, a missing tool, a warning that says why. The end of the log is
  # where that lives, and `head -c` would keep its beginning, so take the tail's last characters.
  message=$(strip_ansi < "$log" | tail -n 60 | escape | tail -c 3500)
fi
echo "::error title=${title}::${message}"
