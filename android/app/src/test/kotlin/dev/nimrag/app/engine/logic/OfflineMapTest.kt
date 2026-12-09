package dev.nimrag.app.engine.logic

import org.junit.jupiter.api.Assertions.assertArrayEquals
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.io.ByteArrayInputStream
import java.io.File
import java.io.IOException
import java.io.InputStream

/** A server that holds one file, answers HEAD and ranges like `tiles.rs` does, and can be made to fail. */
private class FakeMapServer(var bytes: ByteArray?, var etag: String? = "\"v1\"", var lastModified: String? = "Wed, 01 Jan 2026 00:00:00 GMT") : MapHttp {
    var headStatus: Int? = null
    var failHead = false
    var cutAfter: Long? = null
    val gets = mutableListOf<Pair<Long, String?>>()
    var heads = 0

    override fun head(url: String, token: String): MapHead {
        heads += 1
        if (failHead) throw java.net.ConnectException("refused")
        headStatus?.let { return MapHead(it, -1, null, null) }
        val b = bytes ?: return MapHead(404, -1, null, null)
        return MapHead(200, b.size.toLong(), etag, lastModified)
    }

    override fun get(url: String, token: String, from: Long, ifRange: String?): MapDownload {
        gets += from to ifRange
        val b = bytes ?: return reply(404, ByteArray(0), null)
        val rangeOk = from > 0 && (ifRange == null || ifRange == etag || ifRange == lastModified)
        return if (rangeOk) {
            reply(206, b.copyOfRange(from.toInt(), b.size), "bytes $from-${b.size - 1}/${b.size}", cut = cutAfter)
        } else {
            reply(200, b, null, cut = cutAfter)
        }
    }

    private fun reply(code: Int, body: ByteArray, range: String?, cut: Long? = null) = object : MapDownload {
        override val status = code
        override val etag = this@FakeMapServer.etag
        override val lastModified = this@FakeMapServer.lastModified
        override val contentLength = body.size.toLong()
        override val contentRange = range
        override val body: InputStream = if (cut == null) ByteArrayInputStream(body) else CuttingStream(body, cut.toInt())

        override fun close() {}
    }

    /** Delivers [limit] bytes and then fails, like a connection that dropped. */
    private class CuttingStream(private val data: ByteArray, private val limit: Int) : InputStream() {
        private var pos = 0

        override fun read(): Int = throw UnsupportedOperationException()

        override fun read(b: ByteArray, off: Int, len: Int): Int {
            if (pos >= limit) throw IOException("connection reset")
            val n = minOf(len, limit - pos, data.size - pos)
            if (n <= 0) return -1
            System.arraycopy(data, pos, b, off, n)
            pos += n
            return n
        }
    }
}

class OfflineMapTest {
    @TempDir
    lateinit var dir: File

    private val unmetered = UploadPolicy.NetworkInfo(hasInternet = true, unmetered = true, vpn = false, validated = true)
    private val mobile = UploadPolicy.NetworkInfo(hasInternet = true, unmetered = false, vpn = false, validated = true)
    private val day = OfflineMapRules.CHECK_EVERY_MS
    private val now = 10 * day

    private fun map(size: Int, seed: Int = 1) = ByteArray(size) { ((it * 31 + seed) % 251).toByte() }

    private fun copy(http: MapHttp, stop: () -> Boolean = { false }, free: Long = Long.MAX_VALUE) =
        MapCopy(File(dir, "tiles"), http, freeBytes = { free }, shouldStop = stop)

    private fun file() = File(dir, "tiles/map.pmtiles")

    private fun part() = File(dir, "tiles/map.pmtiles.part")

    // ---- the rules ----

    private fun plan(enabled: Boolean = true, signedIn: Boolean = true, net: UploadPolicy.NetworkInfo? = unmetered, last: Long = 0, part: Long = 0) =
        OfflineMapRules.plan(enabled, signedIn, net, last, part, now)

    @Test
    fun `off removes the copy, whatever else is true`() {
        assertEquals(OfflineMapRules.Plan.Delete, plan(enabled = false))
        assertEquals(OfflineMapRules.Plan.Delete, plan(enabled = false, signedIn = false, net = null))
    }

    @Test
    fun `on waits for a sign-in, then for an unmetered validated network`() {
        assertEquals(OfflineMapRules.Plan.Hold(OfflineMapRules.Wait.NotSignedIn), plan(signedIn = false))
        assertEquals(OfflineMapRules.Plan.Hold(OfflineMapRules.Wait.NeedsWifi), plan(net = mobile))
        assertEquals(OfflineMapRules.Plan.Hold(OfflineMapRules.Wait.NeedsWifi), plan(net = null))
        assertEquals(OfflineMapRules.Plan.Hold(OfflineMapRules.Wait.NeedsWifi), plan(net = unmetered.copy(validated = false)))
        assertEquals(OfflineMapRules.Plan.Hold(OfflineMapRules.Wait.NeedsWifi), plan(net = unmetered.copy(hasInternet = false)))
        // A VPN over Wi-Fi (the tailnet) is fine when it reports unmetered, even if only the network under it is validated.
        assertEquals(
            OfflineMapRules.Plan.Check,
            plan(net = UploadPolicy.NetworkInfo(hasInternet = true, unmetered = true, vpn = true, validated = false, underlyingValidated = true)),
        )
    }

    @Test
    fun `the server is checked when never checked, then at most once a day`() {
        assertEquals(OfflineMapRules.Plan.Check, plan(last = 0))
        assertEquals(OfflineMapRules.Plan.Hold(OfflineMapRules.Wait.Checked), plan(last = now - 1))
        assertEquals(OfflineMapRules.Plan.Hold(OfflineMapRules.Wait.Checked), plan(last = now - day + 1))
        assertEquals(OfflineMapRules.Plan.Check, plan(last = now - day))
        // A clock that went backwards counts as due.
        assertEquals(OfflineMapRules.Plan.Check, plan(last = now + 5))
    }

    @Test
    fun `an unfinished download is resumed whenever the network allows, not only when a check is due`() {
        assertEquals(OfflineMapRules.Plan.Check, plan(last = now - 1, part = 1_000))
        assertEquals(OfflineMapRules.Plan.Hold(OfflineMapRules.Wait.NeedsWifi), plan(net = mobile, last = now - 1, part = 1_000))
    }

    @Test
    fun `the next check is due a day after the last, at least a minute away`() {
        assertEquals(day - 1_000, OfflineMapRules.untilDueMs(now - 1_000, now))
        assertEquals(60_000L, OfflineMapRules.untilDueMs(now - day + 5, now))
        assertEquals(60_000L, OfflineMapRules.untilDueMs(0, now))
    }

    private val v1 = MapVersion(1000, "\"v1\"", "Wed")
    private fun present(v: MapVersion = v1) = MapRemote.Present(v)

    @Test
    fun `decide - download, resume, skip`() {
        // Nothing on the phone: download from the start.
        assertEquals(OfflineMapRules.Decision.Download(0), OfflineMapRules.decide(present(), null, null))
        // The same whole file: skip.
        assertEquals(OfflineMapRules.Decision.UpToDate, OfflineMapRules.decide(present(), StoredMap(v1, 1000), null))
        // The server has another version: download again (the old copy stays until the new one is whole).
        val v2 = MapVersion(1000, "\"v2\"", "Thu")
        assertEquals(OfflineMapRules.Decision.Download(0), OfflineMapRules.decide(present(v2), StoredMap(v1, 1000), null))
        // A copy whose bytes do not match its recorded size is not trusted.
        assertEquals(OfflineMapRules.Decision.Download(0), OfflineMapRules.decide(present(), StoredMap(v1, 900), null))
        // A part of the same version resumes where it stopped.
        assertEquals(OfflineMapRules.Decision.Download(400), OfflineMapRules.decide(present(), null, StoredMap(v1, 400)))
        // A part of another version starts over.
        assertEquals(OfflineMapRules.Decision.Download(0), OfflineMapRules.decide(present(v2), null, StoredMap(v1, 400)))
        // A part that is already the whole file only needs the rename.
        assertEquals(OfflineMapRules.Decision.FinishPart, OfflineMapRules.decide(present(), null, StoredMap(v1, 1000)))
        // A part longer than the file is garbage.
        assertEquals(OfflineMapRules.Decision.Download(0), OfflineMapRules.decide(present(), null, StoredMap(v1, 1200)))
        // No validator, no safe resume.
        val bare = MapVersion(1000, null, null)
        assertEquals(OfflineMapRules.Decision.Download(0), OfflineMapRules.decide(present(bare), null, StoredMap(bare, 400)))
    }

    @Test
    fun `decide - 404 means no map and keeps the copy, other answers are retried`() {
        assertEquals(OfflineMapRules.Decision.NoMap, OfflineMapRules.decide(MapRemote.Missing, StoredMap(v1, 1000), null))
        assertEquals(OfflineMapRules.Decision.Retry(503), OfflineMapRules.decide(MapRemote.Unusable(503), null, null))
    }

    @Test
    fun `versions are compared by etag, else last-modified, and always by size`() {
        assertTrue(OfflineMapRules.sameVersion(v1, v1.copy(lastModified = "other")))
        assertFalse(OfflineMapRules.sameVersion(v1, v1.copy(etag = "\"x\"")))
        assertFalse(OfflineMapRules.sameVersion(v1, v1.copy(size = 999)))
        assertTrue(OfflineMapRules.sameVersion(MapVersion(5, null, "Wed"), MapVersion(5, null, "Wed")))
        assertFalse(OfflineMapRules.sameVersion(MapVersion(5, null, "Wed"), MapVersion(5, null, "Thu")))
        assertEquals("\"v1\"", OfflineMapRules.validator(v1))
        assertEquals("Wed", OfflineMapRules.validator(MapVersion(5, null, "Wed")))
        assertNull(OfflineMapRules.validator(MapVersion(5, null, null)))
    }

    @Test
    fun `content range and percent`() {
        assertEquals(Triple(400L, 999L, 1000L), OfflineMapRules.parseContentRange("bytes 400-999/1000"))
        assertNull(OfflineMapRules.parseContentRange("bytes */1000"))
        assertNull(OfflineMapRules.parseContentRange("bytes 5-2/10"))
        assertNull(OfflineMapRules.parseContentRange(null))
        assertEquals(34, OfflineMapRules.percent(340, 1000))
        assertEquals(99, OfflineMapRules.percent(999, 1000))
        assertEquals(100, OfflineMapRules.percent(1000, 1000))
        assertEquals(0, OfflineMapRules.percent(5, 0))
    }

    @Test
    fun `the url is the device route and carries no secret`() {
        assertEquals("https://nimrag.example.ts.net/api/device/tiles/map.pmtiles", OfflineMapRules.url("https://nimrag.example.ts.net"))
    }

    // ---- the copy ----

    @Test
    fun `a first download is fsynced and renamed into place, with no part left`() {
        val data = map(300_000)
        val server = FakeMapServer(data)
        val progress = mutableListOf<Long>()
        val c = MapCopy(File(dir, "tiles"), server, freeBytes = { Long.MAX_VALUE }, onProgress = { done, _ -> progress += done })
        val out = c.sync("https://s", "tok")
        assertEquals(MapOutcome.Ready(300_000, downloaded = true), out)
        assertArrayEquals(data, file().readBytes())
        assertFalse(part().exists())
        assertFalse(File(dir, "tiles/map.pmtiles.part.meta").exists())
        assertEquals(listOf(0L to null), server.gets)
        assertEquals(300_000L, progress.last())
        assertEquals(StoredMap(MapVersion(300_000, "\"v1\"", "Wed, 01 Jan 2026 00:00:00 GMT"), 300_000), c.have())
    }

    @Test
    fun `an interrupted download keeps its part and the next run resumes with a range guarded by the tag`() {
        val data = map(300_000)
        val server = FakeMapServer(data)
        server.cutAfter = 100_000
        val first = copy(server).sync("https://s", "tok")
        assertTrue(first is MapOutcome.Failed, first.toString())
        assertFalse(file().exists())
        assertEquals(100_000L, part().length())

        server.cutAfter = null
        val second = copy(server).sync("https://s", "tok")
        assertEquals(MapOutcome.Ready(300_000, downloaded = true), second)
        assertEquals(listOf(0L to null, 100_000L to "\"v1\""), server.gets)
        assertArrayEquals(data, file().readBytes())
        assertFalse(part().exists())
    }

    @Test
    fun `a changed file during a resume starts over from the whole new file`() {
        val old = map(300_000, seed = 1)
        val server = FakeMapServer(old)
        server.cutAfter = 100_000
        copy(server).sync("https://s", "tok")
        // The server's file is replaced by one of another size; the HEAD sees it, so the part is not resumed.
        val fresh = map(250_000, seed = 7)
        server.bytes = fresh
        server.etag = "\"v2\""
        server.cutAfter = null
        assertEquals(MapOutcome.Ready(250_000, downloaded = true), copy(server).sync("https://s", "tok"))
        assertArrayEquals(fresh, file().readBytes())
        assertEquals(0L, server.gets.last().first)
    }

    @Test
    fun `a server that ignores the range and sends everything still gives a whole file`() {
        val data = map(200_000)
        val server = object : MapHttp by FakeMapServer(data) {
            override fun get(url: String, token: String, from: Long, ifRange: String?): MapDownload =
                FakeMapServer(data).get(url, token, 0, null) // always 200
        }
        // A part of the same version is on disk (made by an earlier run).
        File(dir, "tiles").mkdirs()
        part().writeBytes(data.copyOf(50_000))
        File(dir, "tiles/map.pmtiles.part.meta").writeText("200000\n\"v1\"\nWed, 01 Jan 2026 00:00:00 GMT\n")
        assertEquals(MapOutcome.Ready(200_000, downloaded = true), copy(server).sync("https://s", "tok"))
        assertArrayEquals(data, file().readBytes())
    }

    @Test
    fun `a current copy is skipped with a single HEAD and no download`() {
        val data = map(120_000)
        val server = FakeMapServer(data)
        copy(server).sync("https://s", "tok")
        server.gets.clear()
        assertEquals(MapOutcome.Ready(120_000, downloaded = false), copy(server).sync("https://s", "tok"))
        assertTrue(server.gets.isEmpty())
    }

    @Test
    fun `a newer map replaces the old copy only when whole, so the old one keeps serving meanwhile`() {
        val old = map(120_000, seed = 1)
        val server = FakeMapServer(old)
        copy(server).sync("https://s", "tok")
        val fresh = map(130_000, seed = 9)
        server.bytes = fresh
        server.etag = "\"v2\""
        server.cutAfter = 60_000
        assertTrue(copy(server).sync("https://s", "tok") is MapOutcome.Failed)
        assertArrayEquals(old, file().readBytes()) // untouched while the part grows
        server.cutAfter = null
        assertEquals(MapOutcome.Ready(130_000, downloaded = true), copy(server).sync("https://s", "tok"))
        assertArrayEquals(fresh, file().readBytes())
    }

    @Test
    fun `a 404 keeps an old copy and says there is no map`() {
        val data = map(120_000)
        val server = FakeMapServer(data)
        copy(server).sync("https://s", "tok")
        server.bytes = null
        assertEquals(MapOutcome.NoMap, copy(server).sync("https://s", "tok"))
        assertArrayEquals(data, file().readBytes())
    }

    @Test
    fun `an unreachable server and a refused token are failures with fixed phrases`() {
        val server = FakeMapServer(map(1000))
        server.failHead = true
        val down = copy(server).sync("https://s", "tok") as MapOutcome.Failed
        assertTrue(down.unreachable)
        assertFalse(down.reason.contains("https"))
        server.failHead = false
        server.headStatus = 401
        assertEquals(MapOutcome.Failed("The server does not accept this phone"), copy(server).sync("https://s", "tok"))
        server.headStatus = 503
        assertEquals(MapOutcome.Failed("The server answered HTTP 503"), copy(server).sync("https://s", "tok"))
    }

    @Test
    fun `a network change stops the download cleanly and the part is kept`() {
        val data = map(400_000)
        val server = FakeMapServer(data)
        var reads = 0
        val c = copy(server, stop = { ++reads > 2 })
        assertEquals(MapOutcome.Stopped, c.sync("https://s", "tok"))
        assertTrue(part().length() in 1 until 400_000L)
        assertFalse(file().exists())
        // On Wi-Fi again it carries on from there.
        val resumed = copy(server).sync("https://s", "tok")
        assertEquals(MapOutcome.Ready(400_000, downloaded = true), resumed)
        assertArrayEquals(data, file().readBytes())
    }

    @Test
    fun `too little free space is refused before anything is written`() {
        val server = FakeMapServer(map(100_000))
        val out = copy(server, free = 1_000).sync("https://s", "tok")
        assertTrue(out is MapOutcome.NoSpace, out.toString())
        assertTrue(server.gets.isEmpty())
        assertFalse(part().exists())
    }

    @Test
    fun `a part whose identity is unknown is not resumed`() {
        val data = map(100_000)
        val server = FakeMapServer(data)
        File(dir, "tiles").mkdirs()
        part().writeBytes(data.copyOf(30_000)) // no .meta next to it
        assertEquals(MapOutcome.Ready(100_000, downloaded = true), copy(server).sync("https://s", "tok"))
        assertEquals(listOf(0L to null), server.gets)
        assertArrayEquals(data, file().readBytes())
    }

    @Test
    fun `off deletes the copy, the part and their identities`() {
        val server = FakeMapServer(map(100_000))
        val c = copy(server)
        c.sync("https://s", "tok")
        part().writeBytes(ByteArray(10))
        File(dir, "tiles/map.pmtiles.part.meta").writeText("1\n\n\n")
        c.delete()
        assertEquals(0, File(dir, "tiles").listFiles()!!.size)
        assertNull(c.have())
        assertEquals(0L, c.haveBytes())
        assertEquals(0L, c.partBytes())
    }

    @Test
    fun `no space says what is needed against what is free`() {
        val server = FakeMapServer(map(100_000))
        val out = copy(server, free = 1_000).sync("https://s", "tok") as MapOutcome.NoSpace
        assertEquals(100_000L + OfflineMapRules.FREE_SPACE_MARGIN, out.needBytes)
        assertEquals(1_000L, out.freeBytes)
    }

    @Test
    fun `a folder that does not exist yet reports the free space of the volume it will be on`() {
        val missing = File(dir, "a/b/c")
        assertTrue(freeSpaceOf(missing) > 0L)
        assertEquals(freeSpaceOf(dir), freeSpaceOf(missing))
    }

    @Test
    fun `no space waits 6 hours, other failures 15 minutes`() {
        assertEquals(6L * 3600_000L, OfflineMapRules.retryDelayMs(MapOutcome.NoSpace(280_000_000, 120_000_000)))
        assertEquals(15L * 60_000L, OfflineMapRules.retryDelayMs(MapOutcome.Failed("x")))
        assertEquals(15L * 60_000L, OfflineMapRules.retryDelayMs(MapOutcome.Failed("x", unreachable = true)))
    }

    @Test
    fun `a try waits for its time, but free space that has risen enough starts it at once`() {
        val need = 280_000_000L
        val retryAt = 10_000_000L
        // No wait recorded, or the time has come.
        assertTrue(OfflineMapRules.mayTry(5, 0, 0, 0))
        assertTrue(OfflineMapRules.mayTry(retryAt, retryAt, need, 0))
        assertTrue(OfflineMapRules.mayTry(retryAt + 1, retryAt, need, 0))
        // Waiting, still too little space.
        assertFalse(OfflineMapRules.mayTry(retryAt - 1_000, retryAt, need, need - 1))
        // Waiting, but it fits now.
        assertTrue(OfflineMapRules.mayTry(retryAt - 1_000, retryAt, need, need))
        // Another failure (no need recorded): free space says nothing, it waits.
        assertFalse(OfflineMapRules.mayTry(retryAt - 1_000, retryAt, 0, Long.MAX_VALUE))
        // A clock that went far backwards counts as due.
        val farBack = retryAt - OfflineMapRules.RETRY_AFTER_NO_SPACE_MS - 1
        assertTrue(OfflineMapRules.mayTry(farBack, retryAt, need, 0))
    }

    @Test
    fun `the no space line is logged at most once per 6 hours`() {
        val h = 3600_000L
        assertTrue(OfflineMapRules.shouldLogNoSpace(0, 1_000))
        assertFalse(OfflineMapRules.shouldLogNoSpace(100 * h, 100 * h + 6 * h - 1))
        assertTrue(OfflineMapRules.shouldLogNoSpace(100 * h, 100 * h + 6 * h))
        assertTrue(OfflineMapRules.shouldLogNoSpace(100 * h, 50 * h)) // clock went backwards
    }

    @Test
    fun `the subtitle for too little space`() {
        assertEquals("On · needs 280 MB free (120 MB free)", dev.nimrag.app.model.OfflineMapText.noSpace(280_000_000, 120_000_000))
        // The need rounds up, the free space down.
        assertEquals("On · needs 288 MB free (119 MB free)", dev.nimrag.app.model.OfflineMapText.noSpace(287_100_001, 119_999_999))
        assertEquals("On · needs 280 MB free (0 MB free)", dev.nimrag.app.model.OfflineMapText.noSpace(280_000_000, -5))
    }
}
