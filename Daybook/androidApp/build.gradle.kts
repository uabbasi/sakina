import java.util.Properties
import java.net.URI

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
    alias(libs.plugins.ksp)
}

// scripts/rune-android-upgrade.sh builds both debug APKs in separate output
// directories. No rehearsal variant can sign or replace io.abbasi.daybook.
val rehearsal = providers.gradleProperty("sakinaRehearsal").orNull
if (rehearsal != null) {
    require(rehearsal in listOf("legacy", "rune"))
    layout.buildDirectory.set(layout.projectDirectory.dir("build/rehearsal/$rehearsal"))
    androidComponents.beforeVariants { variant ->
        if (variant.buildType != "debug") variant.enable = false
    }
}

val keystorePropertiesFile = rootProject.file("keystore.properties")
val keystoreProperties = Properties().apply {
    if (rehearsal == null && keystorePropertiesFile.exists()) {
        keystorePropertiesFile.inputStream().use(::load)
    }
}

// Household deployment settings belong in the builder's ignored local.properties.
val localSettings = Properties().apply {
    rootProject.file("local.properties").takeIf { rehearsal == null && it.isFile }?.inputStream()?.use(::load)
}
val ownerLogin = localSettings.getProperty("daybook.ownerLogin", "").trim()
val backupOrigin = localSettings.getProperty("daybook.backupOrigin", "").trim()
require(ownerLogin.none { it.isISOControl() || it == '"' || it == '\\' })
if (backupOrigin.isNotEmpty()) {
    val uri = URI(backupOrigin)
    require(uri.scheme == "https" && uri.host?.endsWith(".ts.net") == true &&
            uri.rawUserInfo == null && uri.rawQuery == null && uri.rawFragment == null &&
            uri.rawPath in listOf("", "/") && (uri.port == -1 || uri.port in 1..65535)) {
        "daybook.backupOrigin must be a private HTTPS Tailscale origin"
    }
}

android {
    namespace = "org.myfastingapp.app"
    compileSdk = 37
    buildToolsVersion = "36.0.0"

    defaultConfig {
        applicationId = "io.abbasi.daybook"
        minSdk = 36
        targetSdk = 36
        versionCode = if (rehearsal == "rune") 14 else 13
        versionName = "1.8.0"
        buildConfigField("String", "DAYBOOK_OWNER_LOGIN", "\"$ownerLogin\"")
        buildConfigField("String", "DAYBOOK_BACKUP_ORIGIN", "\"$backupOrigin\"")
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    signingConfigs {
        create("release") {
            if (rehearsal == null && keystorePropertiesFile.exists()) {
                storeFile = rootProject.file(keystoreProperties["storeFile"] as String)
                storePassword = keystoreProperties["storePassword"] as String
                keyAlias = keystoreProperties["keyAlias"] as String
                keyPassword = keystoreProperties["keyPassword"] as String
            }
        }
    }

    buildTypes {
        // A separate app ("Daybook dev"), because instrumented tests wipe and re-import the installed app's data.
        debug {
            applicationIdSuffix = ".dev"
        }
        // The real Daybook, updated in place on the phone: same package, same key as the install it replaces.
        // Minify stays off because this app has never been through R8.
        release {
            isMinifyEnabled = false
            isShrinkResources = false
            signingConfig = signingConfigs.getByName("release")
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
        }
    }

    // connectedAndroidTest uninstalls the tested app afterwards, so it must never be the real Daybook.
    check(buildTypes.getByName(testBuildType).applicationIdSuffix == ".dev") {
        "Instrumented tests uninstall the tested app; they must target the .dev package."
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    // Room's MigrationTestHelper reads the exported schemas (3.json, 4.json) from the test APK's assets.
    sourceSets.getByName("main").assets.directories.add(rootProject.file("../Sources/SakinaCore/Resources/Readings").path)
    sourceSets.getByName("androidTest").assets.directories.add("$projectDir/schemas")

    if (rehearsal == "legacy") {
        sourceSets.getByName("androidTest").kotlin.directories.add("src/runeRehearsal/tests")
    } else if (rehearsal == "rune") {
        val stage = file(providers.gradleProperty("staging").get())
        val host = file(providers.gradleProperty("runeHost").get())
        val platform = rootProject.file("../platforms/android/src")
        require(host.resolve("dev/rune/RuneActivity.kt").isFile && stage.resolve("jni").isDirectory)
        sourceSets.getByName("debug") {
            manifest.srcFile("src/runeRehearsal/AndroidManifest.xml")
            kotlin.directories.add("src/runeRehearsal/kotlin")
            kotlin.directories.add(host.path)
            // The rehearsal host imports the legacy namespace's generated R class.
            require(stage.resolve("rehearsal/kotlin/DaybookApplication.kt").isFile)
            kotlin.directories.add(stage.resolve("rehearsal/kotlin").path)
            kotlin.directories.add(platform.resolve("device/kotlin").path)
            jniLibs.directories.add(stage.resolve("jni").path)
            res.directories.add(platform.resolve("main/res").path)
            res.directories.add(stage.resolve("res").path)
        }
    }

    // The golden tests pin en-US text ("8:00 PM", "72.3 kg", "Nov 1"), so they must not follow the machine's locale.
    testOptions {
        unitTests.all {
            it.systemProperty("user.language", "en")
            it.systemProperty("user.country", "US")
        }
    }

    dependenciesInfo {
        includeInApk = false
        includeInBundle = false
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlin {
        compilerOptions {
            jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
        }
    }
}

ksp {
    arg("room.schemaLocation", "$projectDir/schemas")
    arg("room.incremental", "true")
}

dependencies {
    implementation(project(":shared"))
    implementation(platform(libs.androidx.compose.bom))
    androidTestImplementation(platform(libs.androidx.compose.bom))

    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.compose.foundation)
    implementation(libs.androidx.compose.material.icons)
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.ui.tooling.preview)
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.datastore.preferences)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.runtime.ktx)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.room.runtime)
    implementation(libs.androidx.work.runtime.ktx)
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.kotlinx.serialization.json)
    ksp(libs.androidx.room.compiler)

    implementation("com.google.mlkit:genai-prompt:1.0.0")
    implementation(libs.play.services.auth)
    debugImplementation(libs.androidx.compose.ui.tooling)
    debugImplementation(libs.androidx.compose.ui.test.manifest)

    testImplementation(libs.junit)
    testImplementation(libs.kotlin.test.junit)
    testImplementation(libs.kotlinx.coroutines.test)

    androidTestImplementation(libs.androidx.compose.ui.test.junit4)
    androidTestImplementation(libs.androidx.room.testing)
    androidTestImplementation(libs.androidx.test.core)
    androidTestImplementation(libs.androidx.test.espresso.core)
    androidTestImplementation(libs.androidx.test.ext.junit)
    androidTestImplementation(libs.androidx.test.rules)
    androidTestImplementation(libs.androidx.test.runner)
}

// Android uses the same offline chart and the same fictional example as the Apple apps.
abstract class BundlePortfolioAtlas : DefaultTask() {
    @get:InputFiles @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val atlasFiles: ConfigurableFileCollection
    @get:OutputDirectory abstract val outputDirectory: DirectoryProperty

    @TaskAction fun bundle() {
        val atlas = outputDirectory.dir("atlas").get().asFile
        atlas.mkdirs()
        atlasFiles.files.forEach { it.copyTo(atlas.resolve(it.name), overwrite = true) }
    }
}

val bundlePortfolioAtlas = tasks.register<BundlePortfolioAtlas>("bundlePortfolioAtlas") {
    val source = rootProject.projectDir.parentFile
    atlasFiles.from(listOf(
        "Native/FinanceAtlas.html", "Native/FinanceAtlas.js", "prototype/workspace.js",
        "prototype/atlas-view.js", "prototype/atlas.css", "prototype/vendor/echarts.min.js",
        "prototype/vendor/echarts-LICENSE", "prototype/vendor/echarts-NOTICE",
    ).map { source.resolve(it) })
    outputDirectory.set(layout.buildDirectory.dir("generated/portfolioAssets"))
}
androidComponents.onVariants { variant ->
    variant.sources.assets?.addGeneratedSourceDirectory(bundlePortfolioAtlas, BundlePortfolioAtlas::outputDirectory)
}
