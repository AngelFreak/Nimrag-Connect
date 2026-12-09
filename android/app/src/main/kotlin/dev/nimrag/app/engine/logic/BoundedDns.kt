package dev.nimrag.app.engine.logic

import java.net.InetAddress
import java.net.UnknownHostException
import java.util.concurrent.Callable
import java.util.concurrent.ExecutionException
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException

/**
 * Name lookup with a time limit. `HttpURLConnection.connectTimeout` does not cover DNS, and a
 * lookup on a network without a working resolver can take many seconds, which is how a duty for
 * the watch could sit far beyond its connect timeout. The lookup runs on a helper thread and the
 * caller waits at most the budget; a lookup that is still running is left to end by itself (and
 * fills the system's cache for the next try).
 */
object BoundedDns {
    private val pool = Executors.newCachedThreadPool { r -> Thread(r, "nimrag-dns").apply { isDaemon = true } }

    /** The address of [host], or [UnknownHostException] when it is not known or not found within [budgetMs]. */
    fun resolve(
        host: String,
        budgetMs: Long,
        lookup: (String) -> InetAddress = { InetAddress.getByName(it) },
    ): InetAddress {
        if (isLiteral(host)) return lookup(host)
        val future = pool.submit(Callable { lookup(host) })
        try {
            return future.get(budgetMs.coerceAtLeast(1L), TimeUnit.MILLISECONDS)
        } catch (_: TimeoutException) {
            future.cancel(true)
            throw UnknownHostException("lookup took longer than the budget")
        } catch (e: ExecutionException) {
            throw (e.cause as? UnknownHostException) ?: UnknownHostException("lookup failed")
        } catch (e: InterruptedException) {
            Thread.currentThread().interrupt()
            throw UnknownHostException("lookup interrupted")
        }
    }

    /**
     * Looks [host] up within [connectMs] and returns what is left of that budget for the connect
     * itself (at least 500 ms), so lookup and connect together stay near [connectMs].
     */
    fun connectBudget(
        host: String,
        connectMs: Int,
        nanoTime: () -> Long = System::nanoTime,
        lookup: (String) -> InetAddress = { InetAddress.getByName(it) },
    ): Int {
        val started = nanoTime()
        resolve(host, connectMs.toLong(), lookup)
        val usedMs = (nanoTime() - started) / 1_000_000L
        return (connectMs - usedMs).coerceIn(minOf(MIN_CONNECT_MS, connectMs).toLong(), connectMs.toLong()).toInt()
    }

    private const val MIN_CONNECT_MS = 500

    /** An IPv4 or IPv6 literal needs no lookup (and `getByName` returns at once for it). */
    private fun isLiteral(host: String): Boolean =
        host.contains(':') || host.all { it.isDigit() || it == '.' }
}
