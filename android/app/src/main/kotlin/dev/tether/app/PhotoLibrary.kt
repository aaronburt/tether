package dev.tether.app

import android.Manifest
import android.content.ContentResolver
import android.content.ContentUris
import android.content.Context
import android.content.pm.PackageManager
import android.database.ContentObserver
import android.graphics.Bitmap
import android.graphics.ImageDecoder
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.provider.MediaStore
import android.util.Size
import uniffi.tether_core.Photo
import java.io.ByteArrayOutputStream
import java.util.concurrent.Executors

private const val LIMIT = 48
private const val THUMBNAIL_SIDE = 256
private const val MAX_THUMBNAIL = 32 * 1024
private const val MAX_PHOTO = 30 * 1024 * 1024
private const val LONGEST_SIDE = 4096
private const val SETTLE = 1_000L
private val AS_STORED = setOf("image/jpeg", "image/png", "image/gif", "image/webp")

fun photoPermissions(): Array<String> = when {
    Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE -> arrayOf(
        Manifest.permission.READ_MEDIA_IMAGES,
        Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED,
    )

    Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU ->
        arrayOf(Manifest.permission.READ_MEDIA_IMAGES)

    else -> arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE)
}

fun hasPhotoAccess(context: Context): Boolean =
    photoPermissions().any { context.checkSelfPermission(it) == PackageManager.PERMISSION_GRANTED }

fun hasOnlySelectedPhotos(context: Context): Boolean =
    Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE &&
        hasPhotoAccess(context) &&
        context.checkSelfPermission(Manifest.permission.READ_MEDIA_IMAGES) !=
        PackageManager.PERMISSION_GRANTED

class PhotoLibrary(private val context: Context, private val choices: Choices) {
    private val images: Uri = MediaStore.Images.Media.EXTERNAL_CONTENT_URI
    private val worker = Executors.newSingleThreadExecutor()
    private val handler = Handler(Looper.getMainLooper())
    private var observer: ContentObserver? = null

    private val allowed get() = choices.sharePhotos && hasPhotoAccess(context)

    fun watch(changed: () -> Unit) {
        if (observer != null) return
        val announce = Runnable(changed)
        val watching = object : ContentObserver(handler) {
            override fun onChange(selfChange: Boolean) {
                handler.removeCallbacks(announce)
                handler.postDelayed(announce, SETTLE)
            }
        }
        runCatching {
            context.contentResolver.registerContentObserver(images, true, watching)
            observer = watching
        }
    }

    fun unwatch() {
        observer?.let(context.contentResolver::unregisterContentObserver)
        observer = null
    }

    fun recent(reply: (List<Photo>?) -> Unit) {
        worker.execute { reply(if (allowed) runCatching(::latest).getOrNull() else null) }
    }

    fun read(id: ULong, reply: (ByteArray?) -> Unit) {
        worker.execute {
            reply(if (allowed) runCatching { picture(id.toLong()) }.getOrNull() else null)
        }
    }

    private fun latest(): List<Photo>? {
        val query = Bundle().apply {
            putStringArray(
                ContentResolver.QUERY_ARG_SORT_COLUMNS,
                arrayOf(MediaStore.Images.Media.DATE_ADDED),
            )
            putInt(
                ContentResolver.QUERY_ARG_SORT_DIRECTION,
                ContentResolver.QUERY_SORT_DIRECTION_DESCENDING,
            )
            putInt(ContentResolver.QUERY_ARG_LIMIT, LIMIT)
        }
        val columns = arrayOf(
            MediaStore.Images.Media._ID,
            MediaStore.Images.Media.DATE_TAKEN,
            MediaStore.Images.Media.DATE_ADDED,
        )
        return context.contentResolver.query(images, columns, query, null)?.use { cursor ->
            buildList {
                while (size < LIMIT && cursor.moveToNext()) {
                    val id = cursor.getLong(0)
                    val time = cursor.getLong(1).takeIf { it > 0 } ?: (cursor.getLong(2) * 1000)
                    val thumbnail = thumbnail(id) ?: continue
                    add(Photo(id.toULong(), time, thumbnail))
                }
            }
        }
    }

    private fun thumbnail(id: Long): ByteArray? = runCatching {
        val bitmap = context.contentResolver.loadThumbnail(
            ContentUris.withAppendedId(images, id),
            Size(THUMBNAIL_SIDE, THUMBNAIL_SIDE),
            null,
        )
        listOf(75, 45)
            .asSequence()
            .map { jpeg(bitmap, it) }
            .firstOrNull { it.size <= MAX_THUMBNAIL }
    }.getOrNull()

    private fun picture(id: Long): ByteArray? {
        val uri = ContentUris.withAppendedId(images, id)
        val stored = context.contentResolver.getType(uri) in AS_STORED
        val original = if (stored) bytes(uri) else null
        if (original != null) return original
        val decoded = ImageDecoder.decodeBitmap(
            ImageDecoder.createSource(context.contentResolver, uri),
        ) { decoder, info, _ ->
            decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
            val longest = maxOf(info.size.width, info.size.height)
            if (longest > LONGEST_SIDE) {
                decoder.setTargetSize(
                    (info.size.width * LONGEST_SIDE / longest).coerceAtLeast(1),
                    (info.size.height * LONGEST_SIDE / longest).coerceAtLeast(1),
                )
            }
        }
        return jpeg(decoded, 92).takeIf { it.size <= MAX_PHOTO }
    }

    private fun bytes(uri: Uri): ByteArray? =
        context.contentResolver.openInputStream(uri)?.use { input ->
            val output = ByteArrayOutputStream()
            val buffer = ByteArray(64 * 1024)
            while (true) {
                val read = input.read(buffer)
                if (read < 0) break
                if (output.size() + read > MAX_PHOTO) return@use null
                output.write(buffer, 0, read)
            }
            output.toByteArray()
        }

    private fun jpeg(bitmap: Bitmap, quality: Int): ByteArray =
        ByteArrayOutputStream()
            .also { bitmap.compress(Bitmap.CompressFormat.JPEG, quality, it) }
            .toByteArray()
}
