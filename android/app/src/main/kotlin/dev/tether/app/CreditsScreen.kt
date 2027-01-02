package dev.tether.app

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
fun CreditsScreen(back: () -> Unit) {
    val context = LocalContext.current
    val groups = remember { loadCredits(context) }
    val scroll = rememberScrollState()
    var opened by rememberSaveable { mutableStateOf<String?>(null) }
    val credit = groups.flatMap { it.credits }.firstOrNull { it.name == opened }
    if (credit != null) {
        BackHandler { opened = null }
        CreditScreen(credit) { opened = null }
        return
    }
    Column(Modifier.fillMaxSize().statusBarsPadding()) {
        BackBar("Credits", back)
        Column(
            Modifier
                .verticalScroll(scroll)
                .navigationBarsPadding()
                .padding(start = 20.dp, end = 20.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            val soft = MaterialTheme.colorScheme.onSurfaceVariant
            Text(
                "Tether uses code from these projects. Thank you to everyone who makes them.",
                color = soft,
            )
            for (group in groups) {
                Text(group.name, color = soft, fontWeight = FontWeight.Medium)
                for (entry in group.credits) {
                    OpenRow(entry.name, "${entry.by} · ${entry.licence}") { opened = entry.name }
                }
            }
        }
    }
}

@Composable
private fun CreditScreen(credit: Credit, back: () -> Unit) {
    val context = LocalContext.current
    val browser = LocalUriHandler.current
    val terms = remember(credit) { licenceText(context, credit) }
    var unopened by remember { mutableStateOf(false) }
    val soft = MaterialTheme.colorScheme.onSurfaceVariant
    Column(Modifier.fillMaxSize().statusBarsPadding()) {
        BackBar(credit.name, back)
        Column(
            Modifier
                .verticalScroll(rememberScrollState())
                .navigationBarsPadding()
                .padding(start = 20.dp, end = 20.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text("${credit.purpose}. By ${credit.by}.", color = soft)
            SecondaryButton("Open project page") {
                unopened = runCatching { browser.openUri(credit.link) }.isFailure
            }
            if (unopened) {
                Text(
                    "No app on this phone can open ${credit.link}",
                    color = MaterialTheme.colorScheme.error,
                )
            }
            Text("Licence: ${credit.licence}", fontWeight = FontWeight.Bold, fontSize = 17.sp)
            SelectionContainer { Text(terms, color = soft, fontSize = 13.sp) }
        }
    }
}
