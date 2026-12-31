package aidirectio.aid

import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.ReaderException
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import java.util.concurrent.Executors

/** Reads a QR code from the brightness of a picture. `row` is how long its rows are in memory. */
internal fun read(picture: ByteArray, row: Int, width: Int, height: Int): String? = try {
    val source = PlanarYUVLuminanceSource(picture, row, height, 0, 0, width, height, false)
    QRCodeReader().decode(BinaryBitmap(HybridBinarizer(source)), mapOf(DecodeHintType.TRY_HARDER to true)).text
} catch (_: ReaderException) {
    null
}

/** Shows the camera until a code is found. Pictures are looked at on the phone and never kept. */
@Composable
fun Scanner(modifier: Modifier, found: (String) -> Unit) {
    val context = LocalContext.current
    val owner = LocalLifecycleOwner.current
    val view = remember { PreviewView(context).apply { implementationMode = PreviewView.ImplementationMode.COMPATIBLE } }
    DisposableEffect(owner) {
        val screen = ContextCompat.getMainExecutor(context)
        val work = Executors.newSingleThreadExecutor()
        val coming = ProcessCameraProvider.getInstance(context)
        var camera: ProcessCameraProvider? = null
        var gone = false
        coming.addListener({
            if (gone) return@addListener
            val preview = Preview.Builder().build().apply { surfaceProvider = view.surfaceProvider }
            val look = ImageAnalysis.Builder().setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST).build()
            look.setAnalyzer(work) { image ->
                image.use {
                    val plane = it.planes[0]
                    // The last row can be shorter than the others.
                    val picture = ByteArray(plane.rowStride * it.height)
                    plane.buffer.get(picture, 0, minOf(picture.size, plane.buffer.remaining()))
                    read(picture, plane.rowStride, it.width, it.height)?.let { text -> screen.execute { if (!gone) found(text) } }
                }
            }
            // A phone without a camera shows an empty frame; the texts say what to do.
            runCatching { camera = coming.get().apply { unbindAll(); bindToLifecycle(owner, CameraSelector.DEFAULT_BACK_CAMERA, preview, look) } }
        }, screen)
        onDispose { gone = true; camera?.unbindAll(); work.shutdown() }
    }
    AndroidView({ view }, modifier)
}
