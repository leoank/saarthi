package me.leoank.saarthi

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class DraftTest {
    /** A line on which [text] was written and saved, at 10 of the hub's time. */
    private fun saved(text: String) = Draft().apply {
        typed(text, 0)
        assertEquals(text, save())
        saved(10)
    }

    @Test
    fun whatIsTakenLeavesTheLineAndWhatWasWrittenSinceStays() {
        val d = saved("look at it")
        d.goes()
        d.taken("look at it", 100)
        assertEquals("", d.text)
        // The hub empties its own; until it says so, it is told.
        assertTrue(d.unsaved)
        d.heard("", 20)
        assertFalse(d.unsaved)
        assertEquals("", Draft.rest("look at it ", "look at it "))
        assertEquals("and more", Draft.rest("look at it", "look at it and more"))
        assertEquals("first", Draft.rest("look at it", "first look at it"))
        assertEquals("two words", Draft.rest("look at teh", "look at two words"))
        assertEquals("a keyboard mends its word", "", Draft.rest("look at teh", "look at the"))
        assertEquals("an older one had come back", "", Draft.rest("look at it", "look"))
    }

    @Test
    fun whatNobodySaidArrivedGoesAgainByTheSameId() {
        val d = saved("look at it")
        val first = d.goes()
        d.failed()
        assertEquals(first, d.goes())
        d.failed()
        d.typed("look at it all", 0)
        assertTrue(first != d.goes())
    }

    @Test
    fun anOlderWordOfTheHubsTakesNothingBack() {
        val d = Draft()
        d.typed("first", 0)
        d.save()
        d.typed("first and more", 1)
        // The echo comes while it is newer here, and again after the newer one was saved.
        d.heard("first", 10)
        assertEquals("first and more", d.text)
        d.saved(10)
        assertEquals("first and more", d.save())
        d.saved(20)
        d.heard("first", 10)
        assertEquals("first and more", d.text)
        assertFalse(d.unsaved)
    }

    @Test
    fun aSaveThatReachesTheHubAfterThePromptComesNotBackAndIsPutRight() {
        val d = Draft()
        d.typed("sent", 0)
        assertEquals("sent", d.save())
        d.goes()
        assertNull("one at a time, and none while it goes", d.save())
        d.taken("sent", 1)
        d.heard("", 20)
        // The hub took them in the other order: its word is our own save, by the watch or as the answer.
        d.heard("sent", 21)
        assertEquals("", d.text)
        d.saved(21)
        assertEquals("", d.text)
        assertEquals("the hub is told", "", d.save())
        d.saved(22)
        assertFalse(d.unsaved)
    }

    @Test
    fun aSaveWithoutAnAnswerComesNotBackEither() {
        val d = Draft()
        d.typed("sent", 0)
        d.save()
        d.goes()
        d.saved(null)
        d.taken("sent", 1)
        d.heard("", 20)
        d.heard("sent", 21)
        assertEquals("", d.text)
        assertTrue(d.unsaved)
        // But another's word with the same letters is another's.
        d.save()
        d.saved(22)
        d.heard("sent", 30)
        assertEquals("sent", d.text)
    }

    @Test
    fun whatFailedStaysUntilTheSessionShowsIt() {
        val d = saved("look at it ")
        d.goes()
        d.failed()
        assertEquals("look at it ", d.text)
        assertFalse(d.shows("something else"))
        assertTrue(d.shows("look at it"))
        assertEquals("", d.text)
        // Changed since, it is the person's.
        val e = saved("look at it")
        e.goes()
        e.failed()
        e.typed("look at it, and there", 1)
        assertTrue(e.shows("look at it"))
        assertEquals("look at it, and there", e.text)
        assertFalse("once", e.shows("look at it"))
    }

    @Test
    fun oneThatFailedLeavesWhenTheHubHasEmptiedIt() {
        val d = saved("look at it")
        d.goes()
        d.heard("", 20)
        assertEquals("it is not known yet", "look at it", d.text)
        d.failed()
        assertEquals("", d.text)
        // One the hub never had is nowhere else, and stays.
        val e = Draft()
        e.typed("nowhere else", 0)
        e.goes()
        e.failed()
        e.heard("", 0, asked = 0)
        assertEquals("nowhere else", e.text)
    }

    @Test
    fun anothersWordTakesThePlaceOfWhatIsSavedAndOfNothingElse() {
        val d = saved("mine")
        d.heard("theirs", 20)
        assertEquals("theirs", d.text)
        d.typed("theirs and mine", 1)
        d.heard("theirs again", 30)
        assertEquals("theirs and mine", d.text)
        assertEquals("theirs and mine", d.save())
        // Asked for, an empty one has no time: with a word since, the answer is old.
        d.saved(40)
        d.heard("", 0, asked = 30)
        assertEquals("theirs and mine", d.text)
        d.heard("", 0, asked = 40)
        assertEquals("", d.text)
    }

    @Test
    fun whatIsTypedBeforeTheHubIsHeardIsKept() {
        val d = Draft("kept by an older app")
        d.heard("the hub's", 10)
        assertEquals("the hub's", d.text)
        val e = Draft()
        e.typed("quick", 0)
        e.heard("", 0, asked = 0)
        assertEquals("quick", e.text)
        assertTrue(e.unsaved)
        // Typed without a link, and the app ended: the hub has the older one.
        val f = Draft("older and newer", agreed = "older", at = 10)
        f.heard("older", 10)
        f.heard("", 0, asked = 10)
        assertEquals("older and newer", f.text)
    }

    @Test
    fun aKeyboardWritesItsLastWordAgainOnTheEmptyLine() {
        val d = saved("look at the queue ")
        d.goes()
        d.taken("look at the queue ", 1_000)
        d.typed("queue", 1_100)
        assertEquals("", d.text)
        d.typed("q", 1_150)
        assertEquals("q", d.text)
        d.typed("", 1_160)
        d.typed("queue", 1_000 + Draft.AGAIN_MS)
        assertEquals("queue", d.text)
    }
}
