package dev.tether.app

import android.content.ContentResolver
import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.ParcelFileDescriptor
import android.os.StatFs
import android.provider.MediaStore
import android.system.ErrnoException
import android.system.OsConstants
import android.webkit.MimeTypeMap
import uniffi.tether_core.FileResult
import java.io.FileOutputStream

private const val UNKNOWN_TYPE = "application/octet-stream"
private val REORDERING = Regex("[\\u200E\\u200F\\u202A-\\u202E\\u2066-\\u2069]")
private val downloads: Uri = MediaStore.Downloads.EXTERNAL_CONTENT_URI

class FileProblem(val result: FileResult) : Exception()

fun problemOf(error: Throwable): FileResult {
    if (error is FileProblem) return error.result
    val full = generateSequence(error) { it.cause }
        .any { it is ErrnoException && it.errno == OsConstants.ENOSPC }
    return if (full) FileResult.NO_SPACE else FileResult.FAILED
}

fun fileType(name: String): String =
    MimeTypeMap.getSingleton()
        .getMimeTypeFromExtension(name.substringAfterLast('.', "").lowercase())
        ?: UNKNOWN_TYPE

fun clearUnfinishedFiles(context: Context) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return
    val mine = "${MediaStore.MediaColumns.IS_PENDING} = 1 AND " +
        "${MediaStore.MediaColumns.OWNER_PACKAGE_NAME} = ?"
    val unfinished = Bundle().apply {
        putString(ContentResolver.QUERY_ARG_SQL_SELECTION, mine)
        putStringArray(ContentResolver.QUERY_ARG_SQL_SELECTION_ARGS, arrayOf(context.packageName))
        putInt(MediaStore.QUERY_ARG_MATCH_PENDING, MediaStore.MATCH_INCLUDE)
    }
    runCatching { context.contentResolver.delete(downloads, unfinished) }
}

class IncomingFile private constructor(
    private val resolver: ContentResolver,
    val uri: Uri,
    private val target: FileOutputStream,
) {
    fun write(data: ByteArray) = target.write(data)

    fun finish(): String {
        target.close()
        val published = ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }
        if (resolver.update(uri, published, null, null) != 1) throw FileProblem(FileResult.FAILED)
        return resolver.query(uri, arrayOf(MediaStore.MediaColumns.DISPLAY_NAME), null, null, null)
            ?.use { if (it.moveToFirst()) it.getString(0) else null }
            ?: throw FileProblem(FileResult.FAILED)
    }

    fun drop() {
        runCatching { target.close() }
        runCatching { resolver.delete(uri, null, null) }
    }

    companion object {
        fun create(context: Context, name: String, size: Long): IncomingFile {
            val folder = context.getExternalFilesDir(null) ?: throw FileProblem(FileResult.FAILED)
            if (StatFs(folder.path).availableBytes < size) throw FileProblem(FileResult.NO_SPACE)
            val shown = name.replace(REORDERING, "").ifBlank { "file" }
            val resolver = context.contentResolver
            val values = ContentValues().apply {
                put(MediaStore.MediaColumns.DISPLAY_NAME, shown)
                put(MediaStore.MediaColumns.MIME_TYPE, fileType(shown))
                put(MediaStore.MediaColumns.IS_PENDING, 1)
            }
            val uri = resolver.insert(downloads, values) ?: throw FileProblem(FileResult.FAILED)
            val opened = runCatching { resolver.openFileDescriptor(uri, "w") }.getOrNull()
            if (opened == null) {
                resolver.delete(uri, null, null)
                throw FileProblem(FileResult.FAILED)
            }
            return IncomingFile(resolver, uri, ParcelFileDescriptor.AutoCloseOutputStream(opened))
        }
    }
}
