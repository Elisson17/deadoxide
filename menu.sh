#!/bin/sh
# Usage: PZ_ROOT=/path/to/ProjectZomboid/projectzomboid sh menu.sh
set -eu
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"
if [ "$#" -gt 0 ]; then PZ_ROOT=$1; export PZ_ROOT; fi
if [ -z "${PZ_ROOT:-}" ]; then
  echo 'Set PZ_ROOT or pass the folder containing projectzomboid.jar.' >&2
  exit 2
fi
exec cargo run --locked -p zomboid-client -- "$PZ_ROOT" --menu
