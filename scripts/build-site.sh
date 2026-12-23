#!/bin/sh
# Build the page as a static site that replays the record run, for hosts that
# cannot run the engine. The server serves the same files in live mode.
set -eu
cd "$(dirname "$0")/.."
rm -rf dist
mkdir dist
cp web/app.js web/fire.js web/style.css web/fire.webp web/icon.svg web/og.png dist/
cp web/fonts/google-sans.woff2 dist/
cp results/challenge-1000.json dist/record.json
sed 's/<body>/<body class="replay">/' web/index.html > dist/index.html
grep -q 'class="replay"' dist/index.html
