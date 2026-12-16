package dev.ldkpocket

import android.Manifest
import android.content.Intent
import android.graphics.ImageDecoder
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.RGBLuminanceSource
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.collectLatest
import uniffi.pocket.*

class MainActivity : ComponentActivity() {
    private val model: WalletModel by viewModels()
    private val path by lazy { noBackupFilesDir.resolve(STORE_FILE).path }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        configureTorDirectory(noBackupFilesDir.resolve("arti").path)
        if (savedInstanceState == null) accept(intent)
        lifecycleScope.launch {
            repeatOnLifecycle(Lifecycle.State.RESUMED) {
                snapshotFlow { model.page }
                    .collectLatest { screen ->
                        val interval =
                            when (screen) {
                                Page.TRACK,
                                Page.CODE -> 5_000L
                                Page.HOME -> 30_000L
                                else -> return@collectLatest
                            }
                        while (true) {
                            delay(interval)
                            val active = model.wallet ?: continue
                            if (!model.busy && active.canPay() && model.page == screen)
                                model.runOperation(background = true) {
                                    refresh(active, clearMessage = false)
                                }
                        }
                    }
            }
        }
        enableEdgeToEdge()
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        setContent {
            PocketTheme {
                val screen =
                    when (model.page) {
                        Page.SEND -> Page.HOME
                        Page.SUCCESS -> Page.TRACK
                        else -> model.page
                    }
                WalletNavigation(
                    page = model.page,
                    busy = model.busy,
                    home = { model.navigate(Page.HOME) },
                    preview = { HomePreview() },
                ) {
                    Layout(
                        screen,
                        if (model.page == Page.SEND) "" else model.message,
                        { model.message = "" },
                    ) {
                        when {
                            !model.ready ->
                                if (model.busy) Hint("Loading wallet…")
                                else Primary("Load wallet", click = ::load)
                            model.wallet != null ->
                                key(model.session) { Dashboard(requireNotNull(model.wallet)) }
                            model.envelope != null -> {
                                Top(null, null)
                                Locked(model.busy, ::unlock)
                                if (model.message.isNotBlank())
                                    Hint(
                                        "If the device key was lost, clear Pocket’s storage in Android settings and pair again. This erases local activity."
                                    )
                            }
                            else -> key(model.session) { PairForm() }
                        }
                    }
                }
            }
        }
        if (!model.ready) load()
    }

    internal fun beginExternalFlow() {
        model.lockPolicy.beginExternalFlow()
    }

    private fun accept(value: Intent) {
        val input =
            when (value.action) {
                Intent.ACTION_VIEW -> value.dataString
                Intent.ACTION_SEND -> value.getStringExtra(Intent.EXTRA_TEXT)
                else -> null
            } ?: return
        if (!model.busy && model.page == Page.HOME && input.length <= 16384) {
            model.pending = input
            if (model.wallet?.canPay() == true) model.navigate(Page.SEND)
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        accept(intent)
    }

    private val photo =
        registerForActivityResult(ActivityResultContracts.GetContent()) { uri ->
            if (uri != null)
                lifecycleScope.launch {
                    try {
                        val decoded =
                            withContext(Dispatchers.IO) {
                                val source = ImageDecoder.createSource(contentResolver, uri)
                                val bitmap =
                                    ImageDecoder.decodeBitmap(source) { decoder, info, _ ->
                                        decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                                        decoder.setTargetSampleSize(
                                            (maxOf(info.size.width, info.size.height) / 1400)
                                                .coerceAtLeast(1)
                                        )
                                    }
                                try {
                                    val w = bitmap.width
                                    val h = bitmap.height
                                    val pixels = IntArray(w * h)
                                    bitmap.getPixels(pixels, 0, w, 0, 0, w, h)
                                    QRCodeReader()
                                        .decode(
                                            BinaryBitmap(
                                                HybridBinarizer(RGBLuminanceSource(w, h, pixels))
                                            ),
                                            mapOf(
                                                DecodeHintType.TRY_HARDER to true,
                                                DecodeHintType.CHARACTER_SET to "UTF-8",
                                            ),
                                        )
                                        .text
                                } finally {
                                    bitmap.recycle()
                                }
                            }
                        acceptImage(decoded)
                    } catch (_: Exception) {
                        model.message = "Could not read a QR code from this image."
                    }
                }
        }

    internal fun chooseImage() {
        beginExternalFlow()
        photo.launch("image/*")
    }

    internal fun acceptImage(text: String) {
        if (model.busy || text.length > 16384) return
        model.pending = text
        if (model.wallet?.canPay() == true) model.navigate(Page.SEND)
    }

    private suspend fun authorize(title: String): Wallet {
        val data = requireNotNull(model.envelope)
        val plain = prompt(data, title).doFinal(data, 12, data.size - 12)
        return try {
            Wallet.restore(plain)
        } finally {
            plain.fill(0)
        }
    }

    private suspend fun local(active: Wallet) {
        if (!active.canPay()) return
        model.settings = withContext(Dispatchers.IO) { active.preferences(path) }
        model.items = withContext(Dispatchers.IO) { active.history(path) }
        if (model.pending.isNotEmpty() && model.page == Page.HOME) model.navigate(Page.SEND)
    }

    private suspend fun refresh(active: Wallet, clearMessage: Boolean = true) {
        val snapshot = withContext(Dispatchers.IO) { active.refresh(path) }
        model.balances = snapshot.balances
        if (!active.canPay()) return
        model.settings = snapshot.settings
        model.items = snapshot.items
        if (model.pending.isNotEmpty() && model.page == Page.HOME) model.navigate(Page.SEND)
        if (model.page == Page.CODE || model.page == Page.TRACK) {
            val id =
                withContext(Dispatchers.IO) {
                    active.settlement(path, model.attempt, model.codes, model.previous)
                }
            val receipt = model.items.firstOrNull { it.id == id }
            if (receipt != null) {
                model.result = receipt
                model.navigate(Page.SUCCESS)
            }
        }
        snapshot.warning?.let { warn ->
            if (clearMessage || model.message.isEmpty()) model.message = warn
        }
        if (model.settings?.background == true)
            withContext(Dispatchers.IO) { configureWatch(active, path) }
    }

    @Composable
    private fun HomePreview() {
        val active = model.wallet ?: return
        Layout(Page.HOME) {
            Top(null, {}, {})
            Home(
                model.balances,
                active.usesTor(),
                model.settings != null,
                model.items,
                model.masked ?: model.settings?.hideAmounts ?: false,
                false,
                System.currentTimeMillis() / 1000,
                {},
                {},
                {},
                { _, _ -> },
            )
        }
    }

    @Composable
    private fun ColumnScope.Dashboard(active: Wallet) {
        val hidden = model.masked ?: model.settings?.hideAmounts ?: false
        val home = { model.navigate(Page.HOME) }
        val main = model.page == Page.HOME || model.page == Page.SEND
        Top(
            if (main) null
            else {
                { if (!model.busy) home() }
            },
            model::lock,
            if (main) {
                { if (!model.busy) model.navigate(Page.SETTINGS) }
            } else null,
        )
        var rotate by remember { mutableStateOf(false) }
        var certificate by remember { mutableStateOf("") }
        if (rotate)
            AlertDialog(
                onDismissRequest = { rotate = false },
                title = { Text("Replace TLS certificate") },
                text = {
                    Column {
                        Text(
                            "Only use a certificate obtained directly from the operator of ${active.server()}."
                        )
                        OutlinedTextField(
                            certificate,
                            { certificate = it },
                            label = { Text("Trusted PEM certificate") },
                            maxLines = 5,
                        )
                    }
                },
                confirmButton = {
                    TextButton(
                        {
                            rotate = false
                            model.runOperation {
                                val updated =
                                    withContext(Dispatchers.IO) {
                                        active.rotateCertificate(certificate)
                                    }
                                try {
                                    val cipher = prompt(null, "Save replacement certificate", true)
                                    model.sealAndSave(updated, path, cipher)
                                    model.wallet = updated
                                    active.close()
                                    certificate = ""
                                    if (model.settings?.background == true)
                                        withContext(Dispatchers.IO) {
                                            configureWatch(updated, path)
                                        }
                                    fetch(updated)
                                } finally {
                                    if (model.wallet !== updated) updated.close()
                                }
                            }
                        },
                        enabled = !model.busy,
                    ) {
                        Text("Verify and replace")
                    }
                },
                dismissButton = { TextButton({ rotate = false }) { Text("Cancel") } },
            )
        var disconnect by remember { mutableStateOf(false) }
        if (disconnect)
            AlertDialog(
                onDismissRequest = { disconnect = false },
                title = { Text("Disconnect and erase local activity?") },
                text = {
                    Text(
                        "This removes the saved connection, notes and payment history. Revoke both device credentials on the server separately."
                    )
                },
                confirmButton = {
                    TextButton({
                        disconnect = false
                        model.runOperation {
                            authorize("Disconnect LDK Pocket").close()
                            withContext(Dispatchers.IO) {
                                try {
                                    stopWatch()
                                    forgetConnection(path)
                                    noBackupFilesDir.resolve("arti").deleteRecursively()
                                } finally {
                                    forgetKey()
                                }
                            }
                            model.envelope = null
                            model.lock()
                        }
                    }) {
                        Text("Erase and disconnect", color = MaterialTheme.colorScheme.error)
                    }
                },
                dismissButton = { TextButton({ disconnect = false }) { Text("Cancel") } },
            )
        val prefs = model.settings
        val edit: (String, String) -> Unit = { id, note ->
            model.runOperation {
                withContext(Dispatchers.IO) { active.editNote(path, id, note) }
                local(active)
            }
        }
        val now = System.currentTimeMillis() / 1000
        if (main) {
            var startWithScan by remember { mutableStateOf(false) }
            Home(
                model.balances,
                active.usesTor(),
                prefs != null,
                model.items,
                hidden,
                model.busy,
                now,
                { model.masked = !hidden },
                {
                    startWithScan = true
                    model.navigate(Page.SEND)
                },
                model::navigate,
                edit,
            )
            if (model.page == Page.SEND)
                SendSheet(
                    this@MainActivity,
                    model.pending,
                    model.busy,
                    model.message,
                    startWithScan,
                    {
                        startWithScan = false
                        home()
                    },
                ) { input ->
                    model.runOperation {
                        model.hint = withContext(Dispatchers.IO) { active.inspectPayment(input) }
                        model.pending = input
                        model.navigate(Page.AMOUNT)
                    }
                }
            return
        }
        if (model.page == Page.SETTINGS) {
            Title("Settings")
            if (prefs != null)
                SettingsForm(prefs, model.busy, ::beginExternalFlow) { form, token ->
                    model.runOperation {
                        authorize("Change wallet settings").close()
                        withContext(Dispatchers.IO) {
                            active.updatePreferences(path, form, token)
                            configureWatch(active, path)
                        }
                        model.masked = null
                        local(active)
                        home()
                    }
                }
            ConnectionPanel(
                active.server(),
                active.usesTor(),
                model.balances?.network,
                model.busy,
                {
                    model.runOperation {
                        fetch(active)
                        home()
                    }
                },
                { rotate = true },
                { disconnect = true },
            )
            return
        }
        if (prefs == null) return
        fun displayCodes(newCodes: List<PaymentCode>) {
            model.previous =
                model.items.filter { it.status == PaymentStatus.SUCCEEDED }.map { it.id }
            model.codes = newCodes
            model.navigate(Page.CODE)
        }
        when (model.page) {
            Page.HISTORY -> {
                Title("Activity")
                ActivityList(model.items, hidden, now, true, edit)
            }
            Page.AMOUNT ->
                model.hint?.let { info ->
                    AmountForm(info, prefs, model.busy) { amount, fee, note, priority ->
                        model.runOperation {
                            model.review =
                                withContext(Dispatchers.IO) {
                                    active.review(path, priority, model.pending, amount, fee, note)
                                }
                            model.navigate(Page.REVIEW)
                        }
                    }
                }
            Page.REVIEW ->
                model.review?.let { payment ->
                    val summary = remember(payment) { payment.summary() }
                    if (model.busy) {
                        PaymentProgress("Sending payment", summary.value, summary.method)
                        return
                    }
                    ReviewScreen(summary, model.busy) {
                        model.runOperation {
                            val authorized =
                                if (prefs.authSend)
                                    authorize("Pay ${summary.value} · ${summary.method.label()}")
                                else active
                            val id = payment.attemptId()
                            val issue =
                                try {
                                    withContext(Dispatchers.IO) {
                                        authorized.confirm(path, payment)
                                    }
                                    null
                                } catch (e: CancellationException) {
                                    throw e
                                } catch (e: Exception) {
                                    submissionIssue(summary, e)
                                } finally {
                                    if (authorized !== active) authorized.close()
                                }
                            if (model.wallet !== active) return@runOperation
                            model.attempt = id
                            model.sendIssue = issue
                            model.navigate(Page.TRACK)
                            local(active)
                            if (issue != null) return@runOperation
                            refresh(active)
                        }
                    }
                }
            Page.TRACK,
            Page.SUCCESS -> {
                val receipt = model.result
                val row = receipt ?: model.items.firstOrNull { it.id == model.attempt }
                val status = outcomeStatus(row, model.sendIssue, receipt != null)
                val view = LocalView.current
                LaunchedEffect(status) {
                    model.takePaymentFeedback(status)?.let { view.performHapticFeedback(it) }
                }
                TrackScreen(
                    row,
                    model.sendIssue,
                    hidden,
                    model.busy,
                    home,
                    confirmed = receipt != null,
                )
            }
            Page.RECEIVE ->
                ReceiveForm(
                    prefs,
                    model.busy,
                    {
                        model.runOperation {
                            val last = withContext(Dispatchers.IO) { active.lastRequest(path) }
                            if (last.isEmpty())
                                model.message = "No previous request on this device."
                            else displayCodes(last)
                        }
                    },
                ) { mode, amount, description, note ->
                    model.runOperation {
                        displayCodes(
                            withContext(Dispatchers.IO) {
                                active.receive(path, mode, amount, description, note)
                            }
                        )
                        if (prefs.background)
                            withContext(Dispatchers.IO) { configureWatch(active, path) }
                    }
                }
            Page.CODE -> {
                CodeScreen(model.codes, onExternalFlow = ::beginExternalFlow)
                TextButton(
                    { model.runOperation { refresh(active) } },
                    Modifier.fillMaxWidth(),
                    enabled = !model.busy,
                ) {
                    Text("Check for payments")
                }
            }
            else -> Unit
        }
    }

    private fun load() = model.runOperation {
        model.envelope = withContext(Dispatchers.IO) { loadSealed(path) }
        model.ready = true
    }

    private suspend fun prompt(data: ByteArray?, title: String, reuse: Boolean = false) =
        try {
            model.lockPolicy.stoppedDuringPrompt = false
            model.lockPolicy.prompting = true
            authenticate(data, title, reuse)
        } catch (failure: Exception) {
            // A device credential prompt can stop the activity. Cancellation must
            // never let a backgrounded, previously unlocked session survive.
            if (model.lockPolicy.onPromptFailure(model.wallet != null)) model.lock()
            throw failure
        } finally {
            model.lockPolicy.onPromptEnd()
        }

    private fun pair(candidate: Wallet) = model.runOperation {
        try {
            val snapshot = withContext(Dispatchers.IO) { candidate.balances() }
            val cipher = prompt(null, "Protect this connection")
            model.sealAndSave(candidate, path, cipher)
            model.wallet = candidate
            model.balances = snapshot
            local(candidate)
        } finally {
            if (model.wallet !== candidate) candidate.close()
        }
    }

    private fun unlock() = model.runOperation {
        val restored = authorize("Unlock LDK Pocket")
        model.wallet = restored
        fetch(restored)
    }

    private suspend fun fetch(connection: Wallet) {
        model.balances = null
        local(connection)
        refresh(connection)
    }

    override fun onStop() {
        super.onStop()
        model.onActivityStop(isChangingConfigurations)
    }

    override fun onStart() {
        super.onStart()
        model.onActivityStart()
        if (!model.busy && !model.ready) load()
    }

    @Composable
    private fun PairForm() {
        var manual by remember { mutableStateOf(false) }
        var scanning by remember { mutableStateOf(false) }
        val permission =
            rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {
                scanning = it
                if (!it) model.message = "Allow camera access to scan, or enter the details below."
            }
        val goBack = {
            model.updateScanned(null)
            scanning = false
            manual = false
            model.message = ""
        }
        val candidate = model.scanned
        val detail = manual || scanning || candidate != null
        BackHandler(detail) { if (!model.busy) goBack() }
        Top(if (detail) goBack else null, null)
        when {
            scanning -> {
                Scanner(
                    this,
                    onError = {
                        scanning = false
                        model.message = "Camera unavailable"
                    },
                ) { code ->
                    scanning = false
                    try {
                        model.updateScanned(Wallet.scan(code))
                    } catch (e: PocketException) {
                        model.message = e.message.orEmpty()
                    }
                }
                TextButton(onClick = { scanning = false }) { Text("Cancel") }
            }
            candidate != null -> {
                ReviewConnection(
                    candidate.server(),
                    candidate.usesTor(),
                    candidate.canPay(),
                    model.busy,
                    goBack,
                ) {
                    model.takeScanned()?.let(::pair)
                }
            }
            !manual ->
                Welcome(
                    model.busy,
                    {
                        beginExternalFlow()
                        permission.launch(Manifest.permission.CAMERA)
                    },
                    {
                        manual = true
                        model.message = ""
                    },
                )
            else -> {
                ManualPair(model.busy) { endpoint, certificate, token, payments ->
                    try {
                        val connection =
                            if (payments) Wallet.spending(endpoint, certificate, token)
                            else Wallet.manual(endpoint, certificate, token)
                        model.updateScanned(connection)
                    } catch (e: PocketException) {
                        model.message = e.message.orEmpty()
                    }
                }
            }
        }
    }
}

@Composable
internal fun ReviewConnection(
    server: String,
    tor: Boolean,
    canPay: Boolean,
    busy: Boolean,
    cancel: () -> Unit,
    connect: () -> Unit,
) {
    Title("Review connection")
    Detail("Server", server)
    Detail("Route", if (tor) "Embedded Tor" else "Direct TLS")
    Detail("Access", if (canPay) "Payments · can spend node funds" else "Balance only")
    Hint("Only connect if you trust the source of the certificate and credential.")
    Primary("Connect", !busy, click = connect)
    TextButton(cancel, enabled = !busy) { Text("Cancel") }
}

@Composable
internal fun ManualPair(busy: Boolean, connect: (String, String, String, Boolean) -> Unit) {
    var endpoint by remember { mutableStateOf("") }
    var certificate by remember { mutableStateOf("") }
    var token by remember { mutableStateOf("") }
    var payments by remember { mutableStateOf(false) }
    Title("Manual pairing")
    CheckboxRow(payments, "Enable payments · can spend node funds") { payments = it }
    Text("Use https:// for direct TLS or tor+https:// to connect through Tor.")
    OutlinedTextField(
        endpoint,
        { endpoint = it },
        Modifier.fillMaxWidth(),
        label = { Text("https://node.example:3536") },
        singleLine = true,
    )
    OutlinedTextField(
        certificate,
        { certificate = it },
        Modifier.fillMaxWidth(),
        label = { Text("TLS certificate (PEM)") },
        minLines = 3,
        maxLines = 5,
    )
    OutlinedTextField(
        token,
        { token = it },
        Modifier.fillMaxWidth(),
        label = { Text("Macaroon (hex)") },
        singleLine = true,
        visualTransformation = PasswordVisualTransformation(),
    )
    Primary("Connect manually", !busy) {
        connect(endpoint, certificate, token, payments)
    }
}
