plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

val abis = providers.gradleProperty("tether.abis").getOrElse("arm64-v8a,x86_64").split(",")

android {
    namespace = "dev.tether.app"
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    ndkVersion = "29.0.14206865"

    defaultConfig {
        applicationId = "dev.tether.app"
        minSdk = 29
        targetSdk = 37
        versionCode = providers.gradleProperty("tether.versionCode").getOrElse("1").toInt()
        versionName = providers.gradleProperty("tether.version").getOrElse("0.0")
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        ndk { abiFilters += abis }
    }

    val keystore = System.getenv("TETHER_KEYSTORE")

    signingConfigs {
        if (keystore != null) {
            create("release") {
                storeFile = file(keystore)
                storePassword = System.getenv("TETHER_KEYSTORE_PASSWORD")
                keyAlias = "tether"
                keyPassword = System.getenv("TETHER_KEYSTORE_PASSWORD")
            }
        }
    }

    buildTypes {
        release {
            signingConfig = signingConfigs.findByName("release")
        }
    }

    sourceSets["main"].assets.srcDir("../../credits")

    buildFeatures {
        aidl = true
        compose = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

abstract class BuildRustLibrary : DefaultTask() {
    @get:Inject abstract val exec: ExecOperations
    @get:Internal abstract val workspace: DirectoryProperty
    @get:Internal abstract val ndkDir: DirectoryProperty
    @get:Input abstract val targets: ListProperty<String>
    @get:OutputDirectory abstract val outputDir: DirectoryProperty

    @TaskAction
    fun build() {
        exec.exec {
            workingDir = workspace.get().asFile
            environment("ANDROID_NDK_HOME", ndkDir.get().asFile.absolutePath)
            commandLine(
                listOf("cargo", "ndk", "--platform", "29") +
                    targets.get().flatMap { listOf("-t", it) } +
                    listOf("-o", outputDir.get().asFile.absolutePath,
                    "build", "--locked", "--release", "-p", "tether-core"),
            )
        }
    }
}

abstract class GenerateBindings : DefaultTask() {
    @get:Inject abstract val exec: ExecOperations
    @get:Internal abstract val workspace: DirectoryProperty
    @get:OutputDirectory abstract val outputDir: DirectoryProperty

    @TaskAction
    fun generate() {
        val root = workspace.get().asFile
        exec.exec {
            workingDir = root
            commandLine("cargo", "build", "--locked", "-p", "tether-core")
        }
        val library = root.resolve("target/debug/" + System.mapLibraryName("tether_core"))
        exec.exec {
            workingDir = root
            commandLine(
                "cargo", "run", "--locked", "-p", "tether-core", "--features", "bindgen",
                "--bin", "uniffi-bindgen", "--", "generate", "--library", library.absolutePath,
                "--language", "kotlin", "--no-format",
                "--out-dir", outputDir.get().asFile.absolutePath,
            )
        }
    }
}

val repositoryRoot = rootProject.layout.projectDirectory.dir("..")

val buildRustLibrary = tasks.register<BuildRustLibrary>("buildRustLibrary") {
    workspace.set(repositoryRoot)
    ndkDir.set(androidComponents.sdkComponents.ndkDirectory)
    targets.set(abis)
    outputs.upToDateWhen { false }
}

val generateBindings = tasks.register<GenerateBindings>("generateBindings") {
    workspace.set(repositoryRoot)
    outputs.upToDateWhen { false }
}

androidComponents {
    onVariants { variant ->
        variant.sources.jniLibs?.addGeneratedSourceDirectory(buildRustLibrary, BuildRustLibrary::outputDir)
        variant.sources.java?.addGeneratedSourceDirectory(generateBindings, GenerateBindings::outputDir)
    }
}

dependencies {
    implementation("net.java.dev.jna:jna:5.19.1@aar")
    implementation("com.squareup.okhttp3:okhttp:5.5.1")
    implementation("com.journeyapps:zxing-android-embedded:4.3.0")
    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("dev.rikka.shizuku:api:13.1.5")
    implementation("dev.rikka.shizuku:provider:13.1.5")
    androidTestImplementation("androidx.test:core:1.7.0")
    androidTestImplementation("androidx.test:runner:1.7.0")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
    androidTestImplementation("androidx.test.uiautomator:uiautomator:2.3.0")
}
