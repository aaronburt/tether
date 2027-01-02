package dev.tether.app

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject

private const val THIS_APP = "android"

data class Credit(
    val name: String,
    val by: String,
    val purpose: String,
    val link: String,
    val licence: String,
    val text: String,
)

data class CreditGroup(val name: String, val credits: List<Credit>)

fun loadCredits(context: Context): List<CreditGroup> =
    JSONArray(asset(context, "credits.json")).objects()
        .map { group ->
            CreditGroup(
                name = group.getString("name"),
                credits = group.getJSONArray("credits").objects()
                    .filter { THIS_APP in it.getJSONArray("apps").strings() }
                    .map(::credit),
            )
        }
        .filter { it.credits.isNotEmpty() }

fun licenceText(context: Context, credit: Credit): String =
    flowing(asset(context, "licences/${credit.text}.txt"))

internal fun flowing(text: String): String =
    text.split(Regex("\n\\s*\n"))
        .map { paragraph ->
            paragraph.lines()
                .map(String::trim)
                .filter { line -> line.any(Char::isLetterOrDigit) }
                .joinToString(" ")
        }
        .filter(String::isNotEmpty)
        .joinToString("\n\n")

private fun credit(entry: JSONObject) = Credit(
    name = entry.getString("name"),
    by = entry.getString("by"),
    purpose = entry.getString("purpose"),
    link = entry.getString("link"),
    licence = entry.getString("licence"),
    text = entry.getString("text"),
)

private fun asset(context: Context, name: String) =
    context.assets.open(name).bufferedReader().use { it.readText() }

private fun JSONArray.objects() = List(length(), ::getJSONObject)

private fun JSONArray.strings() = List(length(), ::getString)
