package com.mirrly.tgproxy.service

import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import com.mirrly.tgproxy.R
import com.mirrly.tgproxy.core.AppLogger
import com.mirrly.tgproxy.util.ApkSignatureCheckResult
import com.mirrly.tgproxy.util.SignatureVerifier
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.Dns
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.File
import java.io.FileOutputStream
import java.net.SocketException
import java.net.SocketTimeoutException
import java.net.UnknownHostException
import java.security.MessageDigest
import java.util.concurrent.TimeUnit

sealed class DownloadStatus {
    object Idle : DownloadStatus()
    data class Downloading(
        val progress: Float,
        val downloadedBytes: Long,
        val totalBytes: Long,
        val speedBytesPerSec: Long = 0L,
        val etaSeconds: Long = -1L
    ) : DownloadStatus()
    object Verifying : DownloadStatus()
    data class ReadyToInstall(val file: File) : DownloadStatus()
    data class Error(val message: String) : DownloadStatus()
}

object UpdateDownloader {

    private const val TAG = "UpdateDownloader"
    private const val MAX_APK_SIZE_BYTES = 150L * 1024L * 1024L // 150 MB Limit
    private const val PART_MAX_AGE_MS = 60L * 60L * 1000L // 1 hour
    private const val APK_MAX_AGE_MS = 24L * 60L * 60L * 1000L // 24 hours
    private val HEX64_REGEX = Regex("""^[a-fA-F0-9]{64}$""")
    private val SAFE_NAME_REGEX = Regex("""[^a-zA-Z0-9._-]""")

    private val _status = MutableStateFlow<DownloadStatus>(DownloadStatus.Idle)
    val status: StateFlow<DownloadStatus> = _status.asStateFlow()

    private val downloaderScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    private val client by lazy {
        OkHttpClient.Builder()
            .dns(Dns.SYSTEM)
            .connectTimeout(15, TimeUnit.SECONDS)
            .readTimeout(60, TimeUnit.SECONDS)
            .followRedirects(true)
            .followSslRedirects(true)
            .build()
    }

    private val lock = Any()
    @Volatile
    private var isCancelled = false
    @Volatile
    private var isRunning = false
    private var activeCall: okhttp3.Call? = null
    private var activeJob: Job? = null
    private var currentPartFile: File? = null
    private var currentDestFile: File? = null

    fun isBusy(): Boolean = isRunning ||
        _status.value is DownloadStatus.Downloading ||
        _status.value is DownloadStatus.Verifying

    internal fun sanitizeApkCacheFileName(versionName: String, versionCode: Int?): String {
        val rawId = if (versionCode != null && versionCode > 0) {
            "v$versionCode"
        } else {
            versionName.trim().ifBlank { "latest" }
        }
        val cleanId = SAFE_NAME_REGEX.replace(rawId, "_")
            .replace(Regex("""\.+"""), "_")
            .trim('_', '.')
            .ifBlank { "latest" }
            .take(40)
        return "mirrly_update_$cleanId.apk"
    }

    internal fun isDownloadComplete(totalBytes: Long, downloadedBytes: Long): Boolean {
        if (downloadedBytes <= 0L) return false
        return totalBytes <= 0L || downloadedBytes == totalBytes
    }

    internal fun isUserCancellationError(isCancelled: Boolean, error: Throwable): Boolean {
        if (isCancelled || error is CancellationException) return true
        if (error is SocketTimeoutException) return false
        if (error.message?.contains("Canceled", ignoreCase = true) == true) return true
        if (error is SocketException && error.message?.contains("Socket closed", ignoreCase = true) == true) {
            return isCancelled
        }
        return false
    }

    internal fun shouldDeleteCachedApkOnInit(
        fileVersionCode: Long?,
        installedVersionCode: Long,
        fileAgeMs: Long,
        isPartFile: Boolean,
        wipeAll: Boolean
    ): Boolean {
        if (wipeAll) return true
        if (isPartFile) return fileAgeMs > PART_MAX_AGE_MS
        if (fileAgeMs > APK_MAX_AGE_MS) return true
        if (fileVersionCode != null && installedVersionCode > 0L && fileVersionCode < installedVersionCode) {
            return true
        }
        return false
    }

    fun startDownload(
        context: Context,
        downloadUrl: String,
        expectedOfficialDigestSha256: String?,
        versionName: String,
        versionCode: Int? = null
    ) {
        val appContext = context.applicationContext
        synchronized(lock) {
            if (isRunning) {
                AppLogger.i(TAG, "Download already in progress; ignoring duplicate start request.")
                return
            }
            isRunning = true
            isCancelled = false
            activeJob = downloaderScope.launch {
                try {
                    downloadAndVerifyApkInternal(
                        context = appContext,
                        downloadUrl = downloadUrl,
                        expectedOfficialDigestSha256 = expectedOfficialDigestSha256,
                        versionName = versionName,
                        versionCode = versionCode
                    )
                } finally {
                    synchronized(lock) {
                        isRunning = false
                        activeJob = null
                        activeCall = null
                        currentPartFile = null
                        currentDestFile = null
                    }
                }
            }
        }
    }

    fun cancelDownload(logCancellation: Boolean = true) {
        var hadActiveDownload = false
        synchronized(lock) {
            hadActiveDownload = isRunning ||
                activeCall != null ||
                _status.value is DownloadStatus.Downloading ||
                _status.value is DownloadStatus.Verifying
            isCancelled = true
            try {
                activeCall?.cancel()
            } catch (_: Exception) {}
            activeCall = null
            activeJob?.cancel()
            activeJob = null

            runCatching { currentPartFile?.delete() }
            runCatching { currentDestFile?.delete() }
            currentPartFile = null
            currentDestFile = null
            isRunning = false

            _status.value = DownloadStatus.Idle
        }
        if (logCancellation && hadActiveDownload) {
            AppLogger.i(TAG, "Download cancelled by user.")
        }
    }

    fun resetStatus() {
        cancelDownload(logCancellation = false)
    }

    private suspend fun downloadAndVerifyApkInternal(
        context: Context,
        downloadUrl: String,
        expectedOfficialDigestSha256: String?,
        versionName: String,
        versionCode: Int?
    ): Boolean {
        return withContext(Dispatchers.IO) {
            var partFileRef: File? = null
            var destFileRef: File? = null
            val normalizedDigest = expectedOfficialDigestSha256
                ?.trim()
                ?.removePrefix("sha256:")
                ?.removePrefix("SHA256:")
                ?.replace(":", "")
                ?.replace(" ", "")
                ?.uppercase()
                ?.takeIf { HEX64_REGEX.matches(it) }

            try {
                val apkDir = File(context.cacheDir, "apks").apply {
                    if (!exists()) mkdirs()
                }

                val safeFileName = sanitizeApkCacheFileName(versionName, versionCode)
                val destFile = File(apkDir, safeFileName)
                val partFile = File(apkDir, "$safeFileName.part")
                destFileRef = destFile
                partFileRef = partFile

                val installedVersionCode = getInstalledVersionCode(context)

                // 1. Smart cache hit: reuse verified APK without re-downloading
                if (destFile.exists() && destFile.length() > 0L) {
                    _status.value = DownloadStatus.Verifying
                    val cacheOk = verifyApkCandidate(
                        context = context,
                        apkFile = destFile,
                        expectedDigestHex = normalizedDigest,
                        requiredVersionCode = versionCode?.takeIf { it > 0 }?.toLong(),
                        installedVersionCode = installedVersionCode,
                        emitError = false
                    )
                    if (cacheOk) {
                        AppLogger.i(TAG, "Cache hit for $safeFileName: ready to install.")
                        _status.value = DownloadStatus.ReadyToInstall(destFile)
                        return@withContext true
                    }
                    runCatching { destFile.delete() }
                }

                // Cleanup other stale APK files
                apkDir.listFiles()?.forEach { file ->
                    if (file.name != safeFileName && file.name != partFile.name) {
                        runCatching { file.delete() }
                    }
                }
                runCatching { partFile.delete() }

                _status.value = DownloadStatus.Downloading(0f, 0L, 0L)

                val request = Request.Builder()
                    .url(downloadUrl)
                    .header("User-Agent", "KR4V3R-Downloader/$versionName")
                    .build()

                val call = client.newCall(request)
                synchronized(lock) {
                    if (isCancelled) {
                        _status.value = DownloadStatus.Idle
                        return@withContext false
                    }
                    activeCall = call
                    currentPartFile = partFile
                    currentDestFile = destFile
                }

                call.execute().use { response ->
                    if (!response.isSuccessful) {
                        if (isCancelled) {
                            _status.value = DownloadStatus.Idle
                            return@withContext false
                        }
                        _status.value = DownloadStatus.Error(context.getString(R.string.update_err_http, response.code))
                        return@withContext false
                    }

                    val body = response.body
                    if (body == null) {
                        if (isCancelled) {
                            _status.value = DownloadStatus.Idle
                            return@withContext false
                        }
                        _status.value = DownloadStatus.Error(context.getString(R.string.update_err_empty_response))
                        return@withContext false
                    }

                    val totalBytes = body.contentLength()
                    if (totalBytes > MAX_APK_SIZE_BYTES) {
                        _status.value = DownloadStatus.Error(context.getString(R.string.update_err_size_limit))
                        return@withContext false
                    }

                    val buffer = ByteArray(16 * 1024)
                    var downloadedBytes = 0L
                    var lastEmitTime = 0L
                    var lastSpeedCalcTime = System.currentTimeMillis()
                    var bytesSinceLastCalc = 0L
                    var currentSpeed = 0L
                    var emaSpeed = 0L

                    body.byteStream().use { inputStream ->
                        FileOutputStream(partFile).use { outputStream ->
                            var bytesRead: Int
                            while (inputStream.read(buffer).also { bytesRead = it } != -1) {
                                if (isCancelled) {
                                    runCatching { partFile.delete() }
                                    _status.value = DownloadStatus.Idle
                                    return@withContext false
                                }

                                downloadedBytes += bytesRead
                                bytesSinceLastCalc += bytesRead
                                if (downloadedBytes > MAX_APK_SIZE_BYTES) {
                                    runCatching { partFile.delete() }
                                    _status.value = DownloadStatus.Error(context.getString(R.string.update_err_size_limit_stopped))
                                    return@withContext false
                                }
                                outputStream.write(buffer, 0, bytesRead)

                                val now = System.currentTimeMillis()
                                val timeDiff = now - lastSpeedCalcTime
                                if (timeDiff >= 250) {
                                    val instantSpeed = (bytesSinceLastCalc * 1000L) / timeDiff
                                    emaSpeed = if (emaSpeed == 0L) instantSpeed else (0.7f * instantSpeed + 0.3f * emaSpeed).toLong()
                                    currentSpeed = emaSpeed
                                    lastSpeedCalcTime = now
                                    bytesSinceLastCalc = 0L
                                }

                                val isFinished = (totalBytes > 0 && downloadedBytes >= totalBytes)
                                if (now - lastEmitTime >= 80 || isFinished) {
                                    lastEmitTime = now
                                    val progress = if (totalBytes > 0) {
                                        (downloadedBytes.toFloat() / totalBytes.toFloat()).coerceIn(0f, 1f)
                                    } else {
                                        -1f
                                    }
                                    val remainingBytes = if (totalBytes > downloadedBytes) totalBytes - downloadedBytes else 0L
                                    val etaSeconds = if (currentSpeed > 0 && remainingBytes > 0) {
                                        remainingBytes / currentSpeed
                                    } else {
                                        -1L
                                    }
                                    if (!isCancelled) {
                                        _status.value = DownloadStatus.Downloading(
                                            progress = progress,
                                            downloadedBytes = downloadedBytes,
                                            totalBytes = totalBytes,
                                            speedBytesPerSec = currentSpeed,
                                            etaSeconds = etaSeconds
                                        )
                                    }
                                }
                            }
                            outputStream.flush()
                        }
                    }

                    if (isCancelled) {
                        runCatching { partFile.delete() }
                        _status.value = DownloadStatus.Idle
                        return@withContext false
                    }

                    if (!isDownloadComplete(totalBytes, downloadedBytes)) {
                        AppLogger.e(TAG, "Incomplete APK download: got $downloadedBytes of $totalBytes bytes.")
                        runCatching { partFile.delete() }
                        _status.value = DownloadStatus.Error(context.getString(R.string.update_err_incomplete_download))
                        return@withContext false
                    }
                }

                // Atomically promote .part to final clean ASCII APK filename
                if (destFile.exists()) {
                    runCatching { destFile.delete() }
                }
                val promoted = partFile.renameTo(destFile) || runCatching {
                    partFile.copyTo(destFile, overwrite = true)
                    partFile.delete()
                    true
                }.getOrDefault(false)
                if (!promoted || !destFile.exists() || destFile.length() == 0L) {
                    runCatching { partFile.delete() }
                    runCatching { destFile.delete() }
                    _status.value = DownloadStatus.Error(context.getString(R.string.update_err_corrupt_apk))
                    return@withContext false
                }

                AppLogger.i(TAG, "Download finished: ${destFile.length()} bytes saved as $safeFileName")

                // 2. Lightweight verification: optional official API digest + archive + package/version + signing key
                _status.value = DownloadStatus.Verifying
                val verified = verifyApkCandidate(
                    context = context,
                    apkFile = destFile,
                    expectedDigestHex = normalizedDigest,
                    requiredVersionCode = null,
                    installedVersionCode = installedVersionCode,
                    emitError = true
                )
                if (!verified) {
                    runCatching { destFile.delete() }
                    return@withContext false
                }

                if (isCancelled) {
                    runCatching { destFile.delete() }
                    _status.value = DownloadStatus.Idle
                    return@withContext false
                }

                _status.value = DownloadStatus.ReadyToInstall(destFile)
                true
            } catch (e: Exception) {
                runCatching { partFileRef?.delete() }
                runCatching { destFileRef?.delete() }

                if (isUserCancellationError(isCancelled, e)) {
                    AppLogger.i(TAG, "Download cleanly cancelled.")
                    _status.value = DownloadStatus.Idle
                    return@withContext false
                }

                AppLogger.e(TAG, "Error downloading update: ${e.message ?: e.javaClass.simpleName}")
                val errMsg = when {
                    e is UnknownHostException || e.message?.contains("Unable to resolve host", ignoreCase = true) == true -> {
                        context.getString(R.string.update_err_dns_blocked)
                    }
                    else -> context.getString(R.string.update_err_network, e.localizedMessage ?: context.getString(R.string.update_err_unknown))
                }
                _status.value = DownloadStatus.Error(errMsg)
                false
            }
        }
    }

    private fun verifyApkCandidate(
        context: Context,
        apkFile: File,
        expectedDigestHex: String?,
        requiredVersionCode: Long?,
        installedVersionCode: Long,
        emitError: Boolean
    ): Boolean {
        if (isCancelled) return false

        // Optional single-asset digest from GitHub API JSON (never Markdown regex)
        if (!expectedDigestHex.isNullOrBlank()) {
            val calculated = calculateSha256(apkFile).uppercase()
            if (calculated != expectedDigestHex) {
                AppLogger.e(TAG, "Official asset digest mismatch. Calculated=$calculated Expected=$expectedDigestHex")
                if (emitError) {
                    _status.value = DownloadStatus.Error(context.getString(R.string.update_err_sha_mismatch))
                }
                return false
            }
        }

        val archiveInfo = try {
            context.packageManager.getPackageArchiveInfo(apkFile.absolutePath, 0)
        } catch (e: Exception) {
            AppLogger.e(TAG, "Error checking package archive info: ${e.message}")
            null
        }
        if (archiveInfo == null) {
            AppLogger.e(TAG, "Downloaded file is not a valid Android APK archive.")
            if (emitError) {
                _status.value = DownloadStatus.Error(context.getString(R.string.update_err_corrupt_apk))
            }
            return false
        }

        if (archiveInfo.packageName != context.packageName) {
            AppLogger.e(TAG, "Package name mismatch: archive=${archiveInfo.packageName}, installed=${context.packageName}")
            if (emitError) {
                _status.value = DownloadStatus.Error(context.getString(R.string.update_err_package_mismatch))
            }
            return false
        }

        val archiveVersionCode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            archiveInfo.longVersionCode
        } else {
            @Suppress("DEPRECATION")
            archiveInfo.versionCode.toLong()
        }

        if (requiredVersionCode != null && archiveVersionCode != requiredVersionCode) {
            return false
        }

        if (installedVersionCode > 0L && archiveVersionCode < installedVersionCode) {
            AppLogger.e(TAG, "APK downgrade blocked: archive=$archiveVersionCode < installed=$installedVersionCode")
            if (emitError) {
                _status.value = DownloadStatus.Error(context.getString(R.string.update_err_downgrade))
            }
            return false
        }

        when (val sigResult = SignatureVerifier.verifyApkForInstall(context, apkFile)) {
            ApkSignatureCheckResult.MATCHES_OFFICIAL,
            ApkSignatureCheckResult.MATCHES_INSTALLED -> {
                AppLogger.i(TAG, "APK signature verified: $sigResult (versionCode=$archiveVersionCode)")
                return true
            }
            ApkSignatureCheckResult.UNVERIFIED_READ_FAILED -> {
                AppLogger.w(TAG, "Could not read APK signature via PackageManager; delegating final check to Android installer.")
                return true
            }
            ApkSignatureCheckResult.CONFLICT_WITH_INSTALLED -> {
                AppLogger.e(TAG, "APK is signed with official key, but installed app uses a different key.")
                if (emitError) {
                    _status.value = DownloadStatus.Error(context.getString(R.string.update_err_signature_conflict))
                }
                return false
            }
            ApkSignatureCheckResult.MISMATCH_UNOFFICIAL -> {
                AppLogger.e(TAG, "Downloaded APK signature does not match official key or installed app.")
                if (emitError) {
                    _status.value = DownloadStatus.Error(context.getString(R.string.update_err_signature_mismatch))
                }
                return false
            }
        }
    }

    private fun getInstalledVersionCode(context: Context): Long {
        return try {
            val info = context.packageManager.getPackageInfo(context.packageName, 0)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                info.longVersionCode
            } else {
                @Suppress("DEPRECATION")
                info.versionCode.toLong()
            }
        } catch (_: PackageManager.NameNotFoundException) {
            -1L
        }
    }

    private fun calculateSha256(file: File): String {
        val digest = MessageDigest.getInstance("SHA-256")
        file.inputStream().use { stream ->
            val buffer = ByteArray(16 * 1024)
            var read: Int
            while (stream.read(buffer).also { read = it } != -1) {
                digest.update(buffer, 0, read)
            }
        }
        return digest.digest().joinToString("") { "%02x".format(it) }
    }

    fun canInstallPackages(context: Context): Boolean {
        return try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                context.packageManager.canRequestPackageInstalls()
            } else {
                true
            }
        } catch (_: Throwable) {
            false
        }
    }

    fun openInstallPermissionSettings(context: Context) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            try {
                val intent = Intent(
                    Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:${context.packageName}")
                ).apply {
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                context.startActivity(intent)
                return
            } catch (e: Exception) {
                AppLogger.w(TAG, "ACTION_MANAGE_UNKNOWN_APP_SOURCES failed, trying app details: ${e.message}")
            }
        }
        try {
            val fallback = Intent(
                Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                Uri.parse("package:${context.packageName}")
            ).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            context.startActivity(fallback)
        } catch (e: Exception) {
            AppLogger.e(TAG, "Failed to launch install permission settings: ${e.message}")
        }
    }

    fun triggerInstall(context: Context, apkFile: File): Boolean {
        return try {
            val apkUri: Uri = FileProvider.getUriForFile(
                context,
                "${context.packageName}.fileprovider",
                apkFile
            )
            val intent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(apkUri, "application/vnd.android.package-archive")
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            context.startActivity(intent)
            true
        } catch (e: Exception) {
            AppLogger.e(TAG, "Failed to launch installer intent: ${e.message}")
            false
        }
    }
}
