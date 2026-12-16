package dev.ldkpocket

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.pocket.*

// Deliberately self-contained. Never open a Wallet, load storage or accept payment input.
class GalleryActivity : ComponentActivity() {
    enum class Scene {
        HOME,
        MASKED,
        SEND,
        AMOUNT,
        REVIEW,
        PENDING,
        FAILED,
        ERROR,
        SENT,
        RECEIVE,
        CODE,
        RECEIVED,
        HISTORY,
        SETTINGS,
        CONNECTION,
        WELCOME,
        MANUAL,
        PAIR,
        LOCKED,
    }

    var scene by mutableStateOf(Scene.HOME)
    var dark by mutableStateOf(false)
    private val now = 1767268800L
    private val prefs = Preferences("", "10", true, 0u, false, false)
    private val balances = Balances("₿125,400", "₿42,000", "node.example.invalid", "regtest")

    private fun item(
        id: Int,
        out: Boolean,
        method: PaymentMethod,
        value: String,
        age: Long,
        status: PaymentStatus = PaymentStatus.SUCCEEDED,
    ) =
        ActivityItem(
            "demo-$id",
            out,
            method,
            value,
            "",
            status,
            (now - age).toULong(),
            "fixture-$id",
        )

    private val rows =
        listOf(
            item(1, false, PaymentMethod.BOLT12, "₿2,100", 120),
            item(2, true, PaymentMethod.BOLT11, "₿500", 3600),
            item(3, false, PaymentMethod.ONCHAIN, "₿10,000", 86400),
            item(4, true, PaymentMethod.BOLT12, "₿1,200", 94000, PaymentStatus.PENDING),
            item(5, true, PaymentMethod.ONCHAIN, "₿3,500", 172800, PaymentStatus.UNKNOWN),
        )
    private val codes =
        listOf(
            "Unified" to null,
            "BOLT11" to PaymentMethod.BOLT11,
            "BOLT12" to PaymentMethod.BOLT12,
        ).map { (label, method) ->
            PaymentCode(label, "DEMO ONLY · $label · No payment possible", method, null, "₿2,100")
        }
    private val bitmap by lazy { qrBitmap(codes[0].text) }

    private fun home() {
        scene = Scene.HOME
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            PocketTheme(dark) {
                Column(
                    Modifier.fillMaxSize()
                        .background(MaterialTheme.colorScheme.surface)
                        .safeDrawingPadding()
                ) {
                    CompositionLocalProvider(LocalContentColor provides ink) {
                        Row(
                            Modifier.fillMaxWidth().background(well),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Tool("Previous demo", Glyph.Back) {
                                scene =
                                    Scene.entries[
                                            (scene.ordinal + Scene.entries.size - 1) %
                                                Scene.entries.size]
                            }
                            TextButton({ dark = !dark }) {
                                Text(
                                    "DEMO   /   " +
                                        scene.name +
                                        "   ·   " +
                                        if (dark) "Dark" else "Light",
                                    fontSize = 12.sp,
                                )
                            }
                            Tool("Next demo", Glyph.Next) {
                                scene = Scene.entries[(scene.ordinal + 1) % Scene.entries.size]
                            }
                        }
                    }
                    Box(Modifier.weight(1f)) {
                        Layout(scene) {
                            val main = scene in listOf(Scene.HOME, Scene.MASKED, Scene.SEND)
                            Top(
                                if (main || scene == Scene.WELCOME || scene == Scene.LOCKED) null
                                else ::home,
                                if (scene.ordinal < Scene.WELCOME.ordinal) {
                                    { scene = Scene.LOCKED }
                                } else null,
                                if (main) {
                                    { scene = Scene.SETTINGS }
                                } else null,
                            )
                            when (scene) {
                                Scene.HOME,
                                Scene.MASKED,
                                Scene.SEND ->
                                    Home(
                                        balances,
                                        true,
                                        true,
                                        rows,
                                        scene == Scene.MASKED,
                                        false,
                                        now,
                                        {
                                            scene =
                                                if (scene == Scene.MASKED) Scene.HOME
                                                else Scene.MASKED
                                        },
                                        { scene = Scene.AMOUNT },
                                        { scene = Scene.valueOf(it.name) },
                                        { _, _ -> },
                                    )
                                Scene.AMOUNT ->
                                    AmountForm(PaymentHint(PaymentMethod.BOLT12, null), prefs, false) {
                                        _,
                                        _,
                                        _,
                                        _ ->
                                        scene = Scene.REVIEW
                                    }
                                Scene.REVIEW ->
                                    ReviewScreen(
                                        Summary(
                                            PaymentMethod.BOLT12,
                                            "₿500",
                                            "demo-recipient.example.invalid",
                                            "Coffee",
                                            "Maximum routing fee ₿10",
                                            "regtest",
                                        ),
                                        false,
                                    ) {
                                        scene = Scene.SENT
                                    }
                                Scene.PENDING ->
                                    TrackScreen(rows[3], null, false, false, ::home)
                                Scene.FAILED ->
                                    TrackScreen(
                                        null,
                                        SendIssue(
                                            "₿1,200",
                                            PaymentMethod.BOLT11,
                                            PaymentStatus.FAILED,
                                            "The payment request has expired.",
                                        ),
                                        false,
                                        false,
                                        ::home,
                                    )
                                Scene.SENT,
                                Scene.RECEIVED ->
                                    TrackScreen(
                                        rows[if (scene == Scene.SENT) 1 else 0],
                                        null,
                                        false,
                                        false,
                                        ::home,
                                        confirmed = true,
                                    )
                                Scene.RECEIVE ->
                                    ReceiveForm(prefs, false, { scene = Scene.CODE }) { _, _, _, _
                                        ->
                                        scene = Scene.CODE
                                    }
                                Scene.CODE -> {
                                    CodeScreen(codes, bitmap, false)
                                    TextButton({ scene = Scene.RECEIVED }) {
                                        Text("Check for payments")
                                    }
                                }
                                Scene.HISTORY -> {
                                    Title("Activity")
                                    ActivityList(rows, false, now, true) { _, _ -> }
                                }
                                Scene.SETTINGS -> {
                                    Title("Settings")
                                    SettingsForm(prefs, false) { _, _ -> home() }
                                    ConnectionPanel(
                                        balances.server,
                                        true,
                                        balances.network,
                                        false,
                                        ::home,
                                        {},
                                        {},
                                    )
                                }
                                Scene.CONNECTION -> {
                                    Title("Settings")
                                    ConnectionPanel(
                                        balances.server,
                                        true,
                                        balances.network,
                                        false,
                                        ::home,
                                        {},
                                        {},
                                    )
                                }
                                Scene.WELCOME ->
                                    Welcome(false, { scene = Scene.PAIR }, { scene = Scene.MANUAL })
                                Scene.MANUAL ->
                                    ManualPair(false) { _, _, _, _ -> scene = Scene.PAIR }
                                Scene.PAIR ->
                                    ReviewConnection(
                                        balances.server,
                                        true,
                                        true,
                                        false,
                                        ::home,
                                        ::home,
                                    )
                                Scene.LOCKED -> Locked(false, ::home)
                                Scene.ERROR ->
                                    TrackScreen(rows.last(), null, false, false, ::home)
                            }
                        }
                        if (scene == Scene.SEND)
                            Box(
                                Modifier.fillMaxSize()
                                    .background(Color.Black.copy(alpha = .42f))
                                    .clickable { home() },
                                contentAlignment = Alignment.BottomCenter,
                            ) {
                                Surface(
                                    shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp)
                                ) {
                                    SendBody(
                                        "",
                                        false,
                                        "",
                                        ::home,
                                        { scene = Scene.AMOUNT },
                                        { "Demo request" },
                                        { scene = Scene.AMOUNT },
                                    ) {
                                        scene = Scene.AMOUNT
                                    }
                                }
                            }
                    }
                }
            }
        }
    }
}
