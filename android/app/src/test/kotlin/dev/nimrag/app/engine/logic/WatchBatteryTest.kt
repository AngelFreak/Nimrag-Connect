package dev.nimrag.app.engine.logic

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

/** The battery table as the engine database keeps it, in memory. */
private class FakeBatteryStore : BatteryStore {
    val rows = mutableListOf<BatteryReading>()
    val sent = mutableSetOf<Long>()
    private var next = 1L

    override fun insertBattery(tsMs: Long, percent: Int): Boolean {
        if (rows.any { it.tsMs == tsMs }) return false
        rows += BatteryReading(next++, tsMs, percent)
        return true
    }

    override fun latestBattery(): BatteryReading? = rows.maxByOrNull { it.tsMs }

    override fun batteryForServer(limit: Int): List<BatteryReading> =
        rows.filter { it.id !in sent }.sortedBy { it.tsMs }.take(limit)

    override fun markBatteryUploaded(ids: List<Long>, nowMs: Long) {
        sent += ids
    }

    override fun trimBattery(beforeMs: Long) {
        rows.removeAll { it.tsMs < beforeMs }
    }
}

class WatchBatteryTest {
    private val minute = 60_000L

    // ---- when the watch is asked ----

    @Test
    fun theWatchIsAskedOnceThenNotAgainForTenMinutes() {
        val asker = BatteryAsker()
        assertTrue(asker.askIfDue(1_000_000))
        assertFalse(asker.askIfDue(1_000_000 + 9 * minute + 59_000))
        assertTrue(asker.askIfDue(1_000_000 + 10 * minute))
    }

    @Test
    fun aReadingCountsAsAnAsk() {
        val asker = BatteryAsker()
        asker.noteReading(5_000_000)
        assertFalse(asker.askIfDue(5_000_000 + 3 * minute))
        assertTrue(asker.askIfDue(5_000_000 + 10 * minute))
    }

    @Test
    fun aClockThatWentBackwardsAsksAndResetAsksAtOnce() {
        val asker = BatteryAsker()
        assertTrue(asker.askIfDue(9_000_000))
        assertTrue(asker.askIfDue(8_000_000))
        asker.reset()
        assertTrue(asker.askIfDue(8_000_001))
    }

    // ---- what is kept ----

    @Test
    fun readingsOutsideZeroToOneHundredAreNotKept() {
        val store = FakeBatteryStore()
        val recorder = BatteryRecorder(store) { 10_000_000_000L }
        assertFalse(recorder.record(101, 10_000_000_000L))
        assertFalse(recorder.record(-1, 10_000_000_000L))
        assertTrue(recorder.record(0, 10_000_000_000L))
        assertTrue(recorder.record(100, 10_000_000_000L + minute))
        assertEquals(listOf(0, 100), store.rows.map { it.percent })
    }

    @Test
    fun theSameLevelWithinAMinuteAddsNothingButAChangeDoes() {
        val store = FakeBatteryStore()
        val recorder = BatteryRecorder(store) { 10_000_000_000L }
        val t = 10_000_000_000L
        assertTrue(recorder.record(80, t))
        assertFalse(recorder.record(80, t + 30_000))
        assertTrue(recorder.record(79, t + 40_000))
        assertTrue(recorder.record(79, t + 40_000 + minute))
        assertEquals(3, store.rows.size)
    }

    @Test
    fun readingsOlderThanSixtyDaysAreDropped() {
        val store = FakeBatteryStore()
        val now = 100L * 24 * 3_600_000
        store.insertBattery(now - 61L * 24 * 3_600_000, 50)
        store.insertBattery(now - 59L * 24 * 3_600_000, 60)
        BatteryRecorder(store) { now }.record(70, now)
        assertEquals(listOf(60, 70), store.rows.map { it.percent })
    }

    // ---- what goes to the server ----

    @Test
    fun theRequestBodyIsTheReadingsArray() {
        val json = BatteryPolicy.requestJson(listOf(BatteryReading(1, 1_800_000_000_000, 54), BatteryReading(2, 1_800_000_900_000, 53)))
        assertEquals("{\"readings\":[{\"ts_ms\":1800000000000,\"percent\":54},{\"ts_ms\":1800000900000,\"percent\":53}]}", json)
    }

    @Test
    fun answersAreSortedIntoSentRefusedTokenAndRetry() {
        assertEquals(BatteryPolicy.Outcome.Sent, BatteryPolicy.outcome(ServerReply(200)))
        assertEquals(BatteryPolicy.Outcome.Sent, BatteryPolicy.outcome(ServerReply(204)))
        assertEquals(BatteryPolicy.Outcome.Refused(400), BatteryPolicy.outcome(ServerReply(400)))
        assertEquals(BatteryPolicy.Outcome.TokenRejected(401), BatteryPolicy.outcome(ServerReply(401)))
        assertEquals(BatteryPolicy.Outcome.TokenRejected(403), BatteryPolicy.outcome(ServerReply(403)))
        assertTrue(BatteryPolicy.outcome(ServerReply(500)) is BatteryPolicy.Outcome.Retry)
        assertTrue(BatteryPolicy.outcome(ServerReply(429)) is BatteryPolicy.Outcome.Retry)
        assertTrue(BatteryPolicy.outcome(ServerReply(404)) is BatteryPolicy.Outcome.Retry)
        assertTrue(BatteryPolicy.outcome(ServerReply.noAnswer("no route")) is BatteryPolicy.Outcome.Retry)
    }

    private fun filled(n: Int): FakeBatteryStore = FakeBatteryStore().also { s ->
        repeat(n) { s.insertBattery(1_800_000_000_000 + it * 900_000L, 90 - it % 50) }
    }

    @Test
    fun unsentReadingsGoOldestFirstInBatchesAndAreMarkedOn2xx() {
        val store = filled(BatteryPolicy.BATCH + 10)
        val bodies = mutableListOf<String>()
        val report = BatteryDrain(store).run { body ->
            bodies += body
            ServerReply(200, "{\"stored\":1}")
        }
        assertEquals(2, bodies.size)
        assertTrue(bodies[0].startsWith("{\"readings\":[{\"ts_ms\":1800000000000,"))
        assertEquals(BatteryPolicy.BATCH + 10, report.sent)
        assertEquals(BatteryDrain.End.Empty, report.end)
        assertTrue(store.batteryForServer(10).isEmpty())
    }

    @Test
    fun aServerErrorKeepsTheReadingsAndStops() {
        val store = filled(3)
        val report = BatteryDrain(store).run { ServerReply(503) }
        assertEquals(0, report.sent)
        assertTrue(report.end is BatteryDrain.End.Kept)
        assertEquals(3, store.batteryForServer(10).size)
    }

    @Test
    fun noAnswerKeepsTheReadings() {
        val store = filled(2)
        val report = BatteryDrain(store).run { ServerReply.noAnswer("timeout") }
        assertTrue(report.end is BatteryDrain.End.Kept)
        assertEquals(2, store.batteryForServer(10).size)
    }

    @Test
    fun aRefusedTokenStopsWithoutMarking() {
        val store = filled(2)
        val report = BatteryDrain(store).run { ServerReply(401) }
        assertEquals(BatteryDrain.End.TokenRejected(401), report.end)
        assertEquals(2, store.batteryForServer(10).size)
    }

    @Test
    fun aBatchTheServerRefusesForGoodIsDroppedAndTheNextOneGoesOn() {
        val store = filled(BatteryPolicy.BATCH + 1)
        var calls = 0
        val report = BatteryDrain(store).run { if (calls++ == 0) ServerReply(400) else ServerReply(200) }
        assertEquals(BatteryPolicy.BATCH, report.refused)
        assertEquals(1, report.sent)
        assertEquals(BatteryDrain.End.Empty, report.end)
    }

    @Test
    fun aStoreThatDoesNotMarkIsNotLoopedOn() {
        val stuck = object : BatteryStore by FakeBatteryStore() {
            override fun batteryForServer(limit: Int) = listOf(BatteryReading(7, 1_800_000_000_000, 50))
            override fun markBatteryUploaded(ids: List<Long>, nowMs: Long) = Unit
        }
        val report = BatteryDrain(stuck).run { ServerReply(200) }
        assertTrue(report.end is BatteryDrain.End.Kept)
    }

    @Test
    fun readingsFromPushAndAskAreSentOnceAndLaterOnesWait() {
        val store = FakeBatteryStore()
        val recorder = BatteryRecorder(store) { 20_000_000_000L }
        recorder.record(50, 20_000_000_000L)
        recorder.record(49, 20_000_000_000L + 10 * minute)
        val sent = BatteryDrain(store).run { ServerReply(200) }
        assertEquals(2, sent.sent)
        // A reading made after the drain is the only one left.
        recorder.record(48, 20_000_000_000L + 20 * minute)
        assertEquals(listOf(48), store.batteryForServer(10).map { it.percent })
    }
}
