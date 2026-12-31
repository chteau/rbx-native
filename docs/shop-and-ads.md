# Selling things and showing ads

An exported Android or iOS game can sell your developer products, game passes and subscriptions through the phone's own store, and it can show ads. Your scripts stay as they are: `MarketplaceService` works like on Roblox. The money goes from the store to you. RbxNative has no server in between and takes nothing.

**Read this first.** Nobody has bought anything with this yet. We have no Apple or Google developer account, so all of it was written from their documentation and tried with made-up stores only. [What we checked and what we couldn't](#what-we-checked-and-what-we-couldnt) says exactly what that means. Go through a store's own test track before you let anybody pay.

## What works where

| Game | Selling | Ads |
|---|---|---|
| Alone, on a phone | Yes, checked by the phone's store on the phone | Yes |
| On your servers, on a phone | Yes, and your server checks every purchase itself | Yes |
| With friends | No. Whoever hosts would be giving out what the others paid you for | Yes |
| On a computer | No store. The player sees "Not available here" | No |

A game played alone keeps everything on the phone, so somebody who changes the app can give themselves what they want. If that matters to you, use servers.

## Try it without a store

Write `products.toml`, then export with the test store:

```
rbxnative export MyPlace.rbxl --out games --products products.toml --test-store
```

You get the real window and the real flow, with a badge that says nothing is paid, on a computer too. Never hand out a build like that. A normal export can't open the test store.

If you run your own server, it only takes those purchases with `test_store = true` in `server.toml`.

## products.toml

One block for each thing you sell. It says which Roblox id is which product at Apple and at Google.

```toml
[[product]]
product = 123456              # a developer product
name = "100 coins"
apple = "com.you.game.coins100"
google = "coins100"

[[product]]
game_pass = 7654321
name = "VIP"
apple = "com.you.game.vip"
google = "vip"

[[product]]
subscription = "EXP-1234567890"
name = "Season club"
apple = "com.you.game.club"
google = "club"
google_plan = "monthly"       # which base plan, if there is more than one
```

- `product`, `game_pass` or `subscription`: one of them, with its Roblox id. If the place never was on Roblox, any id your scripts use will do.
- `apple` and `google` can each be left out. Then it can't be bought on that phone.
- `kind = "permanent"` makes a developer product one the player buys once and keeps, like a level pack. Your `ProcessReceipt` still hears of it once.
- `name` and `price` are only for the test store. In a real one, both come from the store, in the player's own currency.

A product that isn't in the file can't be bought: the prompt says "Not available here" and `PromptProductPurchaseFinished` (or the one for passes and subscriptions) says `false`.

### At Apple

You need a membership in the Apple Developer Program and a signed agreement for paid apps, with your bank and tax details, or the store gives back an empty list.

1. In [App Store Connect](https://appstoreconnect.apple.com), make the app with the same bundle id as `--id`.
2. Add an in-app purchase for each product: Consumable for a developer product, Non-Consumable for a game pass or a `permanent` one, Auto-Renewable Subscription for a subscription. The product id there goes in `apple = "..."`.
3. Give each one a price, a name and a picture for the review.
4. Send your first in-app purchases in for review together with a version of the app.

### At Google

You need a Play Console account with a payments profile.

1. In [Play Console](https://play.google.com/console), make the app. Its package name is your `--id`, and it can never change.
2. Upload an app bundle to the internal testing track first. Products can only be made once Google has seen a build with the billing library in it.
3. Make one-time products for developer products and game passes, and subscriptions with a base plan each. The product id goes in `google = "..."`.
4. Turn off buying several at once for each one-time product. The game gives one.
5. Put your testers' accounts in the license testing list so they don't pay.

## How your scripts give things

The same as on Roblox. `ProcessReceipt` runs for a developer product, on the server in a server game. `UserOwnsGamePassAsync` and `GetUserSubscriptionStatusAsync` say what the player has, also after a reinstall. `GetProductInfo` gives the store's name, description and price.

What was paid is written to the disk before your script hears of it, and the store is only told it's done once you returned `PurchaseGranted` and your DataStores are saved. If the game crashes, the battery dies or the network goes in the middle, the receipt comes again at the next start. So look at `PurchaseId` and don't give the same one twice, as you should on Roblox.

Google gives the money back by itself when it isn't told within three days. The game tells it at once, and again at every start until Google heard it.

The menu gets a row "Restore purchases", which Apple asks for. It brings back passes, permanent products and subscriptions. Used-up products can't come back.

## On your own server

The player's app sends the store's proof along, and `rbxserver` checks it before anything is given. It writes each purchase in `saves/purchases.json`, so a proof only works once, and a pass or a subscription belongs to one player at a time. Back that file up with your other saves.

**Apple:** nothing to set up. The proof is signed by Apple, and the server checks that signature itself against Apple's root certificate, which is built in. It never asks Apple anything, so a refund only shows when the player's app tells of it.

**Google:** the server has to ask Google, with a key that only it has.

1. In the Google Cloud console, make a project, turn on the "Google Play Android Developer API", and make a service account with a JSON key.
2. In Play Console, under users and permissions, invite the service account's address and let it view financial data and manage orders and subscriptions for this app.
3. Put the JSON file in the server's folder and name it in `server.toml`:

```toml
[shop]
google_account = "google-service-account.json"
```

That file is a secret. It stays in the server's folder, it isn't in any app, and the server never prints what's in it.

Other settings there:

- `sandbox = true` takes test purchases, from license testers and from TestFlight. Turn it on while you test, and leave it on while Apple reviews the app, since their testers pay with test money. With it on, your testers get things for free, so turn it off after.
- `app_id` is what the stores call the app, if you changed the id after exporting.
- `test_store = true` takes purchases from a `--test-store` build. Anybody with such a build gets everything for free.

`./rbxserver --check` says when the key file or the purchases can't be read.

## Ads

Phones only, and only when your script asks for one:

```lua
local Ads = rbxnative and rbxnative.Ads

if Ads and Ads:IsAvailable("Rewarded") then
	if Ads:ShowRewarded() then
		giveCoins(50)
	end
end
```

The whole API is in [rbxnative-api.md](rbxnative-api.md#ads). To try it, export with `--ads test`: you get Google's test ads. For real ones, write `ads.toml` and use `--ads ads.toml`:

```toml
# Where players write to about a bad ad. Has to be there.
report = "mailto:ads@example.com"

# Ads between rounds, for Ads:ShowInterstitial(). Off unless you turn it on.
interstitials = false

# Ads picked by what Google knows of the player, if they agree to it.
personalized = false

[android]
app = "ca-app-pub-1234567890~1111111111"
rewarded = "ca-app-pub-1234567890/2222222222"

[ios]
app = "ca-app-pub-1234567890~3333333333"
rewarded = "ca-app-pub-1234567890/4444444444"
```

A phone without its own block gets Google's test ads, which pay nothing. The export tells you when that's the case.

These rules are in the player and your scripts can't change them:

- Nothing loads before the player saw Google's consent form, where the law asks for one. If they have to be able to change their mind, the menu has a row for it.
- Ads aren't personalized unless you say so.
- An ad between rounds never comes in the first three minutes, nor within three minutes of any other ad. One the player asked for can come sooner.
- A reward is only for an ad watched to the end.
- "Report this ad" in the menu writes to your address, with the ad's id. Google wants that for games children may play.

At AdMob, make the app and its ad units, then write the message for European users (and the one for US states) under "Privacy & messaging". Without a message there, no form comes up and Google shows no ads, or only limited ones, in those places. You also have to put AdMob's line in an `app-ads.txt` on your website.

### A game for children

Export it with `--for-kids`. There's no ad code in it at all, and the export refuses `--ads` with it. Say the same in Play Console and App Store Connect: both have their own rules for children's games, also about what you sell, and those are on you.

## A build for the store

### Android

Google Play takes an app bundle, not an `.apk`:

```
rbxnative export MyPlace.rbxl --out games --target android --format aab --id com.you.game \
  --version-name 1.2.0 --version-code 7 --products products.toml --key upload-key.pem
```

- Every upload needs a higher `--version-code`.
- It targets Android 16 (API 36), has a player for ARM and x86 phones with 64 bits, and fits phones with 16 KB pages.
- `--key` is your upload key. Make it once and keep it somewhere safe:

  ```
  openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:4096 -out upload-key.pem
  ```

  If Play Console wants its certificate, take it out of the bundle: `keytool -printcert -rfc -jarfile "My Game.aab"`. A key you have in a Java keystore works too, as a PEM file with the key and its certificate. Google signs what players get with a key of its own (Play App Signing).
- To try it on your own phone, leave `--format aab` out. That `.apk` is signed with another key, so uninstall it before you get the game from Play.
- A game that sells or shows ads always has the permission to use the network. One that does neither, and is played alone, doesn't have it.

In Play Console you still have to fill in the content rating, the data safety form (with ads, Google's libraries collect device ids and more; [Google lists it](https://developers.google.com/admob/android/privacy/play-data-disclosure)) and a privacy policy.

### iOS

`--target ios` makes an unsigned `.ipa`. You sign it with your own Apple account on a Mac and upload it with Transporter or Xcode. Sign the frameworks inside of it first, if there are any (`Frameworks/` in an app with ads).

- The app needs iOS 15 with a shop or ads, and iOS 14 without.
- It comes with a privacy manifest for what the player itself does, `GADApplicationIdentifier` and Google's list of ad networks. If your game collects something, add that before you sign.
- **Your icon is in the app at every size, and beside it as `Assets.xcassets`.** The App Store only takes an icon out of a compiled asset catalog, and only Apple's tools can compile one, so that step is yours before you sign. Unzip the `.ipa`, then on a Mac with Xcode:

  ```sh
  xcrun actool Assets.xcassets --compile "Payload/My Game.app" --platform iphoneos --minimum-deployment-target 14.0 --target-device iphone --target-device ipad --app-icon AppIcon --output-partial-info-plist icon.plist
  ```

  Put what `icon.plist` says into the app's `Info.plist`, in place of the `CFBundleIcons` keys there. Nobody has tried this with one of our exports yet. Without it the app still installs and runs.
- Pick a square icon of 1024 by 1024 pixels. A smaller one is scaled up, one that isn't square gets white beside it, and see-through parts turn white: Apple refuses those.

## Building the templates yourself

Google's libraries aren't in our repository. Released players come with ready-made templates that have them. If you build from source, you only need them for app bundles, a shop or ads:

- **Android:** JDK 17, Gradle 9.6, Python 3 and the Android SDK, then `.github/release/android-templates.sh` from the root of the repository. It prints where each file goes, as `file=templates/name`. Put them there in `$RBXNATIVE_PLAYERS/android`, next to the `.so` files.
- **iOS:** a Mac with Xcode 16 or later, then `.github/release/ios-players.sh build-ios`. It prints `rbxplayer-shop`, `rbxplayer-ads` and `Frameworks`, which go next to `rbxplayer` in `$RBXNATIVE_PLAYERS/ios-arm64`.

An app without a shop has none of Google's code. An app with a shop and no ads has only the billing library, and no permission for ads.

The libraries in the templates have their own licenses, and Google's SDKs their own terms. You agree to those when you hand the app out. An exported Android game has all of them listed, with their texts, in `GOOGLE-LICENSES.txt` in its `licenses` folder and inside the app.

## What we checked and what we couldn't

Checked by our own tests, without a store:

- The journal, stopped between every two steps: everything paid is given once, never lost and never given twice.
- The server's checks, with keys and certificates we made up: a wrong signature, another app, another product, somebody else's proof, one used before, a refund, a test purchase where none is allowed.
- Changing the name, id, icon and version in a template, and the signature of an app bundle, on templates we made up in the same formats.
- The rules for ads.

Tried on an emulated Android phone:

- An app with ads: Google's consent form, saying no to it, a rewarded test ad watched to the end, and the script getting its `true`.
- An app with a shop, on a phone without a store. Google's library starts, finds nothing, and the player is told the purchase didn't work.
- App bundles with nothing, a shop, and a shop and ads. Google's `bundletool` takes all three.

Never tried, because it needs an account, a Mac or a phone:

- Any purchase, refund or subscription in a real store, and any ad that isn't a test ad.
- Uploading a build to Play Console or App Store Connect.
- The whole iOS side. It's written from Apple's and Google's documentation, and nobody has run it.
- What Google answers a real service account.

Also good to know: the server doesn't ask Apple whether a certificate was taken back, only whether it's genuine and was valid when the purchase was signed. Store rules change often, so read [Google's](https://play.google.com/about/developer-content-policy/) and [Apple's](https://developer.apple.com/app-store/review/guidelines/) before you publish.
