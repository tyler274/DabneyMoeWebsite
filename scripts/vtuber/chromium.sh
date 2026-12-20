#!/usr/bin/env bash
set -euo pipefail
# Software rendering only for the hermetic canvas fixtures, never for the site.
exec "$VT_BROWSER" --use-gl=angle --use-angle=swiftshader --enable-unsafe-swiftshader "$@"
