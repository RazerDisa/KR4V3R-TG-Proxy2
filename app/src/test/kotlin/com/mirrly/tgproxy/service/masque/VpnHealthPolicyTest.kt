package com.mirrly.tgproxy.service.masque

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class VpnHealthPolicyTest {

    private val policy = VpnHealthPolicy()

    private fun check(
        ok: Long = 0,
        fails: Int = 0,
        now: Long = 0,
        connected: Boolean = true,
        network: Boolean = true,
        idle: Boolean = false,
        supported: Boolean = true
    ) = policy.evaluate(VpnHealthPolicy.Sample(connected, supported, ok, fails, network, idle, now))

    @Test
    fun connectedSessionIsNotReportedAsWorkingUntilDataCameBack() {
        assertEquals(VpnHealth.CONNECTING, check(connected = false).health)
        assertEquals(VpnHealth.CHECKING, check().health)
        assertEquals(VpnHealth.OK, check(ok = 1).health)
    }

    @Test
    fun singleLostProbeDoesNotDropWorkingVpn() {
        check(ok = 1)
        val d = check(ok = 1, fails = 2)
        assertEquals(VpnHealth.OK, d.health)
        assertFalse(d.reconnect)
    }

    @Test
    fun deadTunnelIsReconnectedWithGrowingPauses() {
        check(ok = 5)
        assertEquals(VpnHealthPolicy.Decision(VpnHealth.BROKEN, true), check(ok = 5, fails = 3, now = 1_000))
        policy.onReconnect(1_000)
        assertEquals(VpnHealth.CHECKING, check(now = 1_500).health)
        assertFalse(check(fails = 3, now = 5_999).reconnect)
        assertTrue(check(fails = 3, now = 6_000).reconnect)
        // Сначала быстро пробуются все пути к серверу, потом паузы растут
        val pauses = (0..10).map(VpnHealthPolicy::backoffMs)
        assertEquals(List(MasquePreferences.ROUTE_COUNT - 1) { 5_000L }, pauses.take(6))
        assertEquals(listOf(20_000L, 40_000L, 80_000L, 120_000L, 120_000L), pauses.drop(6))
    }

    @Test
    fun recoveredTunnelResetsAttempts() {
        check(fails = 3)
        policy.onReconnect(0)
        assertEquals(VpnHealth.OK, check(ok = 1, now = 5_000).health)
        assertEquals(0, policy.failedReconnects)
        assertTrue(check(ok = 1, fails = 3, now = 6_000).reconnect)
    }

    @Test
    fun noReconnectsWithoutNetworkOrInDeepSleep() {
        check(ok = 1)
        assertEquals(VpnHealthPolicy.Decision(VpnHealth.NO_NETWORK), check(ok = 1, fails = 9, network = false))
        assertEquals(VpnHealthPolicy.Decision(VpnHealth.BROKEN), check(ok = 1, fails = 9, idle = true))
    }

    @Test
    fun engineWithoutProbeKeepsOldBehaviour() {
        assertEquals(VpnHealth.OK, check(supported = false).health)
    }

    @Test
    fun routeCountMatchesTheEngine() {
        val engine = listOf("../masquevpn/src/lib.rs", "masquevpn/src/lib.rs").map(::File).first { it.exists() }.readText()
        val count = Regex("""pub const ROUTES: \[.*; (\d+)]""").find(engine)!!.groupValues[1].toInt()
        assertEquals(count, MasquePreferences.ROUTE_COUNT)
    }
}
