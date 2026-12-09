package dev.nimrag.app.engine.upload

import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import dev.nimrag.app.engine.EngineSettings
import dev.nimrag.app.engine.logic.MapCopy
import dev.nimrag.app.engine.logic.MapHttp
import dev.nimrag.app.engine.logic.MapOutcome
import dev.nimrag.app.engine.logic.NetworkChangeFilter
import dev.nimrag.app.engine.logic.OfflineMapRules
import dev.nimrag.app.engine.logic.UploadPolicy
import dev.nimrag.app.engine.store.EngineLog
import dev.nimrag.app.engine.store.NetworkProbe
import dev.nimrag.app.model.OfflineMapPhase
import dev.nimrag.app.model.OfflineMapText
import dev.nimrag.app.model.OfflineMapStatus
import java.io.File
import java.util.concurrent.Semaphore
import java.util.concurrent.TimeUnit

/**
 * Keeps the offline map on the phone (docs/design/polish/P-offline-fast-sync-and-map.md): with
 * the choice On, the server's `map.pmtiles` is copied to `<local server data>/tiles/` over an
 * unmetered, validated network, checked at most once a day (and when the choice is turned on),
 * resumed after an interruption; with it Off the copy goes. The decisions are [OfflineMapRules]
 * and the copy is [MapCopy]; this only gives them a thread, the network and the settings.
 *
 * Own thread ("nimrag-map"), never the BLE thread or the main thread. A network change wakes it,
 * and a running download stops at once when the network is no longer allowed (the part is kept).
 * Nothing about the server's address or the token is logged.
 */
class OfflineMapWorker(
    private val network: NetworkProbe,
    private val settings: EngineSettings,
    private val log: EngineLog,
    /** `<data dir of the local server>/tiles`. */
    private val dir: File,
    private val http: MapHttp,
    /** Ends the request that is running (the network changed). */
    private val abort: () -> Unit,
    private val onStatus: (OfflineMapStatus) -> Unit,
    private val clock: () -> Long = System::currentTimeMillis,
) {
    private val signal = Semaphore(0)
    private val startLock = Any()
    private var started = false
    private val networkFilter = NetworkChangeFilter()

    @Volatile private var lastPercent = -1

    fun start() {
        synchronized(startLock) {
            if (started) return
            started = true
        }
        Thread({
            watchNetwork()
            while (true) {
                val waitMs = try {
                    runOnce()
                } catch (t: Throwable) {
                    log.error("Offline map error: ${t.javaClass.simpleName}")
                    RETRY_AFTER_ERROR_MS
                }
                signal.tryAcquire(waitMs, TimeUnit.MILLISECONDS)
                signal.drainPermits()
            }
        }, "nimrag-map").apply { isDaemon = true }.start()
    }

    /** The choice, the sign-in or anything else it depends on changed. */
    fun wake() {
        signal.release()
    }

    /** The choice "Offline map" changed. Turning it on checks the server at once. */
    fun onChoiceChanged() {
        if (settings.offlineMap) {
            settings.mapCheckedAtMs = 0L
            settings.mapNoMap = false
            clearRetry()
        } else {
            abort() // a running download ends; the next pass removes the copy
        }
        wake()
    }

    private fun watchNetwork() {
        try {
            network.connectivity.registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
                override fun onCapabilitiesChanged(net: Network, caps: NetworkCapabilities) = changed(network.infoOf(caps))

                override fun onLost(net: Network) = changed(null)
            })
        } catch (e: Exception) {
            log.warn("Offline map: could not watch network changes: ${e.javaClass.simpleName}")
        }
    }

    private fun changed(info: UploadPolicy.NetworkInfo?) {
        if (!networkFilter.shouldWake(info)) return
        // A failure's wait is kept (never tried more often than every 15 min, see OfflineMapRules).
        if (!OfflineMapRules.networkAllows(info)) abort()
        wake()
    }

    // ---- worker thread ----

    private fun stillAllowed() = settings.offlineMap && OfflineMapRules.networkAllows(network.current())

    private fun runOnce(): Long {
        val copy = MapCopy(
            dir,
            http,
            onProgress = { done, total -> progress(done, total) },
            shouldStop = { !stillAllowed() },
        )
        if (!settings.offlineMap) {
            copy.delete()
            settings.mapNoMap = false
            publish(OfflineMapStatus(OfflineMapPhase.Off))
            return IDLE_MS
        }
        val base = UploadPolicy.normalizeServerUrl(settings.serverUrl)
        val token = settings.token
        val now = clock()
        val plan = OfflineMapRules.plan(
            enabled = true,
            signedIn = base != null && token != null,
            network = network.current(),
            lastCheckedMs = settings.mapCheckedAtMs,
            partBytes = copy.partBytes(),
            nowMs = now,
        )
        when (plan) {
            OfflineMapRules.Plan.Delete -> return IDLE_MS
            is OfflineMapRules.Plan.Hold -> {
                publish(idleStatus(copy, plan.why))
                return if (plan.why == OfflineMapRules.Wait.Checked) {
                    OfflineMapRules.untilDueMs(settings.mapCheckedAtMs, now).coerceAtMost(IDLE_MS)
                } else {
                    IDLE_MS
                }
            }
            OfflineMapRules.Plan.Check -> Unit
        }
        if (base == null || token == null) return IDLE_MS
        val retryAtMs = settings.mapRetryAtMs
        if (!OfflineMapRules.mayTry(now, retryAtMs, settings.mapNeedBytes, copy.freeSpace())) {
            publish(idleStatus(copy, null))
            // Woken at least hourly, so free space that has risen is noticed.
            return (retryAtMs - now).coerceIn(1_000L, IDLE_MS)
        }
        lastPercent = -1
        publish(statusWhileWorking(copy))
        when (val result = copy.sync(base, token)) {
            is MapOutcome.Ready -> {
                settings.mapCheckedAtMs = clock()
                settings.mapNoMap = false
                clearRetry()
                if (result.downloaded) log.info("Offline map: the map is on this phone (${megabytes(result.bytes)})")
                publish(OfflineMapStatus(OfflineMapPhase.Ready, bytes = result.bytes))
            }
            MapOutcome.NoMap -> {
                settings.mapCheckedAtMs = clock()
                settings.mapNoMap = true
                clearRetry()
                log.info("Offline map: the server has no map")
                publish(OfflineMapStatus(OfflineMapPhase.NoMapOnServer, bytes = copy.haveBytes()))
            }
            MapOutcome.Stopped -> {
                // The network or the choice changed; the next pass decides what that means.
                publish(idleStatus(copy, null))
                return STOPPED_RECHECK_MS
            }
            is MapOutcome.NoSpace -> {
                val at = clock()
                settings.mapRetryAtMs = at + OfflineMapRules.retryDelayMs(result)
                settings.mapNeedBytes = result.needBytes
                if (OfflineMapRules.shouldLogNoSpace(settings.mapSpaceLoggedAtMs, at)) {
                    settings.mapSpaceLoggedAtMs = at
                    log.warn("Offline map: ${OfflineMapText.noSpace(result.needBytes, result.freeBytes)}")
                }
                publish(idleStatus(copy, null))
                // Woken hourly: free space that has risen starts the copy (see mayTry).
                return IDLE_MS
            }
            is MapOutcome.Failed -> {
                settings.mapRetryAtMs = clock() + OfflineMapRules.retryDelayMs(result)
                settings.mapNeedBytes = 0L
                log.warn("Offline map: ${result.reason}")
                publish(idleStatus(copy, null))
                return OfflineMapRules.RETRY_AFTER_FAILURE_MS
            }
        }
        return OfflineMapRules.untilDueMs(settings.mapCheckedAtMs, clock()).coerceAtMost(IDLE_MS)
    }

    /** What to show while nothing is downloading: a copy if there is one, else what is being waited for. */
    private fun idleStatus(copy: MapCopy, why: OfflineMapRules.Wait?): OfflineMapStatus {
        val have = copy.haveBytes()
        return when {
            settings.mapNoMap -> OfflineMapStatus(OfflineMapPhase.NoMapOnServer, bytes = have)
            have > 0L -> OfflineMapStatus(OfflineMapPhase.Ready, bytes = have)
            why == OfflineMapRules.Wait.NotSignedIn -> OfflineMapStatus(OfflineMapPhase.WaitsForSignIn)
            why == OfflineMapRules.Wait.NeedsWifi -> OfflineMapStatus(OfflineMapPhase.WaitsForWifi)
            settings.mapNeedBytes > 0L && clock() < settings.mapRetryAtMs ->
                OfflineMapStatus(OfflineMapPhase.NoSpace, needBytes = settings.mapNeedBytes, freeBytes = copy.freeSpace())
            else -> OfflineMapStatus(OfflineMapPhase.Pending)
        }
    }

    private fun statusWhileWorking(copy: MapCopy): OfflineMapStatus {
        val have = copy.haveBytes()
        return if (have > 0L) OfflineMapStatus(OfflineMapPhase.Ready, bytes = have) else OfflineMapStatus(OfflineMapPhase.Pending)
    }

    private fun progress(done: Long, total: Long) {
        val pct = OfflineMapRules.percent(done, total)
        if (pct == lastPercent) return
        lastPercent = pct
        publish(OfflineMapStatus(OfflineMapPhase.Downloading, bytes = done, percent = pct))
    }

    private fun publish(status: OfflineMapStatus) {
        try {
            onStatus(status)
        } catch (e: Exception) {
            log.error("Could not publish the offline map state: ${e.javaClass.simpleName}")
        }
    }

    private fun clearRetry() {
        settings.mapRetryAtMs = 0L
        settings.mapNeedBytes = 0L
    }

    private fun megabytes(bytes: Long) = "${(bytes + 500_000L) / 1_000_000L} MB"

    private companion object {
        const val IDLE_MS = 3_600_000L
        const val RETRY_AFTER_ERROR_MS = 60_000L
        const val STOPPED_RECHECK_MS = 1_000L
    }
}
