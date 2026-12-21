# takebook

An AI shot takes 20-50 tries. Most pipelines overwrite the last one and forget the prompt and seed.
`take` records every generation with how it was made, lets you pick the best take per shot, and exports the picks.

Local-first, plain files, MIT.

## Use

```sh
take init                                   # creates .takes/ in the project
take run --shot s05 -- mflux-generate-z-image-turbo --seed 505 --prompt "..." --output stills/s05.png
take add --shot s05 clips/s05.mp4 --gen '{"model":"ltx-2","seed":505}'   # a file made some other way
take ls --shot s05                          # every take of s05; * = picked, x = rejected
take pick 3fa9                              # id or unique prefix
take reject 77c1 --note "extra hand"        # rejected takes keep their file and say why
take export clips/                          # each shot's pick -> clips/<shot>.<ext>
take sheet                                  # .takes/sheet.html: every take side by side, to compare in a browser
```

Scores, for takes a script can judge (a speech-recognition match for a voice line, an aesthetic score for a still):

```sh
take add --shot voice/vi/d13 voice/vi/d13.wav --score 0.71 --gen '{"text":"..."}'
take score 9b2e 1.0                         # or set it later
take pick --best voice/vi/d13               # highest score that is not rejected; the newest wins a tie
```

`take run` runs the command, then stores what it wrote: the value of its `--output`, `--out` or `-o`, or the files given with `take run --out <file>`.
It keeps every `--flag value` of the command plus the full command line, so the seed, prompt, model and reference pictures are known later.

From Python:

```python
subprocess.run(["take", "add", "--shot", name, out, "--gen", json.dumps({"prompt": prompt, "seed": seed})], check=True)
```

More in [examples/](examples/): the whole loop with ffmpeg, seeds of a still, voice takes scored by speech recognition.

## Store

- `.takes/blobs/<blake3>.<ext>`: a copy of every take, named by its content. Never overwritten or deleted.
- `.takes/takes/<id>.json`: one file per take (shot, source file, status, generation settings, parent take).

## Install

A binary for macOS (Apple Silicon) or Linux (x86_64, arm64), from [releases](https://github.com/balx/takebook/releases):

```sh
curl -L https://github.com/balx/takebook/releases/latest/download/take-aarch64-apple-darwin.tar.gz | tar xz   # puts ./take here
```

Linux: `take-x86_64-unknown-linux-musl.tar.gz` or `take-aarch64-unknown-linux-musl.tar.gz`, static.

Or with Nix or Cargo:

```sh
nix profile install github:balx/takebook
cargo install --git https://github.com/balx/takebook
```

As a flake input: `inputs.takebook.url = "github:balx/takebook";`, then `takebook.packages.${system}.default`.

## Develop

```sh
nix develop
cargo test && cargo clippy --all-targets -- -D warnings
cargo install --path .
```
