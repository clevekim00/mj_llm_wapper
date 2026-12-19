package mj.llm

fun main() {
    for (external in listOf(false, true)) {
        val client = LlmClient("llm:translator", external) { body ->
            check(body.contains(if (external) "external_allowed" else "local_only"))
            check(body.contains("llm:translator") && body.contains("こんにちは"))
            200 to """{"choices":[{"message":{"content":"안녕하세요"}}],"mj":{"provider":"mock"}}"""
        }
        check(client.chat("こんにちは") == Answer("안녕하세요", "mock", null))
    }
    val auto = LlmClient("llm:auto", false) { body ->
        check(body.contains("\"failover\":true") && body.contains("translation") && body.contains("quality") && body.contains("local_only"))
        200 to """{"choices":[{"message":{"content":"ok"}}]}"""
    }
    check(auto.auto("hi", "translation", "quality", failover = true).text == "ok")
    val denied = LlmClient("llm:test", false) { 400 to """{"error":{"code":"invalid_request"}}""" }
    check((runCatching { denied.chat("x") }.exceptionOrNull() as HubException).code == "invalid_request")
    check(runCatching { LlmDriverManager.connect("https://example.com", "token") }.isFailure)
    println("SDK checks passed")
}
