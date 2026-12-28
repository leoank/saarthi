package me.leoank.saarthi

import java.io.File
import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** That what moves can be turned at any moment (ADR-0118): its place never jumps, and its speed changes by no more than the spring pulls. */
class WayTest {
    private val frame = 1 / 60f

    /** Goes [seconds] on and returns where it was in each frame, and fails where its place or its speed is not what came before. */
    private fun Way.goesOn(seconds: Float): List<Float> = List((seconds / frame).toInt()) {
        val (from, fast, left) = Triple(at, speed, abs(at - goal))
        step(frame)
        // The most that a spring of this strength gives in a frame, by how far it is drawn and how fast it goes.
        val pull = PULL * PULL * left + 2 * PULL * abs(fast)
        assertTrue("its speed went from $fast to $speed", abs(speed - fast) <= pull * frame * 1.05f + 24)
        assertTrue("its place went from $from to $at", abs(at - from) <= maxOf(abs(fast), abs(speed)) * frame * 1.05f + pull * frame * frame + 1)
        at
    }

    @Test fun it_comes_to_rest_where_it_goes_and_not_past_it() {
        val way = Way(0f, STIFF)
        way.go(1000f)
        val seen = way.goesOn(0.6f)
        assertEquals(1000f, way.at)
        assertTrue(!way.moves)
        assertTrue(seen.zipWithNext().all { (a, b) -> b >= a } && seen.all { it <= 1000f })
        // As long as it took by a clock of 240 ms.
        assertTrue("${seen.indexOfFirst { it > 980 }}", seen.indexOfFirst { it > 980 } * frame in 0.15f..0.24f)
    }

    @Test fun turned_on_the_way_it_goes_on_from_there_as_fast_as_it_was() {
        for (part in listOf(0.2f, 0.5f, 0.8f)) {
            val way = Way(0f, STIFF)
            way.go(1000f)
            while (way.at < part * 1000) way.step(frame)
            val (at, fast) = way.at to way.speed
            assertTrue(fast > 0)
            way.go(0f)
            assertEquals(at, way.at)
            assertEquals(fast, way.speed)
            val back = way.goesOn(0.8f)
            assertEquals(0f, way.at)
            val still = Way(at, STIFF).also { it.go(0f); it.step(frame) }
            assertTrue("it bends round and does not stop", back.first() > still.at && back.min() >= 0f)
        }
    }

    @Test fun to_and_fro_ten_times_in_eighty_thousandths_each() {
        val way = Way(0f, STIFF)
        repeat(10) { way.go(if (it % 2 == 0) 1000f else 0f); assertTrue(way.goesOn(0.08f).all { x -> x in 0f..1000f }) }
        way.goesOn(0.8f)
        assertEquals(0f, way.at)
    }

    @Test fun a_finger_gives_its_speed_and_no_throw_goes_past_the_end() {
        for (speed in listOf(0f, 900f, 4000f, 20000f)) {
            val way = Way(0f, STIFF)
            way.hold(300f)
            way.step(frame)
            assertEquals("it stays in the hand", 300f, way.at)
            way.go(1000f, speed)
            assertEquals(speed, way.speed)
            val seen = List(60) { way.step(frame); way.at }
            assertTrue("$speed: ${seen.max()}", seen.max() <= 1000f)
            assertEquals(1000f, way.at)
        }
    }

    @Test fun taken_hold_of_on_the_way_it_is_where_it_was() {
        val way = Way(0f, STIFF)
        way.go(1000f)
        repeat(5) { way.step(frame) }
        val at = way.at
        way.hold()
        assertEquals(at, way.at)
        way.go(0f, -500f)
        way.goesOn(0.8f)
        assertEquals(0f, way.at)
    }

    @Test fun no_two_words_are_read_over_each_other() {
        for (at in 0..300) assertTrue((0..3).count { seen(it, at / 100f, 0f) > 0f } <= 1)
        assertEquals("what is only passed by is not seen", 0f, seen(1, 1f, 20f))
    }

    /** A clock has no speed to go on with: what has a place goes by a spring. */
    @Test fun nothing_in_the_app_goes_by_a_clock() {
        val clocks = Regex("""\b(tween|keyframes|snap|infiniteRepeatable|Animatable|AnimatedContent|AnimatedVisibility|Crossfade|rememberInfiniteTransition|updateTransition)\s*[(<{]""")
        val root = generateSequence(File("").absoluteFile) { it.parentFile }.first { File(it, "settings.gradle.kts").exists() }
        val found = root.walk().onEnter { it.name != "build" }.filter { it.extension == "kt" && "/src/main/" in it.path }
            .flatMap { f -> f.readLines().mapIndexedNotNull { i, l -> if (clocks.containsMatchIn(l) && !l.trim().startsWith("import")) "${f.name}:${i + 1}: ${l.trim()}" else null } }.toList()
        assertEquals(emptyList<String>(), found)
    }

    private companion object {
        const val STIFF = Tokens.Motion.Sheet
        val PULL = kotlin.math.sqrt(STIFF)
    }
}
