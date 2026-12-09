package dev.nimrag.app.engine.logic

import dev.nimrag.app.engine.auth.logic.HttpResponse
import dev.nimrag.app.engine.auth.logic.HttpTransport
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import java.net.ConnectException
import java.net.SocketTimeoutException
import java.net.UnknownHostException

class ServerHealthTest {
    private var now = 1_000L
    private val reach = Reachability({ now }, { null })

    private fun health(http: HttpTransport) = ServerHealth(reach, http)

    private fun answer(status: Int) = HttpTransport { HttpResponse(status, emptyMap(), "") }

    @Test
    fun `an answer below 500 means the server is there, and clears an earlier failure`() {
        reach.reportFailure()
        assertTrue(reach.serverDown())
        for (status in listOf(200, 204, 301, 401, 404)) assertTrue(health(answer(status)).check("https://s"), "$status")
        assertFalse(reach.serverDown())
    }

    @Test
    fun `no answer, a failed lookup or connect and a 5xx mean it is not, and the engine hears of it`() {
        val failures = listOf<HttpTransport>(
            HttpTransport { throw UnknownHostException("x") },
            HttpTransport { throw ConnectException("x") },
            HttpTransport { throw SocketTimeoutException("Read timed out") },
            answer(502),
            answer(503),
        )
        for (f in failures) {
            reach.reportSuccess()
            assertFalse(health(f).check("https://s"))
            assertTrue(reach.serverDown())
        }
    }

    @Test
    fun `asks for the health route of the server and sends nothing secret`() {
        var url = ""
        var headers = emptyMap<String, String>()
        health { r -> url = r.url; headers = r.headers; HttpResponse(200, emptyMap(), "") }.check("https://s.example")
        assertEquals("https://s.example/api/health", url)
        assertFalse(headers.keys.any { it.equals("cookie", true) || it.equals("authorization", true) })
    }
}
