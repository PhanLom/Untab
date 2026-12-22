#!/usr/bin/env bash
# Decides what a CI run does:
#   main                            -> build, publish a release
#   any other branch                -> build, publish a test build (pre-release)
#   pull request from a fork        -> build only
#   only *.md, docs/ or LICENSE     -> nothing
# Changes are counted from the last release on main, and from main on other
# branches, so a failed run never hides a change from the next one.
#
# In:  EVENT, REF, RUN_NUMBER.
# Out: build, publish (release, test or none), version, tag, title.
set -euo pipefail

if [ "$REF" = "refs/heads/main" ]; then
  base=$(git tag --merged HEAD --list 'release-*' --sort=-version:refname | head -n 1)
  since=${base:-the beginning}
else
  base=$(git merge-base origin/main HEAD || true)
  since=main
fi

build=false
if [ "$EVENT" = "workflow_dispatch" ]; then
  build=true
  reason="started by hand"
elif [ -z "$base" ]; then
  build=true
  reason="first release"
else
  reason="only documentation changed since $since"
  while IFS= read -r file; do
    case "$file" in
      '' | *.md | docs/* | LICENSE) ;;
      *)
        build=true
        reason="$file and maybe more changed since $since"
        break
        ;;
    esac
  done < <(git diff --name-only "$base" HEAD)
fi

# Cargo.toml holds major.minor; the build number completes it.
version=$(sed -n 's/^version = "\([0-9]*\.[0-9]*\)\..*"/\1/p' Cargo.toml | head -n 1).$RUN_NUMBER

# Test builds must not be called release-*: those tags mark what is published,
# and changes are counted from them.
publish=none
tag=
title=
if [ "$build" = true ] && [ "$REF" = "refs/heads/main" ]; then
  publish=release
  tag=release-$RUN_NUMBER
  title="Untab $version"
elif [ "$build" = true ] && [ "$EVENT" != "pull_request" ]; then
  publish=test
  tag=test-$RUN_NUMBER
  title="Untab $version, test build of ${REF#refs/heads/}"
fi

{
  echo "build=$build"
  echo "publish=$publish"
  echo "version=$version"
  echo "tag=$tag"
  echo "title=$title"
} | tee -a "${GITHUB_OUTPUT:-/dev/null}"
{
  echo "### Untab $version"
  echo "- build: **$build** ($reason)"
  echo "- publish: **$publish** $tag"
} >> "${GITHUB_STEP_SUMMARY:-/dev/null}"
