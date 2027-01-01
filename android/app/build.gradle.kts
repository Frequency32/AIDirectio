plugins {
    id("com.android.application") version "9.5.3"
    id("org.jetbrains.kotlin.plugin.compose") version "2.5.0"
}

// Set only for tests with a stand-in for Tailscale's server; see build.sh.
val test = !System.getenv("LINK_CONTROL").isNullOrEmpty()

android {
    namespace = "aiditer.aid"
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    buildToolsVersion = "37.0.0"
    defaultConfig {
        applicationId = "aiditer.aid"
        // Android 11: the first whose key store takes a fingerprint or the screen lock for the same key.
        minSdk = 30
        targetSdk = 37
        versionCode = 12
        versionName = "0.10.1"
        buildConfigField("boolean", "TEST", "$test")
        // Tailscale is built only for these. Without this, libraries bring parts for others.
        ndk { abiFilters += if (test) listOf("arm64-v8a", "x86_64") else listOf("arm64-v8a") }
    }
    testBuildType = "release"
    buildFeatures {
        compose = true
        buildConfig = true
        aidl = true
    }
    // The engine for models on this phone, built by ../engine/build.sh.
    sourceSets["main"].apply {
        kotlin.directories.add("../engine/kotlin")
        aidl.directories.add("../engine/aidl")
        jniLibs.directories.add("../engine/libs")
        // The licences, collected by ../build.sh.
        assets.directories.add("libs/notices")
    }
    buildTypes {
        release {
            // A key for trying things out. release/sign.sh replaces its signature with the real one. A phone never takes one
            // for an update of the other.
            signingConfig = signingConfigs.getByName("debug")
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "keep.pro")
        }
    }
    // Which libraries are inside, written in a form that only Google can read.
    dependenciesInfo { includeInApk = false }
}

kotlin {
    compilerOptions {
        optIn.addAll("androidx.compose.material3.ExperimentalMaterial3Api", "androidx.compose.material3.ExperimentalMaterial3ExpressiveApi")
    }
}

dependencies {
    // Tailscale inside the app, built from ../link by build.sh.
    implementation(files("libs/link.aar"))
    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.13.1")
    // The camera, and reading the QR code on the phone itself.
    implementation("androidx.camera:camera-camera2:1.7.0")
    implementation("androidx.camera:camera-lifecycle:1.7.0")
    implementation("androidx.camera:camera-view:1.7.0")
    implementation("com.google.zxing:core:3.6.0")
    testImplementation("junit:junit:4.13.2")
}
