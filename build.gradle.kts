buildscript {
    dependencies {
        classpath(libs.kotlin.gradle.plugin)
    }
}

plugins {
    alias(libs.plugins.android.application) apply false
    alias(libs.plugins.kotlin.compose) apply false
    alias(libs.plugins.kotlin.serialization) apply false
}

// Keep build artifacts outside OneDrive-synced folder to prevent file locks
val localBuildRoot: String? = rootProject.file("local.properties")
    .takeIf { it.exists() }
    ?.let { file -> java.util.Properties().apply { file.inputStream().use { load(it) } }.getProperty("build.root") }

if (localBuildRoot != null) {
    allprojects {
        layout.buildDirectory.set(file("$localBuildRoot/${project.name}"))
    }
}
