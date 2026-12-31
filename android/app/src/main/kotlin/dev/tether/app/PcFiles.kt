package dev.tether.app

import android.content.Context
import android.os.PowerManager
import uniffi.tether_core.FileResult
import java.util.concurrent.Executor

private const val AWAKE = 60_000L

interface FileKeeper {
    fun read(key: String, source: OutgoingFile, offset: Long, length: Int, done: (ByteArray?) -> Unit)
    fun sent(key: String, source: OutgoingFile, result: FileResult)
    fun create(file: String, name: String, size: Long, done: (FileResult?) -> Unit)
    fun write(file: String, data: ByteArray, received: Long, done: (FileResult?) -> Unit)
    fun finish(file: String, done: (FileResult?) -> Unit)
    fun drop(file: String, result: FileResult)
    fun paused()
}

object NoFiles : FileKeeper {
    override fun read(
        key: String,
        source: OutgoingFile,
        offset: Long,
        length: Int,
        done: (ByteArray?) -> Unit,
    ) = done(null)

    override fun sent(key: String, source: OutgoingFile, result: FileResult) = source.close()

    override fun create(file: String, name: String, size: Long, done: (FileResult?) -> Unit) =
        done(FileResult.FAILED)

    override fun write(file: String, data: ByteArray, received: Long, done: (FileResult?) -> Unit) =
        done(FileResult.FAILED)

    override fun finish(file: String, done: (FileResult?) -> Unit) = done(FileResult.FAILED)

    override fun drop(file: String, result: FileResult) = Unit

    override fun paused() = Unit
}

class PcFiles(
    private val context: Context,
    private val worker: Executor,
    private val notices: FileNotices,
) : FileKeeper {
    private val moving = mutableMapOf<String, Transfer>()
    private val saving = mutableMapOf<String, IncomingFile>()
    private val awake = context.getSystemService(PowerManager::class.java)
        .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "tether:files")
        .apply { setReferenceCounted(false) }

    private fun work(task: () -> Unit) {
        awake.acquire(AWAKE)
        worker.execute {
            task()
            if (moving.isEmpty()) awake.release()
        }
    }

    override fun read(
        key: String,
        source: OutgoingFile,
        offset: Long,
        length: Int,
        done: (ByteArray?) -> Unit,
    ) = work {
        val transfer = moving.getOrPut(key) { Transfer(key, source.name, source.size, true) }
        transfer.done = offset
        notices.progress(transfer)
        done(source.read(offset, length))
    }

    override fun sent(key: String, source: OutgoingFile, result: FileResult) = work {
        source.close()
        notices.sent(moving.remove(key) ?: Transfer(key, source.name, source.size, true), result)
    }

    private fun attempt(done: (FileResult?) -> Unit, action: () -> Unit) =
        done(runCatching(action).exceptionOrNull()?.let(::problemOf))

    override fun create(file: String, name: String, size: Long, done: (FileResult?) -> Unit) = work {
        val transfer = Transfer(file, name, size, false)
        moving[file] = transfer
        notices.progress(transfer)
        attempt(done) { saving[file] = IncomingFile.create(context, name, size) }
    }

    override fun write(file: String, data: ByteArray, received: Long, done: (FileResult?) -> Unit) = work {
        attempt(done) { saving.getValue(file).write(data) }
        moving[file]?.let {
            it.done = received
            notices.progress(it)
        }
    }

    override fun finish(file: String, done: (FileResult?) -> Unit) = work {
        attempt(done) {
            val saved = saving.getValue(file)
            val name = saved.finish()
            saving.remove(file)
            moving.remove(file)?.let { notices.received(it, name, saved.uri) }
        }
    }

    override fun drop(file: String, result: FileResult) = work {
        saving.remove(file)?.drop()
        moving.remove(file)?.let { notices.dropped(it, result) }
    }

    override fun paused() {
        worker.execute { moving.values.forEach(notices::paused) }
    }
}
