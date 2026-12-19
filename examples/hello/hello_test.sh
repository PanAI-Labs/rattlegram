#!/bin/bash
# Runs the hello program and checks what it prints.
set -euo pipefail
expected="Hello from rattlegram! 6 * 7 = 42"
actual=$("$1")
if [ "$actual" != "$expected" ]; then
  echo "expected: $expected" >&2
  echo "actual:   $actual" >&2
  exit 1
fi
