import Foundation
import AVFoundation
import MediaPlayer

struct MystifyTrack: Identifiable, Codable {
    let uri: String
    let title: String
    let artist_names: String
    let duration_ms: UInt64
    let rawJSON: String

    var id: String { uri }

    enum CodingKeys: String, CodingKey {
        case uri, title, artist_names, duration_ms
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        uri = try c.decode(String.self, forKey: .uri)
        title = try c.decode(String.self, forKey: .title)
        artist_names = (try? c.decode(String.self, forKey: .artist_names)) ?? ""
        duration_ms = (try? c.decode(UInt64.self, forKey: .duration_ms)) ?? 0
        rawJSON = ""
    }

    init(uri: String, title: String, artist_names: String, duration_ms: UInt64, rawJSON: String) {
        self.uri = uri
        self.title = title
        self.artist_names = artist_names
        self.duration_ms = duration_ms
        self.rawJSON = rawJSON
    }
}

struct NowPlayingInfo: Codable {
    let uri: String
    let title: String
    let artist_names: String
    let art_url: String?
    let duration_ms: UInt64
}

struct PlayerSnapshot: Codable {
    let logged_in: Bool
    let playing: Bool
    let paused: Bool
    let audio_loading: Bool
    let position_ms: UInt64
    let duration_ms: UInt64
    let volume: Float?
    let format_label: String?
    let error: String?
    let now_playing: NowPlayingInfo?
}

struct LoginStartResponse: Codable {
    let ok: Bool
    let device_code: String?
    let user_code: String?
    let verification_uri: String?
    let verification_uri_complete: String?
    let interval: UInt64?
    let error: String?
}

struct LoginPollResponse: Codable {
    let status: String
    let error: String?
}

struct HomeCard: Identifiable {
    let uri: String
    let title: String
    let subtitle: String
    let artURL: String?
    let track: MystifyTrack?

    var id: String { uri + title }
}

struct HomeSectionModel: Identifiable {
    let title: String
    let cards: [HomeCard]

    var id: String { title }
}

@MainActor
final class MystifyEngine: ObservableObject {
    @Published var isLoggedIn = false
    @Published var state: PlayerSnapshot?
    @Published var homeSections: [HomeSectionModel] = []
    @Published var isLoadingHome = false
    @Published var searchResults: [MystifyTrack] = []
    @Published var isSearching = false
    @Published var errorMessage: String?

    private var timer: Timer?

    init() {
        configureAudioSession()
        configureRemoteCommands()
        let appSupport = FileManager.default
            .urls(for: .applicationSupportDirectory, in: .userDomainMask)
            .first?
            .path ?? NSHomeDirectory()
        try? FileManager.default.createDirectory(atPath: appSupport, withIntermediateDirectories: true)

        isLoggedIn = appSupport.withCString { mystify_init($0) }
        startPollingState()
    }

    private func configureAudioSession() {
        let session = AVAudioSession.sharedInstance()
        do {
            try session.setCategory(.playback, mode: .default, options: [])
            try session.setActive(true)
        } catch {
            print("AVAudioSession setup error: \(error)")
        }
    }

    private func configureRemoteCommands() {
        let center = MPRemoteCommandCenter.shared()
        center.playCommand.addTarget { _ in
            mystify_toggle_pause()
            return .success
        }
        center.pauseCommand.addTarget { _ in
            mystify_toggle_pause()
            return .success
        }
        center.nextTrackCommand.addTarget { _ in
            mystify_next()
            return .success
        }
        center.previousTrackCommand.addTarget { _ in
            mystify_previous()
            return .success
        }
    }

    private func startPollingState() {
        timer?.invalidate()
        timer = Timer.scheduledTimer(withTimeInterval: 0.35, repeats: true) { [weak self] _ in
            Task { @MainActor in
                self?.refreshState()
            }
        }
    }

    func refreshState() {
        guard let ptr = mystify_player_state() else { return }
        defer { mystify_free_string(ptr) }
        let json = String(cString: ptr)
        if let data = json.data(using: .utf8),
           let snap = try? JSONDecoder().decode(PlayerSnapshot.self, from: data) {
            state = snap
            isLoggedIn = snap.logged_in
            updateLockScreenInfo(snap)
        }
    }

    private func updateLockScreenInfo(_ snap: PlayerSnapshot) {
        guard let now = snap.now_playing else {
            MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
            return
        }
        MPNowPlayingInfoCenter.default().nowPlayingInfo = [
            MPMediaItemPropertyTitle: now.title,
            MPMediaItemPropertyArtist: now.artist_names,
            MPMediaItemPropertyPlaybackDuration: Double(snap.duration_ms) / 1000.0,
            MPNowPlayingInfoPropertyElapsedPlaybackTime: Double(snap.position_ms) / 1000.0,
            MPNowPlayingInfoPropertyPlaybackRate: snap.playing ? 1.0 : 0.0,
        ]
    }

    func startLogin() async -> LoginStartResponse? {
        await Task.detached(priority: .userInitiated) {
            guard let ptr = mystify_start_login() else { return nil }
            defer { mystify_free_string(ptr) }
            let json = String(cString: ptr)
            return json.data(using: .utf8).flatMap {
                try? JSONDecoder().decode(LoginStartResponse.self, from: $0)
            }
        }.value
    }

    func pollLogin(deviceCode: String) async -> LoginPollResponse? {
        await Task.detached(priority: .userInitiated) {
            let ptr = deviceCode.withCString { mystify_poll_login($0) }
            guard let ptr else { return nil }
            defer { mystify_free_string(ptr) }
            let json = String(cString: ptr)
            return json.data(using: .utf8).flatMap {
                try? JSONDecoder().decode(LoginPollResponse.self, from: $0)
            }
        }.value
    }

    func search(_ query: String) {
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        isSearching = true
        errorMessage = nil
        Task.detached(priority: .userInitiated) {
            let ptr = trimmed.withCString { mystify_search($0) }
            guard let ptr else {
                await MainActor.run { self.isSearching = false }
                return
            }
            defer { mystify_free_string(ptr) }
            let json = String(cString: ptr)
            var parsed: [MystifyTrack] = []
            var err: String?
            if let data = json.data(using: .utf8),
               let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
                if let ok = obj["ok"] as? Bool, ok,
                   let tracks = obj["tracks"] as? [[String: Any]] {
                    for item in tracks {
                        if let rawData = try? JSONSerialization.data(withJSONObject: item),
                           let rawStr = String(data: rawData, encoding: .utf8) {
                            let uri = (item["uri"] as? String) ?? ""
                            let title = (item["title"] as? String) ?? "Unknown"
                            let artist = (item["artist_names"] as? String) ?? ""
                            let dur = (item["duration_ms"] as? UInt64) ?? 0
                            parsed.append(MystifyTrack(uri: uri, title: title, artist_names: artist, duration_ms: dur, rawJSON: rawStr))
                        }
                    }
                } else {
                    err = obj["error"] as? String
                }
            }
            await MainActor.run {
                self.searchResults = parsed
                self.errorMessage = err
                self.isSearching = false
            }
        }
    }

    func loadHome() {
        guard !isLoadingHome else { return }
        isLoadingHome = true
        Task.detached(priority: .userInitiated) {
            guard let ptr = mystify_home() else {
                await MainActor.run { self.isLoadingHome = false }
                return
            }
            defer { mystify_free_string(ptr) }
            let json = String(cString: ptr)
            var sections: [HomeSectionModel] = []
            if let data = json.data(using: .utf8),
               let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
               (obj["ok"] as? Bool) == true,
               let rawSections = obj["sections"] as? [[String: Any]] {
                for sec in rawSections {
                    let secTitle = (sec["title"] as? String) ?? ""
                    let rawCards = (sec["cards"] as? [[String: Any]]) ?? []
                    let cards: [HomeCard] = rawCards.compactMap { c in
                        let uri = (c["uri"] as? String) ?? ""
                        let title = (c["title"] as? String) ?? ""
                        let subtitle = (c["subtitle"] as? String) ?? ""
                        let art = (c["art"] as? [String: Any])?["url_large"] as? String
                            ?? (c["art"] as? [String: Any])?["url"] as? String
                        var trackModel: MystifyTrack?
                        if let t = c["track"] as? [String: Any],
                           let tData = try? JSONSerialization.data(withJSONObject: t),
                           let tStr = String(data: tData, encoding: .utf8) {
                            trackModel = MystifyTrack(
                                uri: (t["uri"] as? String) ?? uri,
                                title: (t["title"] as? String) ?? title,
                                artist_names: (t["artist_names"] as? String) ?? subtitle,
                                duration_ms: (t["duration_ms"] as? UInt64) ?? 0,
                                rawJSON: tStr
                            )
                        }
                        return HomeCard(uri: uri, title: title, subtitle: subtitle, artURL: art, track: trackModel)
                    }
                    if !cards.isEmpty {
                        sections.append(HomeSectionModel(title: secTitle, cards: cards))
                    }
                }
            }
            await MainActor.run {
                self.homeSections = sections
                self.isLoadingHome = false
            }
        }
    }

    func playTrack(_ track: MystifyTrack) {
        _ = track.rawJSON.withCString { mystify_play_track_json($0) }
    }

    func togglePause() { mystify_toggle_pause() }
    func next() { mystify_next() }
    func previous() { mystify_previous() }
    func seek(ms: UInt64) { mystify_seek_ms(ms) }
    func logout() {
        mystify_logout()
        isLoggedIn = false
        state = nil
    }
}
