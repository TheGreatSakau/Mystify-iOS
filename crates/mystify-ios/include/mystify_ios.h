#ifndef MYSTIFY_IOS_H
#define MYSTIFY_IOS_H

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/// Initializes the Rust runtime, sets data/cache directories if provided,
/// and restores any saved Spotify session.
bool mystify_init(const char *data_dir_override);

/// Returns true if a session is active and the player is ready.
bool mystify_is_logged_in(void);

/// Starts Spotify OAuth 2.0 Device Authorization flow.
/// Returns a JSON string:
///   { "ok": true, "device_code": "...", "user_code": "...", "verification_uri": "...", "verification_uri_complete": "...", "interval": 5 }
/// or { "ok": false, "error": "..." }.
/// Caller must free with mystify_free_string().
char *mystify_start_login(void);

/// Polls the Spotify token endpoint once for a pending device code.
/// Returns a JSON string:
///   { "status": "pending" | "slow_down" | "approved" | "expired" | "denied" | "error", "error": "..." }
/// Caller must free with mystify_free_string().
char *mystify_poll_login(const char *device_code);

/// Signs out and stops the player.
void mystify_logout(void);

/// Searches Spotify for tracks matching `query`.
/// Returns JSON: { "ok": true, "tracks": [ ... ] } or { "ok": false, "error": "..." }.
/// Caller must free with mystify_free_string().
char *mystify_search(const char *query);

/// Loads Spotify Home feed sections & cards.
/// Returns JSON: { "ok": true, "sections": [ ... ] } or { "ok": false, "error": "..." }.
/// Caller must free with mystify_free_string().
char *mystify_home(void);

/// Plays a track serialized as JSON (matching the objects in `tracks`).
bool mystify_play_track_json(const char *track_json);

/// Plays a list of tracks (JSON array) starting at `start_index`.
bool mystify_play_context_json(const char *label, const char *uri, const char *tracks_json, uintptr_t start_index);

void mystify_toggle_pause(void);
void mystify_next(void);
void mystify_previous(void);
void mystify_seek_ms(uint64_t ms);
void mystify_set_volume(float volume);

/// Returns a JSON snapshot of the current player state.
/// Caller must free with mystify_free_string().
char *mystify_player_state(void);

/// Frees a string allocated by mystify-ios.
void mystify_free_string(char *ptr);

#ifdef __cplusplus
}
#endif

#endif /* MYSTIFY_IOS_H */
