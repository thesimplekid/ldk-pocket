plugins {
    id("com.android.application") version "9.1.1"
    id("org.jetbrains.kotlin.plugin.compose") version "2.2.21"
}

val emulatorBuild = providers.gradleProperty("pocketEmulator").orNull == "true"
if (emulatorBuild) layout.buildDirectory.set(file("build/emulator"))

android {
    namespace = "dev.ldkpocket"
    compileSdk = 36
    defaultConfig {
        applicationId = "dev.ldkpocket"
        minSdk = 30
        targetSdk = 36
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        versionCode = 1
        versionName = "0.1.0"
    }
    buildTypes {
        getByName("debug") {
            ndk { abiFilters += if (emulatorBuild) "x86_64" else "arm64-v8a" }
        }
        getByName("release") { ndk { abiFilters += "arm64-v8a" } }
    }
    dependenciesInfo { includeInApk = false; includeInBundle = false }
    buildFeatures { compose = true }
    sourceSets.getByName("main") {
        kotlin.srcDir("build/pocket/kotlin")
        jniLibs.srcDir("build/pocket/native")
    }
    packaging { jniLibs.keepDebugSymbols += "**/*.so" }
}
dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.05.00"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.10.1")
    implementation("net.java.dev.jna:jna:5.17.0@aar")
    implementation("com.google.zxing:core:3.5.3")
    for (module in listOf("camera-camera2","camera-lifecycle","camera-view")) {
        implementation("androidx.camera:$module:1.5.0")
    }
}

dependencyLocking { lockAllConfigurations() }

dependencies {
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation(platform("androidx.compose:compose-bom:2026.05.00"))
    androidTestImplementation("androidx.compose.ui:ui-test-junit4")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
    androidTestImplementation("androidx.test:runner:1.7.0")
    testRuntimeOnly("net.java.dev.jna:jna:5.17.0@jar")
}
tasks.withType<Test>().configureEach {
    providers.environmentVariable("POCKET_HOST_LIB").orNull?.let {
        systemProperty("uniffi.component.pocket.libraryOverride", it)
    }
}
