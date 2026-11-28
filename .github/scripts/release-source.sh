#!/usr/bin/env bash
set -euo pipefail

valid_tag() { [[ $1 =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]; }
sha=$(git rev-parse "$GITHUB_SHA^{commit}")
channel=stable
if [[ $GITHUB_EVENT_NAME == push && $GITHUB_REF == refs/heads/beta ]]; then
  channel=beta
  tag="beta-$GITHUB_RUN_NUMBER-${sha:0:7}"
else
  tag=${REQUESTED_TAG:-v$(git show "$sha:VERSION")}
  if [[ $GITHUB_REF_TYPE == tag ]]; then
    [[ -z ${REQUESTED_TAG:-} || $REQUESTED_TAG == "$GITHUB_REF_NAME" ]] || { echo "Conflicting release tags" >&2; exit 1; }
    tag=$GITHUB_REF_NAME
  fi
  valid_tag "$tag" || { echo "Expected a stable tag such as v1.2.3" >&2; exit 1; }
  if [[ $GITHUB_EVENT_NAME == workflow_dispatch ]] && git show-ref --verify --quiet "refs/tags/$tag"; then
    sha=$(git rev-parse "refs/tags/$tag^{commit}")
  fi
fi

version=$(git show "$sha:VERSION")
valid_tag "v$version" || { echo "Invalid VERSION at $sha" >&2; exit 1; }
if [[ $channel == stable && $tag != "v$version" ]]; then
  echo "Tag $tag does not match VERSION ($version)" >&2
  exit 1
fi
cargo_version=$(git show "$sha:Cargo.toml" | python3 -c 'import sys,tomllib; print(tomllib.loads(sys.stdin.read())["package"]["version"])')
[[ $version == "$cargo_version" ]] || { echo "Cargo.toml and VERSION disagree" >&2; exit 1; }
printf 'sha=%s\ntag=%s\nchannel=%s\n' "$sha" "$tag" "$channel" >> "$GITHUB_OUTPUT"
