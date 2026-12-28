package me.leoank.saarthi

import android.content.Context
import androidx.compose.ui.graphics.Matrix
import kotlin.math.hypot
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.platform.LocalContext
import me.leoank.saarthi.ui.R
import org.json.JSONArray
import org.json.JSONObject

/** A shape as `nix run .#design -- paths` writes it, in its own units: filled with the even-odd
 *  rule, or a line [stroke] wide. */
internal class Shape(o: JSONObject) {
    /** Drawn where `at` puts it, where its drawing has parts that are moved and turned. */
    private val at: Matrix? = o.optJSONArray("at")?.let { a -> Matrix().apply { this[0, 0] = a.f(0); this[0, 1] = a.f(1); this[1, 0] = a.f(2); this[1, 1] = a.f(3); this[3, 0] = a.f(4); this[3, 1] = a.f(5) } }
    val path: Path = path(o.getString("d")).also { p -> at?.let(p::transform) }
    val box: Rect? = o.optJSONArray("box")?.let { Rect(it.f(0), it.f(1), it.f(0) + it.f(2), it.f(1) + it.f(3)) }
    val stroke: Float? = o.optDouble("stroke").takeIf { !it.isNaN() }?.toFloat()?.let { w -> at?.let { m -> w * hypot(m[0, 0], m[0, 1]) } ?: w }
    /** An icon's drawn left and right in its box of 16. */
    val ink: Pair<Float, Float>? = o.optJSONArray("ink")?.let { it.f(0) to it.f(1) }
    /** The role that paints it, in a drawing of several. */
    val role: String = o.optString("role")
}

/** A seal's figure. */
internal class Figure(o: JSONObject) {
    val box = o.getJSONArray("box").let { Rect(it.f(0), it.f(1), it.f(0) + it.f(2), it.f(1) + it.f(3)) }
    val back = o.getJSONArray("back").let { a -> List(a.length()) { path(a.getString(it)) } }
    val body = path(o.getString("body"))
    val cut = o.getJSONArray("cut").shapes()
    val strokes = o.getJSONArray("strokes").shapes()
    /** The largest scale of one that would fill more of the tile than the others do. */
    val most = o.getDouble("most").toFloat()
    val eye = o.optJSONArray("eye")?.let { Offset(it.f(0), it.f(1)) }
    val tone = o.getJSONArray("tone").let { Triple(it.f(0), it.f(1), it.f(2)) }
}

/** Every shape the app draws, read once from the design's own file, so that the phone has the
 *  drawings' outlines and no copy of them made by hand. */
internal class Shapes private constructor(o: JSONObject) {
    val wheel = o.getJSONObject("wheel").let { w -> listOf(16, 48).associateWith { Shape(w.getJSONObject("$it")) } }
    val spokes = Shape(o.getJSONObject("spokes"))
    val saarthi = Shape(o.getJSONObject("saarthi"))
    val leaf = Shape(o.getJSONObject("leaf"))
    val veins = Shape(o.getJSONObject("leaf-veins"))
    val rib = Shape(o.getJSONObject("leaf-rib"))
    val niche = Shape(o.getJSONObject("niche"))
    val icons = o.getJSONObject("icons").let { i -> i.keys().asSequence().associateWith { Shape(i.getJSONObject(it)) } }
    val figures = o.getJSONObject("seal-figures").let { f -> f.keys().asSequence().associateWith { Figure(f.getJSONObject(it)) } }
    /** What stands on the seals of people and accounts: large, and small. */
    val objects = o.getJSONObject("seal-objects").let { k -> k.keys().asSequence().associateWith { kind -> k.getJSONObject(kind).let { n -> n.keys().asSequence().associateWith { name -> n.getJSONArray(name).let { a -> List(a.length()) { a.getJSONArray(it).shapes() } } } } } }
    val sealStrokes = o.getJSONArray("seal-strokes").shapes()
    val monastery = o.getJSONObject("monastery").getJSONArray("layers").shapes()

    companion object {
        private var read: Shapes? = null
        @Synchronized fun of(context: Context): Shapes =
            read ?: Shapes(JSONObject(context.resources.openRawResource(R.raw.shapes).bufferedReader().use { it.readText() })).also { read = it }
    }
}

private fun path(d: String): Path = PathParser().parsePathString(d).toPath().apply { fillType = PathFillType.EvenOdd }
private fun JSONArray.f(i: Int) = getDouble(i).toFloat()
private fun JSONArray.shapes() = List(length()) { Shape(getJSONObject(it)) }

/** Reads the drawings and cuts the Hindi words of the pages, on whatever thread: that takes some frames, and is done while the hub is still asked. */
fun drawAhead(context: Context) {
    Shapes.of(context)
    Hindi.ahead(context)
}

@Composable
internal fun shapes(): Shapes = LocalContext.current.let { remember { Shapes.of(it) } }

/** A shape filled, or drawn as its line, a little wider or narrower when [wide] says so. */
internal fun DrawScope.shape(s: Shape, color: Color, wide: Float? = s.stroke) =
    if (wide == null) drawPath(s.path, color) else line(s.path, color, wide)

internal fun DrawScope.line(p: Path, color: Color, width: Float) =
    drawPath(p, color, style = Stroke(width, cap = StrokeCap.Round, join = StrokeJoin.Round))

/** The drawing's own units from here on, `one` of them a pixel's worth of `scale`, with its
 *  point ([x], [y]) at [at]. */
internal inline fun DrawScope.units(at: Offset, scale: Float, x: Float = 0f, y: Float = 0f, turn: Float = 0f, crossinline draw: DrawScope.() -> Unit) =
    withTransform({
        translate(at.x, at.y)
        rotate(turn, Offset.Zero)
        scale(scale, scale, Offset.Zero)
        translate(-x, -y)
    }) { draw() }

/** The pipal leaf, lying with its tip to the right (or as [turn] says), `high` from its notch to
 *  its tip, its middle at [at]. */
internal fun DrawScope.leaf(
    s: Shapes, at: Offset, high: Float, fill: Color?,
    edge: Color? = null, edgeWidth: Float = 0.06f,
    veins: Color? = null, rib: Color? = null,
    turn: Float = -90f,
) = units(at, high, y = 0.5f, turn = turn) {
    if (fill != null) drawPath(s.leaf.path, fill)
    // Its tip stays sharp, as drawn: a round join would take a dp off it.
    if (edge != null) drawPath(s.leaf.path, edge, style = Stroke(edgeWidth, join = StrokeJoin.Miter))
    if (veins != null) shape(s.veins, veins)
    if (rib != null) shape(s.rib, rib)
}
