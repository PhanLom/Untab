#!/usr/bin/env bash
# Deletes test builds that the one just published replaces: everything made
# from a commit that is part of it. On a branch those are its older builds, on
# main the builds of branches that have been merged.
#
# In: CURRENT_TAG, GH_TOKEN.
set -euo pipefail

for tag in $(git tag --merged HEAD --list 'test-*'); do
  if [ "$tag" = "$CURRENT_TAG" ]; then continue; fi
  # Not worth failing a finished release for.
  if gh release delete "$tag" --cleanup-tag --yes; then
    echo "deleted $tag"
  else
    echo "::warning::could not delete $tag"
  fi
done
