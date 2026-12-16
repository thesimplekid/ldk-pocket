package dev.ldkpocket

import androidx.compose.animation.*
import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.*
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.*
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.*
import java.time.*
import java.time.format.DateTimeFormatter
import uniffi.pocket.*

internal val Orange = Color(0xFFFF913D)
private val Coal = Color(0xFF191915)
internal val ink
    @Composable get() = MaterialTheme.colorScheme.onSurface
internal val muted
    @Composable get() = MaterialTheme.colorScheme.onSurfaceVariant
internal val well
    @Composable get() = MaterialTheme.colorScheme.surfaceContainer
internal val good
    @Composable get() = MaterialTheme.colorScheme.tertiary

private val DAY_FORMAT = DateTimeFormatter.ofPattern("MMM d, yyyy")
private val TIME_FORMAT = DateTimeFormatter.ofPattern("HH:mm")
private val SHORT_DATE_FORMAT = DateTimeFormatter.ofPattern("MMM d")
private val FULL_FORMAT = DateTimeFormatter.ofPattern("MMM d, yyyy HH:mm")

internal fun PaymentMethod.label(): String =
    when (this) {
        PaymentMethod.BOLT11 -> "BOLT11"
        PaymentMethod.BOLT12 -> "BOLT12"
        PaymentMethod.ONCHAIN -> "On-chain"
    }

internal fun PaymentStatus.label(): String =
    when (this) {
        PaymentStatus.PENDING -> "Pending"
        PaymentStatus.SUCCEEDED -> "Succeeded"
        PaymentStatus.FAILED -> "Failed"
        PaymentStatus.UNKNOWN -> "Unknown"
    }

@Composable
internal fun CheckboxRow(checked: Boolean, label: String, onToggle: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth()
            .heightIn(min = 48.dp)
            .toggleable(checked, role = Role.Checkbox, onValueChange = onToggle),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Checkbox(checked, null)
        Spacer(Modifier.width(12.dp))
        Text(label)
    }
}

@Composable
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
internal fun PocketTheme(dark: Boolean = isSystemInDarkTheme(), content: @Composable () -> Unit) {
    val bg = if (dark) Color(0xFF101110) else Color(0xFFFCFCFA)
    val fg = if (dark) Color(0xFFF7F7F3) else Color(0xFF181918)
    val secondary = if (dark) Color(0xFFADB1AA) else Color(0xFF636660)
    val base = if (dark) darkColorScheme() else lightColorScheme()
    val fill = if (dark) Color(0xFF212320) else Color(0xFFEFEFEB)
    MaterialTheme(
        motionScheme = MotionScheme.expressive(),
        colorScheme =
            base.copy(
                surface = bg,
                background = bg,
                onBackground = fg,
                onSurface = fg,
                onSurfaceVariant = secondary,
                surfaceContainer = fill,
                surfaceContainerHigh = fill,
                surfaceContainerHighest = fill,
                primary = if (dark) Color(0xFFFFAB67) else Color(0xFFA63E00),
                onPrimary = bg,
                secondaryContainer = fg,
                onSecondaryContainer = bg,
                outline = secondary.copy(alpha = .65f),
                outlineVariant = secondary.copy(alpha = .2f),
                tertiary = if (dark) Color(0xFF63D7A9) else Color(0xFF087750),
            ),
        content = { MotionPreferences(content) },
    )
}

// Original 24-unit line icons. Button semantics live on the parent touch target.
internal enum class Glyph(val path: String) {
    Bolt("M14 2 L4 14 H11 L10 22 L20 10 H13 Z"),
    Scan("M3 9 V4 H8 M16 4 H21 V9 M21 15 V20 H16 M8 20 H3 V15 M5 12 H19"),
    Lock("M5 10 H19 V21 H5 Z M8 10 V7 C8 1 16 1 16 7 V10 M12 14 V17"),
    Sliders("M3 7 H7 M11 7 H21 M3 17 H13 M17 17 H21 M7 5 H11 V9 H7 Z M13 15 H17 V19 H13 Z"),
    Send("M5 19 L19 5 M7 5 H19 V17"),
    Receive("M19 5 L5 19 M17 19 H5 V7"),
    Back("M20 12 H4 M11 5 L4 12 L11 19"),
    Next("M9 6 L15 12 L9 18"),
    Eye("M2 12 Q12 -3 22 12 Q12 27 2 12 Z M9 12 A3 3 0 1 0 15 12 A3 3 0 1 0 9 12"),
    Paste("M8 5 H4 V21 H20 V5 H16 M8 3 H16 V8 H8 Z M8 13 H16 M8 17 H13"),
    Image("M3 4 H21 V20 H3 Z M3 17 L9 11 L14 16 L17 13 L21 17 M15 8 H16"),
    Copy("M8 8 H21 V21 H8 Z M4 16 H3 V3 H16 V4"),
    Share("M5 12 L17 5 M5 12 L17 19 M3 10 H7 V14 H3 Z M16 3 H20 V7 H16 Z M16 17 H20 V21 H16 Z"),
    Warning("M12 5 V14 M12 18 V19"),
    Check("M4 12 L10 18 L20 6"),
    Delete("M2 12 L8 5 H22 V19 H8 Z M11 9 L17 15 M11 15 L17 9"),
    Close("M6 6 L18 18 M6 18 L18 6"),
    Chain("M9 14 L15 8 M11 7 L14 4 C20 -1 25 8 19 12 L16 15 M13 17 L10 20 C4 25 -1 16 5 12 L8 9"),
}

@Composable
internal fun Mark(icon: Glyph, size: Dp = 22.dp, color: Color = LocalContentColor.current) {
    val shape = remember(icon) { PathParser().parsePathString(icon.path).toPath() }
    Canvas(Modifier.size(size)) {
        scale(this.size.width / 24f, pivot = androidx.compose.ui.geometry.Offset.Zero) {
            drawPath(
                shape,
                color,
                style = Stroke(1.85f, cap = StrokeCap.Round, join = StrokeJoin.Round),
            )
        }
    }
}

@Composable
internal fun Brand() {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(9.dp),
    ) {
        Box(
            Modifier.size(32.dp).background(Orange, RoundedCornerShape(11.dp)),
            contentAlignment = Alignment.Center,
        ) {
            Mark(Glyph.Bolt, 22.dp, Coal)
        }
        Text("LDK Pocket", fontSize = 19.sp, fontWeight = FontWeight.Bold, letterSpacing = (-.5).sp)
    }
}

@Composable
internal fun Tool(label: String, icon: Glyph, enabled: Boolean = true, click: () -> Unit) {
    IconButton(click, Modifier.semantics { contentDescription = label }, enabled = enabled) {
        Mark(icon)
    }
}

@Composable
internal fun Primary(
    text: String,
    enabled: Boolean = true,
    icon: Glyph? = null,
    dark: Boolean = false,
    click: () -> Unit,
) {
    Button(
        click,
        Modifier.fillMaxWidth().heightIn(min = 56.dp),
        enabled = enabled,
        colors =
            ButtonDefaults.buttonColors(
                containerColor = if (dark) ink else Orange,
                contentColor = if (dark) MaterialTheme.colorScheme.surface else Coal,
            ),
        shape = RoundedCornerShape(18.dp),
        contentPadding = PaddingValues(12.dp),
    ) {
        if (icon != null) {
            Crossfade(icon, animationSpec = tween(PocketMotion.Fast), label = "Button icon") {
                Mark(it, 20.dp)
            }
            Spacer(Modifier.width(8.dp))
        }
        Text(text, fontWeight = FontWeight.Bold, fontSize = 16.sp, textAlign = TextAlign.Center)
    }
}

@Composable
internal fun Title(text: String, align: TextAlign = TextAlign.Start) {
    Text(
        text,
        Modifier.semantics { heading() },
        textAlign = align,
        fontSize = 28.sp,
        lineHeight = 34.sp,
        fontWeight = FontWeight.Bold,
        letterSpacing = (-.8).sp,
    )
}

@Composable
internal fun Hint(text: String) {
    Text(text, color = muted, style = MaterialTheme.typography.bodyMedium)
}

@Composable
internal fun Problem(text: String) {
    if (text.isNotBlank())
        Text(
            text,
            Modifier.fillMaxWidth()
                .semantics { liveRegion = LiveRegionMode.Polite }
                .background(MaterialTheme.colorScheme.errorContainer, RoundedCornerShape(16.dp))
                .padding(16.dp),
            color = MaterialTheme.colorScheme.onErrorContainer,
        )
}

@Composable
internal fun Section(text: String) {
    Text(
        text,
        Modifier.padding(top = 8.dp).semantics { heading() },
        fontWeight = FontWeight.SemiBold,
        fontSize = 18.sp,
    )
}

@Composable
internal fun Figure(value: String, large: Boolean = true) {
    Text(
        value,
        Modifier.fillMaxWidth(),
        fontWeight = FontWeight.Bold,
        letterSpacing = (-1).sp,
        textAlign = TextAlign.Center,
        fontSize =
            when {
                !large -> 28.sp
                value.length > 14 -> 26.sp
                value.length > 10 -> 34.sp
                else -> 46.sp
            },
        lineHeight = if (large) 54.sp else 36.sp,
    )
}

@Composable
internal fun Layout(
    screen: Any,
    busy: Boolean = false,
    error: String = "",
    dismiss: () -> Unit = {},
    content: @Composable ColumnScope.() -> Unit,
) {
    Surface(Modifier.fillMaxSize()) {
        BoxWithConstraints(
            Modifier.safeDrawingPadding().imePadding(),
            contentAlignment = Alignment.TopCenter,
        ) {
            val viewportHeight = maxHeight
            key(screen) {
                val scroll = rememberScrollState()
                Column(
                    Modifier.widthIn(max = 520.dp)
                        .fillMaxWidth()
                        .pageEntrance(screen)
                        .verticalScroll(scroll)
                        .heightIn(min = viewportHeight)
                        .padding(horizontal = 22.dp, vertical = 14.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    content()
                    Spacer(Modifier.height(12.dp))
                }
            }
            if (busy)
                LinearProgressIndicator(
                    Modifier.fillMaxWidth().align(Alignment.TopCenter),
                    color = Orange,
                )
            if (error.isNotEmpty())
                Snackbar(
                    Modifier.align(Alignment.BottomCenter).widthIn(max = 520.dp).padding(12.dp),
                    containerColor = MaterialTheme.colorScheme.errorContainer,
                    contentColor = MaterialTheme.colorScheme.onErrorContainer,
                    dismissAction = { Tool("Dismiss", Glyph.Close, click = dismiss) },
                ) {
                    Text(error, Modifier.semantics { liveRegion = LiveRegionMode.Polite })
                }
        }
    }
}

@Composable
internal fun Top(back: (() -> Unit)?, lock: (() -> Unit)?, settings: (() -> Unit)? = null) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        if (back == null) Brand() else Tool("Back to wallet", Glyph.Back, click = back)
        Spacer(Modifier.weight(1f))
        if (settings != null) Tool("Settings", Glyph.Sliders, click = settings)
        if (lock != null) Tool("Lock", Glyph.Lock, click = lock)
    }
}

@Composable
private fun BalanceFigure(hidden: Boolean, value: String?, large: Boolean = true) {
    val alpha by
        animateFloatAsState(
            if (hidden) 0f else 1f,
            animationSpec =
                if (hidden || LocalReducedMotion.current) snap() else tween(PocketMotion.Details),
            label = "Reveal balance",
        )
    if (hidden) Figure("••••••", large)
    else Box(Modifier.graphicsLayer { this.alpha = alpha }) { Figure(value ?: "—", large) }
}

@Composable
internal fun Home(
    b: Balances?,
    tor: Boolean,
    pay: Boolean,
    items: List<ActivityItem>,
    hidden: Boolean,
    busy: Boolean,
    now: Long,
    toggle: () -> Unit,
    scan: () -> Unit,
    open: (Page) -> Unit,
    edit: (String, String) -> Unit,
) {
    Column(
        Modifier.fillMaxWidth().padding(vertical = 12.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Row(
            Modifier.background(well, CircleShape).padding(horizontal = 13.dp, vertical = 7.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.size(7.dp).background(if (b != null) good else muted, CircleShape))
            Spacer(Modifier.width(8.dp))
            Text(
                if (b == null) "Balance unavailable"
                else
                    b.network.replaceFirstChar { it.uppercase() } +
                        "  ·  " +
                        if (tor) "Tor" else "Direct TLS",
                fontSize = 13.sp,
                fontWeight = FontWeight.Medium,
            )
        }
        Spacer(Modifier.height(20.dp))
        Column(
            Modifier.fillMaxWidth()
                .clip(RoundedCornerShape(18.dp))
                .clickable(
                    onClickLabel = if (hidden) "Show amounts" else "Hide amounts",
                    onClick = toggle,
                ),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(7.dp),
            ) {
                Mark(Glyph.Bolt, 17.dp, MaterialTheme.colorScheme.primary)
                Hint("Lightning · claimable")
                Mark(Glyph.Eye, 17.dp, muted)
            }
            BalanceFigure(hidden, b?.lightning)
            Spacer(Modifier.height(16.dp))
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(7.dp),
            ) {
                Mark(Glyph.Chain, 16.dp, muted)
                Hint("On-chain · spendable")
            }
            BalanceFigure(hidden, b?.onchain, false)
        }
    }
    if (pay) {
        BoxWithConstraints {
            // Reserve the scanner and gaps, then enough room for both labels before adding arrows.
            val buttonWidth = (maxWidth - 72.dp) / 2
            val label =
                MaterialTheme.typography.labelLarge.copy(
                    fontSize = 16.sp,
                    fontWeight = FontWeight.Bold,
                )
            val labelWidth = rememberTextMeasurer().measure("Receive", label).size.width
            val showArrows = buttonWidth >= 56.dp + with(LocalDensity.current) { labelWidth.toDp() }
            Row(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(Modifier.weight(1f)) {
                    Primary("Receive", !busy, if (showArrows) Glyph.Receive else null, true) {
                        open(Page.RECEIVE)
                    }
                }
                FilledIconButton(
                    onClick = scan,
                    modifier =
                        Modifier.size(56.dp).semantics {
                            contentDescription = "Scan payment QR code"
                        },
                    enabled = !busy,
                    shape = RoundedCornerShape(18.dp),
                    colors =
                        IconButtonDefaults.filledIconButtonColors(
                            containerColor = well,
                            contentColor = ink,
                        ),
                ) {
                    Mark(Glyph.Scan, 26.dp)
                }
                Box(Modifier.weight(1f)) {
                    Primary("Send", !busy, if (showArrows) Glyph.Send else null) { open(Page.SEND) }
                }
            }
        }
        Row(
            Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text("Recent activity", fontSize = 18.sp, fontWeight = FontWeight.Bold)
            TextButton({ open(Page.HISTORY) }, enabled = !busy) {
                Text("View all")
                Mark(Glyph.Next, 16.dp)
            }
        }
        ActivityList(items.take(4), hidden, now, false, edit)
    } else Hint("Balance-only connection. Manage your connection in Settings.")
}

@Composable
private fun ColumnScope.PaymentStatusContent(
    title: String,
    value: String?,
    method: PaymentMethod?,
    hint: String?,
    icon: @Composable () -> Unit,
) {
    Spacer(Modifier.weight(1f))
    Column(
        Modifier.fillMaxWidth().padding(vertical = 24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        icon()
        Title(title, TextAlign.Center)
        if (value != null) Figure(value)
        if (method != null) Hint(method.label())
        if (hint != null)
            Text(
                hint,
                color = muted,
                textAlign = TextAlign.Center,
                style = MaterialTheme.typography.bodyMedium,
            )
    }
    Spacer(Modifier.weight(1f))
}

@Composable
internal fun ColumnScope.PaymentProgress(
    title: String,
    value: String?,
    method: PaymentMethod?,
    hint: String? = null,
) {
    PaymentStatusContent(title, value, method, hint) { StatusIcon(PaymentStatus.PENDING) }
}

// A history update may arrive before the wallet has matched the receipt.
internal fun outcomeStatus(
    row: ActivityItem?,
    issue: SendIssue?,
    confirmed: Boolean,
): PaymentStatus {
    if (confirmed) return PaymentStatus.SUCCEEDED
    return when (val status = row?.status ?: issue?.status) {
        PaymentStatus.FAILED,
        PaymentStatus.UNKNOWN -> status
        else -> PaymentStatus.PENDING
    }
}

@Composable
private fun StatusIcon(status: PaymentStatus) {
    val reduced = LocalReducedMotion.current
    val colors = MaterialTheme.colorScheme
    AnimatedContent(
        targetState = status,
        modifier = Modifier.size(88.dp),
        transitionSpec = {
            val enter =
                when {
                    reduced || targetState == PaymentStatus.UNKNOWN -> EnterTransition.None
                    targetState == PaymentStatus.SUCCEEDED -> fadeIn(tween(PocketMotion.Fast))
                    else -> fadeIn(tween(PocketMotion.Details))
                }
            val exit =
                if (reduced || targetState == PaymentStatus.UNKNOWN) ExitTransition.None
                else fadeOut(tween(PocketMotion.Fast))
            enter togetherWith exit
        },
        label = "Payment status",
    ) { state ->
        val background =
            when (state) {
                PaymentStatus.SUCCEEDED -> good
                PaymentStatus.FAILED -> colors.error
                PaymentStatus.UNKNOWN -> Color(0xFFFFC14D)
                PaymentStatus.PENDING -> if (reduced) well else Color.Transparent
            }
        val scale =
            remember(state, reduced) {
                Animatable(if (!reduced && state == PaymentStatus.SUCCEEDED) .7f else 1f)
            }
        LaunchedEffect(scale) {
            if (scale.value != 1f) scale.animateTo(1f, tween(PocketMotion.Confirm))
        }
        Box(
            Modifier.size(88.dp)
                .graphicsLayer {
                    scaleX = scale.value
                    scaleY = scale.value
                }
                .background(background, CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            when (state) {
                PaymentStatus.SUCCEEDED -> Mark(Glyph.Check, 48.dp, colors.surface)
                PaymentStatus.FAILED -> Mark(Glyph.Close, 52.dp, colors.onError)
                PaymentStatus.UNKNOWN -> Mark(Glyph.Warning, 46.dp, Coal)
                PaymentStatus.PENDING -> {
                    if (!reduced)
                        CircularProgressIndicator(
                            modifier = Modifier.fillMaxSize(),
                            color = Orange,
                            strokeWidth = 5.dp,
                            trackColor = well,
                        )
                    Mark(Glyph.Send, 36.dp)
                }
            }
        }
    }
}

@Composable
internal fun ColumnScope.TrackScreen(
    row: ActivityItem?,
    issue: SendIssue?,
    hidden: Boolean,
    busy: Boolean,
    home: () -> Unit,
    confirmed: Boolean = false,
) {
    val status = outcomeStatus(row, issue, confirmed)
    val reason = issue?.takeIf { it.status == status }?.reason
    val title =
        when (status) {
            PaymentStatus.SUCCEEDED ->
                if (row?.outgoing == true) "Payment sent" else "Payment received"
            PaymentStatus.FAILED -> "Payment failed"
            PaymentStatus.UNKNOWN -> "Payment status unknown"
            PaymentStatus.PENDING ->
                if (row?.status == status) "Payment pending" else "Checking payment"
        }
    val message =
        when (status) {
            PaymentStatus.SUCCEEDED -> "Confirmed"
            PaymentStatus.FAILED -> reason ?: "The node reported that this payment failed."
            PaymentStatus.UNKNOWN -> {
                val detail = reason ?: "This payment may have gone through."
                "$detail Check your node before sending again."
            }
            PaymentStatus.PENDING ->
                "You can follow this payment in Activity. Pocket won’t send it again."
        }
    PaymentStatusContent(
        title,
        if (hidden) "••••••" else row?.value ?: issue?.value,
        row?.method ?: issue?.method,
        message,
    ) {
        StatusIcon(status)
    }
    Primary("Back home", !busy, click = home)
}

@Composable
internal fun ActivityList(
    items: List<ActivityItem>,
    hidden: Boolean,
    now: Long,
    group: Boolean,
    edit: (String, String) -> Unit,
) {
    if (items.isEmpty()) Hint("Payments made or received with Pocket will appear here.")
    val zone = ZoneId.systemDefault()
    fun date(time: Long) = Instant.ofEpochSecond(time).atZone(zone)
    val today = date(now).toLocalDate()
    items
        .groupBy { date(it.timestamp.toLong()).toLocalDate() }
        .forEach { (day, rows) ->
            if (group)
                Section(
                    when (day) {
                        today -> "Today"
                        today.minusDays(1) -> "Yesterday"
                        else -> day.format(DAY_FORMAT)
                    }
                )
            rows.forEach { row ->
                key(row.id) {
                    var expanded by remember { mutableStateOf(false) }
                    val positive = !row.outgoing && row.status == PaymentStatus.SUCCEEDED
                    val elapsed = (now - row.timestamp.toLong()).coerceAtLeast(0)
                    val time =
                        when {
                            group -> date(row.timestamp.toLong()).format(TIME_FORMAT)
                            elapsed < 60 -> "Just now"
                            elapsed < 3600 -> "${elapsed / 60} min ago"
                            elapsed < 86400 -> "${elapsed / 3600} hr ago"
                            else -> date(row.timestamp.toLong()).format(SHORT_DATE_FORMAT)
                        }
                    val methodLabel = row.method.label()
                    val statusLabel = row.status.label()
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable {
                            expanded = !expanded
                        },
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        Box(
                            Modifier.size(40.dp)
                                .background(
                                    if (positive) good.copy(alpha = .12f) else well,
                                    CircleShape,
                                ),
                            contentAlignment = Alignment.Center,
                        ) {
                            Mark(
                                if (row.outgoing) Glyph.Send else Glyph.Receive,
                                19.dp,
                                if (positive) good else ink,
                            )
                        }
                        Column(Modifier.weight(1f)) {
                            Text(
                                when {
                                    row.status != PaymentStatus.SUCCEEDED ->
                                        if (row.outgoing) "Outgoing $methodLabel"
                                        else "Incoming $methodLabel"
                                    row.outgoing -> "$methodLabel sent"
                                    else -> "$methodLabel received"
                                },
                                fontWeight = FontWeight.SemiBold,
                            )
                            Text(
                                if (row.status == PaymentStatus.SUCCEEDED) time
                                else "$statusLabel · $time",
                                fontSize = 13.sp,
                                color =
                                    when (row.status) {
                                        PaymentStatus.FAILED,
                                        PaymentStatus.UNKNOWN -> MaterialTheme.colorScheme.error
                                        PaymentStatus.PENDING -> MaterialTheme.colorScheme.primary
                                        PaymentStatus.SUCCEEDED -> muted
                                    },
                            )
                        }
                        Text(
                            if (hidden) "••••"
                            else if (row.status != PaymentStatus.SUCCEEDED) row.value
                            else (if (row.outgoing) "−" else "+") + row.value,
                            fontWeight = FontWeight.SemiBold,
                            color = if (positive) good else ink,
                            modifier = Modifier.widthIn(max = 155.dp),
                        )
                    }
                    Details(expanded) {
                        Column(
                            Modifier.fillMaxWidth()
                                .background(well, RoundedCornerShape(16.dp))
                                .padding(16.dp),
                            verticalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            Text(
                                statusLabel +
                                    " · " +
                                    date(row.timestamp.toLong()).format(FULL_FORMAT)
                            )
                            if (row.status == PaymentStatus.UNKNOWN)
                                Problem(
                                    "The node may have paid. Check its payment status before sending again."
                                )
                            if (hidden) Hint("Show amounts on the home screen to view details.")
                            else {
                                Hint("Reference")
                                SelectionContainer {
                                    Text(row.reference, style = MaterialTheme.typography.bodySmall)
                                }
                                var note by remember(row.note) { mutableStateOf(row.note) }
                                Field("Private note", note) { note = it }
                                TextButton({
                                    edit(row.id, note)
                                    expanded = false
                                }) {
                                    Text("Save note")
                                }
                            }
                        }
                    }
                }
            }
        }
}

@Composable
internal fun Welcome(busy: Boolean, scan: () -> Unit, manual: () -> Unit) {
    Spacer(Modifier.height(42.dp))
    Box(
        Modifier.size(86.dp).background(Orange, RoundedCornerShape(28.dp)),
        contentAlignment = Alignment.Center,
    ) {
        Mark(Glyph.Bolt, 58.dp, Coal)
    }
    Spacer(Modifier.height(12.dp))
    Title("Connect your node")
    Hint("Send and receive bitcoin using your LDK Server. Your bitcoin keys stay on the node.")
    Spacer(Modifier.height(10.dp))
    Primary("Scan pairing code", !busy, Glyph.Scan, click = scan)
    TextButton(manual, Modifier.fillMaxWidth(), enabled = !busy) { Text("Enter details manually") }
    HorizontalDivider()
    Hint(
        "Only scan a code you trust. Use a separate device credential. Never enter an admin token."
    )
}

@Composable
internal fun Locked(busy: Boolean, unlock: () -> Unit) {
    Column(
        Modifier.fillMaxWidth().padding(top = 90.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(20.dp),
    ) {
        Box(
            Modifier.size(80.dp).background(well, CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            Mark(Glyph.Lock, 34.dp)
        }
        Title("Wallet locked")
        Hint("Use your device screen lock or biometrics.")
        Primary("Unlock", !busy, click = unlock)
    }
}

@Composable
internal fun ConnectionPanel(
    server: String,
    tor: Boolean,
    network: String?,
    busy: Boolean,
    refresh: () -> Unit,
    rotate: () -> Unit,
    disconnect: () -> Unit,
) {
    Section("Connection")
    Detail(if (tor) "Embedded Tor" else "Direct TLS", server)
    network?.let { Hint(it) }
    TextButton(refresh, enabled = !busy) { Text("Refresh balances") }
    TextButton(rotate, enabled = !busy) { Text("Replace TLS certificate") }
    HorizontalDivider()
    TextButton(disconnect, enabled = !busy) {
        Text("Disconnect", color = MaterialTheme.colorScheme.error)
    }
}
