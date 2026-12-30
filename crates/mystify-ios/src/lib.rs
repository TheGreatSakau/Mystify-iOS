//! C-ABI FFI bridge exposing Mystify's core & player engine to Swift/iOS.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use mystify_core::catalog::{self, Track};
use mystify_core::login::{
    self, poll_device_token, save_stored_session, start_device_login, DevicePoll, DEFAULT_SCOPES,
};
use mystify_core::{ApiClient, AudioCache, AuthSession, Pathfinder};
use mystify_player::Player;
use serde::Serialize;

struct AppContext {
    runtime: tokio::runtime::Runtime,
    cache_dir: Option<PathBuf>,
    session: Mutex<Option<AuthSession>>,
    player: Mutex<Option<Player>>,
}

static CTX: OnceLock<AppContext> = OnceLock::new();

fn ctx() -> &'static AppContext {
    CTX.get_or_init(|| {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");
        AppContext {
            runtime,
            cache_dir: None,
            session: Mutex::new(None),
            player: Mutex::new(None),
        }
    })
}

fn cstr_to_string(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .ok()
        .map(|s| s.to_string())
}

fn to_c_string(s: String) -> *mut c_char {
    CString::new(s)
        .unwrap_or_else(|_| CString::new("{}").expect("valid fallback"))
        .into_raw()
}

fn json_c_string<T: Serialize>(value: &T) -> *mut c_char {
    let s = serde_json::to_string(value).unwrap_or_else(|_| "{}".to_string());
    to_c_string(s)
}

fn activate_session(auth: AuthSession) {
    let c = ctx();
    let cache = match &c.cache_dir {
        Some(dir) => AudioCache::new(dir.join("audio"), 512 * 1024 * 1024),
        None => AudioCache::default_dir(),
    };
    let player = Player::spawn_with(auth.clone(), cache);
    if let Ok(mut slot) = c.session.lock() {
        *slot = Some(auth);
    }
    if let Ok(mut slot) = c.player.lock() {
        *slot = Some(player);
    }
}

fn current_session() -> Option<AuthSession> {
    ctx().session.lock().ok().and_then(|g| g.clone())
}

fn current_player() -> Option<Player> {
    ctx().player.lock().ok().and_then(|g| g.clone())
}

#[no_mangle]
pub extern "C" fn mystify_init(data_dir_override: *const c_char) -> bool {
    if let Some(dir) = cstr_to_string(data_dir_override).filter(|s| !s.is_empty()) {
        std::env::set_var("MYSTIFY_CACHE", &dir);
        if std::env::var_os("HOME").is_none() {
            std::env::set_var("HOME", &dir);
        }
    }
    let c = ctx();
    if let Some(saved) = AuthSession::saved() {
        activate_session(saved);
        return true;
    }
    let ok = c.runtime.block_on(async { AuthSession::from_default().await });
    if let Ok(auth) = ok {
        activate_session(auth);
        return true;
    }
    false
}

#[no_mangle]
pub extern "C" fn mystify_is_logged_in() -> bool {
    current_session().is_some() && current_player().is_some()
}

#[no_mangle]
pub extern "C" fn mystify_start_login() -> *mut c_char {
    let res = ctx()
        .runtime
        .block_on(async { start_device_login(DEFAULT_SCOPES).await });
    match res {
        Ok(code) => json_c_string(&serde_json::json!({
            "ok": true,
            "device_code": code.device_code,
            "user_code": code.user_code,
            "verification_uri": code.verification_uri,
            "verification_uri_complete": code.verification_uri_complete,
            "expires_in": code.expires_in,
            "interval": code.interval,
        })),
        Err(e) => json_c_string(&serde_json::json!({
            "ok": false,
            "error": e.to_string(),
        })),
    }
}

#[no_mangle]
pub extern "C" fn mystify_poll_login(device_code: *const c_char) -> *mut c_char {
    let Some(code) = cstr_to_string(device_code) else {
        return json_c_string(&serde_json::json!({
            "status": "error",
            "error": "missing device_code"
        }));
    };
    let res = ctx()
        .runtime
        .block_on(async { poll_device_token(&code).await });
    match res {
        Ok(DevicePoll::Pending) => json_c_string(&serde_json::json!({ "status": "pending" })),
        Ok(DevicePoll::SlowDown) => json_c_string(&serde_json::json!({ "status": "slow_down" })),
        Ok(DevicePoll::Expired) => json_c_string(&serde_json::json!({ "status": "expired" })),
        Ok(DevicePoll::Denied) => json_c_string(&serde_json::json!({ "status": "denied" })),
        Ok(DevicePoll::Approved(stored)) => {
            if let Err(e) = save_stored_session(&stored) {
                return json_c_string(&serde_json::json!({
                    "status": "error",
                    "error": format!("failed to save session: {e}")
                }));
            }
            match ctx()
                .runtime
                .block_on(async { AuthSession::from_default().await })
            {
                Ok(auth) => {
                    activate_session(auth);
                    json_c_string(&serde_json::json!({ "status": "approved" }))
                }
                Err(e) => json_c_string(&serde_json::json!({
                    "status": "error",
                    "error": e.to_string()
                })),
            }
        }
        Err(e) => json_c_string(&serde_json::json!({
            "status": "error",
            "error": e.to_string()
        })),
    }
}

#[no_mangle]
pub extern "C" fn mystify_logout() {
    if let Some(p) = current_player() {
        p.stop();
    }
    let _ = login::logout();
    if let Ok(mut slot) = ctx().player.lock() {
        *slot = None;
    }
    if let Ok(mut slot) = ctx().session.lock() {
        *slot = None;
    }
}

#[no_mangle]
pub extern "C" fn mystify_search(query: *const c_char) -> *mut c_char {
    let Some(q) = cstr_to_string(query) else {
        return json_c_string(&serde_json::json!({ "ok": false, "error": "empty query" }));
    };
    let Some(auth) = current_session() else {
        return json_c_string(&serde_json::json!({ "ok": false, "error": "not logged in" }));
    };
    let res = ctx().runtime.block_on(async move {
        let pf = Pathfinder::new(ApiClient::from_session(&auth));
        let raw = pf.search_desktop(&q).await?;
        Ok::<_, mystify_core::SpotifyError>(catalog::parse_search(&raw, &q))
    });
    match res {
        Ok(data) => json_c_string(&serde_json::json!({
            "ok": true,
            "tracks": data.tracks,
        })),
        Err(e) => json_c_string(&serde_json::json!({
            "ok": false,
            "error": e.to_string(),
        })),
    }
}

#[no_mangle]
pub extern "C" fn mystify_home() -> *mut c_char {
    let Some(auth) = current_session() else {
        return json_c_string(&serde_json::json!({ "ok": false, "error": "not logged in" }));
    };
    let res = ctx().runtime.block_on(async move {
        let pf = Pathfinder::new(ApiClient::from_session(&auth));
        let raw = pf.home("", "UTC").await?;
        Ok::<_, mystify_core::SpotifyError>(catalog::parse_home(&raw))
    });
    match res {
        Ok(home) => json_c_string(&serde_json::json!({
            "ok": true,
            "sections": home.sections,
        })),
        Err(e) => json_c_string(&serde_json::json!({
            "ok": false,
            "error": e.to_string(),
        })),
    }
}

#[no_mangle]
pub extern "C" fn mystify_play_track_json(track_json: *const c_char) -> bool {
    let Some(raw) = cstr_to_string(track_json) else {
        return false;
    };
    let Ok(track) = serde_json::from_str::<Track>(&raw) else {
        return false;
    };
    let Some(player) = current_player() else {
        return false;
    };
    player.play_track(track);
    true
}

#[no_mangle]
pub extern "C" fn mystify_play_context_json(
    label: *const c_char,
    uri: *const c_char,
    tracks_json: *const c_char,
    start_index: usize,
) -> bool {
    let label = cstr_to_string(label).unwrap_or_default();
    let uri = cstr_to_string(uri).unwrap_or_default();
    let Some(raw) = cstr_to_string(tracks_json) else {
        return false;
    };
    let Ok(tracks) = serde_json::from_str::<Vec<Track>>(&raw) else {
        return false;
    };
    let Some(player) = current_player() else {
        return false;
    };
    player.play_context(label, uri, tracks, start_index);
    true
}

#[no_mangle]
pub extern "C" fn mystify_toggle_pause() {
    if let Some(p) = current_player() {
        p.toggle_pause();
    }
}

#[no_mangle]
pub extern "C" fn mystify_next() {
    if let Some(p) = current_player() {
        p.next();
    }
}

#[no_mangle]
pub extern "C" fn mystify_previous() {
    if let Some(p) = current_player() {
        p.previous();
    }
}

#[no_mangle]
pub extern "C" fn mystify_seek_ms(ms: u64) {
    if let Some(p) = current_player() {
        p.seek_ms(ms);
    }
}

#[no_mangle]
pub extern "C" fn mystify_set_volume(volume: f32) {
    if let Some(p) = current_player() {
        p.set_volume(volume);
    }
}

#[no_mangle]
pub extern "C" fn mystify_player_state() -> *mut c_char {
    let Some(player) = current_player() else {
        return json_c_string(&serde_json::json!({
            "logged_in": false,
            "playing": false,
            "paused": false,
            "audio_loading": false,
            "position_ms": 0,
            "duration_ms": 0,
        }));
    };
    let s = player.snapshot();
    let now = s.now_playing.as_ref().map(|t| {
        serde_json::json!({
            "uri": t.uri,
            "title": t.title,
            "artist_names": t.artist_names,
            "art_url": t.art.best_url(),
            "duration_ms": t.duration_ms,
        })
    });
    json_c_string(&serde_json::json!({
        "logged_in": true,
        "playing": s.is_playing(),
        "paused": s.paused,
        "audio_loading": s.audio_loading,
        "position_ms": s.position_ms,
        "duration_ms": s.duration_ms,
        "volume": s.volume,
        "format_label": s.format_label,
        "error": s.error,
        "now_playing": now,
    }))
}

#[no_mangle]
pub extern "C" fn mystify_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe {
            drop(CString::from_raw(ptr));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_state_when_logged_out_is_valid_json() {
        let ptr = mystify_player_state();
        assert!(!ptr.is_null());
        let json = unsafe { CStr::from_ptr(ptr) }.to_str().unwrap().to_owned();
        mystify_free_string(ptr);

        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["logged_in"], false);
        assert_eq!(v["playing"], false);
    }

    #[test]
    fn free_null_string_is_safe() {
        mystify_free_string(std::ptr::null_mut());
    }
}
