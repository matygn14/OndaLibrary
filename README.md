# OndaLibrary

Cross-platform DJ library manager & exporter — prepare your music library for USB drives or other DJ software (Rekordbox, Serato, Traktor, Engine DJ).

**Not a live mixing/performance app** — no real-time deck controls, crossfader, or audio output needed for core workflow. Audio engine is only for offline analysis (BPM, key, loudness, beatgrid) and preview playback.

## Stack

| Layer | Tech | Purpose |
|-------|------|---------|
| **Frontend** | React 19 + TypeScript + Vite | UI, library browser, track grid, export dialogs |
| **Backend (Rust)** | Tauri 2 (Rust 2024 edition) | Commands, library, analysis, export |
| **Audio Decode** | `symphonia` | MP3/FLAC/OGG/AAC/MP4/WAV decoding (for analysis + preview) |
| **Audio Resample** | `rubato` | Sample rate conversion for analysis |
| **Preview Playback** | `cpal` + `symphonia` | Optional: simple preview (play/pause/seek), no mixing |
| **Database** | `rusqlite` (SQLite) | Track metadata, playlists, cues, analysis cache, export jobs |
| **Analysis** | Custom (Rayon + mezzanine) | BPM, beat grid, key, loudness (LUFS) |
| **Export** | Custom writers | Rekordbox XML, Serato crate, Traktor NML, Engine DJ, USB folder structure |
| **IPC** | Tauri commands | UI ↔ Rust, **UI never touches audio** |

## Quick Start

```bash
# Install dependencies
npm install

# Dev server (frontend only)
npm run dev

# Tauri dev (Rust + frontend)
npm run tauri dev

# Build for current platform
npm run tauri build
```

## Documentation

- [CLAUDE.md](CLAUDE.md) — Project conventions, architecture, commands, CI matrix
- [ARCHITECTURE.md](ARCHITECTURE.md) — Detailed src-tauri module architecture
- [STAGE1_PLAN.md](STAGE1_PLAN.md) — Step-by-step Stage 1 implementation plan
- [External References](docs/REFERENCES.md) — Third-party sources and attributions
- [License](LICENSE) — GPL-3.0-or-later

## License

GPL-3.0-or-later — see [LICENSE](LICENSE) for details.