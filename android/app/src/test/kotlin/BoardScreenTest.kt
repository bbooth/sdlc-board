import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.UriHandler
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.hasText
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.width
import com.trulinc.board.StripeColor
import com.trulinc.board.TintColor
import org.robolectric.annotation.Config
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeLeft
import androidx.compose.ui.unit.Dp
import com.trulinc.board.BoardScreen
import com.trulinc.board.core.View
import com.trulinc.board.core.boardViewJson
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** AC-3, app side: the snapshots the egui render tests draw, with the same labels. */
@RunWith(RobolectricTestRunner::class)
class BoardScreenTest {
    @get:Rule val compose = createComposeRule()

    private val opened = mutableListOf<String>()

    private fun show(fixture: String, now: Long) {
        val json = File(System.getProperty("board.fixtures"), "$fixture.json").readText()
        val view = View(board = boardViewJson(json, now)!!, problem = null, problemLine = null, placeholder = null, waiting = false)
        val links = object : UriHandler {
            override fun openUri(uri: String) {
                opened += uri
            }
        }
        compose.setContent {
            CompositionLocalProvider(LocalUriHandler provides links) { BoardScreen(view, {}, {}) }
        }
    }

    private fun top(text: String): Dp = compose.onNodeWithText(text).getUnclippedBoundsInRoot().top

    private fun SemanticsNodeInteraction.scrolled() =
        fetchSemanticsNode().config[SemanticsProperties.HorizontalScrollAxisRange].value()

    @Test
    fun subTicketsAreDrawnUnderTheirTicketWithTheirStages() {
        show("sub_tickets", 1000)
        // Folded under their count until opened (TRU-44 AC-8).
        compose.onNodeWithText("TRU-9").assertDoesNotExist()
        compose.onNodeWithText("1 open sub-ticket").performSemanticsAction(SemanticsActions.OnClick)
        for (text in listOf("Spec (0)", "Build (1)", "TRU-8", "One board", "TRU-9", "· Verify", "TRU-10", "· Plan")) {
            compose.onNodeWithText(text).assertExists()
        }
        // Sub-tickets in their parent's repo don't repeat it: only the card names "r".
        compose.onAllNodesWithText("r").assertCountEquals(1)
        assertTrue(top("TRU-9") > top("TRU-8"))
        assertTrue(top("TRU-10") > top("TRU-9"))
    }

    @Test
    fun needsYouIsListedFirstAndCardsShowTheirGateAndPr() {
        show("needs_you", 1000)
        compose.onNodeWithText("2 open sub-tickets").performSemanticsAction(SemanticsActions.OnClick)
        val column = top("Build (1)")
        for (text in listOf("Approve the spec: TRU-20 A spec", "Merge: TRU-6 TRU-6: fields", "Blocked: TRU-11 Stuck", "watch: TRU-30 Later")) {
            assertTrue("$text is not above the columns", top(text) < column)
        }
        compose.onNodeWithText("Needs you (4)").assertExists()
        compose.onNodeWithText("Plan round 1: pass").assertExists()
        compose.onNodeWithText("Adversarial review round 2: pass").assertExists()
        compose.onNodeWithText("PR #4 checks pending").assertExists()
        compose.onNodeWithText("PR #2 merged").assertExists()
        val stale = "github is stale (last good read 00:06 UTC, 10 min ago): GitHub /repos/b/s/pulls: 403 rate limited"
        assertTrue(top(stale) < column)
        compose.onAllNodesWithText("linear is stale", substring = true).assertCountEquals(0)
        compose.onNodeWithText("Last refreshed: linear 0 s ago, github 10 min ago").assertExists()
        // The card names its repo without the owner; a sub-ticket elsewhere names it in full.
        compose.onNodeWithText("sdlc-board").assertExists()
        compose.onNodeWithText("bbooth/booking").assertExists()

        compose.onNodeWithText("Merge: TRU-6 TRU-6: fields").performClick()
        // Its click action, not a tap: the card sits below the test screen's fold.
        compose.onNodeWithText("PR #4 checks pending").performSemanticsAction(SemanticsActions.OnClick)
        assertEquals(listOf("https://github.com/b/s/pull/1", "https://github.com/b/s/pull/4"), opened)
    }

    @Test
    fun aCardShowsItsRolloutsStepWeightAndAnalysis() {
        show("rollouts", 0)
        compose.onNodeWithText("web: step 2 of 5 at 20%, Paused, analysis Running").assertExists()
        compose.onNodeWithText("identity: step 1 of 3 at 0%, Aborted").assertExists()
        compose.onAllNodesWithText(": step ", substring = true).assertCountEquals(2)
    }

    // AC-4: columns wider than the phone scroll sideways by touch.
    @Test
    fun theColumnsScrollByTouch() {
        show("sub_tickets", 1000)
        val columns = compose.onNodeWithTag("columns")
        assertEquals(0f, columns.scrolled())
        columns.performTouchInput { swipeLeft() }
        assertTrue(columns.scrolled() > 0f)
    }

    private fun layout(text: String): TextLayoutResult {
        val results = mutableListOf<TextLayoutResult>()
        compose.onNodeWithText(text, useUnmergedTree = true).performSemanticsAction(SemanticsActions.GetTextLayoutResult) { it(results) }
        return results.first()
    }

    private fun color(text: String): Color = layout(text).layoutInput.style.color

    /** The color of [part] within the text [line]. */
    private fun spanColor(line: String, part: String): Color {
        val text = layout(line).layoutInput.text
        return text.spanStyles.first { text.text.substring(it.start, it.end) == part }.item.color
    }

    private fun card(id: String) = compose.onNodeWithTag("card $id", useUnmergedTree = true).fetchSemanticsNode().config

    /**
     * How many lines of text the card takes, counting text side by side as
     * one. Unclipped bounds: the card may be scrolled off the test's screen.
     */
    private fun lines(id: String): Int {
        val card = compose.onNodeWithTag("card $id", useUnmergedTree = true).getUnclippedBoundsInRoot()
        val texts = compose.onAllNodes(hasText("", substring = true), useUnmergedTree = true)
        val ys = (0 until texts.fetchSemanticsNodes().size).map { texts[it].getUnclippedBoundsInRoot() }
            .filter { it.left >= card.left && it.right <= card.right && it.top >= card.top && it.bottom <= card.bottom }
            .map { (it.top + it.bottom).value / 2 }
            .sorted()
        var lines = 0
        var last = Float.NEGATIVE_INFINITY
        for (y in ys) {
            if (y - last > 4f) lines++
            last = y
        }
        return lines
    }

    private fun light(light: Long, dark: Long, isDark: Boolean) = Color(if (isDark) dark else light)

    // TRU-44 AC-6, AC-7 and AC-9 on Android: the fixture egui draws, in the
    // core's words and the palette's colors, in the phone's theme.
    private fun eachStateIsDrawnInItsColors(dark: Boolean) {
        show("states", 10000)
        val summary = "2 need you · 2 working · 3 stuck · 1 waiting"
        assertTrue(top(summary) < top("Needs you (2)"))
        assertTrue(top("Needs you (2)") < top("Stuck (3)"))
        assertTrue(top("Stuck (3)") < top("Build (1)"))
        compose.onNodeWithText("TRU-63 Draw the states · CI red for 1 h, no push").assertExists()
        assertEquals(light(0xFFB45309, 0xFFFBBF24, dark), spanColor(summary, "2 need you"))
        assertEquals(light(0xFFB91C1C, 0xFFF87171, dark), spanColor(summary, "3 stuck"))
        val states = mapOf(
            "TRU-60" to Triple("Working · moved 4 min ago", light(0xFF1D4ED8, 0xFF60A5FA, dark), light(0xFFDBEAFE, 0xFF172554, dark)),
            "TRU-61" to Triple("Needs you · approve the spec · moved 10 min ago", light(0xFFB45309, 0xFFFBBF24, dark), light(0xFFFEF3C7, 0xFF3A2A0C, dark)),
            "TRU-67" to Triple("Stuck · no activity for 3 h", light(0xFFB91C1C, 0xFFF87171, dark), light(0xFFFEE2E2, 0xFF450A0A, dark)),
            "TRU-66" to Triple("Waiting · in Outcome · moved 3 h ago", light(0xFF4B5563, 0xFF9CA3AF, dark), light(0xFFF3F4F6, 0xFF262A31, dark)),
        )
        for ((id, s) in states) {
            val (line, ink, tint) = s
            assertEquals(id, ink, color(line))
            assertEquals(id, ink, card(id)[StripeColor])
            assertEquals(id, tint, card(id)[TintColor])
        }
        assertEquals(light(0xFF15803D, 0xFF4ADE80, dark), color("Plan round 1: pass"))
        assertEquals(light(0xFFB91C1C, 0xFFF87171, dark), color("Adversarial review round 1: fail"))
        assertEquals(light(0xFFA16207, 0xFFFACC15, dark), color("PR #22 checks pending"))
        assertEquals(light(0xFF15803D, 0xFF4ADE80, dark), color("PR #23 checks pass"))
        assertEquals(light(0xFF7C3AED, 0xFFC4B5FD, dark), color("Feature"))
        assertEquals(light(0xFF475569, 0xFFCBD5E1, dark), color("Intake (0)"))
        assertEquals(light(0xFF1D4ED8, 0xFF93C5FD, dark), color("Build (1)"))
    }

    @Test
    fun eachStateIsDrawnInItsColorsInTheLightTheme() = eachStateIsDrawnInItsColors(dark = false)

    @Test
    @Config(qualifiers = "+night")
    fun eachStateIsDrawnInItsColorsInTheDarkTheme() = eachStateIsDrawnInItsColors(dark = true)

    // TRU-44 AC-8 on Android: an empty stage is narrow, every card fits in five
    // lines, and sub-tickets fold under their count until tapped.
    @Test
    fun cardsAreDenseAndSubTicketsFold() {
        show("states", 10000)
        assertTrue(compose.onNodeWithTag("column Intake (0)").getUnclippedBoundsInRoot().width < 100.dp)
        assertTrue(compose.onNodeWithTag("column Spec (1)").getUnclippedBoundsInRoot().width >= 280.dp)
        for (id in listOf("TRU-60", "TRU-61", "TRU-62", "TRU-64", "TRU-65", "TRU-66", "TRU-67", "TRU-68")) {
            assertTrue("$id takes ${lines(id)} lines", lines(id) <= 5)
        }
        // The epic carries Type, priority, assignee, repo, state, gate, PR and its sub-tickets' count.
        assertEquals(5, lines("TRU-62"))
        for (text in listOf("Feature", "High", "Bug", "Urgent", "Chore", "Medium")) compose.onNodeWithText(text).assertExists()
        compose.onAllNodesWithText("Brad Booth").assertCountEquals(2)
        compose.onNodeWithText("Stuck · CI red for 1 h, no push").assertDoesNotExist()
        compose.onNodeWithText("3/4 sub-tickets done").performSemanticsAction(SemanticsActions.OnClick)
        compose.onNodeWithText("Stuck · CI red for 1 h, no push").assertExists()
        compose.onNodeWithText("PR #21 checks fail").assertExists()
    }
}
