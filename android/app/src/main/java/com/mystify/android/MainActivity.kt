package com.mystify.android

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

data class AndroidTrack(
    val uri: String,
    val title: String,
    val artistNames: String,
    val rawJson: String
)

data class PlayerUiState(
    val loggedIn: Boolean = false,
    val playing: Boolean = false,
    val title: String = "",
    val artistNames: String = "",
    val positionMs: Long = 0,
    val durationMs: Long = 0
)

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val dataDir = filesDir.absolutePath

        setContent {
            MaterialTheme(colorScheme = darkColorScheme()) {
                Surface(modifier = Modifier.fillMaxSize()) {
                    MystifyAppScreen(dataDir = dataDir)
                }
            }
        }
    }
}

@Composable
fun MystifyAppScreen(dataDir: String) {
    var ready by remember { mutableStateOf(false) }
    var initError by remember { mutableStateOf<String?>(null) }
    var loggedIn by remember { mutableStateOf(false) }
    var playerState by remember { mutableStateOf(PlayerUiState()) }

    LaunchedEffect(dataDir) {
        val result = withContext(Dispatchers.IO) {
            if (!MystifyBridge.ensureLoaded()) {
                Result.failure<Boolean>(UnsatisfiedLinkError(MystifyBridge.loadError ?: "Failed to load native library"))
            } else {
                runCatching { MystifyBridge.nativeInit(dataDir) }
            }
        }
        result.onSuccess { isLi ->
            loggedIn = isLi
            playerState = PlayerUiState(loggedIn = isLi)
            ready = true
        }.onFailure { err ->
            initError = err.message ?: err.toString()
        }
    }

    LaunchedEffect(ready, loggedIn) {
        if (!ready) return@LaunchedEffect
        while (true) {
            val raw = withContext(Dispatchers.IO) {
                runCatching { MystifyBridge.nativePlayerState() }.getOrNull()
            }
            if (raw != null) {
                runCatching {
                    val obj = JSONObject(raw)
                    val isLi = obj.optBoolean("logged_in", false)
                    val now = obj.optJSONObject("now_playing")
                    loggedIn = isLi
                    playerState = PlayerUiState(
                        loggedIn = isLi,
                        playing = obj.optBoolean("playing", false),
                        title = now?.optString("title", "") ?: "",
                        artistNames = now?.optString("artist_names", "") ?: "",
                        positionMs = obj.optLong("position_ms", 0),
                        durationMs = obj.optLong("duration_ms", 0)
                    )
                }
            }
            delay(400)
        }
    }

    if (initError != null) {
        Column(
            modifier = Modifier.fillMaxSize().padding(24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center
        ) {
            Text("Mystify failed to start", style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold)
            Spacer(Modifier.height(12.dp))
            Text(initError!!, color = MaterialTheme.colorScheme.error)
        }
        return
    }

    if (!ready) {
        Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            CircularProgressIndicator()
        }
        return
    }

    if (loggedIn) {
        PlayerScreen(
            playerState = playerState,
            onLogout = {
                MystifyBridge.nativeLogout()
                loggedIn = false
            }
        )
    } else {
        LoginScreen(onLoggedIn = { loggedIn = true })
    }
}

@Composable
fun LoginScreen(onLoggedIn: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var userCode by remember { mutableStateOf<String?>(null) }
    var verifyUrl by remember { mutableStateOf<String?>(null) }
    var statusText by remember { mutableStateOf("Sign in with your Spotify account") }
    var isLoading by remember { mutableStateOf(false) }

    Column(
        modifier = Modifier.fillMaxSize().padding(24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center
    ) {
        Text("Mystify", style = MaterialTheme.typography.headlineLarge, fontWeight = FontWeight.Bold)
        Spacer(Modifier.height(12.dp))
        Text(statusText, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.height(24.dp))

        if (userCode != null) {
            Text(
                userCode!!,
                style = MaterialTheme.typography.headlineMedium,
                fontFamily = FontFamily.Monospace,
                fontWeight = FontWeight.Bold
            )
            Spacer(Modifier.height(16.dp))
            if (verifyUrl != null) {
                Button(onClick = {
                    context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(verifyUrl)))
                }) {
                    Text("Open Spotify Login")
                }
            }
        } else {
            Button(
                enabled = !isLoading,
                onClick = {
                    scope.launch {
                        isLoading = true
                        val startRaw = withContext(Dispatchers.IO) { MystifyBridge.nativeStartLogin() }
                        val startObj = JSONObject(startRaw)
                        if (!startObj.optBoolean("ok", false)) {
                            statusText = startObj.optString("error", "Failed to start login")
                            isLoading = false
                            return@launch
                        }
                        val deviceCode = startObj.getString("device_code")
                        userCode = startObj.optString("user_code")
                        verifyUrl = startObj.optString("verification_uri_complete")
                            .ifEmpty { startObj.optString("verification_uri") }
                        statusText = "Tap 'Open Spotify Login' and approve access"
                        isLoading = false

                        var interval = maxOf(startObj.optLong("interval", 5), 3)
                        while (true) {
                            delay(interval * 1000)
                            val pollRaw = withContext(Dispatchers.IO) {
                                MystifyBridge.nativePollLogin(deviceCode)
                            }
                            val pollObj = JSONObject(pollRaw)
                            when (pollObj.optString("status")) {
                                "approved" -> {
                                    onLoggedIn()
                                    return@launch
                                }
                                "slow_down" -> interval += 5
                                "expired", "denied" -> {
                                    statusText = "Login ${pollObj.optString("status")}. Try again."
                                    userCode = null
                                    return@launch
                                }
                                "error" -> statusText = pollObj.optString("error", "Login error")
                            }
                        }
                    }
                }
            ) {
                Text(if (isLoading) "Starting..." else "Sign in with Spotify")
            }
        }
    }
}

@Composable
fun PlayerScreen(playerState: PlayerUiState, onLogout: () -> Unit) {
    val scope = rememberCoroutineScope()
    var query by remember { mutableStateOf("") }
    var tracks by remember { mutableStateOf<List<AndroidTrack>>(emptyList()) }
    var searching by remember { mutableStateOf(false) }

    Column(modifier = Modifier.fillMaxSize()) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(12.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            OutlinedTextField(
                value = query,
                onValueChange = { query = it },
                placeholder = { Text("Search songs on Spotify") },
                singleLine = true,
                modifier = Modifier.weight(1f)
            )
            Spacer(Modifier.width(8.dp))
            Button(
                enabled = !searching && query.isNotBlank(),
                onClick = {
                    scope.launch {
                        searching = true
                        val raw = withContext(Dispatchers.IO) { MystifyBridge.nativeSearch(query) }
                        val parsed = mutableListOf<AndroidTrack>()
                        runCatching {
                            val obj = JSONObject(raw)
                            if (obj.optBoolean("ok", false)) {
                                val arr = obj.getJSONArray("tracks")
                                for (i in 0 until arr.length()) {
                                    val t = arr.getJSONObject(i)
                                    parsed.add(
                                        AndroidTrack(
                                            uri = t.optString("uri"),
                                            title = t.optString("title", "Unknown"),
                                            artistNames = t.optString("artist_names", ""),
                                            rawJson = t.toString()
                                        )
                                    )
                                }
                            }
                        }
                        tracks = parsed
                        searching = false
                    }
                }
            ) {
                Text("Go")
            }
            IconButton(onClick = onLogout) {
                Icon(Icons.Default.Logout, contentDescription = "Sign Out")
            }
        }

        if (searching) {
            LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
        }

        LazyColumn(modifier = Modifier.weight(1f)) {
            items(tracks, key = { it.uri }) { track ->
                ListItem(
                    headlineContent = {
                        Text(track.title, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    },
                    supportingContent = {
                        Text(track.artistNames, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    },
                    trailingContent = {
                        Icon(Icons.Default.PlayArrow, contentDescription = "Play")
                    },
                    modifier = Modifier.clickable {
                        scope.launch(Dispatchers.IO) {
                            MystifyBridge.nativePlayTrackJson(track.rawJson)
                        }
                    }
                )
            }
        }

        if (playerState.title.isNotEmpty()) {
            Surface(tonalElevation = 4.dp, modifier = Modifier.fillMaxWidth()) {
                Row(
                    modifier = Modifier.padding(12.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            playerState.title,
                            fontWeight = FontWeight.Bold,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                        Text(
                            playerState.artistNames,
                            style = MaterialTheme.typography.bodySmall,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                    }
                    IconButton(onClick = { MystifyBridge.nativePrevious() }) {
                        Icon(Icons.Default.SkipPrevious, contentDescription = "Previous")
                    }
                    IconButton(onClick = { MystifyBridge.nativeTogglePause() }) {
                        Icon(
                            if (playerState.playing) Icons.Default.Pause else Icons.Default.PlayArrow,
                            contentDescription = "Play/Pause"
                        )
                    }
                    IconButton(onClick = { MystifyBridge.nativeNext() }) {
                        Icon(Icons.Default.SkipNext, contentDescription = "Next")
                    }
                }
            }
        }
    }
}
