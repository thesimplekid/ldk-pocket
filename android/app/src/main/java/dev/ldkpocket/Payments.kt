package dev.ldkpocket

import android.Manifest
import android.content.*
import android.graphics.Bitmap
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.*
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.google.zxing.*
import com.google.zxing.qrcode.QRCodeWriter
import kotlinx.coroutines.*
import uniffi.pocket.*

internal enum class Page {
    HOME,
    SEND,
    AMOUNT,
    REVIEW,
    RECEIVE,
    CODE,
    HISTORY,
    SETTINGS,
    TRACK,
    SUCCESS,
}

@Composable
internal fun Field(label: String, value: String, update: (String) -> Unit) {
    OutlinedTextField(
        value,
        update,
        Modifier.fillMaxWidth(),
        label = { Text(label) },
        shape = RoundedCornerShape(16.dp),
        maxLines = 3,
    )
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun <T> Options(items: List<Pair<T, String>>, selected: T, select: (T) -> Unit) {
    FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        items.forEach { (item, title) ->
            FilterChip(
                selected == item,
                { select(item) },
                label = { Text(title) },
                shape = RoundedCornerShape(16.dp),
            )
        }
    }
}

@Composable
internal fun SendBody(
    initial: String,
    busy: Boolean,
    problem: String,
    close: () -> Unit,
    scan: () -> Unit,
    paste: () -> String,
    image: () -> Unit,
    inspect: (String) -> Unit,
) {
    var input by remember(initial) { mutableStateOf(initial) }
    Column(
        Modifier.fillMaxWidth().padding(horizontal = 22.dp, vertical = 16.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Row(
            Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Title("Send")
            Tool("Close", Glyph.Close, !busy, close)
        }
        Field("Invoice, offer, address or URI", input) { input = it }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceEvenly) {
            listOf(Glyph.Scan to "Scan", Glyph.Paste to "Paste", Glyph.Image to "Image").forEach {
                (icon, name) ->
                Column(
                    Modifier.weight(1f)
                        .clip(RoundedCornerShape(16.dp))
                        .clickable(enabled = !busy) {
                            when (icon) {
                                Glyph.Scan -> scan()
                                Glyph.Paste -> {
                                    input = paste()
                                }
                                else -> image()
                            }
                        }
                        .padding(6.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Box(
                        Modifier.size(54.dp).background(well, RoundedCornerShape(18.dp)),
                        contentAlignment = Alignment.Center,
                    ) {
                        Mark(icon)
                    }
                    Text(name, fontWeight = FontWeight.Medium, fontSize = 14.sp)
                }
            }
        }
        Problem(problem)
        Primary(if (busy) "Checking request…" else "Continue", !busy && input.isNotBlank()) {
            inspect(input)
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun SendSheet(
    activity: MainActivity,
    initial: String,
    busy: Boolean,
    error: String,
    startWithScan: Boolean,
    close: () -> Unit,
    inspect: (String) -> Unit,
) {
    var scan by remember { mutableStateOf(false) }
    var warning by remember { mutableStateOf("") }
    var scanned by remember(initial) { mutableStateOf(initial) }
    val camera =
        rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {
            scan = it
            if (!it) warning = "Camera access declined. Paste a request instead."
        }
    fun requestScan() {
        warning = ""
        activity.beginExternalFlow()
        camera.launch(Manifest.permission.CAMERA)
    }
    LaunchedEffect(Unit) {
        if (startWithScan) requestScan()
    }
    ModalBottomSheet(
        onDismissRequest = { if (!busy) close() },
        sheetState =
            rememberBottomSheetState(
                initialValue = SheetValue.Hidden,
                enabledValues = setOf(SheetValue.Hidden, SheetValue.Expanded),
            ),
        containerColor = MaterialTheme.colorScheme.surface,
    ) {
        Column(Modifier.widthIn(max = 520.dp).imePadding().verticalScroll(rememberScrollState())) {
            if (scan) {
                Scanner(
                    activity,
                    {
                        scan = false
                        warning = "Camera unavailable."
                    },
                ) {
                    scanned = it
                    scan = false
                    warning = ""
                }
                TextButton({ scan = false }) { Text("Cancel scanning") }
            } else
                SendBody(
                    scanned,
                    busy,
                    warning.ifEmpty { error },
                    close,
                    ::requestScan,
                    {
                        val clip =
                            activity.getSystemService(ClipboardManager::class.java).primaryClip
                        val text =
                            if (clip != null && clip.itemCount > 0)
                                clip.getItemAt(0).text?.toString().orEmpty()
                            else ""
                        warning = if (text.isBlank()) "No payment text on the clipboard." else ""
                        text
                    },
                    activity::chooseImage,
                ) {
                    warning = ""
                    inspect(it)
                }
        }
    }
}

@Composable
private fun Keypad(
    value: String,
    plain: Boolean = false,
    enabled: Boolean = true,
    update: (String) -> Unit,
) {
    val compact = plain && LocalDensity.current.fontScale > 1.15f
    val fill = if (plain) Color.Transparent else well
    val view = LocalView.current
    Column(verticalArrangement = Arrangement.spacedBy(if (compact) 0.dp else 6.dp)) {
        for (keys in listOf("123", "456", "789", "C0<")) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (key in keys) {
                    TextButton(
                        {
                            view.performHapticFeedback(
                                android.view.HapticFeedbackConstants.KEYBOARD_TAP
                            )
                            update(
                                when (key) {
                                    'C' -> ""
                                    '<' -> value.dropLast(1)
                                    else -> (value + key).trimStart('0')
                                }
                            )
                        },
                        Modifier.weight(1f)
                            .heightIn(min = if (compact) 50.dp else 56.dp)
                            .semantics {
                                if (key == '<') contentDescription = "Delete digit"
                                if (key == 'C') contentDescription = "Clear amount"
                            },
                        contentPadding =
                            if (compact) PaddingValues(0.dp)
                            else ButtonDefaults.TextButtonContentPadding,
                        shape = RoundedCornerShape(18.dp),
                        colors =
                            ButtonDefaults.textButtonColors(
                                containerColor = fill,
                                disabledContainerColor = fill,
                            ),
                        enabled = enabled && (!key.isDigit() || value.length < 16),
                    ) {
                        if (key == '<') Mark(Glyph.Delete, color = ink)
                        else
                            Text(
                                key.toString(),
                                color = if (key.isDigit() && value.length >= 16) muted else ink,
                                fontSize = if (plain) 28.sp else 23.sp,
                                fontWeight = if (plain) FontWeight.Normal else FontWeight.Medium,
                            )
                    }
                }
            }
        }
    }
}

@Composable
internal fun AmountForm(
    hint: PaymentHint,
    settings: Preferences,
    busy: Boolean,
    review: (String, String, String, UInt) -> Unit,
) {
    var amount by remember { mutableStateOf("") }
    var fee by remember { mutableStateOf(settings.maxFee) }
    var priority by remember { mutableStateOf(6u) }
    var note by remember { mutableStateOf("") }
    var extra by remember { mutableStateOf(false) }
    val onchain = hint.method == PaymentMethod.ONCHAIN
    Title("Send via ${hint.method.label()}")
    Figure(hint.value ?: "₿" + amount.ifEmpty { "0" })
    if (hint.value == null) Keypad(amount) { amount = it }
    else Hint("Amount set by the payment request.")
    if (onchain && settings.backend.isNotEmpty()) {
        Hint("On-chain priority")
        Options(listOf(24u to "Slow", 6u to "Normal", 1u to "Fast"), priority) { priority = it }
    }
    TextButton({ extra = !extra }) {
        Text(
            if (extra) "Hide details"
            else if (onchain) "Add private note" else "Fee limit & private note"
        )
    }
    Details(extra) {
        if (!onchain) Field("Maximum Lightning fee in ₿", fee) { fee = it }
        Field("Private note", note) { note = it }
    }
    Primary("Review payment", !busy && (hint.value != null || amount.isNotEmpty())) {
        review(amount, fee, note, priority)
    }
}

@Composable
internal fun Detail(label: String, value: String) {
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Hint(label)
        SelectionContainer { Text(value, fontWeight = FontWeight.Medium) }
    }
}

@Composable
internal fun ReviewScreen(summary: Summary, busy: Boolean, confirm: () -> Unit) {
    Title("Confirm payment")
    Figure(summary.value)
    HorizontalDivider()
    Detail("Payment method", summary.method.label() + " · " + summary.network)
    Detail("Fee", summary.fee)
    if (summary.description.isNotBlank()) Detail("Description", summary.description)
    Detail("Destination", summary.destination)
    Primary("Pay ${summary.value}", !busy, Glyph.Send, click = confirm)
}

private data class ReceiveMethod(
    val mode: ReceiveMode,
    val title: String,
    val detail: String,
    val icon: Glyph,
)

private val receiveMethods =
    listOf(
        ReceiveMethod(
            ReceiveMode.UNIFIED,
            "Lightning",
            "BOLT11 and BOLT12 in one QR code",
            Glyph.Bolt,
        ),
        ReceiveMethod(
            ReceiveMode.INVOICE,
            "BOLT11 invoice",
            "Single-use invoice · 1 hour",
            Glyph.Bolt,
        ),
        ReceiveMethod(ReceiveMode.OFFER, "BOLT12 offer", "Lightning offer · 24 hours", Glyph.Bolt),
        ReceiveMethod(
            ReceiveMode.PERSONAL,
            "Personal offer",
            "Reusable BOLT12 offer for any amount",
            Glyph.Repeat,
        ),
        ReceiveMethod(
            ReceiveMode.ADDRESS,
            "On-chain",
            "Generate a new Bitcoin address",
            Glyph.Chain,
        ),
    )

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ReceiveMethodSheet(
    selected: ReceiveMethod,
    dismiss: () -> Unit,
    choose: (ReceiveMethod) -> Unit,
) {
    ModalBottomSheet(
        onDismissRequest = dismiss,
        sheetState =
            rememberBottomSheetState(
                initialValue = SheetValue.Hidden,
                enabledValues = setOf(SheetValue.Hidden, SheetValue.Expanded),
            ),
        containerColor = MaterialTheme.colorScheme.surface,
    ) {
        Column(
            Modifier.fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp)
                .padding(bottom = 20.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Title("Receive with")
            Column(Modifier.selectableGroup()) {
                receiveMethods.forEach { method ->
                    val chosen = method == selected
                    Row(
                        Modifier.fillMaxWidth()
                            .clip(RoundedCornerShape(18.dp))
                            .background(if (chosen) well else Color.Transparent)
                            .selectable(chosen, role = Role.RadioButton) { choose(method) }
                            .padding(horizontal = 14.dp, vertical = 14.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(14.dp),
                    ) {
                        Mark(
                            method.icon,
                            color = if (chosen) MaterialTheme.colorScheme.primary else ink,
                        )
                        Column(Modifier.weight(1f)) {
                            Text(method.title, fontWeight = FontWeight.SemiBold)
                            Hint(method.detail)
                        }
                        if (chosen) Mark(Glyph.Check, color = MaterialTheme.colorScheme.primary)
                    }
                }
            }
        }
    }
}

@Composable
internal fun ColumnScope.ReceiveForm(
    settings: Preferences,
    busy: Boolean,
    last: () -> Unit,
    create: (ReceiveMode, String, String, String) -> Unit,
) {
    var method by remember {
        mutableStateOf(receiveMethods.single { it.mode == ReceiveMode.UNIFIED })
    }
    var choosing by remember { mutableStateOf(false) }
    val mode = method.mode
    val personal = mode == ReceiveMode.PERSONAL
    var amount by remember { mutableStateOf("") }
    var description by remember { mutableStateOf("") }
    var note by remember { mutableStateOf("") }
    var more by remember { mutableStateOf(false) }
    Row(
        Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Title("Receive")
        TextButton(last, enabled = !busy) { Text("Last request") }
    }
    Spacer(Modifier.weight(1f))
    Column(
        Modifier.fillMaxWidth(),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        FilledTonalButton(
            onClick = { choosing = true },
            enabled = !busy,
            colors =
                ButtonDefaults.filledTonalButtonColors(containerColor = well, contentColor = ink),
            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 10.dp),
            modifier = Modifier.semantics { contentDescription = "Receive with ${method.title}" },
        ) {
            Mark(method.icon, 18.dp, MaterialTheme.colorScheme.primary)
            Spacer(Modifier.width(8.dp))
            Text(method.title, fontWeight = FontWeight.SemiBold)
            Spacer(Modifier.width(6.dp))
            Mark(Glyph.Down, 18.dp, muted)
        }
        if (personal || amount.isEmpty())
            Text(
                "Any amount",
                fontSize = 36.sp,
                lineHeight = 42.sp,
                fontWeight = FontWeight.Bold,
                letterSpacing = (-1).sp,
                textAlign = TextAlign.Center,
            )
        else Figure("₿$amount")
        if (personal) {
            Hint("Share this reusable BOLT12 offer to receive any amount.")
        } else {
            TextButton({ more = !more }, enabled = !busy) {
                Mark(Glyph.Edit, 17.dp)
                Spacer(Modifier.width(7.dp))
                Text(
                    if (more) "Hide details"
                    else if (
                        note.isNotEmpty() ||
                            (mode != ReceiveMode.ADDRESS && description.isNotEmpty())
                    )
                        "Edit details"
                    else "Add details"
                )
            }
            Details(more) {
                if (mode != ReceiveMode.ADDRESS)
                    Field("Description visible to payer", description) { description = it }
                Field("Private note", note) { note = it }
            }
        }
    }
    Spacer(Modifier.weight(1f))
    if (!personal) Keypad(amount, plain = true, enabled = !busy) { amount = it }
    if (settings.backend.isBlank() && mode == ReceiveMode.ADDRESS)
        Hint("Connect a chain server in Settings to track on-chain receipts.")
    Primary(if (personal) "Show personal offer" else "Create request", !busy) {
        create(mode, amount, if (mode == ReceiveMode.ADDRESS) "" else description, note)
    }
    if (choosing)
        ReceiveMethodSheet(method, { choosing = false }) {
            method = it
            choosing = false
        }
}

internal fun qrBitmap(text: String): Bitmap? =
    runCatching {
            val matrix = QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, 900, 900)
            val pixels =
                IntArray(900 * 900) {
                    if (matrix[it % 900, it / 900]) android.graphics.Color.BLACK
                    else android.graphics.Color.WHITE
                }
            Bitmap.createBitmap(pixels, 900, 900, Bitmap.Config.ARGB_8888)
        }
        .getOrNull()

@Composable
internal fun CodeScreen(
    codes: List<PaymentCode>,
    preview: Bitmap? = null,
    shareEnabled: Boolean = true,
    onExternalFlow: () -> Unit = {},
) {
    val context = LocalContext.current
    var selected by remember(codes) { mutableIntStateOf(0) }
    val code = codes.getOrNull(selected) ?: return
    val text = code.text
    var copyCount by remember(text) { mutableIntStateOf(0) }
    val copied = copyCount > 0
    LaunchedEffect(text, copyCount) {
        if (copied) {
            delay(PocketMotion.Copied)
            copyCount = 0
        }
    }
    Figure(
        code.value ?: if (codes.any { it.requestId != null }) "Any amount" else "Payment request",
        false,
    )
    if (codes.size > 1)
        Options(codes.mapIndexed { i, c -> i to c.label }, selected) { selected = it }
    else Hint(code.label)
    key(text) {
        var loading by remember { mutableStateOf(preview == null) }
        val qr by
            produceState(preview, text) {
                if (preview == null) value = withContext(Dispatchers.Default) { qrBitmap(text) }
                loading = false
            }
        Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
            Box(
                Modifier.widthIn(max = 338.dp)
                    .fillMaxWidth()
                    .aspectRatio(1f)
                    .background(Color.White, RoundedCornerShape(20.dp)),
                contentAlignment = Alignment.Center,
            ) {
                if (loading) CircularProgressIndicator(color = Color.Black)
                else
                    qr?.let {
                        Image(
                            it.asImageBitmap(),
                            "Payment QR for ${code.label}",
                            Modifier.fillMaxSize(),
                            filterQuality = androidx.compose.ui.graphics.FilterQuality.None,
                        )
                    }
                        ?: Text(
                            "Code too large. Share the text or choose a single method.",
                            color = Color.Black,
                            modifier = Modifier.padding(18.dp),
                        )
            }
        }
    }
    SelectionContainer {
        Text(
            text,
            maxLines = 2,
            color = muted,
            fontSize = 13.sp,
            overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis,
        )
    }
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Box(Modifier.weight(1f)) {
            Primary(
                if (copied) "Copied" else "Copy",
                icon = if (copied) Glyph.Check else Glyph.Copy,
                dark = true,
            ) {
                if (shareEnabled) {
                    context
                        .getSystemService(ClipboardManager::class.java)
                        .setPrimaryClip(ClipData.newPlainText("Payment request", text))
                }
                copyCount++
            }
        }
        Box(Modifier.weight(1f)) {
            Primary("Share", icon = Glyph.Share) {
                if (shareEnabled) {
                    onExternalFlow()
                    context.startActivity(
                        Intent.createChooser(
                            Intent(Intent.ACTION_SEND)
                                .setType("text/plain")
                                .putExtra(Intent.EXTRA_TEXT, text),
                            "Share request",
                        )
                    )
                }
            }
        }
    }
}

@Composable
internal fun SettingsForm(
    settings: Preferences,
    busy: Boolean,
    onExternalFlow: () -> Unit = {},
    save: (Preferences, String) -> Unit,
) {
    var form by remember { mutableStateOf(settings) }
    var token by remember { mutableStateOf("") }
    val permission =
        rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {
            form = form.copy(background = it)
        }
    Section("Privacy & security")
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).toggleable(
            form.hideAmounts,
            role = Role.Switch,
        ) {
            form = form.copy(hideAmounts = it)
        },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Switch(form.hideAmounts, null)
        Spacer(Modifier.width(12.dp))
        Text("Hide amounts after unlocking")
    }
    Text("Lock when leaving Pocket")
    Options(
        listOf(0u to "Immediately", 30u to "30 sec", 60u to "1 min", 300u to "5 min"),
        form.timeoutSeconds,
    ) {
        form = form.copy(timeoutSeconds = it)
    }
    CheckboxRow(form.authSend, "Require system authentication for each payment") {
        form = form.copy(authSend = it)
    }
    Section("Payments")
    Field("Maximum Lightning fee in ₿", form.maxFee) { form = form.copy(maxFee = it) }
    Section("Blockchain server")
    Field("Optional TLS endpoint", form.backend) { form = form.copy(backend = it) }
    Text(
        "Use https://host/api for Esplora or ssl://host:port for Electrum. The server sees incoming transaction IDs queried by Pocket. Leave blank for node fees and limited on-chain tracking."
    )
    CheckboxRow(form.background, "Check for incoming payments while locked") {
        if (it && Build.VERSION.SDK_INT >= 33) {
            onExternalFlow()
            permission.launch(Manifest.permission.POST_NOTIFICATIONS)
        } else form = form.copy(background = it)
    }
    Details(form.background) {
        Text(
            "Use a separate payments:read macaroon. Notifications hide amounts. Leave blank to keep an existing token."
        )
        OutlinedTextField(
            token,
            { token = it },
            Modifier.fillMaxWidth(),
            label = { Text("Read-only macaroon") },
            visualTransformation = PasswordVisualTransformation(),
            singleLine = true,
        )
    }
    Primary("Save settings", !busy) { save(form, token) }
}
