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
take export clips/                          # each shot's pick -> clips/<shot>.<ext>
```

`take run` runs the command, then stores what it wrote: the value of its `--output`, `--out` or `-o`, or the files given with `take run --out <file>`.
It keeps every `--flag value` of the command plus the full command line, so the seed, prompt, model and reference pictures are known later.

From Python:

```python
subprocess.run(["take", "add", "--shot", name, out, "--gen", json.dumps({"prompt": prompt, "seed": seed})], check=True)
```

## Store

- `.takes/blobs/<blake3>.<ext>`: a copy of every take, named by its content. Never overwritten or deleted.
- `.takes/takes/<id>.json`: one file per take (shot, source file, status, generation settings, parent take).

## Develop

```sh
nix develop
cargo test && cargo clippy --all-targets -- -D warnings
cargo install --path .
```
