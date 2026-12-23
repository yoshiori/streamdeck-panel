#!/bin/sh
# Stands in for stand-coach.py in the stand key's tests.
case "$1" in
  bar) echo '{"show": true, "mode": "away", "desk_up": true, "desk_lost": false, "too_long": false}' ;;
  stand | sit) ;;
  *) echo "unknown command '$1'" >&2; exit 1 ;;
esac
