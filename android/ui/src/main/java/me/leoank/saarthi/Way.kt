package me.leoank.saarthi

import android.os.Build
import android.os.SystemClock
import android.os.Trace
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.sqrt
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** Where one thing is, and how fast it goes (ADR-0118). There is one of these for a thing and no clock for each of its movements: it is
 *  drawn by a spring that does not swing past its end, from where it is and with the speed that it has, to wherever it is to go now.
 *  So a turn on the way bends the way and never stops it, and what a finger let go of goes on as fast as the finger went.
 *  [stiff] is one of the design's springs, [grain] what is too little to be seen, and by [name] a trace has it. */
class Way(at: Float, private val stiff: Float, private val grain: Float = 0.5f, private val name: String? = null) {
    var at by mutableFloatStateOf(at)
        private set
    /** In a second. */
    var speed = 0f
        private set
    var goal = at
        private set
    private var pull = sqrt(stiff)
    var held = false
        private set
    /** It is on its way, or in somebody's hand. */
    val moves get() = held || at != goal || speed != 0f
    private val wakes = Channel<Unit>(Channel.CONFLATED)

    /** On from here to [to], as fast as it is, or as the finger was that lets go of it. */
    fun go(to: Float, speed: Float = this.speed) {
        if (!moves && to == goal && speed == 0f) return
        held = false
        goal = to
        this.speed = speed
        val left = at - to
        // Thrown harder than the spring pulls it would swing past: then it comes to rest by its own speed.
        pull = maxOf(sqrt(stiff), if (left * speed < 0) -speed / left else 0f)
        wakes.trySend(Unit)
    }

    /** In a finger's hand, at [at]. */
    fun hold(at: Float = this.at) {
        held = true
        speed = 0f
        this.at = at
    }

    /** It is there, and was not seen to go; [speed] is what it has from another whose place it takes. */
    fun put(at: Float, speed: Float = 0f) {
        held = false
        this.at = at
        this.speed = speed
        goal = at
    }

    /** Goes on for [s] seconds. */
    fun step(s: Float) {
        if (held) return
        val left = at - goal
        val by = speed + pull * left
        val less = exp(-pull * s)
        speed = (speed - pull * by * s) * less
        at = goal + (left + by * s) * less
        if (abs(at - goal) < grain && abs(speed) < grain * 24) {
            at = goal
            speed = 0f
        }
        // By its [name], in a trace, one sees where it was in each frame.
        if (name != null && Build.VERSION.SDK_INT >= 29) Trace.setCounter(name, (at * 100).toLong())
    }

    /** Goes on in every frame while it is on its way; [there] each time it has come to rest. */
    suspend fun run(there: () -> Unit = {}) {
        for (w in wakes) {
            if (!held) frames { s ->
                if (s == null) put(goal) else step(s)
                !held && moves
            }
            if (!moves) there()
        }
    }

    @Composable
    fun Runs(there: () -> Unit = {}) = LaunchedEffect(this) { run(there) }
}

/** Says for every frame how many seconds after the last one it is, as long as [each] wants another; null, once, where the system asks for no
 *  motion. A frame that took long does not make what moves jump: that goes on from where it was seen. */
suspend fun frames(each: (Float?) -> Boolean) {
    val scale = currentCoroutineContext()[MotionDurationScale]?.scaleFactor ?: 1f
    if (scale == 0f) { each(null); return }
    Stir.begin()
    try {
        var last = 0L
        var on = true
        while (on) withFrameNanos { now ->
            on = each((if (last == 0L) FIRST else ((now - last) / 1e9f).coerceIn(0f, LONGEST)) / scale)
            last = now
        }
    } finally { Stir.end() }
}

private const val FIRST = 1 / 120f
private const val LONGEST = 1 / 30f

/** A list that is told to go on by so much. Told again on the way, it goes that much further, as fast as it is; a finger on it has it. */
class GoesOn(private val list: LazyListState) {
    private val way = Way(0f, Tokens.Motion.Page)
    private var goes = false

    suspend fun by(px: Float) {
        if (goes) return way.go(way.goal + px)
        goes = true
        way.put(0f)
        way.go(px)
        var was = 0f
        try {
            list.scroll { frames { s ->
                if (s == null) way.put(way.goal) else way.step(s)
                scrollBy(way.at - was)
                was = way.at
                way.moves
            } }
        } finally { goes = false }
    }
}

/** Whether anything moves, or a finger is on the screen. What can be made before it is asked for is made while nothing does, one thing after
 *  another, so that no movement begins with making what it brings. */
object Stir {
    private var on = 0
    private var last = 0L
    private val turn = Mutex()

    internal fun begin() { on++ }
    internal fun end() { on--; touch() }
    internal fun touch() { last = SystemClock.uptimeMillis() }

    /** Until nothing has moved for so long. */
    suspend fun still(ms: Long = 300) {
        while (true) {
            val left = last + ms - SystemClock.uptimeMillis()
            if (on == 0 && left <= 0) return
            delay(left.coerceAtLeast(40))
        }
    }

    /** Does [what] once nothing has moved for a second, and lets the frame that it takes go by before the next; or at once, if it is wanted [now]. */
    suspend fun meanwhile(now: () -> Boolean = { false }, what: () -> Unit) = turn.withLock {
        while (!now() && !isStill(1000)) delay(40)
        what()
        withFrameNanos { }
        withFrameNanos { }
    }

    private fun isStill(ms: Long) = on == 0 && SystemClock.uptimeMillis() - last >= ms

    /** What is in it is watched for fingers and for what they scroll. */
    fun watch(): Modifier = Modifier.nestedScroll(object : NestedScrollConnection {
        override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset { touch(); return Offset.Zero }
    }).pointerInput(Unit) {
        awaitEachGesture {
            awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
            begin()
            try { while (awaitPointerEvent(PointerEventPass.Final).changes.any { it.pressed }) Unit } finally { end() }
        }
    }
}

/** What moves is taken hold of by the touch itself, where it is then, and goes on if that was no more than a touch. It takes nothing from what
 *  lies under the finger. */
fun Modifier.catches(way: Way): Modifier = pointerInput(way) {
    awaitEachGesture {
        awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
        val to = way.goal
        if (!way.moves || way.held) return@awaitEachGesture
        way.hold()
        try { while (awaitPointerEvent(PointerEventPass.Final).changes.any { it.pressed }) Unit } finally { if (way.held && way.goal == to) way.go(to) }
    }
}
