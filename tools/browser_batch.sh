#!/bin/zsh
# Agent-run browser batch (ported from the spike, T11; Chrome is the
# reference browser).
# Usage: tools/browser_batch.sh Chrome|Safari OUTFILE "query1" "query2" ...
# Each query is appended to http://localhost:8080/?report=8081& and opened in
# a new tab (the browser comes to the front: a hidden tab is throttled). The
# script waits until the tab's MEASURE line arrives in OUTFILE (max 400 s),
# then closes every tab whose URL contains "report=8081" (only the tabs this
# script opened). Firefox is not supported: close its tabs by hand.
# Needs: `trunk serve --release --port 8080` and
#        `python3 tools/result_listener.py 8081 OUTFILE` running.
# Rules (CLAUDE.md): ask the owner first, machine idle, short runs.
B=$1; OUT=$2; shift 2
case $B in
  Chrome) APP="Google Chrome" ;;
  Safari) APP="Safari" ;;
  *) echo "browser must be Chrome or Safari"; exit 1 ;;
esac
BASE="http://localhost:8080/?report=8081&"
touch $OUT
close_tabs() {
  osascript -e "tell application \"$APP\" to close (every tab of every window whose URL contains \"report=8081\")" 2>/dev/null
}
for r in "$@"; do
  n=$(( $(wc -l < $OUT) + 1 ))
  echo "$(date +%T) $B: $r"
  open -a "$APP" "$BASE$r"
  t=0
  while [ $(wc -l < $OUT) -lt $n ] && [ $t -lt 400 ]; do sleep 2; t=$((t+2)); done
  [ $t -ge 400 ] && echo "TIMEOUT $B $r" >> $OUT
  close_tabs
  sleep 2
done
echo "$(date +%T) $B done"
