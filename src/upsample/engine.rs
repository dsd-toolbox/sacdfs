// SPDX-License-Identifier: GPL-3.0-or-later

//! The part of the upsampled view that runs the engine (Linux x86_64 and aarch64, the engine's platform
//! at 0.1.0).

//! **What the engine is given:** only the plain DSF that sacdfs makes itself (`PlainDsf` below, read
//! by the engine's DSF reader). The engine's other readers (FLAC through claxon, WAV, DFF) are
//! compiled in with it but never fed anything from SOURCE or from an image.

use std::io::{self, Read, Seek, SeekFrom, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use dsd_upsample::dsd2pcm::dsf::{DsfReader, DsfWriter};
use dsd_upsample::dsd2pcm::{self, prodash};
use dsd_upsample::modulator::InputBound;
use dsd_upsample::{DEFAULT_INPUT_LIMIT, DsdWrite, Input, ModulatorKind, Options, Output};

use super::{Error, Plan, cache};
use crate::disc::ReadError;
use crate::engine::Engine;
use crate::track::{Reader, TrackFile};

fn engine_error(e: dsd_upsample::Error) -> Error {
    if dsd_upsample::is_cancelled(&e) { Error::Cancelled } else { Error::Engine(e.to_string()) }
}

/// The plain DSF as a file: `Read + Seek` over a track's [`Reader`], what the engine's DSF
/// reader opens.
struct PlainDsf {
    reader: Reader,
    engine: Arc<Engine>,
    size: u64,
    pos: u64,
}

impl Read for PlainDsf {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.size || buf.is_empty() {
            return Ok(0);
        }
        let want = (buf.len() as u64).min(self.size - self.pos);
        let (data, _) = self.reader.read(&self.engine, self.pos, want).map_err(|e| match e {
            ReadError::Io(e) => e,
            ReadError::Engine(e) => io::Error::other(e.to_string()),
        })?;
        let n = data.len().min(buf.len());
        buf[..n].copy_from_slice(&data[..n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for PlainDsf {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let p = match to {
            SeekFrom::Start(p) => Some(p),
            SeekFrom::End(d) => self.size.checked_add_signed(d),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
        };
        self.pos = p.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "seek before the start"))?;
        Ok(self.pos)
    }
}

/// The engine's DSF writer, which also calls `progress(done, total)` after every chunk the engine
/// writes and sets `cancel` when it returns `false`; the engine reads the flag right after the chunk.
/// *Why not the engine's own progress:* it must be `Send + Sync`, and the callback is neither.
struct Reporting<'a, W: Write + Seek> {
    writer: DsfWriter<W>,
    progress: &'a mut dyn FnMut(u64, u64) -> bool,
    cancel: &'a AtomicBool,
    done: u64,
    total: u64,
}

impl<W: Write + Seek> DsdWrite for Reporting<'_, W> {
    fn write_bytes(&mut self, data: &[Vec<u8>]) -> dsd2pcm::Result<()> {
        self.writer.write_bytes(data)?;
        let bytes = data.first().map_or(0, Vec::len) as u64;
        self.done = self.done.saturating_add(bytes.saturating_mul(8)).min(self.total);
        if !(self.progress)(self.done, self.total) {
            self.cancel.store(true, Ordering::Relaxed);
        }
        Ok(())
    }

    fn finish(&mut self, samples: u64) -> dsd2pcm::Result<()> {
        self.writer.finish(samples)
    }
}

/// Renders `file` at `plan.mult` into `sink` (a seekable writer: the engine's DSF writer patches
/// the header at the end). `progress(done, total)` is called as output is written and returns
/// `false` to cancel. Returns the engine's report: its counters (limited, clipped, resets) are
/// for the caller to log.
pub fn render<W: Write + Seek>(
    file: &Arc<TrackFile>,
    engine: &Arc<Engine>,
    plan: &Plan,
    sink: W,
    progress: &mut dyn FnMut(u64, u64) -> bool,
) -> Result<dsd_upsample::Report, Error> {
    let source =
        PlainDsf { reader: Reader::new(file.clone()), engine: engine.clone(), size: file.size, pos: 0 };
    let dsf = DsfReader::new(std::io::BufReader::with_capacity(1 << 20, source))
        .map_err(|e| engine_error(e.into()))?;
    let rate = 44_100 * plan.mult;
    let ctype = dsd_upsample::DsdRead::channel_type(&dsf);
    let meta = dsd_upsample::DsdRead::metadata(&dsf).map(<[u8]>::to_vec);
    let mut writer = DsfWriter::new(sink, plan.channels, rate, ctype).map_err(|e| engine_error(e.into()))?;
    writer.set_metadata(meta);
    let cancel = AtomicBool::new(false);
    let mut writer = Reporting { writer, progress, cancel: &cancel, done: 0, total: plan.out_samples };
    // The settings are built in one place: `options()`.
    let report = dsd_upsample::convert_with(
        Input::Dsd(Box::new(dsf)),
        &mut writer,
        &options(plan.mult),
        &mut prodash::progress::Discard,
        &cancel,
    )
    .map_err(engine_error)?;
    Ok(report)
}

/// The engine options of a render: what the `dsd-upsample` command uses by default at this rate. At
/// DSD128 and DSD256 that is a modulator made for the rate, with the soft input bound it needs to stay
/// stable on any input; the library's own default is the older order 6, which the command still uses at
/// DSD512. A test pins this; a change here needs a new [`super::VIEW_VERSION`] or engine, so that no cache
/// serves the files of the old settings, and a step in `ident::up_changes`, which moves the files' time.
pub fn options(mult: u32) -> Options {
    let mut o = Options::new(Output::Dsd { mult });
    let modulator = match mult {
        128 => ModulatorKind::CrfbDsd128H144,
        256 => ModulatorKind::CrfbDsd256H140,
        _ => return o,
    };
    o.modulator = modulator;
    o.input_bound = InputBound::default_soft(mult, DEFAULT_INPUT_LIMIT);
    o
}

/// The production [`cache::Renderer`]: the engine, on the view's plain DSF. A render in which a
/// modulator reset is a failure (nothing is kept), and its counters are logged either way.
#[derive(Debug)]
pub struct EngineRenderer {
    pub engine: Arc<Engine>,
}

impl cache::Renderer for EngineRenderer {
    fn render(
        &self,
        view: &cache::View,
        sink: &mut dyn cache::WriteSeek,
        progress: &mut dyn FnMut(u64, u64) -> bool,
    ) -> Result<String, Error> {
        let file = view.source.as_ref().ok_or_else(|| Error::Source("no source track".into()))?;
        let report = render(file, &self.engine, &view.plan, sink, progress)?;
        let mut total = dsd_upsample::modulator::Counters::default();
        for c in &report.counters {
            total.add(c);
        }
        let info = format!("limited {}, clipped {}, resets {}", total.limited, total.clipped, total.resets);
        if total.resets > 0 {
            return Err(Error::Source(format!("the modulator reset ({info})")));
        }
        Ok(info)
    }
}
