plugins {
    id("com.android.application") version "9.5.3"
    id("org.jetbrains.kotlin.plugin.compose") version "2.5.0"
}

// Set for the virtual phone.
val test = System.getenv("TRIAL_X86") == "1"

android {
    namespace = "aiditer.trial"
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    buildToolsVersion = "37.0.0"
    defaultConfig {
        applicationId = "aiditer.trial"
        minSdk = 30
        targetSdk = 37
        versionCode = 1
        versionName = "1"
        ndk { abiFilters += if (test) "x86_64" else "arm64-v8a" }
    }
    buildFeatures {
        compose = true
        aidl = true
    }
    sourceSets["main"].apply {
        kotlin.directories.add("../engine/kotlin")
        aidl.directories.add("../engine/aidl")
        jniLibs.directories.add("../engine/libs")
    }
    buildTypes { release { signingConfig = signingConfigs.getByName("debug") } }
    dependenciesInfo { includeInApk = false }
}

kotlin { compilerOptions { optIn.add("androidx.compose.material3.ExperimentalMaterial3Api") } }

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.13.1")
}
