plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "me.leoank.saarthi.agents"
    // EXP-20261209-gmkec8: the rows benchmark runs as the test APK's instrumentation.
    defaultConfig { testInstrumentationRunner = "me.leoank.saarthi.FoldBench" }
}

dependencies {
    implementation(project(":ui"))
}
