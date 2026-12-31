#!/bin/sh
# Records asciiverse/en-prise.cast, the catalog preview (100x30), with hub's
# castrec (../hub). Run from the repo after cargo build --release. The
# computer plays itself (--watch, Easy, which trades more): first with the fights shown, then
# the menu turns the captures into duels. 12 frames a second keeps the file
# small (a fight repaints the whole view).
set -eu
hub=${HUB:-../hub}
seed=${SEED:-7}
out=${1:-asciiverse/en-prise.cast}
home=$(mktemp -d)
CAST_COLS=100 CAST_ROWS=30 HOME="$home" XDG_DATA_HOME="$home/data" \
  python3 "$hub/tools/castrec.py" "$out" . "w13;kesc;w0.5;r6:down:0.12;w0.3;kenter;w0.9;kesc;w44;kq" -- target/release/en-prise --watch --easy --seed "$seed" --fps 12
rm -rf "$home"
