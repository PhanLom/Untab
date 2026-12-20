#!/usr/bin/env bash
# Decides what a CI run does:
#   main, or a manual run on main   -> build and publish a release
#   any other branch                -> build only, files stay in the run
#   only *.md, docs/ or LICENSE     -> nothing
# Changes are counted from the last release on main, and from main on other
# branches, so a failed run never hides a change from the next one.
#
# In:  EVENT, REF, RUN_NUMBER. Writes build, publish and version to GITHUB_OUTPUT.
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

publish=false
if [ "$build" = true ] && [ "$REF" = "refs/heads/main" ]; then publish=true; fi

# Cargo.toml holds major.minor; the build number completes it.
version=$(sed -n 's/^version = "\([0-9]*\.[0-9]*\)\..*"/\1/p' Cargo.toml | head -n 1).$RUN_NUMBER

{
  echo "build=$build"
  echo "publish=$publish"
  echo "version=$version"
} | tee -a "${GITHUB_OUTPUT:-/dev/null}"
{
  echo "### Untab $version"
  echo "- build: **$build** ($reason)"
  echo "- release: **$publish**"
} >> "${GITHUB_STEP_SUMMARY:-/dev/null}"
