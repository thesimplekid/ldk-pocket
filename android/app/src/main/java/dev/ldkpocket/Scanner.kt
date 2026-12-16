package dev.ldkpocket

import android.util.Size
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.view.CameraController
import androidx.camera.view.LifecycleCameraController
import androidx.camera.view.PreviewView
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.viewinterop.AndroidView
import com.google.zxing.*
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

private val QR_HINTS =
    mapOf(DecodeHintType.TRY_HARDER to true, DecodeHintType.CHARACTER_SET to "UTF-8")

@Composable
internal fun Scanner(activity: MainActivity, onError: () -> Unit, onCode: (String) -> Unit) {
    val controller = remember { LifecycleCameraController(activity) }
    AndroidView(
        modifier = Modifier.fillMaxWidth().aspectRatio(1f),
        factory = { PreviewView(it).apply { this.controller = controller } },
    )
    DisposableEffect(controller) {
        val worker = Executors.newSingleThreadExecutor()
        val active = AtomicBoolean(true)
        val reader = QRCodeReader()
        var buffer = ByteArray(0)
        controller.setEnabledUseCases(CameraController.IMAGE_ANALYSIS)
        controller.setImageAnalysisBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
        controller.imageAnalysisResolutionSelector =
            ResolutionSelector.Builder()
                .setResolutionStrategy(
                    ResolutionStrategy(
                        Size(1280, 720),
                        ResolutionStrategy.FALLBACK_RULE_CLOSEST_HIGHER_THEN_LOWER,
                    )
                )
                .build()
        controller.setImageAnalysisAnalyzer(worker) { image ->
            try {
                val plane = image.planes.first()
                val remaining = plane.buffer.remaining()
                if (buffer.size < remaining) buffer = ByteArray(remaining)
                plane.buffer.get(buffer, 0, remaining)
                val luma =
                    PlanarYUVLuminanceSource(
                        buffer,
                        plane.rowStride,
                        image.height,
                        0,
                        0,
                        image.width,
                        image.height,
                        false,
                    )
                val result = reader.decode(BinaryBitmap(HybridBinarizer(luma)), QR_HINTS)
                activity.mainExecutor.execute {
                    if (active.getAndSet(false)) onCode(result.text)
                }
            } catch (_: ReaderException) {
                // No complete code in this frame.
            } finally {
                reader.reset()
                image.close()
            }
        }
        try {
            controller.bindToLifecycle(activity)
        } catch (_: RuntimeException) {
            onError()
        }
        onDispose {
            active.set(false)
            controller.clearImageAnalysisAnalyzer()
            controller.unbind()
            worker.shutdown()
        }
    }
}
