import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.UriHandler
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.assertCountEquals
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
        compose.onNodeWithText("bbooth/sdlc-board").assertExists()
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
}
