[sacdfs](../../README.md) › [Documentation](../README.md) › [Notes](README.md) › PCM converter history

# PCM converter history

Record of the decision to replace sacdfs's own DSD-to-PCM converter with scarletbook-rs's `scarletbook-pcm` (sacdfs 0.5.3), and of the comparison between the two, kept for maintainers. What the converter does today is on [PCM quality](../pcm-quality.md).

## Why scarletbook-pcm

The decision (2026-11-01): keep scarletbook-rs's clean converter rather
than adopting an existing code base, measure it against sacdfs's own, and switch if it is
within the 15 % offload leeway and meets sacdfs's targets.

- **First measurement (0.5.2):**
  - it was 33 to 46 % slower with the default filter;
  - it missed three targets: the wide filter's stopband edge at 176.4 kHz, the 30 kHz filter's stopband edge, and DSD silence as exact zero.
  - The gaps went upstream as scarletbook-rs#170 to #173.
- **0.5.3 closes all four:**
  - its speed is within 5 % (generic build) and 14 % (x86-64-v3 build) with the default filter, and faster with the others;
  - it meets every target below.
- **So sacdfs's own converter was deleted.** That converter was ported from pysacd, about 1 600 lines.
- *Trade-off:* scarletbook's passband ripple (±0.004 dB) and noise floor (-134 dBFS) are a little worse than those of sacdfs's old converter (±0.00003 dB, -138 dBFS). Both are far inside the targets (the converter's measured figures are listed under Targets and results); no listening test was run. In return the code is maintained once, for sacdfs and pysacd. The WAV files' bytes changed, so their output version moved (`WAV_VERSION` 3: new mtimes and generations, [design](../design.md#file-identity-and-nfs-export)).


## Against the converter it replaced

Both converters were run on the same DSD: synthetic signals, and 60 s from the middle of every area of the five local test discs (7 areas, 2 to 6 channels).

**Residual (old minus new), in 20 Hz-20 kHz:**

| Filter | Real discs | Against the signal | 1 kHz -6 dBFS |
|---|---|---|---|
| 40 kHz | -130 to -95 dBFS | -86 to -72 dB | -79.5 dBFS (a 0.0026 dB level difference) |
| 30 kHz | -130 to -95 dBFS | -86 to -72 dB | -77.1 dBFS (0.0034 dB) |
| wide | -124 to -94 dBFS | -88 to -71 dB | -78.8 dBFS (0.0027 dB) |

- **In the audio band:** the residual is the new converter's ±0.004 dB ripple, more than 70 dB below the signal.
- **Above 20 kHz:** the transition bands differ (for example 40-48 kHz), where DSD's ultrasonic noise is loud. So the full-band residual is larger: -92 to -82 dBFS with the 40 kHz filter, -67 to -42 dBFS with the wide one.
- **Silent channels** of a real 5-channel area are exactly zero in both.
- **Clips:** none with either.


## See also

- [PCM quality](../pcm-quality.md)
- [Design: PCM conversion](../design.md#pcm-conversion)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
