/*
 * KR4V3R - third-party fork based on Mirrly TG Proxy source code.
 * Original project: R1Xern (Mirrly Dev). Licensed under GNU GPLv3 or later.
 */

package com.mirrly.tgproxy.ui.kraver

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.mirrly.tgproxy.R
import com.mirrly.tgproxy.ui.MirrlyModalBottomSheet

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun KraverSheet(title: String, onDismiss: () -> Unit, content: @Composable () -> Unit) {
    MirrlyModalBottomSheet(onDismissRequest = onDismiss, containerColor = Color(0xFF0B0707)) {
        Column(Modifier.padding(start = 16.dp, end = 16.dp, bottom = 24.dp)) {
            Text(
                text = title,
                color = Color.White,
                fontSize = 22.sp,
                fontWeight = FontWeight.Bold,
                modifier = Modifier.padding(start = 8.dp, bottom = 14.dp)
            )
            KraverCard { content() }
        }
    }
}

@Composable
fun KraverToolsSheet(
    onDismiss: () -> Unit,
    onServers: () -> Unit,
    onCopyLink: () -> Unit,
    onSpeedTest: () -> Unit,
    onTimer: () -> Unit,
    onHistory: () -> Unit,
    onAssistant: () -> Unit
) {
    val items = listOf(
        Triple(R.drawable.ic_globe, R.string.kr_tool_servers, onServers),
        Triple(R.drawable.ic_copy, R.string.kr_tool_copy, onCopyLink),
        Triple(R.drawable.ic_kr_pulse, R.string.kr_tool_speed, onSpeedTest),
        Triple(R.drawable.ic_timer, R.string.kr_tool_timer, onTimer),
        Triple(R.drawable.ic_history, R.string.kr_tool_history, onHistory),
        Triple(R.drawable.ic_ai_chat, R.string.kr_tool_ai, onAssistant)
    )
    KraverSheet(stringResource(R.string.kr_tools), onDismiss) {
        items.forEachIndexed { i, (icon, title, action) ->
            if (i > 0) KraverDivider()
            KraverRow(icon, stringResource(title), onClick = {
                onDismiss()
                action()
            })
        }
    }
}

@Composable
fun KraverLanguageSheet(
    options: List<Pair<String, String>>,
    selected: String,
    onSelect: (String) -> Unit,
    onDismiss: () -> Unit
) {
    KraverSheet(stringResource(R.string.kr_language), onDismiss) {
        options.forEachIndexed { i, (code, label) ->
            if (i > 0) KraverDivider()
            KraverRow(
                icon = R.drawable.ic_globe,
                title = label,
                onClick = {
                    onDismiss()
                    if (code != selected) onSelect(code)
                },
                trailing = {
                    if (code == selected) Text("✓", color = KrRed, fontSize = 20.sp, fontWeight = FontWeight.Bold)
                    else Box(Modifier.size(1.dp))
                }
            )
        }
    }
}
