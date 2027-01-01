#!/usr/bin/env bash
# box.sh lock FILE.enc DIR  |  box.sh open FILE.enc DIR      key in $REEL_KEY
set -euo pipefail
test -n "${REEL_KEY:-}" || { echo "ERROR: REEL_KEY is missing"; exit 1; }
case "$1" in
  lock) tar -C "$3" -cf - . | openssl enc -aes-256-cbc -pbkdf2 -iter 200000 -salt -pass env:REEL_KEY -out "$2" ;;
  open) mkdir -p "$3"; openssl enc -d -aes-256-cbc -pbkdf2 -iter 200000 -pass env:REEL_KEY -in "$2" | tar -C "$3" -xf - ;;
esac
