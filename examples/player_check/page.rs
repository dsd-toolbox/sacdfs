// SPDX-License-Identifier: GPL-3.0-or-later

//! The page docs/compatibility.md, from the result files of one release candidate.

use std::collections::BTreeMap;

use crate::judge::Record;

const HEAD: &str = "[sacdfs](../README.md) \u{203a} [Documentation](README.md) \u{203a} Compatibility: what each player shows

# Compatibility: what each player shows

This page is written by the workflow `players` (`examples/player_check`); do not edit it by hand. On each release candidate the workflow imports the CC0 test corpus into each player and compares what the player shows (tracks, titles, artists, albums, art, and stereo and multichannel areas kept apart) with the files' own tags; a field a player cannot show is \"not checked\" and a player that was not run is \"not run\", never a pass.

| Player | Version | Release tested | Result | Known issues |
|---|---|---|---|---|
";

const TAIL: &str = "
## See also

- [Clients](clients.md)
- [Test plan](test-plan.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
";

/// The rows, and why a player that never has a result is not run.
const PLAYERS: [(&str, &str); 8] = [
    ("Jellyfin", "not run in this release"),
    ("Navidrome", "not run in this release"),
    ("Lyrion (LMS)", "not run in this release"),
    ("MPD", "not run in this release"),
    (
        "MinimServer",
        "not run automatically yet; by hand on 0.12.0 (2.2 update 279): 455 of 455 tracks, nothing wrong",
    ),
    ("Windows Explorer", "runs in the Windows jobs of the gate, not here"),
    (
        "Plex",
        "not tested here: needs a plex.tv account, which the automatic checks do not have; earlier hand runs: [clients.md](clients.md#plex)",
    ),
    (
        "Roon",
        "not tested here: needs a licence and a NAS install; earlier hand runs: [clients.md](clients.md#roon)",
    ),
];

fn row(r: &Record) -> String {
    let count = format!("{} of {} tracks", r.tracks_shown, r.tracks_expected);
    let mut issues = Vec::new();
    let result = match r.result.as_str() {
        "pass" => format!("pass ({count})"),
        "fail" => {
            issues.push(count);
            issues.extend(
                r.differing.iter().map(|(field, files)| format!("{} differing {field}", files.len())),
            );
            if !r.merged_albums.is_empty() {
                issues.push(format!("{} albums merged across folders", r.merged_albums.len()));
            }
            "fail".into()
        }
        _ => "not run".into(),
    };
    issues.extend(r.notes.iter().cloned());
    let issues = if issues.is_empty() { "none".into() } else { issues.join("; ") };
    // Notes hold error texts, which must not break the table.
    let cells = [&r.player, or_dash(&r.version), or_dash(&r.release), &result, &issues];
    format!("| {} |", cells.map(|c| c.replace(['\n', '\r'], " ").replace('|', "/")).join(" | "))
}

fn or_dash(s: &str) -> &str {
    if s.is_empty() { "-" } else { s }
}

/// The cells of an earlier page, by player.
fn earlier(page: &str) -> BTreeMap<&str, Vec<&str>> {
    page.lines()
        .filter_map(|l| {
            let cells: Vec<&str> = l.strip_prefix("| ")?.strip_suffix(" |")?.split(" | ").collect();
            (cells.len() == 5 && PLAYERS.iter().any(|(p, _)| *p == cells[0])).then_some((cells[0], cells))
        })
        .collect()
}

/// A player without a result keeps its row of the `previous` page, marked as not run in this release.
pub fn page(results: &[Record], release: &str, previous: &str) -> String {
    let old = earlier(previous);
    let mut out = HEAD.to_owned();
    for (player, why) in PLAYERS {
        let line = match (results.iter().find(|r| r.player == player), old.get(player).map(Vec::as_slice)) {
            (Some(r), _) => row(r),
            (None, Some([_, version, tested, result, issues])) if *result != "not run" => {
                let issues = match issues.split_once("; ") {
                    Some((first, rest)) if first.starts_with("not run in ") => rest,
                    _ => issues,
                };
                format!("| {player} | {version} | {tested} | {result} | not run in {release}; {issues} |")
            }
            _ => row(&Record {
                player: player.into(),
                release: release.into(),
                result: "not run".into(),
                notes: vec![why.into()],
                ..Record::default()
            }),
        };
        out.push_str(&line);
        out.push('\n');
    }
    out + TAIL
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(player: &str, result: &str) -> Record {
        Record {
            player: player.into(),
            version: "1.0".into(),
            release: "rc1".into(),
            result: result.into(),
            tracks_expected: 3,
            tracks_shown: 3,
            ..Record::default()
        }
    }

    #[test]
    fn a_row_for_every_player() {
        let mut bad = record("MPD", "fail");
        bad.differing.insert("title".into(), vec!["a".into(), "b".into()]);
        bad.notes = vec!["a|b\nc".into()];
        let p = page(&[record("Jellyfin", "pass"), bad], "rc1", "");
        assert!(p.contains("| Jellyfin | 1.0 | rc1 | pass (3 of 3 tracks) | none |\n"));
        assert!(p.contains("| MPD | 1.0 | rc1 | fail | 3 of 3 tracks; 2 differing title; a/b c |\n"));
        assert!(p.contains("| Plex | - | rc1 | not run | not tested here"));
        assert_eq!(p.lines().filter(|l| l.starts_with("| ")).count(), PLAYERS.len() + 1);
    }

    #[test]
    fn an_earlier_row_is_kept_and_marked_once() {
        let first = page(&[record("Jellyfin", "pass")], "rc1", "");
        let second = page(&[], "rc2", &first);
        let third = page(&[], "rc3", &second);
        assert!(third.contains("| Jellyfin | 1.0 | rc1 | pass (3 of 3 tracks) | not run in rc3; none |\n"));
        assert!(third.contains("| MPD | - | rc3 | not run | not run in this release |\n"));
    }
}
