#!/bin/bash
set -euo pipefail

if [ $# -lt 1 ]; then
  echo "Usage: $0 <version>"
  echo "Example: $0 1.1.0"
  exit 1
fi

VERSION="$1"
TAG="v${VERSION}"

echo "Releasing ${TAG}..."

# Validate semver format
if ! echo "$VERSION" | grep -qE '^[0-9]+\.[0-9]+\.[0-9]+$'; then
  echo "Error: Version must be in semver format (e.g. 1.2.3)"
  exit 1
fi

# Ensure working tree is clean
if [ -n "$(git status --porcelain)" ]; then
  echo "Error: Working tree is not clean. Commit or stash changes first."
  exit 1
fi

# Update Cargo.toml version
sed -i '' "s/^version = \".*\"/version = \"${VERSION}\"/" Cargo.toml
echo "Updated Cargo.toml to ${VERSION}"

# Update pubspec.yaml version (preserve build number)
BUILD_NUM=$(grep '^version:' webperf_app/pubspec.yaml | sed 's/.*+//')
sed -i '' "s/^version: .*/version: ${VERSION}+${BUILD_NUM}/" webperf_app/pubspec.yaml
echo "Updated pubspec.yaml to ${VERSION}+${BUILD_NUM}"

# Update Cargo.lock
cargo check --quiet 2>/dev/null || true

# Commit, tag, push
git add Cargo.toml Cargo.lock webperf_app/pubspec.yaml
git commit -m "Release ${TAG}"
git tag -a "${TAG}" -m "Release ${TAG}"

echo ""
echo "Created commit and tag ${TAG}."
echo "Run the following to push:"
echo ""
echo "  git push origin main ${TAG}"
