plugins {
    id("com.android.application")
    id("kotlin-android")
}

android {
    namespace = "com.example.firetvlauncher"
    compileSdk = 30

    defaultConfig {
        applicationId = "com.example.firetvlauncher"
        minSdk = 22
        targetSdk = 30
        versionCode = 1
        versionName = "1.0"
    }

    buildTypes {
        release {
            isMinifyEnabled = false
        }
    }

    sourceSets {
        getByName("src") {
            java.srcDirs("android/src")
        }
        getByName("jniLibs") {
            srcDirs("android/src/main/jniLibs")
        }
    }
}

dependencies {
    implementation(kotlin("stdlib"))
}
