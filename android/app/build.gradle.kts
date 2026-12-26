import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

// The key that signs releases lives outside the repository. See README.md.
val signing = Properties().apply {
    val file = File(System.getenv("RUSTMIUS_SIGNING") ?: "${System.getProperty("user.home")}/.rustmius-signing/signing.properties")
    if (file.exists()) file.inputStream().use(::load)
}

android {
    namespace = "com.rustmius.android"
    compileSdk { version = release(37) { minorApiLevel = 1 } }
    ndkVersion = "30.0.16248370"
    defaultConfig {
        applicationId = "com.rustmius.android"
        minSdk = 34
        targetSdk = 36
        val relVer = System.getenv("RUSTMIUS_VERSION")?.removePrefix("v")?.takeIf { it.isNotBlank() } ?: "3.4.1"
        val parts = relVer.substringBefore("-").split(".").mapNotNull { it.toIntOrNull() }
        versionCode = (parts.getOrElse(0) { 3 } * 10000) + (parts.getOrElse(1) { 4 } * 100) + parts.getOrElse(2) { 1 }
        versionName = relVer
        ndk { abiFilters += "arm64-v8a" }
    }
    if (!signing.isEmpty) signingConfigs.create("release") {
        storeFile = file(signing.getProperty("storeFile"))
        storePassword = signing.getProperty("storePassword")
        keyAlias = signing.getProperty("keyAlias")
        keyPassword = signing.getProperty("storePassword")
    }
    buildTypes {
        // The emulator on a PC. Phones, and so release builds, are arm64 only.
        debug { ndk { abiFilters += "x86_64" } }
        release { signingConfig = signingConfigs.findByName("release") }
    }
    buildFeatures { compose = true }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("net.java.dev.jna:jna:5.19.1@aar")
}
