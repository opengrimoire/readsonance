import java.util.Properties
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("rust")
}

val tauriProperties = Properties().apply {
    val propFile = file("tauri.properties")
    if (propFile.exists()) {
        propFile.inputStream().use { load(it) }
    }
}

android {
    buildToolsVersion = "35.0.0"
    compileSdk = 36
    ndkVersion = "30.0.15729638"
    namespace = "org.opengrimoire.readsonance"
    defaultConfig {
        manifestPlaceholders["usesCleartextTraffic"] = "false"
        applicationId = "org.opengrimoire.readsonance"
        minSdk = 29
        targetSdk = 36
        versionCode = tauriProperties.getProperty("tauri.android.versionCode", "1").toInt()
        versionName = tauriProperties.getProperty("tauri.android.versionName", "1.0")
    }
    signingConfigs {
        // Everybody can read this key, so it proves nothing. It only lets a new test build replace the
        // one before it. The ID below keeps a test build apart from a released app.
        create("test") {
            storeFile = file("test.keystore")
            storePassword = "readsonance"
            keyAlias = "test"
            keyPassword = "readsonance"
        }
    }
    packaging {
        // The package is half the size when the libraries are compressed. The system unpacks them.
        jniLibs.useLegacyPackaging = true
    }
    buildTypes {
        getByName("debug") {
            applicationIdSuffix = ".dev"
            manifestPlaceholders["usesCleartextTraffic"] = "true"
            isDebuggable = true
            isJniDebuggable = true
            isMinifyEnabled = false
            packaging {
                jniLibs.keepDebugSymbols.add("*/arm64-v8a/*.so")
                jniLibs.keepDebugSymbols.add("*/armeabi-v7a/*.so")
                jniLibs.keepDebugSymbols.add("*/x86/*.so")
                jniLibs.keepDebugSymbols.add("*/x86_64/*.so")
            }
        }
        getByName("release") {
            applicationIdSuffix = ".test"
            signingConfig = signingConfigs.getByName("test")
            isMinifyEnabled = false
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures {
        buildConfig = true
    }
}

kotlin {
    compilerOptions {
        jvmTarget = JvmTarget.JVM_17
    }
}

rust {
    rootDirRel = "../../../"
}

// wry lets the scripts of the Tauri bridge run on every origin. A released app shows only its own page,
// so they get that origin.
val webViewSource =
    layout.projectDirectory.file("src/main/java/org/opengrimoire/readsonance/generated/RustWebView.kt").asFile

val limitBridgeOrigins = tasks.register("limitBridgeOrigins") {
    val source = webViewSource
    mustRunAfter(tasks.matching { it.name.startsWith("rustBuild") })
    doLast {
        val text = source.readText()
        val limited = text.replace("setOf(\"*\")", "setOf(\"http://tauri.localhost\", \"https://tauri.localhost\")")
        if (!limited.contains("addDocumentStartJavaScript(this, script, setOf(\"http://tauri.localhost\"")) {
            throw GradleException("wry changed how it adds the scripts of the bridge. Look at $source")
        }
        if (limited != text) source.writeText(limited)
    }
}

tasks.matching { it.name.startsWith("compile") && it.name.endsWith("ReleaseKotlin") }.configureEach {
    dependsOn(limitBridgeOrigins)
}

dependencies {
    implementation("androidx.webkit:webkit:1.14.0")
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation("androidx.activity:activity-ktx:1.10.1")
    implementation("com.google.android.material:material:1.12.0")
    implementation("androidx.lifecycle:lifecycle-process:2.10.0")
}

apply(from = file("tauri.build.gradle.kts"))
