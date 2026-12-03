package dev.nimrag.app.engine.logic

import java.io.IOException
import java.net.ConnectException
import java.net.NoRouteToHostException
import java.net.SocketTimeoutException
import java.net.UnknownHostException

/**
 * Whether the phone can reach the Nimrag server at all, as pure rules plus one small shared
 * holder ([Reachability]). The watch waits for the phone's reply to its duty requests (GPS assist,
 * weather) while a sync runs, so a duty must never sit out a long timeout against a network or a
 * server that is not there: it answers from what the phone has, or "none", at once.
 */
object ReachabilityRules {
    /** A failed connect or lookup counts for this long; a success clears it earlier. */
    const val SERVER_DOWN_MS = 60_000L

    /**
     * The active network can carry a request: it has Internet and Android has validated it. A VPN
     * (the tailnet) passes when it is validated itself or the network under it is, because a VPN's
     * own validation is not always reported.
     */
    fun networkUsable(info: UploadPolicy.NetworkInfo?): Boolean {
        if (info == null || !info.hasInternet) return false
        return info.validated || (info.vpn && info.underlyingValidated)
    }

    /**
     * A request to the Nimrag server failed at [failedAtMs] (0 = none, or cleared by a later
     * success) and it is [nowMs] now. A clock that went backwards says "not down".
     */
    fun serverDown(failedAtMs: Long, nowMs: Long): Boolean {
        if (failedAtMs <= 0L) return false
        val age = nowMs - failedAtMs
        return age in 0 until SERVER_DOWN_MS
    }

    /**
     * Whether [e] says the server could not be reached (no lookup, no route, refused, or no
     * connection within the connect timeout) as opposed to a slow answer or a broken one.
     */
    fun isUnreachable(e: Throwable): Boolean = when (e) {
        is UnknownHostException, is NoRouteToHostException, is ConnectException -> true
        is SocketTimeoutException -> e.message.orEmpty().contains("connect", ignoreCase = true)
        else -> e is IOException && e.cause?.let { it !== e && isUnreachable(it) } == true
    }

    /** The fixed phrase for the log when a duty is answered without a request. */
    const val REASON_NO_NETWORK = "no validated network"
    const val REASON_SERVER_DOWN = "server unreachable in the last minute"
}

/**
 * The engine-wide answer to "is it worth asking the server now". Any client of the server may
 * report a failure ([reportFailure]) or a success ([reportSuccess]); the network comes from
 * [network] (the active network as the upload rule sees it). Thread-safe.
 */
class Reachability(
    private val clock: () -> Long,
    private val network: () -> UploadPolicy.NetworkInfo?,
) {
    @Volatile private var failedAtMs = 0L

    fun networkUsable(): Boolean = ReachabilityRules.networkUsable(network())

    fun serverDown(): Boolean = ReachabilityRules.serverDown(failedAtMs, clock())

    /** Why a duty should not try the network now, or null when it may (fixed phrases, no addresses). */
    fun skipReason(): String? = when {
        !networkUsable() -> ReachabilityRules.REASON_NO_NETWORK
        serverDown() -> ReachabilityRules.REASON_SERVER_DOWN
        else -> null
    }

    /** A request to the server failed to connect or resolve. Other failures (an HTTP error, a slow read) do not count. */
    fun reportFailure() {
        failedAtMs = clock().coerceAtLeast(1L)
    }

    /** The server answered (any HTTP status): it is there. */
    fun reportSuccess() {
        failedAtMs = 0L
    }

    /** The active network changed: an earlier failure said nothing about the new one. */
    fun networkChanged() {
        failedAtMs = 0L
    }

    /** Reports [e] when it says the server is unreachable. */
    fun report(e: Throwable) {
        if (ReachabilityRules.isUnreachable(e)) reportFailure()
    }
}
