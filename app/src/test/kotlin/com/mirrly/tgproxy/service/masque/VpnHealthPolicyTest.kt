package com.mirrly.tgproxy.service.masque

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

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
        assertFalse(check(fails = 3, now = 20_999).reconnect)
        assertTrue(check(fails = 3, now = 21_000).reconnect)
        policy.onReconnect(21_000)
        assertFalse(check(fails = 3, now = 60_999).reconnect)
        assertTrue(check(fails = 3, now = 61_000).reconnect)
        assertEquals(listOf(20_000L, 40_000L, 80_000L, 120_000L, 120_000L), (0..4).map(VpnHealthPolicy::backoffMs))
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
}
