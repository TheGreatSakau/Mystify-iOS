import SwiftUI

struct ContentView: View {
    @EnvironmentObject var engine: MystifyEngine

    var body: some View {
        Group {
            if engine.isLoggedIn {
                MainPlayerView()
            } else {
                LoginView()
            }
        }
    }
}

struct LoginView: View {
    @EnvironmentObject var engine: MystifyEngine
    @Environment(\.openURL) private var openURL

    @State private var userCode: String?
    @State private var verifyURL: URL?
    @State private var statusText = "Sign in with your Spotify account"
    @State private var isLoading = false

    var body: some View {
        VStack(spacing: 24) {
            Spacer()
            Image(systemName: "waveform.circle.fill")
                .font(.system(size: 72))
                .foregroundStyle(.purple)

            Text("Mystify")
                .font(.largeTitle.bold())

            Text(statusText)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .padding(.horizontal)

            if let code = userCode {
                VStack(spacing: 12) {
                    Text(code)
                        .font(.system(size: 32, weight: .bold, design: .monospaced))
                        .padding(.horizontal, 24)
                        .padding(.vertical, 12)
                        .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 12))

                    if let url = verifyURL {
                        Button("Open Spotify Login") {
                            openURL(url)
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(.purple)
                    }
                }
            } else {
                Button {
                    Task { await beginDeviceLogin() }
                } label: {
                    if isLoading {
                        ProgressView()
                            .frame(maxWidth: 220)
                    } else {
                        Text("Sign in with Spotify")
                            .frame(maxWidth: 220)
                    }
                }
                .buttonStyle(.borderedProminent)
                .tint(.purple)
                .disabled(isLoading)
            }
            Spacer()
        }
        .padding()
    }

    private func beginDeviceLogin() async {
        isLoading = true
        defer { isLoading = false }
        guard let res = await engine.startLogin(), res.ok,
              let deviceCode = res.device_code else {
            statusText = "Failed to start login"
            return
        }
        userCode = res.user_code
        if let str = res.verification_uri_complete ?? res.verification_uri {
            verifyURL = URL(string: str)
        }
        statusText = "Tap 'Open Spotify Login' and approve access"

        var interval = max(res.interval ?? 5, 3)
        while !Task.isCancelled {
            try? await Task.sleep(nanoseconds: interval * 1_000_000_000)
            guard let poll = await engine.pollLogin(deviceCode: deviceCode) else { continue }
            switch poll.status {
            case "approved":
                engine.refreshState()
                return
            case "slow_down":
                interval += 5
            case "expired", "denied":
                statusText = "Login \(poll.status). Try again."
                userCode = nil
                return
            case "error":
                statusText = poll.error ?? "Login error"
            default:
                break
            }
        }
    }
}

struct MainPlayerView: View {
    @EnvironmentObject var engine: MystifyEngine
    @State private var query = ""
    @State private var selectedTab = 0

    var body: some View {
        VStack(spacing: 0) {
            TabView(selection: $selectedTab) {
                NavigationStack {
                    ScrollView {
                        if engine.isLoadingHome && engine.homeSections.isEmpty {
                            ProgressView("Loading Home…")
                                .padding(.top, 48)
                        } else {
                            LazyVStack(alignment: .leading, spacing: 20) {
                                ForEach(engine.homeSections) { section in
                                    VStack(alignment: .leading, spacing: 10) {
                                        Text(section.title)
                                            .font(.title3.bold())
                                            .padding(.horizontal)

                                        ScrollView(.horizontal, showsIndicators: false) {
                                            LazyHStack(spacing: 12) {
                                                ForEach(section.cards) { card in
                                                    Button {
                                                        if let track = card.track {
                                                            engine.playTrack(track)
                                                        } else {
                                                            query = card.title
                                                            selectedTab = 1
                                                            engine.search(card.title)
                                                        }
                                                    } label: {
                                                        VStack(alignment: .leading, spacing: 6) {
                                                            AsyncImage(url: card.artURL.flatMap(URL.init(string:))) { img in
                                                                img.resizable().scaledToFill()
                                                            } placeholder: {
                                                                Color.gray.opacity(0.25)
                                                            }
                                                            .frame(width: 130, height: 130)
                                                            .clipShape(RoundedRectangle(cornerRadius: 10))

                                                            Text(card.title)
                                                                .font(.subheadline.weight(.semibold))
                                                                .foregroundStyle(.primary)
                                                                .lineLimit(1)
                                                            Text(card.subtitle)
                                                                .font(.caption)
                                                                .foregroundStyle(.secondary)
                                                                .lineLimit(1)
                                                        }
                                                        .frame(width: 130)
                                                    }
                                                }
                                            }
                                            .padding(.horizontal)
                                        }
                                    }
                                }
                            }
                            .padding(.vertical)
                        }
                    }
                    .navigationTitle("Home")
                    .toolbar {
                        ToolbarItem(placement: .topBarTrailing) {
                            Button("Sign Out") { engine.logout() }
                                .font(.footnote)
                        }
                    }
                    .onAppear {
                        if engine.homeSections.isEmpty {
                            engine.loadHome()
                        }
                    }
                }
                .tabItem {
                    Label("Home", systemImage: "house.fill")
                }
                .tag(0)

                NavigationStack {
                    List {
                        if engine.isSearching {
                            HStack {
                                Spacer()
                                ProgressView("Searching…")
                                Spacer()
                            }
                        } else if let err = engine.errorMessage {
                            Text(err).foregroundStyle(.red)
                        }

                        ForEach(engine.searchResults) { track in
                            Button {
                                engine.playTrack(track)
                            } label: {
                                HStack {
                                    VStack(alignment: .leading, spacing: 4) {
                                        Text(track.title)
                                            .font(.headline)
                                            .foregroundStyle(.primary)
                                            .lineLimit(1)
                                        Text(track.artist_names)
                                            .font(.subheadline)
                                            .foregroundStyle(.secondary)
                                            .lineLimit(1)
                                    }
                                    Spacer()
                                    Image(systemName: "play.circle")
                                        .foregroundStyle(.purple)
                                        .font(.title3)
                                }
                            }
                        }
                    }
                    .listStyle(.plain)
                    .navigationTitle("Search")
                    .searchable(text: $query, prompt: "Search songs on Spotify")
                    .onSubmit(of: .search) {
                        engine.search(query)
                    }
                }
                .tabItem {
                    Label("Search", systemImage: "magnifyingglass")
                }
                .tag(1)
            }

            if let snap = engine.state, let now = snap.now_playing {
                NowPlayingBar(snap: snap, now: now)
            }
        }
    }
}

struct NowPlayingBar: View {
    @EnvironmentObject var engine: MystifyEngine
    let snap: PlayerSnapshot
    let now: NowPlayingInfo

    var body: some View {
        VStack(spacing: 8) {
            if snap.duration_ms > 0 {
                ProgressView(value: Double(snap.position_ms), total: Double(snap.duration_ms))
                    .tint(.purple)
            }
            HStack(spacing: 12) {
                AsyncImage(url: now.art_url.flatMap(URL.init(string:))) { img in
                    img.resizable().scaledToFill()
                } placeholder: {
                    Color.gray.opacity(0.3)
                }
                .frame(width: 44, height: 44)
                .clipShape(RoundedRectangle(cornerRadius: 8))

                VStack(alignment: .leading, spacing: 2) {
                    Text(now.title)
                        .font(.subheadline.bold())
                        .lineLimit(1)
                    Text(now.artist_names)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }

                Spacer()

                HStack(spacing: 16) {
                    Button { engine.previous() } label: {
                        Image(systemName: "backward.fill")
                    }
                    Button { engine.togglePause() } label: {
                        Image(systemName: snap.playing ? "pause.fill" : "play.fill")
                            .font(.title3)
                    }
                    Button { engine.next() } label: {
                        Image(systemName: "forward.fill")
                    }
                }
                .foregroundStyle(.primary)
            }
            .padding(.horizontal)
            .padding(.bottom, 8)
        }
        .padding(.top, 8)
        .background(.ultraThinMaterial)
    }
}
