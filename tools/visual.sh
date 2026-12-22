#!/usr/bin/env bash
# Runs the screenshot tests in the image the CI visual job uses, so the pixels match.
# `npm run test:visual` compares. `npm run test:visual -- -u` rewrites the baselines.
set -euo pipefail
cd "$(dirname "$0")/.."

# The tag follows the Playwright version in packages/ui/package.json and .github/workflows/ci.yml.
image=mcr.microsoft.com/playwright:v1.65.2-noble

# The volumes keep the Linux node_modules apart from the ones on the host.
docker run --rm --platform linux/amd64 --ipc=host \
  -v "$PWD":/work \
  -v anaya-visual-modules:/work/node_modules \
  -v anaya-visual-ui-modules:/work/packages/ui/node_modules \
  -w /work \
  -e CI=1 -e ANAYA_VISUAL=1 \
  "$image" \
  bash -c 'npm ci --no-audit --no-fund >/dev/null && cd packages/ui && npx vitest run visual "$@"' visual "$@"
