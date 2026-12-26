package me.leoank.saarthi

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class RulesTest {
    @Test
    fun aTouchOnWhatJustCameUnderTheFingerIsNone() {
        var now = 1_000L
        val s = Settling { now }
        s.show(listOf("a", "b"))
        assertFalse(s.ready())
        now += Settling.WAIT
        assertTrue(s.ready())
        // Drawn again with the same requests, it stays ready.
        s.show(listOf("a", "b"))
        assertTrue(s.ready())
        // The first is answered: the second is where it was.
        s.show(listOf("b"))
        now += Settling.WAIT - 1
        assertFalse(s.ready())
        now += 1
        assertTrue(s.ready())
    }

    @Test
    fun wordsGoOnlyToWhatTheyWereBegunFor() {
        val a = Addressed()
        // To Claude, and nothing asked meanwhile.
        a.typed("go on", null)
        assertTrue(a.may(null))
        // A question comes while a prompt is written: held once, then it is the answer.
        assertFalse(a.may("q1"))
        assertTrue(a.may("q1"))
        // The next question is another's.
        a.typed("yes, all of it", "q1")
        assertFalse(a.may("q2"))
        // Emptied and begun again, they are for what is asked now.
        a.typed("", "q3")
        a.typed("no", "q3")
        assertTrue(a.may("q3"))
    }

    @Test
    fun anybodysScrollButOursEndsTheFollowing() {
        val f = Following()
        // Ours, to a place or to the end.
        f.saw(scrolls = true, ours = true, atEnd = false)
        f.saw(scrolls = false, ours = false, atEnd = false)
        assertTrue(f.on)
        // A wheel or a screen reader: no finger was down.
        f.saw(scrolls = true, ours = false, atEnd = true)
        f.saw(scrolls = false, ours = false, atEnd = false)
        assertFalse(f.on)
        // Back at the end it follows again.
        f.saw(scrolls = true, ours = false, atEnd = false)
        f.saw(scrolls = false, ours = false, atEnd = true)
        assertTrue(f.on)
        // Taken over from ours while it moves.
        f.saw(scrolls = true, ours = true, atEnd = false)
        f.saw(scrolls = true, ours = false, atEnd = false)
        f.saw(scrolls = false, ours = false, atEnd = false)
        assertFalse(f.on)
    }

    @Test
    fun anInterruptIsNeverHeldUpByWhatIsOnTheLine() {
        assertEquals(Interrupts.Alone, interrupts("", 0, outgoing = false))
        assertEquals(Interrupts.WithWords, interrupts("and then this", 0, outgoing = false))
        assertEquals(Interrupts.ThenPrompt, interrupts("", 1, outgoing = false))
        assertEquals(Interrupts.Alone, interrupts("and then this", 2, outgoing = true))
    }

    @Test
    fun aSessionStartsOnTheChosenMachineOrNowhere() {
        assertEquals("heron is off", cannotStart(null, "heron", "/w/parcel"))
        assertEquals("choose a folder", cannotStart("n1", "heron", " "))
        assertNull(cannotStart("n1", "heron", "/w/parcel"))
    }

    @Test
    fun aGivenProjectStandsUntilTheHubSaysOtherwise() {
        val g = Given(was = "", now = "parcel")
        assertEquals("parcel", g.over(""))
        assertFalse(g.done(""))
        // It arrived, or somebody else changed it: the hub's word.
        assertEquals("parcel", g.over("parcel"))
        assertTrue(g.done("parcel"))
        assertEquals("quill", g.over("quill"))
    }

    @Test
    fun `a turn's line says its time and its cost, and its cost alone while the time is not known`() {
        assertEquals("14.2 s · $0.004", turnEnd("14.2 s · 2.0k in · 400 out · 1.0k cached · $0.004"))
        assertEquals("$0.31", turnEnd("Done · 225.0k in · 1.1k out · $0.31"))
        assertEquals("900 ms", turnEnd("900 ms · 500 in"))
        assertEquals("Done", turnEnd("Done · 500 in"))
    }

    @Test
    fun aNotificationOffersAllowOnlyWhereItsLineIsAllOfTheCall() {
        fun may(body: String, whole: Boolean? = true, off: Boolean? = false, larger: Float = 1f, title: String = "box: allow Bash?") =
            allowedFromNotification(title, body, whole, off, larger) { '\n' !in it }
        assertTrue(may("ls -la dist"))
        assertFalse("the hub says that there is more", may("ls -la dist", whole = false))
        assertFalse("a hub of 0.30 does not say", may("ls -la dist", whole = null, off = null))
        assertFalse("its sandbox is off", may("ls", off = true))
        assertFalse("closed, its line is cut", may("gh release create v2.4 dist/* --notes-file notes.md"))
        assertFalse("with large letters sooner", may("cargo test --workspace --release", larger = 1.3f))
        assertFalse(may("ls\nrm -rf ~/work"))
        assertFalse(may("x", title = "box: allow mcp__a_server_with_a_long_name__send?"))
        assertFalse(may(""))
    }
}
