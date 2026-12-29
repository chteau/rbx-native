// Google's ads. When one may be shown is decided on the game's side
// (`src/ads.rs`); here is only how. Nothing of Google's starts before the
// player was asked what the law where they are wants them asked. See
// https://developers.google.com/admob/ios/privacy.
//
// Only in the player built with ADS: the other one has none of this.

#if ADS

import Foundation
import GoogleMobileAds
import UIKit
import UserMessagingPlatform

@MainActor
final class Ads {
    static let shared = Ads()

    private static let rewardedKind = "Rewarded"
    private static let interstitialKind = "Interstitial"

    private var started = false
    private var personalized = false
    private var rewarded: RewardedAd?
    private var interstitial: InterstitialAd?
    /// The one on the screen; Google only keeps a weak hold of it.
    private var shown: Shown?

    func ask(_ what: String, _ asked: [String: Any]) {
        let kind = asked["kind"] as? String ?? ""
        switch what {
        case "ads":
            personalized = asked["personalized"] as? Bool ?? false
            consent()
        case "load":
            let unit = asked["unit"] as? String ?? ""
            Task { await load(kind, unit) }
        case "show":
            show(kind)
        case "choices":
            Task {
                try? await ConsentForm.presentPrivacyOptionsForm(from: gameScreen())
                await start()
            }
        default:
            break
        }
    }

    fileprivate func say(_ what: String, _ more: [String: Any] = [:]) {
        Said.shared.add(to: "ads", say: what, more)
    }

    /// Asks at every start; Google only shows its form when it has to.
    private func consent() {
        let about = RequestParameters()
        ConsentInformation.shared.requestConsentInfoUpdate(with: about) { error in
            Task { @MainActor in
                if error == nil {
                    try? await ConsentForm.loadAndPresentIfRequired(from: gameScreen())
                }
                // No connection: what they said last time still holds.
                await self.start()
            }
        }
    }

    private func start() async {
        guard ConsentInformation.shared.canRequestAds else { return }
        if !started {
            started = true
            if !personalized {
                MobileAds.shared.requestConfiguration.publisherPrivacyPersonalizationState =
                    .disabled
            }
            await MobileAds.shared.start()
        }
        let choices = ConsentInformation.shared.privacyOptionsRequirementStatus == .required
        say("ready", ["choices": choices])
    }

    private func load(_ kind: String, _ unit: String) async {
        guard started, ConsentInformation.shared.canRequestAds else {
            say("failed", ["kind": kind, "why": "no consent"])
            return
        }
        do {
            if kind == Self.rewardedKind {
                rewarded = try await RewardedAd.load(with: unit, request: Request())
            } else {
                interstitial = try await InterstitialAd.load(with: unit, request: Request())
            }
            say("loaded", ["kind": kind])
        } catch {
            say("failed", ["kind": kind, "why": error.localizedDescription])
        }
    }

    private func show(_ kind: String) {
        let screen = gameScreen()
        // Each is shown once.
        if kind == Self.rewardedKind, let ad = rewarded {
            rewarded = nil
            let shown = Shown(kind, ad.responseInfo.responseIdentifier)
            self.shown = shown
            ad.fullScreenContentDelegate = shown
            ad.present(from: screen) { shown.earned = true }
        } else if kind == Self.interstitialKind, let ad = interstitial {
            interstitial = nil
            let shown = Shown(kind, ad.responseInfo.responseIdentifier)
            self.shown = shown
            ad.fullScreenContentDelegate = shown
            ad.present(from: screen)
        } else {
            say("closed", ["kind": kind, "shown": false, "earned": false])
        }
    }
}

/// What happens to an ad that is on the screen.
private final class Shown: NSObject, FullScreenContentDelegate {
    private let kind: String
    private let name: String
    var earned = false

    init(_ kind: String, _ name: String?) {
        self.kind = kind
        self.name = name ?? "unknown"
    }

    private func closed(shown: Bool) {
        Said.shared.add(
            to: "ads", say: "closed",
            ["kind": kind, "shown": shown, "earned": earned, "ad": name])
    }

    func adDidDismissFullScreenContent(_ ad: FullScreenPresentingAd) {
        closed(shown: true)
    }

    func ad(
        _ ad: FullScreenPresentingAd,
        didFailToPresentFullScreenContentWithError error: Error
    ) {
        closed(shown: false)
    }
}

#endif
