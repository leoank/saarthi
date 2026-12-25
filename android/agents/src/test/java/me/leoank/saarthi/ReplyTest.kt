package me.leoank.saarthi

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test
import uniffi.saarthi_core.Question

class ReplyTest {
    private fun question(text: String, header: String = "", several: Boolean = false) = Question(text, header, several, listOf("$text 1", "$text 2", "$text 3"), listOf("", "", ""))
    private val asked = listOf(question("a"), question("b"), question("c", several = true), question("d"))

    @Test
    fun eachAnswerGoesOnToTheNextThatIsOpenAndAtTheEndToAllOfThem() {
        val r = Reply()
        r.pick(asked[0], "a 2")
        r.goOn(asked)
        assertEquals(1, r.at)
        // One is passed over, and it is gone back to before the end.
        r.at = 2
        r.pick(asked[2], "c 1")
        r.pick(asked[2], "c 3")
        r.pick(asked[2], "c 1")
        r.goOn(asked)
        assertEquals(3, r.at)
        r.say(asked, "my own")
        assertEquals(1, r.at)
        r.say(asked, "3")
        assertEquals("all of them", 4, r.at)
        assertEquals(mapOf("a" to listOf("a 2"), "b" to listOf("b 3"), "c" to listOf("c 3"), "d" to listOf("my own")), r.answers(asked))
        // One is changed: the rest stands, and it goes back to all of them.
        r.at = 3
        r.pick(asked[3], "d 1")
        r.goOn(asked)
        assertEquals(4, r.at)
        assertEquals(listOf("d 1"), r.answers(asked)["d"])
    }

    @Test
    fun whatIsTypedIsANumberOnlyWhereOneIsMeant() {
        val r = Reply()
        r.say(asked, "4")
        assertEquals("there is no fourth", listOf("4"), r.answers(asked)["a"])
        r.at = 0
        r.say(asked, "1 2")
        assertEquals("one answer has no two", listOf("1 2"), r.answers(asked)["a"])
        r.at = 2
        r.say(asked, "1, 3")
        assertEquals(listOf("c 1", "c 3"), r.answers(asked)["c"])
        r.at = 2
        r.pick(asked[2], "c 1")
        r.pick(asked[2], "c 3")
        assertFalse("taken back, it is open", r.answered(asked[2]))
        // On the last page nothing is asked.
        r.at = 4
        r.say(asked, "2")
        assertEquals(4, r.at)
    }

    @Test
    fun aQuestionWithoutAHeaderOrWithTheSameAsAnotherHasItsNumber() {
        assertEquals(listOf("files 1", "question 2", "files 3", "a long name"), namesOf(listOf(question("a", "Files"), question("b", " "), question("c", "files"), question("d", "A long name"))))
    }
}
