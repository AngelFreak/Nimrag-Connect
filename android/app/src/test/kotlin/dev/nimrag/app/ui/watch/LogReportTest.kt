package dev.nimrag.app.ui.watch

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class LogReportTest {
    private val header = "Nimrag Connect 0.0.0, Android 14 (API 34), Test Phone\n"

    private fun lines(n: Int, width: Int = 80) = (1..n).map { i -> "2026-12-09 10:00:00 I  line $i ".padEnd(width - 1, 'x') + "\n" }

    @Test
    fun shortLogIsUnchanged() {
        val l = lines(5)
        assertEquals(header + l.joinToString(""), fitReport(header, l))
    }

    @Test
    fun longLogKeepsTheNewestLinesInOrderAndCountsTheRest() {
        val l = lines(1000)
        val out = fitReport(header, l)
        assertTrue(out.length <= REPORT_MAX_CHARS)
        assertTrue(out.startsWith(header))
        val kept = out.lines().count { it.contains("line ") }
        val left = 1000 - kept
        assertTrue(left > 0)
        assertEquals("($left older lines left out)", out.lines()[1])
        // The newest line is last; the kept ones are the tail of the log, in order.
        assertEquals(header + "($left older lines left out)\n" + l.drop(left).joinToString(""), out)
        // And it is as full as it can be: one more line would not fit.
        val oneMore = header + "(${left - 1} older lines left out)\n" + l.drop(left - 1).joinToString("")
        assertTrue(oneMore.length > REPORT_MAX_CHARS)
    }

    @Test
    fun exactFitHasNoNote() {
        val l = lines(3, width = 100)
        val max = header.length + 300
        val out = fitReport(header, l, max)
        assertEquals(max, out.length)
        assertFalse(out.contains("left out"))
    }

    @Test
    fun noLinesIsJustTheHeader() {
        assertEquals(header, fitReport(header, emptyList()))
    }
}
