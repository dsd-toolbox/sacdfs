// SPDX-License-Identifier: GPL-3.0-or-later

//! `mount-copy`: does a player show the same library from the mount as from a plain copy of the same files?
//!
//! All files, DSF and WAV, are copied off the mount, and each side goes to a Jellyfin of its own (two servers, because one keeps
//! an embedded cover per album and artist and would show the same one for both). Title, artist, album, album artist, track
//! number, length and the cover's bytes of every file must be equal on both sides, and title, artist and album must be what the
//! file says. The corpus has no covers, so a tags folder gives every disc a picture of its own, all of one length.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use clap::ValueEnum;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::check::{Job, start_container};
use crate::drivers::{below_music, jellyfin_items};
use crate::mount;
use crate::run::{Deadline, Fail, NoEnd, must, run};
use crate::tags::{self, Files};

const SIDE: u32 = 160;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

/// What to change in the copy before Jellyfin sees it. The check must then fail; that shows it can.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Spoil {
    Title,
    Cover,
}

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0, |crc, &b| {
        (0..8).fold(crc ^ u32::from(b), |c, _| if c & 1 == 1 { (c >> 1) ^ 0xedb8_8320 } else { c >> 1 })
    })
}

fn adler32(data: &[u8]) -> u32 {
    let (a, b) = data.iter().fold((1, 0), |(a, b), &x| {
        let a = (a + u32::from(x)) % 65521;
        (a, (b + a) % 65521)
    });
    (b << 16) | a
}

/// PNG number `n`: a colour gradient of its own. Stored without compression, so every one has the same length.
pub fn picture(n: u32) -> Vec<u8> {
    let mut out = PNG.to_vec();
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        let body = [kind.as_slice(), data].concat();
        out.extend_from_slice(&u32::try_from(data.len()).unwrap_or_default().to_be_bytes());
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc32(&body).to_be_bytes());
    };
    let shade = |v: u32| (v % 256) as u8;
    let mut rows = Vec::new();
    for y in 0..SIDE {
        rows.push(0); // no filter
        for x in 0..SIDE {
            rows.extend_from_slice(&[shade(x + n * 53), shade(y + n * 97 + 80), shade(n * 151 + 160)]);
        }
    }
    let mut stored = vec![0x78, 0x01];
    let blocks = rows.chunks(0xffff);
    let last = blocks.len() - 1;
    for (i, block) in blocks.enumerate() {
        let len = u16::try_from(block.len()).unwrap_or_default();
        stored.push(u8::from(i == last));
        stored.extend_from_slice(&len.to_le_bytes());
        stored.extend_from_slice(&(!len).to_le_bytes());
        stored.extend_from_slice(block);
    }
    stored.extend_from_slice(&adler32(&rows).to_be_bytes());
    let side = SIDE.to_be_bytes();
    chunk(b"IHDR", &[&side[..], &side, &[8, 2, 0, 0, 0]].concat());
    chunk(b"IDAT", &stored);
    chunk(b"IEND", b"");
    out
}

fn find(data: &[u8], what: &[u8]) -> Option<usize> {
    data.windows(what.len()).position(|w| w == what)
}

fn short_hash(data: &[u8]) -> String {
    Sha256::digest(data).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// The hash of the picture in each file, `None` without one.
fn covers(copy: &Path, files: &Files) -> Result<BTreeMap<String, Option<String>>, String> {
    let len = picture(0).len();
    let one = |f: &String| {
        let data = std::fs::read(copy.join(f)).map_err(|e| format!("{f}: {e}"))?;
        let hash = find(&data, PNG).and_then(|at| data.get(at..at + len)).map(short_hash);
        Ok((f.clone(), hash))
    };
    files.keys().map(one).collect()
}

/// Changes one title or one cover in the middle of the copy, in place and with the same length; returns the file.
fn spoil(what: Spoil, copy: &Path, files: &Files) -> Result<String, String> {
    let dsf: Vec<_> = files.iter().filter(|(f, _)| f.ends_with(".dsf")).collect();
    for (file, tags) in dsf.iter().skip(dsf.len() / 2).chain(&dsf) {
        let path = copy.join(file);
        let mut data = std::fs::read(&path).map_err(|e| e.to_string())?;
        match what {
            Spoil::Cover => {
                let Some(at) = find(&data, PNG) else { continue };
                let len = picture(0).len();
                let Some(place) = data.get_mut(at..at + len) else { continue };
                let new = if *place == picture(200) { picture(201) } else { picture(200) };
                place.copy_from_slice(&new);
            }
            Spoil::Title => {
                if !tags.title.starts_with(|c: char| c.is_ascii_alphabetic()) {
                    continue;
                }
                let wide: Vec<u8> = tags.title.encode_utf16().flat_map(u16::to_le_bytes).collect();
                let Some(at) = find(&data, tags.title.as_bytes()).or_else(|| find(&data, &wide)) else {
                    continue;
                };
                data[at] = if data[at] == b'X' { b'Y' } else { b'X' };
            }
        }
        std::fs::write(&path, data).map_err(|e| e.to_string())?;
        return Ok((*file).clone());
    }
    Err("nothing to spoil".into())
}

/// What Jellyfin shows of one file; the cover as the hash of its bytes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Seen {
    title: String,
    artist: String,
    album: String,
    album_artist: String,
    track: Value,
    ticks: Value,
    cover: Option<String>,
}

type Side = BTreeMap<String, Seen>;

fn look(port: u16, end: Deadline) -> Result<Side, String> {
    let (web, items) = jellyfin_items(port, end)?;
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let mut out = Side::new();
    for i in &items {
        if end.is_over() {
            return Err("the time was up: the covers were not all read".into());
        }
        let (status, body) = web.call(&format!("/Items/{}/Images/Primary", text(&i["Id"])), None)?;
        let cover = match status {
            200 => Some(short_hash(&body)),
            404 => None,
            other => return Err(format!("a cover: status {other}")),
        };
        let seen = Seen {
            title: text(&i["Name"]),
            artist: text(&i["Artists"][0]),
            album: text(&i["Album"]),
            album_artist: text(&i["AlbumArtist"]),
            track: i["IndexNumber"].clone(),
            ticks: i["RunTimeTicks"].clone(),
            cover,
        };
        out.insert(below_music(&text(&i["Path"])), seen);
    }
    Ok(out)
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
struct Verdict {
    equal: bool,
    files: usize,
    files_with_a_cover: usize,
    different_covers: usize,
    missing_from_mount: Vec<String>,
    missing_from_copy: Vec<String>,
    unequal: Vec<String>,
    /// Shown, but not there.
    extra: Vec<String>,
    not_what_the_file_says: Vec<String>,
    /// Pictures shown for the wrong disc: that would be equal on both sides.
    covers_mixed_up: usize,
}

fn judge(mount: &Side, copy: &Side, want: &Files, covers: &BTreeMap<String, Option<String>>) -> Verdict {
    let missing = |side: &Side| want.keys().filter(|f| !side.contains_key(*f)).cloned().collect::<Vec<_>>();
    let mut v = Verdict {
        files: want.len(),
        files_with_a_cover: covers.values().flatten().count(),
        missing_from_mount: missing(mount),
        missing_from_copy: missing(copy),
        ..Verdict::default()
    };
    let all: BTreeSet<&String> = mount.keys().chain(copy.keys()).collect();
    v.extra = all.iter().filter(|f| !want.contains_key(**f)).map(|f| (*f).clone()).collect();
    v.unequal = all.into_iter().filter(|f| mount.get(*f) != copy.get(*f)).cloned().collect();
    let mut shown_for: BTreeMap<&String, BTreeSet<&Option<String>>> = BTreeMap::new();
    for (file, w) in want {
        let Some(m) = mount.get(file) else { continue };
        let picture = covers.get(file).and_then(Option::as_ref);
        let texts = [(&w.title, &m.title), (&w.artist, &m.artist), (&w.album, &m.album)];
        if texts.iter().any(|(w, m)| !w.trim().is_empty() && w.trim() != m.trim())
            || (picture.is_some() && m.cover.is_none())
        {
            v.not_what_the_file_says.push(file.clone());
        }
        if let Some(p) = picture {
            shown_for.entry(p).or_default().insert(&m.cover);
        }
    }
    v.different_covers = shown_for.len();
    let single: Vec<_> = shown_for.values().filter(|s| s.len() == 1).flatten().collect();
    let distinct: BTreeSet<_> = single.iter().collect();
    v.covers_mixed_up = shown_for.len() - distinct.len();
    v.equal = !want.is_empty()
        && v.files_with_a_cover > 0
        && v.missing_from_mount.is_empty()
        && v.missing_from_copy.is_empty()
        && v.extra.is_empty()
        && v.unequal.is_empty()
        && v.not_what_the_file_says.is_empty()
        && v.covers_mixed_up == 0;
    v
}

/// One tags file and one picture per disc (copies of one disc share theirs); returns the number of discs.
fn make_tags(job: &Job, to: &Path) -> Result<u32, Fail> {
    let write = |name: String, data: &[u8]| {
        std::fs::write(to.join(name), data).map_err(|e| Fail::NotChecked(format!("the tags folder: {e}")))
    };
    let mut images: Vec<PathBuf> = std::fs::read_dir(&job.images)
        .and_then(|d| d.map(|e| e.map(|e| e.path())).collect())
        .map_err(|e| Fail::NotChecked(format!("{}: {e}", job.images.display())))?;
    images.retain(|p| p.extension().is_some_and(|x| x == "iso"));
    images.sort();
    let (mut keys, mut n) = (BTreeSet::new(), 0);
    for image in images {
        let mut c = Command::new(&job.sacdfs);
        match run(c.args(["tags", "key"]).arg(&image), Duration::from_secs(300)) {
            Ok(d) if d.code == Some(0) => {
                let key = d.out.split_whitespace().next().unwrap_or_default().to_owned();
                if keys.insert(key.clone()) {
                    write(format!("cover-{n}.png"), &picture(n))?;
                    write(format!("{key}.toml"), format!("[album]\nart = \"cover-{n}.png\"\n").as_bytes())?;
                    n += 1;
                }
            }
            Ok(_) => {} // an image that is broken on purpose
            Err(NoEnd::TimedOut) => return Err(Fail::Sacdfs(format!("tags key {} hangs", image.display()))),
            Err(NoEnd::NotStarted(e)) => return Err(Fail::NotChecked(e)),
        }
    }
    Ok(n)
}

/// Every file is read twice: a read that fails or hangs, or bytes that change, are sacdfs's own fault.
fn copy_and_compare(mnt: &Path, copy: &Path) -> Result<(), Fail> {
    for program in ["cp", "diff"] {
        let mut c = Command::new(program);
        match run(c.arg("-r").arg(mnt).arg(copy), Duration::from_secs(900)) {
            Ok(d) if d.code == Some(0) => {}
            Ok(d) if d.err.contains("No space left") => return Err(Fail::NotChecked(d.err)),
            Ok(d) => {
                let what: String = format!("{}{}", d.out, d.err).chars().take(600).collect();
                return Err(Fail::Sacdfs(format!("{program} of the mount failed: {what}")));
            }
            Err(NoEnd::TimedOut) => return Err(Fail::Sacdfs(format!("{program} of the mount hangs"))),
            Err(NoEnd::NotStarted(e)) => return Err(Fail::NotChecked(e)),
        }
    }
    Ok(())
}

/// The whole comparison.
pub fn check(job: &Job, image: &str, end: Deadline, change: Option<Spoil>) -> Result<(), Fail> {
    let (mnt, copy, tags) = (job.work.join("copy-mnt"), job.work.join("copy"), job.work.join("tags"));
    let own = |e: std::io::Error| Fail::NotChecked(e.to_string());
    std::fs::create_dir(&mnt).and_then(|()| std::fs::create_dir(&tags)).map_err(own)?;
    let discs = make_tags(job, &tags)?;
    let tags_dir = tags.to_string_lossy();
    let options = ["--format", "dsf,wav", "--tags", &tags_dir];
    mount::start(job, &options, &mnt, "mount-copy.sacdfs.log")?;
    copy_and_compare(&mnt, &copy)?;
    let blame = |why: String| mount::blame(&mnt, why);
    must("chmod", &["-R", "u+w", &copy.to_string_lossy()], Duration::from_secs(60)).map_err(blame)?;
    // The same bytes as on the mount, so what the files say is read from the copy.
    let want = tags::below(&copy, &[".dsf", ".wav"]).map_err(|e| Fail::Sacdfs(format!("the files: {e}")))?;
    let covers = covers(&copy, &want).map_err(blame)?;
    println!("{} files; {discs} discs with a picture of their own", want.len());
    if let Some(what) = change {
        println!(
            "spoiled on purpose: the {what:?} of {} in the copy",
            spoil(what, &copy, &want).map_err(blame)?
        );
    }
    let start = |side: &str, dir: &Path, how: &str| {
        let volume = format!("{}:/music:{how}", dir.display());
        start_container(
            &format!("mount-copy-{side}"),
            8096,
            &["-v", &volume, "--dns", "127.0.0.1"],
            image,
            &[],
        )
    };
    let one = start("mount", &mnt, "ro,rslave").map_err(blame)?;
    let two = start("copy", &copy, "ro").map_err(blame)?;
    let (on_mount, on_copy) = std::thread::scope(|s| {
        let other = s.spawn(|| look(two.port, end));
        (look(one.port, end), other.join().unwrap_or_else(|_| Err("the copy's side broke down".into())))
    });
    one.end(&job.out);
    two.end(&job.out);
    let (on_mount, on_copy) = (on_mount.map_err(blame)?, on_copy.map_err(blame)?);
    // The scan may have lived on what the kernel had cached, while sacdfs no longer answers.
    if !mount::answers(&mnt) {
        return Err(Fail::Sacdfs("the mount no longer answers".into()));
    }
    let v = judge(&on_mount, &on_copy, &want, &covers);
    let text =
        serde_json::to_string_pretty(&serde_json::json!({"verdict": v, "mount": on_mount, "copy": on_copy}));
    let text = text.map_err(|e| Fail::NotChecked(e.to_string()))?;
    std::fs::write(job.out.join("mount-copy.json"), text).map_err(own)?;
    println!(
        "{} files, {} with a cover, {} different covers; {} unequal, {} not what the file says, {} covers mixed up, missing {} \
         and {}",
        v.files,
        v.files_with_a_cover,
        v.different_covers,
        v.unequal.len(),
        v.not_what_the_file_says.len(),
        v.covers_mixed_up,
        v.missing_from_mount.len(),
        v.missing_from_copy.len()
    );
    for (what, files) in [
        ("unequal", &v.unequal),
        ("not what the file says", &v.not_what_the_file_says),
        ("no such file", &v.extra),
    ] {
        for f in files.iter().take(5) {
            println!("  {what}: {f}: mount {:?}, copy {:?}", on_mount.get(f), on_copy.get(f));
        }
    }
    if v.equal { Ok(()) } else { Err(Fail::Sacdfs("the mount and the copy are not shown alike".into())) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tags::Tags;
    use crate::tags::tests::{dsf, tag};

    fn seen(cover: &str) -> Seen {
        Seen {
            title: "T".into(),
            artist: "A".into(),
            album: "Al".into(),
            album_artist: String::new(),
            track: 1.into(),
            ticks: 5.into(),
            cover: Some(cover.into()),
        }
    }

    const FILES: [(&str, &str); 3] = [("d1/a.dsf", "x"), ("d1/b.dsf", "x"), ("d2/a.dsf", "y")];

    fn side() -> Side {
        FILES.iter().map(|(f, c)| ((*f).to_owned(), seen(c))).collect()
    }

    fn verdict(mount: &Side, copy: &Side) -> Verdict {
        let t = Tags { title: "T".into(), artist: "A".into(), album: "Al".into(), art: true };
        let want = FILES.iter().map(|(f, _)| ((*f).to_owned(), t.clone())).collect();
        let covers =
            FILES.iter().map(|(f, c)| ((*f).to_owned(), Some(format!("in the file: {c}")))).collect();
        judge(mount, copy, &want, &covers)
    }

    fn with(file: &str, change: impl FnOnce(&mut Seen)) -> Side {
        let mut s = side();
        change(s.get_mut(file).unwrap());
        s
    }

    #[test]
    fn equal() {
        let v = verdict(&side(), &side());
        assert!(v.equal, "{v:?}");
        assert_eq!((v.files, v.files_with_a_cover, v.different_covers), (3, 3, 2));
        let none = Files::new();
        assert!(!judge(&Side::new(), &Side::new(), &none, &BTreeMap::new()).equal);
    }

    #[test]
    fn every_field_counts() {
        let changes: [fn(&mut Seen); 7] = [
            |s| s.title.push('x'),
            |s| s.artist.push('x'),
            |s| s.album.push('x'),
            |s| s.album_artist.push('x'),
            |s| s.track = 2.into(),
            |s| s.ticks = 6.into(),
            |s| s.cover = None,
        ];
        for (i, c) in changes.into_iter().enumerate() {
            let v = verdict(&side(), &with("d1/b.dsf", c));
            assert!(!v.equal, "{i}");
            assert_eq!(v.unequal, ["d1/b.dsf"], "{i}");
        }
    }

    #[test]
    fn wrong_on_both_sides() {
        let title = with("d1/a.dsf", |s| s.title = "U".into());
        assert_eq!(verdict(&title, &title).not_what_the_file_says, ["d1/a.dsf"]);
        let none = with("d1/a.dsf", |s| s.cover = None);
        assert!(!verdict(&none, &none).equal);
        let other_disc = with("d2/a.dsf", |s| s.cover = Some("x".into()));
        let v = verdict(&other_disc, &other_disc);
        assert_eq!((v.equal, v.covers_mixed_up, v.unequal.len()), (false, 1, 0));
    }

    #[test]
    fn missing_or_extra_on_one_side() {
        let mut less = side();
        less.remove("d2/a.dsf");
        assert_eq!(verdict(&less, &side()).missing_from_mount, ["d2/a.dsf"]);
        assert_eq!(verdict(&side(), &less).missing_from_copy, ["d2/a.dsf"]);
        let mut more = side();
        more.insert("z.dsf".into(), seen("x"));
        assert!(!verdict(&more, &side()).equal);
        let v = verdict(&more, &more);
        assert_eq!((v.equal, v.extra), (false, vec!["z.dsf".to_owned()]));
    }

    #[test]
    fn check_values_of_the_png() {
        assert_eq!((crc32(b"123456789"), adler32(b"Wikipedia")), (0xcbf4_3926, 0x11e6_0398));
        let all: BTreeSet<Vec<u8>> = (0..150).chain([200, 201]).map(picture).collect();
        assert_eq!(all.len(), 152);
        assert_eq!(all.iter().map(Vec::len).collect::<BTreeSet<_>>().len(), 1);
    }

    #[test]
    fn one_file_is_spoiled_and_keeps_its_length() {
        let dir = tempfile::tempdir().unwrap();
        let picture = [b"\0image/png\0\x03\0".as_slice(), &picture(7)].concat();
        let file = dsf(&tag(&[(b"TIT2", b"\x03Song"), (b"APIC", &picture)]));
        for what in [Spoil::Title, Spoil::Cover] {
            for f in ["a.dsf", "b.dsf", "c.dsf"] {
                std::fs::write(dir.path().join(f), &file).unwrap();
            }
            let files = tags::below(dir.path(), &[".dsf"]).unwrap();
            let name = spoil(what, dir.path(), &files).unwrap();
            let now = tags::below(dir.path(), &[".dsf"]).unwrap();
            let changed = std::fs::read(dir.path().join(&name)).unwrap();
            assert_eq!((name.as_str(), changed.len()), ("b.dsf", file.len()));
            assert_ne!(changed, file);
            assert_eq!(now["b.dsf"].title, if what == Spoil::Title { "Xong" } else { "Song" });
            let c = covers(dir.path(), &now).unwrap();
            assert_eq!(c["b.dsf"] == c["a.dsf"], what == Spoil::Title);
        }
    }
}
