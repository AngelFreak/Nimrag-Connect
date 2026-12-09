package dev.nimrag.app.engine.logic

/*
 * The watch's battery level at every sync (docs/design/polish/Q-battery-and-quiet-sync.md). The
 * watch writes its level only inside activity files, so the phone asks for it (and takes the
 * pushed reports) and keeps each reading; the upload worker sends them to
 * `POST /api/device/battery`, and the phone's own server gets them too. Pure Kotlin: the
 * database, the worker and the local-server adapter implement the small interfaces here.
 */

/** One reading as kept on the phone. [id] is the row id (0 before it is stored). */
data class BatteryReading(val id: Long, val tsMs: Long, val percent: Int)

/** The readings table of the engine database, as the worker and the recorder see it. */
interface BatteryStore {
    /** Stores a reading unless that time is already there. True when it was new. */
    fun insertBattery(tsMs: Long, percent: Int): Boolean

    /** The newest reading, or null. */
    fun latestBattery(): BatteryReading?

    /** The oldest readings the real server has not got yet, at most [limit]. */
    fun batteryForServer(limit: Int): List<BatteryReading>

    fun markBatteryUploaded(ids: List<Long>, nowMs: Long)

    /** Forgets readings older than [beforeMs]. */
    fun trimBattery(beforeMs: Long)
}

object BatteryPolicy {
    /** The watch is asked for its level at most this often (any sync, any trigger). */
    const val ASK_GAP_MS = 10 * 60_000L

    /** Readings are kept this long on the phone. */
    const val KEEP_MS = 60L * 24 * 3_600_000L

    /** Readings per `POST /api/device/battery` (the server takes at most 1000). */
    const val BATCH = 500

    /** A reading with the same level as the last one, this close to it, adds nothing. */
    const val SAME_LEVEL_GAP_MS = 60_000L

    fun validPercent(percent: Int): Boolean = percent in 0..100

    /** Whether a new reading is worth a row. */
    fun worthStoring(last: BatteryReading?, tsMs: Long, percent: Int): Boolean {
        if (!validPercent(percent)) return false
        if (last == null) return true
        val gap = tsMs - last.tsMs
        // A clock that went backwards: keep it, the server sorts by time.
        return percent != last.percent || gap !in 0 until SAME_LEVEL_GAP_MS
    }

    /** The body of `POST /api/device/battery`. */
    fun requestJson(readings: List<BatteryReading>): String =
        readings.joinToString(prefix = "{\"readings\":[", postfix = "]}", separator = ",") {
            "{\"ts_ms\":${it.tsMs},\"percent\":${it.percent}}"
        }

    /** What to do with a batch after the server answered with [status] (0: no answer). */
    sealed interface Outcome {
        /** The server has them (2xx). */
        data object Sent : Outcome

        /** The server refused this batch for good (a bad time or level); sending it again cannot help. */
        data class Refused(val status: Int) : Outcome

        /** 401/403: stop, like the other uploads. */
        data class TokenRejected(val status: Int) : Outcome

        /** No answer or server trouble: keep them, back off. */
        data class Retry(val reason: String) : Outcome
    }

    fun outcome(reply: ServerReply): Outcome = when {
        reply.status in 200..299 -> Outcome.Sent
        EditPolicy.tokenRejected(reply.status) -> Outcome.TokenRejected(reply.status)
        reply.status == 400 || reply.status == 413 || reply.status == 422 -> Outcome.Refused(reply.status)
        else -> Outcome.Retry(EditPolicy.keptReason(reply))
    }
}

/**
 * When the watch is asked for its battery: at most once per [BatteryPolicy.ASK_GAP_MS]. A reading
 * that arrives (asked for or pushed) counts as an ask, so a pushed report spares the request.
 * Thread-safe.
 */
class BatteryAsker {
    private var lastMs: Long? = null

    /** True, and the time is noted, when a request is due now. */
    @Synchronized
    fun askIfDue(nowMs: Long): Boolean {
        val last = lastMs
        // A clock that went backwards counts as due.
        val due = last == null || nowMs < last || nowMs - last >= BatteryPolicy.ASK_GAP_MS
        if (due) lastMs = nowMs
        return due
    }

    /** A reading came in. */
    @Synchronized
    fun noteReading(nowMs: Long) {
        lastMs = nowMs
    }

    /** The link dropped: the next sync may ask at once. */
    @Synchronized
    fun reset() {
        lastMs = null
    }
}

/** Keeps the readings the watch reports. */
class BatteryRecorder(private val store: BatteryStore, private val clock: () -> Long = System::currentTimeMillis) {
    /** Stores the reading and trims old ones. True when a row was added. */
    fun record(percent: Int, tsMs: Long = clock()): Boolean {
        if (!BatteryPolicy.worthStoring(store.latestBattery(), tsMs, percent)) return false
        val added = store.insertBattery(tsMs, percent)
        if (added) store.trimBattery(clock() - BatteryPolicy.KEEP_MS)
        return added
    }
}

/**
 * Sends the unsent readings, oldest first, in batches. A batch the server took (or refused for
 * good) is marked and the next one follows; no answer or a server error keeps it and stops the pass.
 */
class BatteryDrain(private val store: BatteryStore, private val clock: () -> Long = System::currentTimeMillis) {
    sealed interface End {
        data object Empty : End

        data class Kept(val reason: String) : End

        data class TokenRejected(val status: Int) : End
    }

    data class Report(val sent: Int, val refused: Int, val end: End)

    /** [send] posts one JSON body and returns the answer. */
    fun run(send: (String) -> ServerReply): Report {
        var sent = 0
        var refused = 0
        var previousFirst: Long? = null
        while (true) {
            val batch = store.batteryForServer(BatteryPolicy.BATCH)
            if (batch.isEmpty()) return Report(sent, refused, End.Empty)
            // The same batch again after it was marked: a fault on the phone's side. Never loop on it.
            if (batch.first().id == previousFirst) {
                return Report(sent, refused, End.Kept("The list of battery readings did not move on"))
            }
            previousFirst = batch.first().id
            val reply = send(BatteryPolicy.requestJson(batch))
            when (val outcome = BatteryPolicy.outcome(reply)) {
                BatteryPolicy.Outcome.Sent -> {
                    store.markBatteryUploaded(batch.map { it.id }, clock())
                    sent += batch.size
                }
                is BatteryPolicy.Outcome.Refused -> {
                    // Marked as sent so the same batch is not tried for ever; the count says so.
                    store.markBatteryUploaded(batch.map { it.id }, clock())
                    refused += batch.size
                }
                is BatteryPolicy.Outcome.TokenRejected -> return Report(sent, refused, End.TokenRejected(outcome.status))
                is BatteryPolicy.Outcome.Retry -> return Report(sent, refused, End.Kept(outcome.reason))
            }
        }
    }
}
