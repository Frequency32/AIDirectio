package aiditer.aid

import aiditer.aid.engine.quick
import aiditer.aid.engine.strong
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Models that run on the phone: what it can take, and what the chats with them are called. */
class LocalTest {
    private fun offered(gib: Double) = suited((gib * 1024 * 1024 * 1024).toLong()).map(Offer::title)

    @Test
    fun aPhoneIsOfferedOnlyWhatItCanRun() {
        assertEquals(emptyList<String>(), offered(1.9))
        assertEquals(listOf("Qwen 3.5 0.8B"), offered(3.0))
        assertEquals(listOf("Qwen 3.5 2B"), offered(5.5))
        // Measured on a Pixel 7.
        assertEquals(listOf("Gemma 4 E2B", "Qwen 3.5 2B", "Qwen 3.5 4B"), offered(7.3))
        assertEquals("Gemma 4 E4B", offered(11.3).last())
        for (tenths in 10..240) for (one in suited(tenths * 107374182L)) {
            assertTrue(one.title, one.bytes <= biggest(tenths * 107374182L))
            assertTrue(one.title, one.sum.matches(Regex("[0-9a-f]{64}")) && one.version.matches(Regex("[0-9a-f]{40}")))
        }
    }

    @Test
    fun theRightCoresWork() {
        // A Pixel 7: two fast, two strong, four small ones.
        val pixel = List(4) { 1803000L } + List(2) { 2348000L } + List(2) { 2850000L }
        assertEquals(2 to 4, quick(pixel, 8) to strong(pixel, 8))
        // One very fast core alone would be too little.
        assertEquals(2, quick(List(7) { 2000000L } + 3300000L, 8))
        // Nobody knows how fast they are.
        assertEquals(2 to 4, quick(emptyList(), 8) to strong(emptyList(), 8))
    }

    @Test
    fun filesGetNamesThatPeopleCanRead() {
        assertEquals("Llama 3.2 3B", title("Llama-3.2-3B-Instruct-Q4_K_M.gguf"))
        assertEquals("gemma 4 E2B", title("unsloth/gemma-4-E2B-it-GGUF"))
        assertEquals("Model", title(".gguf"))
    }

    @Test
    fun chatsAreNamedAfterTheirFirstQuestion() {
        assertEquals("Hello", name("  Hello \nmore"))
        val long = name("Could you please explain to me how a sourdough bread, with rye, is made?")
        assertTrue(long, long.length <= 49 && long.endsWith("sourdough…"))
        assertEquals(49, name("字".repeat(90)).length)
    }

    @Test
    fun aSearchShowsThePlace() {
        assertNull(snippet("nothing here", "bread"))
        assertEquals("My Bread is good", snippet("My Bread is good", "bread"))
        val place = snippet("a ".repeat(50) + "bread\nand " + "b ".repeat(80), "BREAD")!!
        assertTrue(place, place.startsWith("…") && place.endsWith("…") && "bread and" in place)
    }
}
