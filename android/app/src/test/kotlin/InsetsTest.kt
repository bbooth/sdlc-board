import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import com.trulinc.board.MainActivity
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** AC-4: with the status bar, navigation bar and keyboard set, the app draws nothing under them. */
@RunWith(RobolectricTestRunner::class)
// Short enough that the settings form doesn't fit above the keyboard; mdpi, so a dp is a pixel.
@Config(qualifiers = "w360dp-h480dp-mdpi")
class InsetsTest {
    @get:Rule val compose = createAndroidComposeRule<MainActivity>()

    private val status = 48
    private val navigation = 60

    /** The bars, and the keyboard when [keyboard] is above 0, in pixels as a phone reports them. */
    private fun inset(keyboard: Int) {
        compose.runOnUiThread {
            val insets = WindowInsetsCompat.Builder()
                .setInsets(WindowInsetsCompat.Type.statusBars(), Insets.of(0, status, 0, 0))
                .setInsets(WindowInsetsCompat.Type.navigationBars(), Insets.of(0, 0, 0, navigation))
                .setInsets(WindowInsetsCompat.Type.ime(), Insets.of(0, 0, 0, keyboard))
                .setVisible(WindowInsetsCompat.Type.ime(), keyboard > 0)
                .build()
            ViewCompat.dispatchApplyWindowInsets(compose.activity.window.decorView, insets)
        }
        compose.waitForIdle()
    }

    private fun SemanticsNodeInteraction.bounds(): Rect = fetchSemanticsNode().boundsInRoot

    private fun bottom() = compose.onRoot().bounds().bottom

    private fun assertBetweenTheBars(node: SemanticsNodeInteraction, below: Int) {
        val b = node.bounds()
        assertTrue("$b is under the status bar", b.top >= status)
        assertTrue("$b is under the bottom $below px", b.bottom <= bottom() - below)
    }

    @Test
    fun theSettingsAndTheBoardKeepClearOfTheBarsAndTheKeyboard() {
        inset(keyboard = 0)
        assertBetweenTheBars(compose.onNodeWithText("Board settings"), navigation)
        assertBetweenTheBars(compose.onNodeWithText("Save"), navigation)

        // The last field, below the room the keyboard leaves: it has to scroll up into sight.
        compose.onNodeWithTag("secret").performClick()
        inset(keyboard = 300)
        val secret = compose.onNodeWithTag("secret").getUnclippedBoundsInRoot()
        assertTrue("$secret is under the status bar", secret.top.value >= status)
        assertTrue("$secret is under the keyboard", secret.bottom.value <= bottom() - 300)
        inset(keyboard = 0)

        compose.onNodeWithTag("url").performTextClearance()
        compose.onNodeWithTag("url").performTextInput("https://board.example")
        compose.onNodeWithText("Save").performClick()
        inset(keyboard = 0)
        assertBetweenTheBars(compose.onNodeWithText("Settings"), navigation)
    }
}
