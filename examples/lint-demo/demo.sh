#!/usr/bin/env bash
# Lint demo — run from examples/lint-demo/
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$ROOT/../.." && pwd)"
BOARD="$ROOT/LintDemoBoard.zen"

min_rust_minor=92

rust_version_ok() {
  local version
  version="$(rustc --version 2>/dev/null | awk '{print $2}')"
  [[ -n "$version" ]] || return 1
  local major minor patch
  IFS=. read -r major minor patch <<<"$version"
  if [[ "$major" -gt 1 ]]; then
    return 0
  fi
  if [[ "$major" -eq 1 && "$minor" -ge "$min_rust_minor" ]]; then
    return 0
  fi
  return 1
}

ensure_rust() {
  if rust_version_ok; then
    return 0
  fi

  echo "This repo needs Rust 1.${min_rust_minor}+ (ruff and AWS SDK deps)." >&2
  echo "Current: $(rustc --version 2>/dev/null || echo 'rustc not found')" >&2
  echo "" >&2

  if command -v rustup >/dev/null 2>&1; then
    echo "Installing/using toolchain from ${REPO_ROOT}/rust-toolchain.toml …" >&2
    (cd "$REPO_ROOT" && rustup toolchain install)
    export RUSTUP_TOOLCHAIN="$(awk -F'"' '/channel =/ {print $2}' "$REPO_ROOT/rust-toolchain.toml")"
    if rust_version_ok; then
      return 0
    fi
    echo "Try: rustup default 1.92 && rustup update" >&2
  else
    echo "Install rustup: https://rustup.rs/" >&2
    echo "Then from the repo root: rustup toolchain install && cargo build -p pcbc" >&2
  fi
  exit 1
}

ensure_rust

if command -v pcb >/dev/null 2>&1; then
  PCB=(pcb)
elif [[ -x "$REPO_ROOT/target/debug/pcbc" ]]; then
  PCB=("$REPO_ROOT/target/debug/pcbc")
elif [[ -x "$REPO_ROOT/target/release/pcbc" ]]; then
  PCB=("$REPO_ROOT/target/release/pcbc")
else
  echo "Building pcbc (first run may take a few minutes) …" >&2
  (cd "$REPO_ROOT" && cargo build -p pcbc)
  PCB=("$REPO_ROOT/target/debug/pcbc")
fi

section() {
  echo ""
  echo "━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━"
  echo "  $1"
  echo "━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━"
  echo ""
}

section "pcb lint — pretty output (default profile)"
"${PCB[@]}" lint "$BOARD" || true

section "pcb lint — promote style hints (-W style)"
"${PCB[@]}" lint "$BOARD" -W style -S warnings || true

section "pcb lint — strict profile, warnings denied (CI-style)"
"${PCB[@]}" lint "$BOARD" --profile strict --deny warnings || true

section "pcb lint — JSON diagnostics (first 40 lines)"
"${PCB[@]}" lint "$BOARD" --format json 2>/dev/null | head -n 40 || true

section "Same checks via pcb build (diagnostics should match lint)"
"${PCB[@]}" build "$BOARD" -S warnings 2>&1 | tail -n 25 || true

echo ""
echo "Done. See README.md for what each rule demonstrates."
