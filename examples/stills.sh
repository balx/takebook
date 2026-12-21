#!/usr/bin/env bash
# Five seeds of one still with an image model, then look at them and keep the best.
# Needs take and mflux (pip install mflux; Apple Silicon). Any generator with an --output flag works the same way.
#   bash examples/stills.sh "a lighthouse on a cliff at dawn, film still"
set -euo pipefail
prompt=${1:-"a lighthouse on a cliff at dawn, film still"}
[ -d .takes ] || take init

for seed in 11 23 37 41 59; do
  # take reads --seed, --prompt, --model and --output from the command; --output is the file it records
  take run --shot lighthouse -- \
    mflux-generate-z-image-turbo --model mflux-community/z-image-turbo-mflux-q8 --steps 9 \
      --seed "$seed" --prompt "$prompt" --output lighthouse.png
done

take ls --shot lighthouse   # the seed and prompt of every take
# Open .takes/blobs/ to compare them, then:
#   take pick <id>          # or take reject <id> --note "melted hands"
#   take export stills/     # stills/lighthouse.png is your pick
