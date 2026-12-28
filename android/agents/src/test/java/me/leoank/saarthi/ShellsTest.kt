package me.leoank.saarthi

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import uniffi.saarthi_core.WrittenLine
import uniffi.saarthi_core.WrittenSpan

class ShellsTest {
    private fun line(text: String) = WrittenLine(listOf(WrittenSpan(text, null, null, false, false, false, false, false)), false)

    @Test
    fun linesThatOnlyRepeatAreOneAndEmptyOnesStay() {
        val w = folded(listOf("a", "b", "b", "b", "", "", "b").map(::line))
        assertEquals(listOf("a" to 1, "b" to 3, "" to 1, "" to 1, "b" to 1), w.map { it.text to it.times })
    }

    @Test
    fun onlyAnAddressThatAnotherMachineCanReachIsOffered() {
        assertEquals("http://192.168.1.20:5173/", addressIn(listOf("  Local:   http://localhost:5173/", "  Network: http://192.168.1.20:5173/", "at http://127.0.0.1:1/x and http://0.0.0.0:2")))
        assertEquals("https://example.org/a?b=1", addressIn(listOf("see https://example.org/a?b=1.")))
        assertNull(addressIn(listOf("javascript:alert(1)", "file:///etc/passwd", "ftp://example.org", "http://localhost.")))
    }
}
