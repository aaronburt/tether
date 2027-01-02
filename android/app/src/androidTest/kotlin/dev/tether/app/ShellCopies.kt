package dev.tether.app

import android.annotation.SuppressLint
import android.content.Context
import android.os.Looper
import android.os.ParcelFileDescriptor
import androidx.test.platform.app.InstrumentationRegistry
import java.io.Closeable
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread
import kotlin.system.exitProcess

private const val WATCHING = "watching"
private const val COPIED = "copied "
private const val PATIENCE = 30L

object ShellCopies {
    @SuppressLint("PrivateApi", "DiscouragedPrivateApi")
    @JvmStatic
    fun main(arguments: Array<String>) {
        Looper.prepareMainLooper()
        val threads = Class.forName("android.app.ActivityThread")
        val system = threads.getMethod("systemMain").invoke(null)
        val context = threads.getMethod("getSystemContext").invoke(system) as Context
        ShellClipboard(context).watch { println(COPIED + it) }
        println(WATCHING)
        thread {
            while (System.`in`.read() >= 0) continue
            exitProcess(0)
        }
        Looper.loop()
    }
}

class CopiesSeenByShell(private val copied: (String) -> Unit) : Closeable {
    private val started = CountDownLatch(1)
    private val printed = StringBuffer()
    private val input: ParcelFileDescriptor

    init {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val classes = listOf(instrumentation.targetContext, instrumentation.context)
            .joinToString(":") { it.packageCodePath }
        val (output, input) = instrumentation.uiAutomation.executeShellCommandRw(
            "env CLASSPATH=$classes app_process / ${ShellCopies::class.java.name}",
        )
        this.input = input
        thread {
            ParcelFileDescriptor.AutoCloseInputStream(output).bufferedReader().forEachLine { line ->
                printed.append(line).append('\n')
                when {
                    line == WATCHING -> started.countDown()
                    line.startsWith(COPIED) -> copied(line.removePrefix(COPIED))
                }
            }
        }
    }

    fun awaitStart() = check(started.await(PATIENCE, TimeUnit.SECONDS)) {
        "the shell did not start watching: $printed"
    }

    override fun close() = input.close()
}
