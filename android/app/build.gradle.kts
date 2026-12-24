plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

// The workspace's version, which the hub and the node have too (`cargo xtask bump`).
val workspaceVersion = Regex("""^version = "(\d+)\.(\d+)\.(\d+)"""", RegexOption.MULTILINE)
    .find(rootDir.parentFile.resolve("Cargo.toml").readText())!!.destructured.toList().map(String::toInt)

android {
    namespace = "me.leoank.saarthi"
    compileSdk = 35

    defaultConfig {
        applicationId = "me.leoank.saarthi"
        minSdk = 26
        targetSdk = 35
        // Above 44, the last one counted by hand: Android installs no lower one over it.
        versionCode = workspaceVersion.let { (major, minor, patch) -> major * 1_000_000 + minor * 1_000 + patch }
        check(versionCode!! > 44)
        versionName = workspaceVersion.joinToString(".")
        ndk { abiFilters += "arm64-v8a" }
    }
    buildFeatures { compose = true }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    // The shell and its shared pieces, and a module per workspace (ADR-0077).
    implementation(project(":ui"))
    implementation(project(":agents"))
    implementation(project(":yajna"))
    implementation(project(":machines"))
    // Notifications through the phone's UnifiedPush distributor (ADR-0026).
    implementation("org.unifiedpush.android:connector:3.0.10")
}
