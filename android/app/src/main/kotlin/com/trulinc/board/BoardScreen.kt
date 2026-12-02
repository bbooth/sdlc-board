package com.trulinc.board

import android.util.Log
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.trulinc.board.core.BoardView
import com.trulinc.board.core.Card as CardView
import com.trulinc.board.core.Details
import com.trulinc.board.core.View

/**
 * Why the board may be out of date, then the last board read: the sources'
 * ages and stale markers, what needs the owner, and the stage columns side
 * by side. Every line is worded by the core, as on the desktop and web.
 */
@Composable
fun BoardScreen(view: View?, onRefresh: () -> Unit, onSettings: () -> Unit, modifier: Modifier = Modifier) {
    Column(modifier.verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Button(onRefresh, enabled = view?.waiting != true) { Text(if (view?.waiting == true) "Reading…" else "Refresh") }
            OutlinedButton(onSettings) { Text("Settings") }
        }
        view?.problemLine?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        view?.placeholder?.let { Text(it) }
        view?.board?.let { Board(it) }
    }
}

@Composable
private fun Board(board: BoardView) {
    Text(board.refreshed, style = MaterialTheme.typography.bodySmall)
    board.stale.forEach { Text(it, color = MaterialTheme.colorScheme.error) }
    board.needsYouHeading?.let { Text(it, style = MaterialTheme.typography.titleMedium) }
    board.needsYou.forEach { LinkText(it.text, it.url) }
    // Columns keep the desktop's width and scroll sideways, rather than squeezing onto a phone.
    Row(
        Modifier.horizontalScroll(rememberScrollState()).testTag("columns"),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        board.columns.forEach { column ->
            Column(Modifier.width(280.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(column.title, style = MaterialTheme.typography.titleMedium)
                column.cards.forEach { TicketCard(it) }
            }
        }
    }
}

@Composable
private fun TicketCard(card: CardView) {
    Card(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            LinkText(card.id, card.url, bold = true)
            Text(card.title)
            Text(card.repo, style = MaterialTheme.typography.bodySmall)
            Details(card.details)
            card.subTickets.forEach { sub ->
                Column(Modifier.padding(start = 12.dp * (sub.depth.toInt() + 1))) {
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        LinkText(sub.id, sub.url)
                        Text(sub.stage)
                    }
                    sub.repo?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
                    Details(sub.details)
                }
            }
        }
    }
}

@Composable
private fun Details(details: Details) {
    details.gate?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
    details.pr?.let { LinkText(it.text, it.url, small = true) }
    details.rollouts.forEach {
        Text(it.text, style = MaterialTheme.typography.bodySmall, color = if (it.failing) MaterialTheme.colorScheme.error else Color.Unspecified)
    }
}

/** Opens [url] in the phone's browser, or the Linear or GitHub app when one claims it. */
@Composable
private fun LinkText(text: String, url: String, bold: Boolean = false, small: Boolean = false) {
    val uri = LocalUriHandler.current
    Text(
        text,
        // A link no app on the phone handles is logged, rather than closing the app.
        Modifier.clickable(role = Role.Button) {
            runCatching { uri.openUri(url) }.onFailure { Log.w("Board", "couldn't open $url", it) }
        },
        color = MaterialTheme.colorScheme.primary,
        fontWeight = if (bold) FontWeight.Bold else null,
        style = if (small) MaterialTheme.typography.bodySmall else MaterialTheme.typography.bodyMedium,
    )
}
