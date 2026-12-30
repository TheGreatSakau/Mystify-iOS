# Mystify 0.9.11

## What's new

- **Scroll speed, Arabic/RTL & macOS upgrades:**
  - Added a **Scroll speed** slider (`0.5x`–`4x`) under **Settings → Controls** to adjust mouse-wheel scrolling speed across playlists, libraries, and settings (with translations across all 13 languages).
  - Added Arabic text and right-to-left (RTL) layout width support with bundled IBM Plex Sans Arabic fonts, plus Adwaita and Adwaita Light gallery themes (PR #158).
  - Added a native macOS menu bar and double-click title bar zoom following the macOS system setting (PR #162).
- **Discover Weekly, sorting & playlist saved indicators (PR #160):**
  - Fixed Discover Weekly genre and mood filter pills failing with *"Couldn't refresh"* by sending the signal identifier directly without the `enhance` lens.
  - A third click on a track column header now resets sorting back to the original order (newest first for Liked Songs, custom order for playlists).
  - Songs already saved in any of your playlists now display a saved indicator even when not in Liked Songs.
- **Devices, Jam sync & mixed playlists:**
  - Idle Amazon Echo / Alexa speakers and other cloud-linked Connect devices now appear in **Devices** via Spotify's Web API device list, with Web API transfer fallback when waking an idle speaker.
  - Fixed Spotify Jam playback sync when clicking songs: internal/synthetic URIs now fall back to the track URI in Connect state, and clicking songs while controlling a Jam host or remote Connect device routes playback/queueing to that device instead of hijacking local playback.
  - Podcast episodes inside mixed playlists now appear and play alongside songs instead of being skipped.
- **Shortcuts, rate limits & updater reliability:**
  - Fixed the `Shift+L` keybind collision with the bundled Song Sections extension (and prevented `Shift+` / `Ctrl+Shift+` extension shortcuts from colliding with built-in shortcuts).
  - Reduced Spotify HTTP 429 rate limits with `Retry-After` backoff, less aggressive Connect fallback polling (`12s`/`60s` with `120s` cooldown), skipping speculative audio prefetches during PlayPlay cooldown, and gentler background playlist membership scans.
  - Fixed the update prompt / *"Mystify updated"* notice re-appearing after updating by persisting `last-version` immediately on display, clearing offered updates on install, releasing the single-instance mutex before runtime shutdown, and retargeting stale Windows startup Run entries.

## Downloads

| File | Use it to |
| --- | --- |
| `Mystify-0.9.11-Setup.exe` | Install Mystify on Windows 10 or 11 |
| `Mystify-0.9.11-Portable.exe` | Run Mystify without installing |
| `SHA256SUMS.txt` | Check the SHA-256 hash of each download |

The Windows builds are unsigned. Compare the SHA-256 hash of your download with its entry in `SHA256SUMS.txt` before running it.
