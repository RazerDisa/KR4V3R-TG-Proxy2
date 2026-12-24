package com.mirrly.tgproxy.core

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class UpdateCheckerTest {

    @Test
    fun testCleanVersionString() {
        assertEquals("1.0.6", UpdateChecker.cleanVersionString("v1.0.6"))
        assertEquals("1.0.6", UpdateChecker.cleanVersionString("V1.0.6"))
        assertEquals("1.0.6", UpdateChecker.cleanVersionString("1.0.6"))
        assertEquals("1.0.6", UpdateChecker.cleanVersionString("v1.0.6-beta"))
        assertEquals("1.0.6", UpdateChecker.cleanVersionString(" 1.0.6 "))
        assertEquals("1.1.2", UpdateChecker.cleanVersionString("v1.1.2"))
        assertEquals("1.1.3", UpdateChecker.cleanVersionString("v1.1.3"))
        assertEquals("1.1.3", UpdateChecker.cleanVersionString("v1.1.3-release"))
        assertEquals("1.1.3", UpdateChecker.cleanVersionString("Mirrly TG Proxy v1.1.3"))
        assertEquals("1.1.3.1", UpdateChecker.cleanVersionString("v1.1.3.1"))
        assertEquals("1.1.3.1", UpdateChecker.cleanVersionString("1.1.3.1"))
        assertEquals("1.1.3.1", UpdateChecker.cleanVersionString("Mirrly TG Proxy v1.1.3.1"))
        assertEquals("1.1.4", UpdateChecker.cleanVersionString("v1.1.4"))
        assertEquals("1.1.4", UpdateChecker.cleanVersionString("1.1.4"))
        assertEquals("1.1.4", UpdateChecker.cleanVersionString("Mirrly TG Proxy v1.1.4"))
        assertEquals("1.1.4", UpdateChecker.cleanVersionString("v1.1.4-release"))
        assertEquals("1.1.5", UpdateChecker.cleanVersionString("v1.1.5"))
        assertEquals("1.1.5", UpdateChecker.cleanVersionString("1.1.5"))
        assertEquals("1.1.5", UpdateChecker.cleanVersionString("Mirrly TG Proxy v1.1.5"))
        assertEquals("1.1.5", UpdateChecker.cleanVersionString("v1.1.5-release"))
        assertEquals("1.1.6", UpdateChecker.cleanVersionString("v1.1.6"))
        assertEquals("1.1.6", UpdateChecker.cleanVersionString("1.1.6"))
        assertEquals("1.1.6", UpdateChecker.cleanVersionString("Mirrly TG Proxy v1.1.6"))
        assertEquals("1.1.6", UpdateChecker.cleanVersionString("v1.1.6-release"))
        assertEquals("1.1.6.1", UpdateChecker.cleanVersionString("v1.1.6.1"))
        assertEquals("1.1.6.1", UpdateChecker.cleanVersionString("1.1.6.1"))
        assertEquals("1.1.6.1", UpdateChecker.cleanVersionString("Mirrly TG Proxy v1.1.6.1"))
        assertEquals("1.1.6.1", UpdateChecker.cleanVersionString("v1.1.6.1-release"))
        assertEquals("1.1.7", UpdateChecker.cleanVersionString("v1.1.7"))
        assertEquals("1.1.7", UpdateChecker.cleanVersionString("1.1.7"))
        assertEquals("1.1.7", UpdateChecker.cleanVersionString("Mirrly TG Proxy v1.1.7"))
        assertEquals("1.1.8", UpdateChecker.cleanVersionString("v1.1.8"))
        assertEquals("1.1.8", UpdateChecker.cleanVersionString("1.1.8"))
        assertEquals("1.1.8", UpdateChecker.cleanVersionString("Mirrly TG Proxy v1.1.8"))
        assertEquals("1.1.8", UpdateChecker.cleanVersionString("v1.1.8-release"))
        assertEquals("1.1.8.1", UpdateChecker.cleanVersionString("v1.1.8.1"))
        assertEquals("1.1.8.1", UpdateChecker.cleanVersionString("1.1.8.1"))
        assertEquals("1.1.8.1", UpdateChecker.cleanVersionString("Mirrly TG Proxy v1.1.8.1"))
        assertEquals("1.1.8.1", UpdateChecker.cleanVersionString("v1.1.8.1-release"))
        assertEquals("1.1.8.2", UpdateChecker.cleanVersionString("v1.1.8.2"))
        assertEquals("1.1.8.2", UpdateChecker.cleanVersionString("1.1.8.2"))
        assertEquals("1.1.8.2", UpdateChecker.cleanVersionString("Mirrly TG Proxy v1.1.8.2"))
        assertEquals("1.1.8.2", UpdateChecker.cleanVersionString("v1.1.8.2-release"))
    }

    @Test
    fun testIsVersionNewer() {
        assertTrue(UpdateChecker.isVersionNewer("1.0.6", "1.0.5"))
        assertTrue(UpdateChecker.isVersionNewer("v1.1.0", "1.0.5"))
        assertTrue(UpdateChecker.isVersionNewer("2.0.0", "1.9.9"))
        assertTrue(UpdateChecker.isVersionNewer("1.1.3.1", "1.1.3"))
        assertTrue(UpdateChecker.isVersionNewer("v1.1.3.1", "1.1.3"))
        assertTrue(UpdateChecker.isVersionNewer("1.1.4", "1.1.3.1"))
        assertTrue(UpdateChecker.isVersionNewer("v1.1.4", "1.1.3.1"))
        assertTrue(UpdateChecker.isVersionNewer("1.1.5", "1.1.4"))
        assertTrue(UpdateChecker.isVersionNewer("1.1.6", "1.1.5"))
        assertTrue(UpdateChecker.isVersionNewer("v1.1.6", "1.1.5"))
        assertTrue(UpdateChecker.isVersionNewer("1.1.6.1", "1.1.6"))
        assertTrue(UpdateChecker.isVersionNewer("v1.1.6.1", "1.1.6"))
        assertTrue(UpdateChecker.isVersionNewer("1.1.7", "1.1.6.1"))
        assertTrue(UpdateChecker.isVersionNewer("v1.1.7", "1.1.6.1"))
        assertTrue(UpdateChecker.isVersionNewer("1.1.8", "1.1.7"))
        assertTrue(UpdateChecker.isVersionNewer("v1.1.8", "1.1.7"))
        assertTrue(UpdateChecker.isVersionNewer("1.1.8.1", "1.1.8"))
        assertTrue(UpdateChecker.isVersionNewer("v1.1.8.1", "1.1.8"))
        assertTrue(UpdateChecker.isVersionNewer("1.1.8.2", "1.1.8.1"))
        assertTrue(UpdateChecker.isVersionNewer("v1.1.8.2", "1.1.8.1"))
        assertTrue(UpdateChecker.isVersionNewer("1.2.0", "1.1.8.2"))
        assertTrue(UpdateChecker.isVersionNewer("2.0.0", "1.1.8.2"))
        assertTrue(UpdateChecker.isVersionNewer("1.1.10", "1.1.9"))

        // Self-update prevention and older version checks
        assertFalse(UpdateChecker.isVersionNewer("1.0.5", "1.0.5"))
        assertFalse(UpdateChecker.isVersionNewer("1.0.4", "1.0.5"))
        assertFalse(UpdateChecker.isVersionNewer("v1.0.5", "1.0.5"))
        assertFalse(UpdateChecker.isVersionNewer("v1.1.3", "1.1.3"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.3", "1.1.3"))
        assertFalse(UpdateChecker.isVersionNewer("v1.1.3.1", "1.1.3.1"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.3.1", "1.1.3.1"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.3.1", "v1.1.3.1"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.3", "1.1.3.1"))
        assertFalse(UpdateChecker.isVersionNewer("v1.1.3-release", "1.1.3"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.3", "v1.1.3"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.3.0", "1.1.3"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.3", "1.1.3.0"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.2", "1.1.3"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.3.1", "1.1.4"))
        assertFalse(UpdateChecker.isVersionNewer("v1.1.3.1", "1.1.4"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.4", "1.1.4"))
        assertFalse(UpdateChecker.isVersionNewer("v1.1.4", "1.1.4"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.4", "v1.1.4"))
        assertFalse(UpdateChecker.isVersionNewer("v1.1.4-release", "1.1.4"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.4", "1.1.5"))
        assertFalse(UpdateChecker.isVersionNewer("v1.1.4", "1.1.5"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.5", "1.1.5"))
        assertFalse(UpdateChecker.isVersionNewer("v1.1.5", "1.1.5"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.5", "v1.1.5"))
        assertFalse(UpdateChecker.isVersionNewer("v1.1.5-release", "1.1.5"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.5", "1.1.6"))
        assertFalse(UpdateChecker.isVersionNewer("v1.1.5", "1.1.6"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.6", "1.1.6"))
        assertFalse(UpdateChecker.isVersionNewer("v1.1.6", "1.1.6"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.6", "v1.1.6"))
        assertFalse(UpdateChecker.isVersionNewer("v1.1.6-release", "1.1.6"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.6", "1.1.6.1"))
        assertFalse(UpdateChecker.isVersionNewer("v1.1.6", "1.1.6.1"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.6.1", "1.1.6.1"))
        assertFalse(UpdateChecker.isVersionNewer("v1.1.6.1", "1.1.6.1"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.6.1", "v1.1.6.1"))
        assertFalse(UpdateChecker.isVersionNewer("v1.1.6.1-release", "1.1.6.1"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.7", "1.1.7"))
        assertFalse(UpdateChecker.isVersionNewer("v1.1.7", "1.1.7"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.8", "1.1.8"))
        assertFalse(UpdateChecker.isVersionNewer("v1.1.8", "1.1.8"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.8.1", "1.1.8.1"))
        assertFalse(UpdateChecker.isVersionNewer("v1.1.8.1", "1.1.8.1"))
        assertFalse(UpdateChecker.isVersionNewer("v1.1.8.1-release", "1.1.8.1"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.8.2", "1.1.8.2"))
        assertFalse(UpdateChecker.isVersionNewer("v1.1.8.2", "1.1.8.2"))
        assertFalse(UpdateChecker.isVersionNewer("v1.1.8.2-release", "1.1.8.2"))
        assertFalse(UpdateChecker.isVersionNewer("", "1.0.5"))
        assertFalse(UpdateChecker.isVersionNewer("1.1.8.2", ""))
    }

    @Test
    fun testApkTypeClassification() {
        assertEquals(ApkType.ARM64, ApkType.fromAssetName("app-arm64-v8a-release.apk"))
        assertEquals(ApkType.ARM64, ApkType.fromAssetName("Mirrly-arm64.apk"))
        assertEquals(ApkType.ARM_V7, ApkType.fromAssetName("app-armeabi-v7a-release.apk"))
        assertEquals(ApkType.ARM_V7, ApkType.fromAssetName("Mirrly-armv7.apk"))
        assertEquals(ApkType.X86_64, ApkType.fromAssetName("app-x86_64-release.apk"))
        assertEquals(ApkType.X86_64, ApkType.fromAssetName("Mirrly-x86-64.apk"))
        assertEquals(ApkType.X86, ApkType.fromAssetName("app-x86-release.apk"))
        assertEquals(ApkType.UNIVERSAL, ApkType.fromAssetName("app-universal-release.apk"))
        assertEquals(ApkType.UNIVERSAL, ApkType.fromAssetName("app-release.apk"))

        assertEquals(ApkType.ARM64, ApkType.fromAbis(listOf("arm64-v8a", "armeabi-v7a", "armeabi")))
        assertEquals(ApkType.ARM_V7, ApkType.fromAbis(listOf("armeabi-v7a", "armeabi")))
        assertEquals(ApkType.X86_64, ApkType.fromAbis(listOf("x86_64", "x86")))
        assertEquals(ApkType.X86, ApkType.fromAbis(listOf("x86")))
        assertEquals(ApkType.UNIVERSAL, ApkType.fromAbis(listOf("mips")))
    }

    @Test
    fun testExtractSha256ForAsset() {
        val sampleReleaseBody = """
            Ключевые изменения и контрольные суммы.

            ---
            ## 1. Контрольные отпечатки SHA-256
            * **app-universal-release.apk SHA-256**: `0A98197EC49E70F0C5844E449C89AB1193CB48245C62E991F6469BEDF68B729E`
            * **app-arm64-v8a-release.apk SHA-256**: `A75EBE0AAA2856D4FEEE2C6B89D617F98F2CE132ACB8E6549F410EFCA3A35553`
            * **app-armeabi-v7a-release.apk SHA-256**: `E85508CF10B91970D0A03C899893BA56D3E932EE12E6D0B7C3C106F32236534B`
            * **app-x86_64-release.apk SHA-256**: `34217926C9AD2ED4F6DAB282392289C20DDB7D7E1CC83300545861D085A597D5`
            * **app-x86-release.apk SHA-256**: `F0F71901F8712A709EA5926FF109544F7D28AAFB3ED794752B59163823B1D3AE`
        """.trimIndent()

        assertEquals("0A98197EC49E70F0C5844E449C89AB1193CB48245C62E991F6469BEDF68B729E", UpdateChecker.extractSha256ForAsset(sampleReleaseBody, "app-universal-release.apk"))
        assertEquals("A75EBE0AAA2856D4FEEE2C6B89D617F98F2CE132ACB8E6549F410EFCA3A35553", UpdateChecker.extractSha256ForAsset(sampleReleaseBody, "app-arm64-v8a-release.apk"))
        assertEquals("E85508CF10B91970D0A03C899893BA56D3E932EE12E6D0B7C3C106F32236534B", UpdateChecker.extractSha256ForAsset(sampleReleaseBody, "app-armeabi-v7a-release.apk"))
        assertEquals("34217926C9AD2ED4F6DAB282392289C20DDB7D7E1CC83300545861D085A597D5", UpdateChecker.extractSha256ForAsset(sampleReleaseBody, "app-x86_64-release.apk"))
        assertEquals("F0F71901F8712A709EA5926FF109544F7D28AAFB3ED794752B59163823B1D3AE", UpdateChecker.extractSha256ForAsset(sampleReleaseBody, "app-x86-release.apk"))
    }

    @Test
    fun testApkSha256ExcludesCertificateFingerprints() {
        val sampleReleaseBody = """
            Ключевые изменения.
            * **app-universal-release.apk SHA-256**: `0A98197EC49E70F0C5844E449C89AB1193CB48245C62E991F6469BEDF68B729E`
            * **SHA-256 подписи (Release)**: `97:73:5C:0A:20:70:7F:D4:E4:BD:93:A2:D8:48:CA:91:9A:C5:40:45:4A:62:16:E8:CC:7D:43:4F:1F:9F:0A:96`
        """.trimIndent()

        val hex64Matches = Regex("""(?i)\b[a-fA-F0-9]{64}\b""").findAll(sampleReleaseBody).map { it.value.trim().uppercase() }.distinct().toList()
        assertEquals(1, hex64Matches.size)
        assertEquals("0A98197EC49E70F0C5844E449C89AB1193CB48245C62E991F6469BEDF68B729E", hex64Matches[0])
        assertFalse(hex64Matches.any { it.contains(":") })
    }

    @Test
    fun testCleanVersionStringPrefixedAndBuildMetadata() {
        assertEquals("2.1.7", UpdateChecker.cleanVersionString("v2.1.7+37"))
        assertEquals("2.1.7", UpdateChecker.cleanVersionString("2026.12-v2.1.7"))
        assertEquals("2.1.7", UpdateChecker.cleanVersionString("MTGP-2.1.7+37-arm64-v8a.apk"))
        assertEquals("2.1.7", UpdateChecker.cleanVersionString("MTGP [2.1.7+37] [universal].apk"))
    }

    @Test
    fun testParseAssetVersionBothGitHubAndLocalNaming() {
        val githubVer = UpdateChecker.parseAssetVersion(
            listOf(
                "MTGP-2.1.7+37-arm64-v8a.apk",
                "MTGP-2.1.7+37-universal.apk"
            )
        )
        assertEquals(ParsedAssetVersion("2.1.7", 37), githubVer)

        val localVer = UpdateChecker.parseAssetVersion(
            listOf("MTGP [2.1.8+38] [universal].apk")
        )
        assertEquals(ParsedAssetVersion("2.1.8", 38), localVer)

        val encodedVer = UpdateChecker.parseAssetVersion(
            listOf("MTGP-2.1.7%2B37-x86_64.apk")
        )
        assertEquals(ParsedAssetVersion("2.1.7", 37), encodedVer)
    }

    @Test
    fun testIsReleaseNewerUsesVersionCodeOverTagName() {
        // Stale tag mismatch: tag says 2.1.8, asset APK is 2.1.7+37, installed is 37 -> NO update loop
        assertFalse(UpdateChecker.isReleaseNewer("2.1.8", 37, "2.1.7", 37))
        // Hotfix rebuild: same versionName 2.1.7, bumped versionCode 38 > 37 -> update IS available
        assertTrue(UpdateChecker.isReleaseNewer("2.1.7", 38, "2.1.7", 37))
        // Newer installed build than GitHub release
        assertFalse(UpdateChecker.isReleaseNewer("2.1.6", 36, "2.1.7", 37))
        // Fallback when versionCode missing
        assertTrue(UpdateChecker.isReleaseNewer("2.1.8", null, "2.1.7", 37))
        assertFalse(UpdateChecker.isReleaseNewer("2.1.7", null, "2.1.7", 37))
    }

    @Test
    fun testExtractSha256X86DoesNotMatchX86_64() {
        val body = """
            * **MTGP [2.1.7+37] [x86_64].apk SHA-256**: `525AD6F8AFC0EF5C9AF55DFD20ADC178A0D2FB2C4D2280C35E228F908C96EF58`
            * **MTGP [2.1.7+37] [x86].apk SHA-256**: `95975876FDF97E01867FCCF4BFAB4D7B1D3A5ECA6B49903EE2D099B35C2889B3`
        """.trimIndent()
        assertEquals(
            "95975876FDF97E01867FCCF4BFAB4D7B1D3A5ECA6B49903EE2D099B35C2889B3",
            UpdateChecker.extractSha256ForAsset(body, "MTGP-2.1.7+37-x86.apk")
        )
        assertEquals(
            "525AD6F8AFC0EF5C9AF55DFD20ADC178A0D2FB2C4D2280C35E228F908C96EF58",
            UpdateChecker.extractSha256ForAsset(body, "MTGP-2.1.7+37-x86_64.apk")
        )

        val onlyX64 = """
            * **MTGP [2.1.7+37] [x86_64].apk SHA-256**: `525AD6F8AFC0EF5C9AF55DFD20ADC178A0D2FB2C4D2280C35E228F908C96EF58`
        """.trimIndent()
        assertEquals(null, UpdateChecker.extractSha256ForAsset(onlyX64, "MTGP-2.1.7+37-x86.apk"))
    }

    @Test
    fun testExtractOfficialSha256Digest() {
        assertEquals(
            "7EE56A8335E8DEF06EB5C9F140F9AC370654891C32E58FC30C92C8F60686FB74",
            UpdateChecker.extractOfficialSha256Digest("sha256:7ee56a8335e8def06eb5c9f140f9ac370654891c32e58fc30c92c8f60686fb74")
        )
        assertEquals(null, UpdateChecker.extractOfficialSha256Digest("md5:abcdef"))
        assertEquals(null, UpdateChecker.extractOfficialSha256Digest("sha256:short"))
        assertEquals(null, UpdateChecker.extractOfficialSha256Digest(""))
    }

    @Test
    fun testCheckForUpdatesUsesAssetVersionCodeAndOfficialDigest() = kotlinx.coroutines.runBlocking {
        val server = okhttp3.mockwebserver.MockWebServer()
        server.start()
        try {
            val armDigest = "7ee56a8335e8def06eb5c9f140f9ac370654891c32e58fc30c92c8f60686fb74"
            // Tag says v2.1.8, but attached asset is 2.1.7+37 -> must NOT trigger false update for installed 37
            server.enqueue(
                okhttp3.mockwebserver.MockResponse()
                    .setResponseCode(200)
                    .setBody(
                        """
                        {
                          "tag_name": "v2.1.8",
                          "html_url": "https://github.com/MirrlyDev/Mirrly-TG-Proxy/releases/tag/v2.1.8",
                          "body": "Test release",
                          "draft": false,
                          "prerelease": false,
                          "assets": [
                            {
                              "name": "MTGP-2.1.7+37-arm64-v8a.apk",
                              "browser_download_url": "https://example.com/MTGP-2.1.7%2B37-arm64-v8a.apk",
                              "size": 30408804,
                              "digest": "sha256:$armDigest"
                            },
                            {
                              "name": "MTGP-2.1.7+37-empty.apk",
                              "browser_download_url": "",
                              "size": 100
                            }
                          ]
                        }
                        """.trimIndent()
                    )
            )

            val resSame = UpdateChecker.checkForUpdatesFromUrl(
                currentVersion = "2.1.7",
                currentVersionCode = 37,
                cachedEtag = null,
                endpointUrl = server.url("/latest").toString()
            ).getOrThrow()

            assertFalse(resSame.isUpdateAvailable)
            assertEquals(1, resSame.apkAssets.size) // Blank URL skipped; matching version assets retained for reinstall
            assertTrue(resSame.apkAssets[0].hasOfficialDigest)
            assertEquals(armDigest.uppercase(), resSame.apkAssets[0].sha256)

            // Same JSON with installed 2.1.6+36 -> MUST report update available
            server.enqueue(
                okhttp3.mockwebserver.MockResponse()
                    .setResponseCode(200)
                    .setBody(
                        """
                        {
                          "tag_name": "v2.1.7",
                          "html_url": "https://github.com/MirrlyDev/Mirrly-TG-Proxy/releases/tag/v2.1.7",
                          "body": "Test release",
                          "draft": false,
                          "prerelease": false,
                          "assets": [
                            {
                              "name": "MTGP-2.1.7+37-arm64-v8a.apk",
                              "browser_download_url": "https://example.com/MTGP-2.1.7%2B37-arm64-v8a.apk",
                              "size": 30408804,
                              "digest": "sha256:$armDigest"
                            }
                          ]
                        }
                        """.trimIndent()
                    )
            )
            val resNewer = UpdateChecker.checkForUpdatesFromUrl(
                currentVersion = "2.1.6",
                currentVersionCode = 36,
                cachedEtag = null,
                endpointUrl = server.url("/latest").toString()
            ).getOrThrow()

            assertTrue(resNewer.isUpdateAvailable)
            assertEquals(37, resNewer.versionCode)
            assertEquals("2.1.7", resNewer.versionName)
        } finally {
            server.shutdown()
        }
    }

    @Test
    fun releaseIsOfferedOnlyWhenItsApkIsAttached() = kotlinx.coroutines.runBlocking {
        val server = okhttp3.mockwebserver.MockWebServer()
        server.start()
        try {
            suspend fun check(assets: String, code: Int = 4): ReleaseInfo {
                server.enqueue(
                    okhttp3.mockwebserver.MockResponse().setBody(
                        """{"tag_name":"v1.1.3","html_url":"x","body":"","assets":[$assets]}"""
                    )
                )
                return UpdateChecker.checkForUpdatesFromUrl("1.1.2", code, null, server.url("/latest").toString()).getOrThrow()
            }
            val apk = """{"name":"KR4V3R-1.1.3+5-arm64.apk","browser_download_url":"https://example.com/a.apk","size":1}"""

            assertFalse(check("").isUpdateAvailable)

            val ready = check(apk)
            assertTrue(ready.isUpdateAvailable)
            assertEquals("1.1.3", ready.versionName)
            assertEquals(5, ready.versionCode)
            assertEquals(ApkType.ARM64, ready.apkAssets.single().apkType)

            assertFalse(check(apk, code = 5).isUpdateAvailable)
        } finally {
            server.shutdown()
        }
    }

    @Test
    fun updatesComeFromOwnRepository() {
        assertEquals("https://github.com/RazerDisa/KR4V3R-TG-Proxy2/releases", UpdateChecker.RELEASES_PAGE_URL)
    }
}
