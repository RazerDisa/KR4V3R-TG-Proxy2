package com.mirrly.tgproxy.service.masque

/** Результат сквозной проверки туннеля: доходят ли данные до интернета и обратно. */
enum class VpnHealth {
    /** Движок сам ещё устанавливает связь с сервером. */
    CONNECTING,

    /** Связь с сервером есть, ответа из интернета пока не было. */
    CHECKING,

    /** Ответ из интернета через туннель получен. */
    OK,

    /** На телефоне нет ни Wi-Fi, ни мобильной сети. */
    NO_NETWORK,

    /** Туннель «подключён», но данные через него не идут. */
    BROKEN
}

/**
 * Решает по счётчикам движка, работает ли VPN на самом деле и пора ли его переподключить.
 * Не зависит от Android, чтобы правила можно было проверить тестами.
 */
class VpnHealthPolicy {

    data class Sample(
        val engineConnected: Boolean,
        val probeSupported: Boolean,
        val probeOkCount: Long,
        val probeFailStreak: Int,
        val hasNetwork: Boolean,
        /** Глубокий сон Android: сеть у приложений отключена самой системой. */
        val deviceIdle: Boolean,
        val nowMs: Long
    )

    data class Decision(val health: VpnHealth, val reconnect: Boolean = false)

    private var lastOkCount = 0L
    private var verified = false
    private var nextReconnectAtMs = 0L

    /** Сколько переподключений подряд не вернули связь. */
    var failedReconnects = 0
        private set

    fun evaluate(s: Sample): Decision {
        if (!s.engineConnected) {
            return Decision(if (s.hasNetwork) VpnHealth.CONNECTING else VpnHealth.NO_NETWORK)
        }
        if (!s.probeSupported) return Decision(VpnHealth.OK)
        if (s.probeOkCount > lastOkCount) {
            lastOkCount = s.probeOkCount
            verified = true
            failedReconnects = 0
            nextReconnectAtMs = 0L
        }
        if (!s.hasNetwork) return Decision(VpnHealth.NO_NETWORK)
        if (s.probeFailStreak >= FAILURES_TO_BREAK) {
            verified = false
            return Decision(
                health = VpnHealth.BROKEN,
                reconnect = !s.deviceIdle && s.nowMs >= nextReconnectAtMs
            )
        }
        return Decision(if (verified) VpnHealth.OK else VpnHealth.CHECKING)
    }

    /** Вызывается перед переподключением: у новой сессии счётчики движка начинаются с нуля. */
    fun onReconnect(nowMs: Long) {
        nextReconnectAtMs = nowMs + backoffMs(failedReconnects)
        failedReconnects++
        lastOkCount = 0L
        verified = false
    }

    companion object {
        const val FAILURES_TO_BREAK = 3

        /** Пока не испробованы все пути к серверу, ждать незачем; дальше паузы растут. */
        fun backoffMs(failedReconnects: Int): Long {
            val afterCycle = failedReconnects - (MasquePreferences.ROUTE_COUNT - 1)
            return if (afterCycle < 0) 5_000L else (20_000L shl afterCycle.coerceAtMost(3)).coerceAtMost(120_000L)
        }
    }
}
