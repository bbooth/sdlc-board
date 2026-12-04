package com.trulinc.board

import android.util.Log
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsPropertyKey
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import com.trulinc.board.core.BoardView
import com.trulinc.board.core.Card as CardView
import com.trulinc.board.core.Colors
import com.trulinc.board.core.Details
import com.trulinc.board.core.Painted
import com.trulinc.board.core.View

/** A card's stripe and background, so tests can read the colors drawn. */
val StripeColor = SemanticsPropertyKey<Color>("StripeColor")
val TintColor = SemanticsPropertyKey<Color>("TintColor")

/** The core's color for the light or the dark theme. */
fun Colors.pick(dark: Boolean): Color {
    val c = if (dark) this.dark else light
    return Color(c.r.toInt(), c.g.toInt(), c.b.toInt())
}

/** The core's color for the theme the phone is in. */
@Composable
private fun Colors.color(): Color = pick(isSystemInDarkTheme())

/**
 * Why the board may be out of date, then the last board read: the sources'
 * ages and stale markers, a count of each state, what needs the owner and
 * what is stuck, and the stage columns side by side. Every line is worded,
 * and every color chosen, by the core, as on the desktop and web.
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
    if (board.summary.isNotEmpty()) Summary(board.summary)
    board.unsettled?.let { Text(it, fontStyle = FontStyle.Italic) }
    board.needsYouHeading?.let { Text(it, style = MaterialTheme.typography.titleMedium) }
    board.needsYou.forEach { LinkText(it.text, it.url) }
    board.stuckHeading?.let { Text(it, style = MaterialTheme.typography.titleMedium) }
    board.stuck.forEach { LinkText(it.text, it.url) }
    // Columns keep the desktop's width and scroll sideways, rather than squeezing onto a phone.
    Row(
        Modifier.horizontalScroll(rememberScrollState()).testTag("columns"),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        board.columns.forEach { column ->
            // An empty stage shows only its name and 0.
            val width = if (column.cards.isEmpty()) 72.dp else 280.dp
            Column(Modifier.width(width).testTag("column ${column.title}"), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(column.title, style = MaterialTheme.typography.titleMedium, color = column.color.color())
                Box(Modifier.fillMaxWidth().height(3.dp).background(column.color.color()))
                column.cards.forEach { TicketCard(it) }
            }
        }
    }
}

/** "2 need you · 3 working · 1 stuck · 4 waiting", each count in its state's color. */
@Composable
private fun Summary(parts: List<Painted>) {
    val dark = isSystemInDarkTheme()
    val text = buildAnnotatedString {
        parts.forEachIndexed { i, part ->
            if (i > 0) append(" · ")
            withStyle(SpanStyle(color = part.color.pick(dark))) { append(part.text) }
        }
    }
    Text(text)
}

/**
 * A card in at most five lines, none of them wrapping: id, Type,
 * priority, assignee and repo; title; state; gate and PR; sub-tickets,
 * folded. Then any rollouts in flight.
 */
@Composable
private fun TicketCard(card: CardView) {
    val dark = isSystemInDarkTheme()
    val ink = card.state?.ink?.pick(dark)
    val tint = card.state?.tint?.pick(dark)
    var open by rememberSaveable(card.id) { mutableStateOf(false) }
    val colors = if (tint != null) CardDefaults.cardColors(containerColor = tint) else CardDefaults.cardColors()
    val painted = Modifier.semantics {
        if (ink != null && tint != null) {
            this[StripeColor] = ink
            this[TintColor] = tint
        }
    }
    Card(Modifier.fillMaxWidth().testTag("card ${card.id}").then(painted), colors = colors) {
        Row(Modifier.height(IntrinsicSize.Min)) {
            if (ink != null) Box(Modifier.width(4.dp).fillMaxHeight().background(ink))
            Column(Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                    LinkText(card.id, card.url, bold = true, color = MaterialTheme.colorScheme.onSurface, oneLine = true)
                    card.typeLabel?.let { Chip(it) }
                    card.priority?.let { Small(it) }
                    card.assignee?.let { Small(it) }
                    Small(card.repoName)
                }
                Text(card.title, maxLines = 1, overflow = TextOverflow.Ellipsis)
                card.state?.let {
                    val style = MaterialTheme.typography.bodySmall
                    Text(it.line, color = ink!!, style = style, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                GateAndPr(card.details)
                Rollouts(card.details)
                card.subTicketsLine?.let { line ->
                    Row(Modifier.clickable(role = Role.Button) { open = !open }, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(if (open) "▾" else "▸", style = MaterialTheme.typography.bodySmall)
                        Text(line, style = MaterialTheme.typography.bodySmall)
                    }
                }
                if (open) card.subTickets.forEach { sub ->
                    Column(Modifier.padding(start = 12.dp * (sub.depth.toInt() + 1))) {
                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            LinkText(sub.id, sub.url)
                            Text(sub.stage)
                        }
                        sub.repo?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
                        sub.state?.let { Text(it.text, color = it.color.color(), style = MaterialTheme.typography.bodySmall) }
                        GateAndPr(sub.details)
                        Rollouts(sub.details)
                    }
                }
            }
        }
    }
}

/** The Type label, outlined in its color. */
@Composable
private fun Chip(label: Painted) {
    val color = label.color.color()
    Text(
        label.text,
        Modifier.border(1.dp, color, RoundedCornerShape(6.dp)).padding(horizontal = 4.dp),
        color = color,
        style = MaterialTheme.typography.labelSmall,
        maxLines = 1,
    )
}

@Composable
private fun Small(text: String) {
    Text(text, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis, softWrap = false)
}

/** The gate in green or red and the PR in its checks' color, on one line. */
@Composable
private fun GateAndPr(details: Details) {
    if (details.gate == null && details.pr == null) return
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        details.gate?.let {
            val color = details.gateColor?.color() ?: Color.Unspecified
            Text(it, Modifier.weight(1f, fill = false), color = color, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        details.pr?.let { LinkText(it.text, it.url, small = true, color = details.prColor?.color(), oneLine = true) }
    }
}

@Composable
private fun Rollouts(details: Details) {
    details.rollouts.forEach {
        Text(it.text, style = MaterialTheme.typography.bodySmall, color = if (it.failing) MaterialTheme.colorScheme.error else Color.Unspecified)
    }
}

/** Opens [url] in the phone's browser, or the Linear or GitHub app when one claims it. */
@Composable
private fun LinkText(text: String, url: String, bold: Boolean = false, small: Boolean = false, color: Color? = null, oneLine: Boolean = false) {
    val uri = LocalUriHandler.current
    Text(
        text,
        // A link no app on the phone handles is logged, rather than closing the app.
        Modifier.clickable(role = Role.Button) {
            runCatching { uri.openUri(url) }.onFailure { Log.w("Board", "couldn't open $url", it) }
        },
        color = color ?: MaterialTheme.colorScheme.primary,
        fontWeight = if (bold) FontWeight.Bold else null,
        style = if (small) MaterialTheme.typography.bodySmall else MaterialTheme.typography.bodyMedium,
        maxLines = if (oneLine) 1 else Int.MAX_VALUE,
        overflow = TextOverflow.Ellipsis,
    )
}
