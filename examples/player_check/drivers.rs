// SPDX-License-Identifier: GPL-3.0-or-later

//! One driver per player: sets a fresh server up, lets it read its music folder to the end, and returns what it shows.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};

use crate::run::Deadline;

/// Where the containers see the share.
const MUSIC: &str = "/music";
const USER: &str = "check";
const PASSWORD: &str = "check-pass-0";
/// The first part of some of Jellyfin's paths; apart, because the check for texts that must not be published takes a whole path
/// for somebody's home folder.
const USERS: &str = "Users";
const PAUSE: Duration = Duration::from_secs(5);

/// What a player shows of one file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Shown {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// `None`: the player gives none.
    pub album_id: Option<String>,
    /// `None`: the player does not say.
    pub art: Option<bool>,
}

/// By path below the music folder.
pub type Library = BTreeMap<String, Shown>;

/// A server's web interface.
#[derive(Clone, Debug)]
pub struct Web {
    agent: ureq::Agent,
    base: String,
    /// The value of the header `Authorization`.
    login: Option<String>,
}

impl Web {
    pub fn new(port: u16) -> Web {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .proxy(None)
            .timeout_global(Some(Duration::from_secs(60)))
            .build();
        Web { agent: config.into(), base: format!("http://127.0.0.1:{port}"), login: None }
    }

    /// Status and body. With `data` it is a POST.
    pub fn call(&self, path: &str, data: Option<&Value>) -> Result<(u16, Vec<u8>), String> {
        let url = format!("{}{path}", self.base);
        let login = self.login.as_deref();
        let r = match data {
            None => {
                let mut q = self.agent.get(&url);
                if let Some(l) = login {
                    q = q.header("Authorization", l);
                }
                q.call()
            }
            Some(d) => {
                let mut q = self.agent.post(&url).header("Content-Type", "application/json");
                if let Some(l) = login {
                    q = q.header("Authorization", l);
                }
                q.send(d.to_string().as_bytes())
            }
        };
        // The path only: a query may hold the password.
        let short = path.split('?').next().unwrap_or_default();
        let r = r.map_err(|e| format!("{short}: {e}"))?;
        let status = r.status().as_u16();
        let mut body = Vec::new();
        r.into_body().into_reader().read_to_end(&mut body).map_err(|e| format!("{short}: {e}"))?;
        Ok((status, body))
    }

    /// The JSON of an answer that has to be a success; `Null` for one without a body.
    fn ask(&self, path: &str, data: Option<&Value>) -> Result<Value, String> {
        let (status, body) = self.call(path, data)?;
        let short = path.split('?').next().unwrap_or_default();
        if !(200..300).contains(&status) {
            return Err(format!("{short}: status {status}"));
        }
        if body.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&body).map_err(|e| format!("{short}: {e}"))
    }

    /// A step that some versions refuse or do not need; what counts is checked after it.
    fn try_step(&self, path: &str, data: Option<&Value>) {
        match self.call(path, data) {
            Ok((200..300, _)) => {}
            other => println!("note: {path}: {:?}", other.map(|(status, _)| status)),
        }
    }

    /// Waits until the server itself answers. An open port is no proof: podman's port forwarder accepts a connection before
    /// the program in the container listens, and then closes it. 5xx: still starting.
    pub fn ready(&self, path: &str, end: Deadline) -> Result<(), String> {
        end.wait("the player did not start", Duration::from_secs(2), || {
            Ok(matches!(self.call(path, None), Ok((status, _)) if status < 500))
        })
    }
}

fn field(v: &Value, name: &str) -> String {
    v[name].as_str().unwrap_or_default().to_owned()
}

fn id(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

/// The path below the music folder.
pub fn below_music(path: &str) -> String {
    let path = path.strip_prefix(MUSIC).unwrap_or(path);
    path.trim_start_matches('/').to_owned()
}

/// The same from a `file://` address.
fn from_url(url: &str) -> String {
    let Some(path) = url.strip_prefix("file://") else { return below_music(url) };
    let (mut out, mut rest) = (Vec::new(), path.as_bytes());
    while let Some((&b, more)) = rest.split_first() {
        let code = more
            .get(..2)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (b, code) {
            (b'%', Some(c)) => {
                out.push(c);
                rest = &more[2..];
            }
            _ => {
                out.push(b);
                rest = more;
            }
        }
    }
    below_music(&String::from_utf8_lossy(&out))
}

/// Waits until `count` has given the same number, not 0, three times in a row, and returns the last list.
fn settled<T>(
    end: Deadline,
    pause: Duration,
    mut list: impl FnMut() -> Result<Vec<T>, String>,
) -> Result<Vec<T>, String> {
    let (mut last, mut same) = (Vec::new(), 0);
    end.wait("the library did not settle", pause, || {
        let now = list()?;
        same = if now.len() == last.len() && !now.is_empty() { same + 1 } else { 1 };
        last = now;
        Ok(same >= 3 && !last.is_empty())
    })?;
    Ok(last)
}

const SETTLE: Duration = Duration::from_secs(10);

pub fn navidrome(port: u16, end: Deadline) -> Result<Library, String> {
    let web = Web::new(port);
    web.ready("/", end)?;
    web.try_step("/auth/createAdmin", Some(&json!({"username": USER, "password": PASSWORD})));
    let q = format!("u={USER}&p={PASSWORD}&v=1.16.1&c=check&f=json");
    let rest = |call: &str| -> Result<Value, String> {
        let r = web.ask(&format!("/rest/{call}{q}"), None)?["subsonic-response"].take();
        if r["status"] == "ok" { Ok(r) } else { Err(format!("Navidrome: {}", r["error"])) }
    };
    rest("startScan?fullScan=true&")?;
    end.wait("Navidrome was still reading the library", PAUSE, || {
        rest("getScanStatus?")?["scanStatus"]["scanning"]
            .as_bool()
            .map(|b| !b)
            .ok_or_else(|| "no scan status".into())
    })?;
    let songs = settled(end, SETTLE, || {
        let r = rest("search3?query=&songCount=100000&artistCount=0&albumCount=0&")?;
        Ok(list(&r["searchResult3"]["song"]))
    })?;
    Ok(songs
        .iter()
        .map(|s| {
            let shown = Shown {
                title: field(s, "title"),
                artist: field(s, "artist"),
                album: field(s, "album"),
                album_id: id(&s["albumId"]),
                art: Some(id(&s["coverArt"]).is_some()),
            };
            (below_music(&field(s, "path")), shown)
        })
        .collect())
}

/// Jellyfin's names of its online sources for music, and of its reader of the pictures inside the files.
const ONLINE: [&str; 2] = ["MusicBrainz", "TheAudioDB"];
const EMBEDDED: [&str; 1] = ["Image Extractor"];

/// Lets a fresh Jellyfin read the library; returns the connection (logged in) and its audio items.
pub fn jellyfin_items(port: u16, end: Deadline) -> Result<(Web, Vec<Value>), String> {
    let mut web = Web::new(port);
    // Its start page answers while the rest still says 503; this one answers only when the whole interface does.
    web.ready(&format!("/{USERS}/Public"), end)?;
    let client = r#"MediaBrowser Client="check", Device="check", DeviceId="check", Version="1""#;
    web.login = Some(client.into());
    web.try_step(
        "/Startup/Configuration",
        Some(&json!({"UICulture": "en-US", "MetadataCountryCode": "US", "PreferredMetadataLanguage": "en"})),
    );
    web.try_step("/Startup/User", None); // makes the first user, which the next call renames
    web.try_step("/Startup/User", Some(&json!({"Name": USER, "Password": PASSWORD})));
    web.try_step("/Startup/Complete", Some(&json!({})));
    let login =
        web.ask(&format!("/{USERS}/AuthenticateByName"), Some(&json!({"Username": USER, "Pw": PASSWORD})))?;
    web.login = Some(format!(r#"{client}, Token="{}""#, field(&login, "AccessToken")));
    let user = field(&login["User"], "Id");
    // No online source: it would show the web's titles in place of the files' own, and it makes the scan slow. Artists have no
    // folder here, so theirs is a setting of the server, not of the library.
    let kinds = ["MusicArtist", "MusicAlbum", "Audio"];
    let mut config = web.ask("/System/Configuration", None)?;
    let mut options = list(&config["MetadataOptions"]);
    options.retain(|o| !kinds.iter().any(|k| o["ItemType"] == *k));
    options.extend(kinds.map(
        |k| json!({"ItemType": k, "DisabledMetadataFetchers": ONLINE, "DisabledImageFetchers": ONLINE}),
    ));
    config["MetadataOptions"] = options.into();
    web.ask("/System/Configuration", Some(&config))?;
    let offline = kinds.map(|k| {
        json!({"Type": k, "MetadataFetchers": [], "MetadataFetcherOrder": [], "ImageFetchers": EMBEDDED,
               "ImageFetcherOrder": EMBEDDED})
    });
    web.try_step(
        "/Library/VirtualFolders?name=Music&collectionType=music&refreshLibrary=false",
        Some(&json!({"LibraryOptions":
            {"PathInfos": [{"Path": MUSIC}], "EnableRealtimeMonitor": false, "TypeOptions": offline}})),
    );
    let folders = web.ask("/Library/VirtualFolders", None)?;
    if !list(&folders).iter().any(|f| list(&f["Locations"]).iter().any(|l| l == MUSIC)) {
        return Err(format!("Jellyfin did not take the music folder: {folders}"));
    }
    // Jellyfin lists every file under its file name first and reads the tags later in the same scan, so a steady number of
    // files proves nothing: a scan of our own is started, and the library is read when that has ended.
    let idle = || {
        let tasks = list(&web.ask("/ScheduledTasks", None)?);
        let scan =
            tasks.iter().find(|t| t["Key"] == "RefreshLibrary").ok_or("Jellyfin has no library scan")?;
        Ok(scan["State"] == "Idle")
    };
    let reading = "Jellyfin was still reading the library";
    std::thread::sleep(PAUSE);
    end.wait(reading, PAUSE, idle)?; // a scan from the server's start may still run, and a second one would not be queued
    web.ask("/Library/Refresh", Some(&json!({})))?;
    std::thread::sleep(PAUSE);
    end.wait(reading, PAUSE, idle)?;
    let path =
        format!("/{USERS}/{user}/Items?Recursive=true&IncludeItemTypes=Audio&Fields=Path&Limit=100000");
    let items = settled(end, SETTLE, || Ok(list(&web.ask(&path, None)?["Items"])))?;
    Ok((web, items))
}

pub fn jellyfin(port: u16, end: Deadline) -> Result<Library, String> {
    let (_, items) = jellyfin_items(port, end)?;
    Ok(items
        .iter()
        .map(|i| {
            let shown = Shown {
                title: field(i, "Name"),
                artist: i["Artists"][0].as_str().unwrap_or_default().to_owned(),
                album: field(i, "Album"),
                album_id: id(&i["AlbumId"]),
                art: Some(id(&i["AlbumPrimaryImageTag"]).or(id(&i["ImageTags"]["Primary"])).is_some()),
            };
            (below_music(&field(i, "Path")), shown)
        })
        .collect())
}

pub fn lyrion(port: u16, end: Deadline) -> Result<Library, String> {
    let web = Web::new(port);
    web.ready("/", end)?;
    let rpc = |command: Value| -> Result<Value, String> {
        let q = json!({"id": 1, "method": "slim.request", "params": ["", command]});
        Ok(web.ask("/jsonrpc.js", Some(&q))?["result"].take())
    };
    rpc(json!(["rescan"]))?;
    std::thread::sleep(PAUSE);
    end.wait("Lyrion was still reading the library", PAUSE, || {
        let r = rpc(json!(["rescanprogress"]))?;
        match id(&r["rescan"]).as_deref() {
            Some("0") => Ok(true),
            Some(_) => Ok(false),
            None => Err(format!("Lyrion does not say whether it scans: {r}")),
        }
    })?;
    let titles =
        settled(end, SETTLE, || Ok(list(&rpc(json!(["titles", 0, 100_000, "tags:AelKu"]))?["titles_loop"])))?;
    Ok(titles
        .iter()
        .map(|t| {
            // By role: "artist" alone would be any one of the performer, the composer and the album's artist.
            let artist = Some(field(t, "trackartist")).filter(|a| !a.is_empty());
            let shown = Shown {
                title: field(t, "title"),
                artist: artist.unwrap_or_else(|| field(t, "artist")),
                album: field(t, "album"),
                album_id: id(&t["album_id"]),
                art: Some(id(&t["artwork_url"]).or(id(&t["coverid"])).is_some()),
            };
            (from_url(&field(t, "url")), shown)
        })
        .collect())
}

/// One command of MPD's protocol; the lines of its answer.
fn mpd_ask(port: u16, command: &str) -> Result<Vec<String>, String> {
    let talk = || -> std::io::Result<Vec<String>> {
        let minute = Duration::from_secs(60);
        let addr = ("127.0.0.1", port).to_socket_addrs()?.next().ok_or(std::io::ErrorKind::NotFound)?;
        let mut s = TcpStream::connect_timeout(&addr, minute)?;
        s.set_read_timeout(Some(minute))?;
        s.set_write_timeout(Some(minute))?;
        let mut lines = BufReader::new(s.try_clone()?).split(b'\n');
        let mut next = || -> std::io::Result<String> {
            let l = lines.next().ok_or(std::io::ErrorKind::UnexpectedEof)??;
            Ok(String::from_utf8_lossy(&l).into_owned())
        };
        let hello = next()?;
        if !hello.starts_with("OK MPD") {
            return Err(std::io::Error::other(hello));
        }
        s.write_all(format!("{command}\n").as_bytes())?;
        let mut out = Vec::new();
        loop {
            match next()? {
                l if l == "OK" => return Ok(out),
                l if l.starts_with("ACK") => return Err(std::io::Error::other(l)),
                l => out.push(l),
            }
        }
    };
    talk().map_err(|e| format!("MPD, {command}: {e}"))
}

/// The answer to `listallinfo`: blocks that start with `file:`.
fn mpd_files(lines: &[String]) -> Library {
    let mut out = Library::new();
    let mut now = None;
    for line in lines {
        let Some((key, value)) = line.split_once(": ") else { continue };
        if key == "file" {
            now = Some(value.to_owned());
            out.insert(value.to_owned(), Shown::default());
        } else if key == "directory" || key == "playlist" {
            now = None;
        } else if let Some(shown) = now.as_ref().and_then(|f| out.get_mut(f)) {
            match key {
                "Title" => value.clone_into(&mut shown.title),
                "Artist" => value.clone_into(&mut shown.artist),
                "Album" => value.clone_into(&mut shown.album),
                _ => {}
            }
        }
    }
    out
}

pub fn mpd(port: u16, end: Deadline) -> Result<Library, String> {
    end.wait("MPD did not start", Duration::from_secs(2), || Ok(mpd_ask(port, "ping").is_ok()))?;
    mpd_ask(port, "update")?;
    std::thread::sleep(PAUSE);
    end.wait("MPD was still reading the library", PAUSE, || {
        Ok(!mpd_ask(port, "status")?.iter().any(|l| l.starts_with("updating_db")))
    })?;
    let files = settled(end, SETTLE, || Ok(mpd_files(&mpd_ask(port, "listallinfo")?).into_iter().collect()))?;
    Ok(files.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// A server that gives each connection the next answer. An empty one: accepted and closed, as podman's port forwarder does.
    fn server(answers: Vec<String>) -> u16 {
        let s = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = s.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for a in answers {
                let (mut c, _) = s.accept().unwrap();
                if !a.starts_with("OK MPD") && !a.is_empty() {
                    let _ = c.read(&mut [0; 4096]);
                }
                let _ = c.write_all(a.as_bytes());
                if a.starts_with("OK MPD") {
                    let _ = c.read(&mut [0; 4096]);
                }
            }
        });
        port
    }

    fn http(status: &str, body: &str) -> String {
        format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
    }

    fn soon() -> Deadline {
        Deadline::after(Duration::from_secs(20))
    }

    #[test]
    fn ready_waits_through_closed_connections_and_503() {
        let port = server(vec![String::new(), http("503 Busy", ""), http("404 No", "")]);
        assert_eq!(Web::new(port).ready("/", soon()), Ok(()));
        let port = server(vec![String::new(); 50]);
        assert!(Web::new(port).ready("/", Deadline::after(Duration::from_millis(10))).is_err());
    }

    #[test]
    fn a_failed_call_is_an_error_and_does_not_show_the_password() {
        let port = server(vec![http("500 No", "{}"), http("200 OK", "no json"), http("200 OK", "")]);
        let web = Web::new(port);
        assert_eq!(web.ask("/a?p=secret", None), Err("/a: status 500".into()));
        assert!(web.ask("/a?p=secret", None).unwrap_err().starts_with("/a: expected"));
        assert_eq!(web.ask("/a", Some(&json!({}))), Ok(Value::Null));
    }

    #[test]
    fn paths() {
        assert_eq!(below_music("/music/A %20B/x.dsf"), "A %20B/x.dsf");
        assert_eq!(from_url("file:///music/A%20B/%C3%A9%.dsf"), "A B/\u{e9}%.dsf");
    }

    #[test]
    fn mpd_speaks() {
        let answer = "OK MPD 0.24.4\ndirectory: d\nfile: d/a.dsf\nTitle: One: two\nArtist: Me\nAlbum: Al\nTime: 3\n\
                      playlist: p\nTitle: no\nfile: d/b.dsf\nTitle: Two\nOK\n";
        let port = server(vec![answer.into(), "OK MPD 0.24.4\nACK [5@0] {} no\n".into()]);
        let got = mpd_files(&mpd_ask(port, "listallinfo").unwrap());
        assert_eq!(got.keys().collect::<Vec<_>>(), ["d/a.dsf", "d/b.dsf"]);
        let a =
            Shown { title: "One: two".into(), artist: "Me".into(), album: "Al".into(), ..Shown::default() };
        assert_eq!(got["d/a.dsf"], a);
        assert!(mpd_ask(port, "x").unwrap_err().contains("ACK"));
    }

    #[test]
    fn settles_on_three_equal_counts_that_are_not_zero() {
        let mut counts = [0, 0, 0, 2, 5, 5, 5, 9].into_iter();
        let got = settled(soon(), Duration::ZERO, || Ok(vec![0; counts.next().unwrap()]));
        assert_eq!(got.unwrap().len(), 5);
        let never = settled(Deadline::after(Duration::from_millis(20)), Duration::from_millis(1), || {
            Ok(Vec::<u8>::new())
        });
        assert!(never.is_err());
    }
}
