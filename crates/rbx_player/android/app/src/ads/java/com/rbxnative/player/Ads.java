package com.rbxnative.player;

import com.google.android.gms.ads.AdError;
import com.google.android.gms.ads.AdRequest;
import com.google.android.gms.ads.FullScreenContentCallback;
import com.google.android.gms.ads.LoadAdError;
import com.google.android.gms.ads.MobileAds;
import com.google.android.gms.ads.RequestConfiguration.PublisherPrivacyPersonalizationState;
import com.google.android.gms.ads.ResponseInfo;
import com.google.android.gms.ads.interstitial.InterstitialAd;
import com.google.android.gms.ads.interstitial.InterstitialAdLoadCallback;
import com.google.android.gms.ads.rewarded.RewardedAd;
import com.google.android.gms.ads.rewarded.RewardedAdLoadCallback;
import com.google.android.ump.ConsentInformation;
import com.google.android.ump.ConsentInformation.PrivacyOptionsRequirementStatus;
import com.google.android.ump.ConsentRequestParameters;
import com.google.android.ump.UserMessagingPlatform;
import org.json.JSONException;
import org.json.JSONObject;

/**
 * Google's ads. When one may be shown is decided on the game's side
 * (src/ads.rs); here is only how. Nothing of Google's starts before the
 * player was asked what the law where they are wants them asked. See
 * https://developers.google.com/admob/android/privacy.
 */
final class Ads implements Part {
    private static final String REWARDED = "Rewarded";
    private static final String INTERSTITIAL = "Interstitial";

    private final PlayerActivity activity;
    private final ConsentInformation consent;
    private boolean started;
    private boolean personalized;
    private RewardedAd rewarded;
    private InterstitialAd interstitial;

    Ads(PlayerActivity activity) {
        this.activity = activity;
        consent = UserMessagingPlatform.getConsentInformation(activity);
    }

    @Override
    public String name() {
        return "ads";
    }

    @Override
    public boolean ask(String what, JSONObject asked) throws JSONException {
        switch (what) {
            case "ads":
                personalized = asked.getBoolean("personalized");
                consent();
                return true;
            case "load":
                load(asked.getString("kind"), asked.getString("unit"));
                return true;
            case "show":
                show(asked.getString("kind"));
                return true;
            case "choices":
                UserMessagingPlatform.showPrivacyOptionsForm(activity, wrong -> start());
                return true;
            default:
                return false;
        }
    }

    private void say(String what, Object... more) {
        activity.say("ads", what, more);
    }

    /** Asks at every start; Google only shows its form when it has to. */
    private void consent() {
        consent.requestConsentInfoUpdate(
                activity,
                new ConsentRequestParameters.Builder().build(),
                () ->
                        UserMessagingPlatform.loadAndShowConsentFormIfRequired(
                                activity, wrong -> start()),
                // No connection: what they said last time still holds.
                wrong -> start());
    }

    private void start() {
        if (!consent.canRequestAds()) {
            return;
        }
        if (started) {
            ready();
            return;
        }
        started = true;
        if (!personalized) {
            MobileAds.setRequestConfiguration(
                    MobileAds.getRequestConfiguration().toBuilder()
                            .setPublisherPrivacyPersonalizationState(
                                    PublisherPrivacyPersonalizationState.DISABLED)
                            .build());
        }
        // Google asks for this not to be on the main thread.
        new Thread(
                        () ->
                                MobileAds.initialize(
                                        activity, status -> activity.runOnUiThread(this::ready)))
                .start();
    }

    private void ready() {
        boolean choices =
                consent.getPrivacyOptionsRequirementStatus()
                        == PrivacyOptionsRequirementStatus.REQUIRED;
        say("ready", "choices", choices);
    }

    private void load(String kind, String unit) {
        if (!started || !consent.canRequestAds()) {
            say("failed", "kind", kind, "why", "no consent");
            return;
        }
        AdRequest request = new AdRequest.Builder().build();
        if (kind.equals(REWARDED)) {
            RewardedAd.load(
                    activity,
                    unit,
                    request,
                    new RewardedAdLoadCallback() {
                        @Override
                        public void onAdLoaded(RewardedAd ad) {
                            rewarded = ad;
                            say("loaded", "kind", REWARDED);
                        }

                        @Override
                        public void onAdFailedToLoad(LoadAdError why) {
                            say("failed", "kind", REWARDED, "why", why.getMessage());
                        }
                    });
        } else {
            InterstitialAd.load(
                    activity,
                    unit,
                    request,
                    new InterstitialAdLoadCallback() {
                        @Override
                        public void onAdLoaded(InterstitialAd ad) {
                            interstitial = ad;
                            say("loaded", "kind", INTERSTITIAL);
                        }

                        @Override
                        public void onAdFailedToLoad(LoadAdError why) {
                            say("failed", "kind", INTERSTITIAL, "why", why.getMessage());
                        }
                    });
        }
    }

    /** What happens to one that is on the screen. */
    private final class Shown extends FullScreenContentCallback {
        private final String kind;
        private final ResponseInfo about;
        private boolean earned;

        Shown(String kind, ResponseInfo about) {
            this.kind = kind;
            this.about = about;
        }

        private void closed(boolean shown) {
            String ad = about == null ? null : about.getResponseId();
            say(
                    "closed",
                    "kind", kind,
                    "shown", shown,
                    "earned", earned,
                    "ad", ad == null ? "unknown" : ad);
        }

        @Override
        public void onAdDismissedFullScreenContent() {
            closed(true);
        }

        @Override
        public void onAdFailedToShowFullScreenContent(AdError why) {
            closed(false);
        }
    }

    private void show(String kind) {
        // Each is shown once.
        if (kind.equals(REWARDED) && rewarded != null) {
            RewardedAd ad = rewarded;
            rewarded = null;
            Shown shown = new Shown(kind, ad.getResponseInfo());
            ad.setFullScreenContentCallback(shown);
            ad.show(activity, reward -> shown.earned = true);
        } else if (kind.equals(INTERSTITIAL) && interstitial != null) {
            InterstitialAd ad = interstitial;
            interstitial = null;
            ad.setFullScreenContentCallback(new Shown(kind, ad.getResponseInfo()));
            ad.show(activity);
        } else {
            say("closed", "kind", kind, "shown", false, "earned", false);
        }
    }
}
