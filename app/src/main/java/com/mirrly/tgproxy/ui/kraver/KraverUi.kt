/*
 * KR4V3R - third-party fork based on Mirrly TG Proxy source code.
 * Original project: R1Xern (Mirrly Dev). Licensed under GNU GPLv3 or later.
 */

package com.mirrly.tgproxy.ui.kraver

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.absoluteOffset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.min
import androidx.compose.ui.unit.sp
import com.mirrly.tgproxy.Brand
import com.mirrly.tgproxy.R
import com.mirrly.tgproxy.ui.ProxyUiState
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

val KrRed = Color(0xFFFF2020)
val KrLine = Color(0xFF7A3034)

/** Тот же цвет, но темнее: для красных заливок под белым текстом. */
fun Color.darken(factor: Float): Color = Color(red * factor, green * factor, blue * factor, alpha)

@Composable
fun KraverLogo(modifier: Modifier = Modifier) {
    Column(modifier = modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        Text(
            text = Brand.NAME,
            color = Color.White,
            fontSize = 27.sp,
            lineHeight = 29.sp,
            fontWeight = FontWeight.Black,
            fontStyle = FontStyle.Italic
        )
        Text(
            text = stringResource(R.string.kr_logo_sub),
            color = KrRed,
            fontSize = 10.sp,
            lineHeight = 13.sp,
            fontWeight = FontWeight.Bold,
            letterSpacing = 4.sp
        )
    }
}

// Центр и радиус кольца внутри kr_eclipse.webp (доли стороны изображения)
private const val RING_CX = 0.4944f
private const val RING_CY = 0.4904f
private const val SWIRL_SCALE = 1280f / 1254f

@Composable
fun KraverEclipse(
    state: ProxyUiState,
    modifier: Modifier = Modifier,
    animated: Boolean = true
) {
    val active = state == ProxyUiState.CONNECTED
    val busy = state == ProxyUiState.CONNECTING || state == ProxyUiState.DISCONNECTING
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

    BoxWithConstraints(modifier = modifier, contentAlignment = Alignment.Center) {
        val side: Dp = min(maxWidth, maxHeight)
        Box(
            modifier = Modifier
                .size(side)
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
                            radius = size.minDimension * (0.0022f + 0.0034f * seed) * (1f - 0.6f * life),
                            center = Offset(c.x + r * cos(a), c.y + r * sin(a)),
                            alpha = swirl * (1f - life) * 0.9f
                        )
                    }
                }
            }
            Box(
                modifier = Modifier
                    .align(Alignment.Center)
                    .absoluteOffset(x = side * (RING_CX - 0.5f), y = side * (RING_CY - 0.5f)),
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
