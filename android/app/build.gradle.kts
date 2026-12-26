plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

// The workspace's version, which the hub and the node have too (`cargo xtask bump`).
val workspaceVersion = Regex("""^version = "((\d+)\.(\d+)\.(\d+)(?:-dev)?)"""", RegexOption.MULTILINE)
    .find(rootDir.parentFile.resolve("Cargo.toml").readText())!!.groupValues.drop(1)

// Which test build of the design this is: raised for each one handed over, so that it installs over
// the last while the workspace's version stays.
val DUSK = 10
androidComponents {
    onVariants(selector().withBuildType("dusk")) { v -> v.outputs.forEach { it.versionCode.set(it.versionCode.get()!! + DUSK) } }
}

android {
    namespace = "me.leoank.saarthi"
    compileSdk = 35

    defaultConfig {
        applicationId = "me.leoank.saarthi"
        minSdk = 26
        targetSdk = 35
        // Above 44, the last one counted by hand: Android installs no lower one over it.
        versionCode = workspaceVersion.drop(1).map(String::toInt).let { (major, minor, patch) -> major * 1_000_000 + minor * 1_000 + patch }
        check(versionCode!! > 44)
        versionName = workspaceVersion.first()
        ndk { abiFilters += "arm64-v8a" }
    }
    buildTypes {
        getByName("debug") { manifestPlaceholders["label"] = "saarthi" }
        getByName("release") { manifestPlaceholders["label"] = "saarthi" }
        // The new design to try beside the app in use (ADR-0102): an app of its own to the phone.
        create("dusk") {
            initWith(getByName("debug"))
            matchingFallbacks += "debug"
            // Held in the hand and judged by how it moves, so compiled as a release is.
            isDebuggable = false
            applicationIdSuffix = ".dusk"
            manifestPlaceholders["label"] = "saarthi dusk"
            versionNameSuffix = "-dusk.$DUSK"
        }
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
