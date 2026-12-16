package dev.ldkpocket

import android.database.ContentObserver
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import androidx.activity.BackEventCompat
import androidx.activity.compose.PredictiveBackHandler
import androidx.compose.animation.*
import androidx.compose.animation.core.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch

internal object PocketMotion {
    const val Fast = 100
    const val Details = 180
    const val Confirm = 220
    const val Copied = 1500L
}

// Finite animations already follow Compose's duration scale. Read the Android
// setting once per theme for gesture previews and indefinite progress indicators.
internal val LocalReducedMotion = compositionLocalOf { false }

@Composable
internal fun MotionPreferences(content: @Composable () -> Unit) {
    val resolver = LocalContext.current.contentResolver
    val setting = Settings.Global.ANIMATOR_DURATION_SCALE
    fun disabled() = Settings.Global.getFloat(resolver, setting, 1f) == 0f
    var reduced by remember(resolver) { mutableStateOf(disabled()) }
    DisposableEffect(resolver) {
        val observer =
            object : ContentObserver(Handler(Looper.getMainLooper())) {
                override fun onChange(selfChange: Boolean) {
                    reduced = disabled()
                }
            }
        resolver.registerContentObserver(Settings.Global.getUriFor(setting), false, observer)
        onDispose { resolver.unregisterContentObserver(observer) }
    }
    CompositionLocalProvider(LocalReducedMotion provides reduced, content = content)
}

@Composable
internal fun Details(visible: Boolean, content: @Composable ColumnScope.() -> Unit) {
    if (LocalReducedMotion.current) {
        if (visible) Column(verticalArrangement = Arrangement.spacedBy(10.dp), content = content)
        return
    }
    AnimatedVisibility(
        visible,
        enter = expandVertically(tween(PocketMotion.Details)) + fadeIn(tween(PocketMotion.Details)),
        exit = shrinkVertically(tween(PocketMotion.Details)) + fadeOut(tween(PocketMotion.Fast)),
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(10.dp), content = content)
    }
}

// Only the incoming destination is composed. Never retain outgoing wallet data for a fade.
@Composable
internal fun Modifier.pageEntrance(screen: Any): Modifier {
    if (
        screen !in listOf(Page.RECEIVE, Page.SETTINGS, Page.AMOUNT, Page.HISTORY) ||
            LocalReducedMotion.current
    )
        return this
    val progress = remember(screen) { Animatable(0f) }
    LaunchedEffect(screen) { progress.animateTo(1f, tween(PocketMotion.Details)) }
    val distance = if (LocalLayoutDirection.current == LayoutDirection.Ltr) 24.dp else (-24).dp
    return graphicsLayer {
        alpha = progress.value
        translationX = (1f - progress.value) * distance.toPx()
    }
}

@Composable
internal fun WalletNavigation(
    page: Page,
    backBlocked: Boolean,
    home: () -> Unit,
    preview: @Composable () -> Unit,
    content: @Composable () -> Unit,
) {
    val canPreview = !LocalReducedMotion.current && page != Page.CODE && page != Page.REVIEW
    val progress = remember(page) { Animatable(0f) }
    val scope = rememberCoroutineScope()
    val blocked by rememberUpdatedState(backBlocked)
    PredictiveBackHandler(enabled = page != Page.HOME && page != Page.SEND) { events ->
        try {
            events.collect { event ->
                if (canPreview && !blocked) {
                    val sign = if (event.swipeEdge == BackEventCompat.EDGE_LEFT) 1f else -1f
                    progress.snapTo(sign * event.progress)
                }
            }
            if (!blocked) home()
        } finally {
            if (progress.value != 0f)
                scope.launch { progress.animateTo(0f, tween(PocketMotion.Details)) }
        }
    }
    Box(Modifier.fillMaxSize()) {
        val previewing by remember(progress) { derivedStateOf { progress.value != 0f } }
        if (previewing) Box(Modifier.clearAndSetSemantics {}) { preview() }
        Box(
            Modifier.graphicsLayer {
                val fraction = kotlin.math.abs(progress.value)
                translationX = size.width * progress.value * .22f
                scaleX = 1f - .08f * fraction
                scaleY = scaleX
                clip = fraction > 0f
                shape = RoundedCornerShape(24.dp * fraction)
            }
        ) {
            content()
        }
    }
}
