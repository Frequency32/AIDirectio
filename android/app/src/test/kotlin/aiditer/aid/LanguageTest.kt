package aiditer.aid

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.w3c.dom.Element
import java.io.File
import java.util.Locale
import javax.xml.parsers.DocumentBuilderFactory

class LanguageTest {
    private val folders = mapOf(
        "en" to "", "de" to "-de", "es-ES" to "-es", "es-419" to "-b+es+419", "fr" to "-fr", "pt-BR" to "-pt-rBR", "pt-PT" to "-pt", "zh-Hans" to "-b+zh+Hans", "zh-Hant" to "-b+zh+Hant",
    )

    private fun all(file: String, tag: String) = DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(File("src/main/res/$file")).getElementsByTagName(tag)
        .run { List(length) { item(it) as Element } }

    private fun texts(language: String) = all("values${folders[language]}/strings.xml", "string").filter { it.getAttribute("translatable") != "false" }.associate { it.getAttribute("name") to it.textContent }

    @Test
    fun everyTextIsInEveryLanguage() {
        val english = texts("en")
        val places = { text: String -> Regex("%\\d\\\$s").findAll(text).map { it.value }.sorted().toList() }
        for (language in LANGUAGES.keys) {
            val own = texts(language)
            // Latin America has only what differs from Spain.
            if (language == "es-419") assertEquals(language, emptySet<String>(), own.keys - english.keys) else assertEquals(language, english.keys, own.keys)
            assertEquals(language, own["tag"])
            for ((name, text) in own) {
                assertTrue("$language $name", text.isNotBlank())
                assertEquals("$language $name", places(english.getValue(name)), places(text))
                // Android takes a bare one away.
                assertTrue("$language $name", !Regex("(?<!\\\\)['\"]").containsMatchIn(text))
            }
        }
        val spain = texts("es-ES")
        for ((name, text) in texts("es-419")) assertTrue(name, spain[name] != text)
    }

    @Test
    fun androidKnowsTheSameLanguages() {
        assertEquals(LANGUAGES.keys, folders.keys)
        assertEquals(LANGUAGES.keys.toList(), all("xml/languages.xml", "locale").map { it.getAttribute("android:name") })
        for (language in LANGUAGES.keys) assertEquals(language, matching(Locale.forLanguageTag(language)))
    }

    @Test
    fun phonesGetTheirLanguage() {
        val phones = mapOf(
            "en-GB" to "en", "de-AT" to "de", "fr-CA" to "fr", "es-ES" to "es-ES", "es-MX" to "es-419", "es-US" to "es-419", "pt-PT" to "pt-PT", "pt-AO" to "pt-PT", "pt-BR" to "pt-BR",
            "zh-CN" to "zh-Hans", "zh-Hans-SG" to "zh-Hans", "zh-TW" to "zh-Hant", "zh-Hant-HK" to "zh-Hant", "zh-Hans-HK" to "zh-Hans", "ja-JP" to null,
        )
        for ((phone, language) in phones) assertEquals(phone, language, matching(Locale.forLanguageTag(phone)))
    }
}
