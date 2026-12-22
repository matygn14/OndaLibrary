# External References Log

This file documents all external research, repositories, documents, and projects used in OndaLibrary, along with their licenses and what was borrowed or inspired from them.

---

## Format

| Name | URL | License | What We Used |
|------|-----|---------|--------------|
| *Name of resource* | *Link* | *License* | *Brief description of what was used/referenced* |

---

## References

| Name | URL | License | What We Used |
|------|-----|---------|--------------|
| Tauri | https://tauri.app/ | MIT/Apache-2.0 | Application framework, IPC patterns, build system |
| Symphonia | https://github.com/pdeljanov/Symphonia | MIT | Audio decoding architecture, format support |
| CPAL | https://github.com/RustAudio/cpal | MIT/Apache-2.0 | Cross-platform audio output, device enumeration |
| Rubato | https://github.com/HEnquist/rubato | MIT | Sample rate conversion for analysis |
| Rusqlite | https://github.com/rusqlite/rusqlite | MIT | SQLite bindings, migration patterns |
| Mezzanine | https://github.com/ochafik/mezzanine | MIT | Chroma feature extraction for key detection |
| Rayon | https://github.com/rayon-rs/rayon | MIT/Apache-2.0 | Parallel analysis worker pool |
| Lofty | https://github.com/james7132/lofty | MIT/Apache-2.0 | Audio metadata tag reading |
| Base64 (Rust crate) | https://github.com/djc555/base64 | MIT/Apache-2.0 | Encoding artwork (cover art) images read from file tags into `data:` URIs for storage in the library DB |
| Notify | https://github.com/notify-rs/notify | MIT/Apache-2.0 | Filesystem watching for library scanner |
| Krumhansl-Schmuckler Key Finding Algorithm | https://en.wikipedia.org/wiki/Key_finding_algorithm | Public domain (algorithm) | Key detection implementation reference |
| EBU R128 / ITU-R BS.1770 | https://tech.ebu.ch/loudness | ITU-R standard | Loudness measurement (LUFS) algorithm |
| Rekordbox XML Format | https://github.com/pioneerdj/rekordbox-xml | Proprietary (format spec) | Export format structure (documented format) |
| Serato Crate Format | https://github.com/serato/serato-crate-format | Proprietary (format spec) | Export format structure (documented format) |
| Traktor NML Format | https://www.native-instruments.com/ | Proprietary (format spec) | Export format structure (documented format) |
| Engine DJ Database | https://denondj.com/ | Proprietary (format spec) | Export format structure (documented format) |
| djl-analysis (Rekordbox export analysis docs) | https://djl-analysis.deepsymmetry.org/rekordbox-export-analysis/exports.html | Community documentation (no license) | Reference for Rekordbox `export.pdb` and ANLZ analysis file structure |
| crate-digger (Deep Symmetry) | https://github.com/Deep-Symmetry/crate-digger | See repo (Java/Kaitai specs) | Kaitai specs for `export.pdb` (`rekordbox_pdb.ksy`) and ANLZ files (`rekordbox_anlz.ksy`) — format reference only, no code copied |
| rekordcrate (Holzhaus) | https://github.com/Holzhaus/rekordcrate | MPL-2.0 | Reference for parsing Rekordbox `export.pdb`, ANLZ and `*SETTING.DAT` in Rust; informs our writer design, no code copied |
| recordbox (Adam Sardo) | https://github.com/adamsardo/recordbox | MIT | Rekordbox-style waveform model: fixed **150 buckets/second** density at the finest level (our `WaveformConfig::buckets_for`), and 4th-order Butterworth band splits (two cascaded biquad LP sections, Q=0.707, bilinear transform) for the low/mid/high `BandEnergies`. Design reference from `model/wave.rs` and `export/wave_fit.rs`; no code copied |
| pyrekordbox | https://github.com/dylanljones/pyrekordbox | MIT | Reference documentation for Rekordbox ANLZ format (https://pyrekordbox.readthedocs.io/en/latest/formats/anlz.html), `master.db`, XML, and My-Settings |
| Rekordbox 7.3 manual (waveform display section) | https://cdn.rekordbox.com/files/20261125175011/rekordbox7.3.0_manual_EN.pdf | Proprietary (manual, description only) | Official descriptions of the "Blue", "RGB" and "3-Band" waveform color modes — what we used to drive the color mapping of the full player waveform; no code copied |
| Grasp — Rekordbox waveform study notes | https://grasp.study/courses/b0bafad3-58a4-415d-8743-487db314375e/modules/6ec58123-1d45-4974-8dae-31151c03de78/lessons/368d5e3b-2936-4736-86be-11a8df9e463b | Community study notes (no license) | Study notes explaining how each band of the 3-Band waveform encodes frequency intensity; conceptual reference only, no code copied |
| Deejay Plaza — Color Waveform Rekordbox | https://www.deejayplaza.com/en/articles/color-waveform-rekordbox | Community article (no license) | Article explaining the color logic of Rekordbox's RGB waveform (band intensity → color channel); conceptual reference only, no code copied |
| GreenGo — DJ Waveform Colors (RGB vs 3-Band) | https://greengomusic.com/blog/dj-waveform-colors-rgb-vs-3band-reference-guide.html | Community article (no license) | Comparison of RGB vs 3-Band waveform color conventions (low/mid/high band colors); conceptual reference only, no code copied |
| Deckmatics — Leer waveform DJ | https://deckmatics.com/guides/leer-waveform-dj | Community guide (no license) | Guide on how DJs read waveform intensity/cue points; informed the envelope + band-energy overlay design of the player waveform; no code copied |

---

## How to Add a Reference

When you use information from an external source:

1. Add a row to the table above
2. Include: Name, URL, License, What We Used
3. If code was copied, ensure the license is GPLv3-compatible
4. If a file format was reverse-engineered, note it in `docs/formats/`

---

## License Compatibility Notes

- **MIT / Apache-2.0 / BSD** → Compatible with GPLv3 ✓
- **LGPL** → Compatible with GPLv3 ✓ (with conditions)
- **Proprietary / No license** → NOT compatible — do not copy code, only document formats
- **Public domain algorithms** → OK to implement ✓
- **GPLv3** → Compatible ✓

If unsure about a license, ask before adding.