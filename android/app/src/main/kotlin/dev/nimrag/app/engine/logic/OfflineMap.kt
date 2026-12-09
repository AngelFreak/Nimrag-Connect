package dev.nimrag.app.engine.logic

import java.io.Closeable
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.io.InputStream

/*
 * The offline map (docs/design/polish/P-offline-fast-sync-and-map.md): the server's
 * `map.pmtiles` is copied into the phone's local server (`<data dir>/tiles/map.pmtiles`), which
 * serves it under `/tiles/` like the real server, so activity maps have a map without a network.
 * Pure rules and the copy itself, JDK types only, so it is unit-tested on the JVM. Nothing here
 * logs; the worker reports fixed phrases.
 */

/** What the phone knows about one version of the file; [size] is the whole file's size. */
data class MapVersion(val size: Long, val etag: String?, val lastModified: String?)

/** A file on the phone with the version it belongs to; [length] is what is really on disk. */
data class StoredMap(val version: MapVersion, val length: Long)

/** How the server answered the question "what do you have". */
sealed interface MapRemote {
    /** 404 (no map, or a server without the feature): keep any old copy. */
    data object Missing : MapRemote

    /** Anything else that is not a usable answer (401, 5xx, no size). */
    data class Unusable(val status: Int) : MapRemote

    data class Present(val version: MapVersion) : MapRemote
}

object OfflineMapRules {
    const val FILE_NAME = "map.pmtiles"
    const val PART_NAME = "map.pmtiles.part"
    const val META_NAME = "map.pmtiles.meta"
    const val PART_META_NAME = "map.pmtiles.part.meta"

    /** The server is asked at most this often (plus when the switch is turned on, and to finish a part). */
    const val CHECK_EVERY_MS = 24L * 3600_000L

    /** After a failed check or download, wait this long. Never tried more often than this, a network change included. */
    const val RETRY_AFTER_FAILURE_MS = 15L * 60_000L

    /**
     * After "not enough free space" the same check would fail the same way (and log the same
     * line), so it waits this long. Turning the switch off and on starts at once, and so does free
     * space that has risen enough (see [mayTry]).
     */
    const val RETRY_AFTER_NO_SPACE_MS = 6L * 3600_000L

    /** How long to wait after [outcome] (only the two failures wait). */
    fun retryDelayMs(outcome: MapOutcome): Long = when (outcome) {
        is MapOutcome.NoSpace -> RETRY_AFTER_NO_SPACE_MS
        else -> RETRY_AFTER_FAILURE_MS
    }

    /**
     * Whether a try may start now. [retryAtMs] is when the last failure said to try again (0 =
     * none); a clock that went backwards counts as due. Before that time only free space that has
     * grown to [needBytes] (what the last "no space" failure asked for, 0 = it was another failure)
     * starts it early.
     */
    fun mayTry(nowMs: Long, retryAtMs: Long, needBytes: Long, freeBytes: Long): Boolean {
        if (retryAtMs <= 0L || nowMs >= retryAtMs || nowMs < retryAtMs - RETRY_AFTER_NO_SPACE_MS) return true
        return needBytes > 0L && freeBytes >= needBytes
    }

    /** The "no space" failure goes to the log at most once per [RETRY_AFTER_NO_SPACE_MS] (0 = never logged). */
    fun shouldLogNoSpace(lastLoggedMs: Long, nowMs: Long): Boolean =
        lastLoggedMs <= 0L || nowMs < lastLoggedMs || nowMs - lastLoggedMs >= RETRY_AFTER_NO_SPACE_MS

    /** Never fill the phone: a download needs this much free space beyond the file itself. */
    const val FREE_SPACE_MARGIN = 200L * 1024 * 1024

    /** The file behind the device token (the web's `/tiles/...` needs a session, which the app does not hold). */
    fun url(base: String): String = "$base/api/device/tiles/$FILE_NAME"

    /** Wi-Fi or Ethernet (unmetered) or a VPN over one, and validated: the only network a copy of tens of MB goes over. */
    fun networkAllows(network: UploadPolicy.NetworkInfo?): Boolean =
        ReachabilityRules.networkUsable(network) && network != null && network.unmetered

    sealed interface Wait {
        data object NotSignedIn : Wait

        data object NeedsWifi : Wait

        /** Checked within a day and nothing is half done. */
        data object Checked : Wait
    }

    sealed interface Plan {
        /** The switch is off: remove the copy and any part. */
        data object Delete : Plan

        data class Hold(val why: Wait) : Plan

        /** Ask the server (and then download, resume or stop). */
        data object Check : Plan
    }

    /**
     * What to do now. [partBytes] is what an unfinished download left (0 = none); finishing one is
     * not held back by the once-a-day rule. [lastCheckedMs] 0 = never (also set when the switch
     * is turned on); a clock that went backwards counts as due.
     */
    fun plan(
        enabled: Boolean,
        signedIn: Boolean,
        network: UploadPolicy.NetworkInfo?,
        lastCheckedMs: Long,
        partBytes: Long,
        nowMs: Long,
    ): Plan {
        if (!enabled) return Plan.Delete
        if (!signedIn) return Plan.Hold(Wait.NotSignedIn)
        if (!networkAllows(network)) return Plan.Hold(Wait.NeedsWifi)
        val due = lastCheckedMs <= 0L || nowMs < lastCheckedMs || nowMs - lastCheckedMs >= CHECK_EVERY_MS
        return if (due || partBytes > 0L) Plan.Check else Plan.Hold(Wait.Checked)
    }

    /** How long until the next check is due (for the worker's sleep); at least a minute. */
    fun untilDueMs(lastCheckedMs: Long, nowMs: Long): Long {
        if (lastCheckedMs <= 0L || nowMs < lastCheckedMs) return 60_000L
        return (CHECK_EVERY_MS - (nowMs - lastCheckedMs)).coerceAtLeast(60_000L)
    }

    /** Same size and, when both sides know one, the same `ETag`, else the same `Last-Modified`. */
    fun sameVersion(a: MapVersion, b: MapVersion): Boolean {
        if (a.size != b.size) return false
        if (a.etag != null && b.etag != null) return a.etag == b.etag
        if (a.lastModified != null && b.lastModified != null) return a.lastModified == b.lastModified
        return true
    }

    /** The validator for `If-Range`: the `ETag` if there is one, else `Last-Modified`; null: none (no safe resume). */
    fun validator(v: MapVersion): String? = v.etag ?: v.lastModified

    sealed interface Decision {
        data object NoMap : Decision

        /** The server gave no usable answer: try again later. */
        data class Retry(val status: Int) : Decision

        /** The copy on the phone is the server's current file. */
        data object UpToDate : Decision

        /** The part is the whole file already: only the rename is left. */
        data object FinishPart : Decision

        /** Download from [from] (0 = from the start). */
        data class Download(val from: Long) : Decision
    }

    /**
     * Download, resume, skip. A copy counts only when it is whole ([StoredMap.length] equals its
     * size) and the same version. A part is resumed only when it is of the same version and the
     * server gave a validator to check it with; otherwise the download starts over.
     */
    fun decide(remote: MapRemote, have: StoredMap?, part: StoredMap?): Decision = when (remote) {
        MapRemote.Missing -> Decision.NoMap
        is MapRemote.Unusable -> Decision.Retry(remote.status)
        is MapRemote.Present -> {
            val r = remote.version
            when {
                have != null && have.length == have.version.size && sameVersion(have.version, r) -> Decision.UpToDate
                part != null && sameVersion(part.version, r) && part.length == r.size -> Decision.FinishPart
                part != null && sameVersion(part.version, r) && part.length in 1 until r.size && validator(r) != null ->
                    Decision.Download(part.length)
                else -> Decision.Download(0L)
            }
        }
    }

    /** `bytes a-b/total` as (start, end, total), or null when it is not that. */
    fun parseContentRange(value: String?): Triple<Long, Long, Long>? {
        val m = Regex("""^\s*bytes\s+(\d+)-(\d+)/(\d+)\s*$""", RegexOption.IGNORE_CASE).find(value ?: return null) ?: return null
        val (a, b, c) = m.destructured
        val start = a.toLongOrNull() ?: return null
        val end = b.toLongOrNull() ?: return null
        val total = c.toLongOrNull() ?: return null
        return if (end >= start && end < total) Triple(start, end, total) else null
    }

    /** 0 to 100, never 100 before the last byte is there. */
    fun percent(done: Long, total: Long): Int =
        if (total <= 0L) 0 else (done * 100 / total).toInt().coerceIn(0, if (done >= total) 100 else 99)
}

// ---- the copy ----

/** An answer to the question "what do you have"; [size] -1 when not given. */
class MapHead(val status: Int, val size: Long, val etag: String?, val lastModified: String?)

/** A started download: closing it ends the request. */
interface MapDownload : Closeable {
    val status: Int
    val etag: String?
    val lastModified: String?

    /** `Content-Length` of this answer, -1 when not given. */
    val contentLength: Long
    val contentRange: String?
    val body: InputStream
}

/** The two calls the copy makes; the real one is `UrlConnectionMapHttp`. IO errors are thrown. */
interface MapHttp {
    /** `HEAD url` with the Bearer token. */
    fun head(url: String, token: String): MapHead

    /** `GET url` with the Bearer token; from [from] on when it is above 0, guarded by `If-Range: [ifRange]`. */
    fun get(url: String, token: String, from: Long, ifRange: String?): MapDownload
}

/**
 * Free bytes on the volume of [dir]. The folder may not exist yet (it is made at the first
 * download) and `usableSpace` of a missing path is 0, so the nearest folder that exists answers.
 */
internal fun freeSpaceOf(dir: File): Long {
    var d: File? = dir
    while (d != null && !d.exists()) d = d.parentFile
    return d?.usableSpace ?: 0L
}

/** How one run of [MapCopy.sync] ended. */
sealed interface MapOutcome {
    /** The copy is the server's current file ([bytes] on disk). */
    data class Ready(val bytes: Long, val downloaded: Boolean) : MapOutcome

    data object NoMap : MapOutcome

    /** The network or the switch changed: the part is kept for later. */
    data object Stopped : MapOutcome

    /** Not enough free space: [needBytes] (the file and the margin) against [freeBytes] now. */
    data class NoSpace(val needBytes: Long, val freeBytes: Long) : MapOutcome

    /** [reason] is a fixed phrase. [unreachable]: the server could not be reached at all. */
    data class Failed(val reason: String, val unreachable: Boolean = false) : MapOutcome
}

/**
 * The files of the offline map in [dir] (`<data dir>/tiles`): `map.pmtiles` and its `.meta`,
 * and while a download runs `map.pmtiles.part` and its `.meta`. The local server serves only
 * `map.pmtiles` (the other names are not tile names). Downloads resume with a `Range` request
 * guarded by `If-Range`, are fsynced, and replace the old copy with one rename, so the server
 * never serves a half file. Blocking: call off the main and BLE threads.
 */
class MapCopy(
    private val dir: File,
    private val http: MapHttp,
    private val freeBytes: () -> Long = { freeSpaceOf(dir) },
    /** Called with (bytes done, total) while a download runs. */
    private val onProgress: (Long, Long) -> Unit = { _, _ -> },
    /** Asked between chunks: true ends the download and keeps the part. */
    private val shouldStop: () -> Boolean = { false },
) {
    private val file get() = File(dir, OfflineMapRules.FILE_NAME)
    private val part get() = File(dir, OfflineMapRules.PART_NAME)
    private val meta get() = File(dir, OfflineMapRules.META_NAME)
    private val partMeta get() = File(dir, OfflineMapRules.PART_META_NAME)

    /** The whole copy on the phone, if there is one. */
    fun have(): StoredMap? = stored(file, meta)

    /** Free space where the map goes now. */
    fun freeSpace(): Long = freeBytes()

    /** Bytes of an unfinished download (0 = none). */
    fun partBytes(): Long = part.takeIf { it.isFile }?.length() ?: 0L

    /** Bytes of the copy (0 = none). */
    fun haveBytes(): Long = file.takeIf { it.isFile }?.length() ?: 0L

    /** The switch is off: the copy and any part go. */
    fun delete() {
        for (f in listOf(file, meta, part, partMeta)) f.delete()
        File(dir, ".${OfflineMapRules.META_NAME}.tmp").delete()
    }

    fun sync(base: String, token: String): MapOutcome {
        val url = OfflineMapRules.url(base)
        val remote = try {
            val head = http.head(url, token)
            when {
                head.status == 404 -> MapRemote.Missing
                head.status == 200 && head.size > 0 -> MapRemote.Present(MapVersion(head.size, head.etag, head.lastModified))
                else -> MapRemote.Unusable(head.status)
            }
        } catch (e: IOException) {
            return MapOutcome.Failed(UploadPolicy.describeIo(e), ReachabilityRules.isUnreachable(e))
        }
        val have = have()
        val unfinished = stored(part, partMeta)
        return when (val d = OfflineMapRules.decide(remote, have, unfinished)) {
            OfflineMapRules.Decision.NoMap -> MapOutcome.NoMap
            is OfflineMapRules.Decision.Retry -> MapOutcome.Failed(
                if (d.status == 401 || d.status == 403) "The server does not accept this phone" else "The server answered HTTP ${d.status}",
            )
            OfflineMapRules.Decision.UpToDate -> {
                part.delete()
                partMeta.delete()
                MapOutcome.Ready(have?.length ?: 0L, downloaded = false)
            }
            OfflineMapRules.Decision.FinishPart -> finish((remote as MapRemote.Present).version)
            is OfflineMapRules.Decision.Download -> download(url, token, (remote as MapRemote.Present).version, d.from)
        }
    }

    private fun download(url: String, token: String, remote: MapVersion, from: Long): MapOutcome {
        val need = remote.size - from + OfflineMapRules.FREE_SPACE_MARGIN
        val free = freeBytes()
        if (free < need) return MapOutcome.NoSpace(need, free)
        dir.mkdirs()
        return try {
            http.get(url, token, from, if (from > 0L) OfflineMapRules.validator(remote) else null).use { reply ->
                transfer(reply, remote, from)
            }
        } catch (e: IOException) {
            // The bytes written so far stay; the next run resumes.
            if (shouldStop()) MapOutcome.Stopped else MapOutcome.Failed(UploadPolicy.describeIo(e), ReachabilityRules.isUnreachable(e))
        }
    }

    private fun transfer(reply: MapDownload, remote: MapVersion, from: Long): MapOutcome {
        val version: MapVersion
        val append: Boolean
        when (reply.status) {
            206 -> {
                val range = OfflineMapRules.parseContentRange(reply.contentRange)
                if (from <= 0L || range == null || range.first != from || range.third != remote.size) {
                    return MapOutcome.Failed("The server answered a range this phone did not ask for")
                }
                version = remote
                append = true
            }
            200 -> {
                // The whole file: the file changed since the check, or the server ignored the range.
                // Either way it starts over, with the identity this answer carries.
                val size = reply.contentLength
                if (size <= 0L) return MapOutcome.Failed("The server gave no size for the map")
                val need = size + OfflineMapRules.FREE_SPACE_MARGIN
                val free = freeBytes()
                if (free < need) return MapOutcome.NoSpace(need, free)
                version = MapVersion(size, reply.etag, reply.lastModified)
                append = false
            }
            404 -> return MapOutcome.NoMap
            else -> return MapOutcome.Failed(
                if (reply.status == 401 || reply.status == 403) "The server does not accept this phone" else "The server answered HTTP ${reply.status}",
            )
        }
        if (!append) {
            part.delete()
            partMeta.delete()
        }
        writeMeta(partMeta, version)
        var done = if (append) from else 0L
        val total = version.size
        FileOutputStream(part, append).use { out ->
            val buffer = ByteArray(64 * 1024)
            onProgress(done, total)
            while (done < total) {
                if (shouldStop()) {
                    out.flush()
                    out.fd.sync()
                    return MapOutcome.Stopped
                }
                val n = reply.body.read(buffer)
                if (n < 0) break
                val take = minOf(n.toLong(), total - done).toInt()
                out.write(buffer, 0, take)
                done += take
                onProgress(done, total)
            }
            out.flush()
            out.fd.sync()
        }
        if (done != total) return MapOutcome.Failed("The connection ended before the whole map arrived")
        return finish(version)
    }

    /** The part is complete: it becomes the copy in one rename, then its identity is written. */
    private fun finish(version: MapVersion): MapOutcome {
        if (part.length() != version.size) {
            part.delete()
            partMeta.delete()
            return MapOutcome.Failed("The map on the phone did not match the server's size")
        }
        if (!part.renameTo(file)) return MapOutcome.Failed("Could not save the map on the phone")
        // Rename first, identity second: a crash between leaves a file whose old identity no longer
        // matches, so it is fetched again rather than trusted.
        writeMeta(meta, version)
        partMeta.delete()
        return MapOutcome.Ready(file.length(), downloaded = true)
    }

    private fun stored(f: File, m: File): StoredMap? {
        if (!f.isFile) return null
        val v = readMeta(m) ?: return null
        return StoredMap(v, f.length())
    }

    private fun writeMeta(target: File, v: MapVersion) {
        dir.mkdirs()
        val tmp = File(dir, ".${target.name}.tmp")
        try {
            FileOutputStream(tmp).use {
                it.write("${v.size}\n${v.etag.orEmpty()}\n${v.lastModified.orEmpty()}\n".toByteArray(Charsets.UTF_8))
                it.flush()
                it.fd.sync()
            }
            if (!tmp.renameTo(target)) throw IOException("cannot save the map's identity")
        } finally {
            if (tmp.exists()) tmp.delete()
        }
    }

    private fun readMeta(m: File): MapVersion? = try {
        val lines = m.takeIf { it.isFile }?.readText(Charsets.UTF_8)?.split('\n')
        val size = lines?.getOrNull(0)?.toLongOrNull()
        if (lines == null || size == null || size <= 0L) null else MapVersion(size, lines.getOrNull(1)?.ifEmpty { null }, lines.getOrNull(2)?.ifEmpty { null })
    } catch (_: IOException) {
        null
    }
}
