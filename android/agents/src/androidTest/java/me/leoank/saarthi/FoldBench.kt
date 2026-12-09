package me.leoank.saarthi

import android.app.Instrumentation
import android.os.Bundle
import android.os.Debug
import java.io.File
import java.util.IdentityHashMap
import uniffi.saarthi_core.FoldView
import uniffi.saarthi_core.Item
import uniffi.saarthi_core.Role
import uniffi.saarthi_core.RowKind
import uniffi.saarthi_core.foldRows
import uniffi.saarthi_core.spikeRecordingItems
import uniffi.saarthi_core.spikeSynthetic

/**
 * EXP-20261209-gmkec8 (RUN-20261209-gqgmw3): the app's conversation rows as its Kotlin
 * builds them on every change, against the core's port of the same over uniffi, as a
 * function of the whole list (a) and as a view that keeps the items (b). Run with
 * `adb shell am instrument -w`; the results come back as the instrumentation's result.
 * No test library: the framework's Instrumentation is enough.
 */
class FoldBench : Instrumentation() {
    override fun onCreate(arguments: Bundle?) {
        super.onCreate(arguments)
        start()
    }

    override fun onStart() {
        val out = Bundle()
        try {
            val lines = mutableListOf<String>()
            for (n in listOf(500, 5000)) lines += bench("synthetic", spikeSynthetic(n.toUInt(), 7uL))
            val real = File("/data/local/tmp/fold-real.json")
            if (real.exists()) {
                val items = spikeRecordingItems(real.path)
                for (n in listOf(500, 5000)) if (items.size >= n) lines += bench("real", items.subList(0, n))
                lines += """{"fixture":"real","available_items":${items.size}}"""
            }
            out.putString("results", lines.joinToString("\n"))
            finish(0, out)
        } catch (e: Throwable) {
            out.putString("error", e.stackTraceToString())
            finish(1, out)
        }
    }

    private fun bench(fixture: String, all: List<Item>): String {
        val n = all.size
        val changes = 200
        val base = n - changes
        // Rows agree between the three, on the whole list.
        val k = kotlinRows(all)
        val a = foldRows(all, emptyList(), emptyList(), false).map { RowSig(it.kind == RowKind.HEADER, it.index.toInt(), it.open, it.key) }
        val view = FoldView(false)
        view.push(all)
        val b = view.rows(0u, view.len()).map { RowSig(it.row.kind == RowKind.HEADER, it.row.index.toInt(), it.row.open, it.row.key) }
        view.destroy()
        val agree = k == a && k == b
        val firstDiff = if (agree) -1 else (0 until maxOf(k.size, a.size)).first { k.getOrNull(it) != a.getOrNull(it) || k.getOrNull(it) != b.getOrNull(it) }

        // Warm the JIT on each path, then time each change of the last `changes` items arriving
        // one by one, and the first load of the whole list.
        repeat(2) { streamK(all, base, 50); streamA(all, base, 50); streamB(all, base, 50) }
        val tk = streamK(all, base, changes)
        val ta = streamA(all, base, changes)
        val tb = streamB(all, base, changes)
        val lk = (1..5).map { time { kotlinRows(all) } }
        val la = (1..5).map { time { aRows(all) } }
        val lb = (1..5).map { time { val v = FoldView(false); v.push(all); v.rows(maxOf(0, v.len().toInt() - 40).toUInt(), 40u); v.prompts(); v.destroy() } }
        fun ms(ns: List<Long>, q: Double) = "%.3f".format(ns.sorted()[((ns.size - 1) * q).toInt()] / 1e6)
        return """{"fixture":"$fixture","items":$n,"rows":${k.size},"agree":$agree,"first_diff":$firstDiff,""" +
            """"kotlin_p50_ms":${ms(tk, .5)},"kotlin_p95_ms":${ms(tk, .95)},""" +
            """"a_p50_ms":${ms(ta, .5)},"a_p95_ms":${ms(ta, .95)},""" +
            """"b_p50_ms":${ms(tb, .5)},"b_p95_ms":${ms(tb, .95)},""" +
            """"kotlin_load_ms":${ms(lk, .5)},"a_load_ms":${ms(la, .5)},"b_load_ms":${ms(lb, .5)},""" +
            """"heap_mb":${Debug.getNativeHeapAllocatedSize() / 1048576}}"""
    }

    private inline fun time(f: () -> Unit): Long { val t = System.nanoTime(); f(); return System.nanoTime() - t }

    /** The app today: its list grows by one, and turns, rows, keys and prompts are rebuilt. */
    private fun streamK(all: List<Item>, base: Int, changes: Int): List<Long> {
        val list = ArrayList(all.subList(0, base))
        return (0 until changes).map { i -> list.add(all[base + i]); time { kotlinRows(list) } }
    }

    /** (a): the whole list crosses to the core and the rows come back; prompts from them. */
    private fun streamA(all: List<Item>, base: Int, changes: Int): List<Long> {
        val list = ArrayList(all.subList(0, base))
        return (0 until changes).map { i -> list.add(all[base + i]); time { aRows(list) } }
    }

    private fun aRows(list: List<Item>) {
        val rows = foldRows(list, emptyList(), emptyList(), false)
        rows.mapIndexedNotNull { i, r -> if (r.kind == RowKind.SHOWN && list[r.index.toInt()].role == Role.USER) i to list[r.index.toInt()].text else null }
    }

    /** (b): the new item crosses (in the app it would arrive inside the core), then a screen
     *  of rows at the end and the prompts come back. */
    private fun streamB(all: List<Item>, base: Int, changes: Int): List<Long> {
        val v = FoldView(false)
        v.push(all.subList(0, base))
        val t = (0 until changes).map { i ->
            time {
                val len = v.push(listOf(all[base + i])).toInt()
                v.rows(maxOf(0, len - 40).toUInt(), 40u)
                v.prompts()
            }
        }
        v.destroy()
        return t
    }

    private data class RowSig(val header: Boolean, val index: Int, val open: Boolean, val key: String)

    /** `Conversation`'s rows, keys and prompts as `Session.kt` builds them (no turn opened or
     *  closed by hand, `openTurns` off). */
    private fun kotlinRows(items: List<Item>): List<RowSig> {
        val turns = turns(entries(items))
        val rows: List<Line> = buildList {
            for (t in turns) {
                t.prompt?.let { add(Line.Shown(it)) }
                if (!t.foldable) {
                    t.body.forEach { add(Line.Shown(it)) }
                    continue
                }
                val open = null ?: (!t.finished || false)
                add(Line.Header(t, open))
                (if (open) t.body else folded(t)).forEach { add(Line.Shown(it)) }
            }
        }
        val seen = HashMap<ULong, Int>()
        val keys = rows.map { line ->
            when (line) {
                is Line.Shown -> { val k = seen.merge(line.entry.item.seq, 1, Int::plus)!!; "${line.entry.item.seq}-$k" }
                is Line.Header -> "turn-${line.turn.start}"
            }
        }
        rows.mapIndexedNotNull { i, line -> if (line is Line.Shown && line.entry.item.role == Role.USER) i to line.entry.item.text else null }
        val index = IdentityHashMap<Item, Int>(items.size).apply { items.forEachIndexed { i, it -> put(it, i) } }
        return rows.mapIndexed { i, line ->
            when (line) {
                is Line.Shown -> RowSig(false, index[line.entry.item]!!, false, keys[i])
                is Line.Header -> RowSig(true, index[(line.turn.prompt ?: line.turn.body.first()).item]!!, line.open, keys[i])
            }
        }
    }

    // ---- Verbatim from android/agents/src/main/java/me/leoank/saarthi/Session.kt ----

    private data class Entry(val item: Item, val result: Item?)

    private fun entries(items: List<Item>): List<Entry> {
        val out = ArrayList<Entry>(items.size)
        var i = 0
        while (i < items.size) {
            val it = items[i]
            if (it.role == Role.TOOL) {
                var j = i + 1
                while (j < items.size && j <= i + 3 && items[j].role == Role.SYSTEM) j++
                if (j < items.size && items[j].role == Role.TOOL_RESULT) {
                    out += Entry(it, items[j])
                    for (k in i + 1 until j) out += Entry(items[k], null)
                    i = j + 1
                    continue
                }
            }
            out += Entry(it, null); i++
        }
        return out
    }

    private data class Turn(val prompt: Entry?, val body: List<Entry>, val finished: Boolean) {
        val start: ULong = (prompt ?: body.first()).item.seq
        val foldable = body.any { it.item.role == Role.TOOL || it.item.role == Role.THINKING } ||
            body.count { it.item.role == Role.ASSISTANT } > 1
    }

    private fun turns(entries: List<Entry>): List<Turn> {
        val out = ArrayList<Turn>()
        var prompt: Entry? = null
        var body = ArrayList<Entry>()
        fun close(finished: Boolean) {
            if (prompt != null || body.isNotEmpty()) out += Turn(prompt, body, finished || body.any { it.item.role == Role.TURN })
        }
        for (e in entries) {
            if (e.item.role == Role.USER) {
                close(true)
                prompt = e
                body = ArrayList()
            } else {
                body += e
            }
        }
        close(false)
        return out
    }

    private sealed interface Line {
        data class Shown(val entry: Entry) : Line
        data class Header(val turn: Turn, val open: Boolean) : Line
    }

    private fun folded(turn: Turn): List<Entry> {
        val reply = turn.body.lastOrNull { it.item.role == Role.ASSISTANT }
        return turn.body.filter {
            it === reply || it.item.role in setOf(Role.TURN, Role.SYSTEM, Role.DAEMON, Role.COMPACTION)
        }
    }
}
