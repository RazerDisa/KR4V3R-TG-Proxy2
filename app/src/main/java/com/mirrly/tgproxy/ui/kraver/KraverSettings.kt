/*
 * KR4V3R - third-party fork based on Mirrly TG Proxy source code.
 * Original project: R1Xern (Mirrly Dev). Licensed under GNU GPLv3 or later.
 */

package com.mirrly.tgproxy.ui.kraver

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.mirrly.tgproxy.R

class KraverSettingsActions(
    val onNetwork: () -> Unit,
    val onVpnDns: () -> Unit,
    val onAutopilot: () -> Unit,
    val onAutopilotToggle: (Boolean) -> Unit,
    val onAppearance: () -> Unit,
    val onSystem: () -> Unit,
    val onLanguage: () -> Unit,
    val onDiagnostics: () -> Unit,
    val onUpdates: () -> Unit,
    val onAbout: () -> Unit
)

@Composable
fun KraverSettingsHeader(title: String, modifier: Modifier = Modifier) {
    Row(
        modifier = modifier.fillMaxWidth().padding(start = 20.dp, end = 12.dp, top = 4.dp, bottom = 4.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Text(
            text = title,
            color = Color.White,
            fontSize = 34.sp,
            lineHeight = 40.sp,
            fontWeight = FontWeight.Bold,
            modifier = Modifier.weight(1f),
            maxLines = 1
        )
        Image(painterResource(R.drawable.kr_eclipse), null, Modifier.size(78.dp))
    }
}

@Composable
fun KraverSettingsList(
    autopilotEnabled: Boolean,
    languageLabel: String,
    versionLabel: String,
    actions: KraverSettingsActions,
    modifier: Modifier = Modifier
) {
    Column(modifier = modifier.fillMaxWidth()) {
        Group(R.string.kr_group_connection)
        KraverCard {
            KraverRow(
                R.drawable.ic_kr_wifi, stringResource(R.string.kr_network), actions.onNetwork,
                value = stringResource(if (autopilotEnabled) R.string.kr_auto else R.string.kr_manual)
            )
            KraverDivider()
            KraverRow(R.drawable.ic_kr_shield, stringResource(R.string.kr_vpn_dns), actions.onVpnDns)
            KraverDivider()
            KraverRow(
                R.drawable.ic_kr_autopilot, stringResource(R.string.kr_autopilot), actions.onAutopilot,
                trailing = { KraverSwitch(autopilotEnabled, actions.onAutopilotToggle) }
            )
        }
        Group(R.string.kr_group_app)
        KraverCard {
            KraverRow(R.drawable.ic_kr_brush, stringResource(R.string.kr_appearance), actions.onAppearance)
            KraverDivider()
            KraverRow(R.drawable.ic_kr_sliders, stringResource(R.string.kr_system), actions.onSystem)
            KraverDivider()
            KraverRow(R.drawable.ic_globe, stringResource(R.string.kr_language), actions.onLanguage, value = languageLabel)
        }
        Group(R.string.kr_group_help)
        KraverCard {
            KraverRow(R.drawable.ic_kr_pulse, stringResource(R.string.kr_diagnostics), actions.onDiagnostics)
            KraverDivider()
            KraverRow(R.drawable.ic_refresh, stringResource(R.string.kr_updates), actions.onUpdates, value = versionLabel)
            KraverDivider()
            KraverRow(R.drawable.ic_info_circle, stringResource(R.string.kr_about), actions.onAbout)
        }
        Spacer(Modifier.height(20.dp))
    }
}

@Composable
private fun Group(res: Int) {
    Text(
        text = stringResource(res),
        color = Color.White,
        fontSize = 19.sp,
        fontWeight = FontWeight.Bold,
        modifier = Modifier.padding(start = 8.dp, top = 16.dp, bottom = 8.dp)
    )
}

@Composable
fun KraverSwitch(checked: Boolean, onChange: (Boolean) -> Unit) {
    Box(
        modifier = Modifier
            .size(width = 60.dp, height = 48.dp)
            .toggleable(value = checked, role = Role.Switch, onValueChange = onChange),
        contentAlignment = Alignment.Center
    ) {
        Box(
            Modifier
                .size(width = 56.dp, height = 30.dp)
                .clip(CircleShape)
                .background(if (checked) Color(0xFFE30A14) else Color(0xFF242122))
                .border(1.dp, if (checked) Color(0xFFFF4A4F) else Color(0xFF5A5456), CircleShape)
        ) {
            Box(
                Modifier
                    .align(Alignment.CenterStart)
                    .offset(x = if (checked) 29.dp else 3.dp)
                    .size(24.dp)
                    .clip(CircleShape)
                    .background(Color.White)
            )
        }
    }
}
