plugins {
    id("com.android.application") version "8.5.2"
    id("org.jetbrains.kotlin.android") version "2.0.20"
}

android {
    namespace = "com.example.firetvlauncher"
    compileSdk = 34

    defaultConfig {
        applicationId = "com.example.firetvlauncher"
        minSdk = 22
        targetSdk = 30
        versionCode = 1
        versionName = "1.0"
        ndk {
            abiFilters += listOf("armeabi-v7a")
        }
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
}
