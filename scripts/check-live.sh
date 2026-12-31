#!/bin/bash
set -euo pipefail
# Usage: check-live.sh [chatgpt | local MODEL/LANGUAGE], for example: check-live.sh local en-ru-uk/en

project_dir="$(cd "$(dirname "$0")/.." && pwd)"
cd "$project_dir"
binary="$project_dir/dist/Bolo.app/Contents/MacOS/Bolo"
[[ -x "$binary" ]] || { echo "Build the app first with ./scripts/build.sh" >&2; exit 1; }
sample_dir=$(mktemp -d -t codex-dictation-check)
trap 'rm -rf "$sample_dir"' EXIT
say -o "$sample_dir/sample.aiff" 'This is a dictation test for Codex.'
afconvert -f WAVE -d LEI16@24000 -c 1 "$sample_dir/sample.aiff" "$sample_dir/sample.wav"
# Command-line preferences apply to this run only.
engine=${1:-chatgpt}
"$binary" --transcribe "$sample_dir/sample.wav" -engine "$engine" ${2:+-localModel "$2"}
