package me.leoank.saarthi

import android.content.SharedPreferences
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import org.json.JSONArray
import org.json.JSONObject
import java.security.MessageDigest
import kotlin.math.min
import kotlin.math.sqrt

/** What a machine's seal shows: a figure, its stone, and three strokes over it. */
data class SealOf(val figure: String, val stone: String, val strokes: List<Int>)

private val FIGURES = listOf("bull", "elephant", "antelope", "fish", "crane", "gharial", "boat", "jar")
private val STONES = listOf("ash", "clay", "lilac", "moss", "plum", "sand", "sea", "slate")
private const val STROKES = 7

/** A seal from a machine's name, as `from_name` in design/tools/seals.py: the name's SHA-256
 *  picks figure, stone and strokes, and one that a machine before it has goes to the next free. */
fun sealFrom(name: String, taken: Collection<SealOf>): SealOf {
    val d = MessageDigest.getInstance("SHA-256").digest(name.toByteArray()).map { it.toInt() and 0xFF }
    fun free(all: List<String>, at: Int, used: List<String>): String {
        val turn = all.indices.map { all[(at + it) % all.size] }
        return turn.firstOrNull { it !in used } ?: turn[0]
    }
    return SealOf(
        free(FIGURES, d[0], taken.map { it.figure }),
        free(STONES, d[1], taken.map { it.stone }),
        d.drop(2).map { it % STROKES }.distinct().take(3),
    )
}

/** The seals given so far, by the machine's name, kept on this phone: a machine gets one when
 *  the hub first lists it, in the hub's order, and a new one never changes another's. */
class Seals(private val prefs: SharedPreferences) {
    private val given: MutableMap<String, SealOf> = runCatching {
        val o = JSONObject(prefs.getString("seals", "{}")!!)
        o.keys().asSequence().associateWithTo(LinkedHashMap()) { name ->
            val a = o.getJSONArray(name)
            SealOf(a.getString(0), a.getString(1), List(a.length() - 2) { a.getInt(it + 2) })
        }
    }.getOrDefault(LinkedHashMap())

    /** Everybody's seals, with one for each of [machines] that had none. */
    fun of(machines: List<String>): Map<String, SealOf> {
        val new = machines.filter { it !in given }.distinct()
        for (name in new) given[name] = sealFrom(name, given.values)
        if (new.isNotEmpty()) {
            val o = JSONObject()
            for ((name, s) in given) o.put(name, JSONArray(listOf(s.figure, s.stone) + s.strokes))
            prefs.edit().putString("seals", o.toString()).apply()
        }
        return given.toMap()
    }
}

/** The machines' seals by name; one that is not in it is drawn from its name alone. */
val LocalSeals = staticCompositionLocalOf<Map<String, SealOf>> { emptyMap() }

/** A machine's seal. Its name stands beside it, so it says nothing to a screen reader. Under 28 dp
 *  the strokes and the second tone go and the figure takes the tile; [off] is without colour. */
@Composable
fun Seal(machine: String, size: Dp, modifier: Modifier = Modifier, off: Boolean = false) {
    val seal = LocalSeals.current[machine] ?: remember(machine) { sealFrom(machine, emptyList()) }
    val all = shapes()
    val figure = all.figures.getValue(seal.figure)
    val p = paint
    val stone = p.stones.getValue(seal.stone)
    val ground = if (off) p.ground else stone.ground
    val shade = if (off) p.surface else stone.shade
    val fill = if (off) p.leaves[0] else stone.figure
    val edge = if (off) p.textDim else stone.edge
    val big = size >= 28.dp
    Canvas(modifier.size(size)) {
        units(Offset.Zero, this.size.width / 64f) {
            // The tile.
            val round = CornerRadius(if (big) 2.5f else 4f)
            drawRoundRect(ground, Offset(1f, 1f), Size(62f, 62f), round)
            val dashes = if (off) PathEffect.dashPathEffect(floatArrayOf(5f, 4f)) else null
            drawRoundRect(fill, Offset(1f, 1f), Size(62f, 62f), round, Stroke(if (big) 1.2f else 2.4f, pathEffect = dashes))
            if (size >= 64.dp) drawRoundRect(shade, Offset(3.6f, 3.6f), Size(56.8f, 56.8f), CornerRadius(1f), Stroke(0.7f))
            // The figure, as large as the tile has room for.
            val room = if (big) androidx.compose.ui.geometry.Rect(8f, 20f, 56f, 58f) else androidx.compose.ui.geometry.Rect(4f, 5f, 60f, 59f)
            val b = figure.box
            val k = min(room.width / b.width, room.height / b.height)
            val x = room.left + (room.width - b.width * k) / 2 - b.left * k
            val y = if (big) room.bottom - b.bottom * k else room.top + (room.height - b.height * k) / 2 - b.top * k
            val line = (if (size >= 96.dp) 1f else if (big) 1.3f else 2.2f) / k
            units(Offset(x, y), k) {
                for (q in figure.back) {
                    drawPath(q, shade)
                    if (big) line(q, fill, line * 0.7f)
                }
                drawPath(figure.body, fill)
                if (big && !off) {
                    drawContext.canvas.save()
                    drawContext.canvas.clipPath(figure.body)
                    val pitch = if (size >= 96.dp) 2.6f else 3.6f
                    val (a, c, e) = figure.tone
                    for (j in -6 until 40) for (i in 0 until 44) {
                        val at = Offset(i * pitch + if (j % 2 != 0) pitch / 2 else 0f, j * pitch * 0.87f)
                        val t = at.x * a + at.y * c + e
                        if (t > 0.08f) drawCircle(shade, pitch * 0.5f * sqrt(min(t, 0.92f)), at)
                    }
                    drawContext.canvas.restore()
                }
                line(figure.body, edge, line)
                for (s in if (size >= 40.dp) figure.cut else figure.cut.take(1)) line(s.path, ground, s.stroke!! * if (big) 1f else 1.7f)
                for (s in figure.strokes) if (big || s.stroke!! > 1.7f) line(s.path, edge, s.stroke!! * if (big) 1f else 1.5f)
                figure.eye?.takeIf { size >= 24.dp }?.let { drawCircle(ground, if (big) 1.7f else 2.6f, it) }
            }
            if (big) seal.strokes.forEachIndexed { i, n ->
                units(Offset(9 + i * 9.5f, 7f), 1f) { line(all.sealStrokes[n].path, edge, if (size >= 64.dp) 1.1f else 1.5f) }
            }
        }
    }
}
