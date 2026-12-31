//! JNI bridge exposing Mystify's core & player engine to Android/Kotlin.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jfloat, jlong, jstring, JNI_FALSE, JNI_TRUE};
use jni::JNIEnv;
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

fn get_string(env: &mut JNIEnv, s: JString) -> Option<String> {
    env.get_string(&s).ok().map(|js| js.into())
}

fn to_jstring(env: &mut JNIEnv, s: &str) -> jstring {
    env.new_string(s)
        .map(|js| js.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

fn json_jstring<T: Serialize>(env: &mut JNIEnv, value: &T) -> jstring {
    let s = serde_json::to_string(value).unwrap_or_else(|_| "{}".to_string());
    to_jstring(env, &s)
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
pub extern "system" fn Java_com_mystify_android_MystifyBridge_nativeInit(
    mut env: JNIEnv,
    _class: JClass,
    data_dir: JString,
) -> jboolean {
    if let Some(dir) = get_string(&mut env, data_dir).filter(|s| !s.is_empty()) {
        std::env::set_var("MYSTIFY_CACHE", &dir);
        if std::env::var_os("HOME").is_none() {
            std::env::set_var("HOME", &dir);
        }
    }
    let c = ctx();
    if let Some(saved) = AuthSession::saved() {
        activate_session(saved);
        return JNI_TRUE;
    }
    let ok = c.runtime.block_on(async { AuthSession::from_default().await });
    if let Ok(auth) = ok {
        activate_session(auth);
        return JNI_TRUE;
    }
    JNI_FALSE
}

#[no_mangle]
pub extern "system" fn Java_com_mystify_android_MystifyBridge_nativeStartLogin(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let res = ctx()
        .runtime
        .block_on(async { start_device_login(DEFAULT_SCOPES).await });
    match res {
        Ok(code) => json_jstring(
            &mut env,
            &serde_json::json!({
                "ok": true,
                "device_code": code.device_code,
                "user_code": code.user_code,
                "verification_uri": code.verification_uri,
                "verification_uri_complete": code.verification_uri_complete,
                "interval": code.interval,
            }),
        ),
        Err(e) => json_jstring(
            &mut env,
            &serde_json::json!({
                "ok": false,
                "error": e.to_string(),
            }),
        ),
    }
}

#[no_mangle]
pub extern "system" fn Java_com_mystify_android_MystifyBridge_nativePollLogin(
    mut env: JNIEnv,
    _class: JClass,
    device_code: JString,
) -> jstring {
    let Some(code) = get_string(&mut env, device_code) else {
        return json_jstring(
            &mut env,
            &serde_json::json!({ "status": "error", "error": "missing device_code" }),
        );
    };
    let res = ctx()
        .runtime
        .block_on(async { poll_device_token(&code).await });
    match res {
        Ok(DevicePoll::Pending) => {
            json_jstring(&mut env, &serde_json::json!({ "status": "pending" }))
        }
        Ok(DevicePoll::SlowDown) => {
            json_jstring(&mut env, &serde_json::json!({ "status": "slow_down" }))
        }
        Ok(DevicePoll::Expired) => {
            json_jstring(&mut env, &serde_json::json!({ "status": "expired" }))
        }
        Ok(DevicePoll::Denied) => {
            json_jstring(&mut env, &serde_json::json!({ "status": "denied" }))
        }
        Ok(DevicePoll::Approved(stored)) => {
            if let Err(e) = save_stored_session(&stored) {
                return json_jstring(
                    &mut env,
                    &serde_json::json!({ "status": "error", "error": e.to_string() }),
                );
            }
            match ctx()
                .runtime
                .block_on(async { AuthSession::from_default().await })
            {
                Ok(auth) => {
                    activate_session(auth);
                    json_jstring(&mut env, &serde_json::json!({ "status": "approved" }))
                }
                Err(e) => json_jstring(
                    &mut env,
                    &serde_json::json!({ "status": "error", "error": e.to_string() }),
                ),
            }
        }
        Err(e) => json_jstring(
            &mut env,
            &serde_json::json!({ "status": "error", "error": e.to_string() }),
        ),
    }
}

#[no_mangle]
pub extern "system" fn Java_com_mystify_android_MystifyBridge_nativeLogout(
    _env: JNIEnv,
    _class: JClass,
) {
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
pub extern "system" fn Java_com_mystify_android_MystifyBridge_nativeSearch(
    mut env: JNIEnv,
    _class: JClass,
    query: JString,
) -> jstring {
    let Some(q) = get_string(&mut env, query) else {
        return json_jstring(
            &mut env,
            &serde_json::json!({ "ok": false, "error": "empty query" }),
        );
    };
    let Some(auth) = current_session() else {
        return json_jstring(
            &mut env,
            &serde_json::json!({ "ok": false, "error": "not logged in" }),
        );
    };
    let res = ctx().runtime.block_on(async move {
        let pf = Pathfinder::new(ApiClient::from_session(&auth));
        let raw = pf.search_desktop(&q).await?;
        Ok::<_, mystify_core::SpotifyError>(catalog::parse_search(&raw, &q))
    });
    match res {
        Ok(data) => json_jstring(
            &mut env,
            &serde_json::json!({ "ok": true, "tracks": data.tracks }),
        ),
        Err(e) => json_jstring(
            &mut env,
            &serde_json::json!({ "ok": false, "error": e.to_string() }),
        ),
    }
}

#[no_mangle]
pub extern "system" fn Java_com_mystify_android_MystifyBridge_nativePlayTrackJson(
    mut env: JNIEnv,
    _class: JClass,
    track_json: JString,
) -> jboolean {
    let Some(raw) = get_string(&mut env, track_json) else {
        return JNI_FALSE;
    };
    let Ok(track) = serde_json::from_str::<Track>(&raw) else {
        return JNI_FALSE;
    };
    let Some(player) = current_player() else {
        return JNI_FALSE;
    };
    player.play_track(track);
    JNI_TRUE
}

#[no_mangle]
pub extern "system" fn Java_com_mystify_android_MystifyBridge_nativeTogglePause(
    _env: JNIEnv,
    _class: JClass,
) {
    if let Some(p) = current_player() {
        p.toggle_pause();
    }
}

#[no_mangle]
pub extern "system" fn Java_com_mystify_android_MystifyBridge_nativeNext(
    _env: JNIEnv,
    _class: JClass,
) {
    if let Some(p) = current_player() {
        p.next();
    }
}

#[no_mangle]
pub extern "system" fn Java_com_mystify_android_MystifyBridge_nativePrevious(
    _env: JNIEnv,
    _class: JClass,
) {
    if let Some(p) = current_player() {
        p.previous();
    }
}

#[no_mangle]
pub extern "system" fn Java_com_mystify_android_MystifyBridge_nativeSeekMs(
    _env: JNIEnv,
    _class: JClass,
    ms: jlong,
) {
    if let Some(p) = current_player() {
        p.seek_ms(ms.max(0) as u64);
    }
}

#[no_mangle]
pub extern "system" fn Java_com_mystify_android_MystifyBridge_nativeSetVolume(
    _env: JNIEnv,
    _class: JClass,
    vol: jfloat,
) {
    if let Some(p) = current_player() {
        p.set_volume(vol);
    }
}

#[no_mangle]
pub extern "system" fn Java_com_mystify_android_MystifyBridge_nativePlayerState(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let Some(player) = current_player() else {
        return json_jstring(
            &mut env,
            &serde_json::json!({
                "logged_in": false,
                "playing": false,
                "paused": false,
                "position_ms": 0,
                "duration_ms": 0,
            }),
        );
    };
    let s = player.snapshot();
    let now = s.now_playing.as_ref().map(|t| {
        serde_json::json!({
            "uri": t.uri,
            "title": t.title,
            "artist_names": t.artist_names,
            "duration_ms": t.duration_ms,
        })
    });
    json_jstring(
        &mut env,
        &serde_json::json!({
            "logged_in": true,
            "playing": s.is_playing(),
            "paused": s.paused,
            "position_ms": s.position_ms,
            "duration_ms": s.duration_ms,
            "error": s.error,
            "now_playing": now,
        }),
    )
}
