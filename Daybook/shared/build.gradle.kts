import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    alias(libs.plugins.kotlin.multiplatform)
    alias(libs.plugins.android.kotlin.multiplatform.library)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.compose.multiplatform)
    alias(libs.plugins.kotlin.serialization)
    alias(libs.plugins.ksp)
    alias(libs.plugins.androidx.room)
}

kotlin {
    // Android only for now; iosArm64 and iosSimulatorArm64 come in M6.
    android {
        namespace = "io.abbasi.daybook.shared"
        compileSdk = 37
        minSdk = 36
        androidResources.enable = true
        withHostTest {}
        compilerOptions {
            jvmTarget.set(JvmTarget.JVM_17)
        }
    }

    sourceSets {
        commonMain.dependencies {
            implementation(libs.androidx.room.runtime)
            api(libs.kotlinx.coroutines.core)
            api(libs.kotlinx.datetime)
            implementation(libs.kotlinx.serialization.json)
            api(libs.androidx.datastore.preferences.core)
            api(libs.jetbrains.compose.runtime)
            api(libs.jetbrains.compose.foundation)
            api(libs.jetbrains.compose.ui)
            api(libs.jetbrains.compose.material3)
            api(libs.jetbrains.compose.resources)
            api(libs.jetbrains.lifecycle.viewmodel.compose)
            api(libs.jetbrains.lifecycle.runtime.compose)
        }
        commonTest.dependencies {
            implementation(kotlin("test"))
            implementation(libs.kotlinx.coroutines.test)
        }
    }
}

dependencies {
    add("kspAndroid", libs.androidx.room.compiler)
}

// Res is public so androidApp's Today and Log can draw mood squares and icons from shared.
compose.resources {
    publicResClass = true
    packageOfResClass = "io.abbasi.daybook.shared.resources"
}

// No @Database here yet: myfastingapp.db stays in androidApp until M6 (MOOD_SPEC §4.6). Its @Database lists
// the mood entities and MoodDao from this module's commonMain; that @Database gets @ConstructedBy in M6.
room {
    schemaDirectory("$projectDir/schemas")
}
