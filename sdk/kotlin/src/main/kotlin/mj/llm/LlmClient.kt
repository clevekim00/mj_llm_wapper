package mj.llm

import com.fasterxml.jackson.databind.ObjectMapper
import java.net.URI
import java.net.http.HttpClient
import java.net.http.HttpRequest
import java.net.http.HttpResponse
import java.time.Duration

data class Message(val role: String, val content: String)
data class Answer(val text: String, val provider: String?, val resolvedModel: String?)
class HubException(val status: Int, val code: String) : RuntimeException("Hub HTTP $status ($code)")

object LlmDriverManager {
    private val http = HttpClient.newBuilder().connectTimeout(Duration.ofSeconds(5)).build()

    fun connect(url: String, token: String = requireNotNull(System.getenv("MJ_HUB_TOKEN")),
                port: Int = 3210, allowExternal: Boolean = false): LlmClient {
        require(url.matches(Regex("llm:[A-Za-z0-9_.-]+")))
        require(token.isNotBlank() && port in 1..65535)
        return LlmClient(url, allowExternal) { body ->
            val request = HttpRequest.newBuilder(URI("http://127.0.0.1:$port/v1/chat/completions"))
                .header("Authorization", "Bearer $token")
                .header("Content-Type", "application/json")
                .timeout(Duration.ofSeconds(130))
                .POST(HttpRequest.BodyPublishers.ofString(body)).build()
            val response = http.send(request, HttpResponse.BodyHandlers.ofString())
            response.statusCode() to response.body()
        }
    }
}

class LlmClient internal constructor(
    private val alias: String, private val allowExternal: Boolean,
    private val send: (String) -> Pair<Int, String>
) {
    private val mapper = ObjectMapper()

    fun chat(prompt: String): Answer = chat(listOf(Message("user", prompt)))

    fun chat(messages: List<Message>): Answer = execute(messages, emptyMap())

    fun auto(prompt: String, group: String, strategy: String = "cost", failover: Boolean = false): Answer {
        require(alias == "llm:auto" && group.isNotBlank())
        require(strategy in setOf("cost", "quality", "latency", "hardware"))
        return execute(listOf(Message("user", prompt)), mapOf("group" to group, "strategy" to strategy, "failover" to failover))
    }

    private fun execute(messages: List<Message>, routing: Map<String, Any>): Answer {
        require(messages.isNotEmpty())
        val payload = mapOf(
            "model" to alias, "stream" to false, "messages" to messages,
            "metadata" to (routing + ("policy_profile" to if (allowExternal) "external_allowed" else "local_only"))
        )
        val (status, body) = send(mapper.writeValueAsString(payload))
        if (status !in 200..299) {
            val code = runCatching { mapper.readTree(body).at("/error/code").textValue() }.getOrNull()
            throw HubException(status, code ?: "request_failed")
        }
        val json = mapper.readTree(body)
        return Answer(
            json.at("/choices/0/message/content").textValue() ?: throw HubException(status, "missing_text"),
            json.at("/mj/provider").textValue(), json.at("/mj/resolved_model").textValue()
        )
    }
}
