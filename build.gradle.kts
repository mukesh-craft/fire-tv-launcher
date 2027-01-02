plugins {
    id("com.android.application") version "8.5.2"
    id("org.jetbrains.kotlin.android") version "2.0.20"
}

fun artworkBudgetKiB(property: String, default: Int): Int {
    val value = providers.gradleProperty(property).orElse(default.toString()).get().toInt()
    require(value in 512..65536) { "$property must be between 512 and 65536 KiB" }
    return value
}

android {
    namespace = "com.example.firetvlauncher"
    compileSdk = 34
    ndkVersion = "25.2.9519653"

    buildFeatures { buildConfig = true }

    defaultConfig {
        buildConfigField("int", "ARTWORK_BUDGET_KIB", artworkBudgetKiB("fireTvArtworkBudgetKiB", 10240).toString())
        buildConfigField("int", "TRIM_ARTWORK_BUDGET_KIB", artworkBudgetKiB("fireTvTrimArtworkBudgetKiB", 3072).toString())
        applicationId = "com.example.firetvlauncher"
        minSdk = 22
        targetSdk = 30
        versionCode = 1
        versionName = "1.0"
        ndk {
            abiFilters += listOf("arm64-v8a", "armeabi-v7a")
        }
    }

    lint {
        // This build is for Fire OS, not Google Play distribution.
        disable += "ExpiredTargetSdkVersion"
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    buildTypes {
        getByName("release") {
            isMinifyEnabled = false
        }
    }

    sourceSets {
        getByName("main") {
            manifest.srcFile("AndroidManifest.xml")
            java.srcDirs("android/src")
            res.srcDirs("res")
            jniLibs.srcDirs("android/src/main/jniLibs")
        }
    }
}

dependencies {
    implementation(kotlin("stdlib"))
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20240303")
}
