package com.mirrly.tgproxy.service

import android.content.Context
import android.content.SharedPreferences
import android.content.pm.PackageManager
import android.os.Build
import androidx.work.WorkManager
import com.mirrly.tgproxy.BuildConfig
import com.mirrly.tgproxy.MirrlyApplication
import com.mirrly.tgproxy.core.ApkType
import com.mirrly.tgproxy.core.ReleaseApkAsset
import com.mirrly.tgproxy.core.ReleaseInfo
import com.mirrly.tgproxy.core.UpdateChecker
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

object UpdateManager {

    private const val PREFS_NAME = "mirrly_update_prefs"
    private const val KEY_LAST_INSTALLED_VERSION = "last_installed_app_version"
    private const val KEY_LAST_INSTALLED_VERSION_CODE = "last_installed_app_version_code"
    private const val KEY_LAST_NOTIFIED_VERSION = "last_notified_version"
    private const val KEY_LAST_NOTIFIED_VERSION_CODE = "last_notified_version_code"
    private const val KEY_LAST_NOTIFIED_TIME = "last_notified_time_ms"
    private const val KEY_CACHED_ETAG = "cached_etag"
    private const val KEY_CACHED_VERSION = "cached_version"
    private const val KEY_CACHED_VERSION_CODE = "cached_version_code"
    private const val KEY_CACHED_HTML_URL = "cached_html_url"
    private const val KEY_CACHED_RELEASE_NOTES = "cached_release_notes"
    private const val KEY_CACHED_DOWNLOAD_URL = "cached_download_url"
    private const val KEY_CACHED_EXPECTED_SHA256 = "cached_expected_sha256"
    private const val KEY_CACHED_EXPECTED_SHA256_LIST = "cached_expected_sha256_list"
    private const val KEY_CACHED_CHANGELOG_PREVIEW = "cached_changelog_preview"
    private const val KEY_CACHED_APK_ASSETS = "cached_apk_assets"
    private const val KEY_LAST_CHECK_TIMESTAMP = "last_update_check_timestamp"
    private const val WORK_NAME = "mirrly_periodic_update_checker"
    private const val RELEASES_PAGE_URL = "https://github.com/MirrlyDev/Mirrly-TG-Proxy/releases"

    // Automatic update check cooldown: 24 hours (eliminates redundant cold-start network calls)
    private const val AUTO_CHECK_COOLDOWN_MS = 24 * 60 * 60 * 1000L

    // Re-notify reminder interval: 4 hours (14,400,000 ms)
    private const val NOTIFICATION_REMINDER_INTERVAL_MS = 4 * 60 * 60 * 1000L

    private val checkMutex = Mutex()
    private val _updateState = MutableStateFlow<ReleaseInfo?>(null)
    val updateState: StateFlow<ReleaseInfo?> = _updateState.asStateFlow()

    private fun clearUpdateCache(prefs: SharedPreferences) {
        prefs.edit()
            .remove(KEY_CACHED_ETAG)
            .remove(KEY_CACHED_VERSION)
            .remove(KEY_CACHED_VERSION_CODE)
            .remove(KEY_CACHED_HTML_URL)
            .remove(KEY_CACHED_RELEASE_NOTES)
            .remove(KEY_CACHED_DOWNLOAD_URL)
            .remove(KEY_CACHED_EXPECTED_SHA256)
            .remove(KEY_CACHED_EXPECTED_SHA256_LIST)
            .remove(KEY_CACHED_CHANGELOG_PREVIEW)
            .remove(KEY_CACHED_APK_ASSETS)
            .remove(KEY_LAST_NOTIFIED_VERSION)
            .remove(KEY_LAST_NOTIFIED_VERSION_CODE)
            .remove(KEY_LAST_NOTIFIED_TIME)
            .apply()
    }

    private fun syncInstalledVersionState(
        context: Context,
        prefs: SharedPreferences,
        currentAppVersion: String,
        currentVersionCode: Int
    ): Boolean {
        val lastAppVersion = prefs.getString(KEY_LAST_INSTALLED_VERSION, null)
        val lastAppVersionCode = prefs.getInt(KEY_LAST_INSTALLED_VERSION_CODE, -1)
        val lastNotifiedVersion = prefs.getString(KEY_LAST_NOTIFIED_VERSION, null)
        val lastNotifiedCode = prefs.getInt(KEY_LAST_NOTIFIED_VERSION_CODE, -1).takeIf { it > 0 }
        val cachedVersion = prefs.getString(KEY_CACHED_VERSION, null)
        val cachedVersionCode = prefs.getInt(KEY_CACHED_VERSION_CODE, -1).takeIf { it > 0 }

        val cleanCurrent = UpdateChecker.cleanVersionString(currentAppVersion)
        val cleanLast = UpdateChecker.cleanVersionString(lastAppVersion ?: "")
        val isAppUpgraded = (lastAppVersionCode > 0 && lastAppVersionCode != currentVersionCode) ||
            cleanLast != cleanCurrent

        val isNotifiedNotNewer = (!lastNotifiedVersion.isNullOrBlank() || lastNotifiedCode != null) &&
            !UpdateChecker.isReleaseNewer(
                latestVersion = lastNotifiedVersion ?: "",
                latestVersionCode = lastNotifiedCode,
                currentVersion = currentAppVersion,
                currentVersionCode = currentVersionCode
            )
        val isCachedNotNewer = (!cachedVersion.isNullOrBlank() || cachedVersionCode != null) &&
            !UpdateChecker.isReleaseNewer(
                latestVersion = cachedVersion ?: "",
                latestVersionCode = cachedVersionCode,
                currentVersion = currentAppVersion,
                currentVersionCode = currentVersionCode
            )

        if (isAppUpgraded || isNotifiedNotNewer || isCachedNotNewer) {
            clearUpdateCache(prefs)
            if (isAppUpgraded) {
                prefs.edit()
                    .putString(KEY_LAST_INSTALLED_VERSION, currentAppVersion)
                    .putInt(KEY_LAST_INSTALLED_VERSION_CODE, currentVersionCode)
                    .remove(KEY_LAST_CHECK_TIMESTAMP)
                    .apply()
                try {
                    MirrlyApplication.instance.prefsManager.clearIgnoredUpdateVersion()
                } catch (_: Exception) {}
            }
            NotificationHelper.cancelUpdateNotification(context)
            _updateState.value = null
        }
        return isAppUpgraded
    }

    private fun cleanupObsoleteApks(
        context: Context,
        currentVersionCode: Int,
        wipeAll: Boolean
    ) {
        val apkDir = File(context.cacheDir, "apks")
        if (!apkDir.exists() || !apkDir.isDirectory) return
        val now = System.currentTimeMillis()
        apkDir.listFiles()?.forEach { file ->
            if (!file.isFile) return@forEach
            val isPartFile = file.name.endsWith(".part", ignoreCase = true)
            val fileVersionCode = if (!isPartFile && file.name.endsWith(".apk", ignoreCase = true)) {
                readArchiveVersionCode(context.packageManager, file)
            } else {
                null
            }
            val shouldDelete = UpdateDownloader.shouldDeleteCachedApkOnInit(
                fileVersionCode = fileVersionCode,
                installedVersionCode = currentVersionCode.toLong(),
                fileAgeMs = (now - file.lastModified()).coerceAtLeast(0L),
                isPartFile = isPartFile,
                wipeAll = wipeAll
            )
            if (shouldDelete) {
                runCatching { file.delete() }
            }
        }
    }

    private fun readArchiveVersionCode(pm: PackageManager, file: File): Long? {
        return try {
            val info = pm.getPackageArchiveInfo(file.absolutePath, 0) ?: return null
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                info.longVersionCode
            } else {
                @Suppress("DEPRECATION")
                info.versionCode.toLong()
            }
        } catch (_: Exception) {
            null
        }
    }

    fun onAppInit(context: Context) {
        try {
            // Cancel any obsolete background WorkManager jobs (0 periodic wakeups)
            try {
                WorkManager.getInstance(context).cancelUniqueWork(WORK_NAME)
            } catch (_: Exception) {}

            val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            val currentAppVersion = BuildConfig.VERSION_NAME
            val currentVersionCode = BuildConfig.VERSION_CODE

            val isAppUpgraded = syncInstalledVersionState(context, prefs, currentAppVersion, currentVersionCode)
            cleanupObsoleteApks(context, currentVersionCode, wipeAll = isAppUpgraded)
            if (isAppUpgraded || !UpdateDownloader.isBusy()) {
                UpdateDownloader.resetStatus()
            }

            // Restore cached release state immediately without network requests
            if (_updateState.value == null) {
                val cached = restoreCachedReleaseInfo(prefs, currentAppVersion, currentVersionCode)
                if (cached != null && cached.isUpdateAvailable) {
                    _updateState.value = cached
                }
            }
        } catch (_: Exception) {}
    }

    private fun restoreCachedReleaseInfo(
        prefs: SharedPreferences,
        currentAppVersion: String,
        currentVersionCode: Int
    ): ReleaseInfo? {
        val rawCachedVersion = prefs.getString(KEY_CACHED_VERSION, null) ?: return null
        val cachedVersionCode = prefs.getInt(KEY_CACHED_VERSION_CODE, -1).takeIf { it > 0 }
        val cleanCachedVersion = UpdateChecker.cleanVersionString(rawCachedVersion)
        val isStillAvailable = UpdateChecker.isReleaseNewer(
            latestVersion = cleanCachedVersion,
            latestVersionCode = cachedVersionCode,
            currentVersion = currentAppVersion,
            currentVersionCode = currentVersionCode
        )
        val isCachedIgnored = try {
            MirrlyApplication.instance.prefsManager.isUpdateVersionIgnored(cleanCachedVersion)
        } catch (_: Exception) { false }

        val cachedHtmlUrl = prefs.getString(KEY_CACHED_HTML_URL, RELEASES_PAGE_URL) ?: RELEASES_PAGE_URL
        val cachedNotes = prefs.getString(KEY_CACHED_RELEASE_NOTES, "") ?: ""
        val cachedDownloadUrl = prefs.getString(KEY_CACHED_DOWNLOAD_URL, null)
        val cachedSha256 = prefs.getString(KEY_CACHED_EXPECTED_SHA256, null)
        val cachedShaListJson = prefs.getString(KEY_CACHED_EXPECTED_SHA256_LIST, null)
        val cachedPreview = prefs.getString(KEY_CACHED_CHANGELOG_PREVIEW, "") ?: ""
        val cachedAssetsJson = prefs.getString(KEY_CACHED_APK_ASSETS, null)
        val cachedEtag = prefs.getString(KEY_CACHED_ETAG, null)

        val restoredShaList = mutableListOf<String>()
        if (!cachedShaListJson.isNullOrBlank()) {
            runCatching {
                val arr = JSONArray(cachedShaListJson)
                for (i in 0 until arr.length()) {
                    val sha = arr.optString(i, "")
                    if (sha.isNotBlank()) {
                        restoredShaList.add(sha)
                    }
                }
            }
        }
        if (restoredShaList.isEmpty() && cachedSha256 != null) {
            restoredShaList.add(cachedSha256)
        }

        val restoredAssets = mutableListOf<ReleaseApkAsset>()
        if (isStillAvailable && !cachedAssetsJson.isNullOrBlank()) {
            runCatching {
                val arr = JSONArray(cachedAssetsJson)
                for (i in 0 until arr.length()) {
                    val obj = arr.getJSONObject(i)
                    val typeName = obj.optString("type", "UNIVERSAL")
                    val apkType = runCatching { ApkType.valueOf(typeName) }.getOrDefault(ApkType.UNIVERSAL)
                    restoredAssets.add(
                        ReleaseApkAsset(
                            name = obj.optString("name", ""),
                            downloadUrl = obj.optString("url", ""),
                            sizeBytes = obj.optLong("size", 0L),
                            apkType = apkType,
                            sha256 = obj.optString("sha256", "").takeIf { it.isNotBlank() },
                            hasOfficialDigest = obj.optBoolean("officialDigest", false)
                        )
                    )
                }
            }
        }

        return ReleaseInfo(
            tagName = if (isStillAvailable) "v$cleanCachedVersion" else "v${UpdateChecker.cleanVersionString(currentAppVersion)}",
            versionName = if (isStillAvailable) cleanCachedVersion else UpdateChecker.cleanVersionString(currentAppVersion),
            htmlUrl = cachedHtmlUrl,
            releaseNotes = if (isStillAvailable) cachedNotes else "",
            isUpdateAvailable = isStillAvailable,
            downloadUrl = if (isStillAvailable) cachedDownloadUrl else null,
            etag = cachedEtag,
            isNotModified = true,
            expectedSha256 = if (isStillAvailable) cachedSha256 else null,
            expectedSha256List = if (isStillAvailable) restoredShaList else emptyList(),
            changelogPreview = if (isStillAvailable) cachedPreview else "",
            isIgnored = isCachedIgnored,
            apkAssets = if (isStillAvailable) restoredAssets else emptyList(),
            versionCode = if (isStillAvailable) cachedVersionCode else currentVersionCode
        )
    }

    fun ignoreVersion(context: Context, version: String) {
        try {
            MirrlyApplication.instance.prefsManager.setIgnoredUpdateVersion(version)
            val current = _updateState.value
            if (current != null) {
                _updateState.value = current.copy(isIgnored = true)
            }
            NotificationHelper.cancelUpdateNotification(context)
        } catch (_: Exception) {}
    }

    fun unignoreVersion(context: Context, version: String) {
        try {
            MirrlyApplication.instance.prefsManager.clearIgnoredUpdateVersion()
            val current = _updateState.value
            if (current != null) {
                _updateState.value = current.copy(isIgnored = false)
            }
        } catch (_: Exception) {}
    }

    suspend fun checkForUpdates(
        context: Context,
        notifyIfFound: Boolean = true,
        forceRefresh: Boolean = false
    ): Result<ReleaseInfo> {
        if (!com.mirrly.tgproxy.Brand.UPDATES_ENABLED) {
            return Result.success(
                ReleaseInfo(
                    tagName = "v${BuildConfig.VERSION_NAME}",
                    versionName = BuildConfig.VERSION_NAME,
                    htmlUrl = "",
                    releaseNotes = "",
                    isUpdateAvailable = false,
                    isNotModified = true,
                    versionCode = BuildConfig.VERSION_CODE
                )
            )
        }
        return checkMutex.withLock {
            val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            val currentAppVersion = BuildConfig.VERSION_NAME
            val currentVersionCode = BuildConfig.VERSION_CODE

            syncInstalledVersionState(context, prefs, currentAppVersion, currentVersionCode)

            // Automatic check rate-limiter: eliminates parasitic network calls on repeated app launches
            if (!forceRefresh) {
                val lastCheckMs = prefs.getLong(KEY_LAST_CHECK_TIMESTAMP, 0L)
                val elapsed = System.currentTimeMillis() - lastCheckMs
                if (elapsed in 0 until AUTO_CHECK_COOLDOWN_MS) {
                    val existing = _updateState.value ?: restoreCachedReleaseInfo(prefs, currentAppVersion, currentVersionCode)
                    if (existing != null) {
                        _updateState.value = existing
                        return@withLock Result.success(existing)
                    } else if (lastCheckMs > 0L) {
                        val upToDate = ReleaseInfo(
                            tagName = "v${UpdateChecker.cleanVersionString(currentAppVersion)}",
                            versionName = UpdateChecker.cleanVersionString(currentAppVersion),
                            htmlUrl = RELEASES_PAGE_URL,
                            releaseNotes = "",
                            isUpdateAvailable = false,
                            isNotModified = true,
                            versionCode = currentVersionCode
                        )
                        return@withLock Result.success(upToDate)
                    }
                }
            }

            var useEtag = !forceRefresh
            var lastFailure: Throwable? = null

            for (attempt in 0..1) {
                val cachedEtag = if (useEtag) prefs.getString(KEY_CACHED_ETAG, null) else null
                val result = UpdateChecker.checkForUpdates(
                    currentVersion = currentAppVersion,
                    currentVersionCode = currentVersionCode,
                    cachedEtag = cachedEtag
                )

                if (result.isFailure) {
                    lastFailure = result.exceptionOrNull()
                    break
                }
                val rawInfo = result.getOrThrow()

                prefs.edit().putLong(KEY_LAST_CHECK_TIMESTAMP, System.currentTimeMillis()).apply()

                if (rawInfo.isNotModified) {
                    val reconstructedInfo = restoreCachedReleaseInfo(prefs, currentAppVersion, currentVersionCode)
                    if (reconstructedInfo != null && reconstructedInfo.isUpdateAvailable) {
                        if (!rawInfo.etag.isNullOrBlank()) {
                            prefs.edit().putString(KEY_CACHED_ETAG, rawInfo.etag).apply()
                        }
                        _updateState.value = reconstructedInfo
                        if (reconstructedInfo.isIgnored) {
                            NotificationHelper.cancelUpdateNotification(context)
                        }
                        return@withLock Result.success(reconstructedInfo)
                    } else {
                        clearUpdateCache(prefs)
                        _updateState.value = null
                        if (useEtag && attempt == 0) {
                            useEtag = false
                            continue
                        }
                        val upToDate = ReleaseInfo(
                            tagName = "v${UpdateChecker.cleanVersionString(currentAppVersion)}",
                            versionName = UpdateChecker.cleanVersionString(currentAppVersion),
                            htmlUrl = rawInfo.htmlUrl.ifBlank { RELEASES_PAGE_URL },
                            releaseNotes = "",
                            isUpdateAvailable = false,
                            isNotModified = true,
                            versionCode = currentVersionCode
                        )
                        _updateState.value = upToDate
                        NotificationHelper.cancelUpdateNotification(context)
                        return@withLock Result.success(upToDate)
                    }
                }

                val cleanVer = UpdateChecker.cleanVersionString(rawInfo.versionName)
                val isIgnored = try {
                    MirrlyApplication.instance.prefsManager.isUpdateVersionIgnored(cleanVer)
                } catch (_: Exception) { false }

                val isActuallyNewer = UpdateChecker.isReleaseNewer(
                    latestVersion = cleanVer,
                    latestVersionCode = rawInfo.versionCode,
                    currentVersion = currentAppVersion,
                    currentVersionCode = currentVersionCode
                )
                val isUpdateAvailable = rawInfo.isUpdateAvailable && isActuallyNewer
                val finalInfo = rawInfo.copy(
                    isUpdateAvailable = isUpdateAvailable,
                    isIgnored = isIgnored
                )

                if (isUpdateAvailable) {
                    val assetsJson = JSONArray().apply {
                        finalInfo.apkAssets.forEach { asset ->
                            put(JSONObject().apply {
                                put("name", asset.name)
                                put("url", asset.downloadUrl)
                                put("size", asset.sizeBytes)
                                put("type", asset.apkType.name)
                                put("sha256", asset.sha256 ?: "")
                                put("officialDigest", asset.hasOfficialDigest)
                            })
                        }
                    }.toString()

                    val shaListJson = JSONArray().apply {
                        finalInfo.expectedSha256List.forEach { put(it) }
                    }.toString()

                    val editor = prefs.edit()
                        .putString(KEY_CACHED_VERSION, finalInfo.versionName)
                        .putString(KEY_CACHED_HTML_URL, finalInfo.htmlUrl)
                        .putString(KEY_CACHED_RELEASE_NOTES, finalInfo.releaseNotes)
                        .putString(KEY_CACHED_DOWNLOAD_URL, finalInfo.downloadUrl)
                        .putString(KEY_CACHED_EXPECTED_SHA256, finalInfo.expectedSha256)
                        .putString(KEY_CACHED_EXPECTED_SHA256_LIST, shaListJson)
                        .putString(KEY_CACHED_CHANGELOG_PREVIEW, finalInfo.changelogPreview)
                        .putString(KEY_CACHED_APK_ASSETS, assetsJson)
                    val finalVersionCode = finalInfo.versionCode
                    if (finalVersionCode != null && finalVersionCode > 0) {
                        editor.putInt(KEY_CACHED_VERSION_CODE, finalVersionCode)
                    } else {
                        editor.remove(KEY_CACHED_VERSION_CODE)
                    }
                    if (!finalInfo.etag.isNullOrBlank()) {
                        editor.putString(KEY_CACHED_ETAG, finalInfo.etag)
                    }
                    editor.apply()

                    _updateState.value = finalInfo

                    if (isIgnored) {
                        NotificationHelper.cancelUpdateNotification(context)
                    } else {
                        val lastNotifiedVersion = prefs.getString(KEY_LAST_NOTIFIED_VERSION, "")
                        val lastNotifiedCode = prefs.getInt(KEY_LAST_NOTIFIED_VERSION_CODE, -1)
                        val lastNotifiedTimeMs = prefs.getLong(KEY_LAST_NOTIFIED_TIME, 0L)
                        val now = System.currentTimeMillis()

                        val isNewVersion = (finalVersionCode != null && finalVersionCode > 0 && lastNotifiedCode > 0 && finalVersionCode != lastNotifiedCode) ||
                            UpdateChecker.cleanVersionString(lastNotifiedVersion ?: "") != UpdateChecker.cleanVersionString(finalInfo.versionName)
                        val isReminderDue = (now - lastNotifiedTimeMs) >= NOTIFICATION_REMINDER_INTERVAL_MS

                        if (notifyIfFound && (isNewVersion || isReminderDue)) {
                            val notifEditor = prefs.edit()
                                .putString(KEY_LAST_NOTIFIED_VERSION, finalInfo.versionName)
                                .putLong(KEY_LAST_NOTIFIED_TIME, now)
                            if (finalVersionCode != null && finalVersionCode > 0) {
                                notifEditor.putInt(KEY_LAST_NOTIFIED_VERSION_CODE, finalVersionCode)
                            }
                            notifEditor.apply()
                            NotificationHelper.showUpdateNotification(context, finalInfo)
                        }
                    }
                } else {
                    // Do not keep ETag without a cached snapshot (prevents 304 -> 200 double requests)
                    clearUpdateCache(prefs)
                    _updateState.value = finalInfo
                    NotificationHelper.cancelUpdateNotification(context)
                }

                return@withLock Result.success(finalInfo)
            }

            Result.failure(lastFailure ?: Exception("Update check failed"))
        }
    }

    /**
     * Cancels any previously scheduled background WorkManager update tasks.
     * Background periodic polling is disabled to eliminate parasitic network and battery overhead.
     */
    fun cancelPeriodicCheck(context: Context) {
        try {
            WorkManager.getInstance(context).cancelUniqueWork(WORK_NAME)
        } catch (_: Exception) {}
    }
}
