plugins {
    id("com.android.application") version "9.2.0"
}

// The build script resolves these from Cargo's locked Rune revision and stages
// the native library for one ABI. Do not add production signing to this host.
val runeHost = providers.gradleProperty("runeHost").get()
val staging = file(providers.gradleProperty("staging").get())
require(file("$runeHost/dev/rune/RuneActivity.kt").isFile)
require(staging.resolve("jni").isDirectory)

val sandbox = providers.gradleProperty("timerTests").isPresent
android {
    namespace = "io.abbasi.sakina.rune"
    compileSdk = 37
    buildToolsVersion = "36.0.0"
    ndkVersion = "27.2.12479018"
    defaultConfig {
        applicationId = "io.abbasi.sakina.rune.dev" + if (sandbox) ".sandbox" else ""
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        minSdk = 36
        targetSdk = 36
        versionCode = 1
        versionName = "0.70.0-alpha.1"
    }
    sourceSets.getByName("main") {
        kotlin.directories.add(runeHost)
        // The instrumentation sandbox never links a calendar content resolver.
        kotlin.directories.add(if (sandbox) "src/sandbox/kotlin" else "src/device/kotlin")
        jniLibs.directories.add(staging.resolve("jni").path)
        res.directories.add(staging.resolve("res").path)
    }
    if (sandbox) sourceSets.getByName("androidTest").kotlin.directories.add("src/sandboxTest/kotlin")
    buildTypes.getByName("release") {
        // Never signed. The only supported output of this host is assembleDebug.
        signingConfig = null
    }
}

dependencies {
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.11.0")
    // The instrumentation host cannot contact a real model or initiate a download.
    if (!sandbox) {
        implementation("com.google.mlkit:genai-prompt:1.0.0")
        implementation("com.google.android.gms:play-services-auth:22.0.0")
        implementation("androidx.work:work-runtime-ktx:2.12.0")
    }
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
    androidTestImplementation("androidx.test:runner:1.7.0")
}
