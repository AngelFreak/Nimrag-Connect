package dev.nimrag.app.engine.logic

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Assertions.assertThrows
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import java.io.IOException
import java.net.ConnectException
import java.net.InetAddress
import java.net.NoRouteToHostException
import java.net.SocketTimeoutException
import java.net.UnknownHostException

class ReachabilityTest {
    private fun net(internet: Boolean = true, validated: Boolean = true, vpn: Boolean = false, under: Boolean = false) =
        UploadPolicy.NetworkInfo(hasInternet = internet, unmetered = true, vpn = vpn, validated = validated, underlyingValidated = under)

    @Test
    fun `a network is usable only with Internet that Android has validated`() {
        assertTrue(ReachabilityRules.networkUsable(net()))
        assertFalse(ReachabilityRules.networkUsable(null))
        assertFalse(ReachabilityRules.networkUsable(net(internet = false)))
        assertFalse(ReachabilityRules.networkUsable(net(validated = false)))
    }

    @Test
    fun `a VPN passes when it or the network under it is validated, so the tailnet keeps working`() {
        assertTrue(ReachabilityRules.networkUsable(net(vpn = true, validated = true)))
        assertTrue(ReachabilityRules.networkUsable(net(vpn = true, validated = false, under = true)))
        assertFalse(ReachabilityRules.networkUsable(net(vpn = true, validated = false, under = false)))
        // "Under" only counts for a VPN.
        assertFalse(ReachabilityRules.networkUsable(net(vpn = false, validated = false, under = true)))
    }

    @Test
    fun `the server counts as down for a minute after a failure`() {
        assertFalse(ReachabilityRules.serverDown(0, 1_000_000))
        assertTrue(ReachabilityRules.serverDown(1_000_000, 1_000_000))
        assertTrue(ReachabilityRules.serverDown(1_000_000, 1_059_999))
        assertFalse(ReachabilityRules.serverDown(1_000_000, 1_060_000))
        // A clock that went backwards says "not down".
        assertFalse(ReachabilityRules.serverDown(1_000_000, 999_000))
    }

    @Test
    fun `only a failure to resolve or connect says unreachable`() {
        assertTrue(ReachabilityRules.isUnreachable(UnknownHostException("x")))
        assertTrue(ReachabilityRules.isUnreachable(ConnectException("x")))
        assertTrue(ReachabilityRules.isUnreachable(NoRouteToHostException("x")))
        assertTrue(ReachabilityRules.isUnreachable(SocketTimeoutException("failed to connect to host after 2500ms")))
        assertTrue(ReachabilityRules.isUnreachable(SocketTimeoutException("connect timed out")))
        assertFalse(ReachabilityRules.isUnreachable(SocketTimeoutException("Read timed out")))
        assertFalse(ReachabilityRules.isUnreachable(IOException("The server's answer is too long")))
        assertTrue(ReachabilityRules.isUnreachable(IOException("wrapped", UnknownHostException("x"))))
        assertFalse(ReachabilityRules.isUnreachable(IllegalStateException()))
    }

    @Test
    fun `a failure marks the server down, a success or a network change clears it`() {
        var now = 5_000_000L
        var network: UploadPolicy.NetworkInfo? = net()
        val reach = Reachability({ now }, { network })
        assertFalse(reach.serverDown())
        assertNull(reach.skipReason())

        reach.report(IOException("not about reachability"))
        assertFalse(reach.serverDown())

        reach.report(ConnectException("x"))
        assertTrue(reach.serverDown())
        assertEquals("server unreachable in the last minute", reach.skipReason())
        now += 61_000
        assertFalse(reach.serverDown())

        reach.reportFailure()
        reach.reportSuccess()
        assertFalse(reach.serverDown())

        reach.reportFailure()
        reach.networkChanged()
        assertFalse(reach.serverDown())

        network = net(validated = false)
        assertEquals("no validated network", reach.skipReason())
        reach.reportFailure()
        // No network is the first reason given.
        assertEquals("no validated network", reach.skipReason())
    }

    @Test
    fun `a lookup that hangs is cut at the budget`() {
        val hang = { _: String -> Thread.sleep(10_000); InetAddress.getLoopbackAddress() }
        val started = System.nanoTime()
        assertThrows(UnknownHostException::class.java) { BoundedDns.resolve("nimrag.example.ts.net", 200, hang) }
        assertTrue((System.nanoTime() - started) / 1_000_000 < 1_500)
    }

    @Test
    fun `a lookup that fails or finishes in time is passed on, and the connect gets what is left`() {
        val loopback = InetAddress.getLoopbackAddress()
        assertEquals(loopback, BoundedDns.resolve("nimrag.example.ts.net", 500) { loopback })
        assertThrows(UnknownHostException::class.java) {
            BoundedDns.resolve("nimrag.example.ts.net", 500) { throw UnknownHostException("no such host") }
        }
        var t = 0L
        val clock = { t }
        val left = BoundedDns.connectBudget("nimrag.example.ts.net", 2_500, clock) { t += 1_000_000_000L; loopback }
        assertEquals(1_500, left)
        // Never below half a second, never above the budget.
        assertEquals(500, BoundedDns.connectBudget("h.example", 2_500, clock) { t += 2_400_000_000L; loopback })
        assertEquals(2_500, BoundedDns.connectBudget("h.example", 2_500, clock) { loopback })
    }
}
