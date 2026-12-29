// The Android app exported games are made from, without the game and without
// the player: the exporter (`src/export/template.rs`) puts those in, and its
// own name, id, icon and version over the stand-ins here.
//
// Google's libraries are fetched by Gradle when this is built. None of them
// is in the repository.
plugins {
    id("com.android.application")
}

android {
    namespace = "com.rbxnative.player"
    compileSdk = 36

    defaultConfig {
        // `PLACEHOLDER` in template.rs. Not the namespace: that one is in the
        // names of the classes, which stay.
        applicationId = "rbxnative.placeholder.app"
        minSdk = 28
        targetSdk = 36
        versionCode = 1
        versionName = "RBXNATIVE_VERSION"
    }

    // What is in the app besides the game. "plain" has none of Google's code,
    // "shop" the store and nothing of ads, not even a permission for them.
    flavorDimensions += "store"
    productFlavors {
        create("plain") { dimension = "store" }
        create("shop") { dimension = "store" }
        create("ads") { dimension = "store" }
    }

    sourceSets {
        getByName("shop") { java.srcDir("src/billing/java") }
        getByName("ads") { java.srcDir("src/billing/java") }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            // The exporter knows the stand-in icon by its bytes.
            isShrinkResources = false
            isCrunchPngs = false
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    // The player is added later, as it is and on 16 KB pages.
    packaging {
        jniLibs { useLegacyPackaging = false }
    }

    // Everything in one piece: the game has its own languages.
    bundle {
        language { enableSplit = false }
        density { enableSplit = false }
    }

    // A list of the libraries, encrypted for Google: nothing a game's
    // developer was asked about.
    dependenciesInfo {
        includeInApk = false
        includeInBundle = false
    }

    lint { checkReleaseBuilds = false }
}

dependencies {
    val billing = "com.android.billingclient:billing:9.2.1"
    "shopImplementation"(billing)
    "adsImplementation"(billing)
    "adsImplementation"("com.google.android.gms:play-services-ads:25.6.0")
    "adsImplementation"("com.google.android.ump:user-messaging-platform:4.0.0")
}
