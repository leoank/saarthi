package me.leoank.saarthi

import android.content.SharedPreferences
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.lerp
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

/** What has a seal, by what stands on it: an animal for a machine, a figure for a person, what carries word
 *  for a client, a punched coin for an account (docs/design, *Seals*). */
enum class SealKind(internal val objects: List<String>) {
    Machine(listOf("bull", "elephant", "antelope", "fish", "crane", "gharial", "hare", "rhinoceros")),
    Person(listOf("waves", "runs", "leaps", "rests", "throws", "tumbles", "kite", "climbs")),
    Client(listOf("boat", "cart", "drum", "jar", "flag", "letter", "satchel", "lantern")),
    Account(listOf("sun", "hills", "river", "tank", "well", "pools", "field", "flower")),
}

/** What a seal shows: its object, its stone, and three strokes over it. */
data class SealOf(val figure: String, val stone: String, val strokes: List<Int>)

private val STONES = listOf("ash", "clay", "lilac", "moss", "plum", "sand", "sea", "slate")
private const val STROKES = 7

/** A seal from a name, as `from_name` in design/tools/seals.py and `badgeFrom` on the hub's page: the name's
 *  SHA-256 picks object, stone and strokes, and one that a name before it has goes to the next free. An
 *  account has no colour. */
fun sealFrom(kind: SealKind, name: String, taken: Collection<SealOf>): SealOf {
    val d = MessageDigest.getInstance("SHA-256").digest(name.toByteArray()).map { it.toInt() and 0xFF }
    fun free(all: List<String>, at: Int, used: List<String>): String {
        val turn = all.indices.map { all[(at + it) % all.size] }
        return turn.firstOrNull { it !in used } ?: turn[0]
    }
    return SealOf(
        free(kind.objects, d[0], taken.map { it.figure }),
        if (kind == SealKind.Account) "ash" else free(STONES, d[1], taken.map { it.stone }),
        d.drop(2).map { it % STROKES }.distinct().take(3),
    )
}

/** The seals given so far, by kind and name, kept on this phone: a thing gets one when the hub first lists
 *  it, in the hub's order, as the hub's page gives them, and a new one never changes another's. */
class Seals(private val prefs: SharedPreferences) {
    private val given: Map<SealKind, LinkedHashMap<String, SealOf>> = SealKind.entries.associateWith { kind ->
        runCatching {
            val o = JSONObject(prefs.getString("seals_${kind.name}", "{}")!!)
            o.keys().asSequence().associateWithTo(LinkedHashMap()) { name ->
                val a = o.getJSONArray(name)
                SealOf(a.getString(0), a.getString(1), List(a.length() - 2) { a.getInt(it + 2) })
            }
        }.getOrDefault(LinkedHashMap())
    }

    /** Everybody's seals, with one for each of [names] that had none. */
    fun of(names: Map<SealKind, List<String>>): Map<SealKind, Map<String, SealOf>> {
        for ((kind, all) in names) {
            val mine = given.getValue(kind)
            val new = all.filter { it !in mine }.distinct()
            for (name in new) mine[name] = sealFrom(kind, name, mine.values)
            if (new.isEmpty()) continue
            val o = JSONObject()
            for ((name, s) in mine) o.put(name, JSONArray(listOf(s.figure, s.stone) + s.strokes))
            prefs.edit().putString("seals_${kind.name}", o.toString()).apply()
        }
        return given.mapValues { it.value.toMap() }
    }
}

/** The seals by kind and name; one that is not in it is drawn from its name alone. */
val LocalSeals = staticCompositionLocalOf<Map<SealKind, Map<String, SealOf>>> { emptyMap() }

/** A seal. Its name stands beside it, so it says nothing to a screen reader. Under 28 dp the strokes and
 *  the second tone go and the object takes the tile; [off] is without colour. */
@Composable
fun Seal(name: String, size: Dp, modifier: Modifier = Modifier, off: Boolean = false, kind: SealKind = SealKind.Machine) {
    val seal = LocalSeals.current[kind]?.get(name) ?: remember(kind, name) { sealFrom(kind, name, emptyList()) }
    val all = shapes()
    val figure = all.figures[seal.figure]
    val p = paint
    val stone = p.stones.getValue(seal.stone)
    val ground = if (off) p.ground else stone.ground
    val shade = if (off) p.surface else stone.shade
    val fill = if (off) p.leaves[0] else stone.figure
    val edge = if (off) p.textDim else stone.edge
    val big = size >= 28.dp
    // Laid down as a picture while a page moves: an animal's tone is some hundred dots.
    Canvas(modifier.size(size).graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }) { traced("seal") {
        units(Offset.Zero, this.size.width / 64f) {
            // The tile.
            val round = CornerRadius(if (big) 2.5f else 4f)
            drawRoundRect(ground, Offset(1f, 1f), Size(62f, 62f), round)
            val dashes = if (off) PathEffect.dashPathEffect(floatArrayOf(5f, 4f)) else null
            drawRoundRect(fill, Offset(1f, 1f), Size(62f, 62f), round, Stroke(if (big) 1.2f else 2.4f, pathEffect = dashes))
            if (size >= 64.dp) drawRoundRect(shade, Offset(3.6f, 3.6f), Size(56.8f, 56.8f), CornerRadius(1f), Stroke(0.7f))
            if (figure != null) figure(figure, size, off, ground, shade, fill, edge)
            else for (q in all.objects.getValue(kind.name.lowercase()).getValue(seal.figure)[if (big) 0 else 1]) {
                // A person is in the page's own ink.
                val color = when (q.role) { "ground" -> ground; "shade" -> shade; "figure" -> fill; "edge" -> edge; else -> if (off) p.textDim else lerp(p.textSoft, p.text, 0.45f) }
                shape(q, color)
            }
            if (big) seal.strokes.forEachIndexed { i, n ->
                units(Offset(9 + i * 9.5f, 7f), 1f) { line(all.sealStrokes[n].path, edge, if (size >= 64.dp) 1.1f else 1.5f) }
            }
        }
    } }
}

/** An animal, or what a client has, as large as the tile has room for and no more than the animals take. */
private fun DrawScope.figure(figure: Figure, size: Dp, off: Boolean, ground: Color, shade: Color, fill: Color, edge: Color) {
    val big = size >= 28.dp
    val room = if (big) Rect(8f, 20f, 56f, 58f) else Rect(4f, 5f, 60f, 59f)
    val b = figure.box
    val k = minOf(room.width / b.width, room.height / b.height, figure.most * if (big) 1f else 1.2f)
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
                if (t > 0.08f && b.inflate(pitch).contains(at)) drawCircle(shade, pitch * 0.5f * sqrt(min(t, 0.92f)), at)
            }
            drawContext.canvas.restore()
        }
        line(figure.body, edge, line)
        for (s in if (size >= 40.dp) figure.cut else figure.cut.take(1)) line(s.path, ground, s.stroke!! * if (big) 1f else 1.7f)
        for (s in figure.strokes) if (big || s.stroke!! > 1.7f) line(s.path, edge, s.stroke!! * if (big) 1f else 1.5f)
        figure.eye?.takeIf { size >= 24.dp }?.let { drawCircle(ground, if (big) 1.7f else 2.6f, it) }
    }
}
