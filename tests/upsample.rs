// SPDX-License-Identifier: GPL-3.0-or-later

//! The upsampled view's render against the engine's own file conversion (what its command line
//! runs), on every track of every accepted corpus image: for DSD128, DSD256 and DSD512 the bytes sacdfs
//! renders must equal `dsd_upsample::convert_file` of the plain DSD64 DSF that sacdfs serves,
//! the size, header and tag known up front must equal what the engine wrote, and no modulator
//! may have reset.

#![cfg(any(
    all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")),
    target_os = "macos"
))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::Cursor;
use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;

use sacdfs::engine::Engine;
use sacdfs::track::{Format, Reader, TrackFile};
use sacdfs::tree::{SourceDir, Tree};
use sacdfs::upsample::{self, Plan};

use common::*;

/// How long the caches here let a read wait for its render: a limit for a render that hangs, not a
/// measure of speed. Many reads queue for few render slots, and an instrumented build (coverage) on a
/// busy machine renders many times slower, so the last one can wait for minutes.
const READ_WAIT: std::time::Duration = std::time::Duration::from_secs(600);

fn plain_bytes(engine: &Engine, file: &Arc<TrackFile>) -> Vec<u8> {
    let reader = Reader::new(file.clone());
    let mut out = Vec::new();
    while (out.len() as u64) < file.size {
        let (data, ahead) = reader.read(engine, out.len() as u64, 1 << 20).unwrap();
        assert!(!data.is_empty());
        out.extend_from_slice(&data);
        if let Some(a) = ahead {
            reader.read_ahead(engine, a);
        }
    }
    out
}

#[test]
fn the_render_equals_the_engine_on_the_plain_dsf() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Arc::new(Engine::new(2, 1 << 22).unwrap());
    let (mut tracks, mut bytes) = (0, 0u64);
    for case in cases() {
        if case["expected"]["outcome"] == "reject" {
            continue;
        }
        let id = case["id"].as_str().unwrap();
        let tree = Tree::new(SourceDir::scan(&image(&case)).unwrap());
        for (path, file) in tree.all_files() {
            if file.format() != Format::Dsf {
                continue;
            }
            let plain = plain_bytes(&engine, &file);
            let plain_path = dir.path().join("plain.dsf");
            std::fs::write(&plain_path, &plain).unwrap();
            for mult in upsample::MULTS {
                let what = format!("{id} {} DSD{mult}", path.display());
                // The oracle: the engine's own file path, the view's options, on the plain file.
                let out_path = dir.path().join("oracle.dsf");
                let opts = upsample::options(mult);
                let rep = dsd_upsample::convert_file(&plain_path, &out_path, &opts).unwrap();
                let oracle = std::fs::read(&out_path).unwrap();
                std::fs::remove_file(&out_path).unwrap();
                assert!(
                    rep.counters.iter().all(|c| c.resets == 0),
                    "{what}: modulator reset {:?}",
                    rep.counters
                );

                let plan = Plan::new(&file, mult).unwrap();
                assert_eq!(plan.size, oracle.len() as u64, "{what}: size");
                assert_eq!(plan.header[..], oracle[..92], "{what}: header");
                assert_eq!(plan.tag.to_vec()[..], oracle[plan.data_end as usize..], "{what}: tag");

                let mut sink = Cursor::new(Vec::new());
                let mut last = (0, 0);
                let report = upsample::render(&file, &engine, &plan, &mut sink, &mut |d, t| {
                    last = (d, t);
                    true
                })
                .unwrap_or_else(|e| panic!("{what}: {e}"));
                assert_eq!(
                    sink.into_inner(),
                    oracle,
                    "{what}: bytes differ from the engine's file conversion"
                );
                assert_eq!(last.0, last.1, "{what}: progress ended at {last:?}");
                assert!(report.counters.iter().all(|c| c.resets == 0), "{what}: resets");
                bytes += oracle.len() as u64;
            }
            tracks += 1;
        }
    }
    assert!(tracks > 20, "only {tracks} tracks checked");
    eprintln!("{tracks} tracks, {bytes} bytes of output compared");
}

/// Nobody adds a setting: the render's options are the defaults of the engine's command line at each rate
/// (dsd-upsample 0.5.0, docs/library.md), and the engine's own defaults in everything else. If this has to
/// change without a new engine version, `VIEW_VERSION` must change too: the cache key does not hold the options.
#[test]
fn the_options_are_the_defaults_of_the_engines_command() {
    use dsd_upsample::modulator::InputBound;
    use dsd_upsample::{DEFAULT_GAIN_DB, DEFAULT_INPUT_LIMIT, ModulatorKind, Options, Output};
    let soft = |mult| InputBound::default_soft(mult, DEFAULT_INPUT_LIMIT);
    let want = [
        (128, ModulatorKind::CrfbDsd128H144, soft(128)),
        (256, ModulatorKind::CrfbDsd256H140, soft(256)),
        (512, ModulatorKind::Crfb, InputBound::Clip),
    ];
    assert_eq!(want.map(|w| w.0), upsample::MULTS);
    for (mult, modulator, bound) in want {
        let o = upsample::options(mult);
        let mut d = Options::new(Output::Dsd { mult });
        d.modulator = modulator;
        d.input_bound = bound;
        assert_eq!(format!("{o:?}"), format!("{d:?}"), "DSD{mult}");
        assert_eq!(o.gain_db, DEFAULT_GAIN_DB);
    }
}

/// The progress callback is called after every chunk the engine writes, and the render stops at the first
/// `false`: no further call, and `Cancelled`, not an engine error.
#[test]
fn a_render_stops_when_the_progress_says_so() {
    let engine = Arc::new(Engine::new(1, 1 << 20).unwrap());
    let case = cases().into_iter().find(|c| c["id"] == "dsd-stereo-mch-2048").unwrap();
    let tree = Tree::new(SourceDir::scan(&image(&case)).unwrap());
    let (_, file) = tree.all_files().into_iter().find(|(_, f)| f.format() == Format::Dsf).unwrap();
    for mult in upsample::MULTS {
        let plan = Plan::new(&file, mult).unwrap();
        let mut calls = Vec::new();
        let r = upsample::render(&file, &engine, &plan, Cursor::new(Vec::new()), &mut |done, total| {
            calls.push((done, total));
            false
        });
        assert!(matches!(r, Err(upsample::Error::Cancelled)), "DSD{mult}: {r:?}");
        assert_eq!(calls.len(), 1, "DSD{mult}: {calls:?}");
        assert!(calls[0].0 > 0 && calls[0].1 == plan.out_samples, "DSD{mult}: {calls:?}");
    }
}

/// The bytes at DSD128 and DSD256 changed with dsd-upsample 0.5.0 and the sizes did not, so the files' time
/// moves one step past the plain file's; DSD512's does not. No folder is older than what it shows, and a
/// mount without the view, or with DSD512 only, shows the times it always did.
#[test]
fn the_times_of_the_view_files_move_with_their_bytes() {
    use sacdfs::ident::FILLED_STEP;
    use sacdfs::tree::{Node, ROOT};
    use sacdfs::upsample::cache::{Cache, Limits};
    use sacdfs::upsample::{EngineRenderer, Setup};
    let dir = tempfile::tempdir().unwrap();
    let case = cases().into_iter().find(|c| c["id"] == "dsd-stereo-mch-2048").unwrap();
    // A folder with the image in it: the time of a root made from an image file alone follows nothing.
    let lib = dir.path().join("lib");
    std::fs::create_dir(&lib).unwrap();
    std::fs::copy(image(&case), lib.join("disc.iso")).unwrap();
    let tree = |mults: &[u32]| {
        let name = format!("cache-{mults:?}").replace([',', ' '], "-");
        let setup = (!mults.is_empty()).then(|| {
            let renderer = Arc::new(EngineRenderer { engine: Arc::new(Engine::new(1, 1 << 20).unwrap()) });
            let cache =
                Cache::open(&dir.path().join(name), Limits::new(1 << 30, 0), READ_WAIT, 1, renderer).unwrap();
            Arc::new(Setup { mults: mults.to_vec(), cache })
        });
        Tree::new(SourceDir::scan(&lib).unwrap()).with_upsample(setup)
    };
    let top = |t: &Tree| t.children(ROOT).unwrap()[0].ino;
    let time = |t: &Tree, ino: u64| t.mtime(&t.get(ino).unwrap());
    let plain = tree(&[]);
    let plain_file = child(&plain, top(&plain), "Stereo");
    let plain_file = plain.children(plain_file.ino).unwrap()[0].clone();
    let t0 = time(&plain, plain_file.ino);
    let all = tree(&[128, 256, 512]);
    for (mult, moved) in [(128, FILLED_STEP), (256, FILLED_STEP), (512, std::time::Duration::ZERO)] {
        let folder = child(&all, top(&all), &format!("Stereo [DSD{mult}]"));
        let file = all.children(folder.ino).unwrap()[0].clone();
        assert!(matches!(&*all.get(file.ino).unwrap(), Node::Up(_)));
        assert_eq!(time(&all, file.ino), t0 + moved, "DSD{mult}");
        for above in [folder.ino, top(&all), ROOT] {
            assert!(time(&all, above) >= t0 + moved, "DSD{mult}: a folder older than its file");
        }
    }
    let only512 = tree(&[512]);
    for t in [&all, &only512] {
        let f = child(t, top(t), "Stereo");
        assert_eq!(time(t, t.children(f.ino).unwrap()[0].ino), t0, "a plain file's time");
    }
    for ino in [ROOT, top(&plain)] {
        assert_eq!(time(&only512, ino), time(&plain, ino), "a folder's time");
    }
}

/// The step of the view's files is seen whatever is the newest thing in the folder: the image, the folder
/// itself, or a metadata sidecar (tags are often written long after the image), and with WAV files shown too,
/// whose own times are later. Each file and folder is compared with a mount without the view, which shows
/// the times of 0.12.5.
#[test]
fn a_newer_sidecar_or_folder_does_not_hide_the_step_of_the_view_files() {
    use sacdfs::ident::FILLED_STEP;
    use sacdfs::tree::{Node, Output, ROOT};
    use sacdfs::upsample::cache::{Cache, Limits};
    use sacdfs::upsample::{EngineRenderer, Setup};
    use std::time::{Duration, SystemTime};
    let dir = tempfile::tempdir().unwrap();
    let case = cases().into_iter().find(|c| c["id"] == "dsd-stereo-mch-2048").unwrap();
    let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    let newer = old + Duration::from_secs(10_000_000);
    let set = |p: &std::path::Path, t| std::fs::File::open(p).unwrap().set_modified(t).unwrap();
    let engine = Arc::new(Engine::new(1, 1 << 20).unwrap());
    for newest in ["image", "folder", "sidecar"] {
        let lib = dir.path().join(newest);
        std::fs::create_dir(&lib).unwrap();
        let iso = lib.join("disc.iso");
        std::fs::copy(image(&case), &iso).unwrap();
        set(&iso, old);
        if newest == "sidecar" {
            let xml = lib.join("disc.xml");
            let id = sacdfs::sidecar_tags::toc_id(&iso).unwrap();
            let meta = r#"<track id="0"><meta name="genre" value="Jazz"/></track>"#;
            let store = format!(r#"<root><store id="{id}" type="SACD" version="1.2">{meta}</store></root>"#);
            std::fs::write(&xml, store).unwrap();
            set(&xml, newer);
        }
        set(&lib, if newest == "folder" { newer } else { old });
        for (kind, output) in [("dsf", Output::dsf_only()), ("dsf+wav", Output::default())] {
            let tree = |mults: &[u32]| {
                let setup = (!mults.is_empty()).then(|| {
                    let renderer = Arc::new(EngineRenderer { engine: engine.clone() });
                    let cache = dir.path().join(format!("cache-{newest}-{kind}-{}", mults.len()));
                    let cache = Cache::open(&cache, Limits::new(1 << 30, 0), READ_WAIT, 1, renderer).unwrap();
                    Arc::new(Setup { mults: mults.to_vec(), cache })
                });
                Tree::with_options(SourceDir::scan(&lib).unwrap(), Default::default(), output)
                    .with_upsample(setup)
            };
            let time = |t: &Tree, ino: u64| t.mtime(&t.get(ino).unwrap());
            // The DSF file in `folder` of the image, and the times of it and of every folder above it.
            let times = |t: &Tree, folder: &str| {
                let top = t.children(ROOT).unwrap()[0].ino;
                let folder = child(t, top, folder).ino;
                let files = t.children(folder).unwrap();
                let file = files.iter().find(|e| e.name.to_string_lossy().ends_with(".dsf")).unwrap().ino;
                let tagged = match &*t.get(file).unwrap() {
                    Node::File(f) => f.tags.is_some(),
                    Node::Up(u) => u.plain.tags.is_some(),
                    _ => panic!("not a track file"),
                };
                assert_eq!(tagged, newest == "sidecar");
                (time(t, file), [folder, top, ROOT].map(|i| time(t, i)))
            };
            let (file, folders) = times(&tree(&[]), "Stereo");
            if newest == "sidecar" {
                assert_eq!(file, newer, "the sidecar's time is the newest");
            }
            let all = tree(&[128, 256, 512]);
            let only512 = tree(&[512]);
            for (t, mult, moved, above) in [
                (&all, 128, FILLED_STEP, FILLED_STEP),
                (&all, 256, FILLED_STEP, FILLED_STEP),
                (&all, 512, Duration::ZERO, FILLED_STEP),
                (&only512, 512, Duration::ZERO, Duration::ZERO),
            ] {
                let what = format!("newest: {newest}, {kind}, DSD{mult}");
                let (f, d) = times(t, &format!("Stereo [DSD{mult}]"));
                assert_eq!(f, file + moved, "{what}");
                assert_eq!(d, folders.map(|d| d + above), "{what}: the folders");
                assert!(d.iter().all(|d| *d >= f), "{what}: a folder older than its file");
                assert_eq!(times(t, "Stereo").0, file, "{what}: the plain file");
            }
        }
    }
}

/// A cache folder with a finished file of the engine before (0.12.5: dsd-upsample 0.3.1): the new version
/// has another key for the same track, renders its own file and serves only that. The old file is a file
/// like any other to the cache and goes when the room is needed.
#[test]
fn a_file_of_the_old_engine_is_never_served() {
    use sacdfs::upsample::cache::{Cache, Limits, View};
    use sacdfs::upsample::{ENGINE_PIN, EngineRenderer, key, key_for};
    const OLD_PIN: &str = "dsd-upsample 0.3.1 99c03b5b";
    let dir = tempfile::tempdir().unwrap();
    let cache_dir = dir.path().join("cache");
    let engine = Arc::new(Engine::new(1, 1 << 20).unwrap());
    let case = cases().into_iter().find(|c| c["id"] == "dsd-stereo-mch-2048").unwrap();
    let tree = Tree::new(SourceDir::scan(&image(&case)).unwrap());
    let (path, file) = tree.all_files().into_iter().find(|(_, f)| f.format() == Format::Dsf).unwrap();
    for mult in upsample::MULTS {
        let plan = Arc::new(Plan::new(&file, mult).unwrap());
        let (old_key, new_key) = (key_for(OLD_PIN, &file, &plan), key(&file, &plan));
        assert_eq!(new_key, key_for(ENGINE_PIN, &file, &plan));
        assert_ne!(old_key, new_key);
        // What the old version left: the right size, header and tag, other audio, and its valid digest.
        let mut old = vec![0x69u8; plan.size as usize];
        old[..92].copy_from_slice(&plan.header);
        old[plan.data_end as usize..].copy_from_slice(&plan.tag.to_vec());
        let sum: String = {
            use sha2::{Digest, Sha256};
            Sha256::digest(&old).iter().map(|b| format!("{b:02x}")).collect()
        };
        let open = |cap| {
            let renderer = Arc::new(EngineRenderer { engine: engine.clone() });
            Cache::open(&cache_dir, Limits::new(cap, 0), READ_WAIT, 1, renderer).unwrap()
        };
        open(1 << 30).close(); // makes the folder
        for (suffix, bytes) in [("dsf", &old[..]), ("sum", sum.as_bytes())] {
            let p = cache_dir.join(format!("{old_key}.{suffix}"));
            std::fs::write(&p, bytes).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        let view = |key: &str| View {
            key: key.to_owned(),
            name: path.display().to_string(),
            plan: plan.clone(),
            source: Some(file.clone()),
        };
        // Room for one file only, so the new one pushes the old one out.
        let cache = open(plan.size);
        // The control: under the old key the old file IS served, so the files above are valid to the cache.
        assert!(cache.read(&view(&old_key), 0, plan.size).unwrap() == old, "DSD{mult}: the control");
        let mut want = Cursor::new(Vec::new());
        upsample::render(&file, &engine, &plan, &mut want, &mut |_, _| true).unwrap();
        let want = want.into_inner();
        // From the middle first, as a seek does, then all of it: every byte is the new engine's.
        let (new, mid) = (view(&new_key), plan.data_end / 2);
        assert!(cache.read(&new, mid, 5000).unwrap() == want[mid as usize..][..5000], "DSD{mult}: a seek");
        assert!(cache.read(&new, 0, plan.size).unwrap() == want, "DSD{mult}: the whole file");
        assert!(want != old);
        // The last byte can be read a moment before the file is finished and the old one pushed out.
        let t = std::time::Instant::now();
        while cache.stats().finished == 0 {
            assert!(t.elapsed() < READ_WAIT, "DSD{mult}: never finished");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        cache.close();
        let left: Vec<_> = std::fs::read_dir(&cache_dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert!(!left.iter().any(|n| n.starts_with(&old_key)), "DSD{mult}: the old file stayed: {left:?}");
        std::fs::remove_dir_all(&cache_dir).unwrap();
    }
}

/// Through the cache and the real engine: the whole file, in different read sizes and from two
/// threads at once, equals the engine's file conversion; the finished file is what the next
/// start adopts without rendering.
#[test]
fn the_cache_serves_the_engines_bytes_progressively_and_keeps_them() {
    use sacdfs::upsample::EngineRenderer;
    use sacdfs::upsample::cache::{Cache, View};
    let dir = tempfile::tempdir().unwrap();
    let cache_dir = dir.path().join("cache");
    let engine = Arc::new(Engine::new(2, 1 << 22).unwrap());
    let cache = Cache::open(
        &cache_dir,
        sacdfs::upsample::cache::Limits::new(1 << 30, 0),
        READ_WAIT,
        2,
        Arc::new(EngineRenderer { engine: engine.clone() }),
    )
    .unwrap();
    let mut views = Vec::new();
    for case in cases() {
        // A few cases are enough here: the engine identity over all of them is the test above.
        if !["dsd-stereo-mch-2048", "dst-features-2ch-6ch", "full-text"]
            .contains(&case["id"].as_str().unwrap())
        {
            continue;
        }
        let tree = Tree::new(SourceDir::scan(&image(&case)).unwrap());
        for (path, file) in tree.all_files() {
            if file.format() != Format::Dsf {
                continue;
            }
            let plain = plain_bytes(&engine, &file);
            let plain_path = dir.path().join("plain.dsf");
            std::fs::write(&plain_path, &plain).unwrap();
            for mult in upsample::MULTS {
                let out = dir.path().join("oracle.dsf");
                dsd_upsample::convert_file(&plain_path, &out, &upsample::options(mult)).unwrap();
                let oracle = std::fs::read(&out).unwrap();
                std::fs::remove_file(&out).unwrap();
                let plan = Plan::new(&file, mult).unwrap();
                let key = format!("{:064x}", views.len() + 1);
                views.push((
                    View {
                        key,
                        name: path.display().to_string(),
                        plan: Arc::new(plan),
                        source: Some(file.clone()),
                    },
                    oracle,
                ));
            }
        }
    }
    assert!(views.len() >= 6, "{} views", views.len());
    std::thread::scope(|s| {
        for (i, (v, oracle)) in views.iter().enumerate() {
            let cache = &cache;
            s.spawn(move || {
                let chunk = [1u64 << 20, 4096, 777_777][i % 3];
                // A seek first: a part from the middle is that part of the whole file.
                let mid = v.plan.size / 2 + i as u64;
                let part = cache.read(v, mid, 10_000).unwrap();
                assert!(!part.is_empty() && part[..] == oracle[mid as usize..][..part.len()], "{}", v.name);
                let mut got = Vec::new();
                while (got.len() as u64) < v.plan.size {
                    let d = cache.read(v, got.len() as u64, chunk).unwrap();
                    assert!(!d.is_empty());
                    got.extend_from_slice(&d);
                }
                assert!(got == *oracle, "{}: bytes differ from the engine's file conversion", v.name);
            });
        }
    });
    // Wait for the renames, then a new cache on the same directory renders nothing.
    let t = std::time::Instant::now();
    while std::fs::read_dir(&cache_dir)
        .unwrap()
        .any(|e| e.unwrap().file_name().to_string_lossy().ends_with(".part"))
    {
        assert!(t.elapsed() < std::time::Duration::from_secs(30));
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    cache.close();
    let again = Cache::open(
        &cache_dir,
        sacdfs::upsample::cache::Limits::new(1 << 30, 0),
        std::time::Duration::from_millis(1),
        1,
        Arc::new(EngineRenderer { engine: Arc::new(Engine::new(1, 1 << 20).unwrap()) }),
    )
    .unwrap();
    for (v, oracle) in &views {
        // A wait of 1 ms: only a file that needs no render can be read at all.
        assert!(again.read(v, 0, v.plan.size).unwrap() == *oracle, "{}: adopted file differs", v.name);
    }
}

fn child(tree: &Tree, parent: u64, name: &str) -> sacdfs::tree::Entry {
    tree.children(parent)
        .unwrap_or_else(|| panic!("{parent} has no listing"))
        .iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("{name} not in {parent}"))
        .clone()
}

fn names(tree: &Tree, parent: u64) -> Vec<String> {
    tree.children(parent).unwrap().iter().map(|e| e.name.to_string_lossy().into_owned()).collect()
}

/// The view in the tree: off by default (nothing new, no number changes), and on it shows
/// `Stereo [DSD128]`, `Stereo [DSD256]` and `Stereo [DSD512]` beside the plain folders with the plain DSF names,
/// exact sizes from listing alone, and the engine's bytes.
#[test]
fn the_tree_shows_the_view_only_when_asked_and_serves_the_engines_bytes() {
    use sacdfs::tree::{Node, ROOT};
    use sacdfs::upsample::cache::Cache;
    use sacdfs::upsample::{EngineRenderer, Setup};
    let case = cases().into_iter().find(|c| c["id"] == "dsd-stereo-mch-2048").unwrap();
    let img = image(&case);
    let engine = Arc::new(Engine::new(2, 1 << 22).unwrap());
    let dir = tempfile::tempdir().unwrap();

    let plain = Tree::new(SourceDir::scan(&img).unwrap());
    let cache = Cache::open(
        &dir.path().join("cache"),
        sacdfs::upsample::cache::Limits::new(1 << 30, 0),
        READ_WAIT,
        1,
        Arc::new(EngineRenderer { engine: engine.clone() }),
    )
    .unwrap();
    let setup = Arc::new(Setup { mults: vec![128, 256, 512], cache });
    let with = Tree::new(SourceDir::scan(&img).unwrap()).with_upsample(Some(setup));

    let top = |t: &Tree| t.children(ROOT).unwrap().iter().map(|e| e.ino).next().unwrap();
    let (pi, wi) = (top(&plain), top(&with));
    assert_eq!(pi, wi, "the image's number");
    assert_eq!(names(&plain, pi), ["Stereo", "Multichannel"]);
    assert_eq!(
        names(&with, wi),
        ["Stereo", "Multichannel", "Stereo [DSD128]", "Stereo [DSD256]", "Stereo [DSD512]"]
    );
    // Every plain number is the same with the view on.
    for name in ["Stereo", "Multichannel"] {
        let (a, b) = (child(&plain, pi, name), child(&with, wi, name));
        assert_eq!(a.ino, b.ino, "{name}");
        let (fa, fb) = (plain.children(a.ino).unwrap(), with.children(b.ino).unwrap());
        assert_eq!(
            fa.iter().map(|e| (e.name.clone(), e.ino)).collect::<Vec<_>>(),
            fb.iter().map(|e| (e.name.clone(), e.ino)).collect::<Vec<_>>()
        );
    }
    let dsf_names: Vec<String> =
        names(&with, child(&with, wi, "Stereo").ino).into_iter().filter(|n| n.ends_with(".dsf")).collect();
    assert!(!dsf_names.is_empty());
    for mult in [128u32, 256, 512] {
        let folder = child(&with, wi, &format!("Stereo [DSD{mult}]"));
        assert!(folder.is_dir);
        assert_eq!(names(&with, folder.ino), dsf_names, "DSD{mult}: the plain DSF names, in order");
        for name in &dsf_names {
            let e = child(&with, folder.ino, name);
            assert!(sacdfs::ident::is_up(e.ino));
            let node = with.get(e.ino).unwrap();
            let Node::Up(up) = &*node else { panic!("{name}: not a view file") };
            // The oracle: the engine's file conversion of the plain DSF the plain tree serves.
            let plain_e = child(&plain, child(&plain, pi, "Stereo").ino, name);
            let Some(Node::File(pf)) = plain.get(plain_e.ino).as_deref().map(|n| match n {
                Node::File(f) => Node::File(f.clone()),
                _ => panic!(),
            }) else {
                panic!()
            };
            let plain_path = dir.path().join("plain.dsf");
            std::fs::write(&plain_path, plain_bytes(&engine, &pf)).unwrap();
            let out = dir.path().join("oracle.dsf");
            dsd_upsample::convert_file(&plain_path, &out, &upsample::options(mult)).unwrap();
            let oracle = std::fs::read(&out).unwrap();
            std::fs::remove_file(&out).unwrap();
            assert_eq!(up.plan.size, oracle.len() as u64, "{name}: the size before any render");
            assert_eq!(up.read(0, 92).unwrap(), oracle[..92]);
            assert_eq!(up.read(0, up.plan.size).unwrap(), oracle, "{name} at DSD{mult}");
            // The same file through the tree again: same number, same generation.
            assert_eq!(with.generation(&node), with.generation(&with.get(e.ino).unwrap()));
        }
    }
    // A mount that is not asked for the view has none, whatever else it lists.
    assert!(names(&plain, pi).iter().all(|n| !n.contains("[DSD")));
}

/// The options reach the tree through `serve::build`, as a mount does it: asked for, the folders
/// appear and a read gives the engine's bytes; refused, with the reason, when the cache cannot be
/// used (inside SOURCE; a folder others can enter); not asked for, nothing is added.
#[test]
fn the_options_build_the_view_and_refuse_a_bad_cache() {
    use clap::Parser;
    use sacdfs::serve::{self, Options, Parts};
    use sacdfs::tree::{Node, ROOT};

    #[derive(Parser)]
    struct Cli {
        #[command(flatten)]
        options: Options,
    }
    let case = cases().into_iter().find(|c| c["id"] == "dsd-stereo-mch-2048").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path().canonicalize().unwrap();
    std::fs::set_permissions(&top, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    let source = top.join("music");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::copy(image(&case), source.join("disc.iso")).unwrap();

    let try_build = |args: &[&str]| -> std::io::Result<Arc<Tree>> {
        let o = Cli::try_parse_from(std::iter::once("sacdfs").chain(args.iter().copied())).unwrap().options;
        let pcm = o.check()?;
        let root = o.scan(&source, None)?;
        let sizing = o.sizing(&root);
        let parts = Parts {
            source: &source,
            root,
            pcm,
            sizing: &sizing,
            exclude: None,
            cache_dir: None,
            open_files: (16, 16),
        };
        serve::build(&o, parts).map(|(t, _)| t)
    };
    let names = |t: &Tree| {
        let image = t.children(ROOT).unwrap()[0].ino;
        names(t, image)
    };
    let cache = top.join("cache");
    let cache_arg = format!("--upsample-cache={}", cache.display());
    // On: both rates, in the order given; the cache folder made, mode 0700.
    let tree = try_build(&["--upsample=dsd256,dsd128", &cache_arg, "--upsample-keep-free-gb=0"]).unwrap();
    assert_eq!(names(&tree), ["Stereo", "Multichannel", "Stereo [DSD256]", "Stereo [DSD128]"]);
    assert_eq!(std::fs::metadata(&cache).unwrap().permissions().mode() & 0o777, 0o700);
    // A read of a header starts nothing: no cache file at all.
    let image = tree.children(ROOT).unwrap()[0].ino;
    let folder = child(&tree, image, "Stereo [DSD128]");
    let first = tree.children(folder.ino).unwrap()[0].clone();
    let Some(node) = tree.get(first.ino) else { panic!("{first:?}") };
    let Node::Up(up) = &*node else { panic!("not a view file") };
    assert_eq!(up.read(0, 92).unwrap().len(), 92);
    assert!(std::fs::read_dir(&cache).unwrap().next().is_none(), "a header read made a file");
    tree.close_upsample();
    // Off: nothing added, no cache folder made.
    let other = top.join("never");
    assert_eq!(names(&try_build(&[]).unwrap()), ["Stereo", "Multichannel"]);
    assert!(!other.exists());
    // Refused, before anything is mounted: inside SOURCE, and a folder others can enter.
    let e = try_build(&["--upsample=dsd128", &format!("--upsample-cache={}", source.join("c").display())])
        .unwrap_err();
    assert!(e.to_string().contains("separate folders"), "{e}");
    let open = top.join("open");
    std::fs::create_dir(&open).unwrap();
    std::fs::set_permissions(&open, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let e = try_build(&[
        "--upsample=dsd128",
        &format!("--upsample-cache={}", open.display()),
        "--upsample-keep-free-gb=0",
    ])
    .unwrap_err();
    assert!(e.to_string().contains("mode 0700"), "{e}");
    // No folder to use at all (no seek index folder was given to `build` here): refused with the way out.
    let e = try_build(&["--upsample=dsd128"]).unwrap_err();
    assert!(e.to_string().contains("--upsample-cache DIR"), "{e}");
}

/// The cache key names the engine build: `ENGINE_PIN` must be what `Cargo.lock` builds (name,
/// version, registry checksum), and `Cargo.toml` must pin it exactly, from crates.io.
#[test]
fn the_engine_pin_is_what_the_lock_builds() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let lock = std::fs::read_to_string(root.join("Cargo.lock")).unwrap();
    let block = lock
        .split("[[package]]")
        .find(|b| b.contains("name = \"dsd-upsample\""))
        .expect("dsd-upsample in Cargo.lock");
    let field = |k: &str| {
        block
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{k} = \""))?.strip_suffix('"'))
            .unwrap()
            .to_owned()
    };
    assert_eq!(
        field("source"),
        "registry+https://github.com/rust-lang/crates.io-index",
        "the engine must come from crates.io"
    );
    let pin = format!("dsd-upsample {} {}", field("version"), &field("checksum")[..8]);
    assert_eq!(
        upsample::ENGINE_PIN,
        pin,
        "ENGINE_PIN and Cargo.lock disagree: edit ENGINE_PIN (every cache key then changes, as it must)"
    );
    assert!(!lock.contains("git+"), "a git source in Cargo.lock");
    let toml = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert!(
        toml.contains(&format!("dsd-upsample = \"={}\"", field("version"))),
        "Cargo.toml must pin the engine exactly"
    );
}

/// What a media server's scan does to every file: `stat`, the listing, the header, the tag and the
/// numbers. None of it may start a conversion or even make a file in the cache.
#[test]
fn a_scan_that_reads_headers_and_tags_renders_nothing() {
    use sacdfs::tree::{Node, ROOT};
    use sacdfs::upsample::cache::{Cache, Limits};
    use sacdfs::upsample::{EngineRenderer, Setup};
    let dir = tempfile::tempdir().unwrap();
    let cache_dir = dir.path().join("cache");
    let engine = Arc::new(Engine::new(2, 1 << 22).unwrap());
    let cache = Cache::open(
        &cache_dir,
        Limits::new(1 << 30, 0),
        std::time::Duration::from_millis(50),
        1,
        Arc::new(EngineRenderer { engine }),
    )
    .unwrap();
    let setup = Arc::new(Setup { mults: vec![128, 256], cache });
    let mut seen = 0;
    for case in cases().into_iter().filter(|c| c["expected"]["outcome"] != "reject").take(12) {
        let tree = Tree::new(SourceDir::scan(&image(&case)).unwrap()).with_upsample(Some(setup.clone()));
        let mut stack = vec![ROOT];
        while let Some(d) = stack.pop() {
            for e in tree.children(d).unwrap_or_default().iter() {
                let node = tree.get(e.ino).unwrap();
                let _ = (tree.generation(&node), tree.mtime(&node));
                match &*node {
                    Node::Dir(_) => stack.push(e.ino),
                    Node::Up(u) => {
                        // The size is known; the first bytes and the tag at the end are served.
                        assert!(u.plan.size > 92);
                        assert_eq!(u.read(0, 92).unwrap().len(), 92);
                        let tag = u.read(u.plan.data_end, u.plan.tag.len() as u64 + 10).unwrap();
                        assert_eq!(tag, u.plan.tag.to_vec());
                        seen += 1;
                    }
                    _ => {}
                }
            }
        }
    }
    assert!(seen > 10, "{seen} view files scanned");
    assert!(std::fs::read_dir(&cache_dir).unwrap().next().is_none(), "a scan made a file in the cache");
}

/// The scan case with the real engine: the first 4 KiB of audio of every file of a few images, read
/// once, in order, by one reader who leaves each time. The numbers are printed (renders started,
/// finished, given up, dropped) and the cache must hold only complete files at the end, however
/// many renders were cancelled on the way.
#[test]
fn a_scan_that_reads_4_kib_of_audio_of_every_file_leaves_only_complete_files() {
    use sacdfs::tree::{Node, ROOT};
    use sacdfs::upsample::cache::{Cache, Limits};
    use sacdfs::upsample::{EngineRenderer, Setup};
    let dir = tempfile::tempdir().unwrap();
    let cache_dir = dir.path().join("cache");
    let engine = Arc::new(Engine::new(2, 1 << 22).unwrap());
    let cache = Cache::open(
        &cache_dir,
        Limits::new(1 << 30, 0).with_idle(std::time::Duration::from_millis(200)),
        READ_WAIT,
        1,
        Arc::new(EngineRenderer { engine }),
    )
    .unwrap();
    let setup = Arc::new(Setup { mults: vec![256], cache: cache.clone() });
    let mut read = 0u64;
    let t = std::time::Instant::now();
    for case in cases().into_iter().filter(|c| c["expected"]["outcome"] != "reject").take(12) {
        let tree = Tree::new(SourceDir::scan(&image(&case)).unwrap()).with_upsample(Some(setup.clone()));
        let mut stack = vec![ROOT];
        while let Some(d) = stack.pop() {
            for e in tree.children(d).unwrap_or_default().iter() {
                match &*tree.get(e.ino).unwrap() {
                    Node::Dir(_) => stack.push(e.ino),
                    Node::Up(u) if u.plan.data_end > 92 + 4096 => {
                        assert_eq!(u.read(92, 4096).unwrap().len(), 4096);
                        read += 1;
                    }
                    _ => {}
                }
            }
        }
    }
    let t = t.elapsed();
    // Let the last render finish or be given up, then count.
    let until = std::time::Instant::now();
    while std::fs::read_dir(&cache_dir)
        .unwrap()
        .any(|e| e.unwrap().file_name().to_string_lossy().ends_with(".part"))
    {
        assert!(until.elapsed() < std::time::Duration::from_secs(30));
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let s = cache.stats();
    eprintln!("scan: {read} files read 4 KiB each in {t:?}: {s:?}");
    assert!(read >= 10, "{read} files");
    assert!(s.started <= read, "more renders than files read: {s:?}");
    // Only complete files (each with its digest) are in the cache; nothing partial.
    for e in std::fs::read_dir(&cache_dir).unwrap() {
        let n = e.unwrap().file_name().to_string_lossy().into_owned();
        assert!(n.ends_with(".dsf") || n.ends_with(".sum"), "{n}");
    }
    cache.close();
}

/// Issue 641, the view's half, at the tree level: a view file's node number is made from the image's path,
/// the track and the rate, so replacing the image under the same path gives the SAME number with other
/// bytes and so another real generation. The kernel must be told one fixed generation for it (else it
/// marks the old inode bad and the readers holding it get EIO); NFS handles keep the real one (a handle to
/// bytes that may differ is stale). Every other node's kernel generation is its real one, as before.
#[test]
fn a_view_file_keeps_its_node_number_and_the_kernel_one_generation_when_its_image_is_replaced() {
    use sacdfs::tree::{Node, ROOT};
    use sacdfs::upsample::cache::{Cache, Limits};
    use sacdfs::upsample::{EngineRenderer, Setup};
    let dir = tempfile::tempdir().unwrap();
    let engine = Arc::new(Engine::new(1, 1 << 20).unwrap());
    let make = |id: &str| {
        // The same relative path in two source folders: the same image key, so the same node numbers.
        let src = dir.path().join(id);
        std::fs::create_dir_all(&src).unwrap();
        let case = cases().into_iter().find(|c| c["id"] == id).unwrap();
        std::fs::copy(image(&case), src.join("disc.iso")).unwrap();
        let cache = Cache::open(
            &dir.path().join(format!("cache-{id}")),
            Limits::new(1 << 30, 0),
            READ_WAIT,
            1,
            Arc::new(EngineRenderer { engine: engine.clone() }),
        )
        .unwrap();
        let setup = Arc::new(Setup { mults: vec![128], cache });
        Tree::new(SourceDir::scan(&src).unwrap()).with_upsample(Some(setup))
    };
    let (a, b) = (make("dsd-stereo-mch-2048"), make("dst-features-2ch-6ch"));
    let first = |t: &Tree| {
        let image = t.children(ROOT).unwrap()[0].ino;
        let folder = t
            .children(image)
            .unwrap()
            .iter()
            .find(|e| e.name.to_string_lossy().contains("[DSD128]"))
            .unwrap()
            .clone();
        let mut files = t.children(folder.ino).unwrap().to_vec();
        files.sort_by(|x, y| x.name.cmp(&y.name));
        (image, files[0].ino, t.get(files[0].ino).unwrap())
    };
    let ((ia, fa, na), (ib, fb, nb)) = (first(&a), first(&b));
    assert_eq!(ia, ib, "the image's number is the same under the same path");
    assert!(matches!(&*na, Node::Up(_)) && matches!(&*nb, Node::Up(_)));
    // Track 1 of each: the same node number if the track numbers agree.
    assert_eq!(fa, fb, "a view file's node number does not change with the image's content");
    assert_ne!(a.generation(&na), b.generation(&nb), "the real generations differ: other bytes");
    assert_eq!(
        (a.kernel_generation(&na), b.kernel_generation(&nb)),
        (1, 1),
        "the kernel is told one fixed generation"
    );
    // A track file's kernel generation leaves out its trailer's length (#641), so it equals the real
    // one only where the file has no trailer; directories keep the real one.
    let plain = a.get(ia).unwrap();
    assert_eq!(a.kernel_generation(&plain), a.generation(&plain));
    for (_, f) in a.all_files().into_iter().take(3) {
        let bare = f.size == f.data_end();
        let node = Node::File(f);
        assert_eq!(a.kernel_generation(&node) == a.generation(&node), bare);
    }
}

/// Issue 641 on one WATCHING tree, as a mount holds it: the image under the same path is replaced by
/// another disc and the tree is listed again. The view file of the new listing must be the NEW image's:
/// its size is the new plain file's, never the old one's.
#[test]
fn a_replaced_image_shows_its_new_view_file_in_a_watching_tree() {
    use sacdfs::sidecar::Sidecars;
    use sacdfs::tree::{Node, ROOT};
    use sacdfs::upsample::cache::{Cache, Limits};
    use sacdfs::upsample::{EngineRenderer, Setup};
    let dir = tempfile::tempdir().unwrap();
    let lib = dir.path().canonicalize().unwrap().join("lib");
    std::fs::create_dir_all(&lib).unwrap();
    let engine = Arc::new(Engine::new(1, 1 << 20).unwrap());
    let by_id = |id: &str| image(&cases().into_iter().find(|c| c["id"] == id).unwrap());
    let (old_img, new_img) = (by_id("dsd-stereo-mch-2048"), by_id("dst-features-2ch-6ch"));
    std::fs::copy(&old_img, lib.join("disc.iso")).unwrap();
    let setup = |name: &str| {
        let cache = Cache::open(
            &dir.path().join(name),
            Limits::new(1 << 30, 0),
            READ_WAIT,
            1,
            Arc::new(EngineRenderer { engine: engine.clone() }),
        )
        .unwrap();
        Arc::new(Setup { mults: vec![128], cache })
    };
    let tree = Tree::new(SourceDir::scan(&lib).unwrap())
        .watching(&Sidecars::none())
        .with_refresh(std::time::Duration::ZERO)
        .with_upsample(Some(setup("cache-a")));
    // The first view file of a tree, as a client finds it: through the listings.
    let first = |t: &Tree| -> Option<(u64, std::ffi::OsString, u64)> {
        let image = t.children(ROOT)?.first()?.ino;
        let folder =
            t.children(image)?.iter().find(|e| e.name.to_string_lossy().contains("[DSD128]"))?.clone();
        let mut files = t.children(folder.ino)?.to_vec();
        files.sort_by(|x, y| x.name.cmp(&y.name));
        let f = files.first()?;
        let Node::Up(u) = &*t.get(f.ino)? else { return None };
        Some((f.ino, f.name.clone(), u.plan.size))
    };
    let (ino0, name0, size0) = first(&tree).expect("the old view file");
    // What a tree of the new image alone says: the expected size and name.
    let alone = dir.path().join("alone");
    std::fs::create_dir_all(&alone).unwrap();
    std::fs::copy(&new_img, alone.join("disc.iso")).unwrap();
    let fresh = Tree::new(SourceDir::scan(&alone).unwrap()).with_upsample(Some(setup("cache-b")));
    let (ino1, name1, size1) = first(&fresh).expect("the new view file");
    assert_ne!(size0, size1, "the two images must give different view files for this test");
    assert_eq!(ino0, ino1, "the same node number under the same path");
    // The image is replaced by a rename, as a sync tool does.
    let staged = lib.join("disc.iso.new");
    std::fs::copy(&new_img, &staged).unwrap();
    std::fs::rename(&staged, lib.join("disc.iso")).unwrap();
    let start = std::time::Instant::now();
    let mut last = None;
    while start.elapsed() < std::time::Duration::from_secs(10) {
        tree.sweep();
        last = first(&tree);
        if last.as_ref().is_some_and(|(_, n, sz)| *n == name1 && *sz == size1) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    eprintln!("old: {name0:?} {size0}; new alone: {name1:?} {size1}; the watching tree now: {last:?}");
    assert_eq!(
        last,
        Some((ino1, name1, size1)),
        "the watching tree still shows the old image's view file after the image was replaced"
    );
    // And its BYTES are the new image's: read through the node a new open would get.
    let read = |t: &Tree, ino: u64| -> Vec<u8> {
        let Node::Up(u) = &*t.get(ino).unwrap() else { panic!("not a view file") };
        u.read(0, u.plan.size).unwrap()
    };
    let (new_bytes, want) = (read(&tree, ino1), read(&fresh, ino1));
    assert_eq!(new_bytes.len(), want.len());
    assert!(
        new_bytes == want,
        "the watching tree gives the old image's bytes for the replaced image's view file"
    );
}

/// The same replacement, through the core's own calls as the kernel makes them (lookup, open, read):
/// a view file held open, the image replaced, the listing changed; then a NEW lookup and open of the
/// view file must read the new image's bytes, and the old handle the old bytes or an error.
#[test]
fn a_replaced_image_is_read_anew_through_the_volume() {
    use sacdfs::sidecar::Sidecars;
    use sacdfs::tree::{Node, ROOT};
    use sacdfs::upsample::cache::{Cache, Limits};
    use sacdfs::upsample::{EngineRenderer, Setup};
    use sacdfs::vfs::{Lookup, Volume};
    let dir = tempfile::tempdir().unwrap();
    let lib = dir.path().canonicalize().unwrap().join("lib");
    std::fs::create_dir_all(&lib).unwrap();
    let engine = Arc::new(Engine::new(2, 1 << 22).unwrap());
    let by_id = |id: &str| image(&cases().into_iter().find(|c| c["id"] == id).unwrap());
    let (old_img, new_img) = (by_id("dsd-stereo-mch-2048"), by_id("dst-features-2ch-6ch"));
    std::fs::copy(&old_img, lib.join("disc.iso")).unwrap();
    let setup = |name: &str| {
        let cache = Cache::open(
            &dir.path().join(name),
            Limits::new(1 << 30, 0),
            READ_WAIT,
            1,
            Arc::new(EngineRenderer { engine: engine.clone() }),
        )
        .unwrap();
        Arc::new(Setup { mults: vec![128], cache })
    };
    let tree = Arc::new(
        Tree::new(SourceDir::scan(&lib).unwrap())
            .watching(&Sidecars::none())
            .with_refresh(std::time::Duration::ZERO)
            .with_upsample(Some(setup("cache-a"))),
    );
    let v = Volume::new(tree.clone(), engine.clone(), 4, 1000, 1000).unwrap();
    // The names of the first view file, by listing, and its attributes by lookup.
    let names = |t: &Tree| {
        let image = t.children(ROOT).unwrap()[0].clone();
        let folder = t
            .children(image.ino)
            .unwrap()
            .iter()
            .find(|e| e.name.to_string_lossy().contains("[DSD128]"))
            .unwrap()
            .clone();
        let mut files = t.children(folder.ino).unwrap().to_vec();
        files.sort_by(|x, y| x.name.cmp(&y.name));
        (image.name, folder.name, files[0].name.clone())
    };
    let found =
        |v: &Volume, parent: u64, name: &std::ffi::OsStr| match ask(|r| v.lookup(parent, name, r)).unwrap() {
            Lookup::Found(e) => e,
            Lookup::Missing { .. } => panic!("{name:?} missing"),
        };
    let path = |v: &Volume, (i, f, n): &(std::ffi::OsString, std::ffi::OsString, std::ffi::OsString)| {
        let a = found(v, ROOT, i);
        let b = found(v, a.attr.ino, f);
        found(v, b.attr.ino, n)
    };
    let n0 = names(&tree);
    let e0 = path(&v, &n0);
    let old_bytes = {
        let o = ask(|r| v.open_by(e0.attr.ino, 0, r)).unwrap();
        let b = ask(|r| v.read(e0.attr.ino, o.fh, 0, 1 << 20, r)).unwrap().to_vec();
        (o.fh, b)
    };
    let (held_fh, old_head) = old_bytes;
    assert!(old_head.len() > 92);
    // What the new image alone gives.
    let alone = dir.path().join("alone");
    std::fs::create_dir_all(&alone).unwrap();
    std::fs::copy(&new_img, alone.join("disc.iso")).unwrap();
    let fresh = Arc::new(Tree::new(SourceDir::scan(&alone).unwrap()).with_upsample(Some(setup("cache-b"))));
    let fv = Volume::new(fresh.clone(), engine.clone(), 4, 1000, 1000).unwrap();
    let nf = names(&fresh);
    let ef = path(&fv, &nf);
    let want = {
        let o = ask(|r| fv.open_by(ef.attr.ino, 0, r)).unwrap();
        let mut all = Vec::new();
        loop {
            let b = ask(|r| fv.read(ef.attr.ino, o.fh, all.len() as u64, 1 << 20, r)).unwrap().to_vec();
            if b.is_empty() {
                break;
            }
            all.extend(b);
        }
        all
    };
    // Replace the image, wait until the tree lists the new view file.
    let staged = lib.join("disc.iso.new");
    std::fs::copy(&new_img, &staged).unwrap();
    std::fs::rename(&staged, lib.join("disc.iso")).unwrap();
    let start = std::time::Instant::now();
    let n1 = loop {
        tree.sweep();
        let n = names(&tree);
        let e = path(&v, &n);
        if n.2 == nf.2 && e.attr.size == ef.attr.size {
            break n;
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(20),
            "the listing never changed: {n:?} size {}",
            e.attr.size
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let e1 = path(&v, &n1);
    eprintln!(
        "old ino {} size {}; new ino {} size {}; wanted ino {} size {}",
        e0.attr.ino, e0.attr.size, e1.attr.ino, e1.attr.size, ef.attr.ino, ef.attr.size
    );
    // A NEW open and a read of everything.
    let o = ask(|r| v.open_by(e1.attr.ino, 0, r)).unwrap();
    let mut got = Vec::new();
    loop {
        let b = ask(|r| v.read(e1.attr.ino, o.fh, got.len() as u64, 1 << 20, r)).unwrap().to_vec();
        if b.is_empty() {
            break;
        }
        got.extend(b);
    }
    eprintln!("new open: {} bytes, wanted {}; caching {:?}", got.len(), want.len(), o.caching);
    assert_eq!(got.len(), want.len(), "a new open reads another length than the new image's file");
    assert!(got == want, "a new open does not read the new image's bytes");
    // The held handle: the old bytes or an error, never the new ones.
    match ask(|r| v.read(e0.attr.ino, held_fh, 0, 1 << 20, r)) {
        Ok(b) => assert_eq!(b.to_vec(), old_head, "the held handle must read its old bytes"),
        Err(e) => eprintln!("the held handle fails with {e:?}: allowed"),
    }
    let _ = Node::Dir; // keep the import used on every path
}
