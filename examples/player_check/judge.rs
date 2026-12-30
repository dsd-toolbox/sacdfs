// SPDX-License-Identifier: GPL-3.0-or-later

//! Compares what a player shows with what the files say.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::drivers::Library;
use crate::tags::Files;

/// The result file of one player, from which the page is made.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub player: String,
    pub version: String,
    pub release: String,
    /// `pass`, `fail` or `not run`.
    pub result: String,
    pub image: String,
    pub tracks_expected: usize,
    pub tracks_shown: usize,
    /// Files the player does not show, and files it shows that are not there.
    pub missing: Vec<String>,
    pub extra: Vec<String>,
    /// The files with a wrong title, artist, album or art.
    pub differing: BTreeMap<String, Vec<String>>,
    /// Albums of the player that hold what belongs apart.
    pub merged_albums: Vec<String>,
    pub notes: Vec<String>,
}

fn folder(file: &str) -> &str {
    file.rsplit_once('/').map_or("", |(dir, _)| dir)
}

fn cut(text: &str, limit: Option<usize>) -> String {
    text.chars().take(limit.unwrap_or(usize::MAX)).collect()
}

/// Albums that hold tracks of more than one folder: wrong when the folders belong to one disc (its stereo and multichannel areas)
/// or carry different album tags; right when two images carry the same tags. Returns the wrong ones and the number of right ones.
fn merged(want: &Files, got: &Library, limit: Option<usize>) -> (Vec<String>, usize) {
    let mut by_id: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (file, shown) in got {
        if let Some(id) = &shown.album_id {
            by_id.entry(id).or_default().insert(folder(file));
        }
    }
    let (mut wrong, mut right) = (Vec::new(), 0);
    for (id, folders) in by_id.iter().filter(|(_, f)| f.len() > 1) {
        let full: BTreeSet<&str> =
            want.iter().filter(|(f, _)| folders.contains(folder(f))).map(|(_, t)| t.album.trim()).collect();
        let short: BTreeSet<String> = full.iter().map(|a| cut(a, limit)).collect();
        let discs: BTreeSet<&str> = folders.iter().map(|f| folder(f)).collect();
        // Names that differ only in what the player cuts off are one name to it.
        let only_cut = short.len() == 1 && full.len() > 1;
        if !only_cut && (discs.len() < folders.len() || short.len() > 1) {
            wrong.push((*id).to_owned());
        } else {
            right += 1;
        }
    }
    (wrong, right)
}

/// `limit`: the player cuts longer texts at this many characters. A field that the file leaves empty is not compared: players show
/// what they like for it ("Unknown Artist").
pub fn judge(want: &Files, got: &Library, limit: Option<usize>) -> Record {
    let mut r = Record { tracks_expected: want.len(), tracks_shown: got.len(), ..Record::default() };
    r.missing = want.keys().filter(|k| !got.contains_key(*k)).cloned().collect();
    r.extra = got.keys().filter(|k| !want.contains_key(*k)).cloned().collect();
    let art_known = got.values().any(|s| s.art.is_some());
    let mut empty = BTreeMap::new();
    let mut cuts = 0;
    for (file, w) in want {
        let Some(g) = got.get(file) else { continue };
        let mut differs = |field: &str| r.differing.entry(field.into()).or_default().push(file.clone());
        for (field, w, g) in
            [("title", &w.title, &g.title), ("artist", &w.artist, &g.artist), ("album", &w.album, &g.album)]
        {
            if w.trim().is_empty() {
                *empty.entry(field).or_insert(0) += 1;
            } else if limit.is_some_and(|l| g.chars().count() == l) {
                // Cut by the player: the length is the player's, the start is ours.
                cuts += 1;
                if !w.starts_with(g) {
                    differs(field);
                }
            } else if w.trim() != g.trim() {
                differs(field);
            }
        }
        if art_known && w.art && g.art != Some(true) {
            differs("art");
        }
    }
    if !art_known {
        r.notes.push("art not checked: the player does not report it".into());
    } else if !want.values().any(|t| t.art) {
        r.notes.push("no file has a cover, so covers were not tested".into());
    }
    r.notes
        .extend(empty.iter().map(|(field, n)| format!("{n} files have no {field}, which is not compared")));
    if cuts > 0 {
        r.notes.push(format!(
            "{cuts} very long texts are cut by the player at {} characters",
            limit.unwrap_or_default()
        ));
    }
    let right;
    (r.merged_albums, right) = merged(want, got, limit);
    if right > 0 {
        r.notes.push(format!("{right} times discs with the same tags are shown as one album"));
    }
    if got.values().all(|s| s.album_id.is_none()) {
        r.notes.push("albums not checked: the player gives no album id".into());
    }
    let good = !want.is_empty()
        && r.missing.is_empty()
        && r.extra.is_empty()
        && r.differing.is_empty()
        && r.merged_albums.is_empty();
    r.result = if good { "pass" } else { "fail" }.into();
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drivers::Shown;
    use crate::tags::Tags;

    fn files(list: &[(&str, &str)]) -> Files {
        let one =
            |album: &str| Tags { title: "T".into(), artist: "A".into(), album: album.into(), art: true };
        list.iter().map(|(f, album)| ((*f).to_owned(), one(album))).collect()
    }

    fn shown(list: &[(&str, &str)]) -> Library {
        let one = |album: &str| Shown {
            title: "T".into(),
            artist: "A".into(),
            album: album.into(),
            album_id: Some("1".into()),
            art: Some(true),
        };
        list.iter().map(|(f, album)| ((*f).to_owned(), one(album))).collect()
    }

    #[test]
    fn equal_is_a_pass_and_nothing_is_none() {
        let l = [("d1/a.dsf", "Al"), ("d1/b.dsf", "Al")];
        let r = judge(&files(&l), &shown(&l), None);
        assert_eq!((r.result.as_str(), r.notes), ("pass", vec![]));
        assert_eq!(judge(&Files::new(), &Library::new(), None).result, "fail");
    }

    #[test]
    fn missing_extra_and_every_wrong_field() {
        let want = files(&[("a.dsf", "Al"), ("b.dsf", "Al")]);
        let r = judge(&want, &shown(&[("a.dsf", "Al"), ("c.dsf", "Al")]), None);
        assert_eq!(
            (r.result.as_str(), r.missing, r.extra),
            ("fail", vec!["b.dsf".into()], vec!["c.dsf".into()])
        );
        for field in ["title", "artist", "album", "art"] {
            let mut got = shown(&[("a.dsf", "Al"), ("b.dsf", "Al")]);
            let b = got.get_mut("b.dsf").unwrap();
            match field {
                "title" => b.title = "U".into(),
                "artist" => b.artist = String::new(),
                "album" => b.album = "Am".into(),
                _ => b.art = Some(false),
            }
            let r = judge(&want, &got, None);
            assert_eq!(r.result, "fail", "{field}");
            assert_eq!(r.differing, BTreeMap::from([(field.to_owned(), vec!["b.dsf".to_owned()])]));
        }
    }

    #[test]
    fn what_cannot_be_compared_is_said() {
        let mut want = files(&[("a.dsf", "Al")]);
        want.get_mut("a.dsf").unwrap().artist.clear();
        let mut got = shown(&[("a.dsf", "Al")]);
        let a = got.get_mut("a.dsf").unwrap();
        (a.artist, a.art, a.album_id) = ("[Unknown Artist]".into(), None, None);
        let r = judge(&want, &got, None);
        assert_eq!((r.result.as_str(), r.notes.len()), ("pass", 3), "{:?}", r.notes);
    }

    #[test]
    fn a_text_cut_by_the_player() {
        let long = "\u{e9}".repeat(1500);
        let other = format!("{long} (Multichannel)");
        let l = [("d/s/a.dsf", long.as_str()), ("d/m/a.dsf", other.as_str())];
        let cut = "\u{e9}".repeat(1024);
        let got = shown(&[("d/s/a.dsf", &cut), ("d/m/a.dsf", &cut)]);
        assert_eq!(judge(&files(&l), &got, Some(1024)).result, "pass");
        assert_eq!(judge(&files(&l), &got, None).differing["album"].len(), 2);
        // One disc of the corpus has a title that starts with more spaces than the player shows characters.
        let spaces = format!("{}Song", " ".repeat(1100));
        let blank = shown(&[("d/s/a.dsf", &" ".repeat(1024))]);
        assert_eq!(judge(&files(&[("d/s/a.dsf", &spaces)]), &blank, Some(1024)).result, "pass");
        for wrong in ["y", " "] {
            let wrong = wrong.repeat(1024);
            let got = shown(&[("d/s/a.dsf", &wrong), ("d/m/a.dsf", &wrong)]);
            assert_eq!(judge(&files(&l), &got, Some(1024)).differing["album"].len(), 2);
        }
    }

    #[test]
    fn merged_albums() {
        // The two areas of one disc.
        let l = [("d/s/a.dsf", "Al"), ("d/m/a.dsf", "Al")];
        assert_eq!(judge(&files(&l), &shown(&l), None).merged_albums, ["1"]);
        // Two images with the same tags, and with others.
        let l = [("d1/s/a.dsf", "Al"), ("d2/s/a.dsf", "Al")];
        assert_eq!(judge(&files(&l), &shown(&l), None).result, "pass");
        let l = [("d1/s/a.dsf", "Al"), ("d2/s/a.dsf", "Am")];
        assert_eq!(judge(&files(&l), &shown(&l), None).merged_albums, ["1"]);
    }
}
