package dev.nimrag.app.engine.logic

import dev.nimrag.app.engine.auth.logic.HttpRequest
import dev.nimrag.app.engine.auth.logic.HttpTransport
import dev.nimrag.app.engine.auth.logic.HttpUrlTransport
import java.io.IOException

/**
 * The screen's question "does the server answer right now": `GET {server}/api/health` within
 * [BUDGET_MS] in total (name lookup, connect and answer, see [HttpUrlTransport]). Any answer below
 * 500 means the server is there; no answer in time, a failed lookup or connect, or a 5xx means it
 * is not. The result goes to [reach] so the engine's duties and the screen agree. Blocking: call
 * off the main thread. Nothing here logs, and the address is never put into a message.
 */
class ServerHealth(
    private val reach: Reachability,
    private val http: HttpTransport = HttpUrlTransport(BUDGET_MS, bounded = true),
) {
    /** True when the server at [base] (no trailing slash) answered. */
    fun check(base: String): Boolean {
        val up = try {
            http.send(HttpRequest("GET", "$base/api/health", mapOf("Accept" to "application/json"))).status < 500
        } catch (_: IOException) {
            false
        } catch (_: RuntimeException) {
            // A malformed address or the like: not an answer either.
            false
        }
        if (up) reach.reportSuccess() else reach.reportFailure()
        return up
    }

    companion object {
        const val BUDGET_MS = 2_500
    }
}
