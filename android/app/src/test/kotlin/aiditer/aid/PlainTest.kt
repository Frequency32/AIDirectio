package aiditer.aid

import com.google.zxing.BarcodeFormat
import com.google.zxing.qrcode.QRCodeWriter
import java.math.BigInteger
import java.security.KeyPairGenerator
import java.security.Signature
import java.security.spec.ECGenParameterSpec
import java.util.Locale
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

    @Test
    fun aPhoneGetsModelsThatFit() {
        val gib = 1024L * 1024 * 1024
        // What Android reports is a little less than what is on the box.
        val sizes = mapOf(1.8 to 0f, 3.6 to 1f, 5.5 to 1.5f, 7.4 to 2.5f, 11.2 to 3.5f, 15.3 to 5f, 23.0 to 8f, 64.0 to 8f)
        for ((ram, size) in sizes) assertEquals(size, fit((ram * gib).toLong(), 100 * gib, true).biggest)
        assertTrue(fit(8 * gib, gib, false).run { full && slow })
        assertTrue(!fit(8 * gib, 50 * gib, true).run { full || slow })
    }

    @Test
    fun coresAndInstructionsAreRead() {
        assertEquals("4 (1 × 3.3 GHz, 3 × 2.2 GHz)", cores(listOf(2_200_000, 3_302_400, 2_200_000, 2_200_000), 4, Locale.US))
        assertEquals("8", cores(listOf(1), 8, Locale.US))
        assertEquals("2", cores(listOf(0, 0), 2, Locale.US))
        assertEquals(listOf(R.string.dot), speedups("processor : 0\nFeatures\t: fp asimd asimddp sve\n"))
        assertEquals(emptyList<Int>(), speedups(""))
    }
}
