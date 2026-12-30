import SwiftUI

@main
struct MystifyApp: App {
    @StateObject private var engine = MystifyEngine()

    var body: some Scene {
        WindowGroup {
            ContentView()
                .environmentObject(engine)
                .preferredColorScheme(.dark)
        }
    }
}
