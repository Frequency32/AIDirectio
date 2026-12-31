package aidirectio.aid

/** A piece of an answer: code, or text in which every second part is bold. The same rules as in crates/gateway/site/app.js. */
class Piece(val code: Boolean, val parts: List<String>)

private val fence = Regex("(?m)^\\s*```.*$")
private val heading = Regex("(?m)^#{1,6} +(.+)$")
private val point = Regex("(?m)^(\\s*)[-*] +(?=\\S)")
private val bold = Regex("\\*\\*(?=\\S)([^\\n]*?\\S)\\*\\*")

/** What a model wrote is only ever shown as text: no links, no pictures. */
fun format(answer: String): List<Piece> = answer.split(fence).mapIndexedNotNull { number, part ->
    val text = part.trimStart('\n').trimEnd()
    when {
        text.isEmpty() -> null
        number % 2 == 1 -> Piece(true, listOf(text))
        else -> {
            val line = text.replace(heading) { "**${it.groupValues[1].replace("**", "")}**" }.replace(point, "$1• ")
            val parts = mutableListOf<String>()
            var from = 0
            for (one in bold.findAll(line)) {
                parts += line.substring(from, one.range.first)
                parts += one.groupValues[1]
                from = one.range.last + 1
            }
            Piece(false, parts + line.substring(from))
        }
    }
}
