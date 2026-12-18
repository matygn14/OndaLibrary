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
| pyrekordbox | https://github.com/dylanljones/pyrekordbox | MIT | Reference documentation for Rekordbox ANLZ format (https://pyrekordbox.readthedocs.io/en/latest/formats/anlz.html), `master.db`, XML, and My-Settings |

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