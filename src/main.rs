//! take: record every AI generation take with how it was made, pick the best per shot, export the selects.
//! Store: .takes/blobs/<blake3>.<ext> (content-addressed copies, never overwritten) and .takes/takes/<id>.json (one per take).
use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

const DIR: &str = ".takes";

#[derive(Parser)]
#[command(
    name = "take",
    version,
    about = "Track every AI generation take: how it was made, which one you picked"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Create .takes/ in the current folder
    Init,
    /// Run a generator and record the files it wrote: take run --shot s05 -- mflux-generate ... --output s05.png
    Run {
        #[arg(long)]
        shot: String,
        /// Files the command writes (default: the value of its --output / --out / -o)
        #[arg(long = "out")]
        out: Vec<PathBuf>,
        #[arg(long)]
        parent: Option<String>,
        #[arg(long)]
        note: Option<String>,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true, required = true)]
        cmd: Vec<String>,
    },
    /// Record a file that already exists
    Add {
        #[arg(long)]
        shot: String,
        file: PathBuf,
        /// How it was made, as a JSON object: '{"model":"ltx-2","seed":505,"prompt":"..."}'
        #[arg(long)]
        gen: Option<String>,
        #[arg(long)]
        parent: Option<String>,
        #[arg(long)]
        note: Option<String>,
        /// How good it is, higher is better (e.g. how well speech recognition heard the line)
        #[arg(long)]
        score: Option<f64>,
    },
    /// Set a take's score, higher is better: take score 3fa9 0.96
    Score { id: String, value: f64 },
    /// List takes, oldest first (* = picked, x = rejected)
    Ls {
        #[arg(long)]
        shot: Option<String>,
    },
    /// Print one take as JSON
    Show { id: String },
    /// Make this take the one used for its shot; --best SHOT picks its highest-scored take that is not rejected
    Pick {
        #[arg(required_unless_present = "best")]
        id: Option<String>,
        #[arg(long, conflicts_with = "id")]
        best: Option<String>,
    },
    /// Mark a take as rejected (the file is kept): take reject 3fa9 --note "garbled the second word"
    Reject {
        id: String,
        #[arg(long)]
        note: Option<String>,
    },
    /// Copy each shot's picked take to DIR/<shot>.<ext>
    Export { dir: PathBuf },
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
enum Status {
    Candidate,
    Picked,
    Rejected,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Take {
    id: String,
    shot: String,
    /// where the generator wrote it
    file: String,
    /// .takes/blobs/<blob>
    blob: String,
    created_ms: u64,
    status: Status,
    gen: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    parent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    score: Option<f64>,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    if let Cmd::Init = cli.cmd {
        fs::create_dir_all(Path::new(DIR).join("blobs"))?;
        fs::create_dir_all(Path::new(DIR).join("takes"))?;
        println!("created {DIR}/");
        return Ok(());
    }
    let root = find_root(&std::env::current_dir()?)?;
    match cli.cmd {
        Cmd::Init => unreachable!(),
        Cmd::Run {
            shot,
            out,
            parent,
            note,
            cmd,
        } => {
            let mut gen = parse_flags(&cmd[1..]);
            let outs = if out.is_empty() {
                default_outputs(&gen)
            } else {
                out
            };
            if outs.is_empty() {
                bail!("can't tell which file the command writes; add --out <file> before --");
            }
            let t0 = Instant::now();
            let st = Command::new(&cmd[0])
                .args(&cmd[1..])
                .status()
                .with_context(|| format!("running {}", cmd[0]))?;
            if !st.success() {
                bail!("{} failed ({st}); nothing recorded", cmd[0]);
            }
            gen.insert("cmd".into(), json!(cmd));
            gen.insert("ms".into(), json!(t0.elapsed().as_millis() as u64));
            for f in outs {
                report(record(
                    &root,
                    &shot,
                    &f,
                    Value::Object(gen.clone()),
                    parent.clone(),
                    note.clone(),
                    None,
                )?);
            }
        }
        Cmd::Add {
            shot,
            file,
            gen,
            parent,
            note,
            score,
        } => {
            let gen: Value = match gen {
                Some(s) => serde_json::from_str(&s).context("--gen must be a JSON object")?,
                None => json!({}),
            };
            report(record(
                &root,
                &shot,
                &file,
                gen,
                parent,
                note,
                check_score(score)?,
            )?);
        }
        Cmd::Score { id, value } => {
            let mut t = find(&root, &id)?;
            t.score = check_score(Some(value))?;
            save(&root, &t)?;
            println!("scored {} ({}) {value}", t.id, t.shot);
        }
        Cmd::Ls { shot } => {
            let now = now_ms();
            let takes: Vec<Take> = load(&root)?
                .into_iter()
                .filter(|t| shot.as_ref().is_none_or(|s| &t.shot == s))
                .collect();
            let w = |f: fn(&Take) -> usize| takes.iter().map(f).max().unwrap_or(0);
            let (ws, wf) = (w(|t| t.shot.chars().count()), w(|t| t.file.chars().count()));
            for t in &takes {
                let mark = match t.status {
                    Status::Picked => '*',
                    Status::Rejected => 'x',
                    Status::Candidate => ' ',
                };
                let seed = t.gen.get("seed").map(|v| v.to_string()).unwrap_or_default();
                let score = t.score.map(|s| format!("{s:.2}")).unwrap_or_default();
                let prompt: String = t
                    .gen
                    .get("prompt")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .chars()
                    .take(50)
                    .collect();
                let note = t
                    .note
                    .as_deref()
                    .map(|n| format!("  ({n})"))
                    .unwrap_or_default();
                println!(
                    "{mark} {}  {:<ws$}  {:>7}  {:>6}  {:>5}  {:<wf$}  {}{}",
                    t.id,
                    t.shot,
                    ago(now - t.created_ms),
                    seed.trim_matches('"'),
                    score,
                    t.file,
                    prompt,
                    note
                );
            }
        }
        Cmd::Show { id } => println!("{}", serde_json::to_string_pretty(&find(&root, &id)?)?),
        Cmd::Pick { id, best: shot } => {
            let id = match shot {
                Some(s) => best(&root, &s)?.id,
                None => id.expect("clap requires an id without --best"),
            };
            let t = set_status(&root, &id, Status::Picked)?;
            let score = t.score.map(|s| format!(", score {s}")).unwrap_or_default();
            println!("picked {} for {}{score}", t.id, t.shot);
        }
        Cmd::Reject { id, note } => {
            let mut t = set_status(&root, &id, Status::Rejected)?;
            if note.is_some() {
                t.note = note;
                save(&root, &t)?;
            }
            println!("rejected {} ({})", t.id, t.shot);
        }
        Cmd::Export { dir } => {
            let (done, missing) = export(&root, &dir)?;
            println!("exported {done} shots to {}", dir.display());
            if !missing.is_empty() {
                println!("no pick yet: {}", missing.join(" "));
            }
        }
    }
    Ok(())
}

fn report((t, new): (Take, bool)) {
    if new {
        println!("recorded {} {} <- {}", t.id, t.shot, t.file);
    } else {
        println!(
            "same file as take {} ({}), not recorded again",
            t.id, t.shot
        );
    }
}

fn find_root(start: &Path) -> Result<PathBuf> {
    start
        .ancestors()
        .find(|d| d.join(DIR).is_dir())
        .map(|d| d.join(DIR))
        .context("no .takes/ here or above; run 'take init' in the project folder")
}

/// Best-effort settings from a generator's arguments (the full command is stored too):
/// "--key value", "--key a b c" (lists only after a --long flag), "-k value" and ffmpeg-style "-key value".
fn parse_flags(args: &[String]) -> Map<String, Value> {
    let mut m = Map::new();
    let mut i = 0;
    while i < args.len() {
        let long = args[i].strip_prefix("--");
        let short = args[i]
            .strip_prefix('-')
            .filter(|k| !k.is_empty() && k.parse::<f64>().is_err());
        if let Some(k) = long.or(short) {
            let vals: Vec<&String> = args[i + 1..]
                .iter()
                .take_while(|a| !a.starts_with('-') || a.parse::<f64>().is_ok())
                .take(if long.is_some() { usize::MAX } else { 1 })
                .collect();
            i += 1 + vals.len();
            let v = |s: &String| {
                s.parse::<i64>()
                    .map(Value::from)
                    .or_else(|_| s.parse::<f64>().map(Value::from))
                    .unwrap_or_else(|_| json!(s))
            };
            m.insert(
                k.replace('-', "_"),
                match vals.len() {
                    0 => json!(true),
                    1 => v(vals[0]),
                    _ => Value::Array(vals.into_iter().map(v).collect()),
                },
            );
        } else {
            i += 1;
        }
    }
    m
}

fn default_outputs(gen: &Map<String, Value>) -> Vec<PathBuf> {
    ["output", "out", "o"]
        .iter()
        .find_map(|k| gen.get(*k).and_then(Value::as_str))
        .map(PathBuf::from)
        .into_iter()
        .collect()
}

/// Copy the file into the store and write its take. Returns (take, false) when this exact file is already a take.
fn record(
    root: &Path,
    shot: &str,
    file: &Path,
    gen: Value,
    parent: Option<String>,
    note: Option<String>,
    score: Option<f64>,
) -> Result<(Take, bool)> {
    if !gen.is_object() {
        bail!("generation info must be a JSON object");
    }
    let mut h = blake3::Hasher::new();
    io::copy(
        &mut fs::File::open(file).with_context(|| format!("reading {}", file.display()))?,
        &mut h,
    )?;
    let hash = h.finalize().to_hex().to_string();
    let ext = file
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let blob = format!("{hash}{ext}");
    if let Some(t) = load(root)?
        .into_iter()
        .find(|t| t.blob == blob && t.shot == shot)
    {
        return Ok((t, false));
    }
    let dst = root.join("blobs").join(&blob);
    if !dst.exists() {
        fs::copy(file, &dst)?; // a copy, not a link: generators that rewrite in place must not change a stored take
    }
    let created_ms = now_ms();
    let id =
        blake3::hash(format!("{hash}/{shot}/{created_ms}").as_bytes()).to_hex()[..8].to_string();
    let t = Take {
        id,
        shot: shot.into(),
        file: file.display().to_string(),
        blob,
        created_ms,
        status: Status::Candidate,
        gen,
        parent,
        note,
        score,
    };
    // create_new: a short-id collision must fail loudly, never replace another take
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(root.join("takes").join(format!("{}.json", t.id)))
        .with_context(|| format!("take id {} already exists; record again", t.id))?;
    io::Write::write_all(
        &mut f,
        (serde_json::to_string_pretty(&t)? + "\n").as_bytes(),
    )?;
    Ok((t, true))
}

fn load(root: &Path) -> Result<Vec<Take>> {
    let mut v = Vec::new();
    for e in fs::read_dir(root.join("takes"))? {
        let p = e?.path();
        if p.extension().is_some_and(|x| x == "json") {
            v.push(
                serde_json::from_str(&fs::read_to_string(&p)?)
                    .with_context(|| format!("bad take file {}", p.display()))?,
            );
        }
    }
    v.sort_by_key(|t: &Take| t.created_ms);
    Ok(v)
}

fn save(root: &Path, t: &Take) -> Result<()> {
    Ok(fs::write(
        root.join("takes").join(format!("{}.json", t.id)),
        serde_json::to_string_pretty(t)? + "\n",
    )?)
}

/// A take by id or unique id prefix.
fn find(root: &Path, id: &str) -> Result<Take> {
    let mut m: Vec<Take> = load(root)?
        .into_iter()
        .filter(|t| t.id.starts_with(id))
        .collect();
    match m.len() {
        1 => Ok(m.remove(0)),
        0 => bail!("no take {id}"),
        n => bail!("{n} takes start with {id}; type more of the id"),
    }
}

fn check_score(s: Option<f64>) -> Result<Option<f64>> {
    match s {
        Some(v) if !v.is_finite() => bail!("a score must be a number, not {v}"),
        _ => Ok(s),
    }
}

/// The shot's highest-scored take that is not rejected; the newest wins a tie.
fn best(root: &Path, shot: &str) -> Result<Take> {
    load(root)?
        .into_iter()
        .filter(|t| t.shot == shot && t.status != Status::Rejected)
        .filter_map(|t| t.score.map(|s| (s, t)))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, t)| t)
        .with_context(|| format!("no scored take of {shot} that is not rejected"))
}

fn set_status(root: &Path, id: &str, s: Status) -> Result<Take> {
    let mut t = find(root, id)?;
    if s == Status::Picked {
        for mut o in load(root)?
            .into_iter()
            .filter(|o| o.shot == t.shot && o.status == Status::Picked && o.id != t.id)
        {
            o.status = Status::Candidate; // one pick per shot
            save(root, &o)?;
        }
    }
    t.status = s;
    save(root, &t)?;
    Ok(t)
}

/// Copy each shot's pick to dir/<shot>.<ext>; returns (shots exported, shots with takes but no pick).
fn export(root: &Path, dir: &Path) -> Result<(usize, Vec<String>)> {
    fs::create_dir_all(dir)?;
    let takes = load(root)?;
    let mut shots: Vec<&str> = takes.iter().map(|t| t.shot.as_str()).collect();
    shots.sort();
    shots.dedup();
    let (mut done, mut missing) = (0, Vec::new());
    for s in shots {
        match takes
            .iter()
            .find(|t| t.shot == s && t.status == Status::Picked)
        {
            Some(t) => {
                let ext = Path::new(&t.blob)
                    .extension()
                    .map(|e| format!(".{}", e.to_string_lossy()))
                    .unwrap_or_default();
                fs::copy(
                    root.join("blobs").join(&t.blob),
                    dir.join(format!("{s}{ext}")),
                )?;
                done += 1;
            }
            None => missing.push(s.to_string()),
        }
    }
    Ok((done, missing))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn ago(ms: u64) -> String {
    let s = ms / 1000;
    match s {
        0..=59 => format!("{s}s ago"),
        60..=3599 => format!("{}m ago", s / 60),
        3600..=86399 => format!("{}h ago", s / 3600),
        _ => format!("{}d ago", s / 86400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split(' ').map(String::from).collect()
    }

    #[test]
    fn flags() {
        let m = parse_flags(&args("--model flux2-klein-4b --steps 4 --image-paths a.png b.png --seed 505 --cfg -1.5 --offline -o x.png"));
        assert_eq!(m["model"], "flux2-klein-4b");
        assert_eq!(m["steps"], 4);
        assert_eq!(m["image_paths"], json!(["a.png", "b.png"]));
        assert_eq!(m["cfg"], -1.5);
        assert_eq!(m["offline"], true);
        assert_eq!(default_outputs(&m), vec![PathBuf::from("x.png")]);

        let f = parse_flags(&args("-loglevel error -y -f lavfi -i testsrc=d=1 out.mp4"));
        assert_eq!(f["loglevel"], "error");
        assert_eq!(
            f["i"], "testsrc=d=1",
            "a single-dash flag takes one value, not the output after it"
        );
        assert_eq!(f["y"], true);
    }

    #[test]
    fn record_pick_export() -> Result<()> {
        let base = std::env::temp_dir().join(format!("takebook-test-{}", now_ms()));
        let root = base.join(DIR);
        fs::create_dir_all(root.join("blobs"))?;
        fs::create_dir_all(root.join("takes"))?;
        let f = base.join("s05.png");

        fs::write(&f, "take one")?;
        let (a, new) = record(&root, "s05", &f, json!({"seed": 1}), None, None, None)?;
        assert!(new);
        fs::write(&f, "take two")?; // the generator overwrites its output
        let (b, _) = record(
            &root,
            "s05",
            &f,
            json!({"seed": 2}),
            Some(a.id.clone()),
            None,
            None,
        )?;
        let (same, new) = record(&root, "s05", &f, json!({}), None, None, None)?;
        assert!(!new && same.id == b.id, "identical file is not a new take");
        let (_, new) = record(&root, "s07", &f, json!({}), None, None, None)?;
        assert!(new, "the same file may be a take of another shot");
        fs::write(base.join("s06.png"), "other shot")?;
        record(
            &root,
            "s06",
            &base.join("s06.png"),
            json!({}),
            None,
            None,
            None,
        )?;

        set_status(&root, &b.id, Status::Picked)?;
        set_status(&root, &a.id, Status::Picked)?;
        assert_eq!(
            find(&root, &b.id)?.status,
            Status::Candidate,
            "picking a moves the pick off b"
        );

        let (done, missing) = export(&root, &base.join("selects"))?;
        assert_eq!(
            (done, missing),
            (1, vec!["s06".to_string(), "s07".to_string()])
        );
        assert_eq!(
            fs::read_to_string(base.join("selects/s05.png"))?,
            "take one",
            "first take survived the overwrite"
        );
        fs::remove_dir_all(&base)?;
        Ok(())
    }

    #[test]
    fn best_by_score() -> Result<()> {
        let base = std::env::temp_dir().join(format!("takebook-best-{}", now_ms()));
        let root = base.join(DIR);
        fs::create_dir_all(root.join("blobs"))?;
        fs::create_dir_all(root.join("takes"))?;
        let f = base.join("d13.wav");
        let mut ids = Vec::new();
        for (body, score) in [
            ("a", Some(0.71)),
            ("b", Some(1.0)),
            ("c", None),
            ("d", Some(0.96)),
        ] {
            fs::write(&f, body)?;
            ids.push(record(&root, "d13", &f, json!({}), None, None, score)?.0.id);
        }
        assert!(best(&root, "d07").is_err(), "no takes, no best");
        assert_eq!(best(&root, "d13")?.id, ids[1]);
        set_status(&root, &ids[1], Status::Rejected)?;
        assert_eq!(
            best(&root, "d13")?.id,
            ids[3],
            "a rejected take is never best"
        );
        assert!(check_score(Some(f64::NAN)).is_err());
        fs::remove_dir_all(&base)?;
        Ok(())
    }
}
