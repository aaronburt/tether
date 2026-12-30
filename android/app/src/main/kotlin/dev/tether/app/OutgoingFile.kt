package dev.tether.app

import android.content.ContentResolver
import android.content.Context
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import java.io.Closeable
import java.io.File
import java.io.FileInputStream
import java.nio.ByteBuffer

class OutgoingFile private constructor(
    val name: String,
    val size: Long,
    private val source: FileInputStream,
) : Closeable {
    fun read(offset: Long, length: Int): ByteArray? = runCatching {
        val buffer = ByteBuffer.allocate(length)
        while (buffer.hasRemaining()) {
            if (source.channel.read(buffer, offset + buffer.position()) < 0) return null
        }
        buffer.array()
    }.getOrNull()

    override fun close() {
        runCatching { source.close() }
    }

    companion object {
        fun open(context: Context, uri: Uri): OutgoingFile? {
            if (uri.scheme != ContentResolver.SCHEME_CONTENT) return null
            val name = sharedName(context, uri)
            return runCatching { asStored(context, uri, name) }.getOrNull()
                ?: runCatching { asCopy(context, uri, name) }.getOrNull()
        }

        private fun asStored(context: Context, uri: Uri, name: String): OutgoingFile? {
            val opened = context.contentResolver.openFileDescriptor(uri, "r") ?: return null
            val size = opened.statSize
            if (size < 0) {
                opened.close()
                return null
            }
            return OutgoingFile(name, size, ParcelFileDescriptor.AutoCloseInputStream(opened))
        }

        private fun asCopy(context: Context, uri: Uri, name: String): OutgoingFile? {
            val copy = File.createTempFile("outgoing", null, context.cacheDir)
            try {
                val stream = context.contentResolver.openInputStream(uri) ?: return null
                stream.use { from -> copy.outputStream().use(from::copyTo) }
                return OutgoingFile(name, copy.length(), copy.inputStream())
            } finally {
                copy.delete()
            }
        }
    }
}

fun sharedName(context: Context, uri: Uri): String {
    val shown = runCatching {
        context.contentResolver
            .query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
            ?.use { if (it.moveToFirst()) it.getString(0) else null }
    }.getOrNull()
    val name = shown?.takeIf(String::isNotBlank) ?: uri.lastPathSegment.orEmpty().ifBlank { "file" }
    if (name.substringAfterLast('.', "").isNotEmpty()) return name
    val type = runCatching { context.contentResolver.getType(uri) }.getOrNull()
    val ending = MimeTypeMap.getSingleton().getExtensionFromMimeType(type) ?: return name
    return "$name.$ending"
}
