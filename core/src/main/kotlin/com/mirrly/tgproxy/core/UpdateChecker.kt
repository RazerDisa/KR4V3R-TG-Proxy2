package com.mirrly.tgproxy.core

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.TimeUnit

enum class ApkType(
    val id: String,
    val title: String,
    val shortName: String,
    val abiName: String,
    val description: String,
    val targetDevices: String
) {
    ARM64(
        id = "arm64-v8a",
        title = "ARM64",
        shortName = "arm64-v8a",
        abiName = "arm64-v8a",
        description = "Оптимизирована для 64-битных процессоров ARM. Обладает меньшим размером файла и максимальной энергоэффективностью.",
        targetDevices = "Большинство современных смартфонов и планшетов (64-битные ARM)"
    ),
    ARM_V7(
        id = "armeabi-v7a",
        title = "ARMv7",
        shortName = "armeabi-v7a",
        abiName = "armeabi-v7a",
        description = "Сборка для 32-битных процессоров ARM. Подходит для устаревших мобильных устройств.",
        targetDevices = "Старые Android-смартфоны и 32-битные ТВ-приставки"
    ),
    X86_64(
        id = "x86_64",
        title = "x86_64",
        shortName = "x86_64",
        abiName = "x86_64",
        description = "Для 64-битных эмуляторов Android на ПК и устройств с процессорами Intel/AMD.",
        targetDevices = "Эмуляторы (LDPlayer, BlueStacks, Nox, Android Studio) и ПК"
    ),
    X86(
        id = "x86",
        title = "x86",
        shortName = "x86",
        abiName = "x86",
        description = "Для 32-битных эмуляторов Android x86 и старых устройств с чипами Intel Atom.",
        targetDevices = "32-битные эмуляторы Android на ПК"
    ),
    UNIVERSAL(
        id = "universal",
        title = "Universal",
        shortName = "universal",
        abiName = "universal",
        description = "Содержит нативные библиотеки под все архитектуры (ARM64, ARMv7, x86, x86_64). Гарантированно подходит для любого устройства.",
        targetDevices = "Любые устройства (гарантированная совместимость)"
    );

    companion object {
        fun fromAssetName(name: String): ApkType {
            val lower = name.lowercase()
            return when {
                lower.contains("arm64") || lower.contains("arm64-v8a") -> ARM64
                lower.contains("armeabi-v7a") || lower.contains("armv7") -> ARM_V7
                lower.contains("x86_64") || lower.contains("x86-64") || lower.contains("amd64") -> X86_64
                lower.contains("x86") -> X86
                lower.contains("universal") -> UNIVERSAL
                else -> UNIVERSAL
            }
        }

        fun fromAbis(supportedAbis: List<String>): ApkType {
            for (abi in supportedAbis) {
                val lower = abi.lowercase().trim()
                when {
                    lower.contains("arm64") -> return ARM64
                    lower.contains("armeabi-v7a") || lower.contains("armv7") -> return ARM_V7
                    lower.contains("x86_64") || lower.contains("amd64") -> return X86_64
                    lower.contains("x86") -> return X86
                }
            }
            return UNIVERSAL
        }
    }
}

data class ReleaseApkAsset(
    val name: String,
    val downloadUrl: String,
    val sizeBytes: Long,
    val apkType: ApkType,
    val sha256: String? = null,
    val isRecommended: Boolean = false,
    val hasOfficialDigest: Boolean = false
)

data class ParsedAssetVersion(
    val versionName: String,
    val versionCode: Int?
)

data class ReleaseInfo(
    val tagName: String,
    val versionName: String,
    val htmlUrl: String,
    val releaseNotes: String,
    val isUpdateAvailable: Boolean,
    val downloadUrl: String? = null,
    val etag: String? = null,
    val isNotModified: Boolean = false,
    val expectedSha256: String? = null,
    val expectedSha256List: List<String> = emptyList(),
    val changelogPreview: String = "",
    val isIgnored: Boolean = false,
    val apkAssets: List<ReleaseApkAsset> = emptyList(),
    val versionCode: Int? = null
)

object UpdateChecker {
    private const val TAG = "UpdateChecker"
    /** Репозиторий, из релизов которого приложение берёт обновления. */
    private const val REPO = "RazerDisa/KR4V3R-TG-Proxy2"
    const val RELEASES_PAGE_URL = "https://github.com/$REPO/releases"
    private const val GITHUB_API_RELEASES_URL = "https://api.github.com/repos/$REPO/releases/latest"
    private val HEX64_REGEX = Regex("""^[a-fA-F0-9]{64}$""")
    private val ASSET_VERSION_CODE_REGEX = Regex("""(?i)(?:^|[^0-9a-z])(\d+(?:\.\d+)+)(?:\+|%2B)(\d+)(?:[^0-9]|$)""")
    private val PREFIXED_VERSION_REGEX = Regex("""(?i)(?:^|[\s\-_/\[])v(\d+(?:\.\d+)+)(?=$|[\s\-_+/\]])""")
    private val STANDALONE_VERSION_REGEX = Regex("""(?:^|[\s\-_/\[])(\d+(?:\.\d+)+)(?=$|[\s\-_+/\]])""")
    private val FALLBACK_VERSION_REGEX = Regex("""\d+(?:\.\d+)+""")

    private val client by lazy {
        OkHttpClient.Builder()
            .dns(okhttp3.Dns.SYSTEM)
            .connectTimeout(15, TimeUnit.SECONDS)
            .readTimeout(15, TimeUnit.SECONDS)
            .retryOnConnectionFailure(true)
            .build()
    }

    suspend fun checkForUpdates(
        currentVersion: String,
        currentVersionCode: Int? = null,
        cachedEtag: String? = null
    ): Result<ReleaseInfo> {
        return checkForUpdatesFromUrl(
            currentVersion = currentVersion,
            currentVersionCode = currentVersionCode,
            cachedEtag = cachedEtag,
            endpointUrl = GITHUB_API_RELEASES_URL
        )
    }

    internal suspend fun checkForUpdatesFromUrl(
        currentVersion: String,
        currentVersionCode: Int? = null,
        cachedEtag: String? = null,
        endpointUrl: String
    ): Result<ReleaseInfo> {
        return withContext(Dispatchers.IO) {
            try {
                val requestBuilder = Request.Builder()
                    .url(endpointUrl)
                    .header("User-Agent", "KR4V3R-AndroidApp/$currentVersion")
                    .header("Accept", "application/vnd.github.v3+json")

                val etag = cachedEtag
                if (!etag.isNullOrBlank()) {
                    requestBuilder.header("If-None-Match", etag)
                } else {
                    requestBuilder.header("Cache-Control", "no-cache")
                    requestBuilder.header("Pragma", "no-cache")
                }

                val request = requestBuilder.build()
                val response = client.newCall(request).execute()

                response.use { resp ->
                    when (resp.code) {
                        304 -> {
                            AppLogger.i(TAG, "Release info not modified (HTTP 304). Already on latest state.")
                            Result.success(
                                ReleaseInfo(
                                    tagName = "",
                                    versionName = currentVersion,
                                    htmlUrl = RELEASES_PAGE_URL,
                                    releaseNotes = "",
                                    isUpdateAvailable = false,
                                    downloadUrl = null,
                                    etag = cachedEtag,
                                    isNotModified = true,
                                    versionCode = currentVersionCode
                                )
                            )
                        }
                        403 -> {
                            AppLogger.w(TAG, "GitHub API rate limit exceeded (HTTP 403). Try again later.")
                            Result.failure(Exception("GitHub API limit exceeded (HTTP 403)"))
                        }
                        200 -> {
                            val bodyString = resp.body?.string() ?: ""
                            val responseEtag = resp.header("ETag") ?: resp.header("etag")

                            val json = JSONObject(bodyString)
                            val tagName = json.optString("tag_name", "")
                            val htmlUrl = json.optString("html_url", RELEASES_PAGE_URL)
                            val bodyText = json.optString("body", "")
                            val isDraft = json.optBoolean("draft", false)
                            val isPrerelease = json.optBoolean("prerelease", false)

                            val rawAssets = mutableListOf<ReleaseApkAsset>()
                            var universalApkUrl: String? = null
                            var arm64ApkUrl: String? = null
                            var releaseApkUrl: String? = null
                            var fallbackApkUrl: String? = null

                            if (json.has("assets")) {
                                val assetsArray = json.optJSONArray("assets")
                                if (assetsArray != null) {
                                    for (i in 0 until assetsArray.length()) {
                                        val asset = assetsArray.optJSONObject(i) ?: continue
                                        val assetName = asset.optString("name", "")
                                        val assetUrl = asset.optString("browser_download_url", "")
                                        val assetSize = asset.optLong("size", 0L)

                                        if (assetName.endsWith(".apk", ignoreCase = true) &&
                                            !assetName.contains("debug", ignoreCase = true) &&
                                            assetUrl.isNotBlank()
                                        ) {
                                            val type = ApkType.fromAssetName(assetName)
                                            val officialDigest = extractOfficialSha256Digest(asset.optString("digest", ""))
                                            val displaySha = officialDigest ?: extractSha256ForAsset(bodyText, assetName)

                                            val apkAsset = ReleaseApkAsset(
                                                name = assetName,
                                                downloadUrl = assetUrl,
                                                sizeBytes = assetSize,
                                                apkType = type,
                                                sha256 = displaySha,
                                                hasOfficialDigest = officialDigest != null
                                            )
                                            rawAssets.add(apkAsset)

                                            if (assetName.contains("universal", ignoreCase = true)) {
                                                universalApkUrl = assetUrl
                                            } else if (assetName.contains("arm64", ignoreCase = true)) {
                                                arm64ApkUrl = assetUrl
                                            } else if (assetName.contains("release", ignoreCase = true) && releaseApkUrl == null) {
                                                releaseApkUrl = assetUrl
                                            } else if (fallbackApkUrl == null) {
                                                fallbackApkUrl = assetUrl
                                            }
                                        }
                                    }
                                }
                            }

                            // Sort assets logically: ARM64 -> Universal -> ARMv7 -> x86_64 -> x86
                            val sortedAssets = rawAssets.sortedBy { asset ->
                                when (asset.apkType) {
                                    ApkType.ARM64 -> 0
                                    ApkType.UNIVERSAL -> 1
                                    ApkType.ARM_V7 -> 2
                                    ApkType.X86_64 -> 3
                                    ApkType.X86 -> 4
                                }
                            }

                            val downloadUrl: String? = universalApkUrl
                                ?: arm64ApkUrl
                                ?: releaseApkUrl
                                ?: fallbackApkUrl
                                ?: sortedAssets.firstOrNull()?.downloadUrl

                            val expectedSha256List = sortedAssets.mapNotNull { it.sha256 }.distinct()
                            val expectedSha256 = sortedAssets.firstOrNull { it.apkType == ApkType.UNIVERSAL }?.sha256
                                ?: sortedAssets.firstOrNull()?.sha256
                                ?: expectedSha256List.firstOrNull()

                            val parsedAssetVer = parseAssetVersion(sortedAssets.map { it.name })
                            val latestVerClean = parsedAssetVer?.versionName?.takeIf { it.isNotBlank() }
                                ?: cleanVersionString(tagName)
                            val latestVerCode = parsedAssetVer?.versionCode
                            val currentVerClean = cleanVersionString(currentVersion)
                            // APK появляется в релизе только после сборки: до этого обновлять нечем
                            val isUpdateAvailable = !isDraft && !isPrerelease && sortedAssets.isNotEmpty() && isReleaseNewer(
                                latestVersion = latestVerClean,
                                latestVersionCode = latestVerCode,
                                currentVersion = currentVerClean,
                                currentVersionCode = currentVersionCode
                            )
                            val matchesCurrentVersion = !isDraft && !isPrerelease && (
                                (latestVerCode != null && currentVersionCode != null && latestVerCode == currentVersionCode) ||
                                    (latestVerCode == null && latestVerClean.isNotBlank() && latestVerClean == currentVerClean)
                                )
                            val exposeAssets = isUpdateAvailable || matchesCurrentVersion
                            val preview = extractChangelogPreview(bodyText, latestVerClean)

                            AppLogger.i(
                                TAG,
                                "Check completed. Tag: $tagName, Latest: v$latestVerClean (code=${latestVerCode ?: "?"}), Current: v$currentVerClean (code=${currentVersionCode ?: "?"}), Update available: $isUpdateAvailable, Assets: ${sortedAssets.size}, Official digests: ${sortedAssets.count { it.hasOfficialDigest }}"
                            )

                            Result.success(
                                ReleaseInfo(
                                    tagName = if (isUpdateAvailable) tagName else "v$currentVerClean",
                                    versionName = if (isUpdateAvailable) latestVerClean else currentVerClean,
                                    htmlUrl = htmlUrl,
                                    releaseNotes = if (isUpdateAvailable) bodyText else "",
                                    isUpdateAvailable = isUpdateAvailable,
                                    downloadUrl = if (exposeAssets) downloadUrl else null,
                                    etag = responseEtag,
                                    isNotModified = false,
                                    expectedSha256 = if (exposeAssets) expectedSha256 else null,
                                    expectedSha256List = if (exposeAssets) expectedSha256List else emptyList(),
                                    changelogPreview = if (isUpdateAvailable) preview else "",
                                    apkAssets = if (exposeAssets) sortedAssets else emptyList(),
                                    versionCode = if (isUpdateAvailable) latestVerCode else currentVersionCode
                                )
                            )
                        }
                        else -> {
                            AppLogger.w(TAG, "GitHub API returned HTTP status ${resp.code}")
                            Result.failure(Exception("HTTP Error ${resp.code}"))
                        }
                    }
                }
            } catch (e: Exception) {
                AppLogger.w(TAG, "Network error during update check: ${e.message ?: e.javaClass.simpleName}")
                Result.failure(e)
            }
        }
    }

    fun extractOfficialSha256Digest(rawDigest: String?): String? {
        if (rawDigest.isNullOrBlank()) return null
        val trimmed = rawDigest.trim()
        if (!trimmed.startsWith("sha256:", ignoreCase = true)) return null
        val hex = trimmed.substringAfter(":").trim()
        return if (HEX64_REGEX.matches(hex)) hex.uppercase() else null
    }

    fun parseAssetVersion(assetNames: List<String>): ParsedAssetVersion? {
        var best: ParsedAssetVersion? = null
        for (name in assetNames) {
            val match = ASSET_VERSION_CODE_REGEX.find(name) ?: continue
            val verName = match.groupValues[1]
            val verCode = match.groupValues[2].toIntOrNull()?.takeIf { it > 0 } ?: continue
            if (best == null || (best.versionCode ?: 0) < verCode) {
                best = ParsedAssetVersion(versionName = verName, versionCode = verCode)
            }
        }
        return best
    }

    fun isReleaseNewer(
        latestVersion: String,
        latestVersionCode: Int?,
        currentVersion: String,
        currentVersionCode: Int?
    ): Boolean {
        if (latestVersionCode != null && latestVersionCode > 0 &&
            currentVersionCode != null && currentVersionCode > 0
        ) {
            return latestVersionCode > currentVersionCode
        }
        return isVersionNewer(latestVersion, currentVersion)
    }

    fun extractSha256ForAsset(bodyText: String, assetName: String): String? {
        if (bodyText.isBlank() || assetName.isBlank()) return null
        val escapedName = Regex.escape(assetName)
        // 1. Match exact file name with SHA-256 (e.g. `* **app-arm64-v8a-release.apk SHA-256**: `A75EBE...``)
        val lineRegex = Regex("""(?i)(?:^|[\r\n])[^\r\n]*?$escapedName[^\r\n]*?`?([a-fA-F0-9]{64})`?""")
        val match = lineRegex.find(bodyText)
        if (match != null) {
            return match.groupValues[1].uppercase()
        }

        // 2. Match by APK type identifier with strict delimiters so x86 never matches x86_64
        val apkType = ApkType.fromAssetName(assetName)
        val typeTokenRegex = when (apkType) {
            ApkType.ARM64 -> """(?<![a-z0-9])arm64(?:-v8a)?(?![_a-z0-9-])"""
            ApkType.ARM_V7 -> """(?<![a-z0-9])(?:armeabi-v7a|armv7)(?![_a-z0-9-])"""
            ApkType.X86_64 -> """(?<![a-z0-9])(?:x86_64|x86-64|amd64)(?![_a-z0-9-])"""
            ApkType.X86 -> """(?<![a-z0-9])x86(?![_a-z0-9-])"""
            ApkType.UNIVERSAL -> """(?<![a-z0-9])universal(?![_a-z0-9-])"""
        }
        val abiRegex = Regex("""(?i)(?:^|[\r\n])[^\r\n]*?$typeTokenRegex[^\r\n]*?`?([a-fA-F0-9]{64})`?""")
        val abiMatch = abiRegex.find(bodyText)
        if (abiMatch != null) {
            return abiMatch.groupValues[1].uppercase()
        }
        return null
    }

    fun extractChangelogPreview(bodyText: String, versionName: String): String {
        if (bodyText.isBlank()) return "Доступна новая версия v$versionName. Нажмите для обновления."
        val lines = bodyText.lines()
            .map { it.trim() }
            .filter { line ->
                line.isNotBlank() &&
                        !line.startsWith("#") &&
                        !line.startsWith("---") &&
                        !line.contains("keytool", ignoreCase = true) &&
                        !line.contains("apksigner", ignoreCase = true) &&
                        !line.contains("SHA256", ignoreCase = true)
            }

        val summary = lines.take(2).joinToString(" ").take(160).trim()
        return if (summary.isNotBlank()) {
            summary
        } else {
            "Доступна новая версия v$versionName. Нажмите для просмотра изменений и установки."
        }
    }

    fun cleanVersionString(ver: String): String {
        var v = ver.trim()
        PREFIXED_VERSION_REGEX.find(v)?.let { return it.groupValues[1] }
        STANDALONE_VERSION_REGEX.find(v)?.let { return it.groupValues[1] }
        FALLBACK_VERSION_REGEX.find(v)?.let { return it.value }
        if (v.startsWith("v", ignoreCase = true)) {
            v = v.substring(1).trim()
        }
        val dashIdx = v.indexOf('-')
        if (dashIdx != -1) {
            v = v.substring(0, dashIdx)
        }
        return v
    }

    fun isVersionNewer(latest: String, current: String): Boolean {
        val cleanLatest = cleanVersionString(latest)
        val cleanCurrent = cleanVersionString(current)
        if (cleanLatest.isBlank() || cleanCurrent.isBlank()) return false
        if (cleanLatest == cleanCurrent) return false

        val latestParts = cleanLatest.split(".").mapNotNull { it.toIntOrNull() }
        val currentParts = cleanCurrent.split(".").mapNotNull { it.toIntOrNull() }
        if (latestParts.isEmpty() || currentParts.isEmpty()) return false

        val maxParts = maxOf(latestParts.size, currentParts.size)
        for (i in 0 until maxParts) {
            val l = latestParts.getOrElse(i) { 0 }
            val c = currentParts.getOrElse(i) { 0 }
            if (l > c) return true
            if (l < c) return false
        }
        return false
    }
}
