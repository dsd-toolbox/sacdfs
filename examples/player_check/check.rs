// SPDX-License-Identifier: GPL-3.0-or-later

//! The command line, the containers, and the verdict.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

use clap::{Parser, Subcommand, ValueEnum};

use crate::copy::{self, Spoil};
use crate::drivers::{self, Library};
use crate::judge::{Record, judge};
use crate::run::{Deadline, Fail, clean_up, must, remove_container_later, remove_dir_later};
use crate::{mount, page, tags};

const MINUTE: Duration = Duration::from_secs(60);

#[derive(Debug, Parser)]
#[command(about = "Compares what music servers show of a sacdfs mount with the files' own tags")]
struct Cli {
    #[command(subcommand)]
    what: What,
}

#[derive(Debug, Subcommand)]
enum What {
    /// Run the check. Exit codes: 0 passed, 1 sacdfs shows something wrong, 3 not checked.
    Check(CheckArgs),
    /// Print the page docs/compatibility.md, made of the result files in RESULTS.
    Page {
        results: PathBuf,
        release: String,
        /// The page before: a player without a result keeps its row.
        #[arg(long)]
        previous: Option<PathBuf>,
    },
    /// (internal) Print the tags of the DSF files below MOUNT.
    #[command(hide = true)]
    Tags { mount: PathBuf },
    /// (internal) Ask MOUNT something that no cache can answer.
    #[command(hide = true)]
    Probe { mount: PathBuf },
}

#[derive(Clone, Debug, clap::Args)]
struct CheckArgs {
    /// The sacdfs program to check.
    sacdfs: PathBuf,
    /// The folder with the images.
    images: PathBuf,
    /// Where the results and logs go.
    out: PathBuf,
    /// The version, for the page.
    release: String,
    /// All of them if none is given.
    #[arg(value_enum)]
    players: Vec<Player>,
    /// Seconds for each player, its start included.
    #[arg(long, default_value_t = 1200)]
    limit: u64,
    /// Seconds for everything together. Who has no result by then is not checked: out of time.
    #[arg(long, default_value_t = 7200)]
    all_limit: u64,
    /// mount-copy only: change one title or cover of the copy; the check must then fail.
    #[arg(long)]
    spoil: Option<Spoil>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum Player {
    Jellyfin,
    Navidrome,
    Lms,
    Mpd,
    /// The mount against a plain copy of its files, covers included.
    MountCopy,
}

// Pinned by digest (the tag is kept for the reader); a digest is the image index, so every machine gets the same. To update: read
// the new digest from the registry, change it here, and say so in the pull request.
// Docker Hub has no jellyfin tag 12.4.0; 12.4 is the 12.4 line (build 20261026-211555).
const JELLYFIN: &str = "docker.io/jellyfin/jellyfin:12.4@sha256:fea863d0cd9ec445985d9c75fc6ed64e38a1d2766cf0c250a33d553f4fc1b771";
const NAVIDROME: &str = "docker.io/deluan/navidrome:0.64.2@sha256:38dc2727bfcfd5ede290f8ada114fc90368146f265ae4701ddddbcbe2a44ee52";
const LYRION: &str = "docker.io/lmscommunity/lyrionmusicserver:9.1.1@sha256:f7bb1d01d54c7eae0f382414491a5b98290014f0e9877b2cbb7484e0538ce1a4";
const DEBIAN: &str = "docker.io/library/debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0";

/// MPD comes from the Debian mirror at run time: this version, or the current one of the same Debian release when the mirror no
/// longer holds it. The version that ran is in the result.
const MPD: &str = r#"echo 'Acquire::Retries "3";' > /etc/apt/apt.conf.d/retries
apt-get update -qq || exit 1
apt-get install -y -qq mpd=0.24.4-1 > /dev/null || apt-get install -y -qq mpd > /dev/null || exit 1
cat > /etc/mpd.conf <<'END'
music_directory "/music"
bind_to_address "0.0.0.0"
port "6600"
db_file "/tmp/db"
state_file "/tmp/state"
audio_output {
type "null"
name "n"
}
END
exec mpd --no-daemon /etc/mpd.conf"#;

/// How to run one player.
struct Setup {
    label: &'static str,
    image: &'static str,
    /// Empty: asked in the container.
    version: &'static str,
    port: u16,
    options: &'static [&'static str],
    command: &'static [&'static str],
    /// The player cuts longer texts at this many characters.
    text_limit: Option<usize>,
    driver: fn(u16, Deadline) -> Result<Library, String>,
}

impl Player {
    fn name(self) -> &'static str {
        match self {
            Player::Jellyfin => "jellyfin",
            Player::Navidrome => "navidrome",
            Player::Lms => "lms",
            Player::Mpd => "mpd",
            Player::MountCopy => "mount-copy",
        }
    }

    /// `None` for `mount-copy`, which is no player.
    fn setup(self) -> Option<Setup> {
        Some(match self {
            Player::Jellyfin => Setup {
                label: "Jellyfin",
                image: JELLYFIN,
                version: "12.4",
                port: 8096,
                // No name resolution: some of its online lookups go on although they are switched off.
                options: &["--dns", "127.0.0.1"],
                command: &[],
                text_limit: None,
                driver: drivers::jellyfin,
            },
            Player::Navidrome => Setup {
                label: "Navidrome",
                image: NAVIDROME,
                version: "0.64.2",
                port: 4533,
                // By default its interface gives paths made up from the tags, not the files' own.
                options: &[
                    "-e",
                    "ND_SUBSONIC_DEFAULTREPORTREALPATH=true",
                    "-e",
                    "ND_ENABLEEXTERNALSERVICES=false",
                ],
                command: &[],
                text_limit: Some(1024),
                driver: drivers::navidrome,
            },
            Player::Lms => Setup {
                label: "Lyrion (LMS)",
                image: LYRION,
                version: "9.1.1",
                port: 9000,
                // As docs/clients.md says: it drops to a user that cannot read the mount unless told not to.
                options: &["-e", "PUID=0", "-e", "PGID=0", "-e", "EXTRA_ARGS=--user root"],
                command: &[],
                text_limit: None,
                driver: drivers::lyrion,
            },
            Player::Mpd => Setup {
                label: "MPD",
                image: DEBIAN,
                version: "",
                port: 6600,
                options: &[],
                command: &["sh", "-c", MPD],
                text_limit: None,
                driver: drivers::mpd,
            },
            Player::MountCopy => return None,
        })
    }
}

/// What every check needs.
#[derive(Debug)]
pub struct Job {
    pub sacdfs: PathBuf,
    pub images: PathBuf,
    pub out: PathBuf,
    /// For the mounts and the copy; goes at the end.
    pub work: PathBuf,
    /// The mounts that have started: they are asked when the time for everything is up.
    pub mounted: Mutex<Vec<PathBuf>>,
}

#[derive(Debug)]
pub struct Container {
    name: String,
    /// On this machine.
    pub port: u16,
}

impl Container {
    /// Keeps its log and removes it, so that it takes nothing from the next one.
    pub fn end(self, out: &Path) {
        // Its two streams, in whatever order.
        let log = must("sh", &["-c", "podman logs \"$0\" 2>&1", &self.name], MINUTE).unwrap_or_else(|e| e);
        let _ = std::fs::write(out.join(format!("{}.container.log", self.name)), log);
        let _ = must("podman", &["rm", "-f", &self.name], MINUTE);
    }
}

pub fn start_container(
    name: &str,
    port: u16,
    options: &[&str],
    image: &str,
    command: &[&str],
) -> Result<Container, String> {
    let name = format!("player-check-{name}-{}", std::process::id());
    remove_container_later(&name);
    let publish = format!("127.0.0.1::{port}");
    let mut args = vec!["run", "-d", "--name", &name, "-p", &publish, "--security-opt", "label=disable"];
    args.extend(options);
    args.push(image);
    args.extend(command);
    must("podman", &args, 5 * MINUTE)?;
    let answer = must("podman", &["port", &name, &port.to_string()], MINUTE)?;
    let port = answer.lines().next().and_then(|l| l.rsplit(':').next()).and_then(|p| p.trim().parse().ok());
    let port = port.ok_or_else(|| format!("no port in {answer:?}"))?;
    Ok(Container { name, port })
}

/// A red check stops a release, so one failed download is no answer.
fn get_image(image: &str) -> Result<(), Fail> {
    let mut why = String::new();
    for attempt in 1..=3 {
        match must("podman", &["pull", "-q", image], 5 * MINUTE) {
            Ok(_) => return Ok(()),
            Err(e) => why = e,
        }
        println!("download {attempt} of 3 failed: {why}");
        std::thread::sleep(Duration::from_secs(20 * attempt));
    }
    Err(Fail::NotChecked(format!("its image could not be downloaded: {why}")))
}

/// One player reads the mount; its record.
fn check_player(
    job: &Job,
    player: Player,
    s: &Setup,
    share: &(PathBuf, tags::Files),
    limit: Duration,
) -> Result<Record, Fail> {
    let (mnt, want) = share;
    get_image(s.image)?;
    // The player before may have been the last thing it answered: no need to wait for this one's time limit.
    if !mount::answers(mnt) {
        return Err(Fail::Sacdfs("the mount no longer answers".into()));
    }
    let end = Deadline::after(limit);
    let blame = |why: String| mount::blame(mnt, why);
    // A slave mount, as in the hand runs of the client tests.
    let volume = format!("{}:/music:ro,rslave", mnt.display());
    let mut options = vec!["-v", volume.as_str()];
    options.extend(s.options);
    let settings;
    if player == Player::Lms {
        // It scans nothing until its music folder is set, which its interface for programs cannot do.
        let dir = job.work.join("lms");
        let write = std::fs::create_dir_all(dir.join("prefs")).and_then(|()| {
            std::fs::write(dir.join("prefs/server.prefs"), "---\nmediadirs:\n  - /music\nwizardDone: 1\n")
        });
        write.map_err(|e| Fail::NotChecked(e.to_string()))?;
        settings = format!("{}:/config", dir.display());
        options.extend(["-v", &settings]);
    }
    let c = start_container(player.name(), s.port, &options, s.image, s.command).map_err(blame)?;
    let shown = (s.driver)(c.port, end);
    let version = if s.version.is_empty() {
        // Not worth a failure: the page then shows "-".
        let text = must("podman", &["exec", &c.name, "mpd", "--version"], MINUTE).unwrap_or_default();
        text.split_whitespace()
            .find(|w| w.starts_with(|c: char| c.is_ascii_digit()))
            .unwrap_or_default()
            .to_owned()
    } else {
        s.version.to_owned()
    };
    c.end(&job.out);
    let shown = shown.map_err(blame)?;
    // The player may have lived on what the kernel had cached, while sacdfs no longer answers.
    if !mount::answers(mnt) {
        return Err(Fail::Sacdfs("the mount no longer answers".into()));
    }
    let shown_text = serde_json::to_string_pretty(&shown).unwrap_or_default();
    let _ = std::fs::write(job.out.join(format!("{}.shown.json", player.name())), shown_text);
    Ok(Record { version, image: s.image.into(), ..judge(want, &shown, s.text_limit) })
}

fn print_record(player: &str, r: &Record) {
    println!("{player} {}: {}; tracks {} of {}", r.version, r.result, r.tracks_shown, r.tracks_expected);
    for n in &r.notes {
        println!("  note: {n}");
    }
    for (what, list) in [("missing", &r.missing), ("extra", &r.extra), ("merged album", &r.merged_albums)] {
        for f in list.iter().take(10) {
            println!("  {what}: {f}");
        }
    }
    for (field, files) in &r.differing {
        println!(
            "  wrong {field} in {} files, such as {}",
            files.len(),
            files.iter().take(5).cloned().collect::<Vec<_>>().join(", ")
        );
    }
}

/// The exit code for all results. *Why none is a failure:* nothing checked is no pass.
fn verdict(results: &[Result<(), Fail>]) -> i32 {
    if results.iter().any(|r| matches!(r, Err(Fail::Sacdfs(_)))) {
        println!("RESULT: sacdfs shows something wrong, or a player shows it wrong: see the lines above");
        1
    } else if results.is_empty() || results.iter().any(Result::is_err) {
        println!("RESULT: not checked. That says nothing about sacdfs, and it is no pass");
        3
    } else {
        println!("RESULT: passed");
        0
    }
}

type Outcome = Result<(), Fail>;

/// Checks one player after the other and sends each result at once.
fn check_all(a: &CheckArgs, players: &[Player], job: &Job, done: &mpsc::Sender<Outcome>) {
    let limit = Duration::from_secs(a.limit);
    // One mount for all players; made when the first one needs it.
    let mut share = None;
    for &p in players {
        println!("== {}", p.name());
        let result = if let Some(s) = p.setup() {
            let share = share.get_or_insert_with(|| {
                let mnt = job.work.join("mnt");
                std::fs::create_dir(&mnt).map_err(|e| Fail::NotChecked(e.to_string()))?;
                mount::start(job, &["--format", "dsf"], &mnt, "sacdfs.log")?;
                let want = mount::tags(&mnt)?;
                Ok((mnt, want))
            });
            let r = match share {
                Ok(share) => check_player(job, p, &s, share, limit),
                Err(Fail::Sacdfs(e)) => Err(Fail::Sacdfs(e.clone())),
                Err(Fail::NotChecked(e)) => Err(Fail::NotChecked(e.clone())),
            };
            record(&job.out, p, &s, &a.release, r)
        } else {
            get_image(JELLYFIN).and_then(|()| copy::check(job, JELLYFIN, Deadline::after(limit), a.spoil))
        };
        if done.send(result).is_err() {
            return; // out of time
        }
    }
}

/// Collects a result for each of `players` until `end`. Who has none by then is not checked, unless a mount no longer answers:
/// then that is why it took so long.
fn collect(
    players: &[Player],
    results: &mpsc::Receiver<Outcome>,
    end: Instant,
    answers: impl Fn() -> bool,
    keep: impl Fn(Player, Fail) -> Outcome,
) -> Vec<Outcome> {
    let mut out = Vec::new();
    let mut late = None;
    for &p in players {
        let next = match late {
            Some(why) => Err((why, false)),
            None => {
                results.recv_timeout(end.saturating_duration_since(Instant::now())).map_err(|e| match e {
                    mpsc::RecvTimeoutError::Timeout => ("out of time", !answers()),
                    mpsc::RecvTimeoutError::Disconnected => ("the check itself broke down", false),
                })
            }
        };
        let result = next.unwrap_or_else(|(why, hangs)| {
            late = Some(why);
            let hanging = || Fail::Sacdfs(format!("the mount no longer answers ({why})"));
            keep(p, if hangs { hanging() } else { Fail::NotChecked(why.into()) })
        });
        match &result {
            Ok(()) => println!("PASSED {}", p.name()),
            Err(Fail::Sacdfs(e)) => println!("FAIL {}: {e}", p.name()),
            Err(Fail::NotChecked(e)) => println!("NOT CHECKED {}: {e}", p.name()),
        }
        out.push(result);
    }
    out
}

/// Writes the result file; a player that shows something else than the files say is a failure.
fn record(out: &Path, p: Player, s: &Setup, release: &str, r: Result<Record, Fail>) -> Result<(), Fail> {
    if let Ok(rec) = &r {
        print_record(s.label, rec);
    }
    let (mut rec, result) = match r {
        Ok(rec) if rec.result == "pass" => (rec, Ok(())),
        Ok(rec) => (rec, Err(Fail::Sacdfs("the player shows something else than the files say".into()))),
        Err(f) => {
            let (what, Fail::Sacdfs(why) | Fail::NotChecked(why)) =
                (if matches!(f, Fail::Sacdfs(_)) { "fail" } else { "not run" }, &f);
            (Record { result: what.into(), notes: vec![why.clone()], ..Record::default() }, Err(f))
        }
    };
    rec.player = s.label.into();
    rec.release = release.into();
    let text = serde_json::to_string_pretty(&rec).map_err(|e| Fail::NotChecked(e.to_string()))?;
    std::fs::write(out.join(format!("{}.result.json", p.name())), text)
        .map_err(|e| Fail::NotChecked(e.to_string()))?;
    result
}

fn check(a: &CheckArgs) -> Result<i32, String> {
    let begin = Instant::now();
    let full = |p: &Path| p.canonicalize().map_err(|e| format!("{}: {e}", p.display()));
    std::fs::create_dir_all(&a.out).map_err(|e| format!("{}: {e}", a.out.display()))?;
    let work = std::env::temp_dir().join(format!("player-check-{}", std::process::id()));
    let job = Job {
        sacdfs: full(&a.sacdfs)?,
        images: full(&a.images)?,
        out: full(&a.out)?,
        work,
        mounted: Mutex::default(),
    };
    std::fs::create_dir(&job.work).map_err(|e| format!("{}: {e}", job.work.display()))?;
    remove_dir_later(job.work.clone());
    must("podman", &["--version"], MINUTE).map_err(|e| format!("no container engine: {e}"))?;
    let mut signals =
        signal_hook::iterator::Signals::new([signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM])
            .map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        if signals.forever().next().is_some() {
            println!("stopped by a signal");
            clean_up();
            std::process::exit(143);
        }
    });
    let all = Player::value_variants();
    let players = if a.players.is_empty() { all.to_vec() } else { a.players.clone() };
    // In a thread of its own, which is left behind when the time is up or it panics.
    let (send, results) = mpsc::channel();
    let job = Arc::new(job);
    let (args, list, theirs) = (a.clone(), players.clone(), Arc::clone(&job));
    std::thread::spawn(move || check_all(&args, &list, &theirs, &send));
    let answers = || {
        let mounted = job.mounted.lock().unwrap_or_else(PoisonError::into_inner).clone();
        mounted.iter().all(|m| mount::answers(m))
    };
    let keep = |p: Player, why: Fail| match p.setup() {
        Some(s) => record(&job.out, p, &s, &a.release, Err(why)),
        None => Err(why),
    };
    Ok(verdict(&collect(&players, &results, begin + Duration::from_secs(a.all_limit), answers, keep)))
}

fn make_page(results: &Path, release: &str, previous: Option<&Path>) -> Result<String, String> {
    let text = |p: &Path| std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()));
    let mut records = Vec::new();
    for e in std::fs::read_dir(results).map_err(|e| format!("{}: {e}", results.display()))? {
        let p = e.map_err(|e| e.to_string())?.path();
        if p.to_string_lossy().ends_with(".result.json") {
            records.push(serde_json::from_str(&text(&p)?).map_err(|e| format!("{}: {e}", p.display()))?);
        }
    }
    let previous = previous.map(text).transpose()?.unwrap_or_default();
    Ok(page::page(&records, release, &previous))
}

/// The exit code.
pub fn main() -> i32 {
    let done = match Cli::parse().what {
        What::Check(a) => {
            let r = check(&a);
            clean_up();
            r
        }
        What::Page { results, release, previous } => {
            make_page(&results, &release, previous.as_deref()).map(|p| {
                print!("{p}");
                0
            })
        }
        What::Tags { mount } => tags::below(&mount, &[".dsf"])
            .map_err(|e| e.to_string())
            .and_then(|t| serde_json::to_string(&t).map_err(|e| e.to_string()))
            .map(|t| {
                println!("{t}");
                0
            }),
        What::Probe { mount } => mount::probe(&mount).map(|()| 0),
    };
    done.unwrap_or_else(|e| {
        eprintln!("NOT CHECKED: {e}");
        3
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_codes() {
        let bad = || Err(Fail::Sacdfs(String::new()));
        let unknown = || Err(Fail::NotChecked(String::new()));
        assert_eq!(verdict(&[Ok(()), Ok(())]), 0);
        assert_eq!(verdict(&[Ok(()), unknown()]), 3);
        assert_eq!(verdict(&[unknown(), bad(), Ok(())]), 1);
        assert_eq!(verdict(&[]), 3);
    }

    #[test]
    fn when_the_time_is_up_the_rest_is_not_checked() {
        let players = [Player::Jellyfin, Player::Mpd, Player::MountCopy];
        let soon = || Instant::now() + Duration::from_millis(50);
        let keep = |_, why| Err(why);
        let late = || Err(Fail::NotChecked("out of time".into()));
        let (send, results) = mpsc::channel();
        send.send(Ok(())).unwrap();
        assert_eq!(collect(&players, &results, soon(), || true, keep), [Ok(()), late(), late()]);
        // The mount hangs, and that is why.
        send.send(Ok(())).unwrap();
        let r = collect(&players, &results, soon(), || false, keep);
        assert!(matches!(&r[..], [Ok(()), Err(Fail::Sacdfs(_)), Err(Fail::NotChecked(_))]), "{r:?}");
        // The thread is gone.
        drop(send);
        let r = collect(&players, &results, soon(), || false, keep);
        assert!(r.iter().all(|r| matches!(r, Err(Fail::NotChecked(_)))), "{r:?}");
        assert_eq!(r.len(), 3);
    }

    #[test]
    fn a_result_file_for_every_outcome() {
        let dir = tempfile::tempdir().unwrap();
        let s = Player::Mpd.setup().unwrap();
        let file = |r| {
            let end = record(dir.path(), Player::Mpd, &s, "rc1", r);
            let text = std::fs::read_to_string(dir.path().join("mpd.result.json")).unwrap();
            (end, serde_json::from_str::<Record>(&text).unwrap())
        };
        let (end, rec) = file(Ok(Record { result: "pass".into(), ..Record::default() }));
        assert_eq!((end, rec.player.as_str(), rec.release.as_str()), (Ok(()), "MPD", "rc1"));
        assert!(matches!(
            file(Ok(Record { result: "fail".into(), ..Record::default() })).0,
            Err(Fail::Sacdfs(_))
        ));
        let (end, rec) = file(Err(Fail::NotChecked("why".into())));
        assert_eq!((end, rec.result.as_str()), (Err(Fail::NotChecked("why".into())), "not run"));
        assert_eq!(rec.notes, ["why"]);
        let page = make_page(dir.path(), "rc1", None).unwrap();
        assert!(page.contains("| MPD | - | rc1 | not run | why |"));
    }

    #[test]
    fn images_are_pinned() {
        for s in Player::value_variants().iter().filter_map(|p| p.setup()) {
            assert_eq!(s.image.split("@sha256:").nth(1).map(str::len), Some(64), "{}", s.label);
        }
    }

    #[test]
    fn command_line() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }
}
