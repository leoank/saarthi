package me.leoank.saarthi

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.yield
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.saarthi_core.CommandInfo
import uniffi.saarthi_core.CommandList
import uniffi.saarthi_core.CommandOf

/** When the session is asked and what closes the menu. What is typed of a name and the lines' order are the core's, and tested there; here a
 *  short word stands for each. */
class SlashTest {
    private val all = listOf("compact" to "<what>", "context" to "", "review" to "").map { (n, h) -> CommandInfo(n, "About $n", h, CommandOf.AGENT) }

    private inner class Box(private val told: suspend () -> CommandList?) {
        var text by mutableStateOf("")
        var may by mutableStateOf(true)
        var asked = 0
        /** Each time that it began to open, with how many lines. */
        val opened = mutableListOf<Int?>()
        val menu = SlashMenu(
            { t -> t.takeIf { it.startsWith("/") && it.none(Char::isWhitespace) && it.count { c -> c == '/' } == 1 }?.drop(1) },
            { of, t -> of.filter { it.name.startsWith(t.drop(1)) } },
            { "/" + it.name + if (it.hint.isEmpty()) "" else " " },
            Dispatchers.Unconfined,
        )
        val lines get() = menu.lines?.map { it.name }

        suspend fun type(t: String) { text = t; settle() }
        suspend fun settle() = repeat(20) { Snapshot.sendApplyNotifications(); yield() }
        suspend fun follow() = menu.run({ text }, { may }, { opened += menu.lines?.size }) { asked++; told() }
    }

    private fun box(told: suspend () -> CommandList? = { CommandList(all, "") }, writes: Boolean = true, what: suspend Box.() -> Unit) = runBlocking {
        val b = Box(told)
        if (writes) b.menu.begins()
        val job = launch(start = CoroutineStart.UNDISPATCHED) { b.follow() }
        b.settle()
        b.what()
        job.cancel()
    }

    @Test
    fun itOpensOnceWithItsLinesAndNarrowsWithoutAskingAgain() = box {
        type("/")
        assertTrue(menu.open)
        type("/con")
        assertEquals(listOf("context"), lines)
        type("/cox")
        assertTrue("it says that there is none", menu.open && lines!!.isEmpty())
        type("/")
        assertEquals(listOf("compact", "context", "review"), lines)
        assertEquals(1, asked)
        assertEquals("it was raised with all of them there", listOf<Int?>(3), opened)
        // A blank, a path, and the slash taken back: gone, and asked anew the next time.
        for (t in listOf("/co x", "/etc/hosts", "")) {
            type("/"); assertTrue(t, menu.open)
            type(t); assertFalse(t, menu.open)
        }
        assertEquals(3, asked)
    }

    @Test
    fun aListThatComesLateFindsWhatWasTypedMeanwhileOrNobody() {
        val told = CompletableDeferred<CommandList?>()
        box({ told.await() }) {
            type("/"); type("/re")
            assertFalse(menu.open)
            assertNull(lines)
            told.complete(CommandList(all, "")); settle()
            assertEquals(listOf("review"), lines)
            assertEquals(listOf<Int?>(1), opened)
        }
        val late = CompletableDeferred<CommandList?>()
        box({ late.await() }) {
            type("/"); type("/x y")
            late.complete(CommandList(all, "")); settle()
            assertFalse(menu.open)
            assertNull(lines)
        }
    }

    @Test
    fun withoutAListThereIsNoMenu() {
        for (none in listOf(null, CommandList(emptyList(), "it runs at a terminal"), CommandList(emptyList(), ""))) box({ none }) {
            type("/"); type("/co")
            assertFalse(menu.open)
            assertNull(lines)
            assertTrue(opened.isEmpty())
        }
    }

    @Test
    fun closedByHandItStaysAwayUntilAnotherSlash() = box {
        type("/")
        menu.shut(); settle()
        assertFalse(menu.open)
        assertEquals("its lines are there while it goes", 3, lines!!.size)
        menu.rests()
        assertNull(lines)
        type("/c")
        assertFalse(menu.open)
        type(""); type("/")
        assertTrue(menu.open)
    }

    @Test
    fun aPickedOneIsOnTheLineAndTheMenuIsDone() = box {
        type("/c")
        type(menu.pick(all[0]))
        assertEquals("/compact ", text)
        assertFalse(menu.open)
        assertEquals("/compact " to "<what>", menu.hint)
        // One that takes no words has no blank after it, and is done all the same.
        type("/con")
        type(menu.pick(all[1]))
        assertEquals("/context", text)
        assertFalse(menu.open)
        assertNull(menu.hint)
        type("/contex")
        assertTrue("a letter taken back asks again", menu.open)
        // Typed whole it has its hint too.
        type("/compact"); type("/compact ")
        assertEquals("/compact " to "<what>", menu.hint)
    }

    /** Their small letters are of another length than they are, or a letter of theirs is of several signs. */
    @Test
    fun aNameInAnyScriptIsPutOnTheLineAsItIs() {
        val names = listOf("\u212a\u0130\u0130x", "\u0938\u093e\u0930\u0925\u0940", "\ud83d\ude80-ship", "same", "same").map { CommandInfo(it, "", "<what>", CommandOf.PERSON) }
        box({ CommandList(names, "") }) {
            type("/")
            assertEquals(names.map { it.name }, lines)
            for (c in names) {
                type("/"); type("/" + c.name.take(1))
                val put = menu.pick(c)
                assertEquals("/${c.name} ", put)
                type(put)
                assertFalse(menu.open)
                assertEquals(put to "<what>", menu.hint)
            }
        }
    }

    @Test
    fun itGoesWhenSomethingNeedsThePersonAndDoesNotComeMeanwhile() = box {
        type("/")
        may = false; settle()
        assertFalse(menu.open)
        type("/c")
        assertFalse(menu.open)
        may = true; settle()
        assertTrue(menu.open)
    }

    @Test
    fun aSlashThatWasKeptWaitsUntilSomebodyWrites() = box(writes = false) {
        type("/co")
        assertFalse(menu.open)
        assertEquals(0, asked)
        menu.begins(); settle()
        assertTrue(menu.open)
    }

    @Test
    fun halfALineSaysThatItGoesOn() {
        assertEquals(234, roomFor(400, 52))
        assertEquals(182, roomFor(233, 52))
        assertEquals(78, roomFor(80, 52))
        assertEquals("a whole one where there is no more", 52, roomFor(70, 52))
        assertEquals(0, roomFor(51, 52))
        assertEquals(0, roomFor(-20, 52))
    }
}
