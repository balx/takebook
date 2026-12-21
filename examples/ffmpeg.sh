#!/usr/bin/env bash
# The whole loop, with ffmpeg standing in for an AI video generator: three takes of one shot, reject one, pick one, export.
# Needs take and ffmpeg; runs in a new temporary folder.   bash examples/ffmpeg.sh
set -euo pipefail
cd "$(mktemp -d)"
take init

# Each run overwrites s01.mp4, like most generators do; take keeps a copy of every version.
for seed in 1 2 3; do
  take run --shot s01 --out s01.mp4 -- \
    ffmpeg -loglevel error -y -f lavfi -i "cellauto=s=320x240:rule=110:seed=$seed" -t 1 -pix_fmt yuv420p s01.mp4
done
take ls

first=$(take ls --shot s01 | awk 'NR==1 {print $1}')
second=$(take ls --shot s01 | awk 'NR==2 {print $1}')
take reject "$first" --note "flicker in the last frames"
take pick "$second"
take ls

take sheet                 # .takes/sheet.html: the three takes side by side
take export selects        # selects/s01.mp4 is the second take, though s01.mp4 now holds the third
cmp -s selects/s01.mp4 "$(take show "$second" | sed -n 's/.*"blob": "\(.*\)".*/.takes\/blobs\/\1/p')"
echo "ok: selects/s01.mp4 is take $second ($(pwd))"
