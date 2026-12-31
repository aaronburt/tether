package dev.tether.app

import android.content.ContentUris
import android.content.Intent
import android.net.Uri
import android.provider.MediaStore
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tether_core.FileResult
import java.io.File

@RunWith(AndroidJUnit4::class)
class FilesTest {
    private val app = ApplicationProvider.getApplicationContext<TetherApp>()
    private val content = ByteArray(100_000) { (it * 7 % 253).toByte() }
    private val made = mutableListOf<Uri>()

    @After
    fun removeFiles() = made.forEach { app.contentResolver.delete(it, null, null) }

    private fun receive(name: String): Pair<IncomingFile, String> {
        val file = IncomingFile.create(app, name, content.size.toLong())
        made += file.uri
        file.write(content.copyOfRange(0, 45_000))
        file.write(content.copyOfRange(45_000, content.size))
        return file to file.finish()
    }

    @Test
    fun aReceivedFileCanBeReadBackFromAnyPlace() {
        val (file, name) = receive("tether files test.txt")
        assertEquals("tether files test.txt", name)
        checkNotNull(OutgoingFile.open(app, file.uri)).use { opened ->
            assertEquals(name, opened.name)
            assertEquals(content.size.toLong(), opened.size)
            assertArrayEquals(content.copyOfRange(60_000, 70_000), opened.read(60_000, 10_000))
            assertArrayEquals(content.copyOfRange(0, 10), opened.read(0, 10))
            assertNull(opened.read(99_999, 2))
        }
    }

    @Test
    fun aSecondFileWithTheSameNameReplacesNothing() {
        val (first, _) = receive("tether files twice.unknownending")
        val (second, name) = receive("tether files twice.unknownending")
        assertNotEquals(first.uri, second.uri)
        assertNotEquals("tether files twice.unknownending", name)
        assertArrayEquals(content, app.contentResolver.openInputStream(first.uri)!!.use { it.readBytes() })
    }

    @Test
    fun aDroppedFileLeavesNothing() {
        val file = IncomingFile.create(app, "tether files dropped.txt", 5)
        file.write(byteArrayOf(1, 2))
        file.drop()
        val left = app.contentResolver.query(file.uri, null, null, null, null)?.use { it.count }
        assertEquals(0, left)
    }

    @Test
    fun aFileLargerThanThePhoneIsRefusedBeforeItStarts() {
        val refused = assertThrows(FileProblem::class.java) {
            IncomingFile.create(app, "tether files huge.bin", Long.MAX_VALUE)
        }
        assertEquals(FileResult.NO_SPACE, refused.result)
    }

    @Test
    fun aNameCannotHideItsRealEnding() {
        val (_, name) = receive("tether files gnp.\u202Etxt")
        assertEquals("tether files gnp.txt", name)
    }

    @Test
    fun onlyContentOfOtherAppsCanBeShared() {
        val private = File(app.filesDir, "private").apply { writeText("secret") }
        assertNull(OutgoingFile.open(app, Uri.fromFile(private)))
        private.delete()
        val missing = ContentUris.withAppendedId(MediaStore.Downloads.EXTERNAL_CONTENT_URI, Long.MAX_VALUE)
        assertNull(OutgoingFile.open(app, missing))
    }

    @Test
    fun oneOrSeveralFilesAreFoundInAShare() {
        val one = Uri.parse("content://example/1")
        val two = Uri.parse("content://example/2")
        val single = Intent(Intent.ACTION_SEND).putExtra(Intent.EXTRA_STREAM, one)
        val several = Intent(Intent.ACTION_SEND_MULTIPLE)
            .putParcelableArrayListExtra(Intent.EXTRA_STREAM, arrayListOf(one, two))
        assertEquals(listOf(one), sharedFiles(single))
        assertEquals(listOf(one, two), sharedFiles(several))
        assertEquals(emptyList<Uri>(), sharedFiles(Intent(Intent.ACTION_SEND)))
    }
}
