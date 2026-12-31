package aidirectio.aid

import com.google.zxing.BarcodeFormat
import com.google.zxing.qrcode.QRCodeWriter
import java.math.BigInteger
import java.security.KeyPairGenerator
import java.security.Signature
import java.security.spec.ECGenParameterSpec
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PlainTest {
    @Test
    fun signaturesAreUnpacked() {
        val keys = KeyPairGenerator.getInstance("EC").run { initialize(ECGenParameterSpec("secp256r1")); generateKeyPair() }
        // Often enough to meet numbers that are shorter or longer than usual.
        repeat(600) { round ->
            val text = "text $round".toByteArray()
            val packed = Signature.getInstance("SHA256withECDSA").run { initSign(keys.private); update(text); sign() }
            assertTrue(Signature.getInstance("SHA256withECDSAinP1363Format").run { initVerify(keys.public); update(text); verify(plain(packed)) })
        }
        assertEquals(32, bytes32(BigInteger.ONE).size)
    }

    @Test
    fun answersBecomeText() {
        val pieces = format("# Title\n- one **two** <b>\n```sh\necho **no**\n```\nEnd")
        assertEquals(listOf(false, true, false), pieces.map(Piece::code))
        assertEquals(listOf("", "Title", "\n• one ", "two", " <b>"), pieces[0].parts)
        assertEquals("echo **no**", pieces[1].parts.single())
    }

    @Test
    fun readsQrCodes() {
        val text = "https://home.tail1.ts.net/#p=" + "aB3_-".repeat(9).take(43)
        val code = QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, 300, 300)
        // Rows from a camera are often longer than the picture is wide.
        val row = 320
        val picture = ByteArray(row * 300) { if (it % row < 300 && code.get(it % row, it / row)) 20 else 200.toByte() }
        assertEquals(text, read(picture, row, 300, 300))
        assertNull(read(ByteArray(row * 300), row, 300, 300))
    }
}
