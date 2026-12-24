/*
 * KR4V3R - third-party fork based on Mirrly TG Proxy source code.
 * Original project: R1Xern (Mirrly Dev), https://github.com/MirrlyDev/Mirrly-TG-Proxy
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 */

package com.mirrly.tgproxy

/**
 * Все настройки бренда в одном месте.
 * Пустая строка "" = соответствующая кнопка в приложении не показывается.
 */
object Brand {
    const val NAME = "KR4V3R"

    const val TELEGRAM_URL = ""
    const val WEBSITE_URL = ""
    const val SUPPORT_URL = ""

    /** Схема ссылок возврата в приложение; должна совпадать с AndroidManifest.xml. */
    const val DEEP_LINK_SCHEME = "kr4v3r"

    /** Оригинал: обязательное указание автора (TERMS_OF_USE.md, раздел 5). */
    const val UPSTREAM_REPO_URL = "https://github.com/MirrlyDev/Mirrly-TG-Proxy"

    /** Проверка обновлений оригинала отключена: его APK подписан другим ключом и не встанет поверх. */
    const val UPDATES_ENABLED = false
}
