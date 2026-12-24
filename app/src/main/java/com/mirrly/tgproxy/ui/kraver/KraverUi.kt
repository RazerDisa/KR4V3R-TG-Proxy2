/*
 * KR4V3R - third-party fork based on Mirrly TG Proxy source code.
 * Original project: R1Xern (Mirrly Dev). Licensed under GNU GPLv3 or later.
 */

package com.mirrly.tgproxy.ui.kraver

import androidx.annotation.DrawableRes
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.absoluteOffset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import androidx.compose.ui.unit.sp
import com.mirrly.tgproxy.Brand
import com.mirrly.tgproxy.R
import com.mirrly.tgproxy.ui.ProxyUiState
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

val KrRed = Color(0xFFFF2020)
private val KrButtonTop = Color(0xFFE30A14)
private val KrButtonBottom = Color(0xFF9C0009)
private val KrLine = Color(0xFF7A3034)
private val KrDivider = Color(0xFF3A3436)
private val KrMuted = Color(0xFFC4BEC0)
private val KrCard = RoundedCornerShape(14.dp)

/** Высота нижней панели без учёта системной навигации. */
val KraverBottomBarHeight = 66.dp

enum class KraverTab { HOME, LOG, SETTINGS }

@Composable
fun KraverTopBar(onOpenTools: () -> Unit, modifier: Modifier = Modifier) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .padding(start = 20.dp, end = 10.dp, top = 6.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = Brand.NAME,
                color = Color.White,
                fontSize = 32.sp,
                lineHeight = 34.sp,
                fontWeight = FontWeight.Black,
                fontStyle = FontStyle.Italic
            )
            Text(
                text = stringResource(R.string.kr_logo_sub),
                color = KrRed,
                fontSize = 13.sp,
                lineHeight = 16.sp,
                fontWeight = FontWeight.Bold,
                letterSpacing = 5.sp
            )
        }
        Box(
            modifier = Modifier
                .size(52.dp)
                .clip(CircleShape)
                .clickable(role = Role.Button, onClick = onOpenTools),
            contentAlignment = Alignment.Center
        ) {
            Icon(
                painter = painterResource(R.drawable.ic_kr_sliders),
                contentDescription = stringResource(R.string.kr_tools),
                tint = Color.White,
                modifier = Modifier.size(32.dp)
            )
        }
    }
}

@Composable
fun KraverModeTabs(
    labels: List<String>,
    selectedIndex: Int,
    onSelect: (Int) -> Unit,
    modifier: Modifier = Modifier
) {
    val pill = RoundedCornerShape(24.dp)
    Row(
        modifier = modifier
            .fillMaxWidth()
            .height(44.dp)
            .clip(pill)
            .border(1.dp, KrLine, pill),
        verticalAlignment = Alignment.CenterVertically
    ) {
        labels.forEachIndexed { i, label ->
            val selected = i == selectedIndex
            if (i > 0) {
                val visible = !selected && i - 1 != selectedIndex
                Box(
                    Modifier
                        .width(1.dp)
                        .height(22.dp)
                        .background(if (visible) KrLine else Color.Transparent)
                )
            }
            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .then(
                        if (selected) {
                            Modifier
                                .clip(pill)
                                .background(Brush.verticalGradient(listOf(KrButtonTop, KrButtonBottom)))
                        } else {
                            Modifier
                        }
                    )
                    .selectable(selected = selected, role = Role.Tab, onClick = { onSelect(i) }),
                contentAlignment = Alignment.Center
            ) {
                Text(
                    text = label,
                    color = Color.White,
                    fontSize = 16.sp,
                    fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
                    maxLines = 1
                )
            }
        }
    }
}

// Центр и радиус кольца внутри kr_eclipse.webp (доли стороны изображения)
private const val RING_CX = 0.4944f
private const val RING_CY = 0.4904f
private const val SWIRL_SCALE = 1280f / 1254f

@Composable
fun KraverEclipseButton(
    state: ProxyUiState,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    animated: Boolean = true
) {
    val active = state == ProxyUiState.CONNECTED
    val busy = state == ProxyUiState.CONNECTING || state == ProxyUiState.DISCONNECTING
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val press by animateFloatAsState(if (pressed) 0.95f else 1f, tween(140), label = "krPress")
    val swirl by animateFloatAsState(
        targetValue = if (active) 1f else if (busy) 0.55f else 0f,
        animationSpec = tween(700),
        label = "krSwirl"
    )

    // Анимация работает только пока есть что анимировать: в покое экран не перерисовывается
    val spin: () -> Float
    val pulse: () -> Float
    if (animated && (active || busy)) {
        val t = rememberInfiniteTransition(label = "krEclipse")
        val angle = t.animateFloat(
            0f, 360f,
            infiniteRepeatable(tween(if (busy) 6000 else 26000, easing = LinearEasing)),
            label = "krAngle"
        )
        val breath = t.animateFloat(
            0f, 1f,
            infiniteRepeatable(tween(if (busy) 600 else 2200), RepeatMode.Reverse),
            label = "krBreath"
        )
        spin = { angle.value }
        pulse = { breath.value }
    } else {
        spin = { 0f }
        pulse = { 0.5f }
    }

    val label = stringResource(statusRes(state))
    BoxWithConstraints(modifier = modifier, contentAlignment = Alignment.Center) {
        val side: Dp = min(maxWidth, maxHeight)
        Box(
            modifier = Modifier
                .size(side)
                .graphicsLayer {
                    scaleX = press
                    scaleY = press
                }
        ) {
            if (swirl > 0.01f) {
                val swirlSide = side * SWIRL_SCALE
                Box(
                    Modifier
                        .align(Alignment.Center)
                        .absoluteOffset(x = side * (RING_CX - 0.5f), y = side * (RING_CY - 0.5f))
                        .size(swirlSide)
                        .graphicsLayer {
                            rotationZ = spin()
                            alpha = swirl * (0.8f + 0.2f * pulse())
                        }
                ) {
                    Image(
                        painter = painterResource(R.drawable.kr_swirl),
                        contentDescription = null,
                        contentScale = ContentScale.FillBounds,
                        modifier = Modifier.fillMaxSize()
                    )
                }
            }
            Image(
                painter = painterResource(R.drawable.kr_eclipse),
                contentDescription = null,
                contentScale = ContentScale.FillBounds,
                modifier = Modifier
                    .fillMaxSize()
                    .graphicsLayer { alpha = if (busy) 0.7f + 0.3f * pulse() else 1f }
            )
            if (swirl > 0.01f) {
                Canvas(Modifier.fillMaxSize()) {
                    val c = Offset(size.width * RING_CX, size.height * RING_CY)
                    val base = spin() / 360f
                    for (i in 0 until 26) {
                        val seed = (i * 0.61803f) % 1f
                        val life = (base * 5f + seed) % 1f
                        val a = 2f * PI.toFloat() * ((i * 0.754878f) % 1f) + life * 0.9f
                        val r = size.minDimension * (0.36f + 0.13f * life)
                        drawCircle(
                            color = Color(0xFFFF8A3C),
                            radius = (1f + 1.6f * seed) * density * (1f - 0.6f * life),
                            center = Offset(c.x + r * cos(a), c.y + r * sin(a)),
                            alpha = swirl * (1f - life) * 0.9f
                        )
                    }
                }
            }
            // Нажимается именно круг, а не вся картинка с пламенем
            Box(
                modifier = Modifier
                    .align(Alignment.Center)
                    .absoluteOffset(x = side * (RING_CX - 0.5f), y = side * (RING_CY - 0.5f))
                    .size(side * 0.68f)
                    .clip(CircleShape)
                    .clickable(
                        interactionSource = interaction,
                        indication = null,
                        role = Role.Button,
                        onClick = onClick
                    )
                    .semantics { contentDescription = label },
                contentAlignment = Alignment.Center
            ) {
                Canvas(Modifier.size(side * 0.19f)) {
                    val w = size.minDimension * 0.115f
                    val inset = w / 2f
                    drawArc(
                        color = Color.White,
                        startAngle = -58f,
                        sweepAngle = 296f,
                        useCenter = false,
                        topLeft = Offset(inset, inset + size.height * 0.04f),
                        size = Size(size.width - w, size.height - w),
                        style = Stroke(width = w, cap = StrokeCap.Round)
                    )
                    drawLine(
                        color = Color.White,
                        start = Offset(size.width / 2f, -size.height * 0.03f),
                        end = Offset(size.width / 2f, size.height * 0.46f),
                        strokeWidth = w,
                        cap = StrokeCap.Round
                    )
                }
            }
        }
    }
}

private fun statusRes(state: ProxyUiState): Int = when (state) {
    ProxyUiState.CONNECTED -> R.string.kr_status_on
    ProxyUiState.CONNECTING -> R.string.kr_status_connecting
    ProxyUiState.DISCONNECTING -> R.string.kr_status_disconnecting
    ProxyUiState.DISCONNECTED -> R.string.kr_status_off
}

fun kraverUptime(seconds: Long): String {
    val s = seconds.coerceAtLeast(0)
    return "%02d:%02d:%02d".format(java.util.Locale.US, s / 3600, s / 60 % 60, s % 60)
}

@Composable
fun KraverStatus(state: ProxyUiState, detail: String, modifier: Modifier = Modifier) {
    Column(modifier = modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (state == ProxyUiState.CONNECTED) {
                Box(
                    Modifier
                        .size(13.dp)
                        .clip(CircleShape)
                        .background(Color(0xFF3BE04B))
                )
                Spacer(Modifier.width(10.dp))
            }
            Text(
                text = stringResource(statusRes(state)),
                color = Color.White,
                fontSize = 27.sp,
                lineHeight = 32.sp,
                fontWeight = FontWeight.Bold,
                maxLines = 1
            )
        }
        Text(
            text = detail,
            color = KrMuted,
            fontSize = if (state == ProxyUiState.CONNECTED) 19.sp else 16.sp,
            lineHeight = 24.sp,
            textAlign = TextAlign.Center,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis
        )
    }
}

@Composable
fun KraverStats(received: String, sent: String, pingMs: Long?, onClick: () -> Unit, modifier: Modifier = Modifier) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .height(54.dp)
            .clip(KrCard)
            .border(1.dp, KrLine, KrCard)
            .clickable(onClick = onClick),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Stat(R.drawable.ic_kr_download, received, Modifier.weight(1f))
        Box(Modifier.width(1.dp).height(26.dp).background(KrDivider))
        Stat(R.drawable.ic_kr_upload, sent, Modifier.weight(1f))
        Box(Modifier.width(1.dp).height(26.dp).background(KrDivider))
        Stat(
            R.drawable.ic_kr_signal,
            if (pingMs != null && pingMs > 0) stringResource(R.string.kr_ping_ms, pingMs.toInt()) else "—",
            Modifier.weight(1f)
        )
    }
}

@Composable
private fun Stat(@DrawableRes icon: Int, value: String, modifier: Modifier) {
    Row(
        modifier = modifier,
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center
    ) {
        Icon(painterResource(icon), null, tint = KrRed, modifier = Modifier.size(22.dp))
        Spacer(Modifier.width(7.dp))
        Text(value, color = Color.White, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
fun KraverCard(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    Column(
        modifier = modifier
            .fillMaxWidth()
            .clip(KrCard)
            .border(1.dp, KrLine, KrCard),
        content = content
    )
}

@Composable
fun KraverDivider() {
    Box(
        Modifier
            .padding(horizontal = 12.dp)
            .fillMaxWidth()
            .height(1.dp)
            .background(KrDivider)
    )
}

@Composable
fun KraverRow(
    @DrawableRes icon: Int,
    title: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    value: String? = null,
    trailing: (@Composable () -> Unit)? = null
) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .heightIn(min = 52.dp)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(start = 18.dp, end = 12.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Icon(painterResource(icon), null, tint = KrRed, modifier = Modifier.size(28.dp))
        Spacer(Modifier.width(20.dp))
        Text(
            text = title,
            color = Color.White,
            fontSize = 17.sp,
            modifier = Modifier.weight(1f),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis
        )
        if (value != null) {
            Text(value, color = KrMuted, fontSize = 15.sp, maxLines = 1)
            Spacer(Modifier.width(8.dp))
        }
        if (trailing != null) {
            trailing()
        } else {
            Icon(
                painterResource(R.drawable.ic_chevron_right), null,
                tint = Color.White, modifier = Modifier.size(22.dp)
            )
        }
    }
}

@Composable
fun KraverPrimaryButton(
    @DrawableRes icon: Int,
    text: String,
    highlighted: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier
) {
    val colors = if (highlighted) listOf(KrButtonTop, KrButtonBottom) else listOf(Color(0xFF2E2C2D), Color(0xFF191818))
    Row(
        modifier = modifier
            .fillMaxWidth()
            .height(58.dp)
            .clip(KrCard)
            .background(Brush.verticalGradient(colors))
            .border(BorderStroke(1.dp, if (highlighted) Color(0xFFFF4A4F) else Color(0xFF5A5456)), KrCard)
            .clickable(role = Role.Button, onClick = onClick),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center
    ) {
        Icon(painterResource(icon), null, tint = Color.White, modifier = Modifier.size(28.dp))
        Spacer(Modifier.width(14.dp))
        Text(text, color = Color.White, fontSize = 18.sp, fontWeight = FontWeight.Medium, maxLines = 1)
    }
}

@Composable
fun KraverBottomBar(selected: KraverTab, onSelect: (KraverTab) -> Unit, modifier: Modifier = Modifier) {
    Column(modifier = modifier.fillMaxWidth().background(Color.Black)) {
        Box(
            Modifier
                .fillMaxWidth()
                .height(1.dp)
                .background(Brush.horizontalGradient(listOf(Color.Transparent, Color(0xFF9C1016), Color.Transparent)))
        )
        Row(Modifier.fillMaxWidth().height(KraverBottomBarHeight - 1.dp)) {
            NavItem(R.drawable.ic_kr_home, R.string.kr_nav_home, selected == KraverTab.HOME, Modifier.weight(1f)) { onSelect(KraverTab.HOME) }
            NavItem(R.drawable.ic_history, R.string.kr_nav_log, selected == KraverTab.LOG, Modifier.weight(1f)) { onSelect(KraverTab.LOG) }
            NavItem(R.drawable.ic_settings, R.string.action_settings, selected == KraverTab.SETTINGS, Modifier.weight(1f)) { onSelect(KraverTab.SETTINGS) }
        }
    }
}

@Composable
private fun NavItem(@DrawableRes icon: Int, label: Int, selected: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val color = if (selected) KrRed else Color.White
    Column(
        modifier = modifier
            .fillMaxHeight()
            .selectable(selected = selected, role = Role.Tab, onClick = onClick),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center
    ) {
        Icon(painterResource(icon), null, tint = color, modifier = Modifier.size(28.dp))
        Spacer(Modifier.height(3.dp))
        Text(stringResource(label), color = color, fontSize = 13.sp, lineHeight = 16.sp, maxLines = 1)
    }
}
