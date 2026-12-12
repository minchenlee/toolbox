//! Settings. Machine-wide limits come from `$SLOTQ_DIR/slotq-config`, then the environment, then defaults.
//!
//! The file wins over the environment: everyone who uses one queue reads one file, so two agents with different
//! shells cannot run the same pool with different limits. Per-call settings (`SLOTQ_WHO`, `SLOTQ_POOL`, ...) stay
//! in the environment only.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::str::FromStr;

pub const FILE_NAME: &str = "slotq-config";

/// Keys the file may set, besides `SLOTQ_POOL_<NAME>`.
const FILE_KEYS: &[&str] =
    &["SLOTQ_MIN_DISK_GB", "SLOTQ_DISK_PATH", "SLOTQ_MIN_FREE_PCT", "SLOTQ_LOAD_FRAC", "SLOTQ_SETTLE_SEC"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    File,
    Env,
    Default,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::File => "file",
            Source::Env => "env",
            Source::Default => "default",
        }
    }
}

pub struct Config {
    /// Where the slots, the line, the history and `slotq-config` live (`SLOTQ_DIR`).
    pub root: PathBuf,
    /// No job starts while the disk has less free than this, in GiB (`SLOTQ_MIN_DISK_GB`).
    pub min_disk_gb: f64,
    /// A second job in a pool waits while less memory than this is free, in percent (`SLOTQ_MIN_FREE_PCT`).
    pub min_free_pct: u32,
    /// A second job in a pool waits while the 1-minute load is at or above this share of the cores (`SLOTQ_LOAD_FRAC`).
    pub load_frac: f64,
    /// A second job in a pool waits until the newest one there has run this long, so its load shows (`SLOTQ_SETTLE_SEC`).
    pub settle_ms: u64,
    /// The file system whose free space counts (`SLOTQ_DISK_PATH`, default the home folder).
    pub disk_path: PathBuf,
    /// The usable lines of `slotq-config`, by key.
    file: BTreeMap<String, String>,
    /// Where each scalar setting above came from, for `slotq config`.
    sources: BTreeMap<&'static str, Source>,
    /// Lines of `slotq-config` that slotq could not use, as `path:line: why`.
    pub problems: Vec<String>,
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

/// `SLOTQ_POOL_<NAME>` with the pool name in capitals, the only spelling `slots` looks up.
fn is_pool_key(key: &str) -> bool {
    key.strip_prefix("SLOTQ_POOL_").is_some_and(|p| p == p.to_ascii_uppercase() && valid_pool(&p.to_ascii_lowercase()))
}

/// Splits a line into words like a shell: spaces separate words, and '...' or "..." keep spaces inside one word.
/// The quotes themselves are dropped. `None` when a quote is not closed.
fn shell_words(line: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    for c in line.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => word.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                in_word = true;
            }
            (None, c) if c.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            (None, c) => {
                word.push(c);
                in_word = true;
            }
        }
    }
    if quote.is_some() {
        return None;
    }
    if in_word {
        words.push(word);
    }
    Some(words)
}

/// Whether `value` is usable for `key`; a value that is not is reported and skipped.
fn valid_value(key: &str, value: &str) -> bool {
    match key {
        "SLOTQ_DISK_PATH" => !value.is_empty(),
        "SLOTQ_MIN_FREE_PCT" => value.parse::<u32>().is_ok(),
        // Kept in milliseconds, so it must still fit after `* 1000`.
        "SLOTQ_SETTLE_SEC" => value.parse::<u64>().is_ok_and(|v| v.checked_mul(1000).is_some()),
        k if is_pool_key(k) => value.parse::<usize>().is_ok(),
        _ => value.parse::<f64>().is_ok_and(f64::is_finite),
    }
}

/// Reads `KEY=VALUE` lines. Blank lines, `# comments` and a leading `export ` are allowed, so a line copied from
/// a shell profile works, including `export A=1 B=2`. A later line for the same key wins.
fn read_file(path: &Path, problems: &mut Vec<String>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return out,
        Err(e) => {
            problems.push(format!("{}: cannot read: {e}", path.display()));
            return out;
        }
    };
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let at = format!("{}:{}", path.display(), i + 1);
        let line = line.strip_prefix("export ").unwrap_or(line).trim();
        let Some(words) = shell_words(line) else {
            problems.push(format!("{at}: a quote is not closed"));
            continue;
        };
        for word in &words {
            let Some((k, v)) = word.split_once('=') else {
                problems.push(format!("{at}: expected KEY=VALUE, got '{word}'"));
                continue;
            };
            if !(FILE_KEYS.contains(&k) || is_pool_key(k)) {
                if k.starts_with("SLOTQ_POOL_") && valid_pool(&k["SLOTQ_POOL_".len()..].to_ascii_lowercase()) {
                    problems.push(format!("{at}: write {k} in capitals: {}", k.to_ascii_uppercase()));
                } else if k.starts_with("SLOTQ_") {
                    problems.push(format!("{at}: {k} is not a machine-wide limit; set it per call in the environment"));
                } else {
                    problems.push(format!("{at}: unknown setting {k}"));
                }
            } else if !valid_value(k, v) {
                problems.push(format!("{at}: {k}={v} is not a valid value; ignored"));
            } else {
                out.insert(k.to_string(), v.to_string());
            }
        }
    }
    out
}

impl Config {
    pub fn load() -> Config {
        let root = match std::env::var_os("SLOTQ_DIR") {
            Some(d) => PathBuf::from(d),
            None => match std::env::var_os("XDG_STATE_HOME") {
                Some(s) => PathBuf::from(s).join("slotq"),
                None => home().join(".local/state/slotq"),
            },
        };
        let mut problems = Vec::new();
        let file = read_file(&root.join(FILE_NAME), &mut problems);
        let mut cfg = Config {
            root,
            min_disk_gb: 0.0,
            min_free_pct: 0,
            load_frac: 0.0,
            settle_ms: 0,
            disk_path: PathBuf::new(),
            file,
            sources: BTreeMap::new(),
            problems,
        };
        let mut src = BTreeMap::new();
        let (v, s) = cfg.get("SLOTQ_MIN_DISK_GB", 5.0);
        cfg.min_disk_gb = v;
        src.insert("SLOTQ_MIN_DISK_GB", s);
        let (v, s) = cfg.get("SLOTQ_MIN_FREE_PCT", 30);
        cfg.min_free_pct = v;
        src.insert("SLOTQ_MIN_FREE_PCT", s);
        let (v, s) = cfg.get("SLOTQ_LOAD_FRAC", 0.9);
        cfg.load_frac = v;
        src.insert("SLOTQ_LOAD_FRAC", s);
        let (v, s) = cfg.get("SLOTQ_SETTLE_SEC", 60u64);
        cfg.settle_ms = v.saturating_mul(1000);
        src.insert("SLOTQ_SETTLE_SEC", s);
        let (v, s) = cfg.get("SLOTQ_DISK_PATH", String::new());
        cfg.disk_path = if v.is_empty() {
            home()
        } else if let Some(rest) = v.strip_prefix("~/") {
            home().join(rest)
        } else {
            PathBuf::from(v)
        };
        src.insert("SLOTQ_DISK_PATH", s);
        cfg.sources = src;
        cfg
    }

    pub fn file_path(&self) -> PathBuf {
        self.root.join(FILE_NAME)
    }

    /// A machine-wide value from the file, else the environment, else `default`. The file holds only values that
    /// parse; an environment value that does not parse is skipped.
    fn get<T: FromStr>(&self, key: &str, default: T) -> (T, Source) {
        if let Some(v) = self.file.get(key).and_then(|v| v.parse().ok()) {
            return (v, Source::File);
        }
        match std::env::var(key).ok().and_then(|v| v.trim().parse().ok()) {
            Some(v) => (v, Source::Env),
            None => (default, Source::Default),
        }
    }

    fn slots_and_source(&self, pool: &str) -> (usize, Source) {
        let key = format!("SLOTQ_POOL_{}", pool.to_ascii_uppercase());
        let (n, s) = self.get(&key, if pool == "default" { 3 } else { 1 });
        (n.max(1), s)
    }

    /// How many jobs a pool runs at once: `SLOTQ_POOL_<NAME>`, else 3 for `default` and 1 for any other pool.
    /// Pool names have no `-`, so each name has its own key.
    pub fn slots(&self, pool: &str) -> usize {
        self.slots_and_source(pool).0
    }

    /// Pools named in the file or the environment, so `status` lists them before anyone has used them.
    pub fn named_pools(&self) -> Vec<String> {
        self.file
            .keys()
            .cloned()
            .chain(std::env::vars().map(|(k, _)| k))
            .filter(|k| is_pool_key(k))
            .map(|k| k["SLOTQ_POOL_".len()..].to_ascii_lowercase())
            .collect()
    }

    /// Prints the problems in `slotq-config` to stderr, one line each.
    pub fn warn(&self) {
        for p in &self.problems {
            eprintln!("slotq: {p}");
        }
    }

    /// Every machine-wide setting with its value and source, for `slotq config`.
    pub fn describe(&self) -> Vec<(String, String, Source)> {
        let mut pools = self.named_pools();
        pools.push("default".into());
        pools.sort();
        pools.dedup();
        let mut out: Vec<(String, String, Source)> = pools
            .iter()
            .map(|p| {
                let (n, s) = self.slots_and_source(p);
                (format!("SLOTQ_POOL_{}", p.to_ascii_uppercase()), n.to_string(), s)
            })
            .collect();
        let values = [
            ("SLOTQ_MIN_DISK_GB", self.min_disk_gb.to_string()),
            ("SLOTQ_DISK_PATH", self.disk_path.display().to_string()),
            ("SLOTQ_MIN_FREE_PCT", self.min_free_pct.to_string()),
            ("SLOTQ_LOAD_FRAC", self.load_frac.to_string()),
            ("SLOTQ_SETTLE_SEC", (self.settle_ms / 1000).to_string()),
        ];
        for (k, v) in values {
            out.push((k.to_string(), v, self.sources.get(k).copied().unwrap_or(Source::Default)));
        }
        out
    }
}

pub fn valid_pool(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// `slotq config`: where the file is, and every machine-wide setting with its value and source.
/// Exit 1 when the file has lines slotq cannot use.
pub fn cmd_config(args: &[String]) -> i32 {
    if let Some(a) = args.first() {
        eprintln!("slotq: unknown option {a}\nusage: slotq config");
        return 2;
    }
    let cfg = Config::load();
    let path = cfg.file_path();
    if path.exists() {
        println!("{}", path.display());
    } else {
        println!("{} (not there; values come from the environment or defaults)", path.display());
    }
    for (k, v, s) in cfg.describe() {
        println!("  {k:<20} {v:<14} {}", s.name());
    }
    for p in &cfg.problems {
        println!("problem: {p}");
    }
    i32::from(!cfg.problems.is_empty())
}
