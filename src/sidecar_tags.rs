// SPDX-License-Identifier: GPL-3.0-or-later

//! Tag corrections from a metadata sidecar (#895, #899): the foobar2000 "metabase" file
//! `<image name without extension>.xml` next to an image, read as a layer between the disc's own
//! text and the tags directory ([`crate::tags`]). sacdfs only reads it; the mount stays
//! read-only. The plan and the format are in `docs/research/sidecar-formats.md` at v0.12.0.
//!
//! ```xml
//! <root><store id="C7D3E02E..." type="SACD" version="1.2">
//!   <track id="1"><meta name="title" value="Corrected"/><replaygain name="replaygain_track_gain" value="-6.20 dB"/></track>
//!   <albumart id="3"><![CDATA[BASE64]]></albumart>
//! </store></root>
//! ```
//!
//! **Untrusted input.** The file is parsed by the small strict reader here, which knows only the
//! subset above: a file larger than [`MAX_BYTES`], nesting deeper than 4, a `DOCTYPE` or any
//! entity but the five predefined ones and numeric references, more than one `store`, or a
//! limit of [`Limits`] passed makes the whole file ignored (one warning). The mount and the
//! disc's own text work as without the file. *Why not an XML crate:* the subset is tiny, and a
//! reader of this size keeps the fuzz surface small and adds no dependency.
//!
//! A `store` belongs to a disc by its `id`: the uppercase MD5 of the Master TOC sectors 510 to
//! 519 (20 480 bytes of user data), as foobar2000 computes it ([`toc_id`]). One with another id
//! is foreign and ignored.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::SystemTime;

use scarletbook::{MASTER_TOC_LSN, Slot, Toc};

use crate::disc::MASTER_TOC_SECTORS;
use crate::tags::{Fields, Levels, TagsFile};

/// The largest sidecar read.
pub const MAX_BYTES: u64 = 4 << 20;

/// The value of the `art` key that stands for the sidecar's own picture.
pub const ART: &str = ":sidecar";

/// Limits on a sidecar's content (#899).
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Tracks of the store: 255 per area, two areas.
    pub tracks: usize,
    /// `meta` and `replaygain` elements per track.
    pub metas: usize,
    /// Bytes of one value.
    pub value: usize,
    /// Bytes of names and values of one track.
    pub text: usize,
    /// Element nesting.
    pub depth: usize,
    /// Attributes of one element.
    pub attrs: usize,
}

/// The limits in force.
pub const LIMITS: Limits =
    Limits { tracks: 2 * 255, metas: 64, value: 16 << 10, text: 32 << 10, depth: 4, attrs: 8 };

/// A sidecar's store as read: before it is matched to a disc.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Parsed {
    /// The `store`'s `id`, upper case.
    pub id: String,
    /// Per `track id` (0 is the disc), the fields in file order: name, value, and whether it was a
    /// `replaygain` element.
    pub tracks: BTreeMap<u32, Vec<(String, String, bool)>>,
    /// The front cover (`albumart id="3"`), decoded.
    pub front: Option<Vec<u8>>,
}

// ---- MD5 (RFC 1321): the store id is one; no dependency for the 60 lines ----

const MD5_K: [u32; 64] = [
    0xd76a_a478,
    0xe8c7_b756,
    0x2420_70db,
    0xc1bd_ceee,
    0xf57c_0faf,
    0x4787_c62a,
    0xa830_4613,
    0xfd46_9501,
    0x6980_98d8,
    0x8b44_f7af,
    0xffff_5bb1,
    0x895c_d7be,
    0x6b90_1122,
    0xfd98_7193,
    0xa679_438e,
    0x49b4_0821,
    0xf61e_2562,
    0xc040_b340,
    0x265e_5a51,
    0xe9b6_c7aa,
    0xd62f_105d,
    0x0244_1453,
    0xd8a1_e681,
    0xe7d3_fbc8,
    0x21e1_cde6,
    0xc337_07d6,
    0xf4d5_0d87,
    0x455a_14ed,
    0xa9e3_e905,
    0xfcef_a3f8,
    0x676f_02d9,
    0x8d2a_4c8a,
    0xfffa_3942,
    0x8771_f681,
    0x6d9d_6122,
    0xfde5_380c,
    0xa4be_ea44,
    0x4bde_cfa9,
    0xf6bb_4b60,
    0xbebf_bc70,
    0x289b_7ec6,
    0xeaa1_27fa,
    0xd4ef_3085,
    0x0488_1d05,
    0xd9d4_d039,
    0xe6db_99e5,
    0x1fa2_7cf8,
    0xc4ac_5665,
    0xf429_2244,
    0x432a_ff97,
    0xab94_23a7,
    0xfc93_a039,
    0x655b_59c3,
    0x8f0c_cc92,
    0xffef_f47d,
    0x8584_5dd1,
    0x6fa8_7e4f,
    0xfe2c_e6e0,
    0xa301_4314,
    0x4e08_11a1,
    0xf753_7e82,
    0xbd3a_f235,
    0x2ad7_d2bb,
    0xeb86_d391,
];

const MD5_S: [u32; 16] = [7, 12, 17, 22, 5, 9, 14, 20, 4, 11, 16, 23, 6, 10, 15, 21];

/// The MD5 digest of `data`.
pub fn md5(data: &[u8]) -> [u8; 16] {
    let mut state: [u32; 4] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&(data.len() as u64).wrapping_mul(8).to_le_bytes());
    for block in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for (w, b) in m.iter_mut().zip(block.chunks_exact(4)) {
            *w = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        }
        let [mut a, mut b, mut c, mut d] = state;
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let tmp = d;
            d = c;
            c = b;
            let sum = a.wrapping_add(f).wrapping_add(MD5_K[i]).wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(MD5_S[(i / 16) * 4 + i % 4]));
            a = tmp;
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
    }
    let mut out = [0u8; 16];
    for (o, s) in out.chunks_exact_mut(4).zip(state) {
        o.copy_from_slice(&s.to_le_bytes());
    }
    out
}

/// `md5` as 32 upper-case hex digits.
pub fn md5_hex(data: &[u8]) -> String {
    use std::fmt::Write;
    md5(data).iter().fold(String::with_capacity(32), |mut s, b| {
        let _ = write!(s, "{b:02X}");
        s
    })
}

/// The store id of the image at `image`: [`md5_hex`] of the ten sectors of its master TOC, 510 to
/// 519, the same for every sector format. Of an image whose first copy has lost its signature it
/// is that of the next copy that has one (#975): the copies are equal on a disc, so the sidecar
/// written for the undamaged disc still belongs to it.
pub fn toc_id(image: &Path) -> io::Result<String> {
    Ok(copy_ids(image, false)?.swap_remove(0))
}

/// The store ids of every master TOC copy of `image` that has the signature, the first one's first.
/// A copy that has the signature but is damaged elsewhere has another id than the disc's, so a
/// sidecar belongs to the image if it names any of them ([`load`]). The first copy alone is read
/// when the others are not asked for: `all` false.
fn copy_ids(image: &Path, all: bool) -> io::Result<Vec<String>> {
    let file = crate::disc::open_image(image)?;
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "no SACD master TOC");
    let len = file.metadata()?.len();
    let (f, first) = crate::disc::find_master_toc(&file, len)?.ok_or_else(bad)?;
    let mut ids = Vec::new();
    let mut lsn = first;
    while lsn < MASTER_TOC_LSN + 3 * MASTER_TOC_SECTORS {
        let at = |sector: u64| sector * f.stored_size() + f.data_offset();
        let mut sig = [0u8; 8];
        let has_signature = lsn == first
            || (at(u64::from(lsn)) + 8 <= len
                && crate::platform::read_exact_at(&file, &mut sig, at(u64::from(lsn))).is_ok()
                && &sig == b"SACDMTOC");
        if has_signature {
            let mut data = vec![0u8; MASTER_TOC_SECTORS as usize * 2048];
            let read = data.chunks_exact_mut(2048).enumerate().try_for_each(|(i, chunk)| {
                crate::platform::read_exact_at(&file, chunk, at(u64::from(lsn) + i as u64))
            });
            match read {
                Ok(()) => ids.push(md5_hex(&data)),
                // A later copy that cannot be read to its end is skipped: the sidecar may match another copy.
                Err(_) if lsn != first => {
                    lsn += MASTER_TOC_SECTORS;
                    continue;
                }
                Err(e) => return Err(e),
            }
            if !all {
                break;
            }
        }
        lsn += MASTER_TOC_SECTORS;
    }
    Ok(ids)
}

// ---- base64 ----

/// Decodes standard base64, ignoring white space; `None` for anything else (padding must be right).
pub fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut acc, mut bits, mut pad) = (0u32, 0u32, 0usize);
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => {
                pad += 1;
                continue;
            }
            b' ' | b'\t' | b'\r' | b'\n' => continue,
            _ => return None,
        };
        if pad > 0 {
            return None;
        }
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    (pad <= 2 && acc == 0).then_some(out)
}

// ---- the reader ----

/// What the lexer found.
enum Tok {
    Start { name: String, attrs: Vec<(String, String)>, empty: bool },
    End(String),
    Text(String),
    Cdata(String),
}

struct Lexer<'a> {
    s: &'a str,
    at: usize,
    limits: Limits,
}

impl<'a> Lexer<'a> {
    fn rest(&self) -> &'a str {
        &self.s[self.at..]
    }

    fn eat(&mut self, p: &str) -> bool {
        let ok = self.rest().starts_with(p);
        if ok {
            self.at += p.len();
        }
        ok
    }

    fn skip_ws(&mut self) {
        let r = self.rest();
        self.at += r.len() - r.trim_start_matches([' ', '\t', '\r', '\n']).len();
    }

    fn name(&mut self) -> Result<String, String> {
        let r = self.rest();
        let n = r
            .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':' | '.')))
            .unwrap_or(r.len());
        if n == 0 || n > 256 {
            return Err("a bad name".to_owned());
        }
        self.at += n;
        Ok(r[..n].to_owned())
    }

    /// Text up to `end`, with entities resolved.
    fn until(&mut self, end: char) -> Result<String, String> {
        let r = self.rest();
        let n = r.find(end).ok_or("unterminated")?;
        self.at += n;
        decode(&r[..n])
    }

    fn next(&mut self) -> Result<Option<Tok>, String> {
        loop {
            if self.at >= self.s.len() {
                return Ok(None);
            }
            if !self.rest().starts_with('<') {
                let r = self.rest();
                let n = r.find('<').unwrap_or(r.len());
                self.at += n;
                return Ok(Some(Tok::Text(decode(&r[..n])?)));
            }
            if self.eat("<?") {
                let n = self.rest().find("?>").ok_or("unterminated declaration")?;
                self.at += n + 2;
                continue;
            }
            if self.eat("<!--") {
                let n = self.rest().find("-->").ok_or("unterminated comment")?;
                self.at += n + 3;
                continue;
            }
            if self.eat("<![CDATA[") {
                let n = self.rest().find("]]>").ok_or("unterminated CDATA")?;
                let t = self.rest()[..n].to_owned();
                self.at += n + 3;
                return Ok(Some(Tok::Cdata(t)));
            }
            if self.rest().starts_with("<!") {
                return Err("a DOCTYPE or declaration".to_owned());
            }
            if self.eat("</") {
                let name = self.name()?;
                self.skip_ws();
                if !self.eat(">") {
                    return Err("a bad end tag".to_owned());
                }
                return Ok(Some(Tok::End(name)));
            }
            self.eat("<");
            let name = self.name()?;
            let mut attrs = Vec::new();
            loop {
                self.skip_ws();
                if self.eat("/>") {
                    return Ok(Some(Tok::Start { name, attrs, empty: true }));
                }
                if self.eat(">") {
                    return Ok(Some(Tok::Start { name, attrs, empty: false }));
                }
                if attrs.len() == self.limits.attrs {
                    return Err("too many attributes".to_owned());
                }
                let key = self.name()?;
                self.skip_ws();
                if !self.eat("=") {
                    return Err("an attribute without a value".to_owned());
                }
                self.skip_ws();
                let q = if self.eat("\"") {
                    '"'
                } else if self.eat("'") {
                    '\''
                } else {
                    return Err("an unquoted attribute".to_owned());
                };
                let v = self.until(q)?;
                self.at += 1;
                if v.len() > self.limits.value {
                    return Err("a value over the limit".to_owned());
                }
                attrs.push((key, v));
            }
        }
    }
}

/// Resolves the five predefined entities and numeric references; anything else is an error.
fn decode(s: &str) -> Result<String, String> {
    if !s.contains('&') {
        return Ok(s.to_owned());
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        let end = rest.find(';').filter(|&e| e <= 10).ok_or("a bad entity")?;
        let ent = &rest[..end];
        let c = match ent {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let n = if let Some(h) = ent.strip_prefix("#x") {
                    u32::from_str_radix(h, 16)
                } else if let Some(d) = ent.strip_prefix('#') {
                    d.parse::<u32>()
                } else {
                    return Err("an entity that is not predefined".to_owned());
                };
                n.ok().and_then(char::from_u32).ok_or("a bad character reference")?
            }
        };
        out.push(c);
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// Whether `bytes` look like a foobar2000 store, for hiding the file from listings: a
/// `<store` element of `type="SACD"` in the first few KiB. Cheap and no proof; the id decides
/// whether it is applied.
pub fn sniff(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(4096)];
    let has = |p: &[u8]| head.windows(p.len()).any(|w| w == p);
    has(b"<store") && (has(b"type=\"SACD\"") || has(b"type='SACD'"))
}

/// Reads a sidecar's text. The result is the first `store`'s content; any other shape is an error.
pub fn parse(bytes: &[u8]) -> Result<Parsed, String> {
    parse_with(bytes, LIMITS)
}

/// [`parse`] under `limits`.
#[allow(clippy::too_many_lines, reason = "one pass over the events")]
pub fn parse_with(bytes: &[u8], limits: Limits) -> Result<Parsed, String> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err("too large".to_owned());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "not UTF-8".to_owned())?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lx = Lexer { s: text, at: 0, limits };
    let mut path: Vec<String> = Vec::new();
    let mut out = Parsed::default();
    let mut stores = 0;
    let mut track: Option<u32> = None;
    let (mut metas, mut chars) = (0usize, 0usize);
    let mut art: Option<(u32, String)> = None;
    let mut roots = 0;
    while let Some(tok) = lx.next()? {
        match tok {
            Tok::Start { name, attrs, empty } => {
                if path.len() == limits.depth {
                    return Err("nested too deep".to_owned());
                }
                let attr = |k: &str| attrs.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
                let parent = path.last().map(String::as_str);
                match (parent, name.as_str()) {
                    (None, n) => {
                        roots += 1;
                        if roots > 1 || n != "root" {
                            return Err("not a metabase file".to_owned());
                        }
                    }
                    (Some("root"), "store") => {
                        stores += 1;
                        if stores > 1 {
                            return Err("more than one store".to_owned());
                        }
                        if attr("type").is_some_and(|t| t != "SACD") {
                            return Err("a store that is not for an SACD".to_owned());
                        }
                        if attr("version").is_some_and(|v| !matches!(v, "1.0" | "1.1" | "1.2")) {
                            return Err("an unknown store version".to_owned());
                        }
                        let id = attr("id").ok_or("a store without an id")?;
                        if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
                            return Err("a bad store id".to_owned());
                        }
                        out.id = id.to_ascii_uppercase();
                    }
                    (Some("store"), "track") => {
                        let id: u32 =
                            attr("id").and_then(|v| v.parse().ok()).ok_or("a track without an id")?;
                        if id as usize > limits.tracks {
                            return Err("a track id beyond the limit".to_owned());
                        }
                        if out.tracks.len() > limits.tracks && !out.tracks.contains_key(&id) {
                            return Err("too many tracks".to_owned());
                        }
                        // A track id given twice adds to the same list, and to its limits.
                        let list = out.tracks.entry(id).or_default();
                        track = Some(id);
                        metas = list.len();
                        chars = list.iter().map(|(n, v, _)| n.len() + v.len()).sum();
                    }
                    (Some("track"), n @ ("meta" | "replaygain")) => {
                        let name = attr("name").ok_or("a field without a name")?;
                        let value = attr("value").unwrap_or("");
                        metas += 1;
                        chars += name.len() + value.len();
                        if metas > limits.metas || chars > limits.text {
                            return Err("a track over the limit".to_owned());
                        }
                        if let Some(id) = track {
                            out.tracks.entry(id).or_default().push((
                                name.to_owned(),
                                value.to_owned(),
                                n == "replaygain",
                            ));
                        }
                    }
                    (Some("store"), "albumart") => {
                        let id: u32 = attr("id").and_then(|v| v.parse().ok()).unwrap_or(u32::MAX);
                        art = Some((id, String::new()));
                    }
                    _ => {}
                }
                if empty {
                    if name == "albumart" {
                        art = None;
                    }
                } else {
                    path.push(name);
                }
            }
            Tok::End(name) => {
                if path.pop().as_deref() != Some(name.as_str()) {
                    return Err("an end tag that does not match".to_owned());
                }
                match name.as_str() {
                    "track" => track = None,
                    "albumart" => {
                        if let Some((id, b64)) = art.take() {
                            if id == 3 && out.front.is_none() && !b64.is_empty() {
                                // A picture that is not base64 or is too large is left out whole.
                                out.front = base64(&b64).filter(|p| p.len() <= crate::tags::MAX_ART_BYTES);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Tok::Text(t) => {
                if let Some((_, b64)) = art.as_mut() {
                    b64.push_str(&t);
                } else if !t.trim_matches([' ', '\t', '\r', '\n']).is_empty() {
                    return Err("text where none belongs".to_owned());
                }
            }
            Tok::Cdata(t) => match art.as_mut() {
                Some((_, b64)) => b64.push_str(&t),
                None => return Err("text where none belongs".to_owned()),
            },
        }
    }
    if !path.is_empty() {
        return Err("an element not closed".to_owned());
    }
    if stores == 0 {
        return Err("no store".to_owned());
    }
    Ok(out)
}

// ---- mapping to the tag layer ----

/// The frame of the original release date.
const ORIGINAL_DATE: &str = "TDOR";

/// The key of the tag layer for a foobar2000 field name.
fn key_for(name: &str, replaygain: bool) -> String {
    let lower = name.to_lowercase();
    if replaygain || lower.starts_with("replaygain_") {
        return format!("TXXX:{lower}");
    }
    match lower.as_str() {
        "title" | "artist" | "album" | "composer" | "genre" | "date" | "publisher" | "copyright" | "isrc" => {
            lower
        }
        "year" => "date".to_owned(),
        "album artist" | "albumartist" | "album_artist" => "album_artist".to_owned(),
        "tracknumber" | "track" | "track number" => "track".to_owned(),
        "discnumber" | "disc" | "disc number" => "disc".to_owned(),
        "comment" => "COMM".to_owned(),
        "originaldate" | "original release date" | "originalyear" => ORIGINAL_DATE.to_owned(),
        "bpm" => "TBPM".to_owned(),
        "initialkey" => "TKEY".to_owned(),
        // The descriptions MusicBrainz Picard writes, which other tag editors follow.
        "acoustid_id" => "TXXX:Acoustid Id".to_owned(),
        "acoustid_fingerprint" => "TXXX:Acoustid Fingerprint".to_owned(),
        "musicbrainz_albumid" => "TXXX:MusicBrainz Album Id".to_owned(),
        "musicbrainz_artistid" => "TXXX:MusicBrainz Artist Id".to_owned(),
        "musicbrainz_albumartistid" => "TXXX:MusicBrainz Album Artist Id".to_owned(),
        "musicbrainz_releasegroupid" => "TXXX:MusicBrainz Release Group Id".to_owned(),
        "musicbrainz_trackid" => "UFID:http://musicbrainz.org".to_owned(),
        _ => format!("TXXX:{name}"),
    }
}

/// One track's fields as the tag layer's keys.
fn fields_of(list: &[(String, String, bool)]) -> Fields {
    let mut out = Fields::new();
    let (mut tracks, mut discs) = (None, None);
    for (name, value, rg) in list {
        if name.is_empty()
            || name.chars().any(char::is_control)
            || value.chars().any(|c| c.is_control() && c != '\n' && c != '\r')
        {
            continue;
        }
        let lower = name.to_lowercase();
        match lower.as_str() {
            "totaltracks" | "tracktotal" => tracks = Some(value.trim().to_owned()),
            "totaldiscs" | "disctotal" => discs = Some(value.trim().to_owned()),
            _ => {
                let key = key_for(name, *rg);
                if crate::tags::Key::of(&key).is_none() {
                    continue;
                }
                // These frames hold one value, so two are never joined: of the original date the
                // fuller one counts (a date before a year), of the others the first.
                if matches!(key.as_str(), ORIGINAL_DATE | "TBPM" | "TKEY") {
                    let value = value.trim();
                    let old = out.entry(key.clone()).or_default();
                    if old.is_empty() || (key == ORIGINAL_DATE && value.len() > old.len()) {
                        value.clone_into(old);
                    }
                    continue;
                }
                // A name given twice: its values together, as a tagger shows several values.
                match out.get_mut(&key) {
                    Some(old) if !value.is_empty() && !old.is_empty() => {
                        old.push_str("; ");
                        old.push_str(value);
                    }
                    _ => {
                        out.insert(key, value.clone());
                    }
                }
            }
        }
    }
    for (key, total) in [("track", tracks), ("disc", discs)] {
        if let (Some(t), Some(n)) = (total.filter(|t| !t.is_empty()), out.get_mut(key)) {
            if !n.is_empty() && !n.contains('/') {
                n.push('/');
                n.push_str(&t);
            }
        }
    }
    out
}

/// A sidecar matched to a disc: its fields as a tags file, and its picture.
#[derive(Debug, Clone)]
pub struct Sidecar {
    /// The tags: levels as of a tags file.
    pub file: TagsFile,
    /// The front cover: its MIME type and bytes.
    pub art: Option<crate::tags::Picture>,
}

/// The sidecar `p` as the tag layer of the disc with `toc`: `track id` counts from 1 across the
/// areas in disc order, 0 is the disc. An id beyond the disc is left out; its number is returned.
pub fn apply(p: &Parsed, toc: &Toc) -> (Sidecar, Vec<u32>) {
    let mut file = TagsFile::default();
    let mut unused = Vec::new();
    let mut next = 1u32;
    let mut slots: Vec<(u32, Slot, u8)> = Vec::new();
    for area in &toc.areas {
        for t in &area.tracks {
            slots.push((next, area.slot, t.number));
            next += 1;
        }
    }
    for (&id, list) in &p.tracks {
        let mut fields = fields_of(list);
        // The disc (id 0) comes first. A track's bare year does not hide the disc's full date.
        if let (Some(disc), Some(own)) = (file.album.get(ORIGINAL_DATE), fields.get(ORIGINAL_DATE)) {
            if !own.is_empty() && disc.starts_with(own.as_str()) {
                fields.remove(ORIGINAL_DATE);
            }
        }
        if fields.is_empty() {
            continue;
        }
        if id == 0 {
            file.album = fields;
            continue;
        }
        let Some(&(_, slot, number)) = slots.iter().find(|(i, _, _)| *i == id) else {
            unused.push(id);
            continue;
        };
        let levels: &mut Levels =
            if slot == Slot::Multichannel { &mut file.multichannel } else { &mut file.stereo };
        levels.track.insert(number.to_string(), fields);
    }
    let art = p.front.as_ref().and_then(|b| {
        let mime = crate::tags::picture_mime(b)?;
        file.album.entry(crate::tags::ART.to_owned()).or_insert_with(|| ART.to_owned());
        Some((mime, Arc::new(b.clone())))
    });
    (Sidecar { file, art }, unused)
}

// ---- where the files are ----

/// The sidecar of `image`: its name with the extension replaced by `xml`, in the same folder.
pub fn path_for(image: &Path) -> PathBuf {
    image.with_extension("xml")
}

/// What the sidecar of `image` is like now: modification time and size; `None` if there is
/// none (a link is none). One `stat`.
pub fn state(image: &Path) -> crate::tags::FileState {
    let meta = fs::symlink_metadata(path_for(image)).ok().filter(fs::Metadata::is_file)?;
    SEEN.store(true, std::sync::atomic::Ordering::Relaxed);
    Some((meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), meta.len()))
}

/// Whether the file `path` is the metadata sidecar of one of `images` and looks like a store: it
/// is then not shown beside them.
pub fn hides(path: &Path, images: &[PathBuf]) -> bool {
    use std::io::Read;
    if !images.iter().any(|i| path_for(i) == path) {
        return false;
    }
    let Ok(f) = fs::symlink_metadata(path).and_then(|m| {
        if m.is_file() { fs::File::open(path) } else { Err(io::ErrorKind::InvalidInput.into()) }
    }) else {
        return false;
    };
    let mut head = Vec::new();
    f.take(4096).read_to_end(&mut head).is_ok() && sniff(&head)
}

/// The images of the discs opened, by disc key (the tag layer is looked up by TOC).
static IMAGES: RwLock<Option<HashMap<String, PathBuf>>> = RwLock::new(None);

/// Set once a sidecar file has been seen next to an image: the files' attributes then follow it.
static SEEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether a file that may be a sidecar has been seen next to an opened image.
pub fn seen() -> bool {
    SEEN.load(std::sync::atomic::Ordering::Relaxed)
}

/// Whether sidecars are read at all; on, but for a test.
static ENABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Switches the reading of sidecars on or off (on from the start).
pub fn set_enabled(on: bool) {
    ENABLED.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether sidecars are read.
pub fn enabled() -> bool {
    ENABLED.load(std::sync::atomic::Ordering::Relaxed)
}

/// Notes that the disc with `key` is the image `image`, so that its sidecar is found.
pub fn register(key: &str, image: &Path) {
    let mut m = IMAGES.write().unwrap_or_else(|p| p.into_inner());
    let m = m.get_or_insert_with(HashMap::new);
    if !m.get(key).is_some_and(|p| p == image) {
        m.insert(key.to_owned(), image.to_owned());
    }
}

/// Forgets that the disc with `key` is the image `image`, which is gone (#1127); a copy of the disc
/// noted since stays.
pub(crate) fn unregister(key: &str, image: &Path) {
    let mut m = IMAGES.write().unwrap_or_else(|p| p.into_inner());
    if let Some(m) = m.as_mut().filter(|m| m.get(key).is_some_and(|p| p == image)) {
        m.remove(key);
    }
}

/// The image the disc with `key` was opened from.
pub fn image_of(key: &str) -> Option<PathBuf> {
    IMAGES.read().unwrap_or_else(|p| p.into_inner()).as_ref()?.get(key).cloned()
}

/// Reads the sidecar of `image`, the disc of `toc`: `Ok(None)` if there is none; an error says
/// why the file is not applied (for one warning).
pub fn load(image: &Path, toc: &Toc) -> Result<Option<(Sidecar, SystemTime, u64)>, String> {
    let path = path_for(image);
    let (bytes, meta) = match crate::safe_file::read_regular(&path, MAX_BYTES) {
        Ok(r) => r,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let stamp = (meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), meta.len());
    let parsed = match parse(&bytes) {
        Ok(p) => p,
        // Not a foobar2000 file at all (another tool's `<name>.xml`): nothing to say.
        Err(e) if !sniff(&bytes) => {
            log::debug!("sidecar: {}: {e}; not a metabase file", crate::safe_file::shown(&path));
            return Ok(None);
        }
        Err(e) => return Err(e),
    };
    // The first copy's id decides, as ever: a good image reads no other copy. An image whose first copy
    // has the signature but is damaged elsewhere (#975) still has the disc's id in a later copy.
    let want = toc_id(image).map_err(|e| format!("the image's master TOC: {e}"))?;
    if parsed.id != want {
        let any = copy_ids(image, true).map_err(|e| format!("the image's master TOC: {e}"))?;
        if !any.contains(&parsed.id) {
            return Err("a store of another disc".to_owned());
        }
    }
    let (side, unused) = apply(&parsed, toc);
    for id in unused {
        log::warn!("sidecar: {}: track {id} is not on the disc; ignored", crate::safe_file::shown(&path));
    }
    Ok(Some((side, stamp.0, stamp.1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: [u8; 16]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn a_damaged_first_master_toc_leaves_the_id_as_it_was() {
        // 975: the sidecar of a disc still belongs to an image of it that lost its first copy.
        let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/images");
        let good = corpus.join("full-text.iso");
        let mut data = fs::read(&good).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let hurt = dir.path().join("hurt.iso");
        for copies in 1..=2 {
            data[510 * 2048..(510 + 10 * copies) * 2048].fill(0);
            fs::write(&hurt, &data).unwrap();
            assert_eq!(toc_id(&hurt).unwrap(), toc_id(&good).unwrap(), "{copies} copies damaged");
        }
        data[530 * 2048..540 * 2048].fill(0);
        fs::write(&hurt, &data).unwrap();
        assert!(toc_id(&hurt).is_err());
    }

    #[test]
    fn a_first_copy_damaged_behind_its_signature_still_has_the_discs_id_in_a_later_copy() {
        // 975: the signature is intact, the version field is not: the first copy's id is another one.
        let good = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/images/full-text.iso");
        let mut data = fs::read(&good).unwrap();
        data[510 * 2048 + 8] = 0xFF;
        let dir = tempfile::tempdir().unwrap();
        let hurt = dir.path().join("hurt.iso");
        fs::write(&hurt, &data).unwrap();
        let id = toc_id(&good).unwrap();
        assert_ne!(toc_id(&hurt).unwrap(), id);
        assert!(copy_ids(&hurt, true).unwrap().contains(&id));
        assert_eq!(copy_ids(&good, true).unwrap(), vec![id; 3], "a good disc has three equal copies");
    }

    #[test]
    fn a_later_copy_that_cannot_be_read_to_its_end_is_skipped() {
        // The first copy is damaged behind its signature and the file ends inside the third copy: the second
        // copy still has the disc's id, and the sidecar keeps matching.
        let good = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/images/full-text.iso");
        let mut data = fs::read(&good).unwrap();
        let id = toc_id(&good).unwrap();
        data[510 * 2048 + 8] = 0xFF;
        data.truncate(535 * 2048);
        let dir = tempfile::tempdir().unwrap();
        let hurt = dir.path().join("hurt.iso");
        fs::write(&hurt, &data).unwrap();
        let ids = copy_ids(&hurt, true).unwrap();
        assert!(ids.contains(&id) && ids.len() == 2, "{ids:?}");
    }

    #[test]
    fn md5_vectors() {
        assert_eq!(hex(md5(b"")), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(hex(md5(b"abc")), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            hex(md5(b"12345678901234567890123456789012345678901234567890123456789012345678901234567890")),
            "57edf4a22be3c955ac49da2e2107b67a"
        );
        assert_eq!(md5_hex(b"abc"), "900150983CD24FB0D6963F7D28E17F72");
    }

    #[test]
    fn base64_decodes() {
        assert_eq!(base64("aGVsbG8="), Some(b"hello".to_vec()));
        assert_eq!(base64("aGVs\nbG8="), Some(b"hello".to_vec()));
        assert_eq!(base64(""), Some(vec![]));
        assert_eq!(base64("aGVsbG8"), Some(b"hello".to_vec()));
        assert_eq!(base64("a*"), None);
        assert_eq!(base64("aG=V"), None);
    }

    const ID: &str = "C7D3E02E9653F4967F2FD1186B7B1902";

    fn doc(body: &str) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!--SACD metabase file-->\n<root>\n  <store id=\"{ID}\" type=\"SACD\" version=\"1.2\">{body}</store>\n</root>"
        )
    }

    #[test]
    fn parses_the_foobar_sample() {
        let x = doc("<track id=\"1\"><meta name=\"title\" value=\"Track One; Part A\"/>\
             <meta name=\"comment\" value=\"Line 1&#13;&#10;Line 2\"/>\
             <replaygain name=\"replaygain_track_gain\" value=\"-6.20 dB\"/></track>\
             <albumart id=\"3\"><![CDATA[aGVsbG8=]]></albumart>");
        let p = parse(x.as_bytes()).unwrap();
        assert_eq!(p.id, ID);
        let t = &p.tracks[&1];
        assert_eq!(t[0], ("title".into(), "Track One; Part A".into(), false));
        assert_eq!(t[1].1, "Line 1\r\nLine 2");
        assert_eq!(t[2], ("replaygain_track_gain".into(), "-6.20 dB".into(), true));
        // Not a picture: left out whole.
        assert_eq!(p.front, Some(b"hello".to_vec()));
        assert!(sniff(x.as_bytes()));
    }

    #[test]
    fn maps_names() {
        let list = vec![
            ("Title".to_owned(), "T".to_owned(), false),
            ("Album Artist".to_owned(), "AA".to_owned(), false),
            ("tracknumber".to_owned(), "3".to_owned(), false),
            ("totaltracks".to_owned(), "12".to_owned(), false),
            ("genre".to_owned(), "".to_owned(), false),
            ("MUSICBRAINZ_ALBUMID".to_owned(), "mb".to_owned(), false),
            ("CUSTOM_NOTE".to_owned(), "n".to_owned(), false),
            ("replaygain_track_gain".to_owned(), "-6.20 dB".to_owned(), true),
        ];
        let f = fields_of(&list);
        assert_eq!(f["title"], "T");
        assert_eq!(f["album_artist"], "AA");
        assert_eq!(f["track"], "3/12");
        assert_eq!(f["genre"], "");
        assert_eq!(f["TXXX:MusicBrainz Album Id"], "mb");
        assert_eq!(f["TXXX:CUSTOM_NOTE"], "n");
        assert_eq!(f["TXXX:replaygain_track_gain"], "-6.20 dB");
        assert!(f.keys().all(|k| crate::tags::Key::of(k).is_some()));
    }

    fn fields(list: &[(&str, &str)]) -> Fields {
        fields_of(&list.iter().map(|(n, v)| ((*n).to_owned(), (*v).to_owned(), false)).collect::<Vec<_>>())
    }

    #[test]
    fn facts_with_a_standard_frame_get_it() {
        // 1204.
        let f = fields(&[
            ("ORIGINALDATE", "1959-08-17"),
            ("BPM", "136"),
            ("InitialKey", "Gm"),
            ("isrc", "USSM15900113"),
            ("musicbrainz_releasegroupid", "rg"),
            ("acoustid_id", "aid"),
            ("acoustid_fingerprint", "AQAD"),
        ]);
        let want = [
            ("TBPM", "136"),
            ("TDOR", "1959-08-17"),
            ("TKEY", "Gm"),
            ("TXXX:Acoustid Fingerprint", "AQAD"),
            ("TXXX:Acoustid Id", "aid"),
            ("TXXX:MusicBrainz Release Group Id", "rg"),
            ("isrc", "USSM15900113"),
        ];
        assert_eq!(f.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect::<Vec<_>>(), want);
        assert!(f.keys().all(|k| crate::tags::Key::of(k).is_some()));
    }

    #[test]
    fn the_fullest_original_date_counts() {
        let (date, release, year) = ("originaldate", "original release date", "originalyear");
        for (list, want) in [
            (&[(year, "1959")][..], "1959"),
            (&[(release, "1959-08-17")], "1959-08-17"),
            (&[(year, "1959"), (date, "1959-08-17")], "1959-08-17"),
            (&[(date, "1959-08-17"), (year, "1959")], "1959-08-17"),
            (&[(date, "1959-08"), (release, "1959-08-17")], "1959-08-17"),
            (&[(date, "1959-08-17"), (release, "1959-08-17")], "1959-08-17"),
            (&[(date, ""), (year, "1959")], "1959"),
            (&[(date, "1959-08-17"), (year, "")], "1959-08-17"),
            (&[(date, "")], ""),
        ] {
            assert_eq!(fields(list)["TDOR"], want, "{list:?}");
        }
        assert_eq!(fields(&[("bpm", "136"), ("bpm", "68")])["TBPM"], "136", "one number");
    }

    #[test]
    fn a_tracks_year_does_not_hide_the_discs_full_date() {
        let image = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/images/full-text.iso");
        let disc = crate::disc::Disc::open(&image, 0, crate::disc::Tuning::default()).unwrap();
        let toc = disc.toc();
        let (slot, number) = (toc.areas[0].slot, toc.areas[0].tracks[0].number);
        for (own, want) in [("1959", "1959-08-17"), ("1961", "1961"), ("1959-08-18", "1959-08-18"), ("", "")]
        {
            let x = doc(&format!(
                "<track id=\"1\"><meta name=\"originalyear\" value=\"{own}\"/></track>\
                 <track id=\"0\"><meta name=\"originaldate\" value=\"1959-08-17\"/></track>"
            ));
            let (side, _) = apply(&parse(x.as_bytes()).unwrap(), toc);
            assert_eq!(side.file.fields_for(slot, number)["TDOR"], want, "{own:?}");
        }
    }

    #[test]
    fn refuses_what_is_hostile() {
        let bad = [
            "<!DOCTYPE root><root><store id=\"C7D3E02E9653F4967F2FD1186B7B1902\"/></root>".to_owned(),
            "<root><store id=\"C7D3E02E9653F4967F2FD1186B7B1902\"/><store id=\"C7D3E02E9653F4967F2FD1186B7B1902\"/></root>".to_owned(),
            doc("<track id=\"1\"><meta name=\"a\" value=\"&xxe;\"/></track>"),
            doc("<a><b><c><d>x</d></c></b></a>"),
            doc("<track id=\"1\"><meta name=\"a\" value=\"1\"></track>"),
            doc("<track id=\"9999\"/>"),
            doc("stray text"),
            "<root>".to_owned(),
            String::new(),
            "<html/>".to_owned(),
        ];
        for b in &bad {
            assert!(parse(b.as_bytes()).is_err(), "{b}");
        }
        let many: String = (0..65).map(|i| format!("<meta name=\"n{i}\" value=\"v\"/>")).collect();
        assert!(parse(doc(&format!("<track id=\"1\">{many}</track>")).as_bytes()).is_err());
        let big = "x".repeat(LIMITS.value + 1);
        assert!(
            parse(doc(&format!("<track id=\"1\"><meta name=\"a\" value=\"{big}\"/></track>")).as_bytes())
                .is_err()
        );
        assert!(parse(&vec![b' '; (MAX_BYTES + 1) as usize]).is_err());
        assert!(parse(b"\xff\xfe").is_err());
    }

    #[test]
    fn a_bad_picture_is_dropped_not_the_file() {
        let p =
            parse(doc("<albumart id=\"3\">***</albumart><albumart id=\"4\">aGVsbG8=</albumart>").as_bytes())
                .unwrap();
        assert_eq!(p.front, None);
    }
}
