# MJ LLM Kotlin SDK

JDK 17 이상에서 같은 장치의 허브로 동기식 텍스트 대화를 보냅니다. [허브 연결 가이드](../../docs/provider-guide.md)에 따라 translator 별칭을 등록하고 앱 실행 환경에 같은 MJ_HUB_TOKEN을 설정하세요.

## 프로젝트에 추가

이 디렉터리에서 Gradle로 `gradle check build`를 실행할 수 있습니다. 기존 Kotlin 프로젝트에서는 `src/main/kotlin/mj/llm/LlmClient.kt`를 같은 패키지로 복사하고 다음 의존성을 추가하세요.

```kotlin
dependencies {
    implementation("com.fasterxml.jackson.core:jackson-databind:2.19.2")
}
```

## 번역 호출

```kotlin
import mj.llm.LlmDriverManager
import mj.llm.Message

fun main() {
    val client = LlmDriverManager.connect("llm:translator")
    val result = client.chat(listOf(
        Message("system", "일본어를 한국어로 번역해 줘."),
        Message("user", "お疲れさまです")
    ))
    println(result.text)
    println(result.resolvedModel)
}
```

기본값은 로컬 전용입니다. 클라우드 전송을 허용한 대화에만 `LlmDriverManager.connect("llm:translator", allowExternal = true)`를 사용하세요. 이 허용은 해당 클라이언트의 모든 호출에 적용됩니다. 대화 기록은 호출자가 전달합니다.

허브 포트를 바꿨다면 `port`를 지정하세요. HTTP 실패는 `HubException.status`와 `code`로 확인할 수 있습니다. 네트워크 예외는 호출자에게 전달됩니다. 요청은 동기식이므로 UI 스레드나 WebFlux 이벤트 루프에서 직접 호출하지 마세요.
