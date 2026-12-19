# OndaLibrary — DJ Library Manager & Exporter (Tauri + React + Rust)

**Purpose**: Prepare music library for export to USB drives or other DJ software (Rekordbox, Serato, Traktor, Engine DJ). **Not a live mixing/performance app** — no real-time deck controls, crossfader, or audio output needed for core workflow. Audio engine is only for offline analysis (BPM, key, loudness, beatgrid) and preview playback.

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
| **IPC** | Tauri commands (`#[tauri::command]`) | UI ↔ Rust, **UI never touches audio** |

---

## Folder Structure

```
OndaLibrary/
├── CLAUDE.md                 # This file
├── README.md
├── docs/
│   └── REFERENCES.md         # External references log
├── package.json
├── tsconfig.json
├── vite.config.ts
├── src/                      # React frontend
│   ├── main.tsx
│   ├── App.tsx
│   ├── components/           # Reusable UI components
│   ├── pages/                # Page-level components (Library, Playlists, Export, Settings)
│   ├── hooks/                # Custom React hooks (useLibrary, useAnalysis, useExport)
│   ├── store/                # State (Zustand) — UI state only
│   ├── types/                # Shared TypeScript types (mirror Rust)
│   └── utils/
├── src-tauri/
│   ├── Cargo.toml
│   ├── build.rs
│   ├── tauri.conf.json
│   ├── capabilities/
│   ├── src/
│   │   ├── lib.rs            # Tauri entry, command registration
│   │   ├── main.rs           # Binary entry
│   │   ├── audio/            # Audio decode + preview (NOT real-time mixing)
│   │   │   ├── mod.rs
│   │   │   ├── decoder.rs    # Symphonia decoding, format conversion
│   │   │   ├── preview.rs    # Simple CPAL playback (play/pause/seek)
│   │   │   └── asio.rs       # ASIO support (Windows, feature-gated)
│   │   ├── library/          # Track library & persistence
│   │   │   ├── mod.rs
│   │   │   ├── db.rs         # SQLite schema, migrations, connection pool
│   │   │   ├── repository.rs # CRUD for tracks, playlists, cues
│   │   │   ├── scanner.rs    # Folder watch + metadata extraction
│   │   │   └── types.rs      # Track, Playlist, CuePoint, etc.
│   │   ├── analysis/         # Offline audio analysis
│   │   │   ├── mod.rs
│   │   │   ├── bpm.rs        # Beat detection, tempo estimation
│   │   │   ├── key.rs        # Key detection (Krumhansl-Schmuckler)
│   │   │   ├── loudness.rs   # EBU R128 / LUFS
│   │   │   ├── beatgrid.rs   # Beat grid generation, quantization
│   │   │   └── worker.rs     # Rayon thread pool, progress reporting
│   │   ├── export/           # Export to USB / DJ software formats
│   │   │   ├── mod.rs
│   │   │   ├── rekordbox.rs  # Rekordbox XML + USB structure
│   │   │   ├── serato.rs     # Serato crate files
│   │   │   ├── traktor.rs    # Traktor NML
│   │   │   ├── engine.rs     # Engine DJ database
│   │   │   ├── usb.rs        # Generic USB folder structure
│   │   │   └── job.rs        # Export job queue, progress
│   │   ├── commands/         # Tauri command handlers (thin layer)
│   │   │   ├── mod.rs
│   │   │   ├── audio.rs      # preview_play, preview_pause, preview_seek
│   │   │   ├── library.rs    # list_tracks, import_folder, create_playlist
│   │   │   ├── analysis.rs   # analyze_track, get_analysis_status
│   │   │   ├── export.rs     # export_to_usb, export_to_rekordbox, etc.
│   │   │   └── settings.rs   # get/set audio device, sample rate
│   │   └── utils/            # Shared: error types, logging, config
│   └── gen/                  # Tauri-generated bindings (don't edit)
```

---

## Conventions

### Rust (src-tauri)

- **Edition 2024**, `rustfmt` + `clippy` (deny warnings in CI)
- **Audio preview thread** (NOT real-time critical):  
  - Minimal allocations OK (preview is short-lived)  
  - `Mutex` acceptable for config/state (not in hot path)  
  - Use `crossbeam::channel` for decode → preview communication  
- **Analysis threads** (Rayon): CPU-bound, no async, progress via channels
- **Error handling**: `thiserror` for domain errors, `anyhow` in commands
- **Async**: `tokio` for I/O (DB, scanning, export), **never** in analysis worker
- **Feature flags** (Cargo.toml):
  ```toml
  [features]
  default = ["cpal/default"]
  asio = ["cpal/asio"]        # Windows ASIO support (for preview)
  ```
- **Modules**: Public API in `mod.rs`, private implementation in separate files

### TypeScript (src/)

- **Strict mode**, `eslint` + `prettier`
- **Shared types** in `src/types/` mirror Rust structs (use `ts-rs` or manual sync)
- **Commands**: Typed wrappers via `@tauri-apps/api/core.invoke`
- **State**: UI state only (library filters, export progress). Audio/analysis state lives in Rust.

### Database (SQLite via rusqlite)

- **Migrations**: Embedded SQL in `library/db.rs` using `rusqlite_migration`
- **Schema** (core tables):
  ```sql
  tracks (id, path, hash, title, artist, album, genre, bpm, key, duration_ms, sample_rate, channels, bitrate, date_added, date_modified)
  playlists (id, name, parent_id, order_index)
  playlist_tracks (playlist_id, track_id, order_index)
  cue_points (id, track_id, cue_type, position_beats, position_ms, color, label, hotkey)
  analysis (track_id PRIMARY KEY, bpm, key, beatgrid_json, loudness_lufs, analyzed_at)
  export_jobs (id, type, target_path, status, progress, created_at, completed_at)
  ```
- **WAL mode** + `PRAGMA busy_timeout = 5000`

### Audio Preview Invariants

| Invariant | Enforcement |
|-----------|-------------|
| Preview latency < 100ms | Decode ahead, buffer 2-3 seconds |
| No glitches on seek | Flush decoder, restart from seek point |
| Clean stop | Drop CPAL stream, join decode thread |

---

## Commands (Tauri IPC)

| Command | Module | Purpose |
|---------|--------|---------|
| `audio_preview_play` | `commands::audio` | Start preview playback (path + position) |
| `audio_preview_pause` | `commands::audio` | Pause preview |
| `audio_preview_seek` | `commands::audio` | Seek preview position (ms) |
| `audio_get_devices` | `commands::audio` | Enumerate CPAL output devices |
| `audio_set_device` | `commands::audio` | Set preview output device |
| `library_list_tracks` | `commands::library` | Paginated, filterable track list |
| `library_get_track` | `commands::library` | Get single track with cues/analysis |
| `library_import_folder` | `commands::library` | Scan folder + extract metadata |
| `library_create_playlist` | `commands::library` | Create playlist |
| `library_add_to_playlist` | `commands::library` | Add tracks to playlist |
| `library_remove_from_playlist` | `commands::library` | Remove tracks from playlist |
| `library_update_track` | `commands::library` | Update track metadata (cues, tags) |
| `library_delete_track` | `commands::library` | Remove from library (not disk) |
| `analysis_analyze_track` | `commands::analysis` | Spawn analysis job for track |
| `analysis_analyze_batch` | `commands::analysis` | Spawn analysis for multiple tracks |
| `analysis_get_status` | `commands::analysis` | Poll analysis progress |
| `analysis_cancel` | `commands::analysis` | Cancel analysis job |
| `export_to_usb` | `commands::export` | Export playlist/library to USB structure |
| `export_to_rekordbox` | `commands::export` | Export to Rekordbox XML + USB |
| `export_to_serato` | `commands::export` | Export to Serato crate |
| `export_to_traktor` | `commands::export` | Export to Traktor NML |
| `export_to_engine` | `commands::export` | Export to Engine DJ |
| `export_get_jobs` | `commands::export` | List export jobs with progress |
| `settings_get` / `settings_set` | `commands::settings` | Audio device, analysis threads, auto-analyze |

---

## CI / Build Matrix (Stage 1 Target)

| OS | Runner | Rust Toolchain | Features | Artifacts |
|----|--------|----------------|----------|-----------|
| Windows | `windows-latest` | stable | `default` | `.msi`, `.exe` |
| macOS | `macos-latest` | stable | `default` | `.dmg`, `.app` |
| Linux | `ubuntu-latest` | stable | `default` | `.AppImage`, `.deb` |

- **GitHub Actions**: `.github/workflows/ci.yml`
- **Checks**: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test`, `cargo build --release`
- **Frontend**: `npm run lint`, `npm run typecheck`, `npm run build`
- **Release**: `tauri-action` builds all three, signs on macOS/Windows

*Notes:*
- *JACK not needed for preview-only audio; `default` features sufficient on Linux.*
- *The `asio` feature (`cpal/asio`) is opt-in and disabled by default. Enabling it makes `asio-sys` download the proprietary Steinberg ASIO SDK during the build, which is network-dependent and non-deterministic — so CI builds all three platforms with `default` features. Use `npm run tauri build -- --features asio` locally when an ASIO SDK is available.*

---

## Development Workflow

```bash
# Frontend dev server
npm run dev

# Tauri dev (Rust + frontend)
npm run tauri dev

# Build all (release)
npm run tauri build

# Rust-only checks
cd src-tauri && cargo check --all-targets --all-features
cd src-tauri && cargo test --all-features

# Format / lint
cd src-tauri && cargo fmt --all --check
cd src-tauri && cargo clippy --all-targets --all-features -- -D warnings
```

- **Deployment/Git rule**: Luego de cada cambio realizado, se deben subir los cambios a GitHub (commit y push), sin cambiar de versión todavía.

---

## Key Architectural Decisions (ADR Log)

1. **UI never touches audio** → All audio ops are Tauri commands; Rust owns the audio engine.
2. **symphonia for decoding** → Supports all major formats, no FFmpeg dependency, pure Rust.
3. **SQLite (rusqlite)** → Single file, no server, WAL mode handles concurrent reads.
4. **Analysis offline + async** → Rayon thread pool, progress via Tauri events, results cached in DB.
5. **ASIO via feature flag** → Optional, Windows-only, avoids license/dependency issues for non-ASIO users.
6. **Export-first design** → Core workflow is library prep → export to USB/other DJ software formats.

---

## External References

When using information from external research, repos, documents, or projects, add an entry in [`docs/REFERENCES.md`](docs/REFERENCES.md) with:
- **Name** of the resource
- **URL**
- **License**
- **What we used from it**

Link `docs/REFERENCES.md` from the README.

---

## Research & License Rules

- **Project license**: GPL-3.0-or-later.
- **No reverse engineering**: Do not decompile, disassemble, or use code derived from proprietary software.
- **All external sources** go in `docs/REFERENCES.md` with name, URL, license, and what was used.
- **Before copying code** from another project, verify its license is compatible with GPLv3 and record the attribution.
- **Document discovered file formats** in `docs/formats/`.