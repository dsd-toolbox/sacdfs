// SPDX-License-Identifier: GPL-3.0-or-later

//! What the files themselves say: title, artist, album and picture of the ID3v2 tag in a DSF or WAV file. *Why a reader of its
//! own:* sacdfs's code would agree with its own mistakes.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Error, ErrorKind, Read, Result, Seek, SeekFrom};
use std::path::Path;

use serde::{Deserialize, Serialize};

/// The tags of one file, spaces at the ends included. An empty text: the file has none.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tags {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// A picture in the file, or one beside it that players take for the album's.
    pub art: bool,
}

/// By path below the mount.
pub type Files = BTreeMap<String, Tags>;

fn bad(what: &str) -> Error {
    Error::new(ErrorKind::InvalidData, what)
}

fn size(b: &[u8], seven_bits: bool) -> Result<usize> {
    let b: [u8; 4] = b.try_into().map_err(|_| bad("the tag ends in a size"))?;
    let shift = if seven_bits { 7 } else { 8 };
    Ok(b.iter().fold(0, |n, &x| (n << shift) | usize::from(x)))
}

/// The first value of a text frame, which is the one a player shows.
fn text(data: &[u8]) -> String {
    let Some((&encoding, raw)) = data.split_first() else { return String::new() };
    let utf16 = |raw: &[u8], big: bool| {
        let units: Vec<u16> = raw
            .chunks_exact(2)
            .map(|c| if big { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) })
            .collect();
        String::from_utf16_lossy(&units)
    };
    let s = match (encoding, raw) {
        (0, _) => raw.iter().map(|&b| char::from(b)).collect(),
        (1, [0xfe, 0xff, rest @ ..]) => utf16(rest, true),
        (1, [0xff, 0xfe, rest @ ..]) => utf16(rest, false),
        (1, _) => utf16(raw, false),
        (2, _) => utf16(raw, true),
        _ => String::from_utf8_lossy(raw).into_owned(),
    };
    s.split('\0').next().unwrap_or_default().to_owned()
}

/// An ID3v2.3 or v2.4 tag.
pub fn id3(tag: &[u8]) -> Result<Tags> {
    let mut out = Tags::default();
    let head = tag.get(..10).ok_or_else(|| bad("a tag without a header"))?;
    let v4 = match head {
        [b'I', b'D', b'3', 3, _, 0, ..] => false,
        [b'I', b'D', b'3', 4, _, 0, ..] => true,
        _ => return Err(bad("no plain ID3v2.3 or v2.4 tag")),
    };
    let end = 10 + size(&head[6..], true)?;
    let mut rest = tag.get(10..end).ok_or_else(|| bad("the tag is longer than its place"))?;
    let mut seen = [false; 3];
    while rest.len() >= 10 && rest[0] != 0 {
        let n = size(&rest[4..8], v4)?;
        let data = rest.get(10..10 + n).ok_or_else(|| bad("a frame is longer than the tag"))?;
        let field = match &rest[..4] {
            b"TIT2" => Some((0, &mut out.title)),
            b"TPE1" => Some((1, &mut out.artist)),
            b"TALB" => Some((2, &mut out.album)),
            b"APIC" => {
                out.art = true;
                None
            }
            _ => None,
        };
        if let Some((i, field)) = field {
            if !std::mem::replace(&mut seen[i], true) {
                *field = text(data);
            }
        }
        rest = &rest[10 + n..];
    }
    Ok(out)
}

fn read_at(f: &mut File, at: u64, n: u64) -> Result<Vec<u8>> {
    f.seek(SeekFrom::Start(at))?;
    let mut buf = Vec::new();
    f.take(n).read_to_end(&mut buf)?;
    if buf.len() as u64 == n { Ok(buf) } else { Err(ErrorKind::UnexpectedEof.into()) }
}

fn number(b: &[u8]) -> u64 {
    b.iter().rev().fold(0, |n, &x| (n << 8) | u64::from(x))
}

/// The tags of a DSF, WAV or RF64 file; none is no error.
pub fn of_file(path: &Path) -> Result<Tags> {
    let mut f = File::open(path)?;
    let len = f.metadata()?.len();
    let head = read_at(&mut f, 0, 28)?;
    if head.starts_with(b"DSD ") {
        return match number(&head[20..28]) {
            0 => Ok(Tags::default()),
            at if at < len => id3(&read_at(&mut f, at, len - at)?),
            _ => Err(bad("the tag of the DSF file is past its end")),
        };
    }
    if !(head.starts_with(b"RIFF") || head.starts_with(b"RF64")) || &head[8..12] != b"WAVE" {
        return Err(bad("neither DSF nor WAV"));
    }
    let (mut at, mut long) = (12, None);
    while at + 8 <= len {
        let chunk = read_at(&mut f, at, 8)?;
        let mut n = number(&chunk[4..]);
        match &chunk[..4] {
            b"ds64" => long = Some(number(&read_at(&mut f, at + 16, 8)?)),
            b"data" if n == 0xffff_ffff => n = long.ok_or_else(|| bad("RF64 without a ds64 chunk"))?,
            b"id3 " | b"ID3 " => return id3(&read_at(&mut f, at + 8, n)?),
            _ => {}
        }
        at += 8 + n + (n & 1);
    }
    Ok(Tags::default())
}

/// The names of `dir`, sorted.
fn names(dir: &Path) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir)? {
        out.push(e?.file_name().into_string().map_err(|n| bad(&format!("{n:?} is not UTF-8")))?);
    }
    out.sort();
    Ok(out)
}

fn is_cover(name: &str) -> bool {
    let name = name.to_lowercase();
    name.rsplit_once('.').is_some_and(|(stem, ext)| {
        ["cover", "folder", "front", "albumart"].contains(&stem) && ["jpg", "jpeg", "png"].contains(&ext)
    })
}

/// The tags of every file below `root` that ends in one of `ends`.
pub fn below(root: &Path, ends: &[&str]) -> Result<Files> {
    fn walk(dir: &Path, prefix: &str, ends: &[&str], out: &mut Files) -> Result<()> {
        let names = names(dir)?;
        let cover = names.iter().any(|n| is_cover(n));
        for n in &names {
            let path = dir.join(n);
            if path.is_dir() {
                walk(&path, &format!("{prefix}{n}/"), ends, out)?;
            } else if ends.iter().any(|e| n.ends_with(e)) {
                let mut t = of_file(&path).map_err(|e| Error::new(e.kind(), format!("{prefix}{n}: {e}")))?;
                t.art |= cover;
                out.insert(format!("{prefix}{n}"), t);
            }
        }
        Ok(())
    }
    let mut out = Files::new();
    walk(root, "", ends, &mut out)?;
    Ok(out)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    fn seven(n: usize) -> [u8; 4] {
        [n >> 21, n >> 14, n >> 7, n].map(|x| (x & 0x7f) as u8)
    }

    pub fn tag(frames: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut body = Vec::new();
        for (id, data) in frames {
            body.extend_from_slice(*id);
            body.extend_from_slice(&seven(data.len()));
            body.extend_from_slice(&[0, 0]);
            body.extend_from_slice(data);
        }
        [b"ID3\x04\0\0".as_slice(), &seven(body.len()), &body].concat()
    }

    /// A DSF file with nothing but this tag.
    pub fn dsf(tag: &[u8]) -> Vec<u8> {
        let all = 28 + tag.len() as u64;
        [b"DSD ".as_slice(), &28u64.to_le_bytes(), &all.to_le_bytes(), &28u64.to_le_bytes(), tag].concat()
    }

    fn wav(kind: &[u8; 4], chunks: &[(&[u8; 4], u32, &[u8])]) -> Vec<u8> {
        let mut out = [kind.as_slice(), &[0; 4], b"WAVE"].concat();
        for (id, n, data) in chunks {
            out.extend_from_slice(*id);
            out.extend_from_slice(&n.to_le_bytes());
            out.extend_from_slice(data);
        }
        out
    }

    #[test]
    fn every_encoding_and_only_the_first_value() {
        assert_eq!(text(b"\0caf\xe9"), "caf\u{e9}");
        assert_eq!(text(b"\x01\xff\xfee\0\xe9\0"), "e\u{e9}");
        assert_eq!(text(b"\x01\xfe\xff\0e\0\xe9"), "e\u{e9}");
        assert_eq!(text(b"\x02\0e\0\xe9"), "e\u{e9}");
        assert_eq!(text("\u{3}\u{e9} one\0two".as_bytes()), "\u{e9} one");
        assert_eq!(text(b""), "");
    }

    #[test]
    fn a_tag_and_a_broken_one() {
        let t = tag(&[(b"TIT2", b"\x03One"), (b"TIT2", b"\x03Two"), (b"TALB", b"\x03Al"), (b"APIC", b"x")]);
        let want = Tags { title: "One".into(), album: "Al".into(), art: true, ..Tags::default() };
        assert_eq!(id3(&t).unwrap(), want);
        assert!(id3(&t[..t.len() - 1]).is_err());
        assert!(id3(b"nothing at all").is_err());
        // Version 2.3 has plain sizes: 200 is 0 0 1 72 in seven bits, 0 0 0 200 in eight.
        let mut old = tag(&[(b"TIT2", &[b'a'; 200])]);
        old[3] = 3;
        old[14..18].copy_from_slice(&[0, 0, 0, 200]);
        assert_eq!(id3(&old).unwrap().title.len(), 199);
    }

    #[test]
    fn files_of_both_kinds() {
        let dir = tempfile::tempdir().unwrap();
        let t = tag(&[(b"TPE1", b"\x03Me")]);
        let n = t.len() as u32;
        let mut long = 0u64.to_le_bytes().to_vec();
        long.extend_from_slice(&4u64.to_le_bytes());
        for (name, bytes) in [
            ("a.dsf", dsf(&t)),
            ("b.wav", wav(b"RIFF", &[(b"data", 3, b"abc\0"), (b"id3 ", n, &t)])),
            ("c.wav", wav(b"RF64", &[(b"ds64", 16, &long), (b"data", u32::MAX, b"abcd"), (b"id3 ", n, &t)])),
        ] {
            std::fs::write(dir.path().join(name), bytes).unwrap();
        }
        std::fs::create_dir(dir.path().join("d")).unwrap();
        std::fs::write(dir.path().join("d/x.dsf"), dsf(&t)).unwrap();
        std::fs::write(dir.path().join("d/Cover.JPG"), b"").unwrap();
        let got = below(dir.path(), &[".dsf", ".wav"]).unwrap();
        assert_eq!(got.keys().collect::<Vec<_>>(), ["a.dsf", "b.wav", "c.wav", "d/x.dsf"]);
        assert!(got.values().all(|t| t.artist == "Me"));
        assert_eq!(got.values().map(|t| t.art).collect::<Vec<_>>(), [false, false, false, true]);
        std::fs::write(dir.path().join("z.dsf"), b"short").unwrap();
        assert!(below(dir.path(), &[".dsf"]).is_err());
        assert_eq!(below(dir.path(), &[".wav"]).unwrap().len(), 2);
    }
}
