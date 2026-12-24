/*
 * Mirrly TG Proxy - Native MTProto & Cloudflare WebSocket Proxy for Android
 * Copyright (C) 2026 R1Xern (Mirrly Dev)
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 */

package com.mirrly.tgproxy.ui.icon

import androidx.annotation.StringRes
import com.mirrly.tgproxy.R

/**
 * Описание пресета кинетической центральной кнопки.
 */
data class CentralButtonPreset(
    val id: String,
    @StringRes val titleRes: Int,
    val isCustom: Boolean = false
)

object CentralButtonPresets {

    val MTPROTO_PRESETS = listOf(
        CentralButtonPreset("default", R.string.settings_customization_buttons_preset_default),
        CentralButtonPreset("warp_glider", R.string.settings_customization_buttons_preset_warp_glider),
        CentralButtonPreset("warp_cloud", R.string.settings_customization_buttons_preset_warp_cloud),
        CentralButtonPreset("cyber_aegis", R.string.settings_customization_buttons_preset_cyber_aegis),
        CentralButtonPreset("custom", R.string.settings_customization_buttons_preset_custom, isCustom = true)
    )

    val SOCKS5_PRESETS = listOf(
        CentralButtonPreset("default", R.string.settings_customization_buttons_preset_default),
        CentralButtonPreset("warp_glider", R.string.settings_customization_buttons_preset_warp_glider),
        CentralButtonPreset("warp_cloud", R.string.settings_customization_buttons_preset_warp_cloud),
        CentralButtonPreset("cyber_aegis", R.string.settings_customization_buttons_preset_cyber_aegis),
        CentralButtonPreset("custom", R.string.settings_customization_buttons_preset_custom, isCustom = true)
    )

    val VPN_PRESETS = listOf(
        CentralButtonPreset("default", R.string.settings_customization_buttons_preset_default),
        CentralButtonPreset("warp_cloud", R.string.settings_customization_buttons_preset_warp_cloud),
        CentralButtonPreset("cyber_aegis", R.string.settings_customization_buttons_preset_cyber_aegis),
        CentralButtonPreset("custom", R.string.settings_customization_buttons_preset_custom, isCustom = true)
    )

    fun getPresetsForProtocol(protocol: String): List<CentralButtonPreset> {
        return when (protocol.lowercase()) {
            "mtproto" -> MTPROTO_PRESETS
            "socks5" -> SOCKS5_PRESETS
            "vpn" -> VPN_PRESETS
            else -> MTPROTO_PRESETS
        }
    }

    /**
     * Формирует системный промпт для нейросети под выбранный протокол с регламентом интервью MirrlyUI.
     */
    fun buildAiPromptForProtocol(protocol: String): String {
        val protoUpper = protocol.uppercase()
        val themeHint = when (protocol.lowercase()) {
            "mtproto" -> "MTProto Telegram Proxy (кибер-оригами, сверхзвуковой самолёт, квантовый луч шифрования, неоновый бирюзовый акцент #00F5D4)"
            "socks5" -> "SOCKS5 TCP/UDP Relay (стелс-перехватчик, сокетный узел, матрица маршрутизации, неоновый фиолетовый акцент #B388FF)"
            "vpn" -> "Cloudflare WARP / WireGuard VPN (кибер-облако, туннельный портал, защитный щит, янтарно-золотой акцент #FFA000)"
            else -> "Сетевой кибер-прокси"
        }

        return """
Я хочу создать новую векторную иконку центральной кнопки для KR4V3R в режиме $protoUpper ($themeHint).

Пожалуйста, следуй регламенту создания иконок:
1. Сначала спроси у меня, какой стиль использовать — эталонный референс разработчиков KR4V3R или полностью кастомный стиль по моему текстовому описанию.
2. Предупреди, что задашь мне уточняющие вопросы (3 вопроса для референса разработчиков либо 6 вопросов для кастомного стиля), чтобы мы согласовали детали перед созданием SVG.
3. Только после того, как я отвечу на все вопросы, сгенерируй чистый контурный вектор по стандартам MirrlyUI (вьюпорт 100 100, стиль Stroke 1.5-2.0dp, замкнутые сплайны Z, без заливки) и вызови инструмент apply_svg_button_icon(protocol="$protocol", svg_path_data="...", icon_name="...").
""".trimIndent()
    }

    const val MIRRLY_LOGO_VECTOR = "M 320 40 A 280 280 0 1 1 319.9 40 Z M 320 200 L 320 320 M 245 235 A 115 115 0 1 0 395 235"
    const val WARP_GLIDER_VECTOR = "M 50 14 L 62 38 L 92 68 L 74 65 L 60 76 L 50 70 L 40 76 L 26 65 L 8 68 L 38 38 Z M 50 32 L 58 48 L 50 60 L 42 48 Z M 50 14 V 70"
    const val WARP_CLOUD_VECTOR = "M 28 66 A 16 16 0 0 1 34 38 A 22 22 0 0 1 70 34 A 18 18 0 0 1 82 52 A 14 14 0 0 1 78 66 Z M 42 66 L 58 66"
    const val CYBER_AEGIS_VECTOR = "M 50 8 L 78 18 L 88 38 L 82 65 L 60 86 L 50 94 L 40 86 L 18 65 L 12 38 L 22 18 Z M 50 24 L 70 32 L 76 46 L 68 68 L 50 80 L 32 68 L 24 46 L 30 32 Z M 50 38 L 60 50 L 50 62 L 40 50 Z M 50 8 V 24 M 50 80 V 94 M 12 38 L 24 46 M 88 38 L 76 46"

    /**
     * Возвращает эталонные векторные сплайны для инструмента Gemini get_reference_icon_code.
     */
    fun getReferenceVectorCode(protocol: String): String {
        return when (protocol.lowercase()) {
            "mtproto" -> """
// Эталонный вектор по умолчанию: KR4V3R (Маскот-котик Mirrly и самолётик Telegram)
// Сетка 0 0 100 100, стиль Stroke 1.5-2.0dp:
$MIRRLY_LOGO_VECTOR

// Прежний эталон главного экрана: Сверхзвуковой кибер-глайдер Mirrly:
$WARP_GLIDER_VECTOR

// Фасеточный защитный щит: Кибер-эгида Mirrly:
$CYBER_AEGIS_VECTOR
""".trimIndent()
            "socks5" -> """
// Эталонный вектор по умолчанию: Mirrly SOCKS5 (Маскот-котик Mirrly и самолётик Telegram)
// Сетка 0 0 100 100, стиль Stroke 1.5-2.0dp:
$MIRRLY_LOGO_VECTOR

// Прежний эталон главного экрана: Сверхзвуковой кибер-глайдер Mirrly:
$WARP_GLIDER_VECTOR

// Фасеточный защитный щит: Кибер-эгида Mirrly:
$CYBER_AEGIS_VECTOR
""".trimIndent()
            "vpn" -> """
// Эталонный вектор: VPN WARP Cloud (Вьюпорт 0 0 100 100)
// Контур 1:1 облака Cloudflare с орбитальным энергетическим разрывом:
$WARP_CLOUD_VECTOR

// Фасеточный защитный щит: Кибер-эгида Mirrly:
$CYBER_AEGIS_VECTOR
""".trimIndent()
            else -> MIRRLY_LOGO_VECTOR
        }
    }

    /**
     * Возвращает векторную геометрию для превью встроенных пресетов.
     */
    fun getPresetVectorCode(presetId: String): String? {
        return when (presetId) {
            "default" -> MIRRLY_LOGO_VECTOR
            "warp_glider" -> WARP_GLIDER_VECTOR
            "warp_cloud" -> WARP_CLOUD_VECTOR
            "cyber_aegis" -> CYBER_AEGIS_VECTOR
            else -> null
        }
    }
}
