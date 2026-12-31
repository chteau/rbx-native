// The way between the player, which is Rust, and what Apple and Google only
// have in Swift. The four functions at the end are all Rust calls
// (`src/ios.rs`); what is said over them is in `src/shop/bridge.rs` and
// `src/ads.rs`.
//
// Nobody has run this on a phone yet: docs/shop-and-ads.md says what is
// checked and what isn't.

import Foundation
import UIKit

/// What the game hasn't taken yet.
final class Said {
    static let shared = Said()

    private let lock = NSLock()
    private var texts: [String] = []

    func add(to: String, say: String, _ more: [String: Any] = [:]) {
        var all = more
        all["to"] = to
        all["say"] = say
        guard let data = try? JSONSerialization.data(withJSONObject: all) else { return }
        lock.lock()
        defer { lock.unlock() }
        texts.append(String(decoding: data, as: UTF8.self))
    }

    func next() -> String? {
        lock.lock()
        defer { lock.unlock() }
        return texts.isEmpty ? nil : texts.removeFirst()
    }
}

/// The scene the game is in, for what has to be shown over it.
@MainActor
func gameScene() -> UIWindowScene? {
    let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
    return scenes.first { $0.activationState == .foregroundActive } ?? scenes.first
}

@MainActor
func gameScreen() -> UIViewController? {
    let windows = gameScene()?.windows ?? []
    return (windows.first { $0.isKeyWindow } ?? windows.first)?.rootViewController
}

@MainActor
private func answer(_ asked: [String: Any]) {
    guard let what = asked["do"] as? String else { return }
    if what == "open" {
        let url = (asked["url"] as? String).flatMap(URL.init(string:))
        if let url, ["https", "mailto"].contains(url.scheme) {
            UIApplication.shared.open(url)
        }
        return
    }
    if Shop.shared.ask(what, asked) { return }
    #if ADS
    Ads.shared.ask(what, asked)
    #endif
}

/// As the app starts, on any thread: what was paid while it was closed is
/// told once, to whoever listens by then.
@_cdecl("rbx_native_start")
public func rbxNativeStart() {
    DispatchQueue.main.async { Shop.shared.listen() }
}

/// Never waits. `text` is only there until this is over.
@_cdecl("rbx_native_ask")
public func rbxNativeAsk(_ text: UnsafePointer<CChar>) {
    let data = Data(String(cString: text).utf8)
    guard let asked = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
        return
    }
    DispatchQueue.main.async { answer(asked) }
}

/// The next thing there is to say, for `rbx_native_free`, or null.
@_cdecl("rbx_native_next")
public func rbxNativeNext() -> UnsafeMutablePointer<CChar>? {
    guard let text = Said.shared.next() else { return nil }
    return strdup(text)
}

@_cdecl("rbx_native_free")
public func rbxNativeFree(_ text: UnsafeMutablePointer<CChar>?) {
    free(text)
}
