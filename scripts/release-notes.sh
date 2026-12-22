#!/usr/bin/env bash
# Prints what is new since the previous release, from the last paragraph of
# commit messages:
#
#   feat: follow the site's color
#
#   Release-note: The title bar can match the color of the site.
#
# Without any such line it lists the commits instead. With BRANCH set, the text
# starts by saying that this is a test build of that branch.
set -euo pipefail

previous=$(git tag --merged HEAD --list 'release-*' --sort=-version:refname \
  | { grep -vxF "${CURRENT_TAG:-}" || true; } | head -n 1)
range=${previous:+$previous..}HEAD

notes=$(git log --reverse --format='%(trailers:key=Release-note,valueonly,unfold)' "$range" \
  | sed 's/^[[:space:]]*//; s/[[:space:]]*$//' | awk 'NF && !seen[tolower($0)]++ { print "- " $0 }')
if [ -z "$notes" ]; then
  notes=$(git log --reverse --no-merges --format='- %s' "$range")
fi

if [ -n "${BRANCH:-}" ]; then
  echo "> [!WARNING]"
  echo "> **Test build** of the branch \`$BRANCH\`, commit $(git rev-parse HEAD)."
  echo "> It may be broken. [Get the latest release](https://github.com/PhanLom/Untab/releases/latest) instead, unless you want to try this change."
  echo
fi

echo "## What's new"
echo
echo "${notes:-- Nothing but a new build.}"
echo
echo "## Download"
echo
echo "- **Untab-Setup.exe** installs Untab for the current user. No administrator rights needed."
echo "- **untab.exe** runs without installing."
echo
echo "Windows may warn about an unknown publisher, because the files are not signed."
