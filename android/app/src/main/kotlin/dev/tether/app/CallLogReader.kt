package dev.tether.app

import android.content.Context
import android.net.Uri
import android.provider.CallLog
import android.provider.ContactsContract
import uniffi.tether_core.CallEntry
import uniffi.tether_core.CallKind

fun readRecentCalls(
    context: Context,
    withContacts: Boolean,
    limit: Int = 50,
): List<CallEntry> {
    if (limit <= 0) return emptyList()
    val projection = arrayOf(
        CallLog.Calls._ID,
        CallLog.Calls.NUMBER,
        CallLog.Calls.TYPE,
        CallLog.Calls.DATE,
        CallLog.Calls.DURATION,
    )
    val calls = mutableListOf<CallEntry>()
    val names = HashMap<String, String>()
    return try {
        context.contentResolver.query(
            CallLog.Calls.CONTENT_URI,
            projection,
            null,
            null,
            "${CallLog.Calls.DATE} DESC",
        )?.use { cursor ->
            val idColumn = cursor.getColumnIndex(CallLog.Calls._ID)
            val numberColumn = cursor.getColumnIndex(CallLog.Calls.NUMBER)
            val typeColumn = cursor.getColumnIndex(CallLog.Calls.TYPE)
            val dateColumn = cursor.getColumnIndex(CallLog.Calls.DATE)
            val durationColumn = cursor.getColumnIndex(CallLog.Calls.DURATION)
            if (
                idColumn < 0 ||
                numberColumn < 0 ||
                typeColumn < 0 ||
                dateColumn < 0 ||
                durationColumn < 0
            ) {
                return emptyList()
            }
            while (cursor.moveToNext() && calls.size < limit) {
                val key = cursor.getString(idColumn).orEmpty()
                if (key.isEmpty()) continue
                val number = cursor.getString(numberColumn).orEmpty()
                val name = if (withContacts && number.isNotBlank()) {
                    names.getOrPut(number) { lookupName(context, number) }
                } else {
                    ""
                }
                calls.add(
                    CallEntry(
                        key = key,
                        number = number,
                        name = name,
                        kind = callKind(cursor.getInt(typeColumn)),
                        time = cursor.getLong(dateColumn),
                        duration = cursor.getLong(durationColumn).coerceAtLeast(0L).toULong(),
                    ),
                )
            }
        }
        calls
    } catch (denied: SecurityException) {
        emptyList()
    }
}

private fun callKind(type: Int): CallKind = when (type) {
    CallLog.Calls.INCOMING_TYPE -> CallKind.INCOMING
    CallLog.Calls.OUTGOING_TYPE -> CallKind.OUTGOING
    CallLog.Calls.MISSED_TYPE -> CallKind.MISSED
    CallLog.Calls.REJECTED_TYPE -> CallKind.REJECTED
    CallLog.Calls.BLOCKED_TYPE -> CallKind.BLOCKED
    CallLog.Calls.VOICEMAIL_TYPE -> CallKind.VOICEMAIL
    else -> CallKind.OTHER
}

internal fun lookupName(context: Context, number: String): String {
    val uri = Uri.withAppendedPath(
        ContactsContract.PhoneLookup.CONTENT_FILTER_URI,
        Uri.encode(number),
    )
    return try {
        context.contentResolver.query(
            uri,
            arrayOf(ContactsContract.PhoneLookup.DISPLAY_NAME),
            null,
            null,
            null,
        )?.use { cursor ->
            val nameColumn = cursor.getColumnIndex(ContactsContract.PhoneLookup.DISPLAY_NAME)
            if (nameColumn >= 0 && cursor.moveToFirst()) {
                cursor.getString(nameColumn).orEmpty()
            } else {
                ""
            }
        }.orEmpty()
    } catch (denied: SecurityException) {
        ""
    }
}
