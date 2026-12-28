plugins {
    id("com.android.application")
}

android {
    namespace = "dev.tether.app"
    compileSdk = 37
    ndkVersion = "29.0.14206865"

    defaultConfig {
        applicationId = "dev.tether.app"
        minSdk = 29
        targetSdk = 37
        versionCode = 1
        versionName = "0.1.0-check"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

/** Cross-compiles the Rust core into one `.so` per ABI. */
abstract class BuildRustLibrary : DefaultTask() {
    @get:Inject abstract val exec: ExecOperations
    @get:Internal abstract val workspace: DirectoryProperty
    @get:Internal abstract val ndkDir: DirectoryProperty
    @get:OutputDirectory abstract val outputDir: DirectoryProperty

    @TaskAction
    fun build() {
        exec.exec {
            workingDir = workspace.get().asFile
            environment("ANDROID_NDK_HOME", ndkDir.get().asFile.absolutePath)
            commandLine(
                "cargo", "ndk", "--platform", "29", "-t", "arm64-v8a", "-t", "x86_64",
                "-o", outputDir.get().asFile.absolutePath,
                "build", "--locked", "--release", "-p", "tether-core",
            )
        }
    }
}

/** Writes the Kotlin side of the core, read from a build of it for this machine. */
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
    // Cargo decides what needs rebuilding.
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
    // The generated bindings call the library through JNA.
    implementation("net.java.dev.jna:jna:5.19.1@aar")
    androidTestImplementation("androidx.test:runner:1.7.0")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
}
